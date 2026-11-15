use async_trait::async_trait;
use sphyrna_contracts::{
    Command, ModelInfo, ModelSelection, ProviderAvailability, ProviderCapabilities, TurnStatus,
};
use sphyrna_engine::{Engine, ProviderRegistry};
use sphyrna_provider::{
    Provider, ProviderControl, ProviderDescriptor, ProviderVersion, RuntimeRegistry, StartRequest,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::{
    sync::mpsc,
    time::{Duration, sleep, timeout},
};

#[derive(Clone)]
struct ObservedRun {
    conversation_reference: Option<String>,
    acknowledged_versions: Vec<String>,
    model_selection: ModelSelection,
}

#[derive(Clone)]
struct Peer {
    name: &'static str,
    requires_setup: bool,
    untested: bool,
    retain_runtime: bool,
    runs: Arc<Mutex<Vec<ObservedRun>>>,
    reaped: Arc<Mutex<Vec<String>>>,
    inspect_gate: Option<Arc<tokio::sync::Notify>>,
}

impl Peer {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            requires_setup: false,
            untested: false,
            retain_runtime: false,
            runs: Arc::new(Mutex::new(vec![])),
            reaped: Arc::new(Mutex::new(vec![])),
            inspect_gate: None,
        }
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: self.name.into(),
            requires_setup: self.requires_setup,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                interrupt: true,
                ..Default::default()
            },
        }
    }
    fn prepare_version(&self) -> Result<Option<ProviderVersion>, String> {
        Ok(self.untested.then(|| ProviderVersion {
            version: "same-version".into(),
            tested: false,
        }))
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        if let Some(gate) = &self.inspect_gate {
            gate.notified().await;
        }
        Ok(ProviderAvailability {
            executable: self.name.into(),
            version: "same-version".into(),
            tested: !self.untested,
            models: vec![ModelInfo {
                id: "model".into(),
                label: "model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
            }],
        })
    }
    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        self.reaped.lock().unwrap().push(token.into());
        Ok(())
    }
    async fn run(
        &self,
        request: StartRequest,
        mut controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        self.runs.lock().unwrap().push(ObservedRun {
            conversation_reference: request.conversation_reference,
            acknowledged_versions: request.acknowledged_versions,
            model_selection: request.model_selection,
        });
        events
            .send(ProviderEvent::ConversationConfirmed {
                reference: format!("{}-conversation", self.name),
            })
            .unwrap();
        if self.retain_runtime {
            let registry = request.runtime_registry.unwrap();
            registry.store("owned-id", "owned-token")?;
            let _ = controls.recv().await;
            registry.remove("owned-id")?;
        }
        events
            .send(ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            })
            .unwrap();
        Ok(())
    }
}

fn enqueue(
    engine: &Engine,
    command: &str,
    session: &str,
    provider: &str,
) -> sphyrna_contracts::CommandReceipt {
    engine.dispatch(Command::QueueMessage {
        command_id: command.into(),
        session_id: session.into(),
        text: "queued".into(),
        model_selection: ModelSelection {
            provider: provider.into(),
            model: "model".into(),
            effort: Some("medium".into()),
        },
    })
}

#[tokio::test]
async fn queued_followup_uses_recorded_instance_and_missing_owner_never_falls_back() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let alpha = Peer::new("alpha");
    let beta = Peer::new("beta");
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    let session = start(&engine, "first").session_id.unwrap();
    settled(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    assert!(enqueue(&engine, "queue-alpha", &session, "alpha").accepted);
    settled(&engine, &session, 2).await;
    engine.shutdown().await;
    drop(engine);
    {
        let runs = alpha.runs.lock().unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(
            runs[1].conversation_reference.as_deref(),
            Some("alpha-conversation")
        );
        assert_eq!(runs[1].model_selection.model, "model");
    }
    assert!(beta.runs.lock().unwrap().is_empty());

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, None),
        directory.path().into(),
    );
    assert!(enqueue(&engine, "queue-missing", &session, "alpha").accepted);
    wait(|| engine.detail(&session).unwrap().session.queue.paused).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.queue.entries[0].text, "queued");
    assert!(
        detail
            .queue
            .pause_reason
            .unwrap()
            .contains("original provider instance is unavailable")
    );
    assert_eq!(detail.turns.len(), 2);
    assert!(beta.runs.lock().unwrap().is_empty());
    engine.shutdown().await;
}

