use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, ModelInfo, ProviderAvailability, ProviderCapabilities, ProviderCheck,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, RuntimeRegistry, protocol::ProviderEvent,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use tokio::{
    sync::Notify,
    time::{Duration, sleep, timeout},
};

#[derive(Default)]
struct Gate {
    calls: AtomicUsize,
    entered: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
}

#[derive(Clone)]
struct Peer {
    name: &'static str,
    gate: Option<Arc<Gate>>,
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: self.name.into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }
    async fn inspect(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let model = if let Some(gate) = &self.gate {
            if gate.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                gate.entered.store(true, Ordering::SeqCst);
                let mut released = gate.released.lock().unwrap();
                while !*released {
                    released = gate.resume.wait(released).unwrap();
                }
                "old"
            } else {
                "new"
            }
        } else {
            "beta"
        };
        Ok(ProviderAvailability {
            executable: self.name.into(),
            title_unavailable_reason: None,
            version: model.into(),
            compatibility: Default::default(),
            models: vec![
                ModelInfo {
                    id: model.into(),
                    label: model.into(),
                    efforts: vec!["medium".into()],
                    default_effort: "medium".into(),
                    is_default: true,
                    modes: vec![],
                    source: None,
                },
                ModelInfo {
                    id: "project-model".into(),
                    label: "Project model".into(),
                    efforts: vec!["medium".into(), "high".into()],
                    default_effort: "medium".into(),
                    is_default: false,
                    modes: vec![],
                    source: None,
                },
            ],
        })
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("checks do not start work")
    }
}

async fn wait(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

/// Waits until a cancelled check that is still inside the provider has fully ended. A check job
/// holds its provider until the job finishes, after it has decided whether to publish its result,
/// so the provider's reference count falling below `held` orders this wait after that decision.
async fn wait_for_check_to_end<P: ?Sized>(provider: &Arc<P>, held: usize) {
    wait(|| Arc::strong_count(provider) < held).await;
}

fn model(engine: &Engine, id: &str) -> Option<String> {
    engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == id)
        .and_then(|check| check.availability)
        .map(|availability| availability.models[0].id.clone())
}

fn check(engine: &Engine, id: &str) -> ProviderCheck {
    engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == id)
        .unwrap()
}

fn older_version() -> bytebite_code_contracts::ProviderCompatibility {
    bytebite_code_contracts::ProviderCompatibility::Unsupported {
        message: "Install the supported release".into(),
    }
}

#[derive(Default)]
struct CompatibilityGate {
    calls: AtomicUsize,
    entered: AtomicBool,
    returned: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
    old_preflight: AtomicBool,
    preflight_entered: AtomicBool,
    preflight_release: Notify,
}

struct CompatibilityPeer(Arc<CompatibilityGate>);

