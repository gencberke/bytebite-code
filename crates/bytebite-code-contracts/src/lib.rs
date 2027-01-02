pub mod agent_calls;
mod background_task;
pub mod path_spelling;
pub use background_task::*;
mod attachments;
pub use attachments::*;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

mod appearance;
mod branches;
mod compaction;
mod editor;
mod extensions;
mod external_sessions;
mod hidden_models;
mod history;
mod keep_awake;
mod limit_recovery;
mod local_errors;
mod model_modes;
mod provider_commands;
mod remote;
pub mod remote_agent;
pub mod remote_client;
pub use remote_client::{
    RemoteClientAction, RemoteClientConnection, RemoteClientResult, RemoteClientStatus,
};
pub mod remote_directory;
pub mod remote_io;
mod remote_lifecycle;
mod remote_models;
mod remote_queue;
pub use remote::{
    RemoteFrame, RemoteGrant, RemoteHostAction, RemoteHostMode, RemoteHostResult, RemoteHostStatus,
    RemoteOperation, RemoteResponse, RemoteScope,
};
pub use remote_agent::{
    RemoteAgentCall, RemoteAgentReply, RemoteMessageFile, RemoteProject, RemoteRequest,
    RemoteSendStatus, RemoteSession, RemoteTemplate, RemoteTurn,
};
pub use remote_directory::{
    RemoteDeviceKind, RemoteDirectoryBinding, RemoteDirectoryCall, RemoteDirectoryDevice,
    RemoteDirectoryError, RemoteDirectoryReply, RemoteDirectorySnapshot, RemoteModelUsage,
    RemotePairRequest, RemoteProofPurpose, RemotePushCategory, RemotePushPayload, RemoteRole,
};
pub use remote_io::{RemoteFileEntry, RemoteIoActivity, RemoteIoCall, RemoteIoReply};
pub use remote_lifecycle::{RemoteForkState, RemoteSessionAction};
pub use remote_models::{RemoteHarness, RemoteModelCatalog, RemoteModelOption};
pub use remote_queue::RemoteQueueAction;
mod resource_usage;
mod session_archive;
mod session_search;
mod session_view;
mod turn_progress;
mod usage_history;
mod usage_limits;
mod workspace_changes;
mod workspace_files;
mod worktrees;
pub use appearance::*;
pub use branches::*;
pub use compaction::*;
pub use editor::*;
pub use extensions::*;
pub use external_sessions::*;
pub use hidden_models::*;
pub use history::*;
pub use keep_awake::*;
pub use limit_recovery::*;
pub use local_errors::*;
pub use model_modes::*;
pub use provider_commands::*;
pub use resource_usage::*;
pub use session_archive::*;
pub use session_search::*;
pub use session_view::*;
pub use turn_progress::*;
pub use usage_history::*;
pub use usage_limits::*;
pub use workspace_changes::*;
pub use workspace_files::*;
pub use worktrees::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelSelection {
    pub provider: String,
    pub model: String,
    pub effort: Option<String>,
    /// The modes that are on. Absent means every mode is off.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "known_modes"
    )]
    #[ts(optional, as = "Option<Vec<ModelMode>>")]
    pub modes: Vec<ModelMode>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum InteractionMode {
    #[default]
    Default,
    Plan,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkModes {
    pub runtime_mode: String,
    pub interaction_mode: InteractionMode,
}

/// Where a provider-native runtime mode sits on the shared permission ladder (T3 Code's runtime
/// modes), so one global default can pick the matching mode in every provider's catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionLevel {
    ReadOnly,
    ApprovalRequired,
    Auto,
    FullAccess,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkModeInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    pub warning: bool,
    pub level: PermissionLevel,
}

