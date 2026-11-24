use crate::{
    Provider, ProviderControl, RuntimeRegistry,
    attached_input::PreparedAttachment,
    protocol::{Outcome, ProviderEvent},
};
use async_trait::async_trait;
use sphyrna_contracts::{ModelSelection, TurnUsage, WorkModes};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::sync::mpsc;

/// An identity for one launch attempt, unique within this application process.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuntimeGeneration(u64);

impl RuntimeGeneration {
    pub fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(
            NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("provider runtime generations exhausted"),
        )
    }
}

pub struct RuntimeLaunch {
    pub provider_instance: String,
    pub generation: RuntimeGeneration,
    pub workspace: PathBuf,
    pub runtime_registry: Option<Arc<dyn RuntimeRegistry>>,
    pub conversation_reference: Option<String>,
    // Both adapters currently commit some of these settings before sending input.
    pub model_selection: ModelSelection,
    pub work_modes: Option<WorkModes>,
}

pub struct TurnRequest {
    pub text: String,
    pub attachments: Vec<PreparedAttachment>,
    pub model_selection: ModelSelection,
    pub work_modes: Option<WorkModes>,
}

pub struct TurnEnd {
    pub outcome: Outcome,
    pub usage: Option<TurnUsage>,
}

impl From<Outcome> for TurnEnd {
    fn from(outcome: Outcome) -> Self {
        Self {
            outcome,
            usage: None,
        }
    }
}

pub enum AttachmentStatus {
    Ready,
    /// A control ended the attempt while the conversation was being attached.
    Ended(Option<TurnEnd>),
}

#[async_trait]
pub trait ProviderRuntime: Send {
    /// Bind the Session's conversation before writing Turn input. In the
    /// one-Turn lifecycle, startup uses the impending Turn's control path.
    async fn attach(
        &mut self,
        _controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        Ok(AttachmentStatus::Ready)
    }

    /// Drive one Turn. Controls and events belong to this invocation.
    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String>;

    async fn failure_detail(&mut self) -> Option<String> {
        None
    }

    /// Consume the connection and confirm process cleanup and record removal.
    async fn close(self: Box<Self>) -> Result<(), String>;
}

/// The result of closing the runtime, separate from any Turn terminal.
pub struct RuntimeClosed {
    pub generation: RuntimeGeneration,
    pub cleanup: Result<(), String>,
}

/// Drive the current open, attach, send and close lifecycle. The caller owns
/// a dedicated event path bound to one runtime generation and Turn identity.
pub async fn run_single_turn(
    provider: &dyn Provider,
    launch: RuntimeLaunch,
    request: TurnRequest,
    mut controls: mpsc::UnboundedReceiver<ProviderControl>,
    events: mpsc::UnboundedSender<ProviderEvent>,
) -> (Option<RuntimeClosed>, Result<(), String>) {
    let generation = launch.generation;
    let mut runtime = match provider.open_runtime(launch, &events).await {
        Ok(runtime) => runtime,
        Err(error) => return (None, Err(error)),
    };
    let result = match runtime.attach(&mut controls, &events).await {
        Ok(AttachmentStatus::Ready) => runtime.send_turn(request, &mut controls, &events).await,
        Ok(AttachmentStatus::Ended(terminal)) => Ok(terminal),
        Err(error) => Err(error),
    };
    let result = match result {
        Err(message) => match runtime.failure_detail().await {
            Some(detail) => Ok(Some(
                Outcome::Failed {
                    message,
                    detail: Some(detail),
                }
                .into(),
            )),
            None => Err(message),
        },
        ok => ok,
    };
    let closed = RuntimeClosed {
        generation,
        cleanup: runtime.close().await,
    };
    let result = publish_terminal_after_close(result, &closed.cleanup, &events);
    (Some(closed), result)
}

/// Slice 3 removes this delay when a Turn can settle with its runtime open.
/// Keep finalized usage and the terminal behind owned-process cleanup today.
fn publish_terminal_after_close(
    result: Result<Option<TurnEnd>, String>,
    cleanup: &Result<(), String>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<(), String> {
    let with_cleanup_error = |error| match cleanup {
        Ok(()) => error,
        Err(cleanup) => format!("{error}; cleanup also failed: {cleanup}"),
    };
    let mut terminal = result.map_err(with_cleanup_error)?;
    if let Some(TurnEnd {
        outcome: Outcome::Failed { message, .. },
        ..
    }) = &mut terminal
    {
        *message = with_cleanup_error(std::mem::take(message));
    } else {
        cleanup.clone()?;
    }
    if let Some(TurnEnd { outcome, usage }) = terminal {
        if let Some(usage) = usage {
            let _ = events.send(ProviderEvent::UsageFinalized { usage });
        }
        let _ = events.send(ProviderEvent::Terminal { outcome });
    }
    Ok(())
}
