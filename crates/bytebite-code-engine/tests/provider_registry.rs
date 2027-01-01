use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, ModelInfo, ModelSelection, ProviderAvailability, ProviderCapabilities, ProviderDriver,
    ProviderProfile, ProviderProfileConfig, Setting, TurnStatus,
};
use bytebite_code_engine::{Engine, LocalTarget, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::time::{Duration, sleep, timeout};

#[derive(Clone)]
struct ObservedRun {
    conversation_reference: Option<String>,
    model_selection: ModelSelection,
}

#[derive(Clone)]
struct Peer {
    history_reader: Option<fn() -> bytebite_code_provider::external_history::HistoryReader>,
    config_home: Option<PathBuf>,
    name: &'static str,
    requires_setup: bool,
    broken: bool,
    retain_runtime: bool,
    runs: Arc<Mutex<Vec<ObservedRun>>>,
    reaped: Arc<Mutex<Vec<String>>>,
    inspect_gate: Option<Arc<tokio::sync::Notify>>,
    version: &'static str,
    admission_gate: Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>,
    /// Holds a run before its provider names the conversation.
    confirm_gate: Option<Arc<tokio::sync::Notify>>,
}

impl Peer {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            history_reader: None,
            config_home: None,
            requires_setup: false,
            broken: false,
            retain_runtime: false,
            runs: Arc::new(Mutex::new(vec![])),
            reaped: Arc::new(Mutex::new(vec![])),
            inspect_gate: None,
            version: "same-version",
            admission_gate: None,
            confirm_gate: None,
        }
    }
}

#[async_trait]
impl Provider for Peer {
    fn external_history_reader(
        &self,
    ) -> Option<bytebite_code_provider::external_history::HistoryReader> {
        self.history_reader.map(|reader| reader())
    }

    fn configuration_directory(&self, _: &std::path::Path) -> Option<PathBuf> {
        self.config_home.clone()
    }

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
        Ok(self.broken.then(|| ProviderVersion {
            version: "1.1.0".into(),
            compatibility: bytebite_code_provider::compatibility::CompatibilityPolicy {
                provider: "Test provider",
                supported_from: [1, 2, 0],
                recommended_version: "1.2.0",
                broken: &[[1, 1, 0]..[1, 2, 0]],
            }
            .classify("1.1.0"),
        }))
    }
    async fn prepare_version_owned(
        self: Arc<Self>,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        if let Some((started, release)) = &self.admission_gate {
            started.notify_one();
            release.notified().await;
        }
        self.prepare_version()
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
            title_unavailable_reason: None,
            version: self.version.into(),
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
    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        self.reaped.lock().unwrap().push(token.into());
        Ok(())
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
                    self.runs.lock().unwrap().push(ObservedRun {
                        conversation_reference: request.conversation_reference.clone(),

                        model_selection: request.model_selection,
                    });
                    if let Some(gate) = &self.confirm_gate {
                        gate.notified().await;
                    }
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: request
                                .conversation_reference
                                .unwrap_or_else(|| format!("{}-conversation", self.name)),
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
                },
            ),
        )
    }
}

fn enqueue(
    engine: &Engine,
    command: &str,
    session: &str,
    provider: &str,
) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: command.into(),
        session_id: session.into(),
        text: "queued".into(),
        model_selection: ModelSelection {
            provider: provider.into(),
            model: "model".into(),
            effort: Some("medium".into()),
            modes: vec![],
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
async fn queued_followup_with_a_broken_provider_keeps_its_message() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut alpha = Peer::new("alpha");
    alpha.requires_setup = true;
    let mut beta = Peer::new("beta");
    beta.requires_setup = true;
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    configure_ready(&engine, workspace.path(), "alpha-id").await;
    let session = start(&engine, "first").session_id.unwrap();
    settled(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);
    alpha.broken = true;

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    configure_ready(&engine, workspace.path(), "beta-id").await;
    assert!(enqueue(&engine, "queue-alpha", &session, "alpha").accepted);
    wait(|| engine.detail(&session).unwrap().session.queue.paused).await;
    let detail = engine.detail(&session).unwrap().session;
    assert!(
        detail
            .queue
            .pause_reason
            .unwrap()
            .contains("Install Test provider 1.2.0")
    );
    assert_eq!(detail.queue.entries.len(), 1);
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(alpha.runs.lock().unwrap().len(), 1);
    assert!(beta.runs.lock().unwrap().is_empty());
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

fn start(engine: &Engine, id: &str) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::StartSession {
        command_id: id.into(),
        text: "first".into(),
        expected_draft_revision: None,
    })
}
fn send(engine: &Engine, id: &str, session: &str) -> bytebite_code_contracts::CommandReceipt {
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
    db.execute("INSERT INTO owned_runtimes (id,token,provider_instance) VALUES ('missing','token','missing-id'),('other','other-token','alpha-id')", []).unwrap();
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
    assert_eq!(*alpha.reaped.lock().unwrap(), vec!["other-token"]);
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
    assert_eq!(*alpha.reaped.lock().unwrap(), vec!["other-token"]);
    let receipt = start(&engine, "after-recovery");
    assert!(receipt.accepted, "{receipt:?}");
    settled(&engine, &receipt.session_id.unwrap(), 1).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn broken_provider_rejects_first_send_and_saved_followup_without_a_turn() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut alpha = Peer::new("alpha");
    alpha.requires_setup = true;
    let mut beta = Peer::new("beta");
    beta.requires_setup = true;
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    configure_ready(&engine, workspace.path(), "alpha-id").await;
    let receipt = start(&engine, "first");
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.unwrap();
    settled(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);
    alpha.broken = true;

    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("beta-id", &beta, Some(("alpha-id", &alpha))),
        directory.path().into(),
    );
    configure_ready(&engine, workspace.path(), "beta-id").await;
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "select-broken".into(),
                provider_instance: "alpha-id".into()
            })
            .accepted
    );
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|draft| draft.selection.is_some())
    })
    .await;
    let first_refused = start(&engine, "refuse-new");
    assert!(!first_refused.accepted);
    assert!(
        first_refused
            .error
            .unwrap()
            .contains("Install Test provider 1.2.0")
    );
    assert_eq!(engine.snapshot().sessions.len(), 1);
    let refused = send(&engine, "follow", &session);
    assert!(!refused.accepted);
    assert!(
        refused
            .error
            .unwrap()
            .contains("Install Test provider 1.2.0")
    );
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(alpha.runs.lock().unwrap().len(), 1);
    assert!(beta.runs.lock().unwrap().is_empty());
    engine.shutdown().await;
}

