use crate::{CheckpointError, GitRepository, IgnoredFiles, Result};
use std::path::Path;

// Git silently omits some special files from `ls-files --others`. Detect them
// separately, without following symlink directories or walking ignored trees.
#[cfg(unix)]
pub(crate) fn check(
    repository: &GitRepository,
    index: &Path,
    ignored: IgnoredFiles,
    tracked: &[&[u8]],
) -> Result<()> {
    use crate::git_process;
    use rustix::fs::Dir;
    use std::{
        collections::BTreeSet,
        ffi::OsStr,
        fs::File,
        io,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
        path::{Path, PathBuf},
    };

    fn selected(path: &Path, tracked: &BTreeSet<&[u8]>) -> (bool, bool) {
        let bytes = path.as_os_str().as_bytes();
        let exact = tracked.contains(bytes);
        let mut prefix = bytes.to_vec();
        prefix.push(b'/');
        let descendant = tracked
            .range::<[u8], _>((
                std::ops::Bound::Included(prefix.as_slice()),
                std::ops::Bound::Unbounded,
            ))
            .next()
            .is_some_and(|candidate| candidate.starts_with(&prefix));
        (exact, descendant)
    }

    fn walk(
        repository: &GitRepository,
        index: &Path,
        directory: &File,
        relative: &Path,
        ignored: IgnoredFiles,
        tracked: &BTreeSet<&[u8]>,
        parent_ignored: bool,
    ) -> Result<()> {
        // Ask the filesystem for `.git` rather than folding names ourselves:
        // a differently cased entry is an alias only on filesystems that say so.
        // SAFETY: directory is live and the marker and stat buffer are valid.
        let mut git_marker: libc::stat = unsafe { std::mem::zeroed() };
        let marker_exists = unsafe {
            libc::fstatat(
                directory.as_raw_fd(),
                c".git".as_ptr(),
                &mut git_marker,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        } == 0;
        if marker_exists && !relative.as_os_str().is_empty() {
            return Err(CheckpointError::Unsupported(format!(
                "Cannot capture a nested Git repository: {}",
                relative.display()
            )));
        }
        if !marker_exists {
            let source = io::Error::last_os_error();
            if source.kind() != io::ErrorKind::NotFound {
                return Err(CheckpointError::Io {
                    operation: format!("inspect Git marker {}", relative.display()),
                    source,
                });
            }
        }
        let mut entries = Dir::read_from(directory).map_err(|source| CheckpointError::Io {
            operation: format!(
                "read directory {}",
                repository.root.join(relative).display()
            ),
            source: source.into(),
        })?;
        if crate::turn_budget::active() && relative.components().count() > 64 {
            return Err(crate::turn_budget::limit("directory depth"));
        }
        while let Some(entry) = entries.read() {
            crate::turn_budget::visit()?;
            let entry = entry.map_err(|source| CheckpointError::Io {
                operation: format!(
                    "read directory {}",
                    repository.root.join(relative).display()
                ),
                source: source.into(),
            })?;
            let name = entry.file_name();
            let bytes = name.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            if bytes == b".git" {
                if relative.as_os_str().is_empty() {
                    continue;
                }
                return Err(CheckpointError::Unsupported(format!(
                    "Cannot capture a nested Git repository: {}",
                    relative.display()
                )));
            }
            if relative.as_os_str().is_empty()
                && marker_exists
                && bytes.eq_ignore_ascii_case(b".git")
            {
                // The root marker may itself have a different physical case.
                // Skip it only if this entry and `.git` are the same inode.
                let mut entry_stat: libc::stat = unsafe { std::mem::zeroed() };
                if unsafe {
                    libc::fstatat(
                        directory.as_raw_fd(),
                        name.as_ptr(),
                        &mut entry_stat,
                        libc::AT_SYMLINK_NOFOLLOW,
                    )
                } != 0
                {
                    return Err(CheckpointError::WorkspaceChanged(
                        "Workspace Git marker changed while scanning".into(),
                    ));
                }
                if entry_stat.st_dev == git_marker.st_dev && entry_stat.st_ino == git_marker.st_ino
                {
                    continue;
                }
            }
            let path = relative.join(OsStr::from_bytes(bytes));
            let (tracked_exact, tracked_descendant) = selected(&path, tracked);
            if parent_ignored && !tracked_exact && !tracked_descendant {
                continue;
            }
            // SAFETY: the name and live directory fd remain valid for the call;
            // fstatat does not follow the entry if it is a symlink.
            let mut stat: libc::stat = unsafe { std::mem::zeroed() };
            let result = unsafe {
                libc::fstatat(
                    directory.as_raw_fd(),
                    name.as_ptr(),
                    &mut stat,
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            };
            if result < 0 {
                let source = io::Error::last_os_error();
                if source.kind() == io::ErrorKind::NotFound {
                    return Err(CheckpointError::WorkspaceChanged(format!(
                        "Workspace entry changed while capturing: {}",
                        path.display()
                    )));
                }
                return Err(CheckpointError::Io {
                    operation: format!("inspect {}", path.display()),
                    source,
                });
            }
            match stat.st_mode & libc::S_IFMT {
                libc::S_IFREG | libc::S_IFLNK => {}
                libc::S_IFDIR => {
                    let child_ignored = parent_ignored
                        || (ignored == IgnoredFiles::RespectGitExcludes
                            && git_process::ignored(repository, index, &path, true)?);
                    if child_ignored && !tracked_descendant {
                        continue;
                    }
                    // SAFETY: the live directory fd and name are valid; a
                    // successful owned fd is immediately wrapped in File.
                    let fd = unsafe {
                        libc::openat(
                            directory.as_raw_fd(),
                            name.as_ptr(),
                            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                        )
                    };
                    if fd < 0 {
                        return Err(CheckpointError::Io {
                            operation: format!("open directory {}", path.display()),
                            source: io::Error::last_os_error(),
                        });
                    }
                    let child = unsafe { File::from_raw_fd(fd) };
                    walk(
                        repository,
                        index,
                        &child,
                        &path,
                        ignored,
                        tracked,
                        child_ignored,
                    )?;
                }
                _ => {
                    if !tracked_exact
                        && (parent_ignored
                            || (ignored == IgnoredFiles::RespectGitExcludes
                                && git_process::ignored(repository, index, &path, false)?))
                    {
                        continue;
                    }
                    return Err(CheckpointError::Unsupported(format!(
                        "Cannot capture non-file workspace entry {}",
                        path.display()
                    )));
                }
            }
        }
        Ok(())
    }

    repository.identity.verify()?;
    let directory =
        repository
            .identity
            .root_fd
            .try_clone()
            .map_err(|source| CheckpointError::Io {
                operation: format!("open workspace {}", repository.root.display()),
                source,
            })?;
    walk(
        repository,
        index,
        &directory,
        &PathBuf::new(),
        ignored,
        &tracked.iter().copied().collect(),
        false,
    )
}

#[cfg(not(unix))]
pub(crate) fn check(
    _repository: &GitRepository,
    _index: &Path,
    _ignored: IgnoredFiles,
    _tracked: &[&[u8]],
) -> Result<()> {
    Err(CheckpointError::Unsupported(
        "Checkpoint capture requires Unix directory APIs".into(),
    ))
}
