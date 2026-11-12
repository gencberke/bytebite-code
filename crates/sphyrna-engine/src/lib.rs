mod provider_ingest;
mod setup;
use sphyrna_contracts::{
    ApprovalRequest, Command, CommandReceipt, DevelopmentContext, EngineEvent, Item, ItemKind,
    ModelSelection, RequestStatus, Session, SetupState, Snapshot, Turn, TurnStatus,
};
use sphyrna_provider::{
    Provider, ProviderControl, ResponsePermit, StartRequest,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{broadcast, mpsc},
    task::JoinHandle,
};
use uuid::Uuid;

const SUBSCRIPTION_CAPACITY: usize = 256;

pub struct Subscription {
    pub snapshot: Snapshot,
    pub events: broadcast::Receiver<EngineEvent>,
}

struct Runtime {
    controls: mpsc::UnboundedSender<ProviderControl>,
    task: Option<JoinHandle<()>>,
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.controls.send(ProviderControl::Shutdown);
    }
}

struct State {
    snapshot: Snapshot,
    receipts: HashMap<String, CommandReceipt>,
    runtimes: Vec<Runtime>,
    closing: bool,
    setup_generation: u64,
    setup_job: Option<JoinHandle<()>>,
    response_permits: HashMap<String, ResponsePermit>,
}

struct Inner {
    state: Mutex<State>,
    updates: broadcast::Sender<EngineEvent>,
    provider: Arc<dyn Provider>,
    context: DevelopmentContext,
}

#[derive(Clone)]
pub struct Engine(Arc<Inner>);

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        * 1000.0
}

impl Engine {
    pub fn new(workspace: PathBuf, provider: Arc<dyn Provider>) -> Self {
        let (updates, _) = broadcast::channel(SUBSCRIPTION_CAPACITY);
        let descriptor = provider.descriptor();
        let setup = descriptor.requires_setup.then(|| SetupState {
            workspace: workspace.to_string_lossy().into(),
            provider: descriptor.name.clone(),
            checking: false,
            availability: None,
            selection: None,
            error: None,
            runtime_mode: "workspace-write · on-request · user approvals".into(),
        });
        Self(Arc::new(Inner {
            state: Mutex::new(State {
                snapshot: Snapshot {
                    sequence: 0,
                    sessions: vec![],
                    setup,
                },
                receipts: HashMap::new(),
                runtimes: vec![],
                closing: false,
                setup_generation: 0,
                setup_job: None,
                response_permits: HashMap::new(),
            }),
            updates,
            provider,
            context: DevelopmentContext {
                workspace: workspace.to_string_lossy().into(),
                provider: descriptor.name,
                model: "Fake model".into(),
                in_memory: true,
                setup_required: descriptor.requires_setup,
            },
        }))
    }

    pub fn context(&self) -> DevelopmentContext {
        let mut context = self.0.context.clone();
        if let Some(setup) = &self.0.state.lock().unwrap().snapshot.setup {
            context.workspace = setup.workspace.clone();
            context.provider = setup.provider.clone();
            context.model = setup
                .selection
                .as_ref()
                .map(|s| s.model.clone())
                .unwrap_or_default();
        }
        context
    }
    pub fn snapshot(&self) -> Snapshot {
        self.0.state.lock().unwrap().snapshot.clone()
    }

    pub fn subscribe(&self) -> Subscription {
        // Publishing and subscribing use the same lock. No gap between snapshot and receiver.
        let state = self.0.state.lock().unwrap();
        Subscription {
            snapshot: state.snapshot.clone(),
            events: self.0.updates.subscribe(),
        }
    }

    fn publish(&self, state: &mut State) {
        state.snapshot.sequence = state
            .snapshot
            .sequence
            .checked_add(1)
            .expect("in-memory event sequence exhausted");
        let _ = self.0.updates.send(EngineEvent {
            sequence: state.snapshot.sequence,
            session: state.snapshot.sessions.first().cloned(),
            setup: state.snapshot.setup.clone(),
        });
    }