async fn configure_ready(engine: &Engine, workspace: &std::path::Path, instance: &str) {
    let receipt = engine.dispatch(Command::Configure {
        command_id: format!("configure-{instance}"),
        workspace: workspace.to_string_lossy().into(),
        model: None,
        effort: None,
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| !draft.checking && draft.selection.is_some())
    })
    .await;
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
    let mut beta = Peer::new("beta");
    beta.requires_setup = true;
    let engine = Engine::open_with_registry(
        workspace.path().into(),
        registry("alpha-id", &alpha, Some(("beta-id", &beta))),
        directory.path().into(),
    );
    configure_ready(&engine, workspace.path(), "alpha-id").await;
    let alpha_session = start(&engine, "start-alpha").session_id.unwrap();
    settled(&engine, &alpha_session, 1).await;
    let before = engine.subscribe().snapshot.draft.unwrap();
    let invalid = engine.dispatch(Command::SelectProvider {
        command_id: "invalid".into(),
        provider_instance: "missing".into(),
    });
    assert!(!invalid.accepted);
    assert_eq!(engine.subscribe().snapshot.draft.unwrap(), before);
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
            .draft
            .is_some_and(|s| !s.checking && s.selection.is_some())
    })
    .await;
    let snapshot = engine.subscribe().snapshot;
    let draft = snapshot.draft.unwrap();
    assert_eq!(draft.provider_instance, "beta-id");
    assert_eq!(draft.workspace, before.workspace);
    assert_eq!(draft.project_id, before.project_id);
    assert_eq!(draft.selection.unwrap().provider, "beta");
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
        stopping_turn_id: None,
        command_id: "unsupported-beta-queue".into(),
        session_id: beta_session.clone(),
        text: "must not start".into(),
        model_selection: ModelSelection {
            provider: "beta".into(),
            model: "not-in-beta-catalog".into(),
            effort: None,
            modes: vec![],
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
                project_id: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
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
            .draft
            .is_some_and(|s| !s.checking && s.selection.is_some())
    })
    .await;
    // A stored permit releases alpha's inspect even if it has not reached the gate yet.
    gate.notify_one();
    // The late result is published to alpha's check and decided against the draft under one
    // engine lock, so once alpha's check shows it the draft decision has been made.
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| check.provider_instance == "alpha-id" && check.availability.is_some())
    })
    .await;
    let draft = engine.subscribe().snapshot.draft.unwrap();
    assert_eq!(draft.provider_instance, "beta-id");
    assert_eq!(draft.selection.unwrap().provider, "beta");
    assert_eq!(draft.availability.unwrap().executable, "beta");
    engine.shutdown().await;
}

fn active_profiles(engine: &Engine) -> Vec<ProviderProfile> {
    engine.subscribe().snapshot.provider_profiles
}

fn profile_config(name: &str, home: &std::path::Path) -> ProviderProfileConfig {
    ProviderProfileConfig {
        driver: ProviderDriver::Codex,
        display_name: name.into(),
        config_home: home.to_string_lossy().into_owned(),
        executable_path: None,
    }
}

fn edit_profile(
    engine: &Engine,
    command_id: &str,
    previous: &ProviderProfile,
    config: ProviderProfileConfig,
) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::EditProviderProfile {
        command_id: command_id.into(),
        profile_id: previous.id.clone(),
        expected_revision: previous.revision.clone(),
        config,
    })
}

async fn named_check_version(engine: &Engine, instance: &str, version: &str) {
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| {
                check.provider_instance == instance
                    && !check.checking
                    && check
                        .availability
                        .as_ref()
                        .is_some_and(|availability| availability.version == version)
            })
    })
    .await;
}

