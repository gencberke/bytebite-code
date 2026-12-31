use crate::{CheckpointError, GitRepository, Result, git_process};
#[cfg(unix)]
use std::{
    ffi::{CString, OsStr},
    fs::File,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::Component,
};
use std::{io, path::Path, process::Stdio};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::read_entry;

/// How a reader treats a directory found where it expected a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectoryEntry {
    /// The entry cannot be captured.
    Unsupported,
    /// A tracked file was replaced by a directory: the file is absent and
    /// the directory's own files are captured as separate paths.
    Absent,
}

#[cfg(unix)]
pub(crate) fn hash_entry(
    repository: &GitRepository,
    objects: &Path,
    path: &Path,
) -> Result<Option<(u32, String)>> {
    read_entry(repository, path, DirectoryEntry::Unsupported, |reader| {
        hash_stream(repository, objects, reader)
    })
}

#[cfg(unix)]
fn name(value: &OsStr) -> Result<CString> {
    CString::new(value.as_bytes())
        .map_err(|_| CheckpointError::Invalid("Invalid NUL in Git path".into()))
}

#[cfg(unix)]
fn failure(action: &str, path: &Path, source: io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: format!("{action} {}", path.display()),
        source,
    }
}

#[cfg(unix)]
fn status(parent: &File, name: &CString, path: &Path) -> Result<Option<libc::stat>> {
    // SAFETY: `parent` is a live directory descriptor and the C string and
    // stat buffer remain valid throughout the call.
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    let result = unsafe {
        libc::fstatat(
            parent.as_raw_fd(),
            name.as_ptr(),
            &mut stat,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if result == 0 {
        return Ok(Some(stat));
    }
    let error = io::Error::last_os_error();
    if error.kind() == io::ErrorKind::NotFound {
        Ok(None)
    } else {
        Err(failure("inspect", path, error))
    }
}

#[cfg(unix)]
pub(crate) fn read_entry<T>(
    repository: &GitRepository,
    path: &Path,
    directory_entry: DirectoryEntry,
    read: impl FnOnce(&mut dyn io::Read) -> Result<T>,
) -> Result<Option<(u32, T)>> {
    let components: Vec<_> = path.components().collect();
    if components.is_empty()
        || components
            .iter()
            .any(|component| !matches!(component, Component::Normal(_)))
        || components
            .first()
            .is_some_and(|component| component.as_os_str() == ".git")
    {
        return Err(CheckpointError::Invalid(format!(
            "Unsafe Git path: {}",
            path.display()
        )));
    }
    if !crate::turn_budget::active() {
        repository.identity.verify()?;
    }
    let mut directory = repository
        .identity
        .root_fd
        .try_clone()
        .map_err(|error| failure("open workspace", &repository.root, error))?;
    for component in &components[..components.len() - 1] {
        let component = name(component.as_os_str())?;
        // SAFETY: the directory and name are live; a successful owned fd is
        // transferred into `File`. O_NOFOLLOW prevents walking symlink parents.
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                component.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            let error = io::Error::last_os_error();
            if matches!(error.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR)) {
                return Ok(None);
            }
            return Err(failure("open parent of", path, error));
        }
        directory = unsafe { File::from_raw_fd(fd) };
    }
    read_child(&directory, path, directory_entry, read)
}

