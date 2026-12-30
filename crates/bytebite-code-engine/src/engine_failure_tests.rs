//! A panic under the engine lock leaves a failed engine that refuses work with
//! one restart message, and guards never lock while unwinding (GEN-157).
use super::*;
use async_trait::async_trait;
use std::sync::atomic::Ordering;
use tokio::time::{Duration, timeout};

#[derive(Clone)]
struct IdleProvider;

#[async_trait]
impl Provider for IdleProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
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
                    if request.text == "wait for Stop" {
                        events
                            .send(ProviderEvent::ConversationConfirmed {
                                reference: "waiting".into(),
                            })
                            .unwrap();
                        assert!(matches!(
                            controls.recv().await,
                            Some(ProviderControl::Interrupt)
                        ));
                        events
                            .send(ProviderEvent::Terminal {
                                outcome: Outcome::Interrupted,
                            })
                            .unwrap();
                    }
                    Ok(())
                },
            ),
        )
    }
}

fn save_setting(command_id: &str) -> Command {
    Command::SaveSetting {
        command_id: command_id.into(),
        setting: Setting {
            key: "theme".into(),
            value: serde_json::json!("dark"),
        },
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_panic_under_the_lock_refuses_every_later_command_with_one_restart_message() {
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::new(workspace.path().into(), Arc::new(IdleProvider));
    assert!(engine.dispatch(save_setting("before")).accepted);

    engine.0.panic_under_lock.store(true, Ordering::SeqCst);
    let panicked = engine.dispatch(save_setting("panicking"));
    assert!(!panicked.accepted);
    assert_eq!(panicked.command_id, "panicking");
    assert_eq!(panicked.error.as_deref(), Some(ENGINE_FAILED));

    for command in [
        save_setting("later"),
        Command::StartSession {
            command_id: "start".into(),
            text: "hello".into(),
            expected_draft_revision: None,
        },
        Command::SelectSession {
            command_id: "select".into(),
            session_id: None,
        },
    ] {
        let receipt = engine.dispatch(command);
        assert!(!receipt.accepted);
        assert_eq!(receipt.error.as_deref(), Some(ENGINE_FAILED));
    }
    assert_eq!(engine.read_settings().unwrap_err(), ENGINE_FAILED);
    // The renderer can still connect and show the last state.
    let _ = engine.subscribe();
    timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .expect("shutdown of a failed engine returns");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guards_do_not_lock_the_engine_while_unwinding() {
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::new(workspace.path().into(), Arc::new(IdleProvider));
    let inner = engine.0.clone();
    let (finished, mut completion) = watch::channel(false);
    let unwinding = std::thread::spawn(move || {
        let _admission = AdmissionGuard {
            id: "admission".into(),
            engine: Arc::downgrade(&inner),
            finished,
        };
        let registry = StoreRuntimeRegistry::new(Arc::downgrade(&inner), "default".into());
        registry.pending.lock().unwrap().insert("runtime".into());
        let _state = inner.state.lock().unwrap();
        panic!("test panic under the engine lock");
    });
    // Without the fix a guard locks the poisoned engine while unwinding, panics
    // again and aborts the whole process.
    assert!(unwinding.join().is_err());
    assert!(*completion.borrow_and_update());
    assert_eq!(
        engine.dispatch(save_setting("after")).error.as_deref(),
        Some(ENGINE_FAILED)
    );
}

#[derive(Clone)]
struct StuckProvider;

#[async_trait]
impl Provider for StuckProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_, _controls, events| async move {
                    let _ = events.send(ProviderEvent::ConversationConfirmed {
                        reference: "conversation".into(),
                    });
                    // Ignores Shutdown and never ends, like a wedged provider cleanup.
                    std::future::pending().await
                },
            ),
        )
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_stops_waiting_for_a_provider_that_never_ends() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(StuckProvider),
        directory.path().into(),
    );
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "hello".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{:?}", started.error);
    let finished = timeout(
        Duration::from_secs(5),
        engine.shutdown_within(Duration::from_millis(300)),
    )
    .await
    .expect("shutdown gives up at its limit");
    assert!(!finished);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stalled_checkout_read_allows_stop_in_another_session() {
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::new(workspace.path().into(), Arc::new(IdleProvider));
    let working = engine.dispatch(Command::StartSession {
        command_id: "hold".into(),
        text: "wait for Stop".into(),
        expected_draft_revision: None,
    });
    let working_session = working.session_id.unwrap();
    let working_turn = working.turn_id.unwrap();
    timeout(Duration::from_secs(5), async {
        while engine
            .detail(&working_session)
            .unwrap()
            .session
            .provider_conversation_reference
            .is_none()
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let session = engine
        .dispatch(Command::StartSession {
            command_id: "start".into(),
            text: "first".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    let (entered, waiting) = std::sync::mpsc::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let opening = session.clone();
    let read = std::thread::spawn({
        let engine = engine.clone();
        move || {
            engine.read_control_with_checkout(&session, |_| {
                entered.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(5)).unwrap();
                None
            })
        }
    });
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    let activity = tokio::task::spawn_blocking({
        let engine = engine.clone();
        move || engine.read_session_activity(&opening)
    });
    let control = timeout(Duration::from_secs(1), activity)
        .await
        .expect("activity should not wait for the transcript checkout")
        .unwrap()
        .unwrap();
    assert!(control.checkout.is_none());
    assert_eq!(control.latest_turn.unwrap().session_id, control.session_id);
    let command = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = working_session.clone();
        move || {
            engine.dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: session,
                turn_id: working_turn,
            })
        }
    });
    let interrupted = timeout(Duration::from_secs(1), async {
        assert!(command.await.unwrap().accepted);
        while engine.detail(&working_session).unwrap().session.turns[0].status
            != TurnStatus::Interrupted
        {
            tokio::task::yield_now().await;
        }
    })
    .await;
    release.send(()).unwrap();
    assert!(read.join().unwrap().is_ok());
    interrupted.expect("Stop was blocked on another Session's checkout");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_receipt_recovery_never_recreates_a_deleted_session() {
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::new(workspace.path().into(), Arc::new(IdleProvider));
    let first = Command::StartSession {
        command_id: "first".into(),
        text: "hello".into(),
        expected_draft_revision: None,
    };
    let saved = engine.deliver_local_message(first.clone(), None).unwrap();
    assert!(saved.accepted, "{saved:?}");
    assert_eq!(
        engine.local_message_receipt(&first).unwrap(),
        Some(saved.clone())
    );
    let stolen = Command::SendMessage {
        command_id: saved.command_id,
        session_id: "a-different-session".into(),
        text: "other".into(),
    };
    assert!(engine.local_message_receipt(&stolen).is_err());
    let session_id = saved.session_id.unwrap();
    let follow_up = Command::SendMessage {
        command_id: "next".into(),
        session_id: session_id.clone(),
        text: "again".into(),
    };
    assert!(
        engine
            .deliver_local_message(follow_up.clone(), None)
            .is_err()
    );
    let stale = engine
        .deliver_local_message(follow_up, Some(&LocalTarget::receipt_only()))
        .unwrap();
    assert!(!stale.accepted);
    timeout(Duration::from_secs(5), async {
        while engine.0.lock_state().unwrap().has_runtime(&session_id) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let deleted = engine.dispatch(Command::DeleteSession {
        command_id: "delete".into(),
        session_id,
        remove_worktree: false,
    });
    assert!(deleted.accepted, "{deleted:?}");
    assert_eq!(engine.local_message_receipt(&first).unwrap(), None);
    assert!(engine.snapshot().sessions.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_delivery_failure_is_distinct_from_a_definite_refusal() {
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::new(workspace.path().into(), Arc::new(IdleProvider));
    let message = |id: &str| Command::StartSession {
        command_id: id.into(),
        text: "hello".into(),
        expected_draft_revision: Some("stale".into()),
    };
    let refused = engine
        .deliver_local_message(message("stale"), None)
        .unwrap();
    assert!(!refused.accepted);
    assert_eq!(
        engine.local_message_receipt(&message("stale")).unwrap(),
        Some(refused)
    );

    engine
        .0
        .lock_state()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .execute_batch(
            "CREATE TEMP TRIGGER reject_receipt BEFORE INSERT ON receipts
         BEGIN SELECT RAISE(ABORT, 'receipt write failed'); END;",
        )
        .unwrap();
    assert!(
        engine
            .deliver_local_message(message("write"), None)
            .is_err()
    );

    engine.shutdown().await;

    let engine = Engine::new(workspace.path().into(), Arc::new(IdleProvider));
    engine.0.panic_under_lock.store(true, Ordering::SeqCst);
    assert!(
        engine
            .deliver_local_message(message("panic"), None)
            .is_err()
    );
    assert!(engine.local_message_receipt(&message("panic")).is_err());
    assert!(
        engine
            .deliver_local_message(message("later"), None)
            .is_err()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn local_editor_reads_do_not_wait_for_engine_history_work() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(IdleProvider),
        directory.path().into(),
    );
    let sessions = engine.local_sessions();
    let accepted = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "hello".into(),
        expected_draft_revision: None,
    });
    let id = accepted.session_id.unwrap();
    let (publish, read) = std::sync::mpsc::sync_channel(1);
    let held = engine.0.lock_state().unwrap();
    let worker = std::thread::spawn(move || {
        let _ = publish.send(sessions.confirmed(&id));
    });
    let result = read.recv_timeout(Duration::from_secs(2));
    drop(held);
    worker.join().unwrap();
    let row = result
        .expect("the editor waited for the engine lock")
        .unwrap()
        .unwrap();
    assert!(!row.side && !row.archived);
    engine.shutdown().await;
}
