use async_trait::async_trait;
use sphyrna_contracts::{
    Command, ModelInfo, ProviderAvailability, ProviderCapabilities, ProviderCheck,
};
use sphyrna_engine::{Engine, ProviderRegistry};
use sphyrna_provider::{
    Provider, ProviderControl, ProviderDescriptor, RuntimeRegistry, StartRequest,
    protocol::ProviderEvent,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use tokio::{
    sync::{Notify, mpsc},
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
            version: model.into(),
            tested: true,
            models: vec![ModelInfo {
                id: model.into(),
                label: model.into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
            }],
        })
    }
    async fn run(
        &self,
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        _: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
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

#[derive(Default)]
struct AcknowledgementGate {
    calls: AtomicUsize,
    entered: AtomicBool,
    returned: AtomicBool,
    released: Mutex<bool>,
    resume: Condvar,
    old_preflight: AtomicBool,
    preflight_entered: AtomicBool,
    preflight_release: Notify,
}

struct AcknowledgementPeer(Arc<AcknowledgementGate>);

#[async_trait]
impl Provider for AcknowledgementPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self(self.0.clone()))
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "acknowledgement".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<sphyrna_provider::ProviderVersion>, String> {
        if self.0.old_preflight.swap(false, Ordering::SeqCst) {
            self.0.preflight_entered.store(true, Ordering::SeqCst);
            self.0.preflight_release.notified().await;
            return Ok(Some(sphyrna_provider::ProviderVersion {
                version: "A".into(),
                tested: false,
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
            executable: "acknowledgement".into(),
            version: version.into(),
            tested,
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
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        events
            .send(ProviderEvent::ConversationConfirmed {
                reference: "thread".into(),
            })
            .unwrap();
        events
            .send(ProviderEvent::Terminal {
                outcome: sphyrna_provider::protocol::Outcome::Completed,
            })
            .unwrap();
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn invalid_workspace_acknowledges_only_the_latest_current_check() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(AcknowledgementGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(AcknowledgementPeer(gate.clone())),
    );
    let acknowledge = |command: &str, version: &str| {
        engine.dispatch(Command::AcknowledgeVersion {
            command_id: command.into(),
            provider_instance: "default".into(),
            version: version.into(),
        })
    };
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
    assert!(acknowledge("ack-a", "A").accepted);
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
    });
    assert!(!invalid.accepted);
    let invalid_setup = || {
        let setup = engine.snapshot().setup.unwrap();
        assert_eq!(setup.workspace, invalid_workspace);
        assert_eq!(setup.error.as_deref(), invalid.error.as_deref());
        assert!(!setup.checking);
        assert!(setup.availability.is_none());
        assert!(setup.selection.is_none());
        setup
    };
    assert_eq!(invalid_setup().acknowledged_version.as_deref(), Some("A"));

    assert!(recheck("check-b").accepted);
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "B")
    })
    .await;
    let setup = invalid_setup();
    assert!(setup.untested_version.is_none());
    assert!(setup.acknowledged_version.is_none());
    assert!(!acknowledge("stale-a-for-b", "A").accepted);
    assert!(!acknowledge("tested-b", "B").accepted);

    assert!(recheck("check-c").accepted);
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "C")
    })
    .await;
    let setup = invalid_setup();
    assert_eq!(setup.untested_version.as_deref(), Some("C"));
    assert!(setup.acknowledged_version.is_none());
    assert!(!acknowledge("stale-a-for-c", "A").accepted);
    assert!(acknowledge("ack-c", "C").accepted);
    assert_eq!(invalid_setup().acknowledged_version.as_deref(), Some("C"));
    assert!(
        !engine
            .dispatch(Command::StartSession {
                command_id: "invalid-start".into(),
                text: "start".into(),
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
    let ack_e = newer.is_ok().then(|| acknowledge("ack-e", "E"));
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    newer.expect("newer check did not finish");
    assert!(ack_e.unwrap().accepted);
    wait(|| gate.returned.load(Ordering::SeqCst)).await;
    sleep(Duration::from_millis(100)).await;
    assert_eq!(check(&engine, "default").availability.unwrap().version, "E");
    let setup = invalid_setup();
    assert_eq!(setup.untested_version.as_deref(), Some("E"));
    assert_eq!(setup.acknowledged_version.as_deref(), Some("E"));
    assert!(!acknowledge("stale-d", "D").accepted);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn delayed_preflight_cannot_make_a_stale_acknowledgement_current() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(AcknowledgementGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(AcknowledgementPeer(gate.clone())),
    );
    engine.start_provider_checks();
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|availability| availability.version == "A")
    })
    .await;
    assert!(
        engine
            .dispatch(Command::AcknowledgeVersion {
                command_id: "ack-a".into(),
                provider_instance: "default".into(),
                version: "A".into(),
            })
            .accepted
    );
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
    });
    assert!(first.accepted, "{first:?}");
    let session = first.session_id.unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == sphyrna_contracts::TurnStatus::Completed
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
                        != Some("This Session is still working or cleaning up")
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
    let setup = engine.snapshot().setup.unwrap();
    assert_eq!(setup.untested_version.as_deref(), Some("A"));
    assert!(setup.availability.is_none());
    assert!(setup.selection.is_none());
    assert!(
        !engine
            .dispatch(Command::AcknowledgeVersion {
                command_id: "stale-a".into(),
                provider_instance: "default".into(),
                version: "A".into(),
            })
            .accepted
    );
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
            version: version.into(),
            tested: true,
            models: model
                .into_iter()
                .map(|model| ModelInfo {
                    id: model.into(),
                    label: model.into(),
                    efforts: vec!["medium".into()],
                    default_effort: "medium".into(),
                    is_default: true,
                })
                .collect(),
        })
    }

    async fn run(
        &self,
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        _: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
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
            })
            .accepted
    );
    assert!(engine.snapshot().setup.unwrap().selection.is_none());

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
            })
            .accepted
    );
    assert!(engine.snapshot().setup.unwrap().selection.is_none());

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
    assert!(engine.snapshot().setup.unwrap().selection.is_none());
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

