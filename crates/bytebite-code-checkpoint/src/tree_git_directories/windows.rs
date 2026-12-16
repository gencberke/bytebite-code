//! Git metadata markers read through the handle of a pinned folder: one name
//! relative to it, never following a reparse point, and the name checked
//! again after the read.
use super::{Marker, changed};
use crate::{
    CheckpointError, Result,
    pinned_folder::{self, EntryKind, FileIdentity, OpenError},
};
use std::{ffi::CStr, ffi::OsStr, fs::File, io::Read};

/// A folder's or marker's identity. Not `Copy`, like the Unix node the shared
/// classification clones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node(pub(crate) FileIdentity);

const MARKER_BYTES: u64 = 65_536;

fn io(operation: &str, source: std::io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: operation.into(),
        source,
    }
}

/// The identity of `file`, which must be a folder.
pub(crate) fn node(file: &File) -> Result<Node> {
    let kind =
        pinned_folder::kind(file).map_err(|source| io("inspect repository directory", source))?;
    if kind != EntryKind::Directory {
        return Err(CheckpointError::Invalid(
            "Repository path is not a directory".into(),
        ));
    }
    pinned_folder::identity(file)
        .map(Node)
        .map_err(|source| io("inspect repository directory", source))
}

/// The entry `name` of `directory` as found. A link is recorded by its own
/// identity and never read: any link marker leaves the tree without Git
/// marks.
pub(crate) fn marker(directory: &File, name: &CStr) -> Result<Marker> {
    let name = OsStr::new(
        name.to_str()
            .map_err(|_| CheckpointError::Invalid("Invalid Git metadata name".into()))?,
    );
    let (mut file, kind) = match pinned_folder::open_entry(directory, name) {
        Ok(opened) => opened,
        Err(OpenError::Missing) => return Ok(Marker::Missing),
        Err(_) => {
            return Err(CheckpointError::WorkspaceChanged(changed(
                "Git metadata marker",
            )));
        }
    };
    let inspect = |source| io("inspect Git metadata marker", source);
    let id = pinned_folder::identity(&file).map_err(inspect)?;
    let result = match kind {
        EntryKind::Directory => Marker::Directory(Node(id)),
        EntryKind::Link => Marker::Symlink(Node(id), Vec::new()),
        EntryKind::File => {
            let before = pinned_folder::stamp(&file).map_err(inspect)?;
            let mut contents = Vec::new();
            (&mut file)
                .take(MARKER_BYTES + 1)
                .read_to_end(&mut contents)
                .map_err(|source| io("read Git metadata marker", source))?;
            if contents.len() as u64 > MARKER_BYTES {
                return Err(CheckpointError::Unsupported(
                    "Git metadata marker exceeds 64 KiB".into(),
                ));
            }
            if pinned_folder::stamp(&file).map_err(inspect)? != before {
                return Err(CheckpointError::WorkspaceChanged(changed(
                    "Git metadata marker",
                )));
            }
            Marker::File(Node(id), contents)
        }
        EntryKind::Other => {
            return Err(CheckpointError::Unsupported(
                "Git metadata marker is not a file, directory or symlink".into(),
            ));
        }
    };
    // The name still names what was read.
    match pinned_folder::open_entry(directory, name) {
        Ok((again, again_kind))
            if again_kind == kind && pinned_folder::identity(&again).ok() == Some(id) =>
        {
            Ok(result)
        }
        _ => Err(CheckpointError::WorkspaceChanged(changed(
            "Git metadata marker",
        ))),
    }
}