    pub fn dispatch(&self, command: Command) -> CommandReceipt {
        let mut state = self.0.state.lock().unwrap();
        if let Some(receipt) = state.receipts.get(command.id()) {
            return receipt.clone();
        }
        let mut receipt = CommandReceipt {
            command_id: command.id().into(),
            accepted: false,
            session_id: None,
            turn_id: None,
            error: None,
        };
        if state.closing {
            receipt.error = Some("Application is shutting down".into());
        } else {
            match command {
                Command::Configure {
                    workspace,
                    model,
                    effort,
                    ..
                } => {
                    self.configure(&mut state, &mut receipt, workspace, model, effort);
                }
                Command::AnswerRequest {
                    session_id,
                    request_id,
                    option_id,
                    ..
                } => {
                    self.answer(&mut state, &mut receipt, session_id, request_id, option_id);
                }
                Command::SubmitFirstMessage { text, .. } => {
                    if text.trim().is_empty() {
                        receipt.error = Some("Enter a message".into());
                    } else if !state.snapshot.sessions.is_empty() {
                        receipt.error = Some(
                            "Only the first message is supported in this walking skeleton".into(),
                        );
                    } else if state.snapshot.setup.as_ref().is_some_and(|s| {
                        s.checking
                            || s.availability.is_none()
                            || s.selection.is_none()
                            || s.error.is_some()
                    }) {
                        receipt.error =
                            Some("Complete Codex setup before sending a message".into());
                    } else if !PathBuf::from(
                        state
                            .snapshot
                            .setup
                            .as_ref()
                            .map(|s| s.workspace.as_str())
                            .unwrap_or(&self.0.context.workspace),
                    )
                    .is_dir()
                    {
                        receipt.error = Some("Development workspace is not a directory".into());
                    } else {
                        let workspace = state
                            .snapshot
                            .setup
                            .as_ref()
                            .map(|s| s.workspace.clone())
                            .unwrap_or_else(|| self.0.context.workspace.clone());
                        let selection = state
                            .snapshot
                            .setup
                            .as_ref()
                            .and_then(|s| s.selection.clone())
                            .unwrap_or_else(|| ModelSelection {
                                provider: self.0.context.provider.clone(),
                                model: self.0.context.model.clone(),
                                effort: None,
                            });
                        let runtime_mode = state
                            .snapshot
                            .setup
                            .as_ref()
                            .map(|s| s.runtime_mode.clone())
                            .unwrap_or_else(|| "Scripted peer".into());
                        let session_id = id();
                        let turn_id = id();
                        let timestamp = now();
                        let session = Session {
                            id: session_id.clone(),
                            title: text.chars().take(64).collect(),
                            workspace: workspace.clone(),
                            provider: self.0.context.provider.clone(),
                            turns: vec![Turn {
                                id: turn_id.clone(),
                                session_id: session_id.clone(),
                                model_selection: selection.clone(),
                                runtime_mode,
                                status: TurnStatus::Working,
                                error: None,
                                started_at_ms: timestamp,
                                settled_at_ms: None,
                            }],
                            items: vec![Item {
                                id: id(),
                                session_id: session_id.clone(),
                                turn_id: turn_id.clone(),
                                kind: ItemKind::UserMessage,
                                text: text.clone(),
                                created_at_ms: timestamp,
                                provider_reference: None,
                                work: None,
                            }],
                            requests: vec![],
                        };
                        state.snapshot.sessions.push(session);
                        receipt.accepted = true;
                        receipt.session_id = Some(session_id);
                        receipt.turn_id = Some(turn_id.clone());
                        self.publish(&mut state);
                        // Intent and receipt are accepted under the lock before effects can ingest.
                        state
                            .receipts
                            .insert(receipt.command_id.clone(), receipt.clone());
                        let (controls, control_rx) = mpsc::unbounded_channel();
                        let engine = Arc::downgrade(&self.0);
                        let provider = self.0.provider.clone();
                        let request = StartRequest {
                            workspace: PathBuf::from(workspace),
                            text,
                            model_selection: selection,
                        };
                        let task = tokio::spawn(async move {
                            Self::run_provider(engine, provider, turn_id, request, control_rx)
                                .await;
                        });
                        state.runtimes.push(Runtime {
                            controls,
                            task: Some(task),
                        });
                    }
                }
                Command::Interrupt {
                    session_id,
                    turn_id,
                    ..
                } => {
                    if let Some(session) = state
                        .snapshot
                        .sessions
                        .first_mut()
                        .filter(|s| s.id == session_id)
                    {
                        if let Some(turn) = session.turns.first_mut().filter(|t| t.id == turn_id) {
                            receipt.accepted = true;
                            receipt.session_id = Some(session_id);
                            receipt.turn_id = Some(turn_id);
                            if turn.status == TurnStatus::Working {
                                turn.status = TurnStatus::Stopping;
                                for request in &mut session.requests {
                                    if request.status == RequestStatus::Pending {
                                        request.status = RequestStatus::Cancelled;
                                        request.uncertain = request.selected_option.is_some();
                                    }
                                }
                                for permit in state.response_permits.values() {
                                    permit.revoke();
                                }
                                self.publish(&mut state);
                                if let Some(runtime) = state.runtimes.last() {
                                    let _ = runtime.controls.send(ProviderControl::Interrupt);
                                }
                            }
                        } else {
                            receipt.error = Some("Turn not found".into());
                        }
                    } else {
                        receipt.error = Some("Session not found".into());
                    }
                }
            }
        }
        state
            .receipts
            .insert(receipt.command_id.clone(), receipt.clone());
        receipt
    }