#[tokio::test]
async fn queued_followup_does_not_reuse_another_instances_version_acknowledgement() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut alpha = Peer::new("alpha");
    alpha.requires_setup = true;
    alpha.untested = true;
    let mut beta = Peer::new("beta");
    beta.requires_setup = true;
    beta.untested = true;
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    configure_and_acknowledge(&engine, workspace.path(), "alpha-id").await;
    let session = start(&engine, "first").session_id.unwrap();
    settled(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    configure_and_acknowledge(&engine, workspace.path(), "beta-id").await;
    assert!(enqueue(&engine, "queue-alpha", &session, "alpha").accepted);
    wait(|| engine.detail(&session).unwrap().session.queue.paused).await;
    let detail = engine.detail(&session).unwrap().session;
    assert!(detail.queue.pause_reason.unwrap().contains("Acknowledge"));
    assert_eq!(detail.queue.entries.len(), 1);
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(alpha.runs.lock().unwrap().len(), 1);
    assert!(beta.runs.lock().unwrap().is_empty());
    assert!(
        !engine
            .dispatch(Command::AcknowledgeVersion {
                command_id: "ack-other".into(),
                provider_instance: "alpha-id".into(),
                version: "same-version".into()
            })
            .accepted
    );
    engine.shutdown().await;
}

fn registry(
    primary: &'static str,
    peer: &Peer,
    additional: Option<(&'static str, &Peer)>,
) -> ProviderRegistry {
    let mut registry = ProviderRegistry::new(primary, Arc::new(peer.clone())).unwrap();
    if let Some((id, provider)) = additional {
        registry.register(id, Arc::new(provider.clone())).unwrap();
    }
    registry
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

fn start(engine: &Engine, id: &str) -> sphyrna_contracts::CommandReceipt {
    engine.dispatch(Command::StartSession {
        command_id: id.into(),
        text: "first".into(),
    })
}
fn send(engine: &Engine, id: &str, session: &str) -> sphyrna_contracts::CommandReceipt {
    engine.dispatch(Command::SendMessage {
        command_id: id.into(),
        session_id: session.into(),
        text: "follow-up".into(),
    })
}
async fn settled(engine: &Engine, session: &str, turns: usize) {
    wait(|| {
        engine.detail(session).is_ok_and(|detail| {
            detail.session.turns.len() == turns
                && detail.session.turns.last().unwrap().status == TurnStatus::Completed
        })
    })
    .await;
}

#[tokio::test]
async fn restored_session_uses_original_instance_and_missing_instance_never_falls_back() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let alpha = Peer::new("alpha");
    let beta = Peer::new("beta");
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    let receipt = start(&engine, "first");
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.unwrap();
    settled(&engine, &session, 1).await;
    assert_eq!(
        engine.detail(&session).unwrap().session.provider_instance,
        "alpha-id"
    );
    engine.shutdown().await;
    drop(engine);

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    let receipt = send(&engine, "next", &session);
    assert!(receipt.accepted, "{receipt:?}");
    settled(&engine, &session, 2).await;
    engine.shutdown().await;
    drop(engine);
    assert_eq!(alpha.runs.lock().unwrap().len(), 2);
    assert_eq!(
        alpha.runs.lock().unwrap()[1]
            .conversation_reference
            .as_deref(),
        Some("alpha-conversation")
    );
    assert!(beta.runs.lock().unwrap().is_empty());

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, None),
        directory.path().into(),
    );
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 2);
    let refused = send(&engine, "unavailable", &session);
    assert!(!refused.accepted);
    assert!(
        refused
            .error
            .unwrap()
            .contains("original provider instance is unavailable")
    );
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 2);
    assert!(beta.runs.lock().unwrap().is_empty());
    engine.shutdown().await;
}

#[tokio::test]
async fn runtime_records_are_written_and_reaped_by_the_owning_instance() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut beta = Peer::new("beta");
    beta.retain_runtime = true;
    let alpha = Peer::new("alpha");
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    assert!(start(&engine, "start").accepted);
    let db = rusqlite::Connection::open(directory.path().join("history.sqlite3")).unwrap();
    wait(|| {
        db.query_row(
            "SELECT provider_instance FROM owned_runtimes WHERE id='owned-id'",
            [],
            |row| row.get::<_, String>(0),
        )
        .is_ok()
    })
    .await;
    let owner: String = db
        .query_row(
            "SELECT provider_instance FROM owned_runtimes WHERE id='owned-id'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(owner, "beta-id");
    engine.shutdown().await;
    drop(engine);
    db.execute("INSERT INTO owned_runtimes (id,token,provider_instance) VALUES ('alpha-owned','alpha-token','alpha-id'),('beta-owned','beta-token','beta-id')", []).unwrap();
    drop(db);

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    assert_eq!(*alpha.reaped.lock().unwrap(), vec!["alpha-token"]);
    assert_eq!(*beta.reaped.lock().unwrap(), vec!["beta-token"]);
    let db = rusqlite::Connection::open(directory.path().join("history.sqlite3")).unwrap();
    let count: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
    engine.shutdown().await;
}