#[async_trait]
impl Provider for CompatibilityPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self(self.0.clone()))
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "compatibility".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<bytebite_code_provider::ProviderVersion>, String> {
        if self.0.old_preflight.swap(false, Ordering::SeqCst) {
            self.0.preflight_entered.store(true, Ordering::SeqCst);
            self.0.preflight_release.notified().await;
            return Ok(Some(bytebite_code_provider::ProviderVersion {
                version: "A".into(),
                compatibility: older_version(),
            }));
        }
        Ok(None)
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let (version, tested) = match self.0.calls.fetch_add(1, Ordering::SeqCst) {
            0 => ("A", false),
            1 => ("B", true),
            2 => ("C", false),
            3 => {
                self.0.entered.store(true, Ordering::SeqCst);
                let mut released = self.0.released.lock().unwrap();
                while !*released {
                    released = self.0.resume.wait(released).unwrap();
                }
                self.0.returned.store(true, Ordering::SeqCst);
                ("D", false)
            }
            _ => ("E", false),
        };
        Ok(ProviderAvailability {
            executable: "compatibility".into(),
            title_unavailable_reason: None,
            version: version.into(),
            compatibility: if tested {
                Default::default()
            } else {
                older_version()
            },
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
                move |_, _, events| async move {
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "thread".into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::Terminal {
                            outcome: bytebite_code_provider::protocol::Outcome::Completed,
                        })
                        .unwrap();
                    Ok(())
                },
            ),
        )
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn invalid_workspace_remains_invalid_during_successful_provider_checks() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(CompatibilityGate::default());
    let peer = Arc::new(CompatibilityPeer(gate.clone()));
    let engine = Engine::new(workspace.path().into(), peer.clone());
    let recheck = |command: &str| {
        engine.dispatch(Command::RecheckProvider {
            command_id: command.into(),
            provider_instance: "default".into(),
        })
    };
    engine.start_provider_checks();
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "A")
    })
    .await;
    let invalid_workspace = workspace
        .path()
        .join("missing")
        .to_string_lossy()
        .into_owned();
    let invalid = engine.dispatch(Command::Configure {
        command_id: "invalid-workspace".into(),
        workspace: invalid_workspace.clone(),
        project_id: None,
        model: None,
        effort: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(!invalid.accepted);
    let invalid_setup = || {
        let draft = engine.snapshot().draft.unwrap();
        assert_eq!(draft.workspace, invalid_workspace);
        assert_eq!(draft.error.as_deref(), invalid.error.as_deref());
        assert!(!draft.checking);
        assert!(draft.availability.is_none());
        assert!(draft.selection.is_none());
        draft
    };
    invalid_setup();

    assert!(recheck("check-b").accepted);
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "B")
    })
    .await;
    invalid_setup();

    assert!(recheck("check-c").accepted);
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "C")
    })
    .await;
    invalid_setup();
    assert!(
        !engine
            .dispatch(Command::StartSession {
                command_id: "invalid-start".into(),
                text: "start".into(),
                expected_draft_revision: None,
            })
            .accepted
    );
    assert!(engine.subscribe().snapshot.sessions.is_empty());

    assert!(recheck("check-d").accepted);
    wait(|| gate.entered.load(Ordering::SeqCst)).await;
    assert!(recheck("check-e").accepted);
    let newer = timeout(Duration::from_secs(5), async {
        while !check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "E")
        {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    newer.expect("newer check did not finish");
    let held = Arc::strong_count(&peer);
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    wait(|| gate.returned.load(Ordering::SeqCst)).await;
    wait_for_check_to_end(&peer, held).await;
    assert_eq!(check(&engine, "default").availability.unwrap().version, "E");
    invalid_setup();
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn delayed_preflight_cannot_replace_a_newer_check() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(CompatibilityGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(CompatibilityPeer(gate.clone())),
    );
    engine.start_provider_checks();
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "A")
    })
    .await;
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{first:?}");
    let session = first.session_id.unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;
    assert!(
        !engine
            .dispatch(Command::Configure {
                command_id: "invalid-workspace".into(),
                workspace: workspace
                    .path()
                    .join("missing")
                    .to_string_lossy()
                    .into_owned(),
                project_id: None,
                model: None,
                effort: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    gate.old_preflight.store(true, Ordering::SeqCst);
    let pending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = session.clone();
        move || {
            for attempt in 0..1000 {
                let receipt = engine.dispatch(Command::SendMessage {
                    command_id: format!("followup-{attempt}"),
                    session_id: session.clone(),
                    text: "next".into(),
                });
                if receipt.accepted
                    || receipt.error.as_deref()
                        != Some("This session is still working or cleaning up")
                {
                    return receipt;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("follow-up remained in cleanup");
        }
    });
    wait(|| gate.preflight_entered.load(Ordering::SeqCst)).await;
    let retry = engine.dispatch(Command::RecheckProvider {
        command_id: "check-b".into(),
        provider_instance: "default".into(),
    });
    let newer = timeout(Duration::from_secs(5), async {
        while !check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "B")
        {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    gate.preflight_release.notify_one();
    let followup = timeout(Duration::from_secs(5), pending)
        .await
        .unwrap()
        .unwrap();
    assert!(retry.accepted);
    newer.expect("newer check did not finish");
    assert!(followup.accepted, "{followup:?}");
    let draft = engine.snapshot().draft.unwrap();
    assert!(draft.availability.is_none());
    assert!(draft.selection.is_none());
    assert_eq!(check(&engine, "default").availability.unwrap().version, "B");
    engine.shutdown().await;
}

#[derive(Clone, Default)]
struct RefreshPeer {
    calls: Arc<AtomicUsize>,
    entered: Arc<AtomicBool>,
    release: Arc<Notify>,
}

#[async_trait]
impl Provider for RefreshPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "refresh".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                approvals: true,
                ..Default::default()
            },
        }
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let (version, model) = match self.calls.fetch_add(1, Ordering::SeqCst) {
            0 => ("v1", Some("old-model")),
            1 => {
                self.entered.store(true, Ordering::SeqCst);
                self.release.notified().await;
                return Err("refresh failed".into());
            }
            2 => ("v2", Some("new-model")),
            _ => ("v3", None),
        };
        Ok(ProviderAvailability {
            executable: "refresh".into(),
            title_unavailable_reason: None,
            version: version.into(),
            compatibility: Default::default(),
            models: model
                .into_iter()
                .map(|model| ModelInfo {
                    id: model.into(),
                    label: model.into(),
                    efforts: vec!["medium".into()],
                    default_effort: "medium".into(),
                    is_default: true,
                    modes: vec![],
                    source: None,
                })
                .collect(),
        })
    }

    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("a stale catalog must not start work")
    }
}

