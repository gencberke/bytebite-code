use async_trait::async_trait;
use bytebite_code_contracts::{Command, ModelInfo, ProviderAvailability, TurnStatus};
use bytebite_code_engine::{Engine, LocalTarget};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
    },
};
use tempfile::TempDir;
use tokio::{
    sync::Notify,
    time::{Duration, sleep, timeout},
};

#[derive(Clone, Default)]
struct Probe {
    mode: Arc<AtomicU8>,
    entered: Arc<AtomicBool>,
    release: Arc<Notify>,
    runs: Arc<AtomicUsize>,
}

#[async_trait]
impl Provider for Probe {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Test provider".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: Default::default(),
        }
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "test-provider".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "Model".into(),
                efforts: vec!["medium".into(), "high".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        _: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        match self.mode.load(Ordering::SeqCst) {
            0 => Ok(None),
            1 => Err("synthetic provider unavailable".into()),
            3 => {
                registry.unwrap().store("unreaped", "fixture-token")?;
                Err("synthetic cleanup failure".into())
            }
            _ => {
                self.entered.store(true, Ordering::SeqCst);
                self.release.notified().await;
                Err("synthetic provider unavailable".into())
            }
        }
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_, _, events| async move {
                    self.runs.fetch_add(1, Ordering::SeqCst);
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "original-conversation".into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        })
                        .unwrap();
                    Ok(())
                },
            ),
        )
    }
}

async fn wait(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("fixture deadline");
}

async fn prepared_session() -> (TempDir, Probe, Engine, String) {
    let root = TempDir::new().unwrap();
    let provider = Probe::default();
    let store = root.path().join("store");
    let engine = Engine::open(
        root.path().into(),
        Arc::new(provider.clone()),
        store.clone(),
    );
    engine.start_provider_checks();
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|draft| draft.selection.is_some())
    })
    .await;
    let start = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(start.accepted, "{start:?}");
    let session = start.session_id.unwrap();
    wait(|| engine.detail(&session).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    engine.shutdown().await;
    drop(engine);
    let engine = reopen_settled(&root, &provider);
    (root, provider, engine, session)
}