#[tokio::test]
async fn unavailable_runtime_owner_is_retained_and_blocks_new_work() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let alpha = Peer::new("alpha");
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, None),
        directory.path().into(),
    );
    engine.shutdown().await;
    drop(engine);
    let db = rusqlite::Connection::open(directory.path().join("history.sqlite3")).unwrap();
    db.execute("INSERT INTO owned_runtimes (id,token,provider_instance) VALUES ('missing','token','missing-id')", []).unwrap();
    drop(db);
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, None),
        directory.path().into(),
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .runtime_recovery_error
            .is_some_and(|error| error.contains("missing-id"))
    })
    .await;
    assert!(engine.read_settings().is_ok());
    assert!(!start(&engine, "blocked").accepted);
    assert!(alpha.reaped.lock().unwrap().is_empty());
    assert!(alpha.runs.lock().unwrap().is_empty());
    let db = rusqlite::Connection::open(directory.path().join("history.sqlite3")).unwrap();
    let owner: String = db
        .query_row(
            "SELECT provider_instance FROM owned_runtimes WHERE id='missing'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(owner, "missing-id");
    drop(db);
    engine.shutdown().await;
    drop(engine);

    let missing = Peer::new("missing");
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("missing-id", &missing))),
        directory.path().into(),
    );
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    assert_eq!(*missing.reaped.lock().unwrap(), vec!["token"]);
    assert!(alpha.reaped.lock().unwrap().is_empty());
    let receipt = start(&engine, "after-recovery");
    assert!(receipt.accepted, "{receipt:?}");
    settled(&engine, &receipt.session_id.unwrap(), 1).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn version_acknowledgement_does_not_transfer_between_instances() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut alpha = Peer::new("alpha");
    alpha.requires_setup = true;
    alpha.untested = true;
    let mut beta = Peer::new("beta");
    beta.requires_setup = true;
    beta.untested = true;
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    configure_and_acknowledge(&engine, workspace.path(), "alpha-id").await;
    let receipt = start(&engine, "first");
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.unwrap();
    settled(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    configure_and_acknowledge(&engine, workspace.path(), "beta-id").await;
    let refused = send(&engine, "follow", &session);
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains("Acknowledge"));
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(alpha.runs.lock().unwrap().len(), 1);
    assert_eq!(
        alpha.runs.lock().unwrap()[0].acknowledged_versions,
        vec!["same-version"]
    );
    assert!(beta.runs.lock().unwrap().is_empty());
    assert_eq!(
        engine
            .subscribe()
            .snapshot
            .setup
            .unwrap()
            .acknowledged_version
            .as_deref(),
        Some("same-version")
    );
    engine.shutdown().await;
}

