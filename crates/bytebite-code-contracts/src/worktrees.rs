//! Where a new Session works in a Git project, its worktree binding and the
//! worktree removal choice on deletion (GEN-74, `docs/specs/session-worktrees.md`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The New session draft's choice of checkout in a Git project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorkspaceChoice {
    /// The Project's folder as it is.
    Checkout,
    /// A new worktree created on first Send from a local branch, or `HEAD`
    /// for the current commit when HEAD is detached.
    NewWorktree { base: String },
    /// A registered linked worktree of the repository, by its top folder.
    ExistingWorktree { path: String },
}

/// A registered linked worktree the draft can use; never the main checkout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeEntry {
    /// The worktree's top folder, canonical.
    pub path: String,
    /// The folder's name.
    pub name: String,
    /// The checked-out branch; absent when HEAD is detached.
    pub branch: Option<String>,
    /// The checked-out commit, short.
    pub commit: String,
    pub locked: bool,
}

/// The draft repository's linked worktrees, or why there are none to list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeList {
    pub worktrees: Vec<WorktreeEntry>,
    /// The branch checked out in the draft folder's own checkout, which
    /// Current checkout works on; absent when HEAD is detached.
    pub checkout_branch: Option<String>,
    pub unavailable: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SessionWorktreeState {
    /// Git is creating the worktree; the provider has not started.
    Provisioning,
    /// The worktree exists and the Session works in it.
    Ready,
    /// Creating it failed or was stopped; the next Send creates it again.
    NotCreated,
}

/// Who made the worktree a Session works in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorktreeProvenance {
    /// The app made it for this Session, on a new branch from a base.
    #[serde(rename_all = "camelCase")]
    Created {
        base: String,
        base_commit: String,
        branch: String,
    },
    /// The user chose an existing worktree.
    Reused,
}

/// A Session's worktree binding, saved with the Session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionWorktree {
    /// The worktree's top folder, canonical.
    pub path: String,
    /// The folder's name.
    pub name: String,
    /// The repository's common Git directory.
    pub common_dir: String,
    /// The Project's subfolder inside the checkout; empty at the top.
    #[serde(default)]
    pub subfolder: String,
    /// The folder in the original checkout the Session was started from;
    /// a new worktree that was not created is made again from it.
    pub checkout_folder: String,
    pub provenance: WorktreeProvenance,
    pub state: SessionWorktreeState,
}

/// What deleting a Session would affect beyond its history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionDeletionPreview {
    pub session_id: String,
    /// Present when the Session works in a linked worktree.
    pub worktree: Option<WorktreeDeletionPreview>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeDeletionPreview {
    pub path: String,
    pub name: String,
    /// The branch checked out there, which removal keeps.
    pub branch: Option<String>,
    /// Titles of other Sessions, archived ones included, that use this worktree.
    /// While there are any, removal is not offered.
    pub shared_with: Vec<String>,
    /// Changed tracked files removal would delete.
    pub changed: u32,
    /// Untracked files removal would delete.
    pub untracked: u32,
    pub locked: bool,
    /// The folder is already gone; removal only drops Git's registration.
    pub missing: bool,
    /// Why the counts could not be read; removal still may be chosen.
    pub unreadable: Option<String>,
}

/// The outcome of removing a deleted Session's worktree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeRemovalOutcome {
    pub session_id: String,
    pub name: String,
    pub path: String,
    pub removed: bool,
    /// Why the worktree stayed.
    pub message: Option<String>,
}