fn setup(gate: Arc<Gate>, workspace: PathBuf) -> Engine {
    let mut providers = ProviderRegistry::new(
        "alpha",
        Arc::new(Peer {
            name: "alpha",
            gate: Some(gate),
        }),
    )
    .unwrap();
    providers
        .register(
            "beta",
            Arc::new(Peer {
                name: "beta",
                gate: None,
            }),
        )
        .unwrap();
    Engine::new_with_registry(workspace, providers)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn late_noncooperative_check_cannot_replace_newer_or_other_instance_result() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let engine = setup(gate.clone(), workspace.path().into());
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
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    sleep(Duration::from_millis(100)).await;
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
        engine.snapshot().setup.unwrap().selection.unwrap().model,
        "new"
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn shutdown_waits_for_cancelled_checks_to_finish_releasing_resources() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let engine = setup(gate.clone(), workspace.path().into());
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
    let mut shutdown = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    let returned_early = timeout(Duration::from_millis(100), &mut shutdown)
        .await
        .is_ok();
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
    if !returned_early {
        timeout(Duration::from_secs(5), shutdown)
            .await
            .unwrap()
            .unwrap();
    }
    assert!(
        !returned_early,
        "shutdown detached a cancelled passive check"
    );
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
            version: "v1".into(),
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
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        _: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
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
    sleep(Duration::from_millis(100)).await;
    let before_release = gate.checks.load(Ordering::SeqCst);
    *gate.released.lock().unwrap() = true;
    gate.resume.notify_one();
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
    fn prepare_version(&self) -> Result<Option<sphyrna_provider::ProviderVersion>, String> {
        Ok(Some(sphyrna_provider::ProviderVersion {
            version: if self.0.checks.load(Ordering::SeqCst) > 1 {
                "new"
            } else {
                "old"
            }
            .into(),
            tested: true,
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
            version: "old".into(),
            tested: true,
            models: vec![ModelInfo {
                id: if refreshing { "late-model" } else { "model" }.into(),
                label: "model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
            }],
        })
    }
    async fn run(
        &self,
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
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
                tested: true,
            })
            .unwrap();
        events
            .send(ProviderEvent::Terminal {
                outcome: sphyrna_provider::protocol::Outcome::Completed,
            })
            .unwrap();
        Ok(())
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
    });
    assert!(first.accepted);
    let session = first.session_id.unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == sphyrna_contracts::TurnStatus::Completed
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
                == sphyrna_contracts::TurnStatus::Completed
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
    assert!(engine.snapshot().setup.unwrap().selection.is_none());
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
            version: if self.0.new_version.load(Ordering::SeqCst) {
                "new"
            } else {
                "old"
            }
            .into(),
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
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        _: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        unreachable!()
    }
}
#[async_trait]
impl Provider for BoundVersionPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        unreachable!()
    }
    fn prepare_version(&self) -> Result<Option<sphyrna_provider::ProviderVersion>, String> {
        if self.gate.block.load(Ordering::SeqCst) {
            self.gate.entered.store(true, Ordering::SeqCst);
            let mut released = self.gate.released.lock().unwrap();
            while !*released {
                released = self.gate.resume.wait(released).unwrap();
            }
        }
        Ok(Some(sphyrna_provider::ProviderVersion {
            version: self.version.clone(),
            tested: true,
        }))
    }
    async fn run(
        &self,
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        events
            .send(ProviderEvent::ConversationConfirmed {
                reference: "alpha-thread".into(),
            })
            .unwrap();
        events
            .send(ProviderEvent::VersionDetected {
                version: self.version.clone(),
                tested: true,
            })
            .unwrap();
        events
            .send(ProviderEvent::Terminal {
                outcome: sphyrna_provider::protocol::Outcome::Completed,
            })
            .unwrap();
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn version_change_invalidates_availability_but_keeps_last_successful_catalog() {
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(BoundVersionGate::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(BoundVersionFactory(gate.clone())),
    );
    engine.start_provider_checks();
    wait(|| model(&engine, "default").as_deref() == Some("model")).await;
    let original_catalog = check(&engine, "default").last_successful_catalog.unwrap();
    assert_eq!(original_catalog.version, "old");

    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
    });
    assert!(first.accepted, "{first:?}");
    let session = first.session_id.unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == sphyrna_contracts::TurnStatus::Completed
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
                Some("This Session is still working or cleaning up")
            );
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("follow-up remained in cleanup");
    wait(|| {
        let turns = engine.detail(&session).unwrap().session.turns;
        turns.len() == 2 && turns[1].status == sphyrna_contracts::TurnStatus::Completed
    })
    .await;
    let changed = check(&engine, "default");
    assert!(changed.availability.is_none());
    assert_eq!(
        changed.last_successful_catalog.as_ref(),
        Some(&original_catalog)
    );
    assert!(changed.error.unwrap().contains("version changed"));
    assert!(engine.snapshot().setup.unwrap().selection.is_none());
    assert!(
        !engine
            .dispatch(Command::StartSession {
                command_id: "after-version-change".into(),
                text: "start".into(),
            })
            .accepted
    );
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
        })
        .session_id
        .unwrap();
    wait(|| {
        engine.detail(&session).unwrap().session.turns[0].status
            == sphyrna_contracts::TurnStatus::Completed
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
                == sphyrna_contracts::TurnStatus::Completed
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
