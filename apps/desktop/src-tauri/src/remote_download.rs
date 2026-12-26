//! A remote file can suggest a leaf name. Only the local save dialog chooses
//! the destination. Never launch a viewer or overwrite a previous download.
use crate::background_worker;
use std::{
    fs::File,
    io::{self, Write},
    path::{Component, Path},
};
use tauri::{
    WebviewWindow,
    ipc::{InvokeBody, Request},
};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::Semaphore;

const LIMIT: usize = 32 * 1024 * 1024;
const FAILED: &str = "Could not save this download. Choose a new file in a local folder.";
static PICKER: Semaphore = Semaphore::const_new(1);

fn safe_name(name: &str) -> bool {
    // NTFS limits a component by UTF-16 code units, not UTF-8 bytes.
    let length = if cfg!(windows) {
        name.encode_utf16().count()
    } else {
        name.len()
    };
    if name.is_empty()
        || length > 255
        || name.ends_with([' ', '.'])
        || name.chars().any(|c| {
            c.is_control()
                || r#"<>:"/\|?*"#.contains(c)
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    })
}

fn unpack(body: &[u8]) -> Result<(&str, &[u8]), String> {
    let (&length, rest) = body.split_first().ok_or(FAILED)?;
    let (suggestion, data) = rest.split_at_checked(usize::from(length)).ok_or(FAILED)?;
    if data.len() > LIMIT {
        return Err("Remote downloads are limited to 32 MiB.".into());
    }
    let name = std::str::from_utf8(suggestion)
        .ok()
        .filter(|n| {
            safe_name(n)
                && !n.starts_with(['.', ' ', '~'])
                && Path::new(n).extension().is_none_or(|ext| ext.len() <= 24)
        })
        .unwrap_or("download");
    Ok((name, data))
}

#[tauri::command]
pub(super) async fn save_remote_download(
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<(), String> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err(FAILED.into());
    };
    let (name, data) = unpack(body)?;
    let slot = PICKER
        .try_acquire()
        .map_err(|_| "Finish the current download first.")?;
    let name = name.to_owned();
    let data = data.to_vec();
    background_worker::run(FAILED, move || {
        let _slot = slot;
        let Some(selection) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Save remote file as a new file")
            .set_file_name(name)
            .blocking_save_file()
        else {
            return Ok(());
        };
        let path = selection.into_path().map_err(|_| FAILED)?;
        save(&path, &data).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => {
                "This file already exists. Choose another name.".to_owned()
            }
            _ => FAILED.to_owned(),
        })
    })
    .await?
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}
fn save(path: &Path, data: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(invalid)?;
    if !path.is_absolute() || !safe_name(name) || data.len() > LIMIT {
        return Err(invalid());
    }
    publish(path.parent().ok_or_else(invalid)?, name, data)
}

#[cfg(unix)]
fn publish(parent: &Path, name: &str, data: &[u8]) -> io::Result<()> {
    use rustix::fs::{self, AtFlags, Mode, OFlags, RenameFlags};
    use std::os::unix::fs::MetadataExt;
    // Walk from the root without following links, then keep using the same
    // descriptor for creation, publication and cleanup even if a parent moves.
    let flags = OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let mut dir = fs::open("/", flags, Mode::empty())?;
    for component in parent.components() {
        match component {
            Component::RootDir => continue,
            Component::Normal(part) => dir = fs::openat(&dir, part, flags, Mode::empty())?,
            _ => return Err(invalid()),
        }
    }
    let temp = format!(".bytebite-{}.tmp", uuid::Uuid::new_v4());
    let mut file = File::from(fs::openat(
        &dir,
        temp.as_str(),
        OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )?);
    let same_file = |file: &File| -> io::Result<bool> {
        let original = file.metadata()?;
        let entry = fs::statat(&dir, temp.as_str(), AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(entry.st_dev as i128 == i128::from(original.dev())
            && entry.st_ino as i128 == i128::from(original.ino()))
    };
    let result = (|| -> io::Result<()> {
        file.write_all(data)?;
        file.sync_all()?;
        if !same_file(&file)? {
            return Err(invalid());
        }
        fs::renameat_with(&dir, temp.as_str(), &dir, name, RenameFlags::NOREPLACE)?;
        Ok(())
    })();
    if result.is_err() && same_file(&file).unwrap_or(false) {
        let _ = fs::unlinkat(&dir, temp.as_str(), AtFlags::empty());
    }
    result
}

#[cfg(windows)]
fn publish(parent: &Path, name: &str, data: &[u8]) -> io::Result<()> {
    use std::{
        os::windows::fs::{MetadataExt, OpenOptionsExt},
        path::{PathBuf, Prefix},
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    // Retain non-delete-sharing handles to every ancestor until the atomic move.
    let mut guards = Vec::new();
    let mut path = PathBuf::new();
    for component in parent.components() {
        match component {
            Component::Prefix(p)
                if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) =>
            {
                path.push(p.as_os_str());
                continue;
            }
            Component::RootDir => path.push(component.as_os_str()),
            Component::Normal(part) if part.to_str().is_some_and(safe_name) => path.push(part),
            _ => return Err(invalid()),
        }
        let guard = File::options()
            .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&path)?;
        let meta = guard.metadata()?;
        if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(invalid());
        }
        guards.push(guard);
    }
    let mut temp = tempfile::NamedTempFile::new_in(&path)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path.join(name))
        .map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(windows)]
    #[test]
    fn a_valid_windows_parent_is_counted_in_utf16_units() {
        let base = tempfile::tempdir().unwrap();
        let folder = base
            .path()
            .canonicalize()
            .unwrap()
            .join("\u{15f}".repeat(131));
        fs::create_dir(&folder).unwrap();
        let target = folder.join("report.txt");
        save(&target, b"content").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"content");
    }

    #[test]
    fn a_download_never_replaces_an_existing_file_or_follows_a_redirect() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        let target = root.join("report.txt");
        save(&target, b"first").unwrap();
        assert!(save(&target, b"second").is_err());
        assert_eq!(fs::read(&target).unwrap(), b"first");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        #[cfg(unix)]
        {
            let alias = root.join("alias");
            std::os::unix::fs::symlink(&root, &alias).unwrap();
            assert!(save(&alias.join("new.txt"), b"second").is_err());
            assert!(!root.join("new.txt").exists());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