#[tokio::test]
async fn named_profile_writes_and_receipts_are_atomic_and_restore_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let open = || {
        let named = Peer {
            requires_setup: true,
            ..Peer::new("named")
        };
        let providers = registry("default", &Peer::new("legacy"), None)
            .with_named_provider_factory(move |_| Arc::new(named.clone()));
        Engine::open_with_registry(home.path().into(), providers, root.path().into())
    };
    let engine = open();
    let relative = engine.dispatch(Command::AddProviderProfile {
        command_id: "relative".into(),
        config: profile_config("relative", std::path::Path::new("not-absolute")),
    });
    assert!(!relative.accepted && relative.error.unwrap().contains("absolute"));
    let add = Command::AddProviderProfile {
        command_id: "add".into(),
        config: profile_config("Personal", home.path()),
    };
    let added = engine.dispatch(add.clone());
    assert!(added.accepted, "{added:?}");
    assert_eq!(engine.dispatch(add.clone()), added);
    let saved = active_profiles(&engine).pop().unwrap();
    assert_eq!(
        added.provider_profile_id.as_deref(),
        Some(saved.id.as_str())
    );
    named_check_version(&engine, &saved.provider_instance, "same-version").await;
    let duplicate = engine.dispatch(Command::AddProviderProfile {
        command_id: "duplicate".into(),
        config: profile_config(" personal ", home.path()),
    });
    assert!(!duplicate.accepted && duplicate.error.unwrap().contains("name"));
    const KEY: &str = "bytebite-code.providerProfiles";
    for command in [
        Command::SaveSetting {
            command_id: "generic-save".into(),
            setting: Setting {
                key: KEY.into(),
                value: serde_json::Value::Null,
            },
        },
        Command::ClearSetting {
            command_id: "generic-clear".into(),
            key: KEY.into(),
        },
    ] {
        assert!(!engine.dispatch(command).accepted);
    }
    assert!(
        engine
            .read_settings()
            .unwrap()
            .settings
            .iter()
            .all(|setting| setting.key != KEY)
    );
    let db = rusqlite::Connection::open(root.path().join("history.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER reject_edit BEFORE INSERT ON receipts WHEN NEW.command_id='edit'
         BEGIN SELECT RAISE(ABORT, 'injected receipt failure'); END;",
    )
    .unwrap();
    let edit = profile_config("Renamed", home.path());
    let rejected = edit_profile(&engine, "edit", &saved, edit.clone());
    assert!(!rejected.accepted && rejected.provider_profile_id.is_none());
    assert_eq!(
        active_profiles(&engine).as_slice(),
        std::slice::from_ref(&saved)
    );
    engine.shutdown().await;
    drop(engine);
    db.execute_batch("DROP TRIGGER reject_edit").unwrap();
    drop(db);

    let engine = open();
    assert_eq!(
        active_profiles(&engine).as_slice(),
        std::slice::from_ref(&saved)
    );
    assert_eq!(engine.dispatch(add), added);
    let edited = edit_profile(&engine, "edit", &saved, edit);
    assert!(edited.accepted, "{edited:?}");
    let renamed = active_profiles(&engine).pop().unwrap();
    assert_eq!(renamed.id, saved.id);
    assert_eq!(renamed.provider_instance, saved.provider_instance);
    assert_ne!(renamed.revision, saved.revision);
    let before = engine.subscribe().snapshot;
    let unchanged = edit_profile(
        &engine,
        "unchanged",
        &renamed,
        profile_config("Renamed", home.path()),
    );
    assert!(unchanged.accepted);
    let after = engine.subscribe().snapshot;
    assert_eq!(before.provider_profiles, after.provider_profiles);
    let stale = edit_profile(
        &engine,
        "stale",
        &saved,
        profile_config("Stale", home.path()),
    );
    assert!(!stale.accepted && stale.error.unwrap().contains("changed"));
    named_check_version(&engine, &renamed.provider_instance, "same-version").await;
    engine.shutdown().await;
}

