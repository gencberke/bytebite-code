//! What an agent asks the app through the agent endpoint and what it gets
//! back (GEN-300, GEN-69, GEN-301). These travel to agents as MCP tool
//! results, never to the UI, so they are not generated into TypeScript.
use crate::{InteractionMode, SteerStatus, TurnStatus};
use serde::{Deserialize, Serialize};

/// The longest a waiting call (`wait`, `task_wait`, a waiting `delegate`)
/// holds before returning when the caller's provider names no longer hold,
/// so it ends inside a 60-second tool limit. A provider that holds a tool
/// call open longer raises it for its callers (`Provider::agent_call_seconds`).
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
    Capabilities(CapabilitiesCall),
    UpdateProgress(UpdateProgressCall),
    ReadSession(ReadSessionCall),
    Wait(WaitCall),
    StopSession(StopSessionCall),
    StartSession(StartSessionCall),
    SendMessage(SendMessageCall),
    Delegate(DelegateCall),
    TaskStatus(TaskCall),
    TaskCancel(TaskCall),
    TaskAnswer(TaskAnswerCall),
    TaskWait(TaskWaitCall),
    Extensions(ExtensionsCall),
}

/// Without a provider this is the compact overview. A provider selects
/// a page of its catalog with effort choices.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilitiesCall {
    pub provider_instance: Option<String>,
    pub model_offset: Option<usize>,
}

/// A full checklist for the caller's working Turn. The endpoint assigns row IDs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateProgressCall {
    pub steps: Vec<ProgressStep>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressStep {
    pub text: String,
    pub status: crate::TaskStatus,
}

/// The most tasks one `task_wait` names: as many as can run at once.
pub const AGENT_WAITED_TASKS: usize = AGENT_RUNNING_TASKS as usize;

/// A wait in the caller's working Turn for its delegated tasks (`task_wait`):
/// those named, or every task of its own still running or whose result it
/// has not read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskWaitCall {
    /// Confirm results received from a wait. Used alone, returns immediately.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledge: Option<Vec<String>>,
    #[serde(default)]
    pub task_ids: Option<Vec<String>>,
    /// Above the caller's cap, the cap.
    #[serde(default)]
    pub timeout_seconds: Option<u32>,
    /// Return once every watched task has ended, not the first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
}

/// One of the caller's own tasks, by the `task_id` returned by `delegate`
/// or a follow-up `send_message` (`task_status`, `task_cancel`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskCall {
    pub task_id: String,
}

/// An answer to an open Request in one of the caller's delegated tasks
/// (`task_answer`): `answers` for a question, `decision` for an approval.
/// The Request's own id makes a retry of the same answer a replay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskAnswerCall {
    pub task_id: String,
    /// The Request, as `task_status` lists it.
    pub request_id: String,
    #[serde(default)]
    pub decision: Option<AgentDecision>,
    #[serde(default)]
    pub answers: Option<Vec<AgentQuestionAnswer>>,
}

/// An agent's decision on an approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentDecision {
    Allow,
    Deny,
}

/// The answer to one question of a Request: chosen options, own words, or both
/// where the question takes both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentQuestionAnswer {
    pub question_id: String,
    #[serde(default)]
    pub option_ids: Vec<String>,
    #[serde(default)]
    pub text: String,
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
    /// Above the caller's cap, the cap.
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

/// The most characters of a `delegate` brief or a `send_message` message
/// (T3 Code's prompt bound).
pub const AGENT_MESSAGE_CHARACTERS: usize = 120_000;

/// The most characters of a delegated task's title.
pub const AGENT_TITLE_CHARACTERS: usize = 512;

/// How many levels of delegated children a Session the user started may
/// have: its own children, which cannot delegate (owner, 2026-12-07).
pub const AGENT_DELEGATION_DEPTH: u32 = 1;

/// The most delegated tasks that run at once in one tree, below a Session
/// the user started (the lead's choice of 2026-12-07, the owner informed).
pub const AGENT_RUNNING_TASKS: u32 = 8;

/// How `send_message` hands its message to the target Session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSendMode {
    /// Steer a working Turn that accepts guidance, start a Turn on an idle
    /// Session with nothing queued, otherwise join the queue.
    #[default]
    Auto,
    Queue,
    Steer,
}

