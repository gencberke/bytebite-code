use bytebite_code_contracts::{
    ApprovalOption, CompactionState, ItemKind, Question, SubagentFact, SubagentState,
    TurnContextUsage, TurnTasks, TurnUsage, UsageWindow, WorkItem,
};
use serde::{Deserialize, Serialize};

/// The title of a provider's own call that holds until its subagents report.
pub const SUBAGENT_WAIT_TITLE: &str = "Wait for subagents";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProviderEvent {
    NativeBoundary {
        reference: String,
    },
    /// An autonomous run that began before an admitted prompt could be sent.
    #[serde(skip)]
    LeadingContinuation {
        observed_at: std::time::Instant,
    },
    /// The adapter can receive earlier work before it verifies this prompt.
    /// Only its matching ModelResolved ends this interval.
    #[serde(skip)]
    AwaitingPrompt,
    /// Setup refused this input before it was written, so the provider never
    /// had it. Sent only when that is certain, just before the failure.
    #[serde(skip)]
    PromptWithheld,
    /// The current run could be the prompt or an autonomous continuation.
    /// Retain evidence until ModelResolved accepts it or AwaitingPrompt discards it.
    #[serde(skip)]
    PossibleWake,
    BackgroundTask {
        event: crate::background_task::BackgroundEvent,
    },
    SteeringReady,
    /// The running provider lacks the optional steering extension.
    SteeringUnavailable,
    SteerResult {
        command_id: String,
        result: SteerResult,
    },
    ModelResolved {
        model: String,
    },
    ConversationConfirmed {
        reference: String,
    },
    VersionDetected {
        version: String,
    },
    /// The adapter confirmed a root prompt authentication rejection.
    /// Never infer this from streamed text or a tool's credentials.
    #[serde(skip)]
    AuthenticationFailed {
        message: String,
    },
    Text {
        text: String,
    },
    TextCompleted {
        text: String,
    },
    Terminal {
        outcome: Outcome,
    },
    UsageFinalized {
        usage: TurnUsage,
    },
    TasksUpdated {
        tasks: TurnTasks,
    },
    UsageUpdated {
        usage: Option<TurnUsage>,
        context: Option<TurnContextUsage>,
    },
    /// The provider confirmed a compaction Turn's compaction (GEN-73), with
    /// the context before and after when it reported them.
    Compacted {
        #[serde(default)]
        tokens_before: Option<u32>,
        #[serde(default)]
        tokens_after: Option<u32>,
    },
    /// The provider compacts its context on its own inside an ordinary Turn.
    /// One `reference` names the same compaction from start to end; a repeated
    /// report changes nothing.
    InlineCompaction {
        reference: String,
        state: CompactionState,
    },
    /// The slash menu list of the Turn's provider instance and workspace folder
    /// changed (GEN-75). `None` says the list is stale and should be read again.
    CommandsChanged {
        entries: Option<Vec<bytebite_code_contracts::ProviderCommand>>,
    },
    /// What a Session reported about one model of the Turn's provider instance,
    /// for a catalog that lists no efforts or labels of its own (OpenCode, GEN-302
    /// slice 5): the model's efforts with its default (both empty when it offers
    /// none), and display labels by model id for the models the Session listed.
    /// It concerns the provider instance, not the Turn that carried it.
    ModelOptionsReported {
        model: String,
        efforts: Vec<String>,
        default_effort: Option<String>,
        labels: std::collections::BTreeMap<String, String>,
    },
    /// A partial update of the account's plan usage limits, merged by window id.
    /// It concerns the provider instance, not the Turn that carried it.
    UsageLimitsUpdated {
        plan: Option<String>,
        windows: Vec<UsageWindow>,
    },
    ItemDelta {
        reference: String,
        item_kind: ItemKind,
        text: String,
    },
    OutputDelta {
        reference: String,
        text: String,
        #[serde(default)]
        trim_start_bytes: u32,
    },
    ItemUpdated {
        #[serde(default)]
        completed: bool,
        reference: String,
        item_kind: ItemKind,
        text: String,
        work: Option<WorkItem>,
    },
    Approval {
        reference: String,
        item_reference: String,
        title: String,
        subject: String,
        is_command: bool,
        reason: String,
        scope: String,
        details: String,
        options: Vec<ApprovalOption>,
    },
    Question {
        reference: String,
        title: String,
        questions: Vec<Question>,
    },
    ResponseSubmitted {
        reference: String,
    },
    RequestResolved {
        reference: String,
    },
    /// The provider retired its response path without an answer outcome.
    RequestExpired {
        reference: String,
    },
    /// The provider explicitly withdrew its response path.
    RequestCancelled {
        reference: String,
    },
    /// A provider's own subagent was linked to this Turn, or reported a change
    /// (docs/specs/provider-subagents.md). The first event for a reference records it.
    Subagent {
        event: SubagentEvent,
    },
    /// One event of a subagent's own work: an Item, its text or output, or a Request,
    /// attributed to the child named by `child`. Other kinds are ignored.
    Child {
        child: String,
        event: Box<ProviderEvent>,
    },
}

/// What a provider reported about one of its subagents. Every optional field is a fact the
/// provider reported; an absent field keeps what was known.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentEvent {
    /// The adapter's stable reference for the child within one runtime generation.
    pub reference: String,
    /// The reference of the child that launched this one, for a child of a child.
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub brief: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub progress: Option<String>,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub failure: Option<String>,
    #[serde(default)]
    pub total_tokens: Option<u64>,
    #[serde(default)]
    pub state: Option<SubagentState>,
    /// New work on the same reference: a terminal child returns to running.
    #[serde(default)]
    pub reopen: bool,
    #[serde(default)]
    pub background: Option<bool>,
    /// Facts this provider never reports for its subagents.
    #[serde(default)]
    pub unreported: Vec<SubagentFact>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SteerResult {
    Applied,
    /// The provider finished the previous prompt and has already started
    /// this steer as a new prompt on the same control channel.
    #[serde(skip)]
    StartedNextTurn {
        previous_usage: Option<TurnUsage>,
    },
    Rejected {
        reason: String,
    },
    Uncertain {
        reason: String,
    },
}

/// Maximum UTF-8 bytes for a Turn's private process failure excerpt.
pub const MAX_FAILURE_DETAIL_BYTES: usize = 512;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Outcome {
    Completed,
    Interrupted,
    Failed {
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        /// Present when the adapter classified the failure as an exhausted usage allowance.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<bytebite_code_contracts::TurnLimit>,
    },
}
