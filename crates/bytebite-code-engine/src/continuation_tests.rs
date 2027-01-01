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
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, _controls, events| async move {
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
                },
            ),
        )
    }
}
fn start(engine: &Engine) -> CommandReceipt {
    engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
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
        !state.has_runtime(session)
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
async fn a_send_accepted_after_terminal_waits_for_runtime_cleanup() {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(Scripted::default());
    provider.mode.store(1, Ordering::SeqCst);
    let engine = Engine::new(workspace.path().canonicalize().unwrap(), provider.clone());
    let session = start(&engine).session_id.unwrap();
    wait_for(|| engine.detail(&session).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    assert!(send(&engine, "during-cleanup", &session).accepted);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    provider.mode.store(0, Ordering::SeqCst);
    provider.release.notify_one();
    settled(&engine, &session).await;
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    engine.shutdown().await;
}

// The child kills itself with SIGKILL and the parent reads the signal; a Windows
// twin needs its own abrupt self-termination and exit-status check.
#[cfg(unix)]
#[test]
fn loss_after_confirmation_before_store_keeps_session_read_only() {
    use std::{
        os::unix::process::ExitStatusExt, process::Command as ProcessCommand, time::Instant,
    };
    if let Some(root) = std::env::var_os("BYTEBITE_CODE_CONFIRMATION_LOSS_TEST") {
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
        .env("BYTEBITE_CODE_CONFIRMATION_LOSS_TEST", dir.path())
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
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "mode".into(),
            capabilities: Default::default(),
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
            title_unavailable_reason: None,
            version: version.into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_request, _controls, events| async move {
                    self.started.fetch_add(1, Ordering::SeqCst);
                    self.release.notified().await;
                    events
                        .send(ProviderEvent::VersionDetected {
                            version: "old-unverified".into(),
                        })
                        .unwrap();
                    Err("old-unverified requires acknowledgement".into())
                },
            ),
        )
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
            modes: vec![],
            provider_instance: None,
        })
    };
    assert!(configure("inspect-a").accepted);
    wait_for(|| {
        engine
            .snapshot()
            .draft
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
            .draft
            .as_ref()
            .and_then(|s| s.availability.as_ref())
            .is_some_and(|a| a.version == "B")
    })
    .await;
    provider.release.notify_one();
    settled(&engine, &session).await;
    let draft = engine.snapshot().draft.unwrap();
    assert_eq!(draft.availability.as_ref().unwrap().version, "B");
    assert!(draft.selection.is_some());

    let check = engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == "default")
        .unwrap();
    assert_eq!(check.availability.unwrap().version, "B");
    assert!(check.error.is_none());
    let before = draft.clone();
    let generation = engine.0.state.lock().unwrap().draft_generation;
    let rejected = engine.dispatch(Command::Configure {
        command_id: "missing-project".into(),
        workspace: workspace.path().to_string_lossy().into(),
        project_id: Some("missing".into()),
        model: None,
        effort: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(!rejected.accepted);
    assert_eq!(
        engine.snapshot().draft.unwrap(),
        before,
        "missing Project must not change the existing draft"
    );
    assert_eq!(engine.0.state.lock().unwrap().draft_generation, generation);
    assert!(
        engine.detail(&session).unwrap().session.turns[0]
            .error
            .as_ref()
            .unwrap()
            .contains("old-unverified")
    );
    engine.shutdown().await;
}

#[derive(Clone, Default)]
struct GatedPreflight {
    inner: Scripted,
    inspections: Arc<AtomicUsize>,
    entered: Arc<AtomicUsize>,
    gate: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    block: Arc<std::sync::atomic::AtomicBool>,
}

impl GatedPreflight {
    fn release(&self) {
        let (lock, ready) = &*self.gate;
        *lock.lock().unwrap() = true;
        ready.notify_all();
    }
}

#[async_trait]
impl Provider for GatedPreflight {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "mode".into(),
            capabilities: Default::default(),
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
            title_unavailable_reason: None,
            version: version.into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }
    fn prepare_version(&self) -> Result<Option<ProviderVersion>, String> {
        if self.block.load(Ordering::SeqCst) {
            self.entered.fetch_add(1, Ordering::SeqCst);
            let (lock, ready) = &*self.gate;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = ready.wait(released).unwrap();
            }
        }
        Ok(Some(ProviderVersion {
            version: "A".into(),
            compatibility: Default::default(),
        }))
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        events: &tokio::sync::mpsc::UnboundedSender<
            bytebite_code_provider::protocol::ProviderEvent,
        >,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        self.inner.open_runtime(launch, events).await
    }
}

