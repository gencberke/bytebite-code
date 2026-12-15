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
            fd::AsRawFd,
            unix::{ffi::OsStrExt, fs::MetadataExt},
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

    struct Entry {
        path: PathBuf,
        directory: bool,
        tracked: bool,
        parent_ignored: bool,
        identity: (u64, u64),
    }

    impl Entry {
        fn ignore_path(&self) -> Vec<u8> {
            // A leading ./ also makes paths beginning with ':' literal.
            let mut path = b"./".to_vec();
            path.extend_from_slice(self.path.as_os_str().as_bytes());
            if self.directory {
                path.push(b'/');
            }
            path
        }
    }

    fn scan(
        repository: &GitRepository,
        directory: &File,
        relative: &Path,
        tracked: &BTreeSet<&[u8]>,
        parent_ignored: bool,
        pending: &mut Vec<Entry>,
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
            let kind = stat.st_mode & libc::S_IFMT;
            if !matches!(kind, libc::S_IFREG | libc::S_IFLNK) {
                let directory = kind == libc::S_IFDIR;
                pending.push(Entry {
                    path,
                    directory,
                    tracked: if directory {
                        tracked_descendant
                    } else {
                        tracked_exact
                    },
                    parent_ignored,
                    identity: (stat.st_dev as u64, stat.st_ino),
                });
            }
        }
        Ok(())
    }

    fn open_directory(root: &File, entry: &Entry) -> Result<File> {
        use rustix::fs::{Mode, OFlags, openat};
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut components = entry.path.components();
        let first = components.next().expect("non-root directory");
        let failure = |source: std::io::Error| CheckpointError::Io {
            operation: format!("open workspace directory {}", entry.path.display()),
            source,
        };
        let mut directory = File::from(
            openat(root, first.as_os_str(), flags, Mode::empty())
                .map_err(|source| failure(source.into()))?,
        );
        for component in components {
            crate::turn_budget::visit()?;
            directory = File::from(
                openat(&directory, component.as_os_str(), flags, Mode::empty())
                    .map_err(|source| failure(source.into()))?,
            );
        }
        let metadata = directory.metadata().map_err(failure)?;
        if (metadata.dev(), metadata.ino()) != entry.identity {
            return Err(CheckpointError::WorkspaceChanged(format!(
                "Directory changed while capturing: {}",
                entry.path.display()
            )));
        }
        Ok(directory)
    }

    repository.identity.verify()?;
    let root = &repository.identity.root_fd;
    let tracked = tracked.iter().copied().collect();
    let mut pending = Vec::new();
    scan(
        repository,
        root,
        Path::new(""),
        &tracked,
        false,
        &mut pending,
    )?;
    while !pending.is_empty() {
        let mut input = Vec::new();
        if ignored == IgnoredFiles::RespectGitExcludes {
            for entry in &pending {
                if !entry.parent_ignored && (entry.directory || !entry.tracked) {
                    input.extend(entry.ignore_path());
                    input.push(0);
                }
            }
        }
        let excluded = if input.is_empty() {
            BTreeSet::new()
        } else {
            git_process::ignored_paths(repository, index, input)?
        };
        let mut children = Vec::new();
        for entry in pending {
            let excluded = entry.parent_ignored || excluded.contains(&entry.ignore_path());
            if excluded && !entry.tracked {
                continue;
            }
            if !entry.directory {
                return Err(CheckpointError::Unsupported(format!(
                    "Cannot capture non-file workspace entry {}",
                    entry.path.display()
                )));
            }
            let directory = open_directory(root, &entry)?;
            scan(
                repository,
                &directory,
                &entry.path,
                &tracked,
                excluded,
                &mut children,
            )?;
        }
        pending = children;
    }
    repository.identity.verify()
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
