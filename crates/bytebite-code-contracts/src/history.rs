//! Bounded, read-only projections of saved Session history.
use super::{
    ApprovalRequest, ItemKind, RequestStatus, SessionSummary, TurnProgress, TurnStatus, WorkStatus,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Logical output bytes eligible now, independent of SQLite page reuse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OutputDeletionPreview {
    pub byte_length: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum HistoryWindow {
    First,
    Latest,
    Before { cursor: String },
    After { cursor: String },
    Around { anchor_id: String },
    AtTurn { position: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum HistoryTextWindow {
    Head,
    Tail,
    Before { cursor: String },
    After { cursor: String },
    Around { byte_offset: String },
    LivePrefix { byte_offset: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum HistoryItemCollection {
    All,
    Notices,
    Plans,
    /// The subagents the Turn itself launched, one per task, so a folded Turn shows
    /// them without its work.
    Launches,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage<T> {
    pub epoch: String,
    pub sequence: u32,
    pub session_id: String,
    pub parent_id: Option<String>,
    pub collection_revision: Option<String>,
    pub entries: Vec<T>,
    pub before_cursor: Option<String>,
    pub after_cursor: Option<String>,
    pub has_older: bool,
    pub has_newer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryTextRef {
    pub id: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryTextValue {
    pub preview: String,
    pub complete: bool,
    // Decimal bytes, not a JavaScript number.
    pub byte_length: String,
    pub text_ref: HistoryTextRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryTextChunk {
    pub epoch: String,
    pub sequence: u32,
    pub session_id: String,
    pub text_ref: HistoryTextRef,
    pub start_byte: String,
    pub end_byte: String,
    pub total_bytes: String,
    pub text: String,
    pub before_cursor: Option<String>,
    pub after_cursor: Option<String>,
    pub has_earlier: bool,
    pub has_later: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangedLines {
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryWorkItem {
    // The task started by a successful ByteBite delegate call, even when its result is paged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delegated_task_id: Option<String>,
    pub title: HistoryTextValue,
    pub status: WorkStatus,
    pub output: HistoryTextValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub output_deleted_at_ms: Option<f64>,
    pub output_dropped_bytes: u32,
    pub change_count: u32,
    /// Changed lines of every file together. Absent when they are not known,
    /// as in items saved before they were counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lines: Option<ChangedLines>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<super::ToolAction>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attachments: Option<Vec<super::MessageAttachment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skills: Option<Vec<super::SkillSelection>>,
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub position: u32,
    pub kind: ItemKind,
    pub completed: bool,
    pub created_at_ms: f64,
    pub text: HistoryTextValue,
    pub work: Option<HistoryWorkItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub subagent: Option<super::Subagent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_item_id: Option<String>,
    /// The Session whose agent sent this message (GEN-301).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sender_session_id: Option<String>,
    /// Present on a delegated child's Request notice (GEN-69).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_request: Option<super::ChildRequestNotice>,
    /// Present on a compaction notice (GEN-73).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compaction: Option<super::Compaction>,
    /// Where the provider's own compaction inside an ordinary Turn stands. It
    /// never makes the Turn a compaction Turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub inline_compaction: Option<super::CompactionState>,
    /// The delegated tasks whose results a pushed notice delivered (GEN-69).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delegated_task_ids: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnOverview {
    /// Set by a restricted history projection when the original user input
    /// can be reproduced as text, with no omitted attachment or Skill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text_only_retry: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub native_boundary: Option<String>,
    /// A restricted projection can identify an earlier fork point without its provider token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub has_native_boundary: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub changes: Option<super::TurnChanges>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub background_task_id: Option<String>,
    /// The delegated tasks a delivery Turn delivers (GEN-69).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delegated_task_ids: Option<Vec<String>>,
    pub origin: super::TurnOrigin,
    /// Present on a compaction Turn (GEN-73).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compaction: Option<super::CompactionTrigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<TurnProgress>,
    pub id: String,
    pub session_id: String,
    pub position: u32,
    pub status: TurnStatus,
    pub started_at_ms: f64,
    pub settled_at_ms: Option<f64>,
    pub model_provider: HistoryTextValue,
    pub model_id: HistoryTextValue,
    pub model_effort: Option<HistoryTextValue>,
    /// The modes the Turn ran with.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::known_modes"
    )]
    #[ts(optional, as = "Option<Vec<super::ModelMode>>")]
    pub model_modes: Vec<super::ModelMode>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub resolved_model: Option<String>,
    pub runtime_mode: HistoryTextValue,
    /// The work modes the Turn started with; a Turn in Plan never opens steering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub work_modes: Option<super::WorkModes>,
    pub error: Option<HistoryTextValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure_detail: Option<String>,
    /// GEN-72: present when the provider stopped this Turn at a usage limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<super::TurnLimit>,
    /// GEN-72: present on a Turn that continues a limited one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit_continuation: Option<super::LimitContinuation>,
    pub user_message: Option<HistoryItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub opening_notice: Option<HistoryItem>,
    pub final_assistant_message: Option<HistoryItem>,
    pub item_count: u32,
    pub request_count: u32,
    pub notice_count: u32,
    pub plan_count: u32,
    /// How many subagents the Turn launched; absent for none, and from a host that
    /// cannot page them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub launch_count: Option<u32>,
    pub has_unfinished_content: bool,
    pub has_unfinished_message_content: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionControl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub restart_continuation: Option<super::RestartContinuation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub extension_proposal: Option<super::ExtensionProposal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub checkout: Option<super::WorkspaceCheckout>,
    pub epoch: String,
    pub sequence: u32,
    pub session_id: String,
    pub summary: SessionSummary,
    pub latest_turn: Option<TurnOverview>,
    pub runtime_present: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub has_background_tasks: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub waiting_for_background_tasks: Option<bool>,
    pub pending_requests: Vec<ApprovalRequest>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRequest {
    pub id: String,
    pub turn_id: String,
    pub item_id: Option<String>,
    pub position: u32,
    pub status: RequestStatus,
    pub is_question: bool,
    pub has_selected_option: bool,
    pub response_submitted: bool,
    pub uncertain: bool,
    pub title: HistoryTextValue,
    pub subject: HistoryTextValue,
    pub selected_option_label: Option<HistoryTextValue>,
    pub question_count: u32,
    // True only when the saved question answer array has at least one entry.
    pub has_answers: bool,
    /// The `subagent` Item whose Request this is, and that child's name when it asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryFileChange {
    pub id: String,
    pub position: u32,
    pub path: HistoryTextValue,
    pub change: HistoryTextValue,
    pub diff: HistoryTextValue,
}

/// A question receipt is read independently from its parent Request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuestionAnswer {
    pub id: String,
    pub position: u32,
    pub header: Option<HistoryTextValue>,
    pub prompt: HistoryTextValue,
    pub free_text: Option<HistoryTextValue>,
    pub skipped: bool,
    pub selection_count: u32,
}

/// Selected labels are another collection because a question can select arbitrarily many.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuestionSelection {
    pub id: String,
    pub position: u32,
    pub label: HistoryTextValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum HistoryReadErrorCode {
    SessionNotFound,
    EntityNotFound,
    InvalidCursor,
    ExpiredCursor,
    StaleContent,
    ReadUnavailable,
    StorageUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryReadError {
    pub code: HistoryReadErrorCode,
    pub message: String,
    pub session_id: String,
    pub entity_id: Option<String>,
}