fn refresh_registry(peer: RefreshPeer) -> ProviderRegistry {
    let mut providers = ProviderRegistry::new("alpha", Arc::new(peer)).unwrap();
    providers
        .register(
            "beta",
            Arc::new(Peer {
                name: "beta",
                gate: None,
            }),
        )
        .unwrap();
    providers
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn last_successful_catalog_is_display_only_and_scoped_to_the_current_run() {
    let root = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let peer = RefreshPeer::default();
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        refresh_registry(peer.clone()),
        root.path().into(),
    );
    let alpha = check(&engine, "alpha");
    assert_eq!(
        alpha.capabilities,
        ProviderCapabilities {
            continuation: true,
            approvals: true,
            ..Default::default()
        }
    );
    assert_eq!(
        check(&engine, "beta").capabilities,
        ProviderCapabilities::default()
    );
    assert!(alpha.availability.is_none());
    assert!(alpha.last_successful_catalog.is_none());
    engine.start_provider_checks();
    wait(|| {
        model(&engine, "alpha").as_deref() == Some("old-model")
            && model(&engine, "beta").as_deref() == Some("beta")
    })
    .await;
    let original = check(&engine, "alpha").last_successful_catalog.unwrap();
    assert_eq!(original.version, "v1");
    assert_eq!(original.models[0].id, "old-model");
    let beta_before = check(&engine, "beta");

    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "refresh-failure".into(),
                provider_instance: "alpha".into(),
            })
            .accepted
    );
    wait(|| peer.entered.load(Ordering::SeqCst)).await;
    let checking = check(&engine, "alpha");
    assert!(checking.checking);
    assert!(checking.availability.is_none());
    assert_eq!(checking.last_successful_catalog.as_ref(), Some(&original));
    assert!(
        !engine
            .dispatch(Command::StartSession {
                command_id: "while-checking".into(),
                text: "start".into(),
                expected_draft_revision: None,
            })
            .accepted
    );
    assert!(engine.snapshot().draft.unwrap().selection.is_none());

    peer.release.notify_one();
    wait(|| check(&engine, "alpha").error.is_some()).await;
    let failed = check(&engine, "alpha");
    assert!(!failed.checking);
    assert!(failed.availability.is_none());
    assert_eq!(failed.error.as_deref(), Some("refresh failed"));
    assert_eq!(failed.last_successful_catalog.as_ref(), Some(&original));
    assert_eq!(check(&engine, "beta"), beta_before);
    assert!(
        !engine
            .dispatch(Command::StartSession {
                command_id: "after-failure".into(),
                text: "start".into(),
                expected_draft_revision: None,
            })
            .accepted
    );
    assert!(engine.snapshot().draft.unwrap().selection.is_none());

    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "refresh-success".into(),
                provider_instance: "alpha".into(),
            })
            .accepted
    );
    wait(|| model(&engine, "alpha").as_deref() == Some("new-model")).await;
    let refreshed = check(&engine, "alpha");
    let catalog = refreshed.last_successful_catalog.unwrap();
    assert_eq!(catalog.version, "v2");
    assert_eq!(catalog.models[0].id, "new-model");
    assert_eq!(refreshed.availability.unwrap().version, "v2");
    assert!(engine.snapshot().draft.unwrap().selection.is_none());
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "refresh-empty".into(),
                provider_instance: "alpha".into(),
            })
            .accepted
    );
    wait(|| {
        check(&engine, "alpha")
            .availability
            .is_some_and(|availability| availability.version == "v3")
    })
    .await;
    let empty_catalog = check(&engine, "alpha").last_successful_catalog.unwrap();
    assert_eq!(empty_catalog.version, "v3");
    assert!(empty_catalog.models.is_empty());
    let invalid_target = engine.dispatch(Command::Configure {
        command_id: "invalid-target".into(),
        workspace: root.path().join("missing").to_string_lossy().into_owned(),
        project_id: None,
        model: None,
        effort: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(!invalid_target.accepted);
    let invalidated = check(&engine, "alpha");
    assert!(invalidated.availability.is_none());
    assert_eq!(invalidated.last_successful_catalog, Some(empty_catalog));
    engine.shutdown().await;
    drop(engine);

    let fresh = Engine::open_with_registry(
        workspace.path().into(),
        refresh_registry(peer),
        root.path().into(),
    );
    for check in fresh.subscribe().snapshot.provider_checks {
        assert!(check.last_successful_catalog.is_none());
        assert!(check.availability.is_none());
    }
    fresh.shutdown().await;
}

fn draft(gate: Arc<Gate>, workspace: PathBuf) -> (Engine, Arc<Peer>) {
    let alpha = Arc::new(Peer {
        name: "alpha",
        gate: Some(gate),
    });
    let mut providers = ProviderRegistry::new("alpha", alpha.clone()).unwrap();
    providers
        .register(
            "beta",
            Arc::new(Peer {
                name: "beta",
                gate: None,
            }),
        )
        .unwrap();
    (Engine::new_with_registry(workspace, providers), alpha)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn late_noncooperative_check_cannot_replace_newer_or_other_instance_result() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (engine, alpha) = draft(gate.clone(), workspace.path().into());
    engine.start_provider_checks();
    wait(|| {
        gate.entered.load(Ordering::SeqCst) && model(&engine, "beta").as_deref() == Some("beta")
    })
    .await;
    let retry = engine.dispatch(Command::RecheckProvider {
        command_id: "settings-changed".into(),
        provider_instance: "alpha".into(),
    });
    wait(|| model(&engine, "alpha").as_deref() == Some("new")).await;
    let beta_before = model(&engine, "beta");
    let held = Arc::strong_count(&alpha);
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    wait_for_check_to_end(&alpha, held).await;
    assert!(retry.accepted);
    assert_eq!(model(&engine, "alpha").as_deref(), Some("new"));
    assert_eq!(model(&engine, "beta"), beta_before);
    assert_eq!(
        check(&engine, "alpha")
            .last_successful_catalog
            .unwrap()
            .version,
        "new"
    );
    assert_eq!(
        check(&engine, "beta")
            .last_successful_catalog
            .unwrap()
            .version,
        "beta"
    );
    assert_eq!(
        engine.snapshot().draft.unwrap().selection.unwrap().model,
        "new"
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn shutdown_waits_for_cancelled_checks_to_finish_releasing_resources() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (engine, _alpha) = draft(gate.clone(), workspace.path().into());
    engine.start_provider_checks();
    wait(|| gate.entered.load(Ordering::SeqCst)).await;
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "recheck".into(),
                provider_instance: "alpha".into()
            })
            .accepted
    );
    wait(|| model(&engine, "alpha").as_deref() == Some("new")).await;
    // The verdict is read inside the shutdown task when it returns, so a busy machine cannot fail
    // a correct engine. No signal marks shutdown parked on the cancelled check, so a wrong early
    // return gets 100 ms to happen.
    let shutdown = tokio::spawn({
        let engine = engine.clone();
        let gate = gate.clone();
        async move {
            engine.shutdown().await;
            !*gate.released.lock().unwrap()
        }
    });
    sleep(Duration::from_millis(100)).await;
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    let returned_early = timeout(Duration::from_secs(5), shutdown)
        .await
        .expect("shutdown did not finish after release")
        .unwrap();
    assert!(
        !returned_early,
        "shutdown detached a cancelled passive check"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn composer_provider_and_workspace_changes_reuse_cached_checks_without_reinspecting() {
    #[derive(Clone)]
    struct CountingPeer {
        name: &'static str,
        calls: Arc<AtomicUsize>,
    }
    #[async_trait]
    impl Provider for CountingPeer {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(self.clone())
        }
        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                name: self.name.into(),
                requires_setup: true,
                runtime_mode: "test".into(),
                capabilities: ProviderCapabilities::default(),
            }
        }
        async fn inspect(
            &self,
            _: PathBuf,
            _: Option<Arc<dyn RuntimeRegistry>>,
        ) -> Result<ProviderAvailability, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(ProviderAvailability {
                executable: self.name.into(),
                title_unavailable_reason: None,
                version: "1.0.0".into(),
                compatibility: Default::default(),
                models: vec![ModelInfo {
                    id: format!("{}-model", self.name),
                    label: format!("{} Model", self.name),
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
            _: bytebite_code_provider::RuntimeLaunch,
            _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
        ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
            unreachable!("checks do not start work")
        }
    }

    let workspace_a = tempfile::tempdir().unwrap();
    let workspace_b = tempfile::tempdir().unwrap();
    let alpha_calls = Arc::new(AtomicUsize::new(0));
    let beta_calls = Arc::new(AtomicUsize::new(0));
    let mut providers = ProviderRegistry::new(
        "alpha",
        Arc::new(CountingPeer {
            name: "alpha",
            calls: alpha_calls.clone(),
        }),
    )
    .unwrap();
    providers
        .register(
            "beta",
            Arc::new(CountingPeer {
                name: "beta",
                calls: beta_calls.clone(),
            }),
        )
        .unwrap();
    let engine = Engine::new_with_registry(workspace_a.path().into(), providers);
    engine.start_provider_checks();
    wait(|| {
        model(&engine, "alpha").as_deref() == Some("alpha-model")
            && model(&engine, "beta").as_deref() == Some("beta-model")
    })
    .await;
    assert_eq!(alpha_calls.load(Ordering::SeqCst), 1);
    assert_eq!(beta_calls.load(Ordering::SeqCst), 1);

    // Switching provider reuses the cached check without spawning another inspect.
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "to-beta".into(),
                provider_instance: "beta".into(),
            })
            .accepted
    );
    let draft = engine.snapshot().draft.unwrap();
    assert!(!draft.checking);
    assert_eq!(draft.selection.unwrap().model, "beta-model");

    // Switching workspace/project also reuses the cached check immediately.
    assert!(
        engine
            .dispatch(Command::Configure {
                command_id: "to-workspace-b".into(),
                workspace: workspace_b.path().to_string_lossy().into_owned(),
                project_id: None,
                model: None,
                effort: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    let draft = engine.snapshot().draft.unwrap();
    assert!(!draft.checking);
    assert_eq!(draft.selection.unwrap().model, "beta-model");

    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "back-to-alpha".into(),
                provider_instance: "alpha".into(),
            })
            .accepted
    );
    let draft = engine.snapshot().draft.unwrap();
    assert!(!draft.checking);
    assert_eq!(draft.selection.unwrap().model, "alpha-model");

    assert_eq!(alpha_calls.load(Ordering::SeqCst), 1);
    assert_eq!(beta_calls.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}