async fn configure_and_acknowledge(engine: &Engine, workspace: &std::path::Path, instance: &str) {
    let receipt = engine.dispatch(Command::Configure {
        command_id: format!("configure-{instance}"),
        workspace: workspace.to_string_lossy().into(),
        model: None,
        effort: None,
        project_id: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| {
        engine.subscribe().snapshot.setup.is_some_and(|setup| {
            !setup.checking && setup.untested_version.as_deref() == Some("same-version")
        })
    })
    .await;
    let receipt = engine.dispatch(Command::AcknowledgeVersion {
        command_id: format!("ack-{instance}"),
        provider_instance: instance.into(),
        version: "same-version".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

#[test]
fn registry_rejects_duplicate_ids_and_capabilities_do_not_invent_support() {
    let alpha = Peer::new("alpha");
    assert!(ProviderRegistry::new(" ", Arc::new(alpha.clone())).is_err());
    let mut providers = registry("alpha-id", &alpha, None);
    assert!(
        providers
            .register("alpha-id", Arc::new(alpha.clone()))
            .is_err()
    );
    assert!(providers.register("", Arc::new(alpha)).is_err());
    let capabilities = providers.descriptor("alpha-id").unwrap().capabilities;
    assert!(capabilities.continuation && capabilities.interrupt);
    assert!(
        !capabilities.approvals
            && !capabilities.steering
            && !capabilities.questions
            && !capabilities.rollback
            && !capabilities.fork
            && !capabilities.attachments
    );
    assert!(providers.descriptor("missing").is_none());
    let engine = Engine::new_with_registry(PathBuf::new(), providers);
    let check = engine.subscribe().snapshot.provider_checks.remove(0);
    assert!(!check.check_required);
    assert_eq!(check.capabilities, capabilities);
    assert!(check.last_successful_catalog.is_none());
}

#[tokio::test]
async fn selected_provider_owns_draft_and_sessions_without_changing_saved_continuation() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut alpha = Peer::new("alpha");
    alpha.requires_setup = true;
    alpha.untested = true;
    let mut beta = Peer::new("beta");
    beta.requires_setup = true;
    beta.untested = true;
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    configure_and_acknowledge(&engine, workspace.path(), "alpha-id").await;
    let alpha_session = start(&engine, "start-alpha").session_id.unwrap();
    settled(&engine, &alpha_session, 1).await;
    let before = engine.subscribe().snapshot.setup.unwrap();
    let invalid = engine.dispatch(Command::SelectProvider {
        command_id: "invalid".into(),
        provider_instance: "missing".into(),
    });
    assert!(!invalid.accepted);
    assert_eq!(engine.subscribe().snapshot.setup.unwrap(), before);
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "select-beta".into(),
                provider_instance: "beta-id".into()
            })
            .accepted
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .setup
            .is_some_and(|s| !s.checking && s.selection.is_some())
    })
    .await;
    let snapshot = engine.subscribe().snapshot;
    let setup = snapshot.setup.unwrap();
    assert_eq!(setup.provider_instance, "beta-id");
    assert_eq!(setup.workspace, before.workspace);
    assert_eq!(setup.project_id, before.project_id);
    assert_eq!(setup.selection.unwrap().provider, "beta");
    assert_eq!(setup.acknowledged_version, None);
    assert!(
        snapshot
            .provider_checks
            .iter()
            .find(|c| c.provider_instance == "beta-id")
            .unwrap()
            .acknowledged_versions
            .is_empty()
    );
    assert!(!start(&engine, "beta-unacknowledged").accepted);
    assert!(
        engine
            .dispatch(Command::AcknowledgeVersion {
                command_id: "ack-beta".into(),
                provider_instance: "beta-id".into(),
                version: "same-version".into()
            })
            .accepted
    );
    let beta_session = start(&engine, "start-beta").session_id.unwrap();
    settled(&engine, &beta_session, 1).await;
    assert_eq!(
        engine
            .detail(&beta_session)
            .unwrap()
            .session
            .provider_instance,
        "beta-id"
    );
    let unsupported_queue = engine.dispatch(Command::QueueMessage {
        command_id: "unsupported-beta-queue".into(),
        session_id: beta_session.clone(),
        text: "must not start".into(),
        model_selection: ModelSelection {
            provider: "beta".into(),
            model: "not-in-beta-catalog".into(),
            effort: None,
        },
    });
    assert!(!unsupported_queue.accepted);
    assert_eq!(
        unsupported_queue.error.as_deref(),
        Some("Choose a supported model and reasoning effort")
    );
    assert!(send(&engine, "continue-alpha", &alpha_session).accepted);
    settled(&engine, &alpha_session, 2).await;
    assert_eq!(
        alpha.runs.lock().unwrap()[1]
            .conversation_reference
            .as_deref(),
        Some("alpha-conversation")
    );
    assert_eq!(beta.runs.lock().unwrap().len(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn switching_during_check_cannot_overwrite_selected_draft() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let gate = Arc::new(tokio::sync::Notify::new());
    let mut alpha = Peer::new("alpha");
    alpha.requires_setup = true;
    alpha.inspect_gate = Some(gate.clone());
    let mut beta = Peer::new("beta");
    beta.requires_setup = true;
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    assert!(
        engine
            .dispatch(Command::Configure {
                command_id: "check-alpha".into(),
                workspace: workspace.path().to_string_lossy().into(),
                model: None,
                effort: None,
                project_id: None
            })
            .accepted
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .setup
            .is_some_and(|s| s.checking)
    })
    .await;
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "select-beta".into(),
                provider_instance: "beta-id".into()
            })
            .accepted
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .setup
            .is_some_and(|s| !s.checking && s.selection.is_some())
    })
    .await;
    gate.notify_waiters();
    sleep(Duration::from_millis(30)).await;
    let setup = engine.subscribe().snapshot.setup.unwrap();
    assert_eq!(setup.provider_instance, "beta-id");
    assert_eq!(setup.selection.unwrap().provider, "beta");
    engine.shutdown().await;
}
