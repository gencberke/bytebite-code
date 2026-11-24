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
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<sphyrna_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |_, _, _| async move { Ok(()) },
        ))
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
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<sphyrna_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |_, _controls, events| async move {
                let _ = events.send(ProviderEvent::ConversationConfirmed {
                    reference: "conversation".into(),
                });
                // Ignores Shutdown and never ends, like a wedged provider cleanup.
                std::future::pending().await
            },
        ))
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
