use super::*;
use async_trait::async_trait;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::{
    sync::Notify,
    time::{Duration, sleep, timeout},
};

#[derive(Clone, Default)]
struct Scripted {
    calls: Arc<AtomicUsize>,
    mode: Arc<AtomicUsize>,
    release: Arc<Notify>,
    confirmed: Arc<AtomicUsize>,
}
#[async_trait]
impl Provider for Scripted {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    async fn run(
        &self,
        request: StartRequest,
        _controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        if call > 0 {
            assert_eq!(
                request.conversation_reference.as_deref(),
                Some("conversation")
            );
        }
        let mode = self.mode.load(Ordering::SeqCst);
        if mode == 3 {
            self.release.notified().await;
        }
        events
            .send(ProviderEvent::ConversationConfirmed {
                reference: "conversation".into(),
            })
            .unwrap();
        if mode == 3 {
            self.confirmed.store(1, Ordering::SeqCst);
            std::future::pending::<()>().await;
        }
        events
            .send(ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            })
            .unwrap();
        if mode == 1 {
            self.release.notified().await;
        }
        Ok(())
    }
}
fn start(engine: &Engine) -> CommandReceipt {
    engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
    })
}
fn send(engine: &Engine, id: &str, session: &str) -> CommandReceipt {
    engine.dispatch(Command::SendMessage {
        command_id: id.into(),
        session_id: session.into(),
        text: "next".into(),
    })
}
async fn wait_for(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
async fn settled(engine: &Engine, session: &str) {
    wait_for(|| {
        let state = engine.0.state.lock().unwrap();
        !state.runtimes.contains_key(session)
            && !state.sessions[session]
                .detail
                .turns
                .last()
                .unwrap()
                .status
                .is_active()
    })
    .await;
}

#[tokio::test]
async fn duplicate_followup_is_not_replayed_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(Scripted::default());
    let engine = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    let session = start(&engine).session_id.unwrap();
    settled(&engine, &session).await;
    let receipt = send(&engine, "same-command", &session);
    assert!(receipt.accepted);
    settled(&engine, &session).await;
    engine.shutdown().await;
    drop(engine);
    let restored = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    assert_eq!(send(&restored, "same-command", &session), receipt);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    assert_eq!(restored.detail(&session).unwrap().session.turns.len(), 2);
    restored.shutdown().await;
}

#[tokio::test]
async fn terminal_does_not_allow_send_until_runtime_cleanup_returns() {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(Scripted::default());
    provider.mode.store(1, Ordering::SeqCst);
    let engine = Engine::new(workspace.path().canonicalize().unwrap(), provider.clone());
    let session = start(&engine).session_id.unwrap();
    wait_for(|| engine.detail(&session).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    assert!(!send(&engine, "too-early", &session).accepted);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    provider.mode.store(0, Ordering::SeqCst);
    provider.release.notify_one();
    settled(&engine, &session).await;
    assert!(send(&engine, "after-cleanup", &session).accepted);
    settled(&engine, &session).await;
    engine.shutdown().await;
}

#[test]
fn loss_after_confirmation_before_store_keeps_session_read_only() {
    use std::{
        os::unix::process::ExitStatusExt, process::Command as ProcessCommand, time::Instant,
    };
    if let Some(root) = std::env::var_os("SPHYRNA_CONFIRMATION_LOSS_TEST") {
        let root = PathBuf::from(root);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let provider = Arc::new(Scripted::default());
        provider.mode.store(3, Ordering::SeqCst);
        let engine = Engine::open(root.join("workspace"), provider.clone(), root.join("store"));
        runtime.block_on(async {
            assert!(start(&engine).accepted);
            wait_for(|| provider.calls.load(Ordering::SeqCst) == 1).await;
        });
        // Freeze ingestion, then release the provider and wait until it has
        // enqueued confirmation. Kill this process before the lock can be released.
        let _guard = engine.0.state.lock().unwrap();
        provider.release.notify_one();
        let deadline = Instant::now() + Duration::from_secs(5);
        while provider.confirmed.load(Ordering::SeqCst) != 1 {
            assert!(Instant::now() < deadline, "provider did not confirm");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(unsafe { libc::kill(libc::getpid(), libc::SIGKILL) }, 0);
        // Delivery can occur after the syscall returns; never unlock before it.
        loop {
            std::thread::park();
        }
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("workspace")).unwrap();
    let status = ProcessCommand::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "continuation_tests::loss_after_confirmation_before_store_keeps_session_read_only",
            "--nocapture",
        ])
        .env("SPHYRNA_CONFIRMATION_LOSS_TEST", dir.path())
        .status()
        .unwrap();
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    let provider = Arc::new(Scripted::default());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let restored = Engine::open(
            dir.path().join("workspace"),
            provider.clone(),
            dir.path().join("store"),
        );
        let snapshot = restored.snapshot();
        assert_eq!(snapshot.sessions.len(), 1);
        let saved = &snapshot.sessions[0];
        assert!(saved.provider_conversation_reference.is_none());
        assert_eq!(saved.turns[0].status, TurnStatus::Interrupted);
        assert!(saved.unread, "recovered unselected Session must be unread");
        assert!(!send(&restored, "retry", &saved.id).accepted);
        assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
        restored.shutdown().await;
    });
}