#[derive(Default)]
struct RecoveryGate {
    entered: AtomicBool,
    checks: AtomicUsize,
    released: Mutex<bool>,
    resume: Condvar,
}
struct RecoveringPeer(Arc<RecoveryGate>);

#[async_trait]
impl Provider for RecoveringPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self(self.0.clone()))
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "recovery".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }
    fn reap_runtime(&self, _: &str) -> Result<(), String> {
        self.0.entered.store(true, Ordering::SeqCst);
        let mut released = self.0.released.lock().unwrap();
        while !*released {
            released = self.0.resume.wait(released).unwrap();
        }
        Ok(())
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        self.0.checks.fetch_add(1, Ordering::SeqCst);
        Ok(ProviderAvailability {
            executable: "recovery".into(),
            title_unavailable_reason: None,
            version: "v1".into(),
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
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn startup_defers_checks_until_owned_runtime_recovery_finishes() {
    let root = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(RecoveryGate::default());
    let provider = Arc::new(RecoveringPeer(gate.clone()));
    let engine = Engine::open(
        workspace.path().into(),
        provider.clone(),
        root.path().into(),
    );
    engine.shutdown().await;
    drop(engine);
    let db = rusqlite::Connection::open(root.path().join("history.sqlite3")).unwrap();
    db.execute("INSERT INTO owned_runtimes (id,token,provider_instance) VALUES ('owned','token','default')", []).unwrap();
    drop(db);
    let engine = Engine::open(workspace.path().into(), provider, root.path().into());
    wait(|| gate.entered.load(Ordering::SeqCst)).await;
    engine.start_provider_checks();
    // Starting a check marks it checking before `start_provider_checks` returns, so a check
    // started during recovery would already show here.
    let deferred = check(&engine, "default");
    let before_release = gate.checks.load(Ordering::SeqCst);
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    assert!(!deferred.checking, "{deferred:?}");
    assert_eq!(before_release, 0);
    wait(|| model(&engine, "default").as_deref() == Some("model")).await;
    assert_eq!(gate.checks.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}

#[derive(Default)]
struct VersionRaceGate {
    checks: AtomicUsize,
    entered: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
}
struct VersionRacePeer(Arc<VersionRaceGate>);

#[async_trait]
impl Provider for VersionRacePeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self(self.0.clone()))
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "race".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                ..Default::default()
            },
        }
    }
    fn prepare_version(&self) -> Result<Option<bytebite_code_provider::ProviderVersion>, String> {
        Ok(Some(bytebite_code_provider::ProviderVersion {
            version: if self.0.checks.load(Ordering::SeqCst) > 1 {
                "new"
            } else {
                "old"
            }
            .into(),
            compatibility: Default::default(),
        }))
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let refreshing = self.0.checks.fetch_add(1, Ordering::SeqCst) > 0;
        if refreshing {
            self.0.entered.store(true, Ordering::SeqCst);
            let mut released = self.0.released.lock().unwrap();
            while !*released {
                released = self.0.resume.wait(released).unwrap();
            }
        }
        Ok(ProviderAvailability {
            executable: "race".into(),
            title_unavailable_reason: None,
            version: "old".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: if refreshing { "late-model" } else { "model" }.into(),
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
                move |_, _, events| async move {
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "thread".into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::VersionDetected {
                            version: if self.0.checks.load(Ordering::SeqCst) > 1 {
                                "new"
                            } else {
                                "old"
                            }
                            .into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::Terminal {
                            outcome: bytebite_code_provider::protocol::Outcome::Completed,
                        })
                        .unwrap();
                    Ok(())
                },
            ),
        )
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn late_check_cannot_replace_a_version_observed_by_a_concurrent_turn() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(VersionRaceGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(VersionRacePeer(gate.clone())),
    );
    engine.start_provider_checks();
    wait(|| model(&engine, "default").as_deref() == Some("model")).await;
    let original_catalog = check(&engine, "default").last_successful_catalog.unwrap();
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted);
    let session = first.session_id.unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "recheck".into(),
                provider_instance: "default".into()
            })
            .accepted
    );
    wait(|| gate.entered.load(Ordering::SeqCst)).await;
    assert_eq!(
        check(&engine, "default").last_successful_catalog.as_ref(),
        Some(&original_catalog)
    );
    let mut attempt = 0;
    let sent = timeout(Duration::from_secs(5), async {
        loop {
            attempt += 1;
            if engine
                .dispatch(Command::SendMessage {
                    command_id: format!("next-{attempt}"),
                    session_id: session.clone(),
                    text: "next".into(),
                })
                .accepted
            {
                break;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    if sent.is_err() {
        *gate.released.lock().unwrap() = true;
        gate.resume.notify_one();
    }
    sent.expect("continuation could not start during check");
    wait(|| {
        engine.detail(&session).unwrap().session.turns.len() == 2
            && engine.detail(&session).unwrap().session.turns[1].status
                == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    wait(|| {
        engine.subscribe().snapshot.provider_checks[0]
            .error
            .is_some()
    })
    .await;
    let check = &engine.subscribe().snapshot.provider_checks[0];
    assert!(check.availability.is_none());
    assert_eq!(
        check.last_successful_catalog.as_ref(),
        Some(&original_catalog)
    );
    assert!(
        check
            .error
            .as_ref()
            .unwrap()
            .contains("changed during the check")
    );
    assert!(engine.snapshot().draft.unwrap().selection.is_none());
    engine.shutdown().await;
}

#[derive(Default)]
struct BoundVersionGate {
    new_version: AtomicBool,
    block: AtomicBool,
    entered: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
}
struct BoundVersionFactory(Arc<BoundVersionGate>);
struct BoundVersionPeer {
    gate: Arc<BoundVersionGate>,
    version: String,
}

#[async_trait]
impl Provider for BoundVersionFactory {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(BoundVersionPeer {
            gate: self.0.clone(),
            version: if self.0.new_version.load(Ordering::SeqCst) {
                "new"
            } else {
                "old"
            }
            .into(),
        })
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "alpha".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                ..Default::default()
            },
        }
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "alpha".into(),
            title_unavailable_reason: None,
            version: if self.0.new_version.load(Ordering::SeqCst) {
                "new"
            } else {
                "old"
            }
            .into(),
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
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!()
    }
}
#[async_trait]
impl Provider for BoundVersionPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        unreachable!()
    }
    fn prepare_version(&self) -> Result<Option<bytebite_code_provider::ProviderVersion>, String> {
        if self.gate.block.load(Ordering::SeqCst) {
            self.gate.entered.store(true, Ordering::SeqCst);
            let mut released = self.gate.released.lock().unwrap();
            while !*released {
                released = self.gate.resume.wait(released).unwrap();
            }
        }
        Ok(Some(bytebite_code_provider::ProviderVersion {
            version: self.version.clone(),
            compatibility: Default::default(),
        }))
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
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "alpha-thread".into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::VersionDetected {
                            version: self.version.clone(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::Terminal {
                            outcome: bytebite_code_provider::protocol::Outcome::Completed,
                        })
                        .unwrap();
                    Ok(())
                },
            ),
        )
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn version_change_automatically_refreshes_the_catalog() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(BoundVersionGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(BoundVersionFactory(gate.clone())),
    );
    engine.start_provider_checks();
    wait(|| model(&engine, "default").as_deref() == Some("model")).await;
    assert_eq!(
        check(&engine, "default")
            .last_successful_catalog
            .unwrap()
            .version,
        "old"
    );

    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{first:?}");
    let session = first.session_id.unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;
    gate.new_version.store(true, Ordering::SeqCst);
    timeout(Duration::from_secs(5), async {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let followup = engine.dispatch(Command::SendMessage {
                command_id: format!("followup-{attempt}"),
                session_id: session.clone(),
                text: "next".into(),
            });
            if followup.accepted {
                break;
            }
            assert_eq!(
                followup.error.as_deref(),
                Some("This session is still working or cleaning up")
            );
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("follow-up remained in cleanup");
    wait(|| {
        let turns = engine.detail(&session).unwrap().session.turns;
        turns.len() == 2 && turns[1].status == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|available| available.version == "new")
            && engine
                .snapshot()
                .draft
                .is_some_and(|draft| draft.selection.is_some())
    })
    .await;
    let changed = check(&engine, "default");
    assert_eq!(changed.last_successful_catalog.unwrap().version, "new");
    assert!(changed.error.is_none());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn older_nonprimary_turn_cannot_invalidate_a_newer_instance_check() {
    let root = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(BoundVersionGate::default());
    let alpha = Arc::new(BoundVersionFactory(gate.clone()));
    let beta = Arc::new(Peer {
        name: "beta",
        gate: None,
    });
    let mut providers = ProviderRegistry::new("alpha", alpha.clone()).unwrap();
    providers.register("beta", beta.clone()).unwrap();
    let engine = Engine::open_with_registry(workspace.path().into(), providers, root.path().into());
    engine.start_provider_checks();
    wait(|| model(&engine, "alpha").as_deref() == Some("model")).await;
    let session = engine
        .dispatch(Command::StartSession {
            command_id: "first".into(),
            text: "first".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;
    engine.shutdown().await;
    drop(engine);

    let mut providers = ProviderRegistry::new("beta", beta).unwrap();
    providers.register("alpha", alpha).unwrap();
    let engine = Engine::open_with_registry(workspace.path().into(), providers, root.path().into());
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "old-check".into(),
                provider_instance: "alpha".into()
            })
            .accepted
    );
    wait(|| model(&engine, "alpha").as_deref() == Some("model")).await;
    gate.block.store(true, Ordering::SeqCst);
    let sending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = session.clone();
        move || {
            engine.dispatch(Command::SendMessage {
                command_id: "old-turn".into(),
                session_id: session,
                text: "next".into(),
            })
        }
    });
    wait(|| gate.entered.load(Ordering::SeqCst)).await;
    gate.new_version.store(true, Ordering::SeqCst);
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "new-check".into(),
                provider_instance: "alpha".into()
            })
            .accepted
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .find(|check| check.provider_instance == "alpha")
            .and_then(|check| check.availability.as_ref())
            .is_some_and(|availability| availability.version == "new")
    })
    .await;
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    assert!(sending.await.unwrap().accepted);
    wait(|| {
        engine.detail(&session).unwrap().session.turns.len() == 2
            && engine.detail(&session).unwrap().session.turns[1].status
                == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;
    let snapshot = engine.subscribe().snapshot;
    let check = snapshot
        .provider_checks
        .iter()
        .find(|check| check.provider_instance == "alpha")
        .unwrap();
    assert_eq!(check.availability.as_ref().unwrap().version, "new");
    assert!(check.error.is_none());
    engine.shutdown().await;
}

/// A provider whose catalog lists models with no efforts and bare ids as
/// labels, as OpenCode's does, and whose Turn reports the efforts and labels
/// of the model it ran (GEN-302 slice 5).
#[derive(Clone)]
struct ReportingPeer {
    /// Whether the listing still has the `plain` model.
    plain: bool,
}

#[async_trait]
impl Provider for ReportingPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "reporting".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let bare = |id: &str, is_default: bool| ModelInfo {
            id: id.into(),
            label: id.into(),
            efforts: vec![],
            default_effort: String::new(),
            is_default,
            modes: vec![],
            source: None,
        };
        let mut models = vec![bare("other", !self.plain)];
        if self.plain {
            models.insert(0, bare("plain", true));
        }
        Ok(ProviderAvailability {
            executable: "reporting".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models,
        })
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, _, events| async move {
                    // A later Turn can report fewer efforts, or none.
                    let (efforts, default_effort) = match request.text.as_str() {
                        "narrow" => (
                            vec!["high".into(), "default".into()],
                            Some("default".into()),
                        ),
                        "forget" => (vec![], None),
                        _ => (
                            vec!["low".into(), "high".into(), "default".into()],
                            Some("default".into()),
                        ),
                    };
                    events
                        .send(ProviderEvent::ModelOptionsReported {
                            model: "plain".into(),
                            efforts,
                            default_effort,
                            labels: [
                                ("plain".to_owned(), "Plain Model".to_owned()),
                                ("other".to_owned(), "Other Model".to_owned()),
                                ("unlisted".to_owned(), "Unlisted".to_owned()),
                            ]
                            .into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "thread".into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::Terminal {
                            outcome: bytebite_code_provider::protocol::Outcome::Completed,
                        })
                        .unwrap();
                    Ok(())
                },
            ),
        )
    }
}