async fn preflight_fixture() -> (tempfile::TempDir, Arc<GatedPreflight>, Engine, String) {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(GatedPreflight::default());
    let engine = Engine::new(workspace.path().into(), provider.clone());
    assert!(
        engine
            .dispatch(Command::Configure {
                command_id: "configure-a".into(),
                project_id: None,
                workspace: workspace.path().to_string_lossy().into(),
                model: None,
                effort: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    wait_for(|| {
        engine
            .snapshot()
            .draft
            .as_ref()
            .and_then(|s| s.availability.as_ref())
            .is_some_and(|a| a.version == "A")
    })
    .await;
    let session = start(&engine).session_id.unwrap();
    settled(&engine, &session).await;
    provider.block.store(true, Ordering::SeqCst);
    (workspace, provider, engine, session)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blocked_preflight_allows_state_access_and_deduplicates_sends() {
    let (_workspace, provider, engine, session) = preflight_fixture().await;
    let first_engine = engine.clone();
    let first_session = session.clone();
    let first = tokio::task::spawn_blocking(move || send(&first_engine, "same", &first_session));
    wait_for(|| provider.entered.load(Ordering::SeqCst) == 1).await;
    let second_engine = engine.clone();
    let second_session = session.clone();
    let second = tokio::task::spawn_blocking(move || send(&second_engine, "same", &second_session));
    // Release even on timeout so a regression cannot strand blocking workers.
    let progress = timeout(Duration::from_secs(2), async {
        wait_for(|| provider.entered.load(Ordering::SeqCst) == 2).await;
        let snapshot_engine = engine.clone();
        tokio::task::spawn_blocking(move || snapshot_engine.snapshot())
            .await
            .unwrap()
    })
    .await;
    provider.release();
    assert!(
        progress.is_ok(),
        "preflight blocked other sends or snapshot on the state lock"
    );
    let first = first.await.unwrap();
    let second = second.await.unwrap();
    assert!(first.accepted);
    assert_eq!(first, second);
    settled(&engine, &session).await;
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 2);
    assert_eq!(provider.inner.calls.load(Ordering::SeqCst), 2);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changed_setup_during_preflight_refuses_stale_send() {
    let (workspace, provider, engine, session) = preflight_fixture().await;
    let send_engine = engine.clone();
    let send_session = session.clone();
    let pending = tokio::task::spawn_blocking(move || send(&send_engine, "pending", &send_session));
    wait_for(|| provider.entered.load(Ordering::SeqCst) == 1).await;
    let configure_engine = engine.clone();
    let path = workspace.path().to_string_lossy().into_owned();
    let configure = tokio::task::spawn_blocking(move || {
        configure_engine.dispatch(Command::Configure {
            command_id: "configure-b".into(),
            project_id: None,
            workspace: path,
            model: None,
            effort: None,
            modes: vec![],
            provider_instance: None,
        })
    });
    let result = timeout(Duration::from_secs(2), configure).await;
    if result.is_err() {
        provider.release();
    }
    assert!(result.unwrap().unwrap().accepted);
    wait_for(|| {
        engine
            .snapshot()
            .draft
            .as_ref()
            .and_then(|s| s.availability.as_ref())
            .is_some_and(|a| a.version == "B")
    })
    .await;
    let before = engine.snapshot().draft.unwrap();
    provider.release();
    let receipt = pending.await.unwrap();
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("setup changed"));
    assert_eq!(engine.snapshot().draft.unwrap(), before);
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(provider.inner.calls.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}

#[derive(Clone, Default)]
struct ModesProvider {
    setup_required: bool,
    seen: Arc<Mutex<Vec<Option<WorkModes>>>>,
}
#[async_trait]
impl Provider for ModesProvider {
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Provider".into(),
            requires_setup: self.setup_required,
            runtime_mode: "safe".into(),
            capabilities: Default::default(),
        }
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "test".into(),
            title_unavailable_reason: None,
            version: "test".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            default_modes: WorkModes {
                runtime_mode: "safe".into(),
                interaction_mode: InteractionMode::Default,
            },
            runtime_modes: ["safe", "full", "full-access"]
                .into_iter()
                .map(|id| WorkModeInfo {
                    id: id.into(),
                    label: id.into(),
                    description: id.into(),
                    warning: false,
                    level: match id {
                        "safe" => bytebite_code_contracts::PermissionLevel::ApprovalRequired,
                        "full" => bytebite_code_contracts::PermissionLevel::Auto,
                        _ => bytebite_code_contracts::PermissionLevel::FullAccess,
                    },
                })
                .collect(),
            supports_plan: true,
            plan_runtime_label: None,
        })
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
                    self.seen.lock().unwrap().push(request.work_modes);
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "conversation".into(),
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
#[tokio::test]
async fn work_modes_are_captured_and_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(ModesProvider::default());
    let engine = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    let session = start(&engine).session_id.unwrap();
    settled(&engine, &session).await;
    let plan = WorkModes {
        runtime_mode: "full".into(),
        interaction_mode: InteractionMode::Plan,
    };
    assert!(
        engine
            .dispatch(Command::ConfigureWorkModes {
                command_id: "mode".into(),
                session_id: Some(session.clone()),
                expected_provider_instance: "default".into(),
                expected_draft_revision: None,
                modes: plan.clone()
            })
            .accepted
    );
    assert!(
        !engine
            .dispatch(Command::ConfigureWorkModes {
                command_id: "invalid".into(),
                session_id: Some(session.clone()),
                expected_provider_instance: "default".into(),
                expected_draft_revision: None,
                modes: WorkModes {
                    runtime_mode: "invalid".into(),
                    interaction_mode: InteractionMode::Default
                }
            })
            .accepted
    );
    assert!(send(&engine, "next", &session).accepted);
    settled(&engine, &session).await;
    assert!(
        engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone()
            })
            .accepted
    );
    let selection = engine
        .detail(&session)
        .unwrap()
        .session
        .turns
        .last()
        .unwrap()
        .model_selection
        .clone();
    assert!(
        engine
            .dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queue".into(),
                session_id: session.clone(),
                text: "queued".into(),
                model_selection: selection
            })
            .accepted
    );
    let safe = WorkModes {
        runtime_mode: "safe".into(),
        interaction_mode: InteractionMode::Default,
    };
    assert!(
        engine
            .dispatch(Command::ConfigureWorkModes {
                command_id: "safe".into(),
                session_id: Some(session.clone()),
                expected_provider_instance: "default".into(),
                expected_draft_revision: None,
                modes: safe.clone()
            })
            .accepted
    );
    engine.shutdown().await;
    drop(engine);
    let restored = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    assert_eq!(
        restored
            .detail(&session)
            .unwrap()
            .session
            .turns
            .last()
            .unwrap()
            .work_modes,
        Some(plan.clone())
    );
    assert!(
        restored
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone()
            })
            .accepted
    );
    wait_for(|| provider.seen.lock().unwrap().len() == 3).await;
    settled(&restored, &session).await;
    assert_eq!(
        provider.seen.lock().unwrap().last().unwrap(),
        &Some(plan.clone())
    );
    assert!(send(&restored, "after-restart", &session).accepted);
    settled(&restored, &session).await;
    assert_eq!(provider.seen.lock().unwrap().last().unwrap(), &Some(safe));
    restored.shutdown().await;
}

