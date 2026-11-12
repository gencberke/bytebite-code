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
    #[serde(default)]
    pub position: u32,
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
    #[serde(default)]
    pub position: u32,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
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
    pub latest_turn_status: TurnStatus,
    pub latest_model_selection: ModelSelection,
    pub pending_requests: u32,
}

impl Session {
    pub fn summary(&self) -> SessionSummary {
        let turn = self.turns.last().expect("Session has a Turn");
        SessionSummary {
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
            latest_turn_status: turn.status,
            latest_model_selection: turn.model_selection.clone(),
            pending_requests: self
                .requests
                .iter()
                .filter(|r| r.status == RequestStatus::Pending)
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
pub struct SessionDetail {
    pub sequence: u32,
    pub session: Session,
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
    pub projects: Vec<Project>,
    pub runtime_recovery_error: Option<String>,
    pub storage: Option<StorageState>,
    // u32 is represented exactly by both JSON and JavaScript. No u64/bigint seam.
    pub sequence: u32,
    pub sessions: Vec<SessionSummary>,
    pub setup: Option<SetupState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EngineEvent {
    pub sequence: u32,
    pub update: EntityUpdate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EntityUpdate {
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
    ContentAppended {
        session_id: String,
        item_id: String,
        field: ContentField,
        fragment: String,
        #[serde(default)]
        trim_start_bytes: u32,
    },
    DraftChanged {
        setup: Option<SetupState>,
    },
    StorageChanged {
        storage: StorageState,
    },
    RuntimeRecoveryChanged {
        error: Option<String>,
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
    SendMessage {
        command_id: String,
        session_id: String,
        text: String,
    },
    AcknowledgeVersion {
        command_id: String,
        provider_instance: String,
        version: String,
    },
    StartSession {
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
            | Self::AddProject { command_id, .. }
            | Self::RenameProject { command_id, .. }
            | Self::PinProject { command_id, .. }
            | Self::MoveProject { command_id, .. }
            | Self::RemoveProject { command_id, .. }
            | Self::RenameSession { command_id, .. }
            | Self::PinSession { command_id, .. }
            | Self::MarkSession { command_id, .. }
            | Self::DeleteSession { command_id, .. }
            | Self::PromoteFolder { command_id, .. }
            | Self::SelectSession { command_id, .. }
            | Self::AnswerRequest { command_id, .. }
            | Self::SendMessage { command_id, .. }
            | Self::AcknowledgeVersion { command_id, .. }
            | Self::StartSession { command_id, .. }
            | Self::Interrupt { command_id, .. } => command_id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommandReceipt {
    #[serde(default)]
    pub project_id: Option<String>,
    pub command_id: String,
    pub accepted: bool,
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub error: Option<String>,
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
    pub tested: bool,
    pub models: Vec<ModelInfo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    pub project_id: Option<String>,
    pub untested_version: Option<String>,
    pub acknowledged_version: Option<String>,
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
        Project::decl(&config),
        Snapshot::decl(&config),
        EngineEvent::decl(&config),
        ConnectionEvent::decl(&config),
        Command::decl(&config),
        CommandReceipt::decl(&config),
        SessionSummary::decl(&config),
        SessionDetail::decl(&config),
        EntityUpdate::decl(&config),
        ContentField::decl(&config),
    ];
    format!(
        "// Generated by sphyrna-contracts. Do not edit.\n{}\n",
        declarations.map(|s| format!("export {s}")).join("\n\n")
    )
}