#[tokio::test]
async fn named_profile_rebind_keeps_saved_conversations_and_reaping_on_the_original_binding() {
    let root = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let replacement_home = tempfile::tempdir().unwrap();
    let original = Peer {
        requires_setup: true,
        ..Peer::new("named")
    };
    let replacement = Peer {
        requires_setup: true,
        ..Peer::new("replacement")
    };
    let builtin = Peer::new("builtin");
    let open = || {
        let original = original.clone();
        let replacement = replacement.clone();
        let original_home = bytebite_code_contracts::path_spelling::canonical(home.path()).unwrap();
        let providers =
            registry("default", &builtin, None).with_named_provider_factory(move |profile| {
                assert_eq!(profile.driver, ProviderDriver::Codex);
                if std::path::Path::new(&profile.config_home) == original_home {
                    Arc::new(original.clone())
                } else {
                    Arc::new(replacement.clone())
                }
            });
        Engine::open_with_registry(work.path().into(), providers, root.path().into())
    };
    let engine = open();
    assert!(
        engine
            .dispatch(Command::AddProviderProfile {
                command_id: "add".into(),
                config: profile_config("Named", home.path()),
            })
            .accepted
    );
    let profile = active_profiles(&engine).pop().unwrap();
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "select".into(),
                provider_instance: profile.provider_instance.clone(),
            })
            .accepted
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| draft.selection.is_some())
    })
    .await;
    let before_start = LocalTarget::remove_provider(
        &engine.subscribe().snapshot.epoch,
        &profile.provider_instance,
        Default::default(),
    );
    let created = start(&engine, "named-start");
    assert!(created.accepted, "{created:?}");
    let session = created.session_id.unwrap();
    settled(&engine, &session, 1).await;
    wait(|| {
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    })
    .await;

    let stale = engine.dispatch_current(
        Command::RemoveProviderProfile {
            command_id: "remove-before-first-session".into(),
            profile_id: profile.id.clone(),
            expected_revision: profile.revision.clone(),
        },
        &before_start,
    );
    assert!(!stale.accepted, "a queued removal retired the new Session");
    assert_eq!(active_profiles(&engine), vec![profile.clone()]);

    let renamed = edit_profile(
        &engine,
        "rename",
        &profile,
        profile_config("Renamed", home.path()),
    );
    assert!(renamed.accepted, "{renamed:?}");
    named_check_version(&engine, &profile.provider_instance, "same-version").await;
    assert!(send(&engine, "same-directory", &session).accepted);
    settled(&engine, &session, 2).await;
    assert_eq!(
        original.runs.lock().unwrap()[1]
            .conversation_reference
            .as_deref(),
        Some("named-conversation")
    );
    assert!(
        engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    assert!(enqueue(&engine, "queue", &session, "named").accepted);

    let renamed = active_profiles(&engine).pop().unwrap();
    let revised = edit_profile(
        &engine,
        "rebind",
        &renamed,
        profile_config("New directory", replacement_home.path()),
    );
    assert!(revised.accepted, "{revised:?}");
    let newer = active_profiles(&engine).pop().unwrap();
    assert_eq!(newer.id, renamed.id);
    assert_ne!(newer.provider_instance, renamed.provider_instance);
    let old = engine.read_session_control(&session).unwrap().summary;
    assert_eq!(old.provider_instance, profile.provider_instance);
    assert!(old.continuation_unavailable_reason.is_some());
    assert!(old.queue.paused);
    assert_eq!(old.queue.entries.len(), 1);
    assert!(
        !engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume-retired".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    assert!(
        !engine
            .dispatch(Command::Configure {
                command_id: "select-missing-workspace".into(),
                workspace: work.path().to_string_lossy().into_owned(),
                model: None,
                effort: None,
                project_id: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );

    let removed = engine.dispatch_current(
        Command::RemoveProviderProfile {
            command_id: "remove".into(),
            profile_id: newer.id.clone(),
            expected_revision: newer.revision.clone(),
        },
        &LocalTarget::remove_provider(
            &engine.subscribe().snapshot.epoch,
            &newer.provider_instance,
            Default::default(),
        ),
    );
    assert!(removed.accepted, "{removed:?}");
    assert!(active_profiles(&engine).is_empty());
    engine.shutdown().await;
    drop(engine);

    let db = rusqlite::Connection::open(root.path().join("history.sqlite3")).unwrap();
    for (id, token, instance) in [
        ("runtime-old", "original-token", &profile.provider_instance),
        (
            "runtime-replacement",
            "replacement-token",
            &newer.provider_instance,
        ),
    ] {
        db.execute(
            "INSERT INTO owned_runtimes(id,token,provider_instance) VALUES(?1,?2,?3)",
            rusqlite::params![id, token, instance],
        )
        .unwrap();
    }
    drop(db);
    let engine = open();
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    assert_eq!(*original.reaped.lock().unwrap(), ["original-token"]);
    assert_eq!(*replacement.reaped.lock().unwrap(), ["replacement-token"]);
    assert!(builtin.reaped.lock().unwrap().is_empty());
    let old = engine.detail(&session).unwrap().session;
    assert!(old.queue.paused);
    let removed = engine.dispatch(Command::RemoveQueuedMessage {
        command_id: "remove-retired-message".into(),
        session_id: session.clone(),
        message_id: old.queue.entries[0].id.clone(),
    });
    assert!(removed.accepted, "{removed:?}");
    let refused = send(&engine, "no-substitution", &session);
    assert!(!refused.accepted && refused.error.unwrap().contains("instance is unavailable"));
    assert_eq!(original.runs.lock().unwrap().len(), 2);
    assert!(replacement.runs.lock().unwrap().is_empty());
    assert!(builtin.runs.lock().unwrap().is_empty());
    engine.shutdown().await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn named_profile_edit_fences_stale_checks_and_admission_and_rejects_a_substituted_home() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let replacement_home = root.path().join("replacement");
    std::fs::create_dir(&home).unwrap();
    std::fs::create_dir(&replacement_home).unwrap();
    let initial = Peer {
        requires_setup: true,
        version: "initial",
        ..Peer::new("named")
    };
    let blocked = Peer {
        requires_setup: true,
        version: "stale",
        inspect_gate: Some(Arc::new(tokio::sync::Notify::new())),
        admission_gate: Some((
            Arc::new(tokio::sync::Notify::new()),
            Arc::new(tokio::sync::Notify::new()),
        )),
        ..Peer::new("named")
    };
    let current = Peer {
        requires_setup: true,
        version: "current",
        ..Peer::new("named")
    };
    let factory_initial = initial.clone();
    let factory_blocked = blocked.clone();
    let factory_current = current.clone();
    let providers = registry("default", &Peer::new("legacy"), None).with_named_provider_factory(
        move |profile| match profile.executable_path.as_deref() {
            Some("/blocked") => Arc::new(factory_blocked.clone()),
            Some("/current") => Arc::new(factory_current.clone()),
            _ => Arc::new(factory_initial.clone()),
        },
    );
    let engine = Engine::new_with_registry(root.path().into(), providers);
    let config = profile_config("Named", &home);
    assert!(
        engine
            .dispatch(Command::AddProviderProfile {
                command_id: "add".into(),
                config: config.clone(),
            })
            .accepted
    );
    let profile = active_profiles(&engine).pop().unwrap();
    assert!(
        engine
            .dispatch(Command::SelectProvider {
                command_id: "select".into(),
                provider_instance: profile.provider_instance.clone(),
            })
            .accepted
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| draft.selection.is_some())
    })
    .await;
    let session = start(&engine, "start").session_id.unwrap();
    settled(&engine, &session, 1).await;
    wait(|| {
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    })
    .await;

    let blocked_config = ProviderProfileConfig {
        executable_path: Some("/blocked".into()),
        ..config.clone()
    };
    assert!(edit_profile(&engine, "block", &profile, blocked_config).accepted);
    let first_edit = active_profiles(&engine).pop().unwrap();
    let pending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = session.clone();
        move || send(&engine, "old-admission", &session)
    });
    let (started, release) = blocked.admission_gate.as_ref().unwrap();
    timeout(Duration::from_secs(5), started.notified())
        .await
        .unwrap();
    let current_config = ProviderProfileConfig {
        executable_path: Some("/current".into()),
        ..config
    };
    let edit = edit_profile(&engine, "current", &first_edit, current_config);
    blocked.inspect_gate.as_ref().unwrap().notify_one();
    release.notify_one();
    assert!(edit.accepted, "{edit:?}");
    let stale = pending.await.unwrap();
    assert!(!stale.accepted && stale.error.unwrap().contains("profile changed"));
    assert!(blocked.runs.lock().unwrap().is_empty());
    named_check_version(&engine, &profile.provider_instance, "current").await;
    assert!(send(&engine, "fresh-admission", &session).accepted);
    settled(&engine, &session, 2).await;
    wait(|| {
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    })
    .await;
    assert_eq!(
        current.runs.lock().unwrap()[0]
            .conversation_reference
            .as_deref(),
        Some("named-conversation")
    );

    std::fs::remove_dir(&home).unwrap();
    std::os::unix::fs::symlink(&replacement_home, &home).unwrap();
    assert!(!send(&engine, "substituted-home", &session).accepted);
    let recheck = engine.dispatch(Command::RecheckProvider {
        command_id: "recheck-substituted-home".into(),
        provider_instance: profile.provider_instance.clone(),
    });
    assert!(recheck.accepted, "{recheck:?}");
    // The check reads the profile folder in its own job, off the engine lock.
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| {
                check.provider_instance == profile.provider_instance
                    && check.availability.is_none()
                    && check
                        .error
                        .as_deref()
                        .is_some_and(|error| error.contains("directory"))
            })
    })
    .await;
    assert_eq!(current.runs.lock().unwrap().len(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn legacy_builtin_session_binds_once_and_restores_only_in_its_original_directory() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let first_home = tempfile::tempdir().unwrap();
    let second_home = tempfile::tempdir().unwrap();
    let open = |home: Option<PathBuf>| {
        let mut peer = Peer::new("Codex");
        peer.config_home = home;
        Engine::open_with_registry(
            workspace.path().into(),
            registry("default", &peer, None),
            directory.path().into(),
        )
    };
    let engine = open(None);
    let session = start(&engine, "legacy").session_id.unwrap();
    settled(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);

    let original = first_home.path().to_owned();
    let engine = open(Some(original.clone()));
    assert_eq!(
        engine.subscribe().snapshot.sessions[0]
            .provider_config_home
            .as_ref(),
        Some(&original)
    );
    assert!(send(&engine, "after-upgrade", &session).accepted);
    settled(&engine, &session, 2).await;
    engine.shutdown().await;
    drop(engine);

    let other = second_home.path().to_owned();
    let engine = open(Some(other.clone()));
    let saved = &engine.subscribe().snapshot.sessions[0];
    assert_eq!(saved.provider_config_home.as_ref(), Some(&original));
    assert!(
        saved
            .continuation_unavailable_reason
            .as_ref()
            .unwrap()
            .contains("directory")
    );
    assert!(!send(&engine, "wrong-directory", &session).accepted);
    let new = start(&engine, "new-home").session_id.unwrap();
    settled(&engine, &new, 1).await;
    assert_eq!(
        engine.detail(&new).unwrap().session.provider_config_home,
        Some(other)
    );
    engine.shutdown().await;
    drop(engine);

    let engine = open(Some(original));
    assert!(send(&engine, "restored-directory", &session).accepted);
    settled(&engine, &session, 3).await;
    assert!(!send(&engine, "do-not-rebind-new-session", &new).accepted);
    engine.shutdown().await;
}

fn remove_provider(
    engine: &Engine,
    id: &str,
    instance: &str,
) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::RemoveProvider {
        command_id: id.into(),
        provider_instance: instance.into(),
    })
}
fn restore_provider(
    engine: &Engine,
    id: &str,
    instance: &str,
) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::RestoreProvider {
        command_id: id.into(),
        provider_instance: instance.into(),
    })
}
fn checked_instances(engine: &Engine) -> Vec<String> {
    let mut ids: Vec<_> = engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .map(|check| check.provider_instance)
        .collect();
    ids.sort();
    ids
}