/// A message to any Session, exactly as given (GEN-301).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendMessageCall {
    pub session_id: String,
    pub message: String,
    #[serde(default)]
    pub mode: Option<AgentSendMode>,
    #[serde(default)]
    pub request_id: Option<String>,
}

/// The work a delegated child is asked to take on; any but `general` opens
/// its brief with a role line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTaskRole {
    Implementation,
    Research,
    Review,
    Design,
    Test,
    General,
}

/// Where a delegated child works.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentIsolation {
    /// The parent's folder, or its ready linked worktree.
    #[default]
    Shared,
    /// A new linked worktree from the parent checkout's current commit.
    Worktree,
}

/// A brief handed to a child Session (GEN-69). Settings default to the
/// caller's and never widen past them, as for `start_session`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelegateCall {
    pub brief: String,
    #[serde(default)]
    pub provider_instance: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub permission_level: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub role: Option<AgentTaskRole>,
    #[serde(default)]
    pub isolation: Option<AgentIsolation>,
    #[serde(default)]
    pub request_id: Option<String>,
    /// Hold the call until the task ends, as `task_wait` on it alone does,
    /// and return its outcome in the reply.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wait: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentReply {
    Capabilities(AgentCapabilities),
    UpdateProgress { updated: bool },
    ReadSession(Box<AgentSessionRead>),
    Wait(AgentWait),
    StopSession(AgentStop),
    StartSession(AgentStart),
    SendMessage(AgentSend),
    Delegate(AgentDelegate),
    TaskStatus(AgentTask),
    TaskCancel(AgentTaskCancel),
    TaskAnswer(AgentTaskAnswer),
    TaskWait(AgentTaskWait),
    Extensions(AgentExtensions),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentCapabilities {
    pub caller: AgentCaller,
    pub providers: Vec<AgentProvider>,
    pub wait_max_seconds: u32,
    pub delegation: AgentDelegationLimits,
}

/// Whether the caller may `delegate`, and the limits that decide it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentDelegationLimits {
    pub can_delegate: bool,
    /// 0 for a Session the user started, 1 for its delegated child.
    pub depth: u32,
    pub max_depth: u32,
    /// Delegated tasks running now in the caller's tree.
    pub running_tasks: u32,
    pub max_running_tasks: u32,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_model_offset: Option<usize>,
    pub runtime_modes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentModel {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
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
    Agent,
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

/// What became of a `send_message`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentDelivery {
    /// It started a Turn in the target Session.
    Started,
    /// It was steered into the target's working Turn.
    Steered,
    /// It waits in the target's queue.
    Queued,
}

/// The receipt of a `send_message`. `steer` is the steer's status when the
/// call returned, and `held` the reason the target's queue is held when the
/// message waits behind it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentSend {
    pub session_id: String,
    pub message_id: String,
    pub delivery: AgentDelivery,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steer: Option<SteerStatus>,
    /// The provider's reason for a rejected or uncertain steer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steer_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// The delegated task a message to one's own settled child started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    pub replayed: bool,
}

/// The receipt of a `delegate`: the task, its child Session and first Turn,
/// and the settings they took. A waiting `delegate` adds the task as
/// `task_wait` returns it once it ended or its child asked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentDelegate {
    pub task_id: String,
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
    /// The task once it ended or asks, from a waiting `delegate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<Box<AgentTask>>,
    /// What the agent does next; absent once the reply carries the result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// Where a delegated task stands (session delegation spec, task states).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTaskStatus {
    Running,
    /// Running with a Request in its child Session waiting for the user.
    Waiting,
    Completed,
    Failed,
    Interrupted,
    Cancelled,
}

/// Where a settled task's result stands on its way to the parent's agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTaskDelivery {
    /// Owed: it comes as a message once it can.
    Pending,
    /// Waits in the parent's queue as a message.
    Queued,
    Delivered,
    /// The parent's agent read it through `task_status` or `task_wait` first.
    Acknowledged,
    /// Never sent: the parent stopped, or the task was cancelled.
    Disposed,
}

