//! Read a small regular file below a pinned folder: one name at a time
//! relative to the folder's handle, never following a reparse point, and
//! refused when it changed while read.
use super::{WorkingFile, validate};
use crate::{
    CheckpointError, Result,
    pinned_folder::{self, EntryKind, OpenError},
};
use std::{fs::File, io, path::Path};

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
        OpenError::Reparse(_) | OpenError::IsDirectory => CheckpointError::Unsupported(
            "A folder, link or special file has no line preview".into(),
        ),
        OpenError::Io(source) => fail(source),
    }
}

/// The file at the workspace-relative `path` below `root`, or `None` when it
/// is larger than `limit` bytes.
pub(crate) fn read(root: &File, path: &Path, limit: usize) -> Result<Option<WorkingFile>> {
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
    let leaf = parts.last().unwrap().as_os_str();
    Ok(pinned_folder::read_file(&parent, leaf, limit)
        .map_err(open_error)?
        .map(|bytes| WorkingFile {
            bytes,
            mode: 0o100644,
        }))
}
