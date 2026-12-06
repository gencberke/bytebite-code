use serde::{Deserialize, Serialize};
use sphyrna_contracts::{
    ApprovalOption, ItemKind, Question, TurnContextUsage, TurnTasks, TurnUsage, UsageWindow,
    WorkItem,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProviderEvent {
    /// An autonomous run that began before an admitted prompt could be sent.
    #[serde(skip)]
    LeadingContinuation {
        observed_at: std::time::Instant,
    },
    BackgroundTask {
        event: crate::background_task::BackgroundEvent,
    },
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
    /// The slash menu list of the Turn's provider instance and workspace folder
    /// changed (GEN-75). `None` says the list is stale and should be read again.
    CommandsChanged {
        entries: Option<Vec<sphyrna_contracts::ProviderCommand>>,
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

/// Apply the head trim of an output delta before reserving for its retained tail.
/// A trim outside the text or within a character leaves the output untouched.
pub fn append_output_delta(output: &mut String, fragment: &str, trim_start_bytes: u32) -> bool {
    let trim = trim_start_bytes as usize;
    let from_output = trim.min(output.len());
    let Some(fragment) = fragment.get(trim - from_output..) else {
        return false;
    };
    if !output.is_char_boundary(from_output) {
        return false;
    }
    if from_output > 0 {
        output.drain(..from_output);
    }
    output.push_str(fragment);
    true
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
        /// Present when the adapter classified the failure as an exhausted usage allowance.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<sphyrna_contracts::TurnLimit>,
    },
}

#[cfg(test)]
mod tests {
    use super::append_output_delta;

    #[test]
    fn capped_output_keeps_its_buffer_capacity() {
        let mut output = String::with_capacity(8192);
        output.push('é');
        output.push_str(&"x".repeat(8190));
        let capacity = output.capacity();
        assert!(append_output_delta(&mut output, "ø", 2));
        assert_eq!(output, format!("{}ø", "x".repeat(8190)));
        assert_eq!(output.capacity(), capacity);
    }

    #[test]
    fn output_trim_accepts_only_complete_utf8_prefixes() {
        let mut output = "é".to_string();
        for trim in [1, 3, 6] {
            assert!(!append_output_delta(&mut output, "λx", trim));
            assert_eq!(output, "é");
        }
        assert!(append_output_delta(&mut output, "λx", 4));
        assert_eq!(output, "x");
    }
}
