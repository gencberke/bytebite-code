//! Resolve selected Git paths to their materialized directory-entry spelling.
use crate::{CheckpointError, GitRepository, Result, working_file::Stamp};
use rustix::fs::{Dir, FileType};
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString, OsString},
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
    directories: BTreeMap<PathBuf, Vec<Listed>>,
    /// The folders of the last resolved path, outermost first. Git lists the
    /// paths of a folder together, so each folder is opened once, not again
    /// for every file below it.
    opened: Vec<Opened>,
}

/// One child of a listed folder, as the listing gives it.
#[derive(Clone)]
pub(crate) struct Listed {
    pub(crate) name: OsString,
    pub(crate) kind: FileType,
}

struct Opened {
    requested: OsString,
    physical: PathBuf,
    directory: File,
}

fn failure(action: &str, path: &Path, source: impl Into<io::Error>) -> CheckpointError {
    CheckpointError::Io {
        operation: format!("{action} {}", path.display()),
        source: source.into(),
    }
}

fn stat(directory: &File, name: &CStr, path: &Path) -> Result<Option<libc::stat>> {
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

fn open_folder(parent: &File, name: &CString) -> io::Result<File> {
    // SAFETY: the name and the parent directory are live; O_NOFOLLOW prevents
    // traversal through a symlink. A successful open is owned by the result.
    unsafe {
        let fd = libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        );
        if fd < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(File::from_raw_fd(fd))
        }
    }
}

fn same_entry(left: &libc::stat, right: &libc::stat) -> bool {
    left.st_dev == right.st_dev
        && left.st_ino == right.st_ino
        && left.st_mode & libc::S_IFMT == right.st_mode & libc::S_IFMT
}

