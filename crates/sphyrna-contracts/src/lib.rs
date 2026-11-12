use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelSelection {
    pub provider: String,
    pub model: String,
    pub effort: Option<String>,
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

impl TurnStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Working | Self::Stopping)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub id: String,
    pub session_id: String,
    pub model_selection: ModelSelection,
    pub runtime_mode: String,
    pub status: TurnStatus,
    pub error: Option<String>,
    pub started_at_ms: f64,
    pub settled_at_ms: Option<f64>,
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
    Notice,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub completed: bool,
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub kind: ItemKind,
    pub text: String,
    pub created_at_ms: f64,
    pub provider_reference: Option<String>,
    pub work: Option<WorkItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub title: String,
    pub workspace: String,
    pub provider: String,
    pub turns: Vec<Turn>,
    pub items: Vec<Item>,
    pub requests: Vec<ApprovalRequest>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StorageState {
    pub path: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub storage: Option<StorageState>,
    // u32 is represented exactly by both JSON and JavaScript. No u64/bigint seam.
    pub sequence: u32,
    pub sessions: Vec<Session>,
    pub setup: Option<SetupState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EngineEvent {
    pub storage: Option<StorageState>,
    pub sequence: u32,
    pub session: Option<Session>,
    pub setup: Option<SetupState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "event", rename_all = "camelCase")]
pub enum ConnectionEvent {
    Update(Box<EngineEvent>),
    ResyncRequired,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    Configure {
        command_id: String,
        workspace: String,
        model: Option<String>,
        effort: Option<String>,
    },
    AnswerRequest {
        command_id: String,
        session_id: String,
        request_id: String,
        option_id: String,
    },
    SubmitFirstMessage {
        command_id: String,
        text: String,
    },
    Interrupt {
        command_id: String,
        session_id: String,
        turn_id: String,
    },
}

impl Command {
    pub fn id(&self) -> &str {
        match self {
            Self::Configure { command_id, .. }
            | Self::AnswerRequest { command_id, .. }
            | Self::SubmitFirstMessage { command_id, .. }
            | Self::Interrupt { command_id, .. } => command_id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommandReceipt {
    pub command_id: String,
    pub accepted: bool,
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DevelopmentContext {
    pub workspace: String,
    pub provider: String,
    pub model: String,
    pub in_memory: bool,
    pub setup_required: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
    pub default_effort: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAvailability {
    pub executable: String,
    pub version: String,
    pub models: Vec<ModelInfo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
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
    pub changes: Vec<FileChange>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalOption {
    pub id: String,
    pub label: String,
    pub detail: String,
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
}

pub fn typescript() -> String {
    let config = ts_rs::Config::default();
    let declarations = [
        StorageState::decl(&config),
        ModelInfo::decl(&config),
        ProviderAvailability::decl(&config),
        SetupState::decl(&config),
        FileChange::decl(&config),
        WorkStatus::decl(&config),
        WorkItem::decl(&config),
        ApprovalOption::decl(&config),
        RequestStatus::decl(&config),
        ApprovalRequest::decl(&config),
        ModelSelection::decl(&config),
        TurnStatus::decl(&config),
        Turn::decl(&config),
        ItemKind::decl(&config),
        Item::decl(&config),
        Session::decl(&config),
        Snapshot::decl(&config),
        EngineEvent::decl(&config),
        ConnectionEvent::decl(&config),
        Command::decl(&config),
        CommandReceipt::decl(&config),
        DevelopmentContext::decl(&config),
    ];
    format!(
        "// Generated by sphyrna-contracts. Do not edit.\n{}\n",
        declarations.map(|s| format!("export {s}")).join("\n\n")
    )
}