#[tokio::test]
async fn draft_modes_reach_first_provider_turn() {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(ModesProvider {
        setup_required: true,
        ..Default::default()
    });
    let engine = Engine::new(workspace.path().into(), provider.clone());
    assert!(
        engine
            .dispatch(Command::Configure {
                command_id: "setup".into(),
                workspace: workspace.path().to_string_lossy().into(),
                project_id: None,
                model: None,
                effort: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    wait_for(|| {
        engine
            .snapshot()
            .draft
            .as_ref()
            .is_some_and(|s| s.selection.is_some())
    })
    .await;
    let modes = WorkModes {
        runtime_mode: "full".into(),
        interaction_mode: InteractionMode::Plan,
    };
    assert!(
        engine
            .dispatch(Command::ConfigureWorkModes {
                command_id: "draft".into(),
                session_id: None,
                expected_provider_instance: "default".into(),
                expected_draft_revision: Some(engine.snapshot().draft.unwrap().work_mode_revision),
                modes: modes.clone()
            })
            .accepted
    );
    assert_eq!(engine.snapshot().draft.unwrap().runtime_mode, "full · Plan");
    let receipt = start(&engine);
    assert!(receipt.accepted, "{:?}", receipt.error);
    settled(&engine, &receipt.session_id.unwrap()).await;
    assert_eq!(provider.seen.lock().unwrap().as_slice(), &[Some(modes)]);
    engine.shutdown().await;
}

#[tokio::test]
async fn legacy_queued_modes_use_original_default_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(ModesProvider::default());
    let engine = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    let session = start(&engine).session_id.unwrap();
    settled(&engine, &session).await;
    assert!(
        engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone()
            })
            .accepted
    );
    let selection = engine
        .detail(&session)
        .unwrap()
        .session
        .turns
        .last()
        .unwrap()
        .model_selection
        .clone();
    assert!(
        engine
            .dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queue".into(),
                session_id: session.clone(),
                text: "legacy".into(),
                model_selection: selection
            })
            .accepted
    );
    // Recreate a pre-modes persisted entry and a later Full access selection.
    {
        let mut state = engine.0.state.lock().unwrap();
        let mut summary = state.sessions[&session].summary.clone();
        summary.queue.entries[0].work_modes = None;
        summary.next_work_modes = Some(WorkModes {
            runtime_mode: "full".into(),
            interaction_mode: InteractionMode::Plan,
        });
        engine.transition(
            &mut state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            true,
        );
    }
    engine.shutdown().await;
    drop(engine);
    let restored = Engine::open(workspace.path().into(), provider.clone(), dir.path().into());
    assert!(
        restored
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone()
            })
            .accepted
    );
    wait_for(|| provider.seen.lock().unwrap().len() == 2).await;
    settled(&restored, &session).await;
    assert_eq!(
        provider.seen.lock().unwrap()[1],
        Some(WorkModes {
            runtime_mode: "safe".into(),
            interaction_mode: InteractionMode::Default
        })
    );
    restored.shutdown().await;
}