fn reporting_engine(store: &std::path::Path, workspace: &std::path::Path, plain: bool) -> Engine {
    let registry = ProviderRegistry::new("reporting", Arc::new(ReportingPeer { plain })).unwrap();
    Engine::open_with_registry(workspace.into(), registry, store.into())
}

/// (efforts, default effort, label) of a model in the instance's check.
fn learned(engine: &Engine, id: &str) -> Option<(Vec<String>, String, String)> {
    check(engine, "reporting")
        .availability?
        .models
        .into_iter()
        .find(|model| model.id == id)
        .map(|model| (model.efforts, model.default_effort, model.label))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn efforts_a_session_reports_join_the_catalog_survive_restart_and_drop_with_the_model() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("store");
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let engine = reporting_engine(&store, &workspace, true);
    engine.start_provider_checks();
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
    })
    .await;
    // Before any Session, the model offers no effort and an effort is refused.
    assert_eq!(
        learned(&engine, "plain"),
        Some((vec![], String::new(), "plain".into()))
    );
    let refused = engine.dispatch(Command::Configure {
        command_id: "too-early".into(),
        workspace: workspace.to_string_lossy().into_owned(),
        model: Some("plain".into()),
        effort: Some("low".into()),
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(!refused.accepted, "{refused:?}");
    let session = engine
        .dispatch(Command::StartSession {
            command_id: "first".into(),
            text: "first".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == bytebite_code_contracts::TurnStatus::Completed
    })
    .await;

    // The report shows at once, without a new check: efforts, default and
    // labels, for listed models only.
    let expected = (
        vec!["low".to_owned(), "high".into(), "default".into()],
        "default".to_owned(),
        "Plain Model".to_owned(),
    );
    wait(|| learned(&engine, "plain").as_ref() == Some(&expected)).await;
    assert_eq!(
        learned(&engine, "other"),
        Some((vec![], String::new(), "Other Model".into()))
    );
    assert_eq!(
        check(&engine, "reporting")
            .last_successful_catalog
            .unwrap()
            .models[0]
            .efforts,
        expected.0
    );
    let setup = engine.snapshot().draft.unwrap();
    assert_eq!(
        setup
            .selection
            .as_ref()
            .and_then(|selection| selection.effort.as_deref()),
        Some("default")
    );
    let chosen = engine.dispatch(Command::Configure {
        command_id: "now-offered".into(),
        workspace: workspace.to_string_lossy().into_owned(),
        model: Some("plain".into()),
        effort: Some("low".into()),
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(chosen.accepted, "{chosen:?}");
    let saved = engine.read_settings().unwrap().settings;
    assert!(
        !serde_json::to_string(&saved).unwrap().contains("Unlisted"),
        "an unlisted model was recorded"
    );
    engine.shutdown().await;
    drop(engine);

    // A restart keeps what was learned.
    let engine = reporting_engine(&store, &workspace, true);
    engine.start_provider_checks();
    wait(|| learned(&engine, "plain").is_some()).await;
    assert_eq!(learned(&engine, "plain"), Some(expected.clone()));
    engine.shutdown().await;
    drop(engine);

    // A listing without the model forgets it, also when the model returns.
    let engine = reporting_engine(&store, &workspace, false);
    engine.start_provider_checks();
    wait(|| learned(&engine, "other").is_some()).await;
    assert_eq!(learned(&engine, "plain"), None);
    engine.shutdown().await;
    drop(engine);
    let engine = reporting_engine(&store, &workspace, true);
    engine.start_provider_checks();
    wait(|| learned(&engine, "plain").is_some()).await;
    assert_eq!(
        learned(&engine, "plain"),
        Some((vec![], String::new(), "plain".into()))
    );
    engine.shutdown().await;
}

/// A report that takes away the effort the open draft holds leaves the draft
/// its model, at the model's default effort or with none, instead of
/// clearing the selection with an error (GEN-302, fourth outside review).
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_report_taking_away_the_drafts_effort_keeps_its_model() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let engine = reporting_engine(&root.path().join("store"), &workspace, true);
    engine.start_provider_checks();
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
    })
    .await;
    let session = engine
        .dispatch(Command::StartSession {
            command_id: "first".into(),
            text: "first".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    let efforts = |engine: &Engine| learned(engine, "plain").map(|(efforts, _, _)| efforts);
    wait(|| efforts(&engine).is_some_and(|efforts| efforts.len() == 3)).await;
    let draft = || {
        let setup = engine.snapshot().draft.unwrap();
        let selection = setup
            .selection
            .map(|selection| (selection.model, selection.effort));
        (selection, setup.error)
    };
    // Each report is the Session's next Turn: its second, then its third.
    for (chosen, report, turns, left, kept) in [
        ("low", "narrow", 2, 2, Some("default")),
        ("high", "forget", 3, 0, None),
    ] {
        let configured = engine.dispatch(Command::Configure {
            command_id: format!("choose-{chosen}"),
            workspace: workspace.to_string_lossy().into_owned(),
            model: Some("plain".into()),
            effort: Some(chosen.into()),
            project_id: None,
            modes: vec![],
            provider_instance: None,
        });
        assert!(configured.accepted, "{configured:?}");
        assert_eq!(draft(), (Some(("plain".into(), Some(chosen.into()))), None));
        let sent = engine.dispatch(Command::SendMessage {
            command_id: report.into(),
            session_id: session.clone(),
            text: report.into(),
        });
        assert!(sent.accepted, "{sent:?}");
        wait(|| {
            engine.detail(&session).unwrap().session.turns.len() == turns
                && efforts(&engine).is_some_and(|efforts| efforts.len() == left)
        })
        .await;
        assert_eq!(
            draft(),
            (Some(("plain".into(), kept.map(str::to_owned))), None),
            "after {report}"
        );
    }
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_project_selected_during_inspection_keeps_its_requested_model_and_effort() {
    let workspace = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (engine, _peer) = draft(gate.clone(), workspace.path().into());
    let added = engine.dispatch(Command::AddProject {
        command_id: "project".into(),
        folder: project.path().to_string_lossy().into_owned(),
    });
    let project_id = added.project_id.unwrap();
    engine.start_provider_checks();
    wait(|| gate.entered.load(Ordering::SeqCst)).await;
    let configured = engine.dispatch(Command::Configure {
        command_id: "switch".into(),
        project_id: Some(project_id),
        workspace: String::new(),
        model: Some("project-model".into()),
        effort: Some("high".into()),
        modes: vec![],
        provider_instance: None,
    });
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    assert!(configured.accepted, "{configured:?}");
    wait(|| engine.snapshot().draft.is_some_and(|draft| !draft.checking)).await;
    let selection = engine.snapshot().draft.unwrap().selection.unwrap();
    assert_eq!(selection.model, "project-model");
    assert_eq!(selection.effort.as_deref(), Some("high"));
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}
