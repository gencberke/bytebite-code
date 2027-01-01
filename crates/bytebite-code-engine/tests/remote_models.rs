//! Host model catalog and next-turn selection through the public Remote API.
use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, HiddenModels, ModelInfo, ModelMode, ModelSelection, ProviderAvailability,
    ProviderCapabilities, RemoteAgentCall, RemoteAgentReply, RemoteModelCatalog, RemoteSendStatus,
    TurnStatus,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{
    Provider, ProviderDescriptor, RuntimeLaunch, RuntimeRegistry,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use tempfile::TempDir;
use tokio::{
    sync::mpsc,
    time::{Duration, sleep, timeout},
};

const PHONE: &str = "account/host/phone";

type ReceivedFiles = Vec<(String, Vec<u8>)>;

#[derive(Clone)]
struct Peer {
    inspected: Arc<AtomicU64>,
    files: Arc<std::sync::Mutex<ReceivedFiles>>,
    release: Arc<tokio::sync::Notify>,
    large: Arc<AtomicBool>,
}

impl Default for Peer {
    fn default() -> Self {
        Self {
            inspected: Arc::new(AtomicU64::new(0)),
            files: Default::default(),
            release: Default::default(),
            large: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn model(
    id: &str,
    label: &str,
    efforts: &[&str],
    default_effort: &str,
    is_default: bool,
) -> ModelInfo {
    ModelInfo {
        id: id.into(),
        label: label.into(),
        efforts: efforts.iter().map(|effort| (*effort).into()).collect(),
        default_effort: default_effort.into(),
        is_default,
        modes: vec![],
        source: None,
    }
}

/// A real provider check and a scripted Turn; no external process or model.
#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Test provider".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                attachments: true,
                ..Default::default()
            },
        }
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        self.inspected.fetch_add(1, Ordering::SeqCst);
        let mut models = vec![
            model("model-a", "Model A", &["low", "high"], "low", true),
            model("model-b", "Model B", &[], "", false),
        ];
        if self.large.load(Ordering::SeqCst) {
            models.push(model(
                "path-model",
                "/Users/private/secret-model",
                &["low", "high"],
                "low",
                false,
            ));
            models.push(model("/Users/private/bin", "Hidden path", &[], "", false));
            let long_label = format!("Long {}", "x".repeat(240));
            for index in 0..70 {
                models.push(model(
                    &format!("model-{index}"),
                    &long_label,
                    &[
                        "e0", "e1", "e2", "e3", "e4", "e5", "e6", "e7", "e8", "e9", "e10", "e11",
                        "e12", "e13", "e14", "e15", "e16", "e17", "e18", "e19",
                    ],
                    "e0",
                    false,
                ));
            }
        }
        Ok(ProviderAvailability {
            executable: "/Users/private/bin/test-provider".into(),
            version: "1.0.0".into(),
            compatibility: Default::default(),
            title_unavailable_reason: Some("private host detail".into()),
            models,
        })
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        let received = self.files.clone();
        let release = self.release.clone();
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, _, events| async move {
                    for file in request.attachments {
                        use bytebite_code_provider::attached_input::PreparedAttachment::*;
                        let (name, data) = match file {
                            File { name, path, .. } => (name, std::fs::read(path).unwrap()),
                            Image { name, bytes, .. } => (name, bytes),
                        };
                        received.lock().unwrap().push((name, data));
                    }
                    if request.text == "Wait for the queue" {
                        release.notified().await;
                    }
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

struct Fixture {
    root: TempDir,
    workspace: PathBuf,
    store: PathBuf,
    engine: Engine,
    provider: Peer,
    session: String,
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

async fn fixture_with(large: bool) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let store = root.path().join("store");
    let provider = Peer::default();
    provider.large.store(large, Ordering::SeqCst);
    let engine = Engine::open(workspace.clone(), Arc::new(provider.clone()), store.clone());
    engine.start_provider_checks();
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| draft.selection.is_some())
    })
    .await;
    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(start.accepted, "{start:?}");
    let session = start.session_id.unwrap();
    wait(|| {
        engine.read_session_control(&session).is_ok_and(|control| {
            control
                .latest_turn
                .is_some_and(|turn| turn.status == TurnStatus::Completed)
        })
    })
    .await;
    Fixture {
        root,
        workspace,
        store,
        engine,
        provider,
        session,
    }
}

