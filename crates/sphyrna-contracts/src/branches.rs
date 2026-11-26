//! Local branch list and switch for the composer's branch picker (D-65, `docs/specs/branch-switching.md`).

use super::WorkspaceCheckout;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Whose workspace a branch read or switch acts on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BranchTarget {
    /// An open Session's workspace.
    #[serde(rename_all = "camelCase")]
    Session { session_id: String },
    /// The New session draft's workspace.
    Draft,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BranchEntry {
    pub name: String,
    pub current: bool,
    /// Another linked worktree that has this branch checked out; it cannot be switched to here.
    pub worktree: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BranchList {
    pub workspace: String,
    /// The current branch; absent when HEAD is detached or nothing could be read.
    pub current: Option<String>,
    /// Current first, then most recently committed.
    pub branches: Vec<BranchEntry>,
    /// Why nothing is listed: no workspace, not a Git repository, or Git failed.
    pub unavailable: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SwitchBranchRequest {
    pub target: BranchTarget,
    pub branch: String,
    /// Create the branch from HEAD, then switch to it.
    pub create: bool,
    /// The user accepted switching while other Sessions in the folder are working.
    pub confirmed: bool,
    /// The draft's `workModeRevision` the choice was made in; required for the draft
    /// target and absent for a Session. A different draft refuses before Git runs.
    pub expected_draft_revision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BranchSwitchOutcome {
    Switched {
        checkout: WorkspaceCheckout,
    },
    /// Other Sessions in the same folder are working; repeat with `confirmed` to switch anyway.
    #[serde(rename_all = "camelCase")]
    NeedsConfirmation {
        working_sessions: Vec<String>,
    },
    /// Nothing changed; Git's own message when Git refused.
    Refused {
        message: String,
    },
    /// The checkout began but did not finish: Git was stopped at the time limit
    /// or is still running. The working tree may be partly switched, so queued
    /// work in it is paused until the user resumes it.
    Interrupted {
        message: String,
    },
}