/// GEN-352: a built-in provider leaves the app for good and comes back as itself.
#[tokio::test]
async fn a_removed_built_in_provider_stays_out_after_restart_and_restoring_it_continues_its_sessions()
 {
    let root = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let alpha = Peer {
        requires_setup: true,
        ..Peer::new("alpha")
    };
    let beta = Peer {
        requires_setup: true,
        ..Peer::new("beta")
    };
    let open = || {
        Engine::open_with_registry(
            work.path().into(),
            registry("alpha-id", &alpha, Some(("beta-id", &beta))),
            root.path().into(),
        )
    };
    let engine = open();
    configure_ready(&engine, work.path(), "alpha-id").await;
    let session = start(&engine, "first").session_id.unwrap();
    settled(&engine, &session, 1).await;
    assert!(
        engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    assert!(enqueue(&engine, "queue", &session, "alpha").accepted);

    let pause = engine
        .read_session_control(&session)
        .unwrap()
        .summary
        .queue
        .pause_reason;
    assert!(pause.is_some());
    assert!(!remove_provider(&engine, "unknown", "nobody").accepted);
    let epoch = engine.subscribe().snapshot.epoch;
    let removal = |id: &str| Command::RemoveProvider {
        command_id: id.into(),
        provider_instance: "alpha-id".into(),
    };
    // A replaced Session can leave the count unchanged. A reviewed Session
    // leaving the list before admission, however, cannot expand the impact.
    let stale = LocalTarget::remove_provider(&epoch, "alpha-id", ["previous".into()].into());
    assert!(!engine.dispatch_current(removal("stale"), &stale).accepted);
    let current = LocalTarget::remove_provider(
        &epoch,
        "alpha-id",
        [session.clone(), "previous".into()].into(),
    );
    let removed = engine.dispatch_current(removal("remove"), &current);
    assert!(removed.accepted, "{removed:?}");
    let snapshot = engine.subscribe().snapshot;
    assert_eq!(
        snapshot
            .removed_providers
            .iter()
            .map(|entry| (entry.provider_instance.as_str(), entry.provider.as_str()))
            .collect::<Vec<_>>(),
        [("alpha-id", "alpha")]
    );
    assert_eq!(checked_instances(&engine), ["beta-id"]);
    assert!(snapshot.draft.unwrap().error.is_some());
    let blocked = engine.read_session_control(&session).unwrap().summary;
    assert!(
        blocked
            .continuation_unavailable_reason
            .unwrap()
            .contains("Add it back")
    );
    assert!(blocked.queue.paused);
    assert_eq!(blocked.queue.pause_reason, pause);
    for refused in [
        engine.dispatch(Command::SelectProvider {
            command_id: "select-removed".into(),
            provider_instance: "alpha-id".into(),
        }),
        engine.dispatch(Command::ResumeQueue {
            command_id: "resume-removed".into(),
            session_id: session.clone(),
        }),
        start(&engine, "start-removed"),
    ] {
        assert!(!refused.accepted, "{refused:?}");
    }
    // The saved row is private to the provider commands, as the profiles' row is.
    assert!(
        !engine
            .dispatch(Command::ClearSetting {
                command_id: "clear-row".into(),
                key: "bytebite-code.removedProviders".into(),
            })
            .accepted
    );
    engine.shutdown().await;
    drop(engine);

    // Work it left behind is still cleaned up by its own adapter.
    let db = rusqlite::Connection::open(root.path().join("history.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO owned_runtimes(id,token,provider_instance) VALUES('left','left-token','alpha-id')",
        [],
    )
    .unwrap();
    drop(db);
    let engine = open();
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    assert_eq!(*alpha.reaped.lock().unwrap(), ["left-token"]);
    let snapshot = engine.subscribe().snapshot;
    assert_eq!(snapshot.removed_providers.len(), 1);
    assert_eq!(checked_instances(&engine), ["beta-id"]);
    // A new window opens its draft on a provider that is still there.
    assert_eq!(snapshot.draft.unwrap().provider_instance, "beta-id");
    let kept = engine.detail(&session).unwrap().session;
    assert_eq!(kept.turns.len(), 1);
    assert_eq!(kept.queue.entries.len(), 1);

    let restored = restore_provider(&engine, "restore", "alpha-id");
    assert!(restored.accepted, "{restored:?}");
    assert!(engine.subscribe().snapshot.removed_providers.is_empty());
    named_check_version(&engine, "alpha-id", "same-version").await;
    let back = engine.read_session_control(&session).unwrap().summary;
    assert_eq!(back.continuation_unavailable_reason, None);
    assert!(back.queue.paused, "only the user resumes held messages");
    assert_eq!(back.queue.pause_reason, pause);
    assert_eq!(alpha.runs.lock().unwrap().len(), 1);
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    settled(&engine, &session, 2).await;
    assert_eq!(
        alpha.runs.lock().unwrap()[1]
            .conversation_reference
            .as_deref(),
        Some("alpha-conversation")
    );
    assert!(beta.runs.lock().unwrap().is_empty());

    for (id, instance) in [("remove-a", "alpha-id"), ("remove-b", "beta-id")] {
        assert!(remove_provider(&engine, id, instance).accepted);
    }
    engine.shutdown().await;
    drop(engine);
    let engine = open();
    assert!(checked_instances(&engine).is_empty());
    assert!(
        engine
            .subscribe()
            .snapshot
            .draft
            .unwrap()
            .error
            .unwrap()
            .contains("Choose a provider")
    );
    assert!(restore_provider(&engine, "restore-b", "beta-id").accepted);
    assert_eq!(checked_instances(&engine), ["beta-id"]);
    engine.shutdown().await;
}

/// A first Turn that was running when its provider left finishes, and its Session
/// waits only for the provider, not for a conversation it already has.
#[tokio::test]
async fn a_conversation_confirmed_after_its_provider_was_removed_continues_once_it_is_restored() {
    let root = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let confirm = Arc::new(tokio::sync::Notify::new());
    let alpha = Peer {
        confirm_gate: Some(confirm.clone()),
        ..Peer::new("alpha")
    };
    let engine = Engine::open_with_registry(
        work.path().into(),
        registry("alpha-id", &alpha, None),
        root.path().into(),
    );
    let session = start(&engine, "first").session_id.unwrap();
    wait(|| alpha.runs.lock().unwrap().len() == 1).await;
    assert!(enqueue(&engine, "queue", &session, "alpha").accepted);
    assert!(remove_provider(&engine, "remove", "alpha-id").accepted);
    confirm.notify_one();
    settled(&engine, &session, 1).await;
    let reason = |engine: &Engine| {
        engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .continuation_unavailable_reason
    };
    assert!(reason(&engine).unwrap().contains("Add it back"));
    assert!(!send(&engine, "while-removed", &session).accepted);
    assert!(restore_provider(&engine, "restore", "alpha-id").accepted);
    assert_eq!(reason(&engine), None);
    let queue = engine.read_session_control(&session).unwrap().summary.queue;
    assert!(queue.paused);
    assert_eq!(queue.pause_reason, None);
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "after".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    confirm.notify_one();
    settled(&engine, &session, 2).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn removing_codex_prefers_claude_before_antigravity_on_restart() {
    let root = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let open = || {
        let provider = Arc::new(Peer {
            requires_setup: true,
            ..Peer::new("peer")
        });
        let mut providers = ProviderRegistry::new("default", provider.clone()).unwrap();
        for id in ["antigravity", "opencode", "claude"] {
            providers.register(id, provider.clone()).unwrap();
        }
        Engine::open_with_registry(work.path().into(), providers, root.path().into())
    };
    let engine = open();
    assert!(remove_provider(&engine, "remove", "default").accepted);
    engine.shutdown().await;
    drop(engine);
    let engine = open();
    assert_eq!(engine.snapshot().draft.unwrap().provider_instance, "claude");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn renamed_profile_resumes_an_import_after_restart_with_one_transcript_read() {
    import_from_named_profile(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn duplicate_transcript_can_be_imported_only_as_reviewed() {
    import_from_named_profile(true).await;
}

async fn import_from_named_profile(keep_duplicate: bool) {
    use bytebite_code_provider::external_history::{
        Author, ExternalHistory, HistoryError, HistoryMessage, HistoryReader, TranscriptLayout,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    static READS: AtomicUsize = AtomicUsize::new(0);
    fn reader<const COUNT: bool>() -> HistoryReader {
        HistoryReader {
            layout: TranscriptLayout::Codex,
            header: |line, _| {
                Ok(bytebite_code_provider::external_history::HistoryHeader {
                    workspace: Some(
                        String::from_utf8_lossy(line)
                            .split('\t')
                            .next()
                            .unwrap()
                            .into(),
                    ),
                    conversation_id: None,
                })
            },
            decode: |source| {
                if COUNT {
                    READS.fetch_add(1, Ordering::SeqCst);
                }
                let mut transcript = String::new();
                source
                    .input
                    .read_to_string(&mut transcript)
                    .map_err(|_| HistoryError::Malformed)?;
                let mut fields = transcript.split('\t');
                let workspace = fields.next().unwrap();
                Ok(ExternalHistory {
                    settled: true,
                    conversation_id: "4f607aed-bc67-4768-86b7-b598d6ed1cd6".into(),
                    workspace: workspace.into(),
                    title: None,
                    model: Some("model".into()),
                    messages: fields
                        .enumerate()
                        .map(|(index, text)| HistoryMessage {
                            author: if index % 2 == 0 {
                                Author::User
                            } else {
                                Author::Assistant
                            },
                            text: text.into(),
                            timestamp_ms: source.modified_ms,
                        })
                        .collect(),
                    omitted: 0,
                })
            },
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let root = bytebite_code_contracts::path_spelling::canonical(dir.path()).unwrap();
    let home = root.join("home");
    let folder = home.join("sessions/2026/12/11");
    std::fs::create_dir_all(&folder).unwrap();
    let work = root.join("work");
    std::fs::create_dir(&work).unwrap();
    let transcript = folder.join("rollout-original.jsonl");
    let original = format!("{}\toriginal\tanswer", work.display());
    std::fs::write(&transcript, &original).unwrap();
    let open = || {
        let providers = registry("default", &Peer::new("builtin"), None)
            .with_named_provider_factory(move |profile| {
                Arc::new(Peer {
                    history_reader: Some(if keep_duplicate {
                        reader::<false>
                    } else {
                        reader::<true>
                    }),
                    requires_setup: true,
                    config_home: Some(profile.config_home.clone().into()),
                    ..Peer::new("Codex")
                })
            });
        Engine::open_with_registry(work.clone(), providers, root.join("store"))
    };
    let engine = open();
    let project = engine
        .dispatch(Command::AddProject {
            command_id: "project".into(),
            folder: work.to_str().unwrap().into(),
        })
        .project_id
        .unwrap();
    assert!(
        engine
            .dispatch(Command::AddProviderProfile {
                command_id: "add".into(),
                config: profile_config("Original", &home),
            })
            .accepted
    );
    let profile = active_profiles(&engine).pop().unwrap();
    let instance = &profile.provider_instance;
    // A second transcript with the same conversation id makes the first
    // read-only. Removing the older copy must require a new review.
    let duplicate = folder.join("rollout-duplicate.jsonl");
    std::fs::write(&duplicate, &original).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&duplicate)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60))
        .unwrap();
    let restricted = engine
        .preview_external_sessions(&project, instance)
        .unwrap()
        .entries
        .remove(0);
    assert!(!restricted.resumable);
    if keep_duplicate {
        let id = engine
            .import_external_session(&project, instance, &restricted.revision)
            .unwrap();
        let row = engine.read_session_control(&id).unwrap().summary;
        assert!(!row.external_origin.unwrap().resumable);
        assert!(row.provider_conversation_reference.is_none());
        engine.shutdown().await;
        return;
    }
    std::fs::remove_file(duplicate).unwrap();
    assert!(
        engine
            .import_external_session(&project, instance, &restricted.revision)
            .is_err(),
        "a read-only preview must not authorize a resumable import"
    );
    let entry = engine
        .preview_external_sessions(&project, instance)
        .unwrap()
        .entries
        .remove(0);
    // Invalidate the review during the blocking transcript read. A timeout
    // cannot kill the filesystem call, but it must prevent a late commit.
    let before = READS.load(Ordering::SeqCst);
    let cancelled = engine.import_external_session_until_cancelled(
        &project,
        instance,
        &entry.revision,
        &|| READS.load(Ordering::SeqCst) > before,
    );
    assert!(READS.load(Ordering::SeqCst) > before);
    assert!(cancelled.is_err(), "{cancelled:?}");
    assert!(engine.snapshot().sessions.is_empty());

    let session = engine
        .import_external_session(&project, instance, &entry.revision)
        .unwrap();
    assert_eq!(
        engine
            .import_external_session_until_cancelled(&project, instance, &entry.revision, &|| true,)
            .unwrap(),
        session,
        "a committed receipt survives cancellation"
    );
    // Closing the panel while the reader runs must leave the saved prefix
    // intact. A fresh request can still append the entire exchange.
    std::fs::write(&transcript, format!("{original}\tquestion\treply")).unwrap();
    let before = READS.load(Ordering::SeqCst);
    let cancelled = engine.refresh_external_session_until_cancelled(&session, &|| {
        READS.load(Ordering::SeqCst) > before
    });
    assert!(cancelled.is_err(), "{cancelled:?}");
    assert_eq!(engine.detail(&session).unwrap().session.items.len(), 2);
    assert_eq!(engine.refresh_external_session(&session).unwrap(), 2);
    assert!(
        edit_profile(
            &engine,
            "rename",
            &profile,
            profile_config("Renamed", &home)
        )
        .accepted
    );
    engine.shutdown().await;
    drop(engine);
    let engine = open();
    engine.start_provider_checks();
    named_check_version(&engine, instance, "same-version").await;
    let before = READS.load(Ordering::SeqCst);
    let sent = send(&engine, "follow-up", &session);
    assert!(sent.accepted, "{sent:?}");
    assert_eq!(READS.load(Ordering::SeqCst) - before, 1);
    settled(&engine, &session, 3).await;
    engine.shutdown().await;
}
