//! Read a small regular file below a pinned folder: one name at a time
//! relative to the folder's handle, never following a reparse point, and
//! refused when it changed while read.
use super::{WorkingFile, validate};
use crate::{
    CheckpointError, Result,
    pinned_folder::{self, EntryKind, OpenError},
};
use std::{ffi::OsStr, fs::File, io, path::Path};

/// The no-follow metadata of one workspace entry: volume and file id, size,
/// write and change times and attributes. A write, a rename over it or a
/// replacement by a link changes it.
pub(crate) type Stamp = pinned_folder::Stamp;

fn fail(source: io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: "read workspace file".into(),
        source,
    }
}

fn open_error(error: OpenError) -> CheckpointError {
    match error {
        OpenError::Missing | OpenError::Refused => fail(io::ErrorKind::NotFound.into()),
        OpenError::Changed => {
            CheckpointError::WorkspaceChanged("Workspace file changed while reading".into())
        }
        // Unix reads a symlink's target here; a link is not read on Windows.
        OpenError::Reparse(_) | OpenError::IsDirectory => unsupported(),
        OpenError::Io(source) => fail(source),
    }
}

fn unsupported() -> CheckpointError {
    CheckpointError::Unsupported("A folder, link or special file has no line preview".into())
}

/// The folder holding the workspace-relative `path` below `root`, reached
/// one plain folder at a time, and the last name of `path`.
fn parent_of<'a>(root: &File, path: &'a Path) -> Result<(File, &'a OsStr)> {
    validate(path)?;
    let parts: Vec<_> = path.components().collect();
    let mut parent = root.try_clone().map_err(fail)?;
    for part in &parts[..parts.len() - 1] {
        let (folder, kind) =
            pinned_folder::open_entry(&parent, part.as_os_str()).map_err(open_error)?;
        if kind != EntryKind::Directory {
            return Err(fail(io::Error::new(
                io::ErrorKind::NotADirectory,
                "a parent of the file is not a plain folder",
            )));
        }
        parent = folder;
    }
    Ok((parent, parts.last().unwrap().as_os_str()))
}

/// The file at the workspace-relative `path` below `root`, or `None` when it
/// is larger than `limit` bytes.
pub(crate) fn read(root: &File, path: &Path, limit: usize) -> Result<Option<WorkingFile>> {
    let (parent, leaf) = parent_of(root, path)?;
    Ok(pinned_folder::read_file(&parent, leaf, limit)
        .map_err(open_error)?
        .map(|bytes| WorkingFile {
            bytes,
            mode: 0o100644,
        }))
}

/// The kind and no-follow metadata of the entry at `path` below `root`.
fn look(root: &File, path: &Path) -> Result<(EntryKind, Stamp)> {
    let (parent, leaf) = parent_of(root, path)?;
    let (entry, kind) = pinned_folder::open_entry(&parent, leaf).map_err(open_error)?;
    Ok((kind, pinned_folder::stamp(&entry).map_err(fail)?))
}

/// Stat an entry through pinned, no-follow folder handles.
pub(crate) fn stamp(root: &File, path: &Path) -> Result<Stamp> {
    look(root, path).map(|(_, stamp)| stamp)
}

/// Verify an unstaged input is a regular file that fits the file limit, then
/// pin its identity across Git's own read. Git for Windows enters a junction
/// as if it were a folder, so a link anywhere on the path is refused here
/// before Git can read through it.
pub(crate) fn diff_stamp(root: &File, path: &Path, limit: usize) -> Result<Option<Stamp>> {
    let (kind, before) = look(root, path)?;
    if kind != EntryKind::File {
        return Err(unsupported());
    }
    if before.size > limit as u64 {
        return Ok(None);
    }
    if stamp(root, path).as_ref().ok() != Some(&before) {
        return Err(CheckpointError::WorkspaceChanged(
            "Workspace entry changed while reading".into(),
        ));
    }
    Ok(Some(before))
}
