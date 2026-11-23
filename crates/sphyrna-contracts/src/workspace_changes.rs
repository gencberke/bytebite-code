use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceChangeLayer {
    Staged,
    Unstaged,
    Untracked,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceChangeKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspacePatchAvailability {
    Ready,
    Binary,
    Large,
    Conflict,
    Unsupported,
    Metadata,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileChange {
    pub path: String,
    pub layer: WorkspaceChangeLayer,
    pub change: WorkspaceChangeKind,
    pub additions: u32,
    pub deletions: u32,
    pub availability: WorkspacePatchAvailability,
    pub patch: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorkspaceChangesData {
    Ready {
        files: Vec<WorkspaceFileChange>,
        truncated: bool,
    },
    NoGit,
    Unavailable {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCheckout {
    pub label: String,
    pub is_worktree: bool,
    pub detached: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceChangesSnapshot {
    pub epoch: String,
    pub session_id: String,
    pub workspace: String,
    pub data: WorkspaceChangesData,
}
