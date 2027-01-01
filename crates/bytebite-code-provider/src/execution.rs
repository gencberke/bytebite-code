use crate::{
    Provider, ProviderControl, RuntimeRegistry,
    agent_endpoint::AgentEndpointGrant,
    attached_input::PreparedAttachment,
    protocol::{Outcome, ProviderEvent},
};
use async_trait::async_trait;
use bytebite_code_contracts::{ModelSelection, TurnUsage, WorkModes};
use std::future::Future;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::sync::mpsc;

/// An identity for one process launch or attachment, unique within the application.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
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

/// Commits a newly created fork conversation before the adapter sends its prompt.
pub type ForkBind = Box<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// A first attachment must save its independent conversation before prompting.
pub struct NativeFork {
    pub source: String,
    pub boundary: Option<String>,
    pub bind: ForkBind,
}

pub struct RuntimeLaunch {
    pub fork: Option<NativeFork>,
    /// For the first attachment to an import, require the provider to confirm this exact file.
    pub reviewed_transcript: Option<PathBuf>,
    pub provider_instance: String,
    pub generation: RuntimeGeneration,
    pub workspace: PathBuf,
    pub runtime_registry: Option<Arc<dyn RuntimeRegistry>>,
    pub conversation_reference: Option<String>,
    // Settings available to the adapter as it opens and verifies the attachment.
    pub model_selection: ModelSelection,
    pub work_modes: Option<WorkModes>,
    /// Present only when this launch opens an attachment and the endpoint runs.
    pub agent_endpoint: Option<AgentEndpointGrant>,
}

/// Launch identity and process resources are separate from any Session's
/// conversation or Turn settings.
pub struct SharedRuntimeLaunch {
    pub provider_instance: String,
    pub generation: RuntimeGeneration,
    pub startup_directory: PathBuf,
    pub runtime_registry: Option<Arc<dyn RuntimeRegistry>>,
}

/// One owned launch can accept independently fenced Session attachments.
#[async_trait]
pub trait SharedProviderRuntime: Send + Sync {
    /// Whether the host has stopped accepting work, even if its attachments
    /// have yet to observe EOF. Must be nonblocking under the engine lock.
    fn is_closed(&self) -> bool;

    async fn open_attachment(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime>, String>;

    /// Wait for the connection to become unusable. Cleanup may still be running.
    async fn wait_for_exit(&self);

    /// Stop the process and confirm cleanup of its durable ownership record.
    async fn close(&self) -> Result<(), String>;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PromptReadiness {
    Ready,
    Stopped,
    ProviderChanged,
}

pub type PromptGuard = Arc<dyn Fn() -> PromptReadiness + Send + Sync>;

/// Adapter-defined launch settings that must match to reuse a runtime.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuntimeReuseKey {
    pub executable: Option<PathBuf>,
    pub workspace: Option<PathBuf>,
    pub config_home: Option<PathBuf>,
    /// For shared runtimes these are fixed per attachment. The shared
    /// process is launched without Session work modes.
    pub tool_restrictions: Option<&'static str>,
}

pub struct TurnRequest {
    pub text: String,
    pub attachments: Vec<PreparedAttachment>,
    /// Skills chosen in the slash menu, already resolved in the Turn's catalog
    /// (GEN-75). Each adapter sends them its provider's way.
    pub skills: Vec<bytebite_code_contracts::SkillSelection>,
    pub model_selection: ModelSelection,
    pub work_modes: Option<WorkModes>,
    /// A compaction Turn (GEN-73): the adapter compacts the conversation
    /// its provider's way and confirms it with `ProviderEvent::Compacted`.
    /// `text` is then the user's `/compact` or, for an automatic one, `/compact`.
    pub compaction: bool,
}

pub struct TurnEnd {
    /// True after the provider confirms this Turn has stopped doing work.
    pub cessation_confirmed: bool,
    pub outcome: Outcome,
    pub usage: Option<TurnUsage>,
    /// False when the Turn leaves the attachment unsuitable for another prompt.
    pub retain_runtime: bool,
}

impl TurnEnd {
    pub fn closing(outcome: Outcome) -> Self {
        Self {
            cessation_confirmed: false,
            retain_runtime: false,
            ..outcome.into()
        }
    }
}

impl From<Outcome> for TurnEnd {
    fn from(outcome: Outcome) -> Self {
        Self {
            outcome,
            usage: None,
            cessation_confirmed: true,
            retain_runtime: true,
        }
    }
}

pub enum AttachmentStatus {
    Ready,
    /// A control ended the attempt while the conversation was being attached.
    Ended(Option<TurnEnd>),
}

/// Idle work is announced before its first frame is released to a Turn.
pub enum RuntimeActivity {
    Exited(String),
    Continuation {
        task_id: String,
        observed_at: std::time::Instant,
    },
}

pub enum RuntimeTurnInput {
    Prompt(Box<TurnRequest>),
    Continuation,
}

pub enum FollowupSettings {
    Ready,
    Interrupted,
    /// The prompt was never sent. The engine may retry on a new runtime.
    Rejected(String),
}

pub enum AttachmentClose {
    Released,
    RuntimeLost,
}

#[async_trait]
pub trait ProviderRuntime: Send {
    fn set_background_channel(&mut self, _channel: crate::background_task::BackgroundChannel) {}

