//! Slash menu catalogs and Skill dispatch (GEN-75): a catalog is read from the
//! provider for one instance and folder and not read again while fresh; a
//! message's Skills are resolved in that catalog and reach the provider with
//! their listed path; a Skill no longer listed, or a hidden command typed by
//! hand, refuses the message before anything starts; a queued message whose
//! Skill disappeared pauses the queue with the Skill named.
use async_trait::async_trait;
use sphyrna_contracts::{
    AttachedMessageTarget, Command, CommandCatalogState, ModelInfo, ProviderAvailability,
    ProviderCapabilities, ProviderCommand, ProviderCommandKind, ProviderCommandSource,
    SkillSelection,
};
use sphyrna_engine::Engine;
use sphyrna_provider::{
    Provider, ProviderDescriptor, RuntimeRegistry,
    protocol::{Outcome, ProviderEvent},
};
use sphyrna_provider_test_support::execution::StartRequest;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::sync::Notify;

#[derive(Clone, Default)]
struct Peer {
    reads: Arc<AtomicU32>,
    entries: Arc<Mutex<Vec<ProviderCommand>>>,
    requests: Arc<Mutex<Vec<StartRequest>>>,
    finish: Arc<Notify>,
}

fn skill(name: &str) -> ProviderCommand {
    ProviderCommand {
        kind: ProviderCommandKind::Skill,
        name: name.into(),
        description: Some("Review the diff".into()),
        argument_hint: None,
        source: ProviderCommandSource::Project,
        plugin: None,
        skill_path: Some(format!("/skills/{name}/SKILL.md")),
        user_invocation_only: false,
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "scripted".into(),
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
            executable: "scripted".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "default".into(),
                label: "default".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
            }],
        })
    }
    fn lists_commands(&self) -> bool {
        true
    }
    async fn read_command_catalog(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Vec<ProviderCommand>, String> {
        self.reads.fetch_add(1, SeqCst);
        Ok(self.entries.lock().unwrap().clone())
    }
    fn message_refusal(&self, text: &str) -> Option<String> {
        text.trim_start()
            .starts_with("/model")
            .then(|| "Choose the model in the composer's model picker.".into())
    }
    async fn open_runtime(
        &self,
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |request, _controls, events| async move {
                let first = request.conversation_reference.is_none();
                self.requests.lock().unwrap().push(request);
                if first {
                    let _ = events.send(ProviderEvent::ConversationConfirmed {
                        reference: "conversation".into(),
                    });
                }
                self.finish.notified().await;
                let _ = events.send(ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                });
                Ok(())
            },
        ))
    }
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..2_000 {
        if ready() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("timed out waiting for {what}");
}

fn selection(instance: &str, workspace: &str, name: &str) -> SkillSelection {
    SkillSelection {
        provider_instance: instance.into(),
        workspace: workspace.into(),
        name: name.into(),
        path: None,
        source: ProviderCommandSource::Project,
        user_invocation_only: false,
    }
}

