use serde::{Deserialize, Serialize};
use sphyrna_contracts::{
    ApprovalOption, ItemKind, Question, TurnContextUsage, TurnTasks, TurnUsage, UsageWindow,
    WorkItem,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProviderEvent {
    SteeringReady,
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SteerResult {
    Applied,
    Rejected { reason: String },
    Uncertain { reason: String },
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
    },
}
