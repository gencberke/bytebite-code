//! Slash menu catalogs and Skill dispatch (GEN-75): a catalog is read from the
//! provider for one instance and folder and not read again while fresh; a
//! message's Skills are resolved in that catalog and reach the provider with
//! their listed path; a Skill no longer listed, or a hidden command typed by
//! hand, refuses the message before anything starts; a queued message whose
//! Skill disappeared pauses the queue with the Skill named. A Send or queued
//! message whose catalog has no list starts its read and waits for it, and a
//! list a running Turn reports is kept and wakes queues waiting on it.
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
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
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
    /// The provider lists nothing (its catalog is Unsupported).
    unlisted: Arc<AtomicBool>,
    /// The provider check fails, as when signed out.
    failing: Arc<AtomicBool>,
    /// While set, a read takes its list and then waits here before answering.
    read_gate: Arc<Mutex<Option<Arc<Notify>>>>,
    /// Skill paths lie in the folder that was read.
    per_folder: Arc<AtomicBool>,
    /// Reads fail, as when the provider cannot list.
    failing_reads: Arc<AtomicBool>,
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
        if self.failing.load(SeqCst) {
            return Err("Signed out".into());
        }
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
        !self.unlisted.load(SeqCst)
    }
    async fn read_command_catalog(
        &self,
        workspace: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Vec<ProviderCommand>, String> {
        self.reads.fetch_add(1, SeqCst);
        let mut listed = self.entries.lock().unwrap().clone();
        if self.per_folder.load(SeqCst) {
            for entry in &mut listed {
                entry.skill_path = Some(format!("{}/skills/{}", workspace.display(), entry.name));
            }
        }
        let gate = self.read_gate.lock().unwrap().clone();
        if let Some(gate) = gate {
            gate.notified().await;
        }
        if self.failing_reads.load(SeqCst) {
            return Err("Codex is busy".into());
        }
        Ok(listed)
    }
    /// Like Codex's operations, a command is read only from a message that
    /// is text alone.
    fn message_refusal(&self, text: &str, only_text: bool) -> Option<String> {
        (only_text && text.trim_start().starts_with("/model"))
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
                // A Turn reports the provider's list, or that it went stale.
                let report = if request.text.starts_with("announce") {
                    Some(ProviderEvent::CommandsChanged {
                        entries: Some(self.entries.lock().unwrap().clone()),
                    })
                } else if request.text.starts_with("stale") {
                    Some(ProviderEvent::CommandsChanged { entries: None })
                } else {
                    None
                };
                self.requests.lock().unwrap().push(request);
                // The report goes first: once the conversation shows as
                // confirmed, the engine has taken the report.
                if let Some(report) = report {
                    let _ = events.send(report);
                }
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

    // A Skill chosen before the catalog has a list (a saved draft after a
    // restart) is not sent as text: the Send starts the read and is refused
    // only until the list arrives.
    let early = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "early".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: "focus on errors".into(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder_name, "review")]),
    });
    assert_eq!(
        early.error.as_deref(),
        Some("Reading Codex's Skills. Send again in a moment.")
    );
    assert!(peer.requests.lock().unwrap().is_empty());
    until("the catalog the Send started reading", || {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .iter()
            .any(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    assert_eq!(peer.reads.load(SeqCst), 1);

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
    // With a Skill the text is not read as a command.
    let with_skill = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "with-skill".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: "/model opus".into(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder_name, "ship")]),
    });
    assert_eq!(
        with_skill.error.as_deref(),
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
    // Nor may an edit turn the message into a hidden command.
    let hidden_edit = engine.dispatch(Command::EditQueuedMessage {
        command_id: "edit-hidden".into(),
        session_id: session_id.clone(),
        message_id: engine.subscribe().snapshot.sessions[0].queue.entries[0]
            .id
            .clone(),
        text: "/model opus".into(),
        attachment_ids: vec![],
        skills: Some(vec![]),
    });
    assert_eq!(
        hidden_edit.error.as_deref(),
        Some("Choose the model in the composer's model picker.")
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

struct Started {
    engine: Engine,
    instance: String,
    folder: String,
    _directory: tempfile::TempDir,
}

async fn started(peer: &Peer) -> Started {
    let directory = tempfile::tempdir().unwrap();
    let workspace = directory.path().canonicalize().unwrap();
    let engine = Engine::open(
        workspace.clone(),
        Arc::new(peer.clone()),
        directory.path().join("store"),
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
    let folder = snapshot
        .draft
        .as_ref()
        .map(|draft| draft.workspace.clone())
        .unwrap_or_else(|| workspace.to_string_lossy().into());
    Started {
        engine,
        instance,
        folder,
        _directory: directory,
    }
}

fn start_session(engine: &Engine, id: &str, text: &str) -> String {
    let receipt = engine.dispatch(Command::StartSession {
        command_id: id.into(),
        text: text.into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{:?}", receipt.error);
    receipt.session_id.unwrap()
}

fn queue_with_skill(engine: &Engine, session_id: &str, skill: SkillSelection) {
    let model_selection = engine
        .subscribe()
        .snapshot
        .sessions
        .iter()
        .find(|session| session.id == session_id)
        .unwrap()
        .latest_model_selection
        .clone();
    let queued = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: format!("queue-{session_id}"),
        target: AttachedMessageTarget::Queue {
            session_id: session_id.into(),
            model_selection,
        },
        text: "again".into(),
        attachment_ids: vec![],
        skills: Some(vec![skill]),
    });
    assert!(queued.accepted, "{:?}", queued.error);
}

fn catalog_state(engine: &Engine) -> Option<(CommandCatalogState, Vec<ProviderCommand>, bool)> {
    engine
        .subscribe()
        .snapshot
        .command_catalogs
        .first()
        .map(|catalog| {
            (
                catalog.state.clone(),
                catalog.entries.clone(),
                catalog.refreshing,
            )
        })
}

#[tokio::test]
async fn a_queued_skill_whose_provider_cannot_list_pauses_the_queue() {
    let peer = Peer::default();
    peer.unlisted.store(true, SeqCst);
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let session_id = start_session(&engine, "start", "first");
    until("the first Turn", || {
        peer.requests.lock().unwrap().len() == 1
    })
    .await;
    queue_with_skill(
        &engine,
        &session_id,
        selection(&instance, &folder, "review"),
    );
    peer.finish.notify_one();
    // The head starts its catalog's read, which cannot run: the queue pauses
    // with the reason instead of waiting for a list that never comes.
    until("the paused queue", || {
        engine.subscribe().snapshot.sessions.iter().any(|session| {
            session.queue.paused
                && session.queue.pause_reason.as_deref() == Some("Codex does not list Skills.")
        })
    })
    .await;
    assert_eq!(peer.requests.lock().unwrap().len(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_list_a_running_turn_reports_is_kept_and_wakes_a_waiting_queue() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine, _directory, ..
    } = started(&peer).await;

    // A Turn that reports the list fills the folder's catalog before any menu
    // has shown it, so no read of its own is needed.
    start_session(&engine, "announcing", "announce first");
    until("the reported catalog", || {
        catalog_state(&engine).is_some_and(|(state, entries, _)| {
            state == CommandCatalogState::Ready && entries == vec![skill("review")]
        })
    })
    .await;
    assert_eq!(peer.reads.load(SeqCst), 0);
    peer.finish.notify_one();
    engine.shutdown().await;

    // After a restart, a queued Skill waits on its catalog's read, which has
    // not answered yet.
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let waiting = start_session(&engine, "waiting", "first");
    until("the first Turn", || {
        peer.requests.lock().unwrap().len() == 1
    })
    .await;
    queue_with_skill(&engine, &waiting, selection(&instance, &folder, "review"));
    let gate = Arc::new(Notify::new());
    *peer.read_gate.lock().unwrap() = Some(gate.clone());
    peer.finish.notify_one();
    until("the read the queue started", || {
        peer.reads.load(SeqCst) == 1
    })
    .await;

    // Another Session's Turn in the folder reports the list: it is kept, and
    // the waiting queue sends its message with the Skill.
    start_session(&engine, "announcing", "announce");
    until("the queued message", || {
        peer.requests
            .lock()
            .unwrap()
            .iter()
            .any(|request| request.text == "again")
    })
    .await;
    let skills = peer
        .requests
        .lock()
        .unwrap()
        .iter()
        .find(|request| request.text == "again")
        .unwrap()
        .skills
        .clone();
    assert_eq!(skills[0].path.as_deref(), Some("/skills/review/SKILL.md"));
    gate.notify_one();
    peer.finish.notify_waiters();
    engine.shutdown().await;
}

#[tokio::test]
async fn a_list_that_goes_stale_during_a_read_is_read_again() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let gate = Arc::new(Notify::new());
    *peer.read_gate.lock().unwrap() = Some(gate.clone());
    assert!(
        engine
            .dispatch(Command::ReadCommandCatalog {
                command_id: "show".into(),
                provider_instance: instance.clone(),
                workspace: folder.clone(),
                force: false,
            })
            .accepted
    );
    until("the first read", || peer.reads.load(SeqCst) == 1).await;
    // The list changes after the read took it, and a Turn says so.
    *peer.entries.lock().unwrap() = vec![skill("review"), skill("ship")];
    let session = start_session(&engine, "stale", "stale list");
    until("the report", || confirmed(&engine, &session)).await;
    *peer.read_gate.lock().unwrap() = None;
    gate.notify_one();
    until("the list read again", || {
        catalog_state(&engine).is_some_and(|(state, entries, refreshing)| {
            state == CommandCatalogState::Ready && entries.len() == 2 && !refreshing
        })
    })
    .await;
    assert_eq!(peer.reads.load(SeqCst), 2);
    peer.finish.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn a_failed_provider_check_replaces_a_listed_catalog_with_its_reason() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    assert!(
        engine
            .dispatch(Command::ReadCommandCatalog {
                command_id: "show".into(),
                provider_instance: instance.clone(),
                workspace: folder.clone(),
                force: false,
            })
            .accepted
    );
    until("the listed catalog", || {
        catalog_state(&engine).is_some_and(|(state, _, _)| state == CommandCatalogState::Ready)
    })
    .await;
    peer.failing.store(true, SeqCst);
    let recheck = engine.dispatch(Command::RecheckProvider {
        command_id: "recheck".into(),
        provider_instance: instance.clone(),
    });
    assert!(recheck.accepted, "{:?}", recheck.error);
    until("the unavailable catalog", || {
        catalog_state(&engine).is_some_and(|(state, entries, _)| {
            matches!(state, CommandCatalogState::Unavailable { .. }) && entries.is_empty()
        })
    })
    .await;
    engine.shutdown().await;
}

#[cfg(unix)]
fn git(directory: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(directory)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_first_message_in_an_existing_worktree_sends_that_folders_skill() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let repo = root.join("ledger");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(repo.join("file.txt"), "base\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "--quiet", "-m", "base"]);
    let linked = root.join("ledger-review");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "review",
            linked.to_str().unwrap(),
        ],
    );
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    peer.per_folder.store(true, SeqCst);
    let engine = Engine::open_with_managed_workspaces(
        PathBuf::new(),
        sphyrna_engine::ProviderRegistry::new("default", Arc::new(peer.clone())).unwrap(),
        root.join("store"),
    );
    engine.start_provider_checks();
    let project = engine.dispatch(Command::AddProject {
        command_id: "add".into(),
        folder: repo.to_string_lossy().into(),
    });
    assert!(project.accepted, "{project:?}");
    let configured = engine.dispatch(Command::Configure {
        command_id: "configure".into(),
        workspace: String::new(),
        project_id: project.project_id,
        model: None,
        effort: None,
    });
    assert!(configured.accepted, "{configured:?}");
    until("the draft", || {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| draft.selection.is_some() && !draft.checking)
    })
    .await;
    let draft = engine.subscribe().snapshot.draft.unwrap();
    let instance = draft.provider_instance.clone();
    let chosen = engine.dispatch(Command::ChooseDraftWorkspace {
        command_id: "choose".into(),
        choice: sphyrna_contracts::WorkspaceChoice::ExistingWorktree {
            path: linked.to_string_lossy().into(),
        },
        expected_draft_revision: draft.work_mode_revision.clone(),
    });
    assert!(chosen.accepted, "{chosen:?}");
    // The draft names the worktree's folder, whose list the menu shows.
    let linked_folder = linked.to_string_lossy().into_owned();
    assert_eq!(
        engine
            .subscribe()
            .snapshot
            .draft
            .unwrap()
            .launch_workspace
            .as_deref(),
        Some(linked_folder.as_str())
    );
    let send = |id: &str| {
        engine.dispatch(Command::SubmitAttachedMessage {
            command_id: id.into(),
            target: AttachedMessageTarget::Draft {
                expected_draft_revision: None,
            },
            text: "Review here".into(),
            attachment_ids: vec![],
            skills: Some(vec![selection(&instance, &linked_folder, "review")]),
        })
    };
    // After a restart neither list is known: one Send reads the worktree's,
    // and no other.
    let first = send("first");
    assert_eq!(
        first.error.as_deref(),
        Some("Reading Codex's Skills. Send again in a moment.")
    );
    until("the worktree catalog", || {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .iter()
            .any(|catalog| {
                catalog.workspace == linked_folder && catalog.state == CommandCatalogState::Ready
            })
    })
    .await;
    let again = send("again");
    assert!(again.accepted, "{:?}", again.error);
    assert_eq!(
        peer.reads.load(SeqCst),
        1,
        "only the worktree's list was read"
    );
    until("the first Turn", || {
        !peer.requests.lock().unwrap().is_empty()
    })
    .await;
    let (workspace, skills) = {
        let requests = peer.requests.lock().unwrap();
        (requests[0].workspace.clone(), requests[0].skills.clone())
    };
    assert_eq!(workspace, linked);
    assert_eq!(
        skills[0].path.as_deref(),
        Some(format!("{linked_folder}/skills/review").as_str())
    );
    peer.finish.notify_one();
    engine.shutdown().await;
}

/// The Session's conversation is confirmed, so its Turn's report was taken.
fn confirmed(engine: &Engine, session_id: &str) -> bool {
    engine.subscribe().snapshot.sessions.iter().any(|session| {
        session.id == session_id && session.provider_conversation_reference.is_some()
    })
}

fn show(engine: &Engine, instance: &str, folder: &str) {
    let receipt = engine.dispatch(Command::ReadCommandCatalog {
        command_id: format!("show {folder}"),
        provider_instance: instance.into(),
        workspace: folder.into(),
        force: false,
    });
    assert!(receipt.accepted, "{:?}", receipt.error);
}

fn catalog_of(engine: &Engine, folder: &str) -> Option<sphyrna_contracts::CommandCatalog> {
    engine
        .subscribe()
        .snapshot
        .command_catalogs
        .into_iter()
        .find(|catalog| catalog.workspace == folder)
}

#[tokio::test]
async fn sixteen_folders_are_kept_and_a_list_in_use_is_never_dropped() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let others: Vec<String> = (0..17).map(|n| format!("/other/{n}")).collect();
    for other in &others {
        show(&engine, &instance, other);
    }
    until("sixteen lists", || {
        engine.subscribe().snapshot.command_catalogs.len() == 16
            && engine
                .subscribe()
                .snapshot
                .command_catalogs
                .iter()
                .all(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    assert!(
        catalog_of(&engine, &others[0]).is_none(),
        "the least recently shown goes"
    );

    // A Turn's list in a seventeenth folder is kept; another goes instead.
    start_session(&engine, "announcing", "announce");
    until("the reported list", || {
        catalog_of(&engine, &folder)
            .is_some_and(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    assert_eq!(engine.subscribe().snapshot.command_catalogs.len(), 16);
    peer.finish.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn a_read_a_queue_waits_on_outlives_sixteen_other_folders() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let waiting = start_session(&engine, "waiting", "first");
    until("the first Turn", || {
        peer.requests.lock().unwrap().len() == 1
    })
    .await;
    queue_with_skill(&engine, &waiting, selection(&instance, &folder, "review"));
    let gate = Arc::new(Notify::new());
    *peer.read_gate.lock().unwrap() = Some(gate.clone());
    peer.finish.notify_one();
    until("the read the queue started", || {
        peer.reads.load(SeqCst) == 1
    })
    .await;
    *peer.read_gate.lock().unwrap() = None;
    for n in 0..16 {
        show(&engine, &instance, &format!("/other/{n}"));
    }
    until("the other lists", || peer.reads.load(SeqCst) == 17).await;
    gate.notify_one();
    until("the queued message", || {
        peer.requests
            .lock()
            .unwrap()
            .iter()
            .any(|request| request.text == "again")
    })
    .await;
    peer.finish.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn a_change_the_provider_reports_reads_again_after_a_failed_read() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    peer.failing_reads.store(true, SeqCst);
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    show(&engine, &instance, &folder);
    until("the failed read", || {
        catalog_of(&engine, &folder)
            .is_some_and(|catalog| matches!(catalog.state, CommandCatalogState::Failed { .. }))
    })
    .await;
    // Within the ten seconds a failed read waits, the provider says its list
    // changed: it is read at once.
    peer.failing_reads.store(false, SeqCst);
    start_session(&engine, "stale", "stale list");
    until("the list read again", || {
        catalog_of(&engine, &folder)
            .is_some_and(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    assert_eq!(peer.reads.load(SeqCst), 2);
    peer.finish.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn a_queue_waits_for_the_read_after_a_change_not_the_stale_one() {
    let peer = Peer::default();
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let waiting = start_session(&engine, "waiting", "first");
    until("the first Turn", || {
        peer.requests.lock().unwrap().len() == 1
    })
    .await;
    queue_with_skill(&engine, &waiting, selection(&instance, &folder, "review"));
    let gate = Arc::new(Notify::new());
    *peer.read_gate.lock().unwrap() = Some(gate.clone());
    peer.finish.notify_one();
    // The queue's read takes a list without the Skill; then the Skill is
    // added and another Session's Turn says the list changed.
    until("the read the queue started", || {
        peer.reads.load(SeqCst) == 1
    })
    .await;
    *peer.read_gate.lock().unwrap() = None;
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let stale = start_session(&engine, "stale", "stale list");
    until("the report", || confirmed(&engine, &stale)).await;
    // The read after the change is held too, so a queue woken by the stale
    // list would pause against it meanwhile.
    let second = Arc::new(Notify::new());
    *peer.read_gate.lock().unwrap() = Some(second.clone());
    gate.notify_one();
    until("the read after the change", || peer.reads.load(SeqCst) == 2).await;
    let paused = || {
        engine
            .subscribe()
            .snapshot
            .sessions
            .iter()
            .any(|session| session.queue.paused)
    };
    for _ in 0..40 {
        assert!(!paused(), "the stale list woke the queue");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    *peer.read_gate.lock().unwrap() = None;
    second.notify_one();
    until("the queued message", || {
        peer.requests
            .lock()
            .unwrap()
            .iter()
            .any(|request| request.text == "again")
    })
    .await;
    peer.finish.notify_waiters();
    engine.shutdown().await;
}
