use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, ProviderCapabilities, Question, QuestionOption, SessionControl, Setting, TurnStatus,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderControl, ProviderDescriptor, ProviderVersion, RuntimeRegistry,
    protocol::ProviderEvent,
};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tempfile::TempDir;
use tokio::sync::Notify;

#[derive(Default)]
struct Controls {
    inputs: Mutex<Vec<(Option<String>, String)>>,
    owns_runtime: AtomicBool,
    reap_started: AtomicBool,
    reaped: (Mutex<bool>, Condvar),
    block_prepare: AtomicBool,
    prepare_started: AtomicBool,
    prepare_released: Notify,
    refuse_prepare: AtomicBool,
}

#[derive(Clone, Default)]
struct Peer(Arc<Controls>);

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Restart peer".into(),
            runtime_mode: "test".into(),
            requires_setup: false,
            capabilities: ProviderCapabilities {
                continuation: true,
                interrupt: true,
                ..Default::default()
            },
        }
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        _: std::path::PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        if self.0.block_prepare.swap(false, Ordering::SeqCst) {
            self.0.prepare_started.store(true, Ordering::SeqCst);
            self.0.prepare_released.notified().await;
        }
        if self.0.refuse_prepare.load(Ordering::SeqCst) {
            return Err("scripted admission refusal".into());
        }
        Ok(None)
    }

    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        assert_eq!(token, "owned previous runtime");
        self.0.reap_started.store(true, Ordering::SeqCst);
        let (lock, changed) = &self.0.reaped;
        let guard = lock.lock().unwrap();
        let (reaped, _) = changed
            .wait_timeout_while(guard, Duration::from_secs(5), |reaped| !*reaped)
            .unwrap();
        assert!(*reaped, "cleanup gate timed out");
        Ok(())
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, mut controls, events| async move {
                    self.0
                        .inputs
                        .lock()
                        .unwrap()
                        .push((request.conversation_reference.clone(), request.text.clone()));
                    let owned = self.0.owns_runtime.load(Ordering::SeqCst);
                    if owned {
                        request
                            .runtime_registry
                            .as_ref()
                            .unwrap()
                            .store("original runtime", "owned previous runtime")?;
                    }
                    if request.conversation_reference.is_none() {
                        events
                            .send(ProviderEvent::ConversationConfirmed {
                                reference: "original provider reference".into(),
                            })
                            .unwrap();
                    }
                    if request.text != "no provider work" {
                        events
                            .send(ProviderEvent::Text {
                                text: "provider started work".into(),
                            })
                            .unwrap();
                    }
                    if request.text == "pending" {
                        events
                            .send(ProviderEvent::Question {
                                reference: "pending callback".into(),
                                title: "Question".into(),
                                questions: vec![Question {
                                    id: "question".into(),
                                    header: None,
                                    prompt: "Choose".into(),
                                    options: vec![QuestionOption {
                                        id: "yes".into(),
                                        label: "Yes".into(),
                                        description: None,
                                    }],
                                    multi_select: false,
                                    allow_free_text: false,
                                    optional: false,
                                }],
                            })
                            .unwrap();
                    }
                    while let Some(control) = controls.recv().await {
                        if matches!(control, ProviderControl::Shutdown) {
                            if owned {
                                let _ = request
                                    .runtime_registry
                                    .as_ref()
                                    .unwrap()
                                    .remove("original runtime");
                            }
                            break;
                        }
                    }
                    Ok(())
                },
            ),
        )
    }
}

struct Fixture {
    root: TempDir,
    peer: Arc<Peer>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            root: TempDir::new().unwrap(),
            peer: Arc::new(Peer::default()),
        }
    }

    fn open_as(&self, instance: &str) -> Engine {
        Engine::open_with_registry(
            self.root.path().into(),
            ProviderRegistry::new(instance, self.peer.clone()).unwrap(),
            self.root.path().join("store"),
        )
    }

    fn open(&self) -> Engine {
        self.open_as("original")
    }

    async fn seed(&self, text: &str, automatic: bool) -> (Engine, String, String) {
        let engine = self.open();
        if automatic {
            set_automatic(&engine, "enable", true);
        }
        let receipt = engine.dispatch(Command::StartSession {
            command_id: "first".into(),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let session = receipt.session_id.unwrap();
        let turn = receipt.turn_id.unwrap();
        wait(|| {
            let detail = engine.detail(&session).unwrap().session;
            detail.provider_conversation_reference.is_some()
                && (text == "no provider work" || detail.items.len() >= 2)
                && (text != "pending" || !detail.requests.is_empty())
        })
        .await;
        (engine, session, turn)
    }
}

fn set_automatic(engine: &Engine, command_id: &str, enabled: bool) {
    let receipt = engine.dispatch(Command::SaveSetting {
        command_id: command_id.into(),
        setting: Setting {
            key: "general.autoContinue".into(),
            value: enabled.into(),
        },
    });
    assert!(receipt.accepted, "{receipt:?}");
}

async fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "condition did not become true");
        tokio::task::yield_now().await;
    }
}