impl PermissionLevel {
    /// Runtime IDs are stable across providers. Retain the existing Manual ID for Ask.
    pub fn mode(self) -> WorkModeInfo {
        let (id, label, description) = match self {
            Self::ReadOnly => (
                "read-only",
                "Read only",
                "Inspect files without writing or asking for permission.",
            ),
            Self::ApprovalRequired => (
                "manual",
                "Ask",
                "Ask before edits and other actions that need approval.",
            ),
            Self::Auto => (
                "auto",
                "Auto",
                "Let the provider review actions. You may still be asked.",
            ),
            Self::FullAccess => (
                "full-access",
                "Full access",
                "Skip routine approvals. Provider restrictions still apply.",
            ),
        };
        WorkModeInfo {
            id: id.into(),
            label: label.into(),
            description: description.into(),
            warning: self == Self::FullAccess,
            level: self,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkModeCatalog {
    #[serde(default)]
    pub plan_runtime_label: Option<String>,
    pub default_modes: WorkModes,
    pub runtime_modes: Vec<WorkModeInfo>,
    pub supports_plan: bool,
}

impl WorkModeCatalog {
    pub fn label(&self, modes: &WorkModes) -> Option<String> {
        let mode = self
            .runtime_modes
            .iter()
            .find(|entry| entry.id == modes.runtime_mode)?;
        if modes.interaction_mode == InteractionMode::Plan {
            Some(
                self.plan_runtime_label
                    .clone()
                    .unwrap_or_else(|| format!("{} · Plan", mode.label)),
            )
        } else {
            Some(mode.label.clone())
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MessageQueue {
    pub entries: Vec<QueuedMessage>,
    pub paused: bool,
    pub pause_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct QueuedMessage {
    /// The Skills chosen for this message, resolved again at dispatch (GEN-75).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skills: Option<Vec<SkillSelection>>,
    // The text is the task notice. The provider input is read from the task record at dispatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub background_task_id: Option<String>,
    /// The Session whose agent sent this message (GEN-301); absent for the
    /// user's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sender_session_id: Option<String>,
    /// The delegated tasks whose results this entry delivers (GEN-69). As
    /// with a background task, the text is a notice and the provider input
    /// is built from the task records at dispatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delegated_task_ids: Option<Vec<String>>,
    /// The open Request of the delegated child that sent this message,
    /// which tells its parent's agent the child asks (GEN-69). It leaves
    /// the queue unstarted once the Request is answered or withdrawn or the
    /// task ends, and it is neither edited nor steered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_request_id: Option<String>,
    /// What the reader is shown of that notice in place of its text (GEN-69).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_request: Option<ChildRequestNotice>,
    /// The Turn attempting this delivery. The queue retains the input until
    /// the provider confirms work, including across an interrupted launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delivery_turn_id: Option<String>,
    /// A delivery entry whose results were pushed into a working Turn
    /// without the provider confirming it (GEN-69, D-79): the Turn it starts
    /// tells the agent it may have read them already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub possible_repeat: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attachments: Option<Vec<MessageAttachment>>,
    #[serde(default)]
    pub work_modes: Option<WorkModes>,
    pub id: String,
    pub text: String,
    pub model_selection: ModelSelection,
    pub runtime_mode: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TurnStatus {
    Working,
    Stopping,
    Completed,
    Interrupted,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TurnOrigin {
    #[default]
    User,
    Provider,
}

impl TurnStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Working | Self::Stopping)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TurnChangesKind {
    Added,
    Deleted,
    Edited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TurnChangesUnavailableReason {
    MissingBaseline,
    NonGit,
    UnsupportedWorkspace,
    CaptureFailed,
    LostBoundary,
    BackgroundWork,
    /// A branch switch changed the worktree before the after snapshot sealed.
    BranchSwitch,
}

/// A file a Turn made or changed, with the size it had when the Turn ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnFile {
    pub path: String,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TurnChanges {
    Pending,
    Measured {
        file_count: u32,
        #[ts(type = "number")]
        additions: u64,
        #[ts(type = "number")]
        deletions: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        kind: Option<TurnChangesKind>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        single_path: Option<String>,
        /// Documents, pictures and recordings the Turn made or changed. The other
        /// fields leave them out. Absent on older records.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<TurnFile>>")]
        files: Vec<TurnFile>,
    },
    Unavailable {
        reason: TurnChangesUnavailableReason,
    },
    Ambiguous,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub native_boundary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub changes: Option<TurnChanges>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub background_task_id: Option<String>,
    /// The delegated tasks whose results this delivery Turn delivers (GEN-69),
    /// so its opening line can name each child.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delegated_task_ids: Option<Vec<String>>,
    #[serde(default)]
    pub origin: TurnOrigin,
    /// Present on a compaction Turn: what started it (GEN-73).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compaction: Option<CompactionTrigger>,
    // Recent contiguous automatic recovery attempts, in chronological order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub automatic_restart_chain: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<TurnProgress>,
    #[serde(default)]
    pub work_modes: Option<WorkModes>,
    #[serde(default)]
    pub position: u32,
    pub id: String,
    pub session_id: String,
    pub model_selection: ModelSelection,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub resolved_model: Option<String>,
    pub runtime_mode: String,
    pub status: TurnStatus,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure_detail: Option<String>,
    /// GEN-72: present when the provider stopped this Turn at a usage limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<TurnLimit>,
    /// GEN-72: present on a Turn that continues a limited one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit_continuation: Option<LimitContinuation>,
    pub started_at_ms: f64,
    pub settled_at_ms: Option<f64>,
}

/// What a delegated child asked its parent (GEN-69).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ChildRequestKind {
    Approval,
    Question,
}

/// A delegated child's Request notice as the reader sees it: the task and
/// what its child asked. The message text, with the ids to read and answer
/// it, is for the parent's agent (GEN-69).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChildRequestNotice {
    pub task_title: String,
    pub kind: ChildRequestKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    UserMessage,
    AssistantMessage,
    Reasoning,
    CommandExecution,
    FileChange,
    Tool,
    McpToolCall,
    WebSearch,
    Notice,
    Plan,
    /// A provider's own subagent, recorded under the Turn that launched it (provider subagents spec).
    Subagent,
}

/// A child's state (docs/specs/provider-subagents.md). Waiting is not stored: it is a running
/// child with a pending Request whose `child_item_id` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SubagentState {
    Running,
    Completed,
    Failed,
    Stopped,
    /// The provider gives no outcome and the child can no longer be working.
    Ended,
    /// Observation ended without an outcome.
    Unknown,
}

impl SubagentState {
    pub fn is_terminal(self) -> bool {
        self != Self::Running
    }
}

/// A fact a provider cannot report about its subagents, which the conversation says once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SubagentFact {
    Brief,
    Messages,
    Outcome,
}

/// Why an unknown child has no end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SubagentLoss {
    Restart,
    Process,
    /// Its Turn settled and the provider never said how the child ended.
    Turn,
}

/// Where a child comes from (session delegation spec). A saved child without one is a provider's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SubagentOrigin {
    /// The provider's own subagent.
    Provider,
    /// A delegated task's child Session, on any provider (GEN-69).
    Delegated,
}

/// A subagent as its parent Session records it. Every optional field is present only when the
/// provider reported it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Subagent {
    /// `delegated` on a delegated task's child entry; absent on a provider's own child.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub origin: Option<SubagentOrigin>,
    /// The delegated task this entry shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub task_id: Option<String>,
    /// The delegated task's child Session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_session_id: Option<String>,
    /// The child Session's provider instance and provider, which may differ from the parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider_instance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider: Option<String>,
    pub state: SubagentState,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub brief: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    /// The reasoning effort reported for this child or requested at its launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<String>,
    /// Last completed public message for this run. Retained on success without a separate result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub total_tokens: Option<u64>,
    /// It outlived the Turn that launched it, or the provider launched it in the background.
    #[serde(default)]
    pub background: bool,
    pub started_at_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ended_at_ms: Option<f64>,
    #[serde(default)]
    pub unreported: Vec<SubagentFact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lost_at: Option<SubagentLoss>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attachments: Option<Vec<MessageAttachment>>,
    /// The Skills a user message was sent with (GEN-75).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skills: Option<Vec<SkillSelection>>,
    #[serde(default)]
    pub position: u32,
    pub completed: bool,
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub kind: ItemKind,
    // Tool arguments or web search input for those activity Items.
    pub text: String,
    pub created_at_ms: f64,
    pub provider_reference: Option<String>,
    pub work: Option<WorkItem>,
    /// Present on a `subagent` Item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub subagent: Option<Subagent>,
    /// The `subagent` Item this Item is the child's own activity of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_item_id: Option<String>,
    /// The Session whose agent sent this message (GEN-301); absent for the user's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sender_session_id: Option<String>,
    /// Present on a delegated child's Request notice (GEN-69).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_request: Option<ChildRequestNotice>,
    /// Present on a compaction Turn's compaction notice (GEN-73).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compaction: Option<Compaction>,
    /// Where the provider's own compaction inside an ordinary Turn stands. It
    /// never makes the Turn a compaction Turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub inline_compaction: Option<CompactionState>,
    /// The delegated tasks whose results this notice pushed into its
    /// working Turn (GEN-69, D-79). Boxed, which keeps an Item update small.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub delegated_task_ids: Option<Box<[String]>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider_config_home: Option<std::path::PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_model_selection: Option<ModelSelection>,
    #[serde(default)]
    pub next_work_modes: Option<WorkModes>,
    #[serde(default)]
    pub queue: MessageQueue,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub unread: bool,
    #[serde(default)]
    pub provider_instance: String,
    #[serde(default)]
    pub provider_conversation_reference: Option<String>,
    #[serde(default)]
    pub created_at_ms: f64,
    #[serde(default)]
    pub last_activity_at_ms: f64,
    pub id: String,
    pub title: String,
    pub workspace: String,
    pub provider: String,
    pub turns: Vec<Turn>,
    pub items: Vec<Item>,
    pub requests: Vec<ApprovalRequest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SteerStatus {
    Submitting,
    Applied,
    Rejected,
    Uncertain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SteerReceipt {
    pub command_id: String,
    pub turn_id: String,
    pub item_id: String,
    pub queue_message_id: Option<String>,
    pub text: String,
    pub status: SteerStatus,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    /// Present only on a host's restricted history projection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub remote_fork: Option<RemoteForkState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub side_chat_parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub side_chat_expires_at_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fork: Option<Box<SessionFork>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fork_markers: Option<Vec<ForkMarker>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub earlier_fork_point: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub external_origin: Option<ExternalOrigin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider_config_home: Option<std::path::PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_model_selection: Option<ModelSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub steerable_turn_id: Option<Box<str>>,
    /// The active runtime lacks steering even though the adapter supports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub steering_unavailable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub latest_steer: Option<Box<SteerReceipt>>,
    #[serde(default)]
    pub next_work_modes: Option<WorkModes>,
    #[serde(default)]
    pub queue: MessageQueue,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub unread: bool,
    pub id: String,
    pub title: String,
    pub workspace: String,
    pub provider: String,
    pub provider_instance: String,
    pub provider_conversation_reference: Option<String>,
    pub created_at_ms: f64,
    pub last_activity_at_ms: f64,
    #[serde(default)]
    pub continuation_unavailable_reason: Option<String>,
    /// The provider refused the setup of the first input, which was never sent:
    /// the next message opens the provider conversation afresh.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub prompt_unsent: bool,
    pub latest_turn_status: TurnStatus,
    /// When the latest Turn started. Running work is listed by it, so a
    /// Session moves when a Turn starts and not with each event of one.
    /// Absent in a summary saved before it was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub latest_turn_started_at_ms: Option<f64>,
    /// What started the latest Turn when it is a compaction (GEN-73): an
    /// automatic one that has not failed is silent outside its conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub latest_turn_compaction: Option<CompactionTrigger>,
    #[serde(default)]
    pub latest_turn_preview: Option<String>,
    pub latest_model_selection: ModelSelection,
    pub pending_requests: u32,
    #[serde(default)]
    pub pending_questions: u32,
    /// Present while the Session is archived; active lists never carry it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archive: Option<SessionArchive>,
    /// The latest restore, which restarts the inactivity period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub restored_at_ms: Option<f64>,
    /// GEN-72: present while the latest Turn has a limit failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<Box<SessionLimit>>,
    /// Present when the Session works in a linked worktree (GEN-74).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub worktree: Option<Box<SessionWorktree>>,
    /// The Session whose agent started this one (GEN-300); absent when the
    /// user did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub created_by_session_id: Option<Box<str>>,
    /// The delegated task this Session was started for, and its parent
    /// Session (GEN-69); absent for any other Session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delegated_by: Option<DelegatedBy>,
    /// The Requests open in this Session's delegated children, each child
    /// counting those of its own children too (GEN-69): the parent shows
    /// them in its chat and counts as waiting for the user. Live only, never
    /// saved: a restart expires every Request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_requests: Option<Vec<ChildRequests>>,
    /// A request to archive this Session once its delegated tasks end, or
    /// how the latest one ended without an archive (GEN-69). Live only,
    /// never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archive_wait: Option<Box<ArchiveWait>>,
    /// How many tasks this Session delegated still run (GEN-69): once its
    /// own Turn has ended, its row shows them as background work. Live only,
    /// never saved: the running tasks are read again at startup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub running_delegated_tasks: Option<u32>,
    /// Set once the working Turn's agent had nothing left to do but wait for
    /// its subagents. Live only, never saved: history shows one Turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub subagent_wait: Option<Box<SubagentWait>>,
}

/// A working Turn whose agent waits for its subagents, or went on after it
/// did. The Turn stays open either way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SubagentWait {
    pub turn_id: String,
    /// When the latest wait began, so the work before it keeps its duration.
    pub started_at_ms: f64,
    /// Items before this position are the work before the latest wait.
    pub position: u32,
    /// When the agent went on; absent while it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resumed_at_ms: Option<f64>,
}

/// The open Requests of one delegated child, as its parent shows them
/// (GEN-69). The Requests stay the child Session's own: answering one in
/// either Session answers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChildRequests {
    /// The child Session.
    pub session_id: String,
    /// The child entry in the parent's history.
    pub item_id: String,
    pub requests: u32,
    /// How many of `requests` are questions.
    pub questions: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionFork {
    pub source_id: String,
    pub source_reference: String,
    pub turn_id: String,
    pub position: u32,
    pub boundary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ForkMarker {
    pub fork_id: String,
    pub after_position: u32,
}

/// A child Session's lineage: the parent Session that delegated it and the
/// task it was started for. The parent may since have been deleted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DelegatedBy {
    pub parent_session_id: String,
    pub task_id: String,
}

impl ModelSelection {
    pub fn matches_catalog(&self, models: &[ModelInfo]) -> bool {
        models.iter().any(|model| {
            model.id == self.model
                && self
                    .effort
                    .as_ref()
                    .is_none_or(|effort| model.efforts.contains(effort))
                && self.modes.iter().all(|mode| model.modes.contains(mode))
        })
    }
}

impl Session {
    pub fn summary(&self) -> SessionSummary {
        let turn = self.turns.last().expect("Session has a Turn");
        SessionSummary {
            side_chat_parent_id: None,
            side_chat_expires_at_ms: None,
            remote_fork: None,
            fork: None,
            fork_markers: None,
            earlier_fork_point: None,
            external_origin: None,
            provider_config_home: self.provider_config_home.clone(),
            next_model_selection: self.next_model_selection.clone(),
            steerable_turn_id: None,
            steering_unavailable: None,
            latest_steer: None,
            next_work_modes: self.next_work_modes.clone(),
            queue: self.queue.clone(),
            project_id: self.project_id.clone(),
            pinned: self.pinned,
            unread: self.unread,
            id: self.id.clone(),
            title: self.title.clone(),
            workspace: self.workspace.clone(),
            provider: self.provider.clone(),
            provider_instance: self.provider_instance.clone(),
            provider_conversation_reference: self.provider_conversation_reference.clone(),
            created_at_ms: self.created_at_ms,
            last_activity_at_ms: self.last_activity_at_ms,
            continuation_unavailable_reason: self.provider_conversation_reference.is_none().then(
                || "This Session has no provider conversation and cannot be continued".into(),
            ),
            archive: None,
            restored_at_ms: None,
            limit: turn
                .limit
                .filter(|_| turn.status == TurnStatus::Failed)
                .map(|limit| {
                    Box::new(SessionLimit {
                        turn_id: turn.id.clone(),
                        resets_at_ms: limit.resets_at_ms,
                        auto_resume_at_ms: None,
                        obstacle: None,
                    })
                }),
            worktree: None,
            created_by_session_id: None,
            delegated_by: None,
            child_requests: None,
            archive_wait: None,
            prompt_unsent: false,
            running_delegated_tasks: None,
            subagent_wait: None,
            latest_turn_status: turn.status,
            latest_turn_started_at_ms: Some(turn.started_at_ms),
            latest_turn_compaction: turn.compaction,
            latest_turn_preview: None,
            latest_model_selection: turn.model_selection.clone(),
            pending_requests: self
                .requests
                .iter()
                .filter(|r| r.status == RequestStatus::Pending)
                .count() as u32,
            pending_questions: self
                .requests
                .iter()
                .filter(|request| {
                    request.status == RequestStatus::Pending && request.question.is_some()
                })
                .count() as u32,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root: String,
    pub pinned: bool,
    pub position: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StorageState {
    pub path: String,
    pub error: Option<String>,
    /// What still works while `error` is exposed; `None` exactly when storage is healthy.
    pub fault: Option<StorageFault>,
}

/// The kind of storage fault, so the renderer words it without reading the error text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum StorageFault {
    /// Saved history cannot be opened or read.
    Unreadable,
    /// A write was refused; saved history stays readable, new work is refused until restart.
    WriteFailed,
}

/// A stored value has no product meaning until its key is defined by a domain.
pub const TITLE_MODEL_SETTING_KEY: &str = "titleModel";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TitleModelSelection {
    pub provider_instance: String,
    pub model: String,
    pub effort: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub key: String,
    #[ts(type = "unknown")]
    pub value: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub sequence: u32,
    pub settings: Vec<Setting>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProviderDriver {
    Codex,
    Claude,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProfileConfig {
    pub driver: ProviderDriver,
    pub display_name: String,
    pub config_home: String,
    pub executable_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProfile {
    pub id: String,
    pub revision: String,
    pub provider_instance: String,
    pub driver: ProviderDriver,
    pub display_name: String,
    pub config_home: String,
    pub executable_path: Option<String>,
}

/// A built-in provider the user removed (GEN-352). Restoring it brings back the
/// same instance, so the Sessions that used it can continue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemovedProvider {
    pub provider_instance: String,
    pub provider: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestartContinuation {
    pub session_id: String,
    pub turn_id: String,
    pub reason: String,
    pub can_continue: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub auto_continue_at: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub background_task_sessions: Option<Vec<String>>,
    /// Sessions with a live provider agent, a subset of background_task_sessions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub background_agent_sessions: Option<Vec<String>>,
    pub provider_updates: ProviderUpdates,
    #[serde(default)]
    pub provider_profiles: Vec<ProviderProfile>,
    #[serde(default)]
    pub removed_providers: Vec<RemovedProvider>,
    #[serde(default)]
    pub restart_continuations: Vec<RestartContinuation>,
    pub epoch: String,
    #[serde(default)]
    pub provider_checks: Vec<ProviderCheck>,
    #[serde(default)]
    pub usage_limits: Vec<ProviderUsageLimits>,
    #[serde(default)]
    pub command_catalogs: Vec<CommandCatalog>,
    pub projects: Vec<Project>,
    pub runtime_recovery_error: Option<String>,
    /// The error above only says that cleanup still runs. Its end is always
    /// published, as a failure or as no error.
    #[serde(default)]
    pub runtime_cleaning: bool,
    pub storage: Option<StorageState>,
    // u32 is represented exactly by both JSON and JavaScript. No u64/bigint seam.
    pub sequence: u32,
    pub sessions: Vec<SessionSummary>,
    pub draft: Option<DraftState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EngineEvent {
    pub sequence: u32,
    pub update: EngineUpdate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EntityUpdate {
    ProviderProfilesChanged {
        profiles: Vec<ProviderProfile>,
        retired: Vec<ProviderProfile>,
    },
    RemovedProvidersChanged {
        removed: Vec<RemovedProvider>,
    },
    ProviderCheckRemoved {
        provider_instance: String,
    },
    ProviderCheckChanged {
        check: ProviderCheck,
    },
    SettingChanged {
        setting: Setting,
    },
    SettingRemoved {
        key: String,
    },
    ProjectChanged {
        project: Project,
    },
    ProjectRemoved {
        project_id: String,
    },
    SessionRemoved {
        session_id: String,
    },
    SessionChanged {
        session: SessionSummary,
    },
    TurnChanged {
        session_id: String,
        turn: Turn,
    },
    ItemChanged {
        session_id: String,
        item: Item,
    },
    RequestChanged {
        session_id: String,
        request: ApprovalRequest,
    },
    BackgroundTaskChanged {
        session_id: String,
        record: Box<BackgroundTaskRecord>,
    },
    ContentAppended {
        session_id: String,
        item_id: String,
        field: ContentField,
        fragment: String,
        #[serde(default)]
        trim_start_bytes: u32,
    },
    DraftChanged {
        draft: Option<DraftState>,
    },
    StorageChanged {
        storage: StorageState,
    },
    RuntimeRecoveryChanged {
        error: Option<String>,
    },
}

/// Sequenced public projections. EntityUpdate remains the engine's write input.
#[allow(
    clippy::large_enum_variant,
    reason = "Variant sizes depend on the target: on Windows the gap between the two \
              largest crosses Clippy's threshold, on macOS it does not. An update is \
              built, published once and dropped, so boxing would only add allocations."
)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EngineUpdate {
    ProviderUpdatesChanged {
        updates: ProviderUpdates,
    },
    UsageLimitsChanged {
        limits: ProviderUsageLimits,
    },
    UsageLimitsRemoved {
        provider_instance: String,
    },
    /// A slash menu catalog changed state or entries.
    CommandCatalogChanged {
        catalog: CommandCatalog,
    },
    /// The catalog was dropped: its instance changed or it was least recently used.
    CommandCatalogRemoved {
        provider_instance: String,
        workspace: String,
    },
    ProviderProfilesChanged {
        profiles: Vec<ProviderProfile>,
    },
    RemovedProvidersChanged {
        removed: Vec<RemovedProvider>,
    },
    ProviderCheckRemoved {
        provider_instance: String,
    },
    ProviderCheckChanged {
        check: ProviderCheck,
    },
    SettingChanged {
        setting: Setting,
    },
    SettingRemoved {
        key: String,
    },
    ProjectChanged {
        project: Project,
    },
    ProjectRemoved {
        project_id: String,
    },
    SessionRemoved {
        session_id: String,
    },
    SessionChanged {
        session: SessionSummary,
    },
    /// Live work moved only the summary's `latest_turn_preview`, its
    /// `last_activity_at_ms`, or both. The time is there only when it moved.
    SessionPreviewChanged {
        session_id: String,
        preview: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        last_activity_at_ms: Option<f64>,
    },
    /// The Session left the active lists because its archive was committed.
    /// Its history stays readable; Restore returns it with `SessionChanged`.
    SessionArchived {
        session_id: String,
    },
    TurnChanged {
        session_id: String,
        turn: Box<TurnOverview>,
    },
    ItemChanged {
        session_id: String,
        item: Box<HistoryItem>,
    },
    RequestChanged {
        session_id: String,
        request: Option<Box<ApprovalRequest>>,
        history: Box<HistoryRequest>,
    },
    BackgroundTaskChanged {
        session_id: String,
        task: Box<BackgroundTask>,
    },
    ContentAppended {
        session_id: String,
        item_id: String,
        field: ContentField,
        previous_revision: String,
        value: HistoryTextValue,
        fragment: String,
        trim_start_bytes: u32,
        output_dropped_bytes: Option<u32>,
    },
    RestartContinuationChanged {
        session_id: String,
        continuation: Option<RestartContinuation>,
    },
    /// An agent's extension proposal appeared, changed or was decided.
    ExtensionProposalChanged {
        session_id: String,
        proposal: Option<Box<ExtensionProposal>>,
    },
    SessionControlChanged {
        session_id: String,
        runtime_present: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        has_background_tasks: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        has_background_agents: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        waiting_for_background_tasks: Option<bool>,
    },
    DraftChanged {
        draft: Option<DraftState>,
    },
    StorageChanged {
        storage: StorageState,
    },
    RuntimeRecoveryChanged {
        error: Option<String>,
    },
    /// A branch switch replaced the files of these Sessions' Git worktree, wherever in
    /// it their folder lies; a distinct linked worktree is not included.
    CheckoutSwitched {
        session_ids: Vec<String>,
    },
    /// A deleted Session's worktree was removed, or why it stayed (GEN-74).
    WorktreeRemoval {
        outcome: WorktreeRemovalOutcome,
    },
    /// A resource sample, published only while something watches (GEN-44).
    ResourceUsageChanged {
        sample: Box<ResourceUsageSample>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ContentField {
    Text,
    Output,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "event", rename_all = "camelCase")]
pub enum ConnectionEvent {
    Update(Box<EngineEvent>),
    AppendBatch(Vec<EngineEvent>),
    ResyncRequired,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    ConfigureSessionModel {
        command_id: String,
        session_id: String,
        expected_provider_instance: String,
        expected_catalog_revision: String,
        model_selection: ModelSelection,
    },
    AddProviderProfile {
        command_id: String,
        config: ProviderProfileConfig,
    },
    EditProviderProfile {
        command_id: String,
        profile_id: String,
        expected_revision: String,
        config: ProviderProfileConfig,
    },
    RemoveProviderProfile {
        command_id: String,
        profile_id: String,
        expected_revision: String,
    },
    /// Takes a built-in provider out of the app; its CLI and sign-in are not touched.
    RemoveProvider {
        command_id: String,
        provider_instance: String,
    },
    /// Brings a removed built-in provider back as the same instance.
    RestoreProvider {
        command_id: String,
        provider_instance: String,
    },
    SteerTurn {
        command_id: String,
        session_id: String,
        expected_turn_id: String,
        expected_provider_instance: String,
        text: String,
        /// Skills chosen in the slash menu; they steer with the text (GEN-75).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        skills: Option<Vec<SkillSelection>>,
    },
    SteerQueuedMessage {
        command_id: String,
        session_id: String,
        expected_turn_id: String,
        expected_provider_instance: String,
        message_id: String,
    },
    ConfigureWorkModes {
        command_id: String,
        expected_provider_instance: String,
        expected_draft_revision: Option<String>,
        session_id: Option<String>,
        modes: WorkModes,
    },
    RecheckProvider {
        command_id: String,
        provider_instance: String,
    },
    /// Install a missing provider with its maker's own installer, then check it.
    InstallProvider {
        command_id: String,
        provider_instance: String,
    },
    CancelProviderInstall {
        command_id: String,
        provider_instance: String,
    },
    /// Run the provider's own sign-in for this instance; the email pre-fills it where supported.
    SignInProvider {
        command_id: String,
        provider_instance: String,
        email: Option<String>,
    },
    CancelProviderSignIn {
        command_id: String,
        provider_instance: String,
    },
    /// An automatic view opening can reuse recent successful account reads.
    OpenUsageLimits {
        command_id: String,
    },
    /// Read plan usage limits again: one instance, or every instance that reports them.
    RefreshUsageLimits {
        command_id: String,
        provider_instance: Option<String>,
    },
    /// Something shows plan usage limits (`watching`) or nothing does any more: the
    /// limits are read again every five minutes only while something shows them.
    WatchUsageLimits {
        command_id: String,
        watching: bool,
    },
    /// The status bar's resource readout shows (`watching`) or nothing does any
    /// more: the engine samples only meanwhile (GEN-44).
    WatchResourceUsage {
        command_id: String,
        watching: bool,
    },
    RefreshProviderUpdates {
        command_id: String,
    },
    UpdateProviders {
        command_id: String,
        provider_instance: Option<String>,
    },
    DismissProviderUpdate {
        command_id: String,
        provider_instance: String,
    },
    SetProviderUpdateChecks {
        command_id: String,
        enabled: bool,
    },
    SaveSetting {
        command_id: String,
        setting: Setting,
    },
    ClearSetting {
        command_id: String,
        key: String,
    },
    SelectProvider {
        command_id: String,
        provider_instance: String,
    },
    Configure {
        command_id: String,
        workspace: String,
        model: Option<String>,
        effort: Option<String>,
        /// The modes that are on with `model`; a model named without any runs with all off.
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            deserialize_with = "known_modes"
        )]
        #[ts(optional, as = "Option<Vec<ModelMode>>")]
        modes: Vec<ModelMode>,
        /// Move the draft to this provider first, so its model is chosen in one step.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        provider_instance: Option<String>,
        #[serde(default)]
        project_id: Option<String>,
    },
    AddProject {
        command_id: String,
        folder: String,
    },
    RenameProject {
        command_id: String,
        project_id: String,
        name: String,
    },
    PinProject {
        command_id: String,
        project_id: String,
        pinned: bool,
    },
    MoveProject {
        command_id: String,
        project_id: String,
        position: u32,
    },
    RemoveProject {
        command_id: String,
        project_id: String,
    },
    RenameSession {
        command_id: String,
        session_id: String,
        title: String,
    },
    PinSession {
        command_id: String,
        session_id: String,
        pinned: bool,
    },
    MarkSession {
        command_id: String,
        session_id: String,
        unread: bool,
    },
    DeleteSession {
        command_id: String,
        session_id: String,
        /// Also remove the Session's linked worktree, when no other Session uses it.
        #[serde(default)]
        remove_worktree: bool,
    },
    /// Choose where the draft's first message works in a Git project (GEN-74).
    ChooseDraftWorkspace {
        command_id: String,
        choice: WorkspaceChoice,
        expected_draft_revision: String,
    },
    /// Hide a quiet Session from active lists; refused with the blocker while it has work.
    ArchiveSession {
        command_id: String,
        session_id: String,
    },
    /// Archive a Session whose delegated tasks still run, which `ArchiveSession`
    /// refuses (GEN-69): once they end, or now by stopping them. Any other blocker
    /// refuses it as it refuses `ArchiveSession`.
    ArchiveWithDelegatedTasks {
        command_id: String,
        session_id: String,
        tasks: ArchiveDelegatedTasks,
    },
    /// Drop a request to archive the Session once its delegated tasks end
    /// (GEN-69); the Session stays and their results are delivered as usual.
    /// Without such a request it changes nothing.
    CancelArchiveWait {
        command_id: String,
        session_id: String,
    },
    /// Return an archived Session to active lists and restart its inactivity period.
    RestoreSession {
        command_id: String,
        session_id: String,
    },
    /// Archive Sessions inactive for this many whole days (1 to 90); none turns it off.
    SetInactivityArchive {
        command_id: String,
        days: Option<u32>,
    },
    PromoteFolder {
        command_id: String,
        folder: String,
    },
    SelectSession {
        command_id: String,
        session_id: Option<String>,
    },
    AnswerRequest {
        command_id: String,
        session_id: String,
        request_id: String,
        option_id: String,
    },
    AnswerQuestion {
        command_id: String,
        session_id: String,
        request_id: String,
        answers: Vec<QuestionAnswer>,
    },
    QueueMessage {
        /// Queue from the Stopping composer waits for Resume, even after this Turn settles.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        stopping_turn_id: Option<String>,
        command_id: String,
        session_id: String,
        text: String,
        model_selection: ModelSelection,
    },
    RemoveQueuedMessage {
        command_id: String,
        session_id: String,
        message_id: String,
    },
    /// Replace a waiting queued message's text and attachments. Its place in the
    /// queue and its captured model, effort and work modes stay. `attachment_ids`
    /// lists the message's attachments after the edit, in order: ones it keeps and
    /// ones prepared for this Session's draft.
    EditQueuedMessage {
        command_id: String,
        session_id: String,
        message_id: String,
        text: String,
        attachment_ids: Vec<String>,
        /// The message's Skills after the edit; none keeps them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        skills: Option<Vec<SkillSelection>>,
    },
    PauseQueue {
        command_id: String,
        session_id: String,
    },
    ResumeQueue {
        command_id: String,
        session_id: String,
    },
    ContinueInterruptedTurn {
        command_id: String,
        session_id: String,
        turn_id: String,
    },
    CancelRestartContinuation {
        command_id: String,
        session_id: String,
        turn_id: String,
    },
    /// GEN-72: continue a Session whose latest Turn stopped at a usage limit.
    ResumeLimitedTurn {
        command_id: String,
        session_id: String,
        turn_id: String,
    },
    /// GEN-73: the app compacts an idle Session before its prompt cache
    /// expires. Only the Session's own wake starts it; any other is refused.
    CompactIdleSession {
        command_id: String,
        session_id: String,
        turn_id: String,
    },
    /// GEN-72: Resume at reset when enabled, Cancel otherwise.
    SetLimitAutoResume {
        command_id: String,
        session_id: String,
        turn_id: String,
        enabled: bool,
    },
    /// A message with attachments, Skills or both, through the same first, next
    /// or queued operation as text alone.
    SubmitAttachedMessage {
        command_id: String,
        target: AttachedMessageTarget,
        text: String,
        attachment_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        skills: Option<Vec<SkillSelection>>,
    },
    CreateFork {
        command_id: String,
        session_id: String,
        /// Omitted for the latest available point in a Session menu.
        turn_id: Option<String>,
    },
    SendMessage {
        command_id: String,
        session_id: String,
        text: String,
    },
    StartSideChat {
        command_id: String,
        session_id: String,
        text: String,
    },
    SetSideChatClosed {
        command_id: String,
        session_id: String,
        closed: bool,
    },
    StartSession {
        command_id: String,
        text: String,
        expected_draft_revision: Option<String>,
    },
    StopBackgroundTask {
        command_id: String,
        session_id: String,
        task_id: String,
    },
    StopAllBackgroundTasks {
        command_id: String,
        session_id: String,
    },
    Interrupt {
        command_id: String,
        session_id: String,
        turn_id: String,
    },
}

/// A local delivery can open a Session or address an existing composer.
/// This Rust view includes nested targets without changing the wire format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageScope<'a> {
    New,
    Session(&'a str),
}

impl Command {
    pub fn message_scope(&self) -> Option<MessageScope<'_>> {
        match self {
            Self::StartSession { .. }
            | Self::SubmitAttachedMessage {
                target: AttachedMessageTarget::Draft { .. },
                ..
            } => Some(MessageScope::New),
            Self::SendMessage { session_id, .. }
            | Self::QueueMessage { session_id, .. }
            | Self::SteerTurn { session_id, .. }
            | Self::SubmitAttachedMessage {
                target:
                    AttachedMessageTarget::Session { session_id }
                    | AttachedMessageTarget::Queue { session_id, .. }
                    | AttachedMessageTarget::Steer { session_id, .. },
                ..
            } => Some(MessageScope::Session(session_id)),
            _ => None,
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::ConfigureSessionModel { command_id, .. }
            | Self::AddProviderProfile { command_id, .. }
            | Self::EditProviderProfile { command_id, .. }
            | Self::RemoveProviderProfile { command_id, .. }
            | Self::RemoveProvider { command_id, .. }
            | Self::RestoreProvider { command_id, .. }
            | Self::SteerTurn { command_id, .. }
            | Self::SteerQueuedMessage { command_id, .. }
            | Self::ConfigureWorkModes { command_id, .. }
            | Self::RecheckProvider { command_id, .. }
            | Self::InstallProvider { command_id, .. }
            | Self::CancelProviderInstall { command_id, .. }
            | Self::SignInProvider { command_id, .. }
            | Self::CancelProviderSignIn { command_id, .. }
            | Self::OpenUsageLimits { command_id }
            | Self::RefreshUsageLimits { command_id, .. }
            | Self::WatchUsageLimits { command_id, .. }
            | Self::WatchResourceUsage { command_id, .. }
            | Self::RefreshProviderUpdates { command_id, .. }
            | Self::UpdateProviders { command_id, .. }
            | Self::DismissProviderUpdate { command_id, .. }
            | Self::SetProviderUpdateChecks { command_id, .. }
            | Self::SaveSetting { command_id, .. }
            | Self::ClearSetting { command_id, .. }
            | Self::SelectProvider { command_id, .. }
            | Self::Configure { command_id, .. }
            | Self::AddProject { command_id, .. }
            | Self::RenameProject { command_id, .. }
            | Self::PinProject { command_id, .. }
            | Self::MoveProject { command_id, .. }
            | Self::RemoveProject { command_id, .. }
            | Self::RenameSession { command_id, .. }
            | Self::PinSession { command_id, .. }
            | Self::MarkSession { command_id, .. }
            | Self::DeleteSession { command_id, .. }
            | Self::ChooseDraftWorkspace { command_id, .. }
            | Self::ArchiveSession { command_id, .. }
            | Self::ArchiveWithDelegatedTasks { command_id, .. }
            | Self::CancelArchiveWait { command_id, .. }
            | Self::RestoreSession { command_id, .. }
            | Self::SetInactivityArchive { command_id, .. }
            | Self::PromoteFolder { command_id, .. }
            | Self::SelectSession { command_id, .. }
            | Self::AnswerRequest { command_id, .. }
            | Self::AnswerQuestion { command_id, .. }
            | Self::QueueMessage { command_id, .. }
            | Self::RemoveQueuedMessage { command_id, .. }
            | Self::EditQueuedMessage { command_id, .. }
            | Self::PauseQueue { command_id, .. }
            | Self::ResumeQueue { command_id, .. }
            | Self::ContinueInterruptedTurn { command_id, .. }
            | Self::CancelRestartContinuation { command_id, .. }
            | Self::ResumeLimitedTurn { command_id, .. }
            | Self::CompactIdleSession { command_id, .. }
            | Self::SetLimitAutoResume { command_id, .. }
            | Self::SubmitAttachedMessage { command_id, .. }
            | Self::CreateFork { command_id, .. }
            | Self::SendMessage { command_id, .. }
            | Self::StartSideChat { command_id, .. }
            | Self::SetSideChatClosed { command_id, .. }
            | Self::StartSession { command_id, .. }
            | Self::StopBackgroundTask { command_id, .. }
            | Self::StopAllBackgroundTasks { command_id, .. }
            | Self::Interrupt { command_id, .. } => command_id,
        }
    }

    /// The Session this command names, if it names one.
    pub fn session_id(&self) -> Option<&str> {
        match self {
            Self::ConfigureSessionModel { session_id, .. }
            | Self::SteerTurn { session_id, .. }
            | Self::SteerQueuedMessage { session_id, .. }
            | Self::AnswerRequest { session_id, .. }
            | Self::AnswerQuestion { session_id, .. }
            | Self::QueueMessage { session_id, .. }
            | Self::RemoveQueuedMessage { session_id, .. }
            | Self::EditQueuedMessage { session_id, .. }
            | Self::PauseQueue { session_id, .. }
            | Self::ResumeQueue { session_id, .. }
            | Self::CreateFork { session_id, .. }
            | Self::SendMessage { session_id, .. }
            | Self::StartSideChat { session_id, .. }
            | Self::SetSideChatClosed { session_id, .. }
            | Self::ContinueInterruptedTurn { session_id, .. }
            | Self::CancelRestartContinuation { session_id, .. }
            | Self::ResumeLimitedTurn { session_id, .. }
            | Self::CompactIdleSession { session_id, .. }
            | Self::SetLimitAutoResume { session_id, .. }
            | Self::StopBackgroundTask { session_id, .. }
            | Self::StopAllBackgroundTasks { session_id, .. }
            | Self::Interrupt { session_id, .. }
            | Self::RenameSession { session_id, .. }
            | Self::PinSession { session_id, .. }
            | Self::MarkSession { session_id, .. }
            | Self::DeleteSession { session_id, .. }
            | Self::ArchiveSession { session_id, .. }
            | Self::ArchiveWithDelegatedTasks { session_id, .. }
            | Self::CancelArchiveWait { session_id, .. }
            | Self::RestoreSession { session_id, .. } => Some(session_id),
            Self::ConfigureWorkModes { session_id, .. }
            | Self::SelectSession { session_id, .. } => session_id.as_deref(),
            Self::AddProviderProfile { .. }
            | Self::EditProviderProfile { .. }
            | Self::RemoveProviderProfile { .. }
            | Self::RemoveProvider { .. }
            | Self::RestoreProvider { .. }
            | Self::RecheckProvider { .. }
            | Self::InstallProvider { .. }
            | Self::CancelProviderInstall { .. }
            | Self::SignInProvider { .. }
            | Self::CancelProviderSignIn { .. }
            | Self::OpenUsageLimits { .. }
            | Self::RefreshUsageLimits { .. }
            | Self::WatchUsageLimits { .. }
            | Self::WatchResourceUsage { .. }
            | Self::RefreshProviderUpdates { .. }
            | Self::UpdateProviders { .. }
            | Self::DismissProviderUpdate { .. }
            | Self::SetProviderUpdateChecks { .. }
            | Self::SetInactivityArchive { .. }
            | Self::SaveSetting { .. }
            | Self::ClearSetting { .. }
            | Self::SelectProvider { .. }
            | Self::Configure { .. }
            | Self::AddProject { .. }
            | Self::RenameProject { .. }
            | Self::PinProject { .. }
            | Self::MoveProject { .. }
            | Self::RemoveProject { .. }
            | Self::PromoteFolder { .. }
            | Self::SubmitAttachedMessage { .. }
            | Self::ChooseDraftWorkspace { .. }
            | Self::StartSession { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommandReceipt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider_profile_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub command_id: String,
    pub accepted: bool,
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub error: Option<String>,
    /// A refused archive's blocker, typed where the refusal offers a way
    /// past it (GEN-69); `error` words it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archive_blocker: Option<ArchiveBlocker>,
    /// Which refusal this is, when a caller acts on it; `error` words it.
    /// A receipt an older build saved has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refusal: Option<CommandRefusal>,
}

/// The refusals a caller acts on, set by the queue and steering commands and
/// for an archived Session. Every other refusal is only shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CommandRefusal {
    /// The queue cannot resume while a Stop still settles.
    StopSettling,
    /// An earlier steering request has not settled.
    SteerSettling,
    /// The queued message is already starting its Turn.
    DeliveryStarting,
    /// The queued message has started or was removed.
    MessageNotQueued,
    EmptyMessage,
    ProviderInstanceUnavailable,
    SessionDeleting,
    SessionArchived,
    ForkNotStarted,
    SteeringClosed,
    HistoryLimitReached,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
    pub default_effort: String,
    pub is_default: bool,
    /// The modes the provider offers with this model; absent when it offers none.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "known_modes"
    )]
    #[ts(optional, as = "Option<Vec<ModelMode>>")]
    pub modes: Vec<ModelMode>,
    /// Whose model it is, where one provider lists several sources (OpenCode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source: Option<String>,
}

/// Operations implemented through the adapter, independent of CLI protocol claims.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title_generation: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_steering: Option<bool>,
    pub continuation: bool,
    pub interrupt: bool,
    pub approvals: bool,
    pub steering: bool,
    pub questions: bool,
    pub rollback: bool,
    pub fork: bool,
    pub attachments: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ProviderCompatibility {
    Supported,
    #[default]
    Unknown,
    Unsupported {
        message: String,
    },
    Broken {
        message: String,
    },
}

impl ProviderCompatibility {
    pub fn refusal(&self) -> Option<&str> {
        match self {
            Self::Broken { message } => Some(message),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAvailability {
    pub executable: String,
    pub version: String,
    #[serde(default)]
    pub compatibility: ProviderCompatibility,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title_unavailable_reason: Option<String>,
    pub models: Vec<ModelInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProviderUpdateState {
    Available,
    Updating,
    Updated,
    Failed,
    Outdated,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUpdate {
    pub provider_instance: String,
    pub state: ProviderUpdateState,
    // Null when the installed version could not be verified after the installer ran.
    pub current_version: Option<String>,
    pub latest_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub manual_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fallback_command: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderManualUpdate {
    pub provider_instance: String,
    pub command: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProviderUpdateCheckState {
    Checking,
    Current,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUpdates {
    pub checks_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub check_state: Option<ProviderUpdateCheckState>,
    pub entries: Vec<ProviderUpdate>,
    #[serde(default)]
    pub manual_commands: Vec<ProviderManualUpdate>,
}

/// Catalog from the most recent successful check, not proof of current availability.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCatalog {
    pub version: String,
    pub models: Vec<ModelInfo>,
}

/// A sign-in started from the app: running (with the address the CLI printed, if any) or failed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSignIn {
    pub running: bool,
    pub url: Option<String>,
    pub error: Option<String>,
}

/// An installation started from the app: running, or the reason it failed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInstall {
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProviderCheckFailure {
    Missing,
    SignedOut,
    AuthenticationRejected,
    InvalidWorkspace,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCheck {
    /// The cause of this check's error, independent of the displayed message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure: Option<ProviderCheckFailure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub catalog_revision: Option<String>,
    /// The provider's own sign-in, while it runs or after it failed (GEN-223).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sign_in: Option<ProviderSignIn>,
    /// The maker's installer, while it runs or after it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub install: Option<ProviderInstall>,
    #[serde(default)]
    pub work_mode_catalog: Option<WorkModeCatalog>,
    pub provider_instance: String,
    pub provider: String,
    pub capabilities: ProviderCapabilities,
    pub check_required: bool,
    pub checking: bool,
    pub availability: Option<ProviderAvailability>,
    pub last_successful_catalog: Option<ProviderCatalog>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DraftState {
    pub work_mode_revision: String,
    #[serde(default)]
    pub work_modes: Option<WorkModes>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub checkout: Option<WorkspaceCheckout>,
    /// Where the first message works in a Git project; absent means the checkout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace_choice: Option<WorkspaceChoice>,
    /// The folder the first message works in when it is not `workspace`:
    /// inside the chosen existing worktree. The slash menu lists its Skills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub launch_workspace: Option<String>,
    /// Why this platform cannot put a new Session in a worktree; absent
    /// where it can. New session then offers no worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub worktrees_unavailable: Option<String>,
    pub provider_instance: String,
    pub project_id: Option<String>,
    pub workspace: String,
    pub provider: String,
    pub checking: bool,
    pub availability: Option<ProviderAvailability>,
    pub selection: Option<ModelSelection>,
    pub error: Option<String>,
    pub runtime_mode: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub change: String,
    pub diff: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkStatus {
    Unconfirmed,
    Running,
    Succeeded,
    Failed,
    Declined,
    Interrupted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkItem {
    pub title: String,
    pub status: WorkStatus,
    pub output: String,
    #[serde(default)]
    pub output_dropped_bytes: u32,
    pub changes: Vec<FileChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<ToolAction>,
}

/// What a tool call did, as its adapter reads it from the provider's own data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ToolActionKind {
    Command,
    Read,
    List,
    Search,
    Edit,
    Create,
    Web,
    Mcp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ToolAction {
    pub kind: ToolActionKind,
    /// The file, folder, pattern, query or command shown after the verb; empty when unknown.
    pub target: String,
    /// The provider's own one-line description of the call, when it wrote one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub intent: Option<String>,
    // The workspace-relative or absolute path of one openable file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    /// A finished command's exit code, when the provider reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exit_code: Option<i32>,
    /// How long the call took, when the provider reported it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub duration_ms: Option<u32>,
}

impl ToolAction {
    /// Longest target or intent kept, in characters: both are one display line, never the full text.
    pub const LINE_CHARS: usize = 240;

    pub fn new(kind: ToolActionKind, target: &str, intent: Option<&str>) -> Self {
        Self {
            kind,
            target: display_line(target),
            intent: intent.map(display_line).filter(|line| !line.is_empty()),
            path: None,
            exit_code: None,
            duration_ms: None,
        }
    }
}

fn display_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("").trim();
    match line.char_indices().nth(ToolAction::LINE_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalOption {
    pub id: String,
    pub label: String,
    pub detail: String,
    /// What choosing it decides, where its adapter knows exactly; absent
    /// for an option that saves a rule, grants more than the one action,
    /// cancels the Turn or consents for the user. A parent's agent chooses
    /// only an option that says (GEN-69).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<ApprovalOptionKind>,
}

/// What an approval option decides (GEN-69).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalOptionKind {
    /// Allows this one action once, and nothing more.
    AllowOnce,
    /// Refuses this action and nothing more; the agent may go on. Not a
    /// cancel of the Turn.
    Deny,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub header: Option<String>,
    pub prompt: String,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
    pub allow_free_text: bool,
    pub optional: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct QuestionAnswer {
    pub question_id: String,
    pub option_ids: Vec<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct QuestionRequest {
    pub questions: Vec<Question>,
    pub answers: Option<Vec<QuestionAnswer>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RequestStatus {
    Pending,
    Resolved,
    Cancelled,
    Expired,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    #[serde(default)]
    pub question: Option<QuestionRequest>,
    pub id: String,
    pub turn_id: String,
    pub provider_reference: String,
    pub item_id: Option<String>,
    pub title: String,
    pub subject: String,
    pub is_command: bool,
    pub reason: String,
    pub scope: String,
    pub details: String,
    pub options: Vec<ApprovalOption>,
    pub status: RequestStatus,
    pub selected_option: Option<String>,
    pub response_submitted: bool,
    pub uncertain: bool,
    /// The `subagent` Item whose child asks; absent for the parent's own Requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_item_id: Option<String>,
    /// That child's title when it asked, for the card that names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_title: Option<String>,
}

/// Why a Session of a removed built-in provider cannot continue. Restoring the provider clears it.
pub const PROVIDER_REMOVED_REASON: &str =
    "This session's provider was removed. Add it back in Settings → Providers to continue.";
/// Why a Session of a removed or rebound provider profile cannot continue. It stays.
pub const PROFILE_RETIRED_REASON: &str = "The original provider profile was removed or now uses a different configuration directory or driver";

pub fn typescript() -> String {
    let config = ts_rs::Config::default();
    let declarations = vec![
        BackgroundTaskKind::decl(&config),
        BackgroundTaskEnd::decl(&config),
        BackgroundTaskState::decl(&config),
        BackgroundTask::decl(&config),
        BackgroundTaskOutput::decl(&config),
        BackgroundTasksSnapshot::decl(&config),
        MessageAttachmentKind::decl(&config),
        MessageAttachment::decl(&config),
        MessageAttachmentInput::decl(&config),
        AttachedMessageTarget::decl(&config),
        MessageAttachmentContent::decl(&config),
        SessionAttachmentPage::decl(&config),
        StorageFault::decl(&config),
        StorageState::decl(&config),
        LocalErrorLogSnapshot::decl(&config),
        Setting::decl(&config),
        SettingsSnapshot::decl(&config),
        KeepAwakeMode::decl(&config),
        KeepAwakeState::decl(&config),
        KeepAwakeStatus::decl(&config),
        TitleModelSelection::decl(&config),
        AppearanceMode::decl(&config),
        ColorTheme::decl(&config),
        ThemeColors::decl(&config),
        Translucency::decl(&config),
        MotionPreference::decl(&config),
        NewSessionScene::decl(&config),
        SceneMovement::decl(&config),
        SceneStrength::decl(&config),
        SceneBehindText::decl(&config),
        CustomSceneFile::decl(&config),
        CustomScenes::decl(&config),
        InterfaceFont::decl(&config),
        ConversationWidth::decl(&config),
        ConversationFont::decl(&config),
        CodeFont::decl(&config),
        AppearancePreferences::decl(&config),
        ReasoningDetail::decl(&config),
        ToolDetail::decl(&config),
        SessionViewPreferences::decl(&config),
        EditorPreference::decl(&config),
        EditorOpenRequest::decl(&config),
        EditorOpenResult::decl(&config),
        ProviderDriver::decl(&config),
        ProviderProfileConfig::decl(&config),
        ProviderProfile::decl(&config),
        ProviderCapabilities::decl(&config),
        ModelMode::decl(&config),
        HiddenModels::decl(&config),
        ModelInfo::decl(&config),
        ProviderCompatibility::decl(&config),
        ProviderAvailability::decl(&config),
        ProviderCatalog::decl(&config),
        ProviderSignIn::decl(&config),
        ProviderInstall::decl(&config),
        ProviderCheckFailure::decl(&config),
        ProviderCheck::decl(&config),
        ProviderUpdateState::decl(&config),
        ProviderUpdate::decl(&config),
        ProviderManualUpdate::decl(&config),
        ProviderUpdateCheckState::decl(&config),
        ProviderUpdates::decl(&config),
        UsageWindowKind::decl(&config),
        UsageWindow::decl(&config),
        UsageLimitsUnavailable::decl(&config),
        UsageLimitsReport::decl(&config),
        ProviderUsageLimits::decl(&config),
        ResourceFigures::decl(&config),
        ResourceRowSession::decl(&config),
        ResourceUsageRow::decl(&config),
        ResourceCoverage::decl(&config),
        ResourceUsageSample::decl(&config),
        ExtensionKind::decl(&config),
        ExtensionWriter::decl(&config),
        SkillFile::decl(&config),
        LocalExtension::decl(&config),
        ExtensionFile::decl(&config),
        PluginComparison::decl(&config),
        PluginMarket::decl(&config),
        MarketProfile::decl(&config),
        PluginAction::decl(&config),
        MarketPlugin::decl(&config),
        PluginChange::decl(&config),
        MarketplaceRequest::decl(&config),
        ExtensionInventory::decl(&config),
        ExtensionEdit::decl(&config),
        ExtensionChange::decl(&config),
        ServerSignIn::decl(&config),
        AddedBy::decl(&config),
        RegistryServer::decl(&config),
        RegistrySearch::decl(&config),
        RepositorySkill::decl(&config),
        SkillRepository::decl(&config),
        ServerAction::decl(&config),
        ProposedEntry::decl(&config),
        ProposedChange::decl(&config),
        ExtensionProposal::decl(&config),
        ProviderCommandKind::decl(&config),
        ProviderCommandSource::decl(&config),
        ProviderCommand::decl(&config),
        CommandCatalogState::decl(&config),
        CommandCatalog::decl(&config),
        SkillSelection::decl(&config),
        UsagePeriod::decl(&config),
        UsageHistoryQuery::decl(&config),
        UsageBucketSize::decl(&config),
        UsageTokenTotals::decl(&config),
        UsageCostSplit::decl(&config),
        UsageTotals::decl(&config),
        UsageSourceState::decl(&config),
        UsageSource::decl(&config),
        UsageProviderHistory::decl(&config),
        UsageBucketProvider::decl(&config),
        UsageHistoryBucket::decl(&config),
        UsageModelHistory::decl(&config),
        ClaudeSubagentUsage::decl(&config),
        UsageHistory::decl(&config),
        DraftState::decl(&config),
        FileChange::decl(&config),
        WorkStatus::decl(&config),
        WorkItem::decl(&config),
        ToolActionKind::decl(&config),
        ToolAction::decl(&config),
        ApprovalOptionKind::decl(&config),
        ApprovalOption::decl(&config),
        QuestionOption::decl(&config),
        Question::decl(&config),
        QuestionAnswer::decl(&config),
        QuestionRequest::decl(&config),
        RequestStatus::decl(&config),
        ApprovalRequest::decl(&config),
        InteractionMode::decl(&config),
        WorkModes::decl(&config),
        PermissionLevel::decl(&config),
        WorkModeInfo::decl(&config),
        WorkModeCatalog::decl(&config),
        ModelSelection::decl(&config),
        SteerStatus::decl(&config),
        SteerReceipt::decl(&config),
        MessageQueue::decl(&config),
        QueuedMessage::decl(&config),
        TaskStatus::decl(&config),
        TurnTask::decl(&config),
        TurnTasks::decl(&config),
        TokenCounts::decl(&config),
        TurnUsageSource::decl(&config),
        TurnUsageCoverage::decl(&config),
        TurnUsageScope::decl(&config),
        TurnUsage::decl(&config),
        TurnContextUsage::decl(&config),
        TurnProgress::decl(&config),
        TurnStatus::decl(&config),
        TurnOrigin::decl(&config),
        CompactionTrigger::decl(&config),
        CompactionState::decl(&config),
        Compaction::decl(&config),
        IdleCompaction::decl(&config),
        TurnChangesKind::decl(&config),
        TurnFile::decl(&config),
        TurnChangesUnavailableReason::decl(&config),
        TurnChanges::decl(&config),
        Turn::decl(&config),
        ChildRequestKind::decl(&config),
        ChildRequestNotice::decl(&config),
        ItemKind::decl(&config),
        SubagentState::decl(&config),
        SubagentFact::decl(&config),
        SubagentLoss::decl(&config),
        SubagentOrigin::decl(&config),
        Subagent::decl(&config),
        Item::decl(&config),
        Session::decl(&config),
        Project::decl(&config),
        RemovedProvider::decl(&config),
        RestartContinuation::decl(&config),
        Snapshot::decl(&config),
        EngineEvent::decl(&config),
        ConnectionEvent::decl(&config),
        Command::decl(&config),
        CommandReceipt::decl(&config),
        CommandRefusal::decl(&config),
        ArchiveReason::decl(&config),
        SessionArchive::decl(&config),
        ArchiveDelegatedTasks::decl(&config),
        RunningDelegatedTask::decl(&config),
        ArchiveBlocker::decl(&config),
        ArchiveWaitState::decl(&config),
        ArchiveWait::decl(&config),
        TurnLimit::decl(&config),
        LimitContinuation::decl(&config),
        SessionLimit::decl(&config),
        ArchivedSession::decl(&config),
        ArchivedSessionQuery::decl(&config),
        ArchivedSessionPage::decl(&config),
        ExternalOrigin::decl(&config),
        ExternalSession::decl(&config),
        ExternalSessions::decl(&config),
        SessionSearchQuery::decl(&config),
        SearchRange::decl(&config),
        SessionTitleMatch::decl(&config),
        MessageAuthor::decl(&config),
        SessionMessageMatch::decl(&config),
        SessionSearchResults::decl(&config),
        SessionFindPosition::decl(&config),
        SessionFindQuery::decl(&config),
        SessionFindTarget::decl(&config),
        SessionFindResults::decl(&config),
        SessionFork::decl(&config),
        ForkMarker::decl(&config),
        DelegatedBy::decl(&config),
        ChildRequests::decl(&config),
        SubagentWait::decl(&config),
        SessionSummary::decl(&config),
        EngineUpdate::decl(&config),
        ContentField::decl(&config),
        OutputDeletionPreview::decl(&config),
        HistoryWindow::decl(&config),
        HistoryTextWindow::decl(&config),
        HistoryItemCollection::decl(&config),
        HistoryPage::<HistoryItem>::decl(&config),
        HistoryTextRef::decl(&config),
        HistoryTextValue::decl(&config),
        HistoryTextChunk::decl(&config),
        ChangedLines::decl(&config),
        HistoryWorkItem::decl(&config),
        HistoryItem::decl(&config),
        TurnOverview::decl(&config),
        SessionControl::decl(&config),
        HistoryRequest::decl(&config),
        HistoryFileChange::decl(&config),
        HistoryQuestionAnswer::decl(&config),
        HistoryQuestionSelection::decl(&config),
        HistoryReadErrorCode::decl(&config),
        HistoryReadError::decl(&config),
        WorkspaceChangeLayer::decl(&config),
        WorkspaceChangeKind::decl(&config),
        WorkspacePatchAvailability::decl(&config),
        WorkspaceFileChange::decl(&config),
        WorkspaceChangesData::decl(&config),
        WorkspaceCheckout::decl(&config),
        WorkspaceCheckoutEntry::decl(&config),
        WorkspaceChangesSnapshot::decl(&config),
        BranchTarget::decl(&config),
        BranchEntry::decl(&config),
        BranchList::decl(&config),
        SwitchBranchRequest::decl(&config),
        BranchSwitchOutcome::decl(&config),
        WorkspaceChoice::decl(&config),
        WorktreeEntry::decl(&config),
        WorktreeList::decl(&config),
        SessionWorktreeState::decl(&config),
        WorktreeProvenance::decl(&config),
        SessionWorktree::decl(&config),
        SessionDeletionPreview::decl(&config),
        WorktreeDeletionPreview::decl(&config),
        WorktreeRemovalOutcome::decl(&config),
        ListWorkspaceDirectoryRequest::decl(&config),
        WorkspaceMentionIndex::decl(&config),
        WorkspaceDirectoryPage::decl(&config),
        WorkspaceDirectoryOutcome::decl(&config),
        WorkspaceDirectoryEntry::decl(&config),
        WorkspaceDirectoryEntryKind::decl(&config),
        WorkspaceIgnoreState::decl(&config),
        ReadWorkspaceFileRequest::decl(&config),
        WorkspaceFileRead::decl(&config),
        WorkspacePreviewFormat::decl(&config),
        WorkspaceFileContent::decl(&config),
        WorkspaceTextLimit::decl(&config),
        WorkspaceImageFailure::decl(&config),
        PagePreview::decl(&config),
    ];
    let declarations = declarations
        .into_iter()
        .chain(remote::declarations(&config))
        .chain(remote_agent::declarations(&config))
        .chain(remote_client::declarations(&config))
        .chain(remote_directory::declarations(&config))
        .chain(remote_io::declarations(&config))
        .chain(remote_lifecycle::declarations(&config))
        .chain(remote_models::declarations(&config))
        .chain(remote_queue::declarations(&config));
    // The user took these Sessions' provider away, so the shell does not show them as errors.
    let retired_reasons = [PROVIDER_REMOVED_REASON, PROFILE_RETIRED_REASON]
        .map(|reason| format!("  {reason:?}"))
        .join(",\n");
    format!(
        "// Generated by bytebite-code-contracts. Do not edit.\n{}\n\nexport const providerRemovedReasons: readonly string[] = [\n{retired_reasons}\n];\n",
        // ts-rs leaves a separator space before a field's multiline documentation.
        declarations
            .map(|s| format!("export {s}"))
            .collect::<Vec<_>>()
            .join("\n\n")
            .replace(" \n", "\n")
    )
}