impl Fixture {
    fn instance(&self) -> String {
        let control = self.engine.read_session_control(&self.session).unwrap();
        control.summary.provider_instance
    }
}

async fn fixture() -> Fixture {
    fixture_with(false).await
}

async fn read_catalog(engine: &Engine, session: &str) -> RemoteModelCatalog {
    let reply = engine
        .remote_call(
            PHONE,
            "account",
            RemoteAgentCall::Models {
                session_id: session.into(),
            },
        )
        .await
        .unwrap();
    let RemoteAgentReply::Models { catalog } = reply else {
        panic!("missing model catalog");
    };
    *catalog
}

async fn select(
    engine: &Engine,
    session: &str,
    revision: &str,
    intent: &str,
    selection: ModelSelection,
) -> Result<RemoteAgentReply, String> {
    engine
        .remote_call(
            PHONE,
            "account",
            RemoteAgentCall::SetModel {
                session_id: session.into(),
                revision: revision.into(),
                intent_id: intent.into(),
                selection,
            },
        )
        .await
}

fn pick(provider: &str, model: &str, effort: Option<&str>) -> ModelSelection {
    ModelSelection {
        provider: provider.into(),
        model: model.into(),
        effort: effort.map(str::to_owned),
        modes: vec![],
    }
}

async fn refusal(
    engine: &Engine,
    session: &str,
    revision: &str,
    intent: &str,
    selection: ModelSelection,
) -> String {
    match select(engine, session, revision, intent, selection).await {
        Err(error) => error,
        Ok(reply) => panic!("unexpected reply: {reply:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn catalog_is_bounded_sanitized_and_never_runs_a_provider_check() {
    let f = fixture_with(true).await;
    let before = f.provider.inspected.load(Ordering::SeqCst);
    let reply = f
        .engine
        .remote_call(
            PHONE,
            "account",
            RemoteAgentCall::Models {
                session_id: f.session.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(f.provider.inspected.load(Ordering::SeqCst), before);
    let wire = serde_json::to_string(&reply).unwrap();
    assert!(!wire.contains("providerInstance"));
    assert!(!wire.contains("executable"));
    assert!(!wire.contains("private host detail"));
    assert!(!wire.contains("/Users/private"));
    assert!(!wire.contains(f.workspace.to_str().unwrap()));
    assert!(wire.len() <= 960 * 1024);
    let RemoteAgentReply::Models { catalog } = reply else {
        panic!("missing model catalog");
    };
    assert_eq!(catalog.session_id, f.session);
    assert!(catalog.truncated);
    assert_eq!(catalog.models.len(), 48);
    assert!(
        !catalog
            .models
            .iter()
            .any(|model| model.id.contains("/Users"))
    );
    let sanitized = catalog
        .models
        .iter()
        .find(|model| model.id == "path-model")
        .unwrap();
    assert_eq!(sanitized.label, "secret-model");
    assert!(catalog.models.iter().all(|model| model.efforts.len() <= 16));
    assert!(
        catalog
            .models
            .iter()
            .all(|model| model.label.chars().count() <= 160)
    );

    let fresh = fixture().await;
    let catalog = read_catalog(&fresh.engine, &fresh.session).await;
    assert!(catalog.editable);
    assert_eq!(catalog.reason, None);
    assert_eq!(catalog.selection.provider, "Test provider");
    assert_eq!(catalog.selection.model, "model-a");
    assert_eq!(catalog.selection.effort.as_deref(), Some("low"));
    assert_eq!(catalog.models[0].id, "model-a");
    assert_eq!(catalog.models[0].efforts, ["low", "high"]);
    assert_eq!(catalog.models[0].default_effort.as_deref(), Some("low"));
    assert!(catalog.models[0].is_default);
    assert_eq!(catalog.models[1].id, "model-b");
    assert!(catalog.models[1].efforts.is_empty());
    assert_eq!(catalog.models[1].default_effort, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn launch_choices_bind_the_new_session_only_and_require_explicit_management() {
    let f = fixture().await;
    let source = read_catalog(&f.engine, &f.session).await;
    let command = |intent: &str, selection| RemoteAgentCall::Start {
        harness_revision: None,
        files: None,
        session_id: f.session.clone(),
        revision: source.revision.clone(),
        intent_id: intent.into(),
        text: "Start with this model once".into(),
        selection,
    };
    let original = command("classic", None);
    assert!(!original.requires_session_controls());
    assert!(
        serde_json::to_value(&original)
            .unwrap()
            .get("selection")
            .is_none()
    );
    let launch = |intent: &str, choice| {
        f.engine
            .remote_call(PHONE, "account", command(intent, Some(choice)))
    };
    for (intent, invalid) in [
        ("provider", pick("Other", "model-b", None)),
        ("model", pick("Test provider", "missing", None)),
        ("effort", pick("Test provider", "model-b", Some("high"))),
    ] {
        assert!(matches!(
            launch(intent, invalid).await.unwrap(),
            RemoteAgentReply::Receipt {
                status: RemoteSendStatus::Refused,
                ..
            }
        ));
    }
    // Hiding a model takes it from the offer, never from a choice already made.
    let hidden = HiddenModels {
        models: ["model-b".to_owned()].into(),
        ..Default::default()
    };
    let hide = f.engine.dispatch(Command::SaveSetting {
        command_id: "hide".into(),
        setting: hidden.setting(&f.instance()),
    });
    assert!(hide.accepted, "{hide:?}");
    let offer = read_catalog(&f.engine, &f.session).await;
    assert_eq!(offer.revision, source.revision);
    assert!(offer.models.iter().all(|model| model.id != "model-b"));
    assert_eq!(offer.hidden_models[0].id, "model-b");
    // A mode sent along is a copy of the source's, which stays there.
    let copied = ModelSelection {
        modes: vec![ModelMode::Fast],
        ..pick("Test provider", "model-a", Some("low"))
    };
    let RemoteAgentReply::Receipt {
        session_id: Some(id),
        ..
    } = launch("copied", copied).await.unwrap()
    else {
        panic!("a copied mode refused the launch");
    };
    let started = f.engine.read_session_control(&id).unwrap().summary;
    assert!(started.latest_model_selection.modes.is_empty());
    let selected = pick("Test provider", "model-b", None);
    assert!(command("chosen", Some(selected.clone())).requires_session_controls());
    let first = launch("chosen", selected.clone()).await.unwrap();
    let RemoteAgentReply::Receipt {
        status: RemoteSendStatus::Admitted,
        session_id: Some(id),
        ..
    } = first
    else {
        panic!("remote launch failed: {first:?}");
    };
    assert_ne!(id, f.session);
    assert_eq!(
        f.engine
            .read_session_control(&id)
            .unwrap()
            .summary
            .latest_model_selection,
        selected
    );
    assert_eq!(
        read_catalog(&f.engine, &f.session).await.selection,
        source.selection
    );
    assert!(matches!(
        launch("chosen", selected).await.unwrap(),
        RemoteAgentReply::Receipt { status: RemoteSendStatus::Admitted, session_id: Some(replay), .. } if replay == id
    ));
    assert!(matches!(
        launch("chosen", source.selection.clone()).await.unwrap(),
        RemoteAgentReply::Receipt {
            status: RemoteSendStatus::Conflict,
            ..
        }
    ));
    assert_eq!(f.engine.subscribe().snapshot.sessions.len(), 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_changes_only_the_next_turn_and_returns_a_refreshed_revision() {
    let f = fixture().await;
    let catalog = read_catalog(&f.engine, &f.session).await;
    let draft_before = f.engine.subscribe().snapshot.draft;
    let control_before = f.engine.read_session_control(&f.session).unwrap();
    let work_modes_before = control_before.summary.next_work_modes.clone();
    let instance_before = control_before.summary.provider_instance.clone();
    let provider_before = control_before.summary.provider.clone();
    let before = control_before.latest_turn.unwrap();
    let reply = select(
        &f.engine,
        &f.session,
        &catalog.revision,
        "model-change",
        pick("Test provider", "model-b", None),
    )
    .await
    .unwrap();
    assert!(matches!(reply, RemoteAgentReply::Accepted));
    assert_eq!(
        refusal(
            &f.engine,
            &f.session,
            &catalog.revision,
            "wrong-provider",
            pick("Another provider", "model-a", None),
        )
        .await,
        "Choose an available model and reasoning effort for this session."
    );
    assert_eq!(
        refusal(
            &f.engine,
            &f.session,
            &read_catalog(&f.engine, &f.session).await.revision,
            "wrong-effort",
            pick("Test provider", "model-b", Some("high")),
        )
        .await,
        "Choose an available model and reasoning effort for this session."
    );
    let control = f.engine.read_session_control(&f.session).unwrap();
    assert_eq!(
        control.summary.next_model_selection,
        Some(pick("Test provider", "model-b", None))
    );
    assert_eq!(control.summary.next_work_modes, work_modes_before);
    assert_eq!(control.summary.provider_instance, instance_before);
    assert_eq!(control.summary.provider, provider_before);
    assert_eq!(f.engine.subscribe().snapshot.draft, draft_before);
    let latest_after = f
        .engine
        .read_session_control(&f.session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_eq!(latest_after.model_id, before.model_id);
    assert_eq!(latest_after.model_effort, before.model_effort);
    let refreshed = read_catalog(&f.engine, &f.session).await;
    assert_ne!(refreshed.revision, catalog.revision);
    assert_eq!(refreshed.selection, pick("Test provider", "model-b", None));
    assert_eq!(
        refusal(
            &f.engine,
            &f.session,
            &catalog.revision,
            "stale-revision",
            pick("Test provider", "model-a", None),
        )
        .await,
        "State changed. Refresh before trying again."
    );
    select(
        &f.engine,
        &f.session,
        &refreshed.revision,
        "effort-change",
        pick("Test provider", "model-a", Some("high")),
    )
    .await
    .unwrap();
    let after = read_catalog(&f.engine, &f.session).await;
    assert_eq!(
        after.selection,
        pick("Test provider", "model-a", Some("high"))
    );
    assert_eq!(
        f.engine
            .read_session_control(&f.session)
            .unwrap()
            .summary
            .next_work_modes,
        work_modes_before
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn duplicate_intents_archives_rechecks_and_binding_changes_fail_closed() {
    let f = fixture().await;
    let first = read_catalog(&f.engine, &f.session).await;
    select(
        &f.engine,
        &f.session,
        &first.revision,
        "dup",
        pick("Test provider", "model-b", None),
    )
    .await
    .unwrap();
    let second = read_catalog(&f.engine, &f.session).await;
    assert_eq!(second.selection, pick("Test provider", "model-b", None));
    // An exact retry answers Accepted after the revision moved on, and does
    // not apply anything a second time.
    assert!(matches!(
        select(
            &f.engine,
            &f.session,
            &first.revision,
            "dup",
            pick("Test provider", "model-b", None),
        )
        .await
        .unwrap(),
        RemoteAgentReply::Accepted
    ));
    select(
        &f.engine,
        &f.session,
        &second.revision,
        "later",
        pick("Test provider", "model-a", Some("high")),
    )
    .await
    .unwrap();
    let third = read_catalog(&f.engine, &f.session).await;
    assert_eq!(
        third.selection,
        pick("Test provider", "model-a", Some("high"))
    );
    // A delayed duplicate of older intent "dup" never reverts the newer choice.
    assert!(matches!(
        select(
            &f.engine,
            &f.session,
            &first.revision,
            "dup",
            pick("Test provider", "model-b", None),
        )
        .await
        .unwrap(),
        RemoteAgentReply::Accepted
    ));
    assert_eq!(
        read_catalog(&f.engine, &f.session).await.selection,
        pick("Test provider", "model-a", Some("high"))
    );
    assert_eq!(
        refusal(
            &f.engine,
            &f.session,
            &third.revision,
            "dup",
            pick("Test provider", "model-b", None),
        )
        .await,
        "This command ID was already used for a different change."
    );

    // Refreshing the provider catalog changes its revision and the old target
    // is stale until the client reads Models again.
    let checks_before = f.engine.subscribe().snapshot.provider_checks;
    let inspected = f.provider.inspected.load(Ordering::SeqCst);
    let recheck = f.engine.dispatch(Command::RecheckProvider {
        command_id: "recheck".into(),
        provider_instance: "default".into(),
    });
    assert!(recheck.accepted, "{recheck:?}");
    wait(|| {
        f.provider.inspected.load(Ordering::SeqCst) > inspected
            && f.engine
                .subscribe()
                .snapshot
                .provider_checks
                .iter()
                .any(|check| {
                    check.provider_instance == "default"
                        && !check.checking
                        && check.availability.is_some()
                        && check.catalog_revision
                            != checks_before
                                .iter()
                                .find(|prior| prior.provider_instance == "default")
                                .and_then(|prior| prior.catalog_revision.clone())
                })
    })
    .await;
    let refreshed = read_catalog(&f.engine, &f.session).await;
    assert_ne!(refreshed.revision, third.revision);
    assert_eq!(
        refusal(
            &f.engine,
            &f.session,
            &third.revision,
            "old-catalog",
            pick("Test provider", "model-b", None),
        )
        .await,
        "State changed. Refresh before trying again."
    );
    select(
        &f.engine,
        &f.session,
        &refreshed.revision,
        "new-catalog",
        pick("Test provider", "model-b", None),
    )
    .await
    .unwrap();
    let current = read_catalog(&f.engine, &f.session).await;
    assert_eq!(current.selection, pick("Test provider", "model-b", None));

    // Archiving makes the catalog read-only and refuses selection changes.
    let archive = f.engine.dispatch(Command::ArchiveSession {
        command_id: "archive".into(),
        session_id: f.session.clone(),
    });
    assert!(archive.accepted, "{archive:?}");
    let archived = read_catalog(&f.engine, &f.session).await;
    assert!(!archived.editable);
    assert_eq!(
        archived.reason.as_deref(),
        Some("Archived sessions are read-only.")
    );
    assert_eq!(
        refusal(
            &f.engine,
            &f.session,
            &archived.revision,
            "archived-change",
            pick("Test provider", "model-a", None),
        )
        .await,
        "Archived sessions are read-only."
    );
    assert_eq!(
        f.engine
            .read_session_control(&f.session)
            .unwrap()
            .summary
            .next_model_selection,
        Some(pick("Test provider", "model-b", None))
    );

    // A changed or removed provider binding leaves the Session readable but
    // not selectable.
    let g = fixture().await;
    let initial = read_catalog(&g.engine, &g.session).await;
    let remove = g.engine.dispatch(Command::RemoveProvider {
        command_id: "remove".into(),
        provider_instance: "default".into(),
    });
    assert!(remove.accepted, "{remove:?}");
    wait(|| {
        g.engine
            .subscribe()
            .snapshot
            .removed_providers
            .iter()
            .any(|removed| removed.provider_instance == "default")
    })
    .await;
    let removed = read_catalog(&g.engine, &g.session).await;
    assert!(!removed.editable);
    assert_eq!(
        removed.reason.as_deref(),
        Some("The session's provider changed. Reopen the session.")
    );
    assert_eq!(
        refusal(
            &g.engine,
            &g.session,
            &initial.revision,
            "removed-provider",
            pick("Test provider", "model-b", None),
        )
        .await,
        "State changed. Refresh before trying again."
    );
    assert_eq!(
        refusal(
            &g.engine,
            &g.session,
            &removed.revision,
            "removed-provider-fresh",
            pick("Test provider", "model-b", None),
        )
        .await,
        "The session's provider changed. Reopen the session."
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unchecked_catalog_is_read_without_starting_a_provider_check() {
    let f = fixture().await;
    let workspace = f.workspace.clone();
    let store = f.store.clone();
    let session = f.session.clone();
    let _root = f.root;
    let engine = f.engine;
    engine.shutdown().await;
    drop(engine);
    let provider = Peer::default();
    let engine = Engine::open(workspace, Arc::new(provider.clone()), store);
    assert_eq!(provider.inspected.load(Ordering::SeqCst), 0);
    let catalog = read_catalog(&engine, &session).await;
    assert!(!catalog.editable);
    assert!(catalog.models.is_empty());
    assert_eq!(
        catalog.reason.as_deref(),
        Some("The provider model catalog is unavailable.")
    );
    assert_eq!(
        refusal(
            &engine,
            &session,
            &catalog.revision,
            "unchecked",
            pick("Test provider", "model-a", None),
        )
        .await,
        "The provider model catalog is unavailable."
    );
    assert_eq!(provider.inspected.load(Ordering::SeqCst), 0);
    engine.shutdown().await;
}

#[path = "remote_models/message_files.rs"]
mod message_files;
