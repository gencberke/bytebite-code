use async_trait::async_trait;
use sphyrna_contracts::{Command, ModelInfo, ProviderAvailability, ProviderCapabilities};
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
    sync::mpsc,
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
        if self.0.checks.fetch_add(1, Ordering::SeqCst) > 0 {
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