/// `task_status`: one of the caller's delegated tasks and, once it ended,
/// its outcome.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentTask {
    pub task_id: String,
    /// The child Session.
    pub session_id: String,
    pub title: String,
    pub status: AgentTaskStatus,
    /// Open Requests in the child Session while the task runs.
    pub open_requests: u32,
    /// Those not yet answered, with what they ask, as far as the result's
    /// bound holds them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<AgentTaskRequest>,
    /// The child's error when it did not complete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    /// The child's final reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub result_truncated: bool,
    pub delivery: AgentTaskDelivery,
    /// While the task runs: the work its child shows now, such as the
    /// command it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    /// While the task runs: the seconds since its child last did anything,
    /// which tells a working child from a stuck one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_seconds: Option<u32>,
    /// What the agent does next, while the task runs or its result is
    /// being pushed into the caller's Turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// What waits for the caller's agent besides the reply it asked for (GEN-69,
/// D-79): ended tasks whose result it has not read, and running tasks whose
/// child asks something it was not shown, when neither could be pushed into
/// its working Turn. Added to a tool's reply as `pending`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentPending {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended_task_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asking_task_ids: Vec<String>,
    /// What the agent does about them.
    pub next: String,
}

/// An open Request in a delegated task's child Session, with what the
/// parent's agent needs to answer it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskRequest {
    pub request_id: String,
    pub kind: AgentRequestKind,
    pub title: String,
    /// An approval's command or path.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subject: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub details: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scope: String,
    /// Only a summary fits. The user sees the complete Request.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub user_only: bool,
    /// The decisions the caller may make on an approval; none leaves it to
    /// the user.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<AgentDecision>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<AgentQuestion>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentQuestion {
    pub question_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<AgentQuestionOption>,
    pub multi_select: bool,
    pub allow_free_text: bool,
    pub optional: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentQuestionOption {
    pub option_id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// `task_cancel`: the task's state after the call. A task that had already
/// ended keeps its state and result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskCancel {
    pub task_id: String,
    pub status: AgentTaskStatus,
}

/// `task_wait`: the watched tasks once one ended or its child asks, or at
/// the deadline. Ended results stay replayable until explicitly acknowledged;
/// asking ones the Requests this caller was not shown before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskWait {
    pub tasks: Vec<AgentTask>,
    pub timed_out: bool,
    /// Watched tasks still running.
    pub running: u32,
    /// Ended results that did not fit in this reply; the next call returns
    /// them at once.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unread: u32,
    /// What the agent does next, while a watched task runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

/// What `task_answer` gave the Request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentAnswer {
    Answered,
    Allowed,
    Denied,
}

/// The receipt of a `task_answer`. `replayed` when a retry of the same
/// answer got it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskAnswer {
    pub task_id: String,
    pub request_id: String,
    pub answer: AgentAnswer,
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
    /// The target Session is archived and takes no messages.
    SessionArchived,
    /// `steer` named a Session whose Turn does not accept guidance.
    NotSteerable,
    /// The caller delegated no task with that id.
    TaskNotFound,
    /// `delegate` would pass the depth or running-task limit.
    LimitReached,
    /// The Request was answered already, by the user or by an earlier call.
    AlreadyAnswered,
    /// The Request expired or was cancelled, or its task ended.
    RequestNotOpen,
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
    /// The target Session's provider conversation was never confirmed, so
    /// it cannot be continued.
    ConversationUnavailable,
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

/// Lists MCP servers, or asks the user to change them (`extensions`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionsCall {
    pub action: ExtensionsAction,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    /// Provider instances. An addition starts with the caller's own.
    #[serde(default)]
    pub harnesses: Option<Vec<String>>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionsAction {
    List,
    AddServer,
    TurnOn,
    TurnOff,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentExtensions {
    List {
        servers: Vec<AgentServer>,
        harnesses: Vec<String>,
        /// Some servers or sources are missing from the list.
        partial: bool,
    },
    Proposed {
        status: String,
        next: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentServer {
    pub name: String,
    pub used_in: Vec<AgentServerUse>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentServerUse {
    pub harness: String,
    /// Declared by the caller's project instead of the user's profile.
    pub project: bool,
    /// Null when the harness decides.
    pub enabled: Option<bool>,
}