    async fn run_provider(
        engine: Weak<Inner>,
        provider: Arc<dyn Provider>,
        turn_id: String,
        request: StartRequest,
        controls: mpsc::UnboundedReceiver<ProviderControl>,
    ) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let provider = provider.run(request, controls, sender);
        let ingest = |event| {
            if let Some(inner) = engine.upgrade() {
                Self(inner).ingest(&turn_id, event);
            }
        };
        tokio::pin!(provider);
        // Ingest serially, without a provider I/O await in the command path.
        let result = loop {
            tokio::select! {
                biased;
                event = receiver.recv() => match event {
                    Some(event) => ingest(event),
                    None => break provider.await,
                },
                result = &mut provider => break result,
            }
        };
        // Drain frames accepted before process completion before detecting missing terminal.
        while let Ok(event) = receiver.try_recv() {
            ingest(event);
        }
        if let Err(error) = result {
            ingest(ProviderEvent::Terminal {
                outcome: Outcome::Failed { message: error },
            });
        } else {
            let closing = engine
                .upgrade()
                .is_none_or(|inner| inner.state.lock().unwrap().closing);
            if !closing {
                ingest(ProviderEvent::Terminal {
                    outcome: Outcome::Failed {
                        message: "Provider ended without a terminal event".into(),
                    },
                });
            }
        }
    }

    /// Explicit host shutdown is awaited before exiting the application.
    pub async fn shutdown(&self) {
        let (runtimes, setup_job) = {
            let mut state = self.0.state.lock().unwrap();
            state.closing = true;
            for permit in state.response_permits.values() {
                permit.revoke();
            }
            let setup_job = state.setup_job.take();
            if let Some(job) = &setup_job {
                job.abort();
            }
            (std::mem::take(&mut state.runtimes), setup_job)
        };
        // The host can exit after this returns; the cancelled setup must already
        // have dropped its owned runtime, rather than waiting for another poll.
        if let Some(job) = setup_job {
            let _ = job.await;
        }
        for runtime in &runtimes {
            let _ = runtime.controls.send(ProviderControl::Shutdown);
        }
        for mut runtime in runtimes {
            if let Some(task) = runtime.task.take() {
                let _ = task.await;
            }
        }
    }
}
