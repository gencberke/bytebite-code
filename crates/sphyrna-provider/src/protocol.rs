use serde::{Deserialize, Serialize};
use sphyrna_contracts::{
    ApprovalOption, ItemKind, ModelSelection, Question, QuestionAnswer, WorkItem,
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PeerCommand {
    Start {
        text: String,
        conversation_reference: Option<String>,
        model_selection: ModelSelection,
    },
    Interrupt,
    AnswerQuestion {
        reference: String,
        answers: Vec<QuestionAnswer>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProviderEvent {
    ConversationConfirmed {
        reference: String,
    },
    VersionDetected {
        version: String,
        tested: bool,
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Outcome {
    Completed,
    Interrupted,
    Failed { message: String },
}
