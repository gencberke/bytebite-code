//! Workspace folders for the Changes read on pinned folders (platform seam
//! 8): a folder is opened by walking from its volume root without following
//! a reparse point and held without delete sharing, so neither it nor a
//! parent can be renamed or replaced while the read holds it. A folder is
//! identified by its volume and file id.
use crate::pinned_folder::{self, EntryKind, FileIdentity, PinnedFolder};
use std::{
    fs::File,
    path::{Component, Path, PathBuf},
};

pub(super) type Identity = FileIdentity;

pub(super) fn open_directory(path: &Path) -> std::io::Result<File> {
    PinnedFolder::open(path).map(PinnedFolder::into_handle)
}

/// The identity of the open entry `file`; `None` when it is not a folder.
pub(super) fn folder_identity(file: &File) -> std::io::Result<Option<Identity>> {
    if pinned_folder::kind(file)? != EntryKind::Directory {
        return Ok(None);
    }
    pinned_folder::identity(file).map(Some)
}

/// The identity of what `path` names, without following its last name.
pub(super) fn path_identity(path: &Path) -> std::io::Result<Identity> {
    pinned_folder::status(path).map(|(_, identity)| identity)
}

/// The worktree folder `git rev-parse --show-toplevel` prints with forward
/// slashes, in the spelling the workspace path has, so that one is a prefix
/// of the other.
pub(super) fn worktree_root(printed: &str) -> std::io::Result<PathBuf> {
    bytebite_code_contracts::path_spelling::canonical(printed)
}

/// The workspace-relative `scope` as a Git pathspec, joined with `/`.
pub(super) fn pathspec(scope: &Path) -> Option<String> {
    let mut names = Vec::new();
    for part in scope.components() {
        let Component::Normal(name) = part else {
            return None;
        };
        names.push(name.to_str()?);
    }
    Some(names.join("/"))
}