fn unresolved(mut physical: PathBuf, remaining: &[Component<'_>]) -> (Vec<u8>, Option<Stamp>) {
    for component in remaining {
        physical.push(component.as_os_str());
    }
    (physical.into_os_string().into_vec(), None)
}

impl<'a> PathSpellings<'a> {
    pub(crate) fn new(repository: &'a GitRepository) -> Self {
        Self {
            repository,
            directories: BTreeMap::new(),
            opened: Vec::new(),
        }
    }

    /// The children of an open folder by name, listed once per capture.
    fn list<'d>(
        directories: &'d mut BTreeMap<PathBuf, Vec<Listed>>,
        directory: &File,
        relative: &Path,
    ) -> Result<&'d [Listed]> {
        if !directories.contains_key(relative) {
            let unread = |source| failure("read workspace directory", relative, source);
            let mut entries = Dir::read_from(directory).map_err(unread)?;
            let mut listed = Vec::new();
            while let Some(entry) = entries.read() {
                crate::turn_budget::visit()?;
                let entry = entry.map_err(unread)?;
                let name = entry.file_name();
                if matches!(name.to_bytes(), b"." | b"..") {
                    continue;
                }
                let mut kind = entry.file_type();
                // Some file systems leave the kind out of a listing.
                if kind == FileType::Unknown {
                    let Some(found) = stat(directory, name, relative)? else {
                        continue;
                    };
                    kind = FileType::from_raw_mode(found.st_mode);
                }
                listed.push(Listed {
                    name: OsString::from_vec(name.to_bytes().to_vec()),
                    kind,
                });
            }
            listed.sort_unstable_by(|left, right| left.name.cmp(&right.name));
            directories.insert(relative.to_path_buf(), listed);
        }
        Ok(&directories.get(relative).expect("directory cached")[..])
    }

    /// The children of the folder at `relative`, a physical path from the
    /// workspace root whose folders are entered without following a link.
    pub(crate) fn children(&mut self, relative: &Path) -> Result<Vec<Listed>> {
        if let Some(listed) = self.directories.get(relative) {
            return Ok(listed.clone());
        }
        self.enter(relative)?;
        let directory = self
            .opened
            .last()
            .map_or(&self.repository.identity.root_fd, |folder| {
                &folder.directory
            });
        Self::list(&mut self.directories, directory, relative).map(<[Listed]>::to_vec)
    }

    /// Whether the folder at `relative` has an entry the file system takes
    /// for `name`, in whatever spelling.
    pub(crate) fn answers_to(
        &mut self,
        relative: &Path,
        name: &CStr,
    ) -> Result<Option<(libc::dev_t, libc::ino_t)>> {
        self.enter(relative)?;
        Ok(stat(self.folder(), name, relative)?.map(|found| (found.st_dev, found.st_ino)))
    }

    /// The innermost open folder.
    fn folder(&self) -> &File {
        self.opened
            .last()
            .map_or(&self.repository.identity.root_fd, |folder| {
                &folder.directory
            })
    }

    /// Open the folder at the physical path `relative`.
    fn enter(&mut self, relative: &Path) -> Result<()> {
        let shared = self
            .opened
            .iter()
            .zip(relative.components())
            .take_while(|(opened, component)| opened.requested == component.as_os_str())
            .count();
        self.opened.truncate(shared);
        for component in relative.components().skip(shared) {
            crate::turn_budget::visit()?;
            let name = CString::new(component.as_os_str().as_bytes())
                .map_err(|_| CheckpointError::Invalid("Invalid directory entry".into()))?;
            let directory = open_folder(self.folder(), &name)
                .map_err(|source| failure("open workspace directory", relative, source))?;
            let physical = self
                .opened
                .last()
                .map_or_else(PathBuf::new, |folder| folder.physical.clone())
                .join(component);
            self.opened.push(Opened {
                requested: component.as_os_str().to_owned(),
                physical,
                directory,
            });
        }
        Ok(())
    }

    /// The folder holding the physical path `path`, unless it is gone.
    pub(crate) fn parent(&mut self, path: &Path) -> Result<Option<&File>> {
        match self.enter(path.parent().unwrap_or(Path::new(""))) {
            Ok(()) => Ok(Some(self.folder())),
            Err(CheckpointError::Io { source, .. })
                if matches!(source.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR)) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// The path in its spelling on disk, and whether it is there.
    pub(crate) fn resolve(&mut self, path: &[u8]) -> Result<(Vec<u8>, bool)> {
        self.look(path)
            .map(|(physical, stamp)| (physical, stamp.is_some()))
    }

    /// The path in its spelling on disk, and its metadata when it is there.
    pub(crate) fn look(&mut self, path: &[u8]) -> Result<(Vec<u8>, Option<Stamp>)> {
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
        if !crate::turn_budget::active() {
            self.repository.identity.verify()?;
        }
        let Self {
            repository,
            directories,
            opened,
        } = self;
        let folders = components.len() - 1;
        let shared = opened
            .iter()
            .zip(&components[..folders])
            .take_while(|(opened, component)| opened.requested == component.as_os_str())
            .count();
        opened.truncate(shared);
        let mut physical = opened
            .last()
            .map_or_else(PathBuf::new, |folder| folder.physical.clone());
        for (position, component) in components.iter().enumerate().skip(shared) {
            let directory = opened
                .last()
                .map_or(&repository.identity.root_fd, |folder| &folder.directory);
            let requested = component.as_os_str().as_bytes();
            let requested_name = CString::new(requested)
                .map_err(|_| CheckpointError::Invalid("Invalid NUL in Git path".into()))?;
            let Some(requested_stat) = stat(directory, &requested_name, &path)? else {
                return Ok(unresolved(physical, &components[position..]));
            };
            let names = Self::list(directories, directory, &physical)?;
            // A listed name is its own spelling, and has just been inspected.
            let exact = names
                .binary_search_by(|listed| listed.name.as_bytes().cmp(requested))
                .is_ok();
            let spelling = if exact {
                component.as_os_str().to_owned()
            } else {
                let mut matches = Vec::new();
                for Listed { name, .. } in names {
                    crate::turn_budget::visit()?;
                    let candidate = CString::new(name.as_bytes())
                        .map_err(|_| CheckpointError::Invalid("Invalid directory entry".into()))?;
                    let current = stat(directory, &candidate, &path)?.ok_or_else(|| {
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
            let actual_stat = if exact {
                requested_stat
            } else {
                stat(directory, &spelling_name, &path)?.ok_or_else(|| {
                    CheckpointError::WorkspaceChanged(format!(
                        "Workspace entry changed while resolving {}",
                        path.display()
                    ))
                })?
            };
            if !same_entry(&requested_stat, &actual_stat) {
                return Err(CheckpointError::WorkspaceChanged(format!(
                    "Workspace entry changed while resolving {}",
                    path.display()
                )));
            }
            physical.push(&spelling);
            if position == folders {
                let stamp = Stamp::of(&actual_stat);
                return Ok((physical.into_os_string().into_vec(), Some(stamp)));
            }
            crate::turn_budget::visit()?;
            if actual_stat.st_mode & libc::S_IFMT != libc::S_IFDIR {
                return Ok(unresolved(physical, &components[position + 1..]));
            }
            let entered = match open_folder(directory, &spelling_name) {
                Ok(entered) => entered,
                Err(source)
                    if matches!(source.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR)) =>
                {
                    return Ok(unresolved(physical, &components[position + 1..]));
                }
                Err(source) => {
                    return Err(failure("open workspace directory", &physical, source));
                }
            };
            opened.push(Opened {
                requested: component.as_os_str().to_owned(),
                physical: physical.clone(),
                directory: entered,
            });
        }
        unreachable!("the last component returns")
    }
}
