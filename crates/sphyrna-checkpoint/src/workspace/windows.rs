//! Read one selected workspace entry for a Turn checkpoint through pinned,
//! no-follow handles (platform seam 8, on Windows): one name at a time from
//! the workspace root the operation keeps pinned, never through a reparse
//! point, and refused when it changed while read.
//!
//! A regular file is read as its raw bytes, recorded without an executable
//! bit, which Windows does not have. A junction, symbolic link or mount point
//! is recorded as a link whose content is its target, and never entered, as
//! a symbolic link is on Unix. Each handle is opened with every kind of
//! sharing and closed once the entry is read: a writer, renamer or deleter
//! of the entry is never refused, and a change shows when the entry is
//! looked at again. A file another program holds open without read sharing,
//! or locks, cannot be read: the capture fails at once rather than wait.
use super::DirectoryEntry;
use crate::{
    CheckpointError, GitRepository, Result,
    pinned_folder::{self, EntryKind, OpenError},
};
use std::{
    io,
    path::{Component, Path},
};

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
            .is_some_and(|component| component.as_os_str().eq_ignore_ascii_case(".git"))
    {
        return Err(CheckpointError::Invalid(format!(
            "Unsafe Git path: {}",
            path.display()
        )));
    }
    let changed = || {
        CheckpointError::WorkspaceChanged(format!(
            "File changed while capturing: {}",
            path.display()
        ))
    };
    let failure = |action: &str, source: io::Error| CheckpointError::Io {
        operation: format!("{action} {}", path.display()),
        source,
    };
    let root = repository.identity.pinned_root()?;
    let mut folder = root
        .try_clone()
        .map_err(|source| failure("open workspace for", source))?;
    for component in &components[..components.len() - 1] {
        folder = match pinned_folder::open_entry(&folder, component.as_os_str()) {
            Ok((inner, EntryKind::Directory)) => inner,
            // Gone, or a file now: the path is not there, as on Unix.
            Ok((_, EntryKind::File)) | Err(OpenError::Missing) => return Ok(None),
            Ok(_) => return Err(changed()),
            Err(error) => return Err(open_failure(error, path)),
        };
    }
    let leaf = components.last().unwrap().as_os_str();
    let (mut entry, kind) = match pinned_folder::open_entry(&folder, leaf) {
        Ok(opened) => opened,
        Err(OpenError::Missing) => return Ok(None),
        Err(error) => return Err(open_failure(error, path)),
    };
    let inspect = |source| failure("inspect", source);
    let before = pinned_folder::stamp(&entry).map_err(inspect)?;
    // A read can fail where opening did not: a range another program locked.
    let named = |error| match error {
        CheckpointError::Io { operation, source } => CheckpointError::Io {
            operation: format!("{operation} {}", path.display()),
            source,
        },
        error => error,
    };
    let captured = match kind {
        EntryKind::File => (0o100644, read(&mut entry).map_err(named)?),
        EntryKind::Link => {
            let target = pinned_folder::link_target(&entry)
                .map_err(|source| failure("read link", source))?;
            (0o120000, read(&mut &target[..])?)
        }
        EntryKind::Directory if directory_entry == DirectoryEntry::Absent => return Ok(None),
        EntryKind::Directory | EntryKind::Other => {
            return Err(CheckpointError::Unsupported(format!(
                "Cannot capture non-file workspace entry {}",
                path.display()
            )));
        }
    };
    // Unchanged while it was read, and its name still names it.
    if pinned_folder::stamp(&entry).map_err(inspect)? != before {
        return Err(changed());
    }
    drop(entry);
    match pinned_folder::open_entry(&folder, leaf) {
        Ok((again, again_kind))
            if again_kind == kind && pinned_folder::stamp(&again).map_err(inspect)? == before =>
        {
            Ok(Some(captured))
        }
        Ok(_) | Err(OpenError::Missing) => Err(changed()),
        Err(error) => Err(open_failure(error, path)),
    }
}

fn open_failure(error: OpenError, path: &Path) -> CheckpointError {
    match error {
        OpenError::Io(source) => CheckpointError::Io {
            operation: format!("open {}", path.display()),
            source,
        },
        OpenError::Refused => {
            CheckpointError::Invalid(format!("Unsafe Git path: {}", path.display()))
        }
        _ => CheckpointError::WorkspaceChanged(format!(
            "File changed while capturing: {}",
            path.display()
        )),
    }
}