#[tokio::test]
async fn skills_resolve_in_their_catalog_and_reach_the_provider_with_their_path() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = folder.path().canonicalize().unwrap();
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let engine = Engine::open(
        workspace.clone(),
        Arc::new(peer.clone()),
        folder.path().join("store"),
    );
    engine.start_provider_checks();
    until("the provider check", || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .all(|check| !check.checking && check.availability.is_some())
    })
    .await;
    let snapshot = engine.subscribe().snapshot;
    let instance = snapshot.provider_checks[0].provider_instance.clone();
    let folder_name = snapshot
        .draft
        .as_ref()
        .map(|draft| draft.workspace.clone())
        .unwrap_or_else(|| workspace.to_string_lossy().into());

    // A Skill chosen before the catalog has a list is refused, not sent as text.
    let early = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "early".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: "focus on errors".into(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder_name, "review")]),
    });
    assert!(!early.accepted);
    assert!(peer.requests.lock().unwrap().is_empty());

    let read = |id: &str| {
        engine.dispatch(Command::ReadCommandCatalog {
            command_id: id.into(),
            provider_instance: instance.clone(),
            workspace: folder_name.clone(),
            force: false,
        })
    };
    assert!(read("show").accepted);
    until("the catalog", || {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .iter()
            .any(|catalog| {
                catalog.state == CommandCatalogState::Ready
                    && catalog.entries == vec![skill("review")]
            })
    })
    .await;
    // Shown again while fresh, it is not read again.
    assert!(read("show-again").accepted);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(peer.reads.load(SeqCst), 1);

    // A hidden command typed by hand is refused with the provider's sentence.
    let hidden = engine.dispatch(Command::StartSession {
        command_id: "hidden".into(),
        text: "/model opus".into(),
        expected_draft_revision: None,
    });
    assert_eq!(
        hidden.error.as_deref(),
        Some("Choose the model in the composer's model picker.")
    );

    // A Skill that is not listed is named in the refusal.
    let missing = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "missing".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: String::new(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder_name, "ship")]),
    });
    assert_eq!(
        missing.error.as_deref(),
        Some("ship is no longer available in Codex.")
    );
    assert!(peer.requests.lock().unwrap().is_empty());

    // A Skill chosen in another folder never resolves against this folder's
    // same-named Skill.
    let elsewhere = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "elsewhere".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: String::new(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, "/another/folder", "review")]),
    });
    assert_eq!(
        elsewhere.error.as_deref(),
        Some("review belongs to another provider or folder. Remove it and choose again.")
    );

    // A listed Skill starts the Session and reaches the provider with its path.
    let started = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "start".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: String::new(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder_name, "review")]),
    });
    assert!(started.accepted, "{:?}", started.error);
    until("the first Turn", || {
        !peer.requests.lock().unwrap().is_empty()
    })
    .await;
    let sent = peer.requests.lock().unwrap()[0].skills.clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path.as_deref(), Some("/skills/review/SKILL.md"));
    let session_id = started.session_id.unwrap();

    // Queued behind the running Turn, a message keeps its Skill; once the
    // Skill disappears, the queue pauses at that message with the Skill named.
    let queued = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "queue".into(),
        target: AttachedMessageTarget::Queue {
            session_id: session_id.clone(),
            model_selection: engine.subscribe().snapshot.sessions[0]
                .latest_model_selection
                .clone(),
        },
        text: "again".into(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder_name, "review")]),
    });
    assert!(queued.accepted, "{:?}", queued.error);
    // An edit may replace the Skills, but only with this Session's own.
    let message_id = engine.subscribe().snapshot.sessions[0].queue.entries[0]
        .id
        .clone();
    let edited = engine.dispatch(Command::EditQueuedMessage {
        command_id: "edit-elsewhere".into(),
        session_id: session_id.clone(),
        message_id,
        text: "again".into(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, "/another/folder", "review")]),
    });
    assert_eq!(
        edited.error.as_deref(),
        Some("review belongs to another provider or folder. Remove it and choose again.")
    );
    *peer.entries.lock().unwrap() = vec![];
    assert!(
        engine
            .dispatch(Command::ReadCommandCatalog {
                command_id: "retry".into(),
                provider_instance: instance.clone(),
                workspace: folder_name.clone(),
                force: true,
            })
            .accepted
    );
    until("the emptied catalog", || {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .iter()
            .any(|catalog| catalog.entries.is_empty() && !catalog.refreshing)
    })
    .await;
    peer.finish.notify_one();
    until("the paused queue", || {
        engine.subscribe().snapshot.sessions.iter().any(|session| {
            session.queue.paused
                && session.queue.pause_reason.as_deref()
                    == Some("review is no longer available in Codex.")
        })
    })
    .await;
    assert_eq!(peer.requests.lock().unwrap().len(), 1);
    let queue = &engine.subscribe().snapshot.sessions[0].queue;
    assert_eq!(queue.entries[0].skills.as_ref().unwrap()[0].name, "review");
    engine.shutdown().await;
}
