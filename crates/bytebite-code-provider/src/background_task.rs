use bytebite_code_contracts::BackgroundTaskKind;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::protocol::ProviderEvent;

pub const OUTPUT_TAIL_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug)]
pub enum BackgroundControl {
    Stop(String),
    ReadOutput(String),
    ReadFinalOutput(String),
}

pub struct BackgroundChannel {
    controls: mpsc::UnboundedReceiver<BackgroundControl>,
    events: mpsc::UnboundedSender<ProviderEvent>,
}

impl BackgroundChannel {
    pub fn new(
        controls: mpsc::UnboundedReceiver<BackgroundControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Self {
        Self { controls, events }
    }

    pub async fn recv(channel: &mut Option<Self>) -> BackgroundControl {
        if let Some(channel) = channel
            && let Some(control) = channel.controls.recv().await
        {
            return control;
        }
        std::future::pending().await
    }

    pub fn emit_output(&self, id: String, text: &str, replace: bool, provider_dropped: u64) {
        let trim = text.ceil_char_boundary(text.len().saturating_sub(OUTPUT_TAIL_BYTES));
        self.emit(BackgroundEvent::Output {
            id,
            text: text[trim..].into(),
            replace,
            provider_dropped: provider_dropped.saturating_add(trim as u64),
        });
    }

    pub fn emit(&self, event: BackgroundEvent) {
        let _ = self.events.send(ProviderEvent::BackgroundTask { event });
    }

    /// A provider's own subagent reporting outside a Turn's reader, such as between Turns.
    pub fn emit_subagent(&self, event: ProviderEvent) {
        if matches!(
            event,
            ProviderEvent::Subagent { .. } | ProviderEvent::Child { .. }
        ) {
            let _ = self.events.send(event);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DescribedTask {
    pub id: String,
    pub item_reference: Option<String>,
    pub kind: BackgroundTaskKind,
    pub label: String,
    pub output_while_running: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum BackgroundEvent {
    Observed(DescribedTask),
    Roster(Vec<DescribedTask>),
    Ended {
        id: String,
        exit_code: Option<i32>,
        stopped: bool,
        /// Explicit terminal evidence from a provider that needs an engine prompt.
        #[serde(default)]
        request_continuation: bool,
    },
    StopConfirmed {
        id: String,
        awaits_output: bool,
    },
    Output {
        id: String,
        text: String,
        replace: bool,
        #[serde(default)]
        provider_dropped: u64,
    },
    FinalOutputSettled {
        id: String,
    },
    /// A native grant cannot be carried into another user Turn.
    RetireAfterTasks,
}
