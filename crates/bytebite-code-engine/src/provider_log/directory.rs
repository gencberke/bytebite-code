//! Only named slots in a pinned app-local folder are read, rotated or pruned.
use std::{fs::File, io, path::Path};

fn refused() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

#[cfg(unix)]
pub(super) struct Directory(File);

#[cfg(unix)]
impl Directory {
    pub fn open(root: &Path) -> io::Result<Self> {
        use rustix::fs::{Mode, OFlags, mkdirat, open, openat};
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut parent = File::from(open(root, flags, Mode::empty())?);
        for name in ["diagnostics", "provider"] {
            match mkdirat(&parent, name, Mode::RWXU) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(error) => return Err(error.into()),
            }
            parent = File::from(openat(&parent, name, flags, Mode::empty())?);
            if !crate::local_errors::private(&parent.metadata()?) {
                return Err(refused());
            }
        }
        Ok(Self(parent))
    }

    pub fn file(&self, name: &str, append: bool) -> io::Result<File> {
        use rustix::fs::{Mode, OFlags, openat};
        use std::os::unix::fs::MetadataExt;
        let mut flags = OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW;
        flags |= if append {
            OFlags::RDWR | OFlags::CREATE | OFlags::APPEND
        } else {
            OFlags::RDONLY
        };
        let file = File::from(openat(&self.0, name, flags, Mode::RUSR | Mode::WUSR)?);
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.nlink() != 1 || !crate::local_errors::private(&metadata)
        {
            return Err(refused());
        }
        Ok(file)
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        rustix::fs::unlinkat(&self.0, name, rustix::fs::AtFlags::empty()).map_err(Into::into)
    }

    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        rustix::fs::renameat(&self.0, from, &self.0, to).map_err(Into::into)
    }
}

#[cfg(windows)]
pub(super) struct Directory {
    path: std::path::PathBuf,
    _pins: Vec<File>,
}

#[cfg(windows)]
impl Directory {
    pub fn open(root: &Path) -> io::Result<Self> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let mut path = root.to_owned();
        let mut pins = Vec::new();
        for name in ["", "diagnostics", "provider"] {
            if !name.is_empty() {
                path.push(name);
                match std::fs::create_dir(&path) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                        return Err(error);
                    }
                    _ => {}
                }
            }
            let pin = File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&path)?;
            let metadata = pin.metadata()?;
            if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            {
                return Err(refused());
            }
            pins.push(pin);
        }
        Ok(Self { path, _pins: pins })
    }

    pub fn file(&self, name: &str, append: bool) -> io::Result<File> {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
            GetFileInformationByHandle,
        };
        let file = File::options()
            .read(true)
            .append(append)
            .create(append)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.path.join(name))?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // The file owns the handle and the output structure lives through the call.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
            || info.nNumberOfLinks != 1
            || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || !file.metadata()?.is_file()
        {
            return Err(refused());
        }
        Ok(file)
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        std::fs::remove_file(self.path.join(name))
    }

    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        std::fs::rename(self.path.join(from), self.path.join(to))
    }
}