#[tokio::test]
async fn unsupported_persisted_modes_are_refused_before_provider_execution() {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(ModesProvider::default());
    let engine = Engine::new(workspace.path().into(), provider.clone());
    let session = start(&engine).session_id.unwrap();
    settled(&engine, &session).await;
    {
        let mut state = engine.0.state.lock().unwrap();
        let mut summary = state.sessions[&session].summary.clone();
        summary.next_work_modes = Some(WorkModes {
            runtime_mode: "removed".into(),
            interaction_mode: InteractionMode::Default,
        });
        engine.transition(
            &mut state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            true,
        );
    }
    assert!(!send(&engine, "refused", &session).accepted);
    assert_eq!(provider.seen.lock().unwrap().len(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn unsupported_queued_modes_pause_before_provider_execution() {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(ModesProvider::default());
    let engine = Engine::new(workspace.path().into(), provider.clone());
    let session = start(&engine).session_id.unwrap();
    settled(&engine, &session).await;
    assert!(
        engine
            .dispatch(Command::PauseQueue {
                command_id: "pause-invalid".into(),
                session_id: session.clone()
            })
            .accepted
    );
    let selection = engine
        .detail(&session)
        .unwrap()
        .session
        .turns
        .last()
        .unwrap()
        .model_selection
        .clone();
    assert!(
        engine
            .dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queued-invalid".into(),
                session_id: session.clone(),
                text: "queued".into(),
                model_selection: selection
            })
            .accepted
    );
    {
        let mut state = engine.0.state.lock().unwrap();
        let mut summary = state.sessions[&session].summary.clone();
        summary.queue.entries[0].work_modes = Some(WorkModes {
            runtime_mode: "removed".into(),
            interaction_mode: InteractionMode::Default,
        });
        engine.transition(
            &mut state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            true,
        );
    }
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume-invalid".into(),
                session_id: session.clone()
            })
            .accepted
    );
    wait_for(|| {
        engine
            .snapshot()
            .sessions
            .iter()
            .find(|s| s.id == session)
            .unwrap()
            .queue
            .pause_reason
            .as_deref()
            == Some("The queued work mode is no longer supported")
    })
    .await;
    assert_eq!(provider.seen.lock().unwrap().len(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn delayed_draft_modes_cannot_cross_provider_or_aba_revision() {
    let workspace = tempfile::tempdir().unwrap();
    let provider = Arc::new(ModesProvider {
        setup_required: true,
        ..Default::default()
    });
    let mut registry = ProviderRegistry::new("claude", provider.clone()).unwrap();
    registry.register("codex", provider).unwrap();
    let engine = Engine::new_with_registry(workspace.path().into(), registry);
    let initial = engine.snapshot().draft.unwrap();
    let stale = |command_id: &str| Command::ConfigureWorkModes {
        command_id: command_id.into(),
        session_id: None,
        expected_provider_instance: "claude".into(),
        expected_draft_revision: Some(initial.work_mode_revision.clone()),
        modes: WorkModes {
            runtime_mode: "full-access".into(),
            interaction_mode: InteractionMode::Default,
        },
    };
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "codex".into(),
                provider_instance: "codex".into()
            })
            .accepted
    );
    assert!(!engine.dispatch(stale("stale-other-provider")).accepted);
    assert_eq!(
        engine
            .snapshot()
            .draft
            .as_ref()
            .unwrap()
            .work_modes
            .as_ref()
            .unwrap()
            .runtime_mode,
        "safe"
    );
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "claude".into(),
                provider_instance: "claude".into()
            })
            .accepted
    );
    assert!(!engine.dispatch(stale("stale-aba")).accepted);
    let current = engine.snapshot().draft.unwrap();
    assert_ne!(current.work_mode_revision, initial.work_mode_revision);
    assert!(
        engine
            .dispatch(Command::ConfigureWorkModes {
                command_id: "current".into(),
                session_id: None,
                expected_provider_instance: "claude".into(),
                expected_draft_revision: Some(current.work_mode_revision.clone()),
                modes: WorkModes {
                    runtime_mode: "full-access".into(),
                    interaction_mode: InteractionMode::Default
                }
            })
            .accepted
    );
    assert!(
        !engine
            .dispatch(Command::ConfigureWorkModes {
                command_id: "repeat-old-revision".into(),
                session_id: None,
                expected_provider_instance: "claude".into(),
                expected_draft_revision: Some(current.work_mode_revision),
                modes: WorkModes {
                    runtime_mode: "safe".into(),
                    interaction_mode: InteractionMode::Default
                }
            })
            .accepted
    );
    engine.shutdown().await;
}
