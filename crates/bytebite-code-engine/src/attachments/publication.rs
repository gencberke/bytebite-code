//! Only publish a complete file. Both new drafts and restored SQLite bodies
//! use an exclusive move from the store's private, startup-reclaimable folder.
use super::PENDING;
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

#[cfg(unix)]
pub(super) fn root(path: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open};
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::DIRECTORY | OFlags::CLOEXEC;
    Ok(open(path, flags, Mode::empty())?.into())
}

#[cfg(windows)]
fn root(path: &Path) -> io::Result<File> {
    // Preserve NotFound for legacy stores that do not have an attachments directory yet.
    path.symlink_metadata()?;
    super::hold_directory(path).ok_or_else(|| io::ErrorKind::PermissionDenied.into())
}

pub(super) fn read(directory: &Path, path: &Path) -> io::Result<File> {
    let root = root(directory)?;
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, openat};
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        Ok(openat(
            &root,
            path.file_name().ok_or(io::ErrorKind::InvalidInput)?,
            flags,
            Mode::empty(),
        )?
        .into())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let file = File::options()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        drop(root);
        if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }
}

pub(super) struct Pending {
    #[cfg(unix)]
    root: File,
    #[cfg(windows)]
    _root: File,
    #[cfg(unix)]
    staging: File,
    #[cfg(windows)]
    _staging: File,
    #[cfg(windows)]
    path: std::path::PathBuf,
    #[cfg(unix)]
    name: String,
    published: bool,
}

impl Pending {
    pub(super) fn write(directory: &Path, bytes: &[u8]) -> io::Result<Self> {
        match fs::create_dir(directory) {
            Ok(()) => {
                #[cfg(unix)]
                root(directory.parent().ok_or(io::ErrorKind::InvalidInput)?)?.sync_all()?;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let root = root(directory)?;
        let name = super::id();
        #[cfg(unix)]
        let (pending, mut file) = {
            use rustix::fs::{Mode, OFlags, mkdirat, openat};
            match mkdirat(&root, PENDING, Mode::RWXU) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(error) => return Err(error.into()),
            }
            let flags = OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let staging = File::from(openat(
                &root,
                PENDING,
                flags | OFlags::DIRECTORY | OFlags::RDONLY,
                Mode::empty(),
            )?);
            let file = File::from(openat(
                &staging,
                name.as_str(),
                flags | OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL,
                Mode::RUSR | Mode::WUSR,
            )?);
            (
                Self {
                    root,
                    staging,
                    name,
                    published: false,
                },
                file,
            )
        };
        #[cfg(windows)]
        let (pending, mut file) = {
            let directory = directory.join(PENDING);
            match fs::create_dir(&directory) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            let staging =
                super::hold_directory(&directory).ok_or(io::ErrorKind::PermissionDenied)?;
            let path = directory.join(name);
            let file = File::create_new(&path)?;
            (
                Self {
                    _root: root,
                    _staging: staging,
                    path,
                    published: false,
                },
                file,
            )
        };
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(pending)
    }

    // A new draft's durable row depends on this filename. Legacy restores
    // keep their original blob and can repeat the move on the next read.
    #[cfg(unix)]
    pub(super) fn sync_directory(&self) -> io::Result<()> {
        self.root.sync_all()
    }

    pub(super) fn publish(&mut self, path: &Path) -> io::Result<()> {
        #[cfg(unix)]
        rustix::fs::renameat_with(
            &self.staging,
            self.name.as_str(),
            &self.root,
            path.file_name().ok_or(io::ErrorKind::InvalidInput)?,
            rustix::fs::RenameFlags::NOREPLACE,
        )?;
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
            let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
            // The store uses ordinary paths for display. Resolve the pinned
            // parent to a verbatim drive or UNC path for long Win32 names.
            let directory = fs::canonicalize(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            let from = wide(
                &directory
                    .join(PENDING)
                    .join(self.path.file_name().ok_or(io::ErrorKind::InvalidInput)?),
            );
            let to = wide(&directory.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?));
            // Both terminated buffers and both directory pins are live.
            // Neither replacement nor a cross-volume copy is permitted.
            if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        self.published = true;
        Ok(())
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.published {
            #[cfg(unix)]
            let _ = rustix::fs::unlinkat(
                &self.staging,
                self.name.as_str(),
                rustix::fs::AtFlags::empty(),
            );
            #[cfg(windows)]
            let _ = fs::remove_file(&self.path);
        }
    }
}
