//! Read untracked entries through pinned, no-follow directory descriptors.
use crate::{CheckpointError, Result};
use std::{
    ffi::CString,
    fs::File,
    io::{Error, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Component, Path},
};

fn fail(source: Error) -> CheckpointError {
    CheckpointError::Io {
        operation: "read workspace file".into(),
        source,
    }
}

pub(crate) fn validate(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        || path
            .components()
            .any(|part| part.as_os_str().as_bytes().eq_ignore_ascii_case(b".git"))
    {
        return Err(CheckpointError::Invalid(
            "Unsafe workspace path returned by Git".into(),
        ));
    }
    Ok(())
}

pub(crate) struct WorkingFile {
    pub bytes: Vec<u8>,
    pub mode: u32,
}

pub(crate) fn read(root: &File, path: &Path, limit: usize) -> Result<Option<WorkingFile>> {
    validate(path)?;
    let mut parent = root.try_clone().map_err(fail)?;
    let parts: Vec<_> = path.components().collect();
    for part in &parts[..parts.len() - 1] {
        let name = CString::new(part.as_os_str().as_bytes())
            .map_err(|_| CheckpointError::Invalid("Invalid path".into()))?;
        let fd = unsafe {
            libc::openat(
                parent.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(fail(Error::last_os_error()));
        }
        parent = unsafe { File::from_raw_fd(fd) };
    }
    let leaf = CString::new(parts.last().unwrap().as_os_str().as_bytes())
        .map_err(|_| CheckpointError::Invalid("Invalid path".into()))?;
    let mut before: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::fstatat(
            parent.as_raw_fd(),
            leaf.as_ptr(),
            &mut before,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(fail(Error::last_os_error()));
    }
    let data = match before.st_mode & libc::S_IFMT {
        libc::S_IFLNK => {
            let mut data = vec![0; limit.min(64 * 1024) + 1];
            let count = unsafe {
                libc::readlinkat(
                    parent.as_raw_fd(),
                    leaf.as_ptr(),
                    data.as_mut_ptr().cast(),
                    data.len(),
                )
            };
            if count < 0 {
                return Err(fail(Error::last_os_error()));
            }
            data.truncate(count as usize);
            data
        }
        libc::S_IFREG => {
            if before.st_size as u64 > limit as u64 {
                return Ok(None);
            }
            let fd = unsafe {
                libc::openat(
                    parent.as_raw_fd(),
                    leaf.as_ptr(),
                    libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                return Err(fail(Error::last_os_error()));
            }
            let mut file = unsafe { File::from_raw_fd(fd) };
            let start = file.metadata().map_err(fail)?;
            if !start.is_file()
                || start.dev() as i128 != before.st_dev as i128
                || start.ino() != before.st_ino
            {
                return Err(CheckpointError::WorkspaceChanged(
                    "Workspace file changed while reading".into(),
                ));
            }
            let mut bytes = Vec::new();
            file.by_ref()
                .take(limit as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(fail)?;
            let end = file.metadata().map_err(fail)?;
            if (
                start.len(),
                start.mtime(),
                start.mtime_nsec(),
                start.ctime(),
                start.ctime_nsec(),
            ) != (
                end.len(),
                end.mtime(),
                end.mtime_nsec(),
                end.ctime(),
                end.ctime_nsec(),
            ) {
                return Err(CheckpointError::WorkspaceChanged(
                    "Workspace file changed while reading".into(),
                ));
            }
            bytes
        }
        _ => {
            return Err(CheckpointError::Unsupported(
                "A folder or special file has no line preview".into(),
            ));
        }
    };
    let mut after: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::fstatat(
            parent.as_raw_fd(),
            leaf.as_ptr(),
            &mut after,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
        || (
            before.st_dev,
            before.st_ino,
            before.st_size,
            before.st_mtime,
            before.st_ctime,
            before.st_mode,
        ) != (
            after.st_dev,
            after.st_ino,
            after.st_size,
            after.st_mtime,
            after.st_ctime,
            after.st_mode,
        )
    {
        return Err(CheckpointError::WorkspaceChanged(
            "Workspace entry changed while reading".into(),
        ));
    }
    let mode = if before.st_mode & libc::S_IFMT == libc::S_IFLNK {
        0o120000
    } else if before.st_mode & 0o111 != 0 {
        0o100755
    } else {
        0o100644
    };
    Ok((data.len() <= limit).then_some(WorkingFile { bytes: data, mode }))
}