/// [`read_entry`] of a path whose folder is already open, reached without
/// following a link.
#[cfg(unix)]
pub(crate) fn read_child<T>(
    directory: &File,
    path: &Path,
    directory_entry: DirectoryEntry,
    read: impl FnOnce(&mut dyn io::Read) -> Result<T>,
) -> Result<Option<(u32, T)>> {
    let leaf = name(path.file_name().ok_or_else(|| {
        CheckpointError::Invalid(format!("Unsafe Git path: {}", path.display()))
    })?)?;
    let Some(before) = status(directory, &leaf, path)? else {
        return Ok(None);
    };
    match before.st_mode & libc::S_IFMT {
        libc::S_IFREG => {
            // O_NONBLOCK avoids hanging if a path races from a file to a FIFO.
            // SAFETY: inputs are valid; successful fd ownership passes to File.
            let fd = unsafe {
                libc::openat(
                    directory.as_raw_fd(),
                    leaf.as_ptr(),
                    libc::O_RDONLY | libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                return Err(failure("open", path, io::Error::last_os_error()));
            }
            let mut file = unsafe { File::from_raw_fd(fd) };
            let start = file
                .metadata()
                .map_err(|error| failure("inspect", path, error))?;
            if !start.is_file()
                || start.dev() as i128 != before.st_dev as i128
                || start.ino() != before.st_ino
            {
                return Err(CheckpointError::WorkspaceChanged(format!(
                    "File changed while capturing: {}",
                    path.display()
                )));
            }
            let object = read(&mut file)?;
            let end = file
                .metadata()
                .map_err(|error| failure("inspect", path, error))?;
            let current = status(directory, &leaf, path)?.ok_or_else(|| {
                CheckpointError::WorkspaceChanged(format!(
                    "File changed while capturing: {}",
                    path.display()
                ))
            })?;
            if (
                start.dev(),
                start.ino(),
                start.len(),
                start.mtime(),
                start.mtime_nsec(),
                start.ctime(),
                start.ctime_nsec(),
                start.mode(),
            ) != (
                end.dev(),
                end.ino(),
                end.len(),
                end.mtime(),
                end.mtime_nsec(),
                end.ctime(),
                end.ctime_nsec(),
                end.mode(),
            ) || current.st_dev != before.st_dev
                || current.st_ino != before.st_ino
                || current.st_mode != before.st_mode
            {
                return Err(CheckpointError::WorkspaceChanged(format!(
                    "File changed while capturing: {}",
                    path.display()
                )));
            }
            let mode = if start.mode() & 0o111 == 0 {
                0o100644
            } else {
                0o100755
            };
            Ok(Some((mode, object)))
        }
        libc::S_IFLNK => {
            let mut target = vec![0; (before.st_size as usize).saturating_add(1).max(256)];
            loop {
                // SAFETY: `target` is a writable buffer and all descriptors/names are live.
                let length = unsafe {
                    libc::readlinkat(
                        directory.as_raw_fd(),
                        leaf.as_ptr(),
                        target.as_mut_ptr().cast(),
                        target.len(),
                    )
                };
                if length < 0 {
                    return Err(failure("read symlink", path, io::Error::last_os_error()));
                }
                if (length as usize) < target.len() {
                    target.truncate(length as usize);
                    break;
                }
                target.resize(target.len() * 2, 0);
            }
            let after = status(directory, &leaf, path)?.ok_or_else(|| {
                CheckpointError::WorkspaceChanged(format!(
                    "Symlink changed while capturing: {}",
                    path.display()
                ))
            })?;
            if before.st_dev != after.st_dev
                || before.st_ino != after.st_ino
                || before.st_mode != after.st_mode
            {
                return Err(CheckpointError::WorkspaceChanged(format!(
                    "Symlink changed while capturing: {}",
                    path.display()
                )));
            }
            Ok(Some((0o120000, read(&mut &target[..])?)))
        }
        libc::S_IFDIR if directory_entry == DirectoryEntry::Absent => Ok(None),
        _ => Err(CheckpointError::Unsupported(format!(
            "Cannot capture non-file workspace entry {}",
            path.display()
        ))),
    }
}

#[cfg(not(unix))]
pub(crate) fn hash_entry(
    _repository: &GitRepository,
    _objects: &Path,
    _path: &Path,
) -> Result<Option<(u32, String)>> {
    Err(CheckpointError::Unsupported(
        "Checkpoint capture requires Unix file-descriptor APIs".into(),
    ))
}

#[cfg(unix)]
fn hash_stream(
    repository: &GitRepository,
    objects: &Path,
    reader: &mut dyn io::Read,
) -> Result<String> {
    let mut child = git_process::command(repository, git_process::Location::Database, None)?
        .env("GIT_OBJECT_DIRECTORY", objects)
        .args(["hash-object", "--no-filters", "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| CheckpointError::Io {
            operation: "run git hash-object".into(),
            source,
        })?;
    let copied = io::copy(reader, &mut child.stdin.take().expect("piped stdin"));
    let output = child
        .wait_with_output()
        .map_err(|source| CheckpointError::Io {
            operation: "wait for git hash-object".into(),
            source,
        })?;
    repository.identity.verify()?;
    let output = git_process::check("hash-object --no-filters -w --stdin".into(), output)?;
    copied.map_err(|source| CheckpointError::Io {
        operation: "read workspace file".into(),
        source,
    })?;
    git_process::object_id(&output)
}
