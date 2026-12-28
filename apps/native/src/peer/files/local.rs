//! Only local picker, clipboard or drop results enter this module. A remote path is never
//! interpreted as a local path, including the Save dialog's suggested name.
use super::protocol::{LIMIT, Result, Upload, digest};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
use tempfile::NamedTempFile;

const INVALID: &str = "Choose one regular file up to 32 MiB.";
const CHANGED: &str = "The selected file changed. Choose it again.";
const SAVE: &str = "Could not save the file. Choose a new name in a writable folder.";

pub(super) struct Picked {
    pub name: String,
    pub size: u64,
    file: File,
    modified: SystemTime,
}

fn basename(path: &Path) -> Result<String> {
    let name = path.file_name().and_then(|s| s.to_str()).filter(|s| {
        !s.is_empty() && !s.contains(['/', '\\', ':']) && !s.contains(char::is_control)
    });
    if !path.is_absolute() {
        return Err(INVALID.into());
    }
    name.map(str::to_owned).ok_or_else(|| INVALID.into())
}

impl Picked {
    pub fn open(path: PathBuf) -> Result<Self> {
        Self::open_bounded(path, LIMIT)
    }
    fn open_bounded(path: PathBuf, limit: u64) -> Result<Self> {
        let name = basename(&path)?;
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x00200000;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(INVALID.into());
        }
        let file = options.open(path).map_err(|_| INVALID)?;
        let meta = file.metadata().map_err(|_| INVALID)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(INVALID.into());
            }
        }
        if !meta.is_file() || meta.len() > limit {
            return Err(INVALID.into());
        }
        Ok(Self {
            name,
            size: meta.len(),
            file,
            modified: meta.modified().map_err(|_| INVALID)?,
        })
    }
    // Keep the picker handle through confirmation and reject edits during the read.
    pub fn read(self) -> Result<Upload> {
        let bytes = self.read_bytes()?;
        Ok(Upload {
            digest: digest(&bytes),
            bytes,
            version: None,
        })
    }
    fn read_bytes(mut self) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.size as usize);
        (&mut self.file)
            .take(self.size + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CHANGED)?;
        let meta = self.file.metadata().map_err(|_| CHANGED)?;
        if bytes.len() as u64 != self.size
            || meta.len() != self.size
            || meta.modified().ok() != Some(self.modified)
        {
            return Err(CHANGED.into());
        }
        Ok(bytes)
    }
}

pub(in crate::peer) fn message_bytes(path: PathBuf, limit: u64) -> Result<(String, Vec<u8>)> {
    let file = Picked::open_bounded(path, limit)?;
    Ok((file.name.clone(), file.read_bytes()?))
}

pub(super) struct Staged {
    temporary: NamedTempFile,
    destination: PathBuf,
}

impl Staged {
    pub fn prepare(destination: PathBuf, bytes: &[u8]) -> Result<Self> {
        basename(&destination).map_err(|_| SAVE)?;
        let folder = destination.parent().ok_or(SAVE)?;
        if destination.symlink_metadata().is_ok() {
            return Err("Choose a new file name. Existing files are never replaced.".into());
        }
        let mut temporary = NamedTempFile::new_in(folder).map_err(|_| SAVE)?;
        temporary.write_all(bytes).map_err(|_| SAVE)?;
        temporary.as_file().sync_all().map_err(|_| SAVE)?;
        Ok(Self {
            temporary,
            destination,
        })
    }
    // The live UI makes this last decision after the background write. A
    // canceled task drops the temporary file instead of publishing it.
    pub fn publish(self) -> Result<()> {
        self.temporary
            .persist_noclobber(self.destination)
            .map(|_| ())
            .map_err(|_| SAVE.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn a_new_file_appearing_after_save_selection_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("chosen");
        let stage = Staged::prepare(path.clone(), b"remote").unwrap();
        std::fs::write(&path, b"mine").unwrap();
        assert!(stage.publish().is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"mine");
        assert_eq!(folder.path().read_dir().unwrap().count(), 1);
    }

    #[::core::prelude::v1::test]
    fn dropped_stage_never_publishes_bytes() {
        let folder = tempfile::tempdir().unwrap();
        drop(Staged::prepare(folder.path().join("chosen"), b"remote").unwrap());
        assert_eq!(folder.path().read_dir().unwrap().count(), 0);
    }
}