#[derive(Clone, Default)]
struct DelayedVersion {
    inspections: Arc<AtomicUsize>,
    started: Arc<AtomicUsize>,
    release: Arc<Notify>,
}

#[async_trait]
impl Provider for DelayedVersion {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> sphyrna_provider::ProviderDescriptor {
        sphyrna_provider::ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "mode".into(),
        }
    }
    async fn inspect(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let version = if self.inspections.fetch_add(1, Ordering::SeqCst) == 0 {
            "A"
        } else {
            "B"
        };
        Ok(ProviderAvailability {
            executable: version.into(),
            version: version.into(),
            tested: true,
            models: vec![ModelInfo {
                id: "model".into(),
                label: "model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
            }],
        })
    }
    async fn run(
        &self,
        _request: StartRequest,
        _controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        self.started.fetch_add(1, Ordering::SeqCst);
        self.release.notified().await;
        events
            .send(ProviderEvent::VersionDetected {
                version: "old-unverified".into(),
                tested: false,
            })
            .unwrap();
        Err("old-unverified requires acknowledgement".into())
    }
}

#[tokio::test]
async fn stale_turn_version_does_not_replace_newer_setup() {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(DelayedVersion::default());
    let engine = Engine::new(workspace.path().into(), provider.clone());
    let configure = |id: &str| {
        engine.dispatch(Command::Configure {
            project_id: None,
            command_id: id.into(),
            workspace: workspace.path().to_string_lossy().into(),
            model: None,
            effort: None,
        })
    };
    assert!(configure("inspect-a").accepted);
    wait_for(|| {
        engine
            .snapshot()
            .setup
            .as_ref()
            .and_then(|s| s.availability.as_ref())
            .is_some_and(|a| a.version == "A")
    })
    .await;
    let session = start(&engine).session_id.unwrap();
    wait_for(|| provider.started.load(Ordering::SeqCst) == 1).await;
    assert!(configure("inspect-b").accepted);
    wait_for(|| {
        engine
            .snapshot()
            .setup
            .as_ref()
            .and_then(|s| s.availability.as_ref())
            .is_some_and(|a| a.version == "B")
    })
    .await;
    provider.release.notify_one();
    settled(&engine, &session).await;
    let setup = engine.snapshot().setup.unwrap();
    assert_eq!(setup.availability.as_ref().unwrap().version, "B");
    assert!(setup.selection.is_some());
    assert_eq!(setup.untested_version, None);
    let before = setup.clone();
    let generation = engine.0.state.lock().unwrap().setup_generation;
    let rejected = engine.dispatch(Command::Configure {
        command_id: "missing-project".into(),
        workspace: workspace.path().to_string_lossy().into(),
        project_id: Some("missing".into()),
        model: None,
        effort: None,
    });
    assert!(!rejected.accepted);
    assert_eq!(
        engine.snapshot().setup.unwrap(),
        before,
        "missing Project must not change the existing draft"
    );
    assert_eq!(engine.0.state.lock().unwrap().setup_generation, generation);
    assert!(
        engine.detail(&session).unwrap().session.turns[0]
            .error
            .as_ref()
            .unwrap()
            .contains("old-unverified")
    );
    engine.shutdown().await;
}
