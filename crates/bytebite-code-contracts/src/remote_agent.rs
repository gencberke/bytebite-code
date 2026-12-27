//! Narrow remote projections. Caller identity and permissions come from the host.
use super::*;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Payloads travel separately. The final immutable intent binds their order,
/// display names, lengths and contents, never host paths or attachment IDs.
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteMessageFile {
    pub name: String,
    pub size_bytes: u32,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteAgentCall {
    MessageBlock {
        session_id: String,
        intent_id: String,
        index: u16,
        offset: u32,
        data_base64: String,
    },
    /// The active reader can resume a bounded, contiguous history projection.
    /// A missing checkpoint establishes a new baseline.
    SessionChanges {
        session_id: String,
        epoch: String,
        after: Option<u32>,
    },
    Mentions {
        session_id: String,
    },
    LaunchProviders {
        session_id: String,
    },
    Models {
        session_id: String,
    },
    SetModel {
        session_id: String,
        revision: String,
        intent_id: String,
        selection: ModelSelection,
    },
    SessionAction {
        session_id: String,
        intent_id: String,
        action: RemoteSessionAction,
    },
    QueueAction {
        session_id: String,
        revision: String,
        intent_id: String,
        action: RemoteQueueAction,
    },
    ImportPreview {
        session_id: String,
        revision: String,
    },
    ImportSession {
        session_id: String,
        revision: String,
        source_revision: String,
    },
    Search {
        query: SessionSearchQuery,
        titles_only: bool,
    },
    Find {
        query: SessionFindQuery,
    },
    Diff {
        session_id: String,
    },
    Overview {
        offset: u32,
        archived: bool,
    },
    SessionRows {
        session_ids: Vec<String>,
    },
    SessionView {
        session_id: String,
    },
    Timeline {
        session_id: String,
        window: HistoryWindow,
    },
    Activity {
        session_id: String,
        turn_id: String,
        collection: HistoryItemCollection,
        window: HistoryWindow,
    },
    Children {
        session_id: String,
        window: HistoryWindow,
        list: bool,
    },
    ChildActivity {
        session_id: String,
        child_item_id: String,
        window: HistoryWindow,
    },
    Browse {
        query: String,
        archived: bool,
        project_id: Option<String>,
        offset: u32,
    },
    Control {
        session_id: String,
    },
    Turns {
        session_id: String,
        window: HistoryWindow,
    },
    Items {
        session_id: String,
        turn_id: String,
        window: HistoryWindow,
    },
    Requests {
        session_id: String,
        turn_id: String,
        window: HistoryWindow,
    },
    Questions {
        session_id: String,
        request_id: String,
        window: HistoryWindow,
    },
    Selections {
        session_id: String,
        request_id: String,
        question_id: String,
        window: HistoryWindow,
    },
    ItemChanges {
        session_id: String,
        item_id: String,
        window: HistoryWindow,
    },
    Text {
        session_id: String,
        text_ref: HistoryTextRef,
        window: HistoryTextWindow,
    },
    Workspace {
        session_id: String,
    },
    Patch {
        session_id: String,
        revision: String,
        path: String,
        layer: WorkspaceChangeLayer,
    },
    MarkRead {
        session_id: String,
        activity: String,
    },
    Start {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        harness_revision: Option<String>,
        session_id: String,
        revision: String,
        intent_id: String,
        text: String,
        /// The host validates a one-session choice against the source's catalog.
        /// Omitting it preserves the original template-only request and digest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        selection: Option<ModelSelection>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        files: Option<Vec<RemoteMessageFile>>,
    },
    Send {
        session_id: String,
        revision: String,
        intent_id: String,
        text: String,
        queue: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        files: Option<Vec<RemoteMessageFile>>,
    },
    Receipt {
        intent_id: String,
    },
    /// Close an ID that has never been admitted. Cannot dispatch a message.
    CloseUnseen {
        intent_id: String,
    },
    Stop {
        session_id: String,
        turn_id: String,
    },
    Approve {
        session_id: String,
        turn_id: String,
        request_id: String,
        option_id: String,
    },
    Answer {
        session_id: String,
        turn_id: String,
        request_id: String,
        answers: Vec<QuestionAnswer>,
    },
}

impl RemoteAgentCall {
    /// A single addressed Session. Lists filter their own projections.
    pub fn session_id(&self) -> Option<&str> {
        match self {
            Self::Find { query } => Some(&query.session_id),
            Self::Search { .. }
            | Self::Overview { .. }
            | Self::Browse { .. }
            | Self::SessionRows { .. }
            | Self::Receipt { .. }
            | Self::CloseUnseen { .. } => None,
            Self::MessageBlock { session_id, .. }
            | Self::SessionChanges { session_id, .. }
            | Self::Mentions { session_id }
            | Self::LaunchProviders { session_id }
            | Self::Models { session_id }
            | Self::SetModel { session_id, .. }
            | Self::SessionAction { session_id, .. }
            | Self::QueueAction { session_id, .. }
            | Self::ImportPreview { session_id, .. }
            | Self::ImportSession { session_id, .. }
            | Self::Diff { session_id }
            | Self::SessionView { session_id }
            | Self::Timeline { session_id, .. }
            | Self::Activity { session_id, .. }
            | Self::Children { session_id, .. }
            | Self::ChildActivity { session_id, .. }
            | Self::Control { session_id }
            | Self::Turns { session_id, .. }
            | Self::Items { session_id, .. }
            | Self::Requests { session_id, .. }
            | Self::Questions { session_id, .. }
            | Self::Selections { session_id, .. }
            | Self::ItemChanges { session_id, .. }
            | Self::Text { session_id, .. }
            | Self::Workspace { session_id }
            | Self::Patch { session_id, .. }
            | Self::MarkRead { session_id, .. }
            | Self::Start { session_id, .. }
            | Self::Send { session_id, .. }
            | Self::Stop { session_id, .. }
            | Self::Approve { session_id, .. }
            | Self::Answer { session_id, .. } => Some(session_id),
        }
    }

    pub fn scope(&self) -> RemoteScope {
        self.access().0
    }

    /// Additional, explicit per-grant consent, independent of Operate.
    pub fn requires_session_controls(&self) -> bool {
        self.access().1
    }

    // Keep the scope and opt-in decision exhaustive as commands are added.
    fn access(&self) -> (RemoteScope, bool) {
        match self {
            Self::MessageBlock { .. }
            | Self::LaunchProviders { .. }
            | Self::SetModel { .. }
            | Self::SessionAction { .. }
            | Self::QueueAction { .. } => (RemoteScope::Operate, true),
            Self::ImportPreview { .. } | Self::ImportSession { .. } => (RemoteScope::Import, false),
            Self::Start {
                selection,
                files,
                harness_revision,
                ..
            } => (
                RemoteScope::Operate,
                harness_revision.is_some() || selection.is_some() || files.is_some(),
            ),
            Self::Send { files, .. } => (RemoteScope::Operate, files.is_some()),
            Self::Stop { .. } | Self::Receipt { .. } | Self::CloseUnseen { .. } => {
                (RemoteScope::Operate, false)
            }
            Self::Approve { .. } | Self::Answer { .. } => (RemoteScope::Respond, false),
            Self::Mentions { .. } => (RemoteScope::FileRead, false),
            Self::Models { .. }
            | Self::SessionChanges { .. }
            | Self::Search { .. }
            | Self::Find { .. }
            | Self::Diff { .. }
            | Self::Overview { .. }
            | Self::SessionRows { .. }
            | Self::SessionView { .. }
            | Self::Timeline { .. }
            | Self::Activity { .. }
            | Self::Children { .. }
            | Self::ChildActivity { .. }
            | Self::Browse { .. }
            | Self::Control { .. }
            | Self::Turns { .. }
            | Self::Items { .. }
            | Self::Requests { .. }
            | Self::Questions { .. }
            | Self::Selections { .. }
            | Self::ItemChanges { .. }
            | Self::Text { .. }
            | Self::Workspace { .. }
            | Self::Patch { .. }
            | Self::MarkRead { .. } => (RemoteScope::Read, false),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTemplate {
    pub folder: String,
    pub provider: String,
    pub model: String,
    pub mode: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteProject {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSession {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub archived: bool,
    pub last_activity_at_ms: f64,
    pub activity: String,
    pub unread: bool,
    pub status: TurnStatus,
    pub pending_requests: u32,
    pub pending_questions: u32,
    pub queued: u32,
    pub paused: bool,
    pub limited: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRequest {
    pub id: String,
    pub turn_id: String,
    pub title: String,
    pub subject: String,
    pub is_command: bool,
    pub reason: String,
    pub scope: String,
    pub details: String,
    pub child_title: Option<String>,
    pub options: Vec<ApprovalOption>,
    pub questions: Option<Vec<Question>>,
    pub local_only: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTurn {
    pub id: String,
    pub position: u32,
    pub status: TurnStatus,
    pub started_at_ms: f64,
    pub settled_at_ms: Option<f64>,
    pub progress: Option<TurnProgress>,
    pub changes: Option<TurnChanges>,
    pub item_count: u32,
    pub request_count: u32,
    pub user: Option<HistoryTextValue>,
    pub assistant: Option<HistoryTextValue>,
    pub error: Option<HistoryTextValue>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemoteSendStatus {
    Admitted,
    Queued,
    Refused,
    Uncertain,
    ClosedUnseen,
    Conflict,
    Expired,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteAgentReply {
    MessageBlock {
        received: u32,
    },
    Mentions {
        index: Box<WorkspaceMentionIndex>,
    },
    LaunchProviders {
        revision: String,
        providers: Vec<RemoteHarness>,
    },
    Models {
        catalog: Box<RemoteModelCatalog>,
    },
    SessionAction {
        receipt: Box<CommandReceipt>,
    },
    ImportPreview {
        sessions: ExternalSessions,
    },
    Imported {
        session_id: String,
    },
    Search {
        results: SessionSearchResults,
    },
    Find {
        results: SessionFindResults,
    },
    Overview {
        epoch: String,
        sequence: u32,
        projects: Vec<Project>,
        sessions: Vec<SessionSummary>,
        next_offset: Option<u32>,
    },
    SessionRows {
        epoch: String,
        sequence: u32,
        sessions: Vec<SessionSummary>,
    },
    SessionView {
        control: Box<SessionControl>,
        /// Absent on an initial read or gap. An empty list covers a control-only change.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        updates: Option<Vec<EngineEvent>>,
        /// Safe user edits. Absent for a partial queue or an older reader.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        editable_queue_ids: Option<Vec<String>>,
        revision: String,
        activity: String,
        template: Option<Box<RemoteTemplate>>,
    },
    Timeline {
        page: HistoryPage<TurnOverview>,
    },
    Activity {
        page: HistoryPage<HistoryItem>,
    },
    Browse {
        epoch: String,
        sequence: u32,
        projects: Vec<RemoteProject>,
        sessions: Vec<RemoteSession>,
        next_offset: Option<u32>,
    },
    Control {
        epoch: String,
        sequence: u32,
        session: RemoteSession,
        template: Option<Box<RemoteTemplate>>,
        revision: String,
        latest: Option<Box<RemoteTurn>>,
        requests: Vec<RemoteRequest>,
    },
    Turns {
        page: HistoryPage<RemoteTurn>,
    },
    Items {
        page: HistoryPage<HistoryItem>,
    },
    Requests {
        page: HistoryPage<HistoryRequest>,
    },
    Questions {
        page: HistoryPage<HistoryQuestionAnswer>,
    },
    Selections {
        page: HistoryPage<HistoryQuestionSelection>,
    },
    ItemChanges {
        page: HistoryPage<HistoryFileChange>,
    },
    Text {
        chunk: HistoryTextChunk,
    },
    Workspace {
        revision: String,
        data: WorkspaceChangesData,
    },
    Patch {
        file: WorkspaceFileChange,
    },
    Receipt {
        intent_id: String,
        status: RemoteSendStatus,
        session_id: Option<String>,
        turn_id: Option<String>,
    },
    Accepted,
}

pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![
        RemoteTemplate::decl(config),
        RemoteProject::decl(config),
        RemoteSession::decl(config),
        RemoteRequest::decl(config),
        RemoteTurn::decl(config),
        RemoteSendStatus::decl(config),
        RemoteMessageFile::decl(config),
        RemoteAgentCall::decl(config),
        RemoteAgentReply::decl(config),
    ]
}
