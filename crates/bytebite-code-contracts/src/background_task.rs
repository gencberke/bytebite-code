use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundTaskKind {
    Command,
    Agent,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundTaskEnd {
    Exited,
    Stopped,
    Closed,
    Lost,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BackgroundTaskState {
    Running,
    Stopping {
        timed_out: bool,
    },
    Ended {
        reason: BackgroundTaskEnd,
        exit_code: Option<i32>,
        #[ts(type = "number")]
        at_ms: u64,
        /// Absent on older records, which only recorded wall time.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        after_turn: Option<bool>,
    },
}

impl BackgroundTaskState {
    pub fn can_request_stop(&self) -> bool {
        matches!(self, Self::Running | Self::Stopping { timed_out: true })
    }

    pub fn is_live(&self) -> bool {
        !matches!(self, Self::Ended { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTask {
    pub id: String,
    pub turn_id: Option<String>,
    pub item_id: Option<String>,
    pub kind: BackgroundTaskKind,
    pub label: String,
    /// Folded command name. The original label remains available for details and delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub short_label: Option<String>,
    #[ts(type = "number")]
    pub started_at_ms: u64,
    pub state: BackgroundTaskState,
    pub output_revision: String,
    pub output_while_running: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTaskOutput {
    pub tail: String,
    pub revision: String,
    pub dropped_bytes: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTasksSnapshot {
    pub epoch: String,
    pub sequence: u32,
    pub session_id: String,
    pub tasks: Vec<BackgroundTask>,
}

/// Durable ownership and content. Renderer projections expose only the task
/// header and a separate Session-scoped output read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTaskRecord {
    pub generation: String,
    pub provider_id: String,
    pub task: BackgroundTask,
    pub output: BackgroundTaskOutput,
}
