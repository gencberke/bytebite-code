//! Workspace folders for the Changes read on descriptors (platform seam 8):
//! each component opened without following a link, identified by device and
//! inode.
use std::{
    ffi::CString,
    fs::{File, OpenOptions},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Component, Path, PathBuf},
};

/// Device and inode.
pub(super) type Identity = (u64, u64);

// Ancestor traversal needs search permission, not directory read permission.
#[cfg(target_os = "macos")]
const ANCESTOR_OPEN: libc::c_int = libc::O_SEARCH;
#[cfg(target_os = "linux")]
const ANCESTOR_OPEN: libc::c_int = libc::O_PATH;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const ANCESTOR_OPEN: libc::c_int = libc::O_RDONLY;

// Walk each component without following links, including a replaced parent.
pub(super) fn open_directory(path: &Path) -> std::io::Result<File> {
    let mut components = path.components().peekable();
    let root_access = if path == Path::new("/") {
        libc::O_RDONLY
    } else {
        ANCESTOR_OPEN
    };
    let mut directory = OpenOptions::new()
        .read(true)
        .custom_flags(root_access | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open("/")?;
    while let Some(component) = components.next() {
        match component {
            Component::RootDir => {}
            Component::Normal(name) => {
                let name = CString::new(name.as_bytes())
                    .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
                let access = if components.peek().is_some() {
                    ANCESTOR_OPEN
                } else {
                    libc::O_RDONLY
                };
                // SAFETY: the parent descriptor and name remain valid; successful descriptors are owned by File.
                let fd = unsafe {
                    libc::openat(
                        directory.as_raw_fd(),
                        name.as_ptr(),
                        access | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                    )
                };
                if fd < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                directory = unsafe { File::from_raw_fd(fd) };
            }
            _ => return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput)),
        }
    }
    Ok(directory)
}

/// The identity of the open entry `file`; `None` when it is not a folder.
pub(super) fn folder_identity(file: &File) -> std::io::Result<Option<Identity>> {
    let metadata = file.metadata()?;
    Ok(metadata.is_dir().then(|| (metadata.dev(), metadata.ino())))
}

/// The identity of what `path` names, following links.
pub(super) fn path_identity(path: &Path) -> std::io::Result<Identity> {
    std::fs::metadata(path).map(|metadata| (metadata.dev(), metadata.ino()))
}

/// The worktree folder as `git rev-parse --show-toplevel` prints it.
pub(super) fn worktree_root(printed: &str) -> std::io::Result<PathBuf> {
    Ok(PathBuf::from(printed))
}

/// The workspace-relative `scope` as a Git pathspec.
pub(super) fn pathspec(scope: &Path) -> Option<String> {
    scope.to_str().map(str::to_owned)
}
