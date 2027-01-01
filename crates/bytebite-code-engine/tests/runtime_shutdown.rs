use async_trait::async_trait;
use bytebite_code_contracts::{Command, ModelSelection, TurnStatus};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{
    Provider, ProviderVersion, RuntimeRegistry,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use tokio::time::{Duration, sleep, timeout};

/// No public signal marks shutdown parked on blocked work, or a queue kick that declined to
/// start, so a wrong early return or start gets this long to appear. A correct engine cannot fail
/// on a busy machine: shutdown verdicts are read inside the shutdown task, and declined work
/// never starts however long the test waits.
const MISBEHAVIOR_WINDOW: Duration = Duration::from_millis(100);

/// Starts shutdown and reports whether it returned while `released()` was still false.
fn shutdown_reporting_early_return(
    engine: &Engine,
    released: impl Fn() -> bool + Send + 'static,
) -> tokio::task::JoinHandle<bool> {
    let engine = engine.clone();
    tokio::spawn(async move {
        engine.shutdown().await;
        !released()
    })
}

async fn returned_early(shutdown: tokio::task::JoinHandle<bool>) -> bool {
    timeout(Duration::from_secs(5), shutdown)
        .await
        .expect("shutdown did not finish after release")
        .unwrap()
}

#[derive(Default)]
struct Gate {
    engine: Mutex<Option<Engine>>,
    dropping: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
}

#[derive(Clone)]
struct Factory(Arc<Gate>);
struct Bound {
    gate: Arc<Gate>,
    // A real finishing task can retain engine state briefly while releasing it.
    _engine: Engine,
}

#[derive(Default)]
struct ReaperGate {
    entered: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
}

struct BlockingReaper(Arc<ReaperGate>);

#[derive(Default)]
struct AdmissionGate {
    entered: AtomicBool,
    cleaning: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
}
struct PendingAdmission(Arc<AdmissionGate>);
struct PendingCleanup(Arc<AdmissionGate>);

impl Drop for PendingCleanup {
    fn drop(&mut self) {
        self.0.cleaning.store(true, Ordering::SeqCst);
        let mut released = self.0.released.lock().unwrap();
        while !*released {
            released = self.0.resume.wait(released).unwrap();
        }
    }
}

#[async_trait]
impl Provider for PendingAdmission {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self(self.0.clone()))
    }
    async fn prepare_version_owned(
        self: Arc<Self>,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        let _cleanup = PendingCleanup(self.0.clone());
        self.0.entered.store(true, Ordering::SeqCst);
        std::future::pending().await
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("a pending admission cannot start a Turn")
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_shutdowns_both_wait_for_admission_cleanup() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(AdmissionGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(PendingAdmission(gate.clone())),
    );
    let pending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        move || {
            engine.dispatch(Command::StartSession {
                command_id: "start".into(),
                text: "work".into(),
                expected_draft_revision: None,
            })
        }
    });
    timeout(Duration::from_secs(5), async {
        while !gate.entered.load(Ordering::SeqCst) {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let first = shutdown_reporting_early_return(&engine, {
        let gate = gate.clone();
        move || *gate.released.lock().unwrap()
    });
    timeout(Duration::from_secs(5), async {
        while !gate.cleaning.load(Ordering::SeqCst) {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let second = shutdown_reporting_early_return(&engine, {
        let gate = gate.clone();
        move || *gate.released.lock().unwrap()
    });
    sleep(MISBEHAVIOR_WINDOW).await;
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_all();
    let first_early = returned_early(first).await;
    let second_early = returned_early(second).await;
    assert!(
        !first_early && !second_early,
        "shutdown returned while admission cleanup was pending"
    );
    assert!(!pending.await.unwrap().accepted);
}

#[async_trait]
impl Provider for BlockingReaper {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self(self.0.clone()))
    }
    fn reap_runtime(&self, _: &str) -> Result<(), String> {
        self.0.entered.store(true, Ordering::SeqCst);
        let mut released = self.0.released.lock().unwrap();
        while !*released {
            released = self.0.resume.wait(released).unwrap();
        }
        Ok(())
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("this test only recovers an owned runtime")
    }
}

#[async_trait]
impl Provider for Factory {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Bound {
            gate: self.0.clone(),
            _engine: self.0.engine.lock().unwrap().take().unwrap(),
        })
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("work must use the bound provider")
    }
}

#[async_trait]
impl Provider for Bound {
    fn for_turn(&self) -> Arc<dyn Provider> {
        unreachable!()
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

impl Drop for Bound {
    fn drop(&mut self) {
        self.gate.dropping.store(true, Ordering::SeqCst);
        let mut released = self.gate.released.lock().unwrap();
        while !*released {
            released = self.gate.resume.wait(released).unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_waits_until_a_finished_runtime_releases_its_engine_state() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let provider = Arc::new(Factory(gate.clone()));
    let engine = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    *gate.engine.lock().unwrap() = Some(engine.clone());
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "work".into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    timeout(Duration::from_secs(5), async {
        while !gate.dropping.load(Ordering::SeqCst) {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    let shutdown = shutdown_reporting_early_return(&engine, {
        let gate = gate.clone();
        move || *gate.released.lock().unwrap()
    });
    sleep(MISBEHAVIOR_WINDOW).await;
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    let completed_early = returned_early(shutdown).await;
    drop(engine);
    let reopened = Engine::open(PathBuf::from(workspace.path()), provider, dir.path().into());
    assert_eq!(reopened.snapshot().storage.unwrap().error, None);
    assert!(
        !completed_early,
        "shutdown returned before its finished provider task released engine state"
    );
    reopened.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_waits_for_startup_runtime_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(ReaperGate::default());
    let provider = Arc::new(BlockingReaper(gate.clone()));
    let engine = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    engine.shutdown().await;
    drop(engine);
    let db = rusqlite::Connection::open(dir.path().join("history.sqlite3")).unwrap();
    db.execute("INSERT INTO owned_runtimes (id,token,provider_instance) VALUES ('owned','token','default')", []).unwrap();
    drop(db);

    let engine = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    timeout(Duration::from_secs(5), async {
        while !gate.entered.load(Ordering::SeqCst) {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let shutdown = shutdown_reporting_early_return(&engine, {
        let gate = gate.clone();
        move || *gate.released.lock().unwrap()
    });
    sleep(MISBEHAVIOR_WINDOW).await;
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    let completed_early = returned_early(shutdown).await;
    assert!(
        !completed_early,
        "shutdown returned before startup runtime recovery completed"
    );
    drop(engine);
    let reopened = Engine::open(workspace.path().into(), provider, dir.path().into());
    assert_eq!(reopened.snapshot().storage.unwrap().error, None);
    assert!(
        reopened
            .subscribe()
            .snapshot
            .runtime_recovery_error
            .is_none()
    );
    reopened.shutdown().await;
}

#[derive(Default)]
struct FinishGate {
    calls: AtomicUsize,
    dropping: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
}
struct QueueFactory(Arc<FinishGate>);
struct QueueBound {
    gate: Arc<FinishGate>,
    call: usize,
}

#[async_trait]
impl Provider for QueueFactory {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(QueueBound {
            gate: self.0.clone(),
            call: self.0.calls.fetch_add(1, Ordering::SeqCst),
        })
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("work uses the bound provider")
    }
}
#[async_trait]
impl Provider for QueueBound {
    fn for_turn(&self) -> Arc<dyn Provider> {
        unreachable!()
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, _, events| async move {
                    if request.text == "queued" {
                        assert_eq!(request.conversation_reference.as_deref(), Some("thread"));
                    }
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "thread".into(),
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
impl Drop for QueueBound {
    fn drop(&mut self) {
        if self.call == 0 {
            self.gate.dropping.store(true, Ordering::SeqCst);
            let mut released = self.gate.released.lock().unwrap();
            while !*released {
                released = self.gate.resume.wait(released).unwrap();
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queue_waits_for_cleanup_and_a_settled_turn_releases_its_workspace() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(FinishGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(QueueFactory(gate.clone())),
    );
    let session = engine
        .dispatch(Command::StartSession {
            command_id: "first".into(),
            text: "first".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    timeout(Duration::from_secs(5), async {
        while !gate.dropping.load(Ordering::SeqCst) {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let delete = engine.dispatch(Command::DeleteSession {
        command_id: "delete-early".into(),
        session_id: session.clone(),
        remove_worktree: false,
    });
    let other = engine.dispatch(Command::StartSession {
        command_id: "same-workspace".into(),
        text: "other".into(),
        expected_draft_revision: None,
    });
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue".into(),
        session_id: session.clone(),
        text: "queued".into(),
        model_selection: ModelSelection {
            provider: "Provider".into(),
            model: "captured".into(),
            effort: None,
            modes: vec![],
        },
    });
    let other_settled = timeout(Duration::from_secs(5), async {
        let Some(other) = other.session_id.as_deref() else {
            return false;
        };
        while engine
            .read_session_control(other)
            .unwrap()
            .latest_turn
            .unwrap()
            .status
            .is_active()
        {
            sleep(Duration::from_millis(5)).await;
        }
        true
    })
    .await;
    sleep(MISBEHAVIOR_WINDOW).await;
    let calls_before_release = gate.calls.load(Ordering::SeqCst);
    let queue_before_release = engine.detail(&session).unwrap().session.queue.entries.len();
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    assert!(!delete.accepted);
    assert!(other.accepted && queued.accepted);
    assert_eq!(other_settled, Ok(true));
    assert_eq!(
        calls_before_release, 2,
        "queued work started before provider cleanup"
    );
    assert_eq!(queue_before_release, 1);
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns.len() != 2
            || engine.detail(&session).unwrap().session.turns[1].status != TurnStatus::Completed
        {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(gate.calls.load(Ordering::SeqCst), 3);
    engine.shutdown().await;
}
