pub mod agent_endpoint;
pub mod execution;

pub mod liveness;
mod process;
mod staged_launch;
pub mod staged_provider;
pub use process::ProcessProvider;

use serde::{Deserialize, Serialize};
use sphyrna_contracts::{ModelSelection, QuestionAnswer};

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
