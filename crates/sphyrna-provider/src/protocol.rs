use serde::{Deserialize, Serialize};
use sphyrna_contracts::{ApprovalOption, ItemKind, WorkItem};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PeerCommand {
    Start { text: String },
    Interrupt,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProviderEvent {
    Text {
        text: String,
    },
    TextCompleted {
        text: String,
    },
    Terminal {
        outcome: Outcome,
    },
    ItemDelta {
        reference: String,
        item_kind: ItemKind,
        text: String,
    },
    OutputDelta {
        reference: String,
        text: String,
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
    ResponseSubmitted {
        reference: String,
    },
    RequestResolved {
        reference: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Outcome {
    Completed,
    Interrupted,
    Failed { message: String },
}
