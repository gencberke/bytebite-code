//! What an agent asks the app through the agent endpoint and what it gets
//! back (GEN-300). These travel to agents as MCP tool results, never to the
//! UI, so they are not generated into TypeScript.
use crate::{InteractionMode, TurnStatus};
use serde::{Deserialize, Serialize};

/// The longest a `wait` call holds before returning, so it ends inside Claude
/// Code's 60-second tool limit.
pub const AGENT_WAIT_MAX_SECONDS: u32 = 50;

/// How many models `capabilities` lists per provider instance before it only
/// counts the rest.
pub const AGENT_LISTED_MODELS: usize = 8;

/// The most characters of one message a result carries before it is cut.
pub const AGENT_TEXT_CHARACTERS: usize = 4_000;

/// The most bytes one tool result's JSON takes.
pub const AGENT_RESULT_BYTES: usize = 16 * 1024;

/// Messages `read_session` returns per page by default, and at most.
pub const AGENT_READ_LIMIT: u32 = 20;
pub const AGENT_READ_MAX_LIMIT: u32 = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum AgentCall {
    Capabilities,
    ReadSession(ReadSessionCall),
    Wait(WaitCall),
    StopSession(StopSessionCall),
    StartSession(StartSessionCall),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadSessionCall {
    pub session_id: String,
    /// The `next` of an earlier page.
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitCall {
    pub session_id: String,
    #[serde(default)]
    pub turn_id: Option<String>,
    #[serde(default)]
    pub timeout_seconds: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopSessionCall {
    pub session_id: String,
    #[serde(default)]
    pub turn_id: Option<String>,
}

/// The new Session's first message, exactly as given, and settings that
/// default to the caller's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartSessionCall {
    pub message: String,
    #[serde(default)]
    pub provider_instance: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    /// A runtime mode the provider instance offers, as `capabilities` lists.
    #[serde(default)]
    pub permission_level: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentReply {
    Capabilities(AgentCapabilities),
    ReadSession(Box<AgentSessionRead>),
    Wait(AgentWait),
    StopSession(AgentStop),
    StartSession(AgentStart),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentCapabilities {
    pub caller: AgentCaller,
    pub providers: Vec<AgentProvider>,
    pub wait_max_seconds: u32,
}

/// The calling Session as the app knows it from the credential, never from
/// anything the agent says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentCaller {
    pub session_id: String,
    pub provider_instance: String,
    pub provider: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub runtime_mode: Option<String>,
    pub interaction_mode: Option<InteractionMode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentProvider {
    pub provider_instance: String,
    pub provider: String,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    pub models: Vec<AgentModel>,
    pub omitted_models: usize,
    pub runtime_modes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentModel {
    pub id: String,
    pub label: String,
}

/// What a Session is doing, as `read_session` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSessionStatus {
    Idle,
    Running,
    /// Running with a Request waiting for the user.
    Waiting,
    Stopping,
}

/// A Turn and how it ended, when it has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentTurn {
    pub turn_id: String,
    pub status: TurnStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRequestKind {
    Approval,
    Question,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentRequest {
    pub request_id: String,
    pub kind: AgentRequestKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMessageRole {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentMessage {
    pub turn_id: String,
    pub role: AgentMessageRole,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentSessionRead {
    pub session_id: String,
    pub title: String,
    pub provider_instance: String,
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interaction_mode: Option<InteractionMode>,
    pub status: AgentSessionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_turn: Option<AgentTurn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_settled_turn: Option<AgentTurn>,
    pub open_requests: Vec<AgentRequest>,
    /// The Session whose agent started this one; absent when the user did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by_session_id: Option<String>,
    pub messages: Vec<AgentMessage>,
    /// Pass as `after` for the messages that follow; absent at the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentWait {
    pub turn_id: String,
    pub status: TurnStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub settled: bool,
    pub timed_out: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_reply: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub final_reply_truncated: bool,
    pub open_requests: u32,
}

/// What a Stop found: the Turn is stopping or already interrupted, or it
/// had settled before the Stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStopResult {
    Stopping,
    Interrupted,
    AlreadySettled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentStop {
    pub turn_id: String,
    pub result: AgentStopResult,
}

/// The receipt of a `start_session`: the Session and Turn it committed and
/// the settings they took. `replayed` when a retry of the same request got it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentStart {
    pub session_id: String,
    pub turn_id: String,
    pub provider_instance: String,
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interaction_mode: Option<InteractionMode>,
    pub replayed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentErrorCode {
    InvalidRequest,
    CallerNotActive,
    SessionNotFound,
    TurnNotFound,
    ProviderUnavailable,
    ModelUnavailable,
    PermissionEscalationDenied,
    NotAdmitted,
    RequestConflict,
    NoActiveTurn,
    EndpointError,
}

/// Why `start_session` was `not_admitted`: an obstacle the user's own first
/// message would meet now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentAdmissionReason {
    ProviderUpdating,
    /// The provider's setup, profile or version changed during its check.
    ProviderChanged,
    /// Cleanup of the previous run's provider work has not finished.
    RecoveryPending,
    VersionCheckFailed,
    ProviderIncompatible,
    /// The workspace folder changed, or a branch switch is changing it.
    WorkspaceUnavailable,
}

/// A refusal the model reads and acts on, returned as an MCP tool error.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentCallError {
    pub code: AgentErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<AgentAdmissionReason>,
}

impl AgentCallError {
    /// A refusal that trying again does not change.
    pub fn new(code: AgentErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: false,
            reason: None,
        }
    }
}

/// Why a call was not answered. A credential failure is a transport answer
/// (`401`) that tells the caller nothing more; anything else is a tool error.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentCallFailure {
    InvalidCredential,
    Refused(AgentCallError),
}

impl From<AgentCallError> for AgentCallFailure {
    fn from(error: AgentCallError) -> Self {
        Self::Refused(error)
    }
}