fn control(engine: &Engine, session: &str) -> SessionControl {
    engine.read_session_control(session).unwrap()
}

fn resume(id: &str, session: &str, turn: &str) -> Command {
    Command::ContinueInterruptedTurn {
        command_id: id.into(),
        session_id: session.into(),
        turn_id: turn.into(),
    }
}

#[tokio::test(start_paused = true)]
async fn manual_recovery_is_offered_with_automation_off_and_resumes_the_original() {
    let f = Fixture::new();
    let (engine, session, turn) = f.seed("original input", false).await;
    drop(engine);
    let engine = f.open();
    let mut subscription = engine.subscribe();
    assert!(subscription.snapshot.restart_continuations.is_empty());
    engine.start_provider_checks();
    let event = subscription.events.try_recv().unwrap();
    assert!(matches!(
        event.update,
        bytebite_code_contracts::EngineUpdate::RestartContinuationChanged {
            continuation: Some(_),
            ..
        }
    ));
    let offer = control(&engine, &session).restart_continuation.unwrap();
    assert_eq!(offer.turn_id, turn);
    assert!(offer.can_continue);
    assert!(offer.auto_continue_at.is_none());
    tokio::time::advance(Duration::from_secs(20)).await;
    assert_eq!(f.peer.0.inputs.lock().unwrap().len(), 1);

    let command = resume("manual", &session, &turn);
    f.peer.0.block_prepare.store(true, Ordering::SeqCst);
    let prepared = {
        let engine = engine.clone();
        let command = command.clone();
        tokio::task::spawn_blocking(move || engine.dispatch(command))
    };
    wait(|| f.peer.0.prepare_started.load(Ordering::SeqCst)).await;
    assert!(!engine.dispatch(command.clone()).accepted);
    f.peer.0.prepare_released.notify_one();
    let receipt = prepared.await.unwrap();
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(engine.dispatch(command), receipt);
    assert!(!engine.dispatch(resume("late", &session, &turn)).accepted);
    wait(|| f.peer.0.inputs.lock().unwrap().len() == 2).await;
    let (reference, prompt) = f.peer.0.inputs.lock().unwrap()[1].clone();
    assert_eq!(reference.as_deref(), Some("original provider reference"));
    assert!(prompt.contains("may already have taken effect") && prompt.contains("do not repeat"));
    assert!(control(&engine, &session).restart_continuation.is_none());
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 2);
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn pending_held_stopping_graceful_and_unobserved_turns_do_not_offer_recovery() {
    for scenario in [
        "pending",
        "held",
        "stopping",
        "shutdown",
        "no provider work",
        "retired instance",
    ] {
        let f = Fixture::new();
        let (engine, session, turn) = f.seed(scenario, true).await;
        match scenario {
            "held" => {
                let queue = engine.dispatch(Command::QueueMessage {
                    stopping_turn_id: None,
                    command_id: "queue".into(),
                    session_id: session.clone(),
                    text: "held input".into(),
                    model_selection: control(&engine, &session).summary.latest_model_selection,
                });
                assert!(queue.accepted, "{queue:?}");
            }
            "stopping" => {
                let stop = engine.dispatch(Command::Interrupt {
                    command_id: "stop".into(),
                    session_id: session.clone(),
                    turn_id: turn.clone(),
                });
                assert!(stop.accepted);
            }
            "shutdown" => engine.shutdown().await,
            _ => {}
        }
        drop(engine);
        let engine = if scenario == "retired instance" {
            f.open_as("replacement")
        } else {
            f.open()
        };
        engine.start_provider_checks();
        let recovered = control(&engine, &session);
        assert!(recovered.restart_continuation.is_none(), "{scenario}");
        assert_eq!(
            recovered.latest_turn.unwrap().status,
            TurnStatus::Interrupted
        );
        if scenario == "held" {
            assert!(recovered.summary.queue.paused);
            assert_eq!(recovered.summary.queue.entries[0].text, "held input");
        }
        assert!(
            !engine.dispatch(resume("manual", &session, &turn)).accepted,
            "{scenario}"
        );
        tokio::time::advance(Duration::from_secs(20)).await;
        assert_eq!(f.peer.0.inputs.lock().unwrap().len(), 1, "{scenario}");
        engine.shutdown().await;
    }
}

