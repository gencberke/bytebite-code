//! The workspace tree on descriptors: each entry is reached by `openat`
//! relative to its parent, never following a symlink.
use super::{EntryRevision, WorkspaceEntryError, WorkspaceIdentity};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags, Stat};
use std::{
    ffi::OsStr,
    fs::{File, Metadata},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    time::Instant,
};

use WorkspaceEntryError as Error;
type Result<T> = std::result::Result<T, Error>;

impl EntryRevision {
    fn new(metadata: &Metadata) -> Self {
        Self([
            metadata.dev().into(),
            metadata.ino().into(),
            metadata.len().into(),
            metadata.mtime().into(),
            metadata.mtime_nsec().into(),
            metadata.ctime().into(),
            metadata.ctime_nsec().into(),
            metadata.mode().into(),
        ])
    }
}

pub struct OpenWorkspace {
    path: PathBuf,
    root: File,
}

pub struct OpenWorkspaceEntry {
    pub file: File,
    pub revision: EntryRevision,
    pub size: u64,
}

impl OpenWorkspaceEntry {
    pub fn has_child(&self, name: &str) -> Result<bool> {
        let mut parts = Path::new(name).components();
        if parts.next() != Some(Component::Normal(OsStr::new(name))) || parts.next().is_some() {
            return Err(Error::Io);
        }
        match fs::statat(&self.file, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(true),
            Err(rustix::io::Errno::NOENT) => Ok(false),
            Err(error) => Err(io(error)),
        }
    }
}

fn io(error: rustix::io::Errno) -> Error {
    match error {
        rustix::io::Errno::NOENT => Error::Missing,
        rustix::io::Errno::LOOP => Error::Symlink,
        rustix::io::Errno::NOTDIR => Error::NotDirectory,
        _ => Error::Io,
    }
}

const NO_FOLLOW: OFlags = OFlags::NOFOLLOW
    .union(OFlags::CLOEXEC)
    .union(OFlags::NONBLOCK);

fn same_node(before: &Stat, after: &Metadata) -> bool {
    before.st_dev as i128 == i128::from(after.dev())
        && before.st_ino as i128 == i128::from(after.ino())
}

fn open_child(parent: &File, name: &OsStr, directory: bool) -> Result<File> {
    let before = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
    let kind = FileType::from_raw_mode(before.st_mode as _);
    let flags = match (kind, directory) {
        (FileType::Symlink, _) => return Err(Error::Symlink),
        (FileType::Directory, false) => return Err(Error::IsDirectory),
        (FileType::Directory, true) => OFlags::DIRECTORY,
        (_, true) => return Err(Error::NotDirectory),
        (FileType::RegularFile, false) => OFlags::empty(),
        _ => return Err(Error::Special),
    };
    let file = File::from(
        fs::openat(
            parent,
            name,
            NO_FOLLOW | OFlags::RDONLY | flags,
            Mode::empty(),
        )
        .map_err(io)?,
    );
    let after = file.metadata().map_err(|_| Error::Io)?;
    if !same_node(&before, &after)
        || if directory {
            !after.is_dir()
        } else {
            !after.is_file()
        }
    {
        return Err(Error::Changed);
    }
    Ok(file)
}

fn open_root(path: &Path) -> Result<File> {
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err(Error::Unavailable);
    }
    let mut root = File::open("/").map_err(|_| Error::Unavailable)?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(Error::Unavailable);
        };
        root = open_child(&root, name, true).map_err(|_| Error::Unavailable)?;
    }
    Ok(root)
}

impl OpenWorkspace {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            path: path.to_owned(),
            root: open_root(path)?,
        })
    }

    pub fn identity(&self) -> Result<WorkspaceIdentity> {
        let metadata = self.root.metadata().map_err(|_| Error::Unavailable)?;
        Ok(WorkspaceIdentity((metadata.dev(), metadata.ino())))
    }

    pub fn verify(&self) -> Result<()> {
        let current = Self::open(&self.path)?;
        if current.identity()? != self.identity()? {
            return Err(Error::Unavailable);
        }
        Ok(())
    }

    pub fn entry(&self, path: &Path, directory: bool) -> Result<OpenWorkspaceEntry> {
        let mut file = self.root.try_clone().map_err(|_| Error::Io)?;
        let mut parts = path.components().peekable();
        if !directory && parts.peek().is_none() {
            return Err(Error::IsDirectory);
        }
        while let Some(part) = parts.next() {
            let Component::Normal(name) = part else {
                return Err(Error::Io);
            };
            if name
                .to_str()
                .is_none_or(|name| name.eq_ignore_ascii_case(".git"))
            {
                return Err(Error::Io);
            }
            file = open_child(&file, name, directory || parts.peek().is_some())?;
        }
        let metadata = file.metadata().map_err(|_| Error::Io)?;
        Ok(OpenWorkspaceEntry {
            file,
            revision: EntryRevision::new(&metadata),
            size: metadata.len(),
        })
    }

    pub fn verify_entry(
        &self,
        path: &Path,
        directory: bool,
        entry: &OpenWorkspaceEntry,
    ) -> Result<()> {
        self.verify()?;
        let reopened = self.entry(path, directory).map_err(|_| Error::Changed)?;
        if reopened.revision != entry.revision
            || EntryRevision::new(&entry.file.metadata().map_err(|_| Error::Io)?) != entry.revision
        {
            return Err(Error::Changed);
        }
        self.verify()
    }

    pub(super) fn git_root(&self) -> (&Path, &File) {
        (&self.path, &self.root)
    }
}

pub fn walk_directory(
    entry: &OpenWorkspaceEntry,
    deadline: Instant,
    mut push: impl FnMut(&str, bytebite_code_contracts::WorkspaceDirectoryEntryKind) -> Result<()>,
) -> Result<()> {
    entry.walk_directory_entries(deadline, |item| {
        let (name, kind) = item.ok_or(Error::Io)?;
        push(name, kind)
    })
}

impl OpenWorkspaceEntry {
    /// Report a non-Unicode name as None so discovery can count and skip it.
    pub fn walk_directory_entries(
        &self,
        deadline: Instant,
        mut push: impl FnMut(
            Option<(&str, bytebite_code_contracts::WorkspaceDirectoryEntryKind)>,
        ) -> Result<()>,
    ) -> Result<()> {
        use bytebite_code_contracts::WorkspaceDirectoryEntryKind as Kind;
        let directory = Dir::read_from(&self.file).map_err(io)?;
        let mut count = 0;
        for item in directory {
            if Instant::now() >= deadline {
                return Err(Error::TimedOut);
            }
            let item = item.map_err(io)?;
            let bytes = item.file_name().to_bytes();
            if matches!(bytes, b"." | b"..") {
                continue;
            }
            count += 1;
            if count > 100_000 {
                return Err(Error::Limit);
            }
            if bytes.eq_ignore_ascii_case(b".git") {
                continue;
            }
            // A lossy spelling would identify a different path.
            let Ok(name) = item.file_name().to_str() else {
                push(None)?;
                continue;
            };
            let kind = if item.file_type() == FileType::Unknown {
                FileType::from_raw_mode(
                    fs::statat(&self.file, item.file_name(), AtFlags::SYMLINK_NOFOLLOW)
                        .map_err(io)?
                        .st_mode as _,
                )
            } else {
                item.file_type()
            };
            let kind = match kind {
                FileType::Directory => Kind::Directory,
                FileType::RegularFile => Kind::File,
                FileType::Symlink => Kind::Symlink,
                _ => Kind::Other,
            };
            push(Some((name, kind)))?;
        }
        Ok(())
    }
}
