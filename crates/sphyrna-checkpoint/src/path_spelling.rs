//! Resolve selected Git paths to their materialized directory-entry spelling.
use crate::{CheckpointError, GitRepository, Result};
use rustix::fs::Dir;
use std::{
    collections::BTreeMap,
    ffi::{CString, OsString},
    fs::File,
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::ffi::{OsStrExt, OsStringExt},
    },
    path::{Component, Path, PathBuf},
};

pub(crate) struct PathSpellings<'a> {
    repository: &'a GitRepository,
    directories: BTreeMap<PathBuf, Vec<OsString>>,
}

fn failure(action: &str, path: &Path, source: impl Into<io::Error>) -> CheckpointError {
    CheckpointError::Io {
        operation: format!("{action} {}", path.display()),
        source: source.into(),
    }
}

fn stat(directory: &File, name: &CString, path: &Path) -> Result<Option<libc::stat>> {
    // SAFETY: the directory and C string are valid, and fstatat does not follow
    // the entry if it is a symlink.
    let mut metadata: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::fstatat(
            directory.as_raw_fd(),
            name.as_ptr(),
            &mut metadata,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } == 0
    {
        return Ok(Some(metadata));
    }
    let source = io::Error::last_os_error();
    if source.kind() == io::ErrorKind::NotFound {
        Ok(None)
    } else {
        Err(failure("inspect workspace entry", path, source))
    }
}

fn same_entry(left: &libc::stat, right: &libc::stat) -> bool {
    left.st_dev == right.st_dev
        && left.st_ino == right.st_ino
        && left.st_mode & libc::S_IFMT == right.st_mode & libc::S_IFMT
}

fn unresolved(
    mut physical: PathBuf,
    remaining: &[Component<'_>],
    tracked: bool,
) -> Option<Vec<u8>> {
    if !tracked {
        return None;
    }
    for component in remaining {
        physical.push(component.as_os_str());
    }
    Some(physical.into_os_string().into_vec())
}

impl<'a> PathSpellings<'a> {
    pub(crate) fn new(repository: &'a GitRepository) -> Self {
        Self {
            repository,
            directories: BTreeMap::new(),
        }
    }

    fn names(&mut self, directory: &File, relative: &Path) -> Result<&[OsString]> {
        if !self.directories.contains_key(relative) {
            let mut entries = Dir::read_from(directory)
                .map_err(|source| failure("read workspace directory", relative, source))?;
            let mut names = Vec::new();
            while let Some(entry) = entries.read() {
                crate::turn_budget::visit()?;
                let entry = entry
                    .map_err(|source| failure("read workspace directory", relative, source))?;
                let name = entry.file_name().to_bytes();
                if name != b"." && name != b".." {
                    names.push(OsString::from_vec(name.to_vec()));
                }
            }
            names.sort_unstable();
            self.directories.insert(relative.to_path_buf(), names);
        }
        Ok(&self.directories.get(relative).expect("directory cached")[..])
    }

    pub(crate) fn resolve(&mut self, path: &[u8], tracked: bool) -> Result<Option<Vec<u8>>> {
        let path = PathBuf::from(OsString::from_vec(path.to_vec()));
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
        self.repository.identity.verify()?;
        let mut directory = self
            .repository
            .identity
            .root_fd
            .try_clone()
            .map_err(|source| failure("open workspace", &path, source))?;
        let mut physical = PathBuf::new();
        for (position, component) in components.iter().enumerate() {
            crate::turn_budget::visit()?;
            let requested = component.as_os_str().as_bytes();
            let requested_name = CString::new(requested)
                .map_err(|_| CheckpointError::Invalid("Invalid NUL in Git path".into()))?;
            let Some(requested_stat) = stat(&directory, &requested_name, &path)? else {
                return Ok(unresolved(physical, &components[position..], tracked));
            };
            let names = self.names(&directory, &physical)?;
            let spelling = if let Ok(exact) =
                names.binary_search_by(|name| name.as_bytes().cmp(requested))
            {
                names[exact].clone()
            } else {
                let mut matches = Vec::new();
                for name in names {
                    crate::turn_budget::visit()?;
                    let candidate = CString::new(name.as_bytes())
                        .map_err(|_| CheckpointError::Invalid("Invalid directory entry".into()))?;
                    let current = stat(&directory, &candidate, &path)?.ok_or_else(|| {
                        CheckpointError::WorkspaceChanged(format!(
                            "Workspace entry changed while resolving {}",
                            path.display()
                        ))
                    })?;
                    if same_entry(&requested_stat, &current) {
                        matches.push(name.clone());
                    }
                }
                let case_matches: Vec<_> = matches
                    .iter()
                    .filter(|name| name.as_bytes().eq_ignore_ascii_case(requested))
                    .collect();
                if case_matches.len() == 1 {
                    case_matches[0].clone()
                } else if matches.len() == 1 {
                    matches.remove(0)
                } else {
                    return Err(CheckpointError::WorkspaceChanged(format!(
                        "Cannot determine the physical spelling of {}",
                        path.display()
                    )));
                }
            };
            let spelling_name = CString::new(spelling.as_bytes())
                .map_err(|_| CheckpointError::Invalid("Invalid directory entry".into()))?;
            let actual_stat = stat(&directory, &spelling_name, &path)?.ok_or_else(|| {
                CheckpointError::WorkspaceChanged(format!(
                    "Workspace entry changed while resolving {}",
                    path.display()
                ))
            })?;
            if !same_entry(&requested_stat, &actual_stat) {
                return Err(CheckpointError::WorkspaceChanged(format!(
                    "Workspace entry changed while resolving {}",
                    path.display()
                )));
            }
            physical.push(&spelling);
            if position + 1 < components.len() {
                if actual_stat.st_mode & libc::S_IFMT != libc::S_IFDIR {
                    return Ok(unresolved(physical, &components[position + 1..], tracked));
                }
                // SAFETY: spelling_name and the parent directory are live;
                // O_NOFOLLOW prevents traversal through a symlink.
                let fd = unsafe {
                    libc::openat(
                        directory.as_raw_fd(),
                        spelling_name.as_ptr(),
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                    )
                };
                if fd < 0 {
                    let source = io::Error::last_os_error();
                    if matches!(source.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR)) {
                        return Ok(unresolved(physical, &components[position + 1..], tracked));
                    }
                    return Err(failure("open workspace directory", &physical, source));
                }
                directory = unsafe { File::from_raw_fd(fd) };
            }
        }
        Ok(Some(physical.into_os_string().into_vec()))
    }
}