#[tokio::test(start_paused = true)]
async fn cancellation_setting_and_fresh_send_fence_automatic_admission_after_cleanup() {
    for action in ["cancel", "settings", "fresh send", "refusal"] {
        let f = Fixture::new();
        f.peer.0.owns_runtime.store(true, Ordering::SeqCst);
        let (engine, session, turn) = f.seed("original input", true).await;
        drop(engine);
        f.peer.0.owns_runtime.store(false, Ordering::SeqCst);
        let engine = f.open();
        engine.start_provider_checks();
        wait(|| f.peer.0.reap_started.load(Ordering::SeqCst)).await;
        assert!(control(&engine, &session).restart_continuation.is_none());
        tokio::time::advance(Duration::from_secs(25)).await;
        assert_eq!(f.peer.0.inputs.lock().unwrap().len(), 1);
        *f.peer.0.reaped.0.lock().unwrap() = true;
        f.peer.0.reaped.1.notify_one();
        wait(|| control(&engine, &session).restart_continuation.is_some()).await;
        let offer = control(&engine, &session).restart_continuation.unwrap();
        assert!(offer.auto_continue_at.is_some());
        f.peer.0.block_prepare.store(true, Ordering::SeqCst);
        tokio::time::advance(Duration::from_secs(9)).await;
        assert!(!f.peer.0.prepare_started.load(Ordering::SeqCst));
        tokio::time::advance(Duration::from_secs(1)).await;
        wait(|| f.peer.0.prepare_started.load(Ordering::SeqCst)).await;
        match action {
            "cancel" => {
                let command = Command::CancelRestartContinuation {
                    command_id: "cancel".into(),
                    session_id: session.clone(),
                    turn_id: turn.clone(),
                };
                let cancelled = engine.dispatch(command.clone());
                assert!(cancelled.accepted);
                assert_eq!(engine.dispatch(command), cancelled);
            }
            "settings" => set_automatic(&engine, "disable", false),
            "fresh send" => {
                let receipt = engine.dispatch(Command::SendMessage {
                    command_id: "fresh".into(),
                    session_id: session.clone(),
                    text: "new user text".into(),
                });
                assert!(receipt.accepted, "{receipt:?}");
            }
            "refusal" => f.peer.0.refuse_prepare.store(true, Ordering::SeqCst),
            _ => unreachable!(),
        }
        f.peer.0.prepare_released.notify_one();
        if action == "refusal" {
            wait(|| {
                control(&engine, &session)
                    .restart_continuation
                    .unwrap()
                    .reason
                    .contains("scripted admission refusal")
            })
            .await;
        }
        tokio::time::advance(Duration::from_secs(30)).await;
        if action == "fresh send" {
            wait(|| f.peer.0.inputs.lock().unwrap().len() == 2).await;
            assert_eq!(f.peer.0.inputs.lock().unwrap()[1].1, "new user text");
            assert!(control(&engine, &session).restart_continuation.is_none());
        } else {
            assert_eq!(
                engine.detail(&session).unwrap().session.turns.len(),
                1,
                "{action}"
            );
            assert!(
                control(&engine, &session)
                    .restart_continuation
                    .unwrap()
                    .auto_continue_at
                    .is_none()
            );
        }
        engine.shutdown().await;
    }
}

#[tokio::test(start_paused = true)]
async fn three_automatic_attempts_are_the_rapid_restart_limit() {
    let f = Fixture::new();
    let (mut engine, session, _) = f.seed("original input", true).await;
    for attempts in 1..=3 {
        drop(engine);
        engine = f.open();
        engine.start_provider_checks();
        let offer = control(&engine, &session).restart_continuation.unwrap();
        assert!(offer.auto_continue_at.is_some(), "{attempts}");
        tokio::time::advance(Duration::from_secs(10)).await;
        wait(|| {
            let saved = engine.detail(&session).unwrap().session;
            saved.turns.len() == attempts + 1 && saved.items.len() >= 2 * (attempts + 1)
        })
        .await;
        let latest = engine
            .detail(&session)
            .unwrap()
            .session
            .turns
            .pop()
            .unwrap();
        assert_eq!(latest.automatic_restart_chain.unwrap().len(), attempts);
    }
    drop(engine);
    let engine = f.open();
    engine.start_provider_checks();
    let offer = control(&engine, &session).restart_continuation.unwrap();
    assert!(offer.can_continue);
    assert!(offer.auto_continue_at.is_none());
    tokio::time::advance(Duration::from_secs(30)).await;
    assert_eq!(f.peer.0.inputs.lock().unwrap().len(), 4);
    assert!(
        engine
            .dispatch(resume("manual beyond cap", &session, &offer.turn_id))
            .accepted
    );
    engine.shutdown().await;
}
