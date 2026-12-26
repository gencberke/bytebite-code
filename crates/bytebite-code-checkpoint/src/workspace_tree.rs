//! Descriptor-relative access to a saved workspace. Callers validate the
//! workspace and entry again before publishing the result of a read.
//!
//! The same items on each platform family (platform seam 8, "Pinned
//! workspace access"): `unix.rs` reaches entries through descriptors,
//! `windows.rs` through handles relative to a pinned folder.
use crate::{
    read_context::{self, Prepared, ReadContext},
    tree_git_directories::TreeGitDirectories,
};
use std::{collections::HashSet, time::Instant};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{OpenWorkspace, OpenWorkspaceEntry, walk_directory};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{
    OpenWorkspace, OpenWorkspaceEntry, Replacement, ReplacementError, walk_directory,
};

#[derive(Clone, Copy, Debug)]
pub enum WorkspaceEntryError {
    Unavailable,
    Missing,
    Symlink,
    NotDirectory,
    IsDirectory,
    Special,
    Changed,
    Limit,
    TimedOut,
    Io,
    /// The repository's own metadata, reached by another name (Windows: the
    /// short name `GIT~1` of `.git`).
    Restricted,
}

/// The no-follow metadata of an entry; any write or replacement changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntryRevision([i128; 8]);

impl EntryRevision {
    /// Both backends stamp the volume and file ID first. Editing another
    /// child changes folder times but not the folder the user reviewed.
    pub fn identity(&self) -> [i128; 2] {
        [self.0[0], self.0[1]]
    }
}

/// The folder a workspace path named when it was opened. Equal for the same
/// folder, wherever it was opened from, and different for any other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkspaceIdentity(Identity);

#[cfg(windows)]
impl WorkspaceIdentity {
    pub fn same_volume(self, other: Self) -> bool {
        self.0.numbers()[0] == other.0.numbers()[0]
    }
}

/// Device and inode.
#[cfg(unix)]
type Identity = (u64, u64);
/// Volume serial and 128-bit file id.
#[cfg(windows)]
type Identity = crate::pinned_folder::FileIdentity;

impl OpenWorkspace {
    pub fn git_marks(
        &self,
        path: &str,
        names: impl Iterator<Item = (String, bool)>,
        deadline: Instant,
    ) -> crate::Result<crate::WorkspaceGitMarks> {
        let (workspace, root) = self.git_root();
        crate::working_changes::directory_git_marks(root, workspace, path, names, deadline)
    }

    /// Prepare one private configuration for a single names-only walk.
    pub fn ignore_reader(
        &self,
        deadline: Instant,
    ) -> Result<IgnoreReader<'_>, WorkspaceEntryError> {
        let (workspace, root) = self.git_root();
        let dirs = TreeGitDirectories::open(workspace, root)
            .map_err(|_| WorkspaceEntryError::Io)?
            .ok_or(WorkspaceEntryError::Unavailable)?;
        let Ok(Prepared::Ready(git)) = read_context::prepare_tree(root, &dirs, deadline) else {
            return Err(WorkspaceEntryError::Unavailable);
        };
        Ok(IgnoreReader {
            workspace: self,
            dirs,
            git,
            deadline,
        })
    }
}

pub struct IgnoreReader<'a> {
    workspace: &'a OpenWorkspace,
    dirs: TreeGitDirectories,
    git: ReadContext<'a>,
    deadline: Instant,
}

impl IgnoreReader<'_> {
    pub fn verify(&self) -> Result<(), WorkspaceEntryError> {
        self.workspace.verify()?;
        let (workspace, root) = self.workspace.git_root();
        self.dirs
            .verify(workspace, root)
            .map_err(|_| WorkspaceEntryError::Changed)
    }

    /// A failed classification loses this batch. A changed mapping invalidates
    /// the entire walk, even when Git itself failed.
    pub fn ignored(
        &self,
        names: &[(String, bool)],
    ) -> Result<Option<HashSet<String>>, WorkspaceEntryError> {
        self.verify()?;
        let ignored = crate::working_changes::tree_ignored(
            &self.git,
            names.iter().map(|(path, directory)| (path, *directory)),
            self.deadline,
        );
        self.verify()?;
        ignored.map_err(|_| WorkspaceEntryError::Io)
    }
}
