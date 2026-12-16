//! A junction: a folder that names another folder on a local volume, which
//! Windows lets any user create, unlike a symbolic link (platform seam 9,
//! "Git invocation", on Windows). The private Git directory of a read uses
//! junctions where Unix uses symbolic links.
//!
//! Removing a junction with [`std::fs::remove_dir`] removes the link alone
//! and never its target's contents.
use std::{
    ffi::OsStr,
    fs::File,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, Prefix},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, OPEN_EXISTING,
    },
    System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_REPARSE_POINT},
};

const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

/// Create the junction `link`, a new folder, naming the folder `target` at
/// its absolute drive path.
pub(crate) fn create(link: &Path, target: &Path) -> io::Result<()> {
    let target = nt_spelling(target)?;
    std::fs::create_dir(link)?;
    let result = point(link, &target);
    if result.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    result
}

/// `target` as the system's own path (`C:\a\b`), every separator a
/// backslash, from an absolute drive path in either spelling.
fn nt_spelling(target: &Path) -> io::Result<String> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "A junction names a folder by its absolute drive path",
        )
    };
    let mut parts = target.components();
    let letter = match (parts.next(), parts.next()) {
        (Some(Component::Prefix(prefix)), Some(Component::RootDir)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
            _ => return Err(invalid()),
        },
        _ => return Err(invalid()),
    };
    let mut spelled = format!("{}:", char::from(letter));
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(invalid());
        };
        spelled.push('\\');
        spelled.push_str(name.to_str().ok_or_else(invalid)?);
    }
    if spelled.len() == 2 {
        spelled.push('\\');
    }
    Ok(spelled)
}

/// Write the mount-point reparse data that makes the empty folder `link`
/// name `target`.
fn point(link: &Path, target: &str) -> io::Result<()> {
    let substitute: Vec<u16> = format!(r"\??\{target}").encode_utf16().collect();
    let print: Vec<u16> = target.encode_utf16().collect();
    // Both names, each followed by a NUL that the lengths leave out.
    let mut names = substitute.clone();
    names.push(0);
    names.extend_from_slice(&print);
    names.push(0);
    let bytes = |units: usize| u16::try_from(units * 2).map_err(|_| io::ErrorKind::InvalidInput);
    let mut buffer = Vec::new();
    buffer.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    // The data after this header: four 16-bit fields, then the names.
    buffer.extend_from_slice(&bytes(4 + names.len())?.to_le_bytes());
    buffer.extend_from_slice(&0u16.to_le_bytes());
    buffer.extend_from_slice(&0u16.to_le_bytes());
    buffer.extend_from_slice(&bytes(substitute.len())?.to_le_bytes());
    buffer.extend_from_slice(&bytes(substitute.len() + 1)?.to_le_bytes());
    buffer.extend_from_slice(&bytes(print.len())?.to_le_bytes());
    for unit in names {
        buffer.extend_from_slice(&unit.to_le_bytes());
    }
    let path: Vec<u16> = OsStr::new(link).encode_wide().chain([0]).collect();
    // SAFETY: `path` is NUL-terminated and outlives the call; the handle is
    // not inheritable.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_WRITE,
            0,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns, closed when this drops.
    let folder = unsafe { File::from_raw_handle(handle) };
    let mut returned = 0;
    // SAFETY: the input buffer is readable for its length; no output buffer
    // or overlapped structure is used.
    let done = unsafe {
        DeviceIoControl(
            folder.as_raw_handle(),
            FSCTL_SET_REPARSE_POINT,
            buffer.as_ptr().cast(),
            buffer.len() as u32,
            null_mut(),
            0,
            &mut returned,
            null_mut(),
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_junction_names_its_target_and_removing_it_leaves_the_target_whole() {
        let temp = tempfile::tempdir().unwrap();
        let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        let target = root.join("target");
        fs::create_dir_all(target.join("nested")).unwrap();
        fs::write(target.join("nested").join("kept"), "kept").unwrap();
        // A forward-slash spelling, as Git writes paths, names the same folder.
        let spelled = target.to_str().unwrap().replace('\\', "/");
        create(&root.join("link"), Path::new(&spelled)).unwrap();
        assert_eq!(
            fs::read(root.join("link").join("nested").join("kept")).unwrap(),
            b"kept"
        );
        assert!(
            fs::symlink_metadata(root.join("link"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        create(&root.join("second"), &target).unwrap();
        // The standard library's recursive removal, which a temporary folder
        // runs when it drops, removes a junction without entering it.
        fs::remove_dir_all(root.join("second")).unwrap();
        fs::remove_dir(root.join("link")).unwrap();
        assert_eq!(
            fs::read(target.join("nested").join("kept")).unwrap(),
            b"kept"
        );
        assert!(create(&root.join("relative"), Path::new("target")).is_err());
        assert!(!root.join("relative").exists());
    }
}
