//! Read untracked entries through pinned, no-follow directory descriptors.
//! On Windows the same items go through the handles of a pinned folder.
use crate::{CheckpointError, Result};
use std::path::{Component, Path};
#[cfg(unix)]
use std::{
    ffi::CString,
    fs::{File, Metadata},
    io::{Error, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{Stamp, diff_stamp, read, stamp};

#[cfg(unix)]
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
            .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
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

#[cfg(unix)]
/// The no-follow metadata of one workspace entry; any write changes it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Stamp([i64; 8]);

#[cfg(unix)]
impl Stamp {
    /// Casts keep every bit, so two stamps are equal only if all fields are.
    #[allow(clippy::unnecessary_cast)] // The widths differ by platform.
    pub(crate) fn of(stat: &libc::stat) -> Self {
        Self([
            stat.st_dev as i64,
            stat.st_ino as i64,
            stat.st_size as i64,
            stat.st_mtime as i64,
            stat.st_mtime_nsec as i64,
            stat.st_ctime as i64,
            stat.st_ctime_nsec as i64,
            stat.st_mode as i64,
        ])
    }

    pub(crate) fn from_fields(fields: [i64; 8]) -> Self {
        Self(fields)
    }

    pub(crate) fn fields(&self) -> &[i64; 8] {
        &self.0
    }

    pub(crate) fn device(&self) -> i64 {
        self.0[0]
    }

    pub(crate) fn size(&self) -> u64 {
        self.0[2] as u64
    }

    /// The second of the last change. Any write sets it to the present, and
    /// a program that restores the modification time cannot restore it.
    pub(crate) fn changed_seconds(&self) -> i64 {
        self.0[5]
    }

    /// The mode Git records for the entry, for a file or a symbolic link.
    pub(crate) fn git_mode(&self) -> Option<u32> {
        let mode = self.0[7] as libc::mode_t;
        match mode & libc::S_IFMT {
            libc::S_IFREG if mode & 0o111 == 0 => Some(0o100644),
            libc::S_IFREG => Some(0o100755),
            libc::S_IFLNK => Some(0o120000),
            _ => None,
        }
    }
}

#[cfg(unix)]
/// Stat an entry through pinned, no-follow directory descriptors.
pub(crate) fn stamp(root: &File, path: &Path) -> Result<Stamp> {
    let (parent, leaf) = parent_of(root, path)?;
    Ok(Stamp::of(&stat_at(&parent, &leaf)?))
}

#[cfg(unix)]
fn parent_of(root: &File, path: &Path) -> Result<(File, CString)> {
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
    Ok((parent, leaf))
}

#[cfg(unix)]
fn stat_at(parent: &File, leaf: &CString) -> Result<libc::stat> {
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::fstatat(
            parent.as_raw_fd(),
            leaf.as_ptr(),
            &mut stat,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(fail(Error::last_os_error()));
    }
    Ok(stat)
}

#[cfg(unix)]
fn open_regular(parent: &File, leaf: &CString, expected: &libc::stat) -> Result<(File, Metadata)> {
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
    let file = unsafe { File::from_raw_fd(fd) };
    let start = file.metadata().map_err(fail)?;
    if !start.is_file()
        || start.dev() as i128 != expected.st_dev as i128
        || start.ino() != expected.st_ino
    {
        return Err(CheckpointError::WorkspaceChanged(
            "Workspace file changed while reading".into(),
        ));
    }
    Ok((file, start))
}

#[cfg(unix)]
/// Verify an unstaged input is readable, has a supported type and fits the
/// file limit, then pin its identity across Git's own read. Git reads regular
/// file bodies itself, so the preview doesn't read them first.
pub(crate) fn diff_stamp(root: &File, path: &Path, limit: usize) -> Result<Option<Stamp>> {
    let (parent, leaf) = parent_of(root, path)?;
    let before = stat_at(&parent, &leaf)?;
    match before.st_mode & libc::S_IFMT {
        libc::S_IFREG => {
            if before.st_size as u64 > limit as u64 {
                return Ok(None);
            }
            open_regular(&parent, &leaf, &before)?;
        }
        libc::S_IFLNK => {
            if read(root, path, limit)?.is_none() {
                return Ok(None);
            }
        }
        _ => {
            return Err(CheckpointError::Unsupported(
                "A folder or special file has no line preview".into(),
            ));
        }
    }
    let before = Stamp::of(&before);
    if stamp(root, path).as_ref().ok() != Some(&before) {
        return Err(CheckpointError::WorkspaceChanged(
            "Workspace entry changed while reading".into(),
        ));
    }
    Ok(Some(before))
}

#[cfg(unix)]
pub(crate) fn read(root: &File, path: &Path, limit: usize) -> Result<Option<WorkingFile>> {
    let (parent, leaf) = parent_of(root, path)?;
    let before = stat_at(&parent, &leaf)?;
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
            let (mut file, start) = open_regular(&parent, &leaf, &before)?;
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
    if stat_at(&parent, &leaf).map(|after| Stamp::of(&after)).ok() != Some(Stamp::of(&before)) {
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