    /// Adapters check this when the owning Turn reaches the prompt writer.
    fn set_prompt_guard(&mut self, _guard: PromptGuard) {}

    /// Bind the Session's conversation before writing its first input.
    /// Startup uses the impending Turn's control path.
    async fn attach(
        &mut self,
        _controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        Ok(AttachmentStatus::Ready)
    }

    /// Apply and acknowledge settings on a reused attachment before sending
    /// the prompt. An Err means the attachment itself failed.
    async fn apply_followup_settings(
        &mut self,
        _request: &TurnRequest,
        _controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<FollowupSettings, String> {
        Ok(FollowupSettings::Ready)
    }

    /// The user stopped a Turn on a reused attachment after its settings
    /// were applied and before its prompt was written, so no Turn reaches
    /// the provider. The default only interrupts it; a provider whose Stop
    /// must also end work left from earlier Turns ends it here, and may
    /// close the runtime (OpenCode, D-76).
    fn stopped_before_prompt(&mut self, _events: &mpsc::UnboundedSender<ProviderEvent>) -> TurnEnd {
        Outcome::Interrupted.into()
    }

    /// Drive one Turn. Controls and events belong to this invocation.
    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String>;

    /// Poll the idle attachment without releasing the continuation's first frame.
    async fn wait_for_activity(&mut self) -> RuntimeActivity {
        RuntimeActivity::Exited(self.wait_for_exit().await)
    }

    /// Drive the continuation already started by this attachment without a prompt.
    async fn continue_turn(
        &mut self,
        _controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        Err("This provider does not start its own continuations".into())
    }

    /// Drain runtime-level frames and report a connection or process end.
    /// Cancel-safe: an explicit close can take over the reader at any time.
    async fn wait_for_exit(&mut self) -> String {
        std::future::pending().await
    }

    async fn failure_detail(&mut self) -> Option<String> {
        None
    }

    /// Confirm release of the attachment. For a dedicated runtime this also
    /// confirms process cleanup and removal of its ownership record.
    async fn close(self: Box<Self>) -> Result<(), String>;

    /// A shared connection can disappear while one of its attachments is
    /// being released. The engine records the loss separately from a Stop.
    async fn release(self: Box<Self>) -> Result<AttachmentClose, String> {
        self.close().await.map(|()| AttachmentClose::Released)
    }
}

/// The result of closing the runtime, separate from any Turn terminal.
pub struct RuntimeClosed {
    pub generation: RuntimeGeneration,
    pub cleanup: Result<(), String>,
}

/// Wait with no active Turn. Process loss and explicit close share the same
/// cleanup path, but neither produces a Turn terminal.
pub async fn end_runtime(
    mut runtime: Box<dyn ProviderRuntime + '_>,
    close: impl Future<Output = ()> + Send,
) -> (Option<String>, Result<(), String>) {
    let loss = tokio::select! {
        biased;
        () = close => None,
        detail = runtime.wait_for_exit() => Some(detail),
    };
    (loss, runtime.close().await)
}

/// Drive the current open, attach, send and close lifecycle. The caller owns
/// a dedicated event path bound to one runtime generation and Turn identity.
pub async fn run_single_turn(
    provider: &dyn Provider,
    launch: RuntimeLaunch,
    request: TurnRequest,
    controls: mpsc::UnboundedReceiver<ProviderControl>,
    events: mpsc::UnboundedSender<ProviderEvent>,
) -> (Option<RuntimeClosed>, Result<(), String>) {
    run_runtime_turn(
        provider,
        launch,
        request,
        controls,
        std::future::pending(),
        events,
    )
    .await
}

/// The close signal is owned by the runtime. During its Turn, relay it after
/// controls accepted before admission closed, preserving the adapter's Stop
/// and response ordering. The relay ends with the Turn.
pub async fn run_runtime_turn(
    provider: &dyn Provider,
    launch: RuntimeLaunch,
    request: TurnRequest,
    controls: mpsc::UnboundedReceiver<ProviderControl>,
    close: impl Future<Output = ()> + Send,
    events: mpsc::UnboundedSender<ProviderEvent>,
) -> (Option<RuntimeClosed>, Result<(), String>) {
    let generation = launch.generation;
    let mut runtime = match provider.open_runtime(launch, &events).await {
        Ok(runtime) => runtime,
        Err(error) => return (None, Err(error)),
    };
    let (result, _) = drive_runtime_turn(
        runtime.as_mut(),
        true,
        RuntimeTurnInput::Prompt(Box::new(request)),
        controls,
        close,
        &events,
    )
    .await;
    // Close on settlement in the current lifetime. A retained runtime can
    // instead wait here for its own close signal or a process exit.
    let (_, cleanup) = end_runtime(runtime, std::future::ready(())).await;
    let closed = RuntimeClosed {
        generation,
        cleanup,
    };
    let result = publish_terminal_after_close(result, &closed.cleanup, &events);
    (Some(closed), result)
}

/// Run attachment startup when required, then drive the Turn's own controls.
pub async fn drive_runtime_turn(
    runtime: &mut dyn ProviderRuntime,
    attach: bool,
    input: RuntimeTurnInput,
    mut controls: mpsc::UnboundedReceiver<ProviderControl>,
    close: impl Future<Output = ()> + Send,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> (Result<Option<TurnEnd>, String>, bool) {
    let mut attached_ready = false;
    let result = {
        let (turn_controls, mut turn_rx) = mpsc::unbounded_channel();
        let relay = async move {
            tokio::pin!(close);
            loop {
                let control = tokio::select! {
                    biased;
                    control = controls.recv() => control,
                    () = &mut close => {
                        controls.close();
                        while let Ok(control) = controls.try_recv() {
                            let _ = turn_controls.send(control);
                        }
                        let _ = turn_controls.send(ProviderControl::Shutdown);
                        break;
                    }
                };
                if control.is_none_or(|control| turn_controls.send(control).is_err()) {
                    break;
                }
            }
        };
        let turn = async {
            let attached = if attach {
                runtime.attach(&mut turn_rx, events).await
            } else {
                Ok(AttachmentStatus::Ready)
            };
            match attached {
                Ok(AttachmentStatus::Ready) => {
                    attached_ready = true;
                    match input {
                        RuntimeTurnInput::Prompt(request) => {
                            runtime.send_turn(*request, &mut turn_rx, events).await
                        }
                        RuntimeTurnInput::Continuation => {
                            runtime.continue_turn(&mut turn_rx, events).await
                        }
                    }
                }
                Ok(AttachmentStatus::Ended(terminal)) => Ok(terminal),
                Err(error) => Err(error),
            }
        };
        tokio::pin!(turn);
        tokio::select! {
            biased;
            () = relay => turn.await,
            result = &mut turn => result,
        }
    };
    let reusable =
        attached_ready && matches!(&result, Ok(Some(terminal)) if terminal.retain_runtime);
    let result = match result {
        Err(message) => match runtime.failure_detail().await {
            Some(detail) => Ok(Some(TurnEnd::closing(Outcome::Failed {
                message,
                detail: Some(detail),
                limit: None,
            }))),
            None => Err(message),
        },
        ok => ok,
    };
    (result, reusable)
}

pub fn publish_terminal(terminal: TurnEnd, events: &mpsc::UnboundedSender<ProviderEvent>) {
    if let Some(usage) = terminal.usage {
        let _ = events.send(ProviderEvent::UsageFinalized { usage });
    }
    let _ = events.send(ProviderEvent::Terminal {
        outcome: terminal.outcome,
    });
}

/// The single-Turn adapter harness confirms owned-process cleanup before returning.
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
    if let Some(terminal) = terminal {
        publish_terminal(terminal, events);
    }
    Ok(())
}