/// Reopens the store and proves startup recovery has nothing left to do: `Engine::open` loads
/// history synchronously and starts a recovery worker only for owned runtimes, so with none
/// saved the reopened engine is settled on return.
fn reopen_settled(root: &TempDir, provider: &Probe) -> Engine {
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let owned: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    drop(db);
    assert_eq!(owned, 0, "the previous run left owned runtimes to recover");
    let engine = Engine::open(
        root.path().into(),
        Arc::new(provider.clone()),
        root.path().join("store"),
    );
    assert_eq!(engine.snapshot().storage.unwrap().error, None);
    assert_eq!(engine.subscribe().snapshot.runtime_recovery_error, None);
    engine
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_followup_never_calls_run_and_queued_failure_keeps_head() {
    let (_root, provider, engine, session) = prepared_session().await;
    provider.mode.store(1, Ordering::SeqCst);
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: "followup".into(),
        session_id: session.clone(),
        text: "retain me".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns.len(), 2);
    assert_eq!(detail.turns[1].status, TurnStatus::Failed);
    assert!(
        detail.turns[1]
            .error
            .as_deref()
            .unwrap()
            .contains("synthetic provider unavailable")
    );
    assert!(
        detail
            .items
            .iter()
            .any(|item| item.turn_id == detail.turns[1].id && item.text == "retain me")
    );
    assert_eq!(provider.runs.load(Ordering::SeqCst), 1);
    assert!(
        engine
            .dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queue".into(),
                session_id: session.clone(),
                text: "queued".into(),
                model_selection: detail.turns[0].model_selection.clone(),
            })
            .accepted
    );
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    wait(|| engine.detail(&session).unwrap().session.queue.paused).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns.len(), 2);
    assert_eq!(detail.queue.entries[0].text, "queued");
    assert!(
        detail
            .queue
            .pause_reason
            .unwrap()
            .contains("synthetic provider unavailable")
    );
    assert_eq!(provider.runs.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_setup_after_failed_followup_probe_refuses_without_a_turn() {
    let (root, provider, engine, session) = prepared_session().await;
    provider.mode.store(2, Ordering::SeqCst);
    let pending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = session.clone();
        move || {
            engine.dispatch(Command::SendMessage {
                command_id: "stale".into(),
                session_id: session,
                text: "not accepted".into(),
            })
        }
    });
    wait(|| provider.entered.load(Ordering::SeqCst)).await;
    let _ = engine.dispatch(Command::Configure {
        command_id: "change-setup".into(),
        workspace: root.path().join("missing").to_string_lossy().into_owned(),
        model: None,
        effort: None,
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    provider.release.notify_one();
    let receipt = pending.await.unwrap();
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("setup changed"));
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(provider.runs.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_cancels_followup_probe_without_a_turn() {
    let (_root, provider, engine, session) = prepared_session().await;
    provider.mode.store(2, Ordering::SeqCst);
    let pending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = session.clone();
        move || {
            engine.dispatch(Command::SendMessage {
                command_id: "cancel".into(),
                session_id: session,
                text: "not accepted".into(),
            })
        }
    });
    wait(|| provider.entered.load(Ordering::SeqCst)).await;
    timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .unwrap();
    let receipt = pending.await.unwrap();
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("shutting down"));
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(provider.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_probe_cleanup_refuses_followup_and_keeps_recovery_record() {
    let (root, provider, engine, session) = prepared_session().await;
    provider.mode.store(3, Ordering::SeqCst);
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: "cleanup-failed".into(),
        session_id: session.clone(),
        text: "not accepted".into(),
    });
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("could not be cleaned up"));
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(provider.runs.load(Ordering::SeqCst), 1);
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let count: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_followup_receipt_write_rolls_back_turn_and_message() {
    let (root, provider, engine, session) = prepared_session().await;
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_followup BEFORE INSERT ON receipts WHEN NEW.command_id='failed-followup' BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").unwrap();
    drop(db);
    provider.mode.store(1, Ordering::SeqCst);
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: "failed-followup".into(),
        session_id: session.clone(),
        text: "not committed".into(),
    });
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("write failed"));
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns.len(), 1);
    assert!(!detail.items.iter().any(|item| item.text == "not committed"));
    engine.shutdown().await;
    // Shutdown has drained admissions and runtimes, so a wrongly started run would be counted.
    assert_eq!(provider.runs.load(Ordering::SeqCst), 1);
    drop(engine);
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("DROP TRIGGER reject_followup").unwrap();
    drop(db);
    let restored = reopen_settled(&root, &provider);
    let detail = restored.detail(&session).unwrap().session;
    assert_eq!(detail.turns.len(), 1);
    assert!(!detail.items.iter().any(|item| item.text == "not committed"));
    restored.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_target_rechecks_the_queue_after_the_unlocked_provider_probe() {
    let (_root, provider, engine, session) = prepared_session().await;
    let control = engine.read_session_control(&session).unwrap();
    let target = LocalTarget::message(
        &control.epoch,
        &control.summary,
        control.latest_turn.as_ref(),
    )
    .unwrap();
    provider.mode.store(2, Ordering::SeqCst);
    let command = Command::SendMessage {
        command_id: "followup".into(),
        session_id: session.clone(),
        text: "retain me".into(),
    };
    let pending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let command = command.clone();
        move || engine.dispatch_current(command, &target)
    });
    wait(|| provider.entered.load(Ordering::SeqCst)).await;
    // An empty paused queue still permits a direct send. Only the target
    // check can prevent the stale probe from committing a failed Turn.
    let pause = engine.dispatch(Command::PauseQueue {
        command_id: "pause".into(),
        session_id: session.clone(),
    });
    provider.release.notify_one();
    assert!(pause.accepted, "{pause:?}");
    let refused = pending.await.unwrap();
    assert!(!refused.accepted, "{refused:?}");
    let detail = engine.detail(&session).unwrap().session;
    assert!(detail.queue.paused);
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(provider.runs.load(Ordering::SeqCst), 1);

    // A stale observation must not reserve the command id.
    let control = engine.read_session_control(&session).unwrap();
    let current = LocalTarget::message(
        &control.epoch,
        &control.summary,
        control.latest_turn.as_ref(),
    )
    .unwrap();
    provider.mode.store(0, Ordering::SeqCst);
    let retry = engine.dispatch_current(command, &current);
    assert!(retry.accepted, "{retry:?}");
    engine.shutdown().await;
}
