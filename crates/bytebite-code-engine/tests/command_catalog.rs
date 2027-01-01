//! Slash menu catalogs and Skill dispatch (GEN-75): a catalog is read from the
//! provider for one instance and folder and not read again while fresh; a
//! message's Skills are resolved in that catalog and reach the provider with
//! their listed path; a Skill no longer listed, or a hidden command typed by
//! hand, refuses the message before anything starts; a queued message whose
//! Skill disappeared pauses the queue with the Skill named. A Send or queued
//! message whose catalog has no list starts its read and waits for it, and a
//! list a running Turn reports is kept and wakes queues waiting on it.
use async_trait::async_trait;
use bytebite_code_contracts::{
    AttachedMessageTarget, Command, CommandCatalogState, ModelInfo, ProviderAvailability,
    ProviderCapabilities, ProviderCommand, ProviderCommandKind, ProviderCommandSource,
    ProviderDriver, ProviderProfileConfig, SkillSelection,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, RuntimeRegistry,
    catalog_cancel::CatalogCancel,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::execution::StartRequest;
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
    /// Startup recovery reaping a runtime waits here until released.
    reap: Arc<ReapGate>,
    /// A read of one of these folders waits for its gate, or until stopped.
    held: Arc<Mutex<std::collections::HashMap<String, Arc<Notify>>>>,
    /// Reads that ended because they were stopped.
    stopped: Arc<AtomicU32>,
    /// A held read ignores its stop, as a provider slow to clean up would.
    stubborn: Arc<AtomicBool>,
    /// Reads whose future was dropped before they answered.
    dropped: Arc<AtomicU32>,
    /// While set, a provider check waits here before answering.
    check_gate: Arc<Mutex<Option<Arc<Notify>>>>,
    /// While set, a "late" Turn's list waits here after the Turn ended.
    late_gate: Arc<Mutex<Option<Arc<Notify>>>>,
}

/// Counts a future dropped while it held this.
struct DropCount(Arc<AtomicU32>);
impl Drop for DropCount {
    fn drop(&mut self) {
        self.0.fetch_add(1, SeqCst);
    }
}

#[derive(Default)]
struct ReapGate {
    /// Reaping fails, so recovery ends with an error.
    fails: AtomicBool,
    entered: AtomicBool,
    released: Mutex<bool>,
    resume: std::sync::Condvar,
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
        let gate = self.check_gate.lock().unwrap().clone();
        if let Some(gate) = gate {
            gate.notified().await;
        }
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
                modes: vec![],
                source: None,
            }],
        })
    }
    fn lists_commands(&self) -> bool {
        !self.unlisted.load(SeqCst)
    }
    fn reap_runtime(&self, _: &str) -> Result<(), String> {
        self.reap.entered.store(true, SeqCst);
        let mut released = self.reap.released.lock().unwrap();
        while !*released {
            released = self.reap.resume.wait(released).unwrap();
        }
        if self.reap.fails.load(SeqCst) {
            return Err("the runtime would not stop".into());
        }
        Ok(())
    }
    async fn read_command_catalog(
        &self,
        workspace: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
        mut cancel: CatalogCancel,
    ) -> Result<Vec<ProviderCommand>, String> {
        self.reads.fetch_add(1, SeqCst);
        let held = self
            .held
            .lock()
            .unwrap()
            .get(&workspace.to_string_lossy().into_owned())
            .cloned();
        if let Some(held) = held {
            if self.stubborn.load(SeqCst) {
                let dropped = DropCount(self.dropped.clone());
                held.notified().await;
                std::mem::forget(dropped);
            } else {
                tokio::select! {
                    () = held.notified() => {}
                    () = cancel.cancelled() => {
                        self.stopped.fetch_add(1, SeqCst);
                        return Err("stopped".into());
                    }
                }
            }
        }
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
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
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
                    let late_text = request.text.clone();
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
                    let late = late_text.starts_with("late");
                    if !late {
                        self.finish.notified().await;
                    }
                    let _ = events.send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    });
                    // A list whose folders were still being read when the Turn ended.
                    let late_gate = self.late_gate.lock().unwrap().clone();
                    if late && let Some(gate) = late_gate {
                        gate.notified().await;
                    }
                    if late {
                        let _ = events.send(ProviderEvent::CommandsChanged {
                            entries: Some(self.entries.lock().unwrap().clone()),
                        });
                    }
                    Ok(())
                },
            ),
        )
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
    let workspace = bytebite_code_contracts::path_spelling::canonical(folder.path()).unwrap();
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

    let read = || engine.read_command_catalog(instance.clone(), folder_name.clone(), false);
    read().unwrap();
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
    read().unwrap();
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

    // Even a pathless selection must not silently switch from a user
    // installation to a same-named project Skill when the catalog changes.
    let mut changed_source = selection(&instance, &folder_name, "review");
    changed_source.source = ProviderCommandSource::User;
    let replaced = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "replaced".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: String::new(),
        attachment_ids: vec![],
        skills: Some(vec![changed_source]),
    });
    assert_eq!(
        replaced.error.as_deref(),
        Some("review is no longer available in Codex.")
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
            stopping_turn_id: None,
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
    engine
        .read_command_catalog(instance.clone(), folder_name.clone(), true)
        .unwrap();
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
    let workspace = bytebite_code_contracts::path_spelling::canonical(directory.path()).unwrap();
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
            stopping_turn_id: None,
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
    engine
        .read_command_catalog(instance.clone(), folder.clone(), false)
        .unwrap();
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
    engine
        .read_command_catalog(instance.clone(), folder.clone(), false)
        .unwrap();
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
    let root = bytebite_code_contracts::path_spelling::canonical(directory.path()).unwrap();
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
        bytebite_code_engine::ProviderRegistry::new("default", Arc::new(peer.clone())).unwrap(),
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
        modes: vec![],
        provider_instance: None,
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
        choice: bytebite_code_contracts::WorkspaceChoice::ExistingWorktree {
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
    engine
        .read_command_catalog(instance.into(), folder.into(), false)
        .unwrap();
}

fn catalog_of(engine: &Engine, folder: &str) -> Option<bytebite_code_contracts::CommandCatalog> {
    engine
        .subscribe()
        .snapshot
        .command_catalogs
        .into_iter()
        .find(|catalog| catalog.workspace == folder)
}

fn hold(peer: &Peer, folder: &str) -> Arc<Notify> {
    let gate = Arc::new(Notify::new());
    peer.held
        .lock()
        .unwrap()
        .insert(folder.into(), gate.clone());
    gate
}

#[tokio::test]
async fn sixteen_folders_are_kept_and_the_one_on_screen_is_never_dropped() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    // Every read waits, so which settles first decides nothing.
    let others: Vec<String> = (0..17).map(|n| format!("/other/{n}")).collect();
    let gates: Vec<_> = others.iter().map(|other| hold(&peer, other)).collect();
    for other in &others {
        show(&engine, &instance, other);
    }
    let kept = engine.subscribe().snapshot.command_catalogs;
    assert_eq!(
        kept.len(),
        16,
        "a read in progress does not hold a seventeenth"
    );
    assert!(
        catalog_of(&engine, &others[0]).is_none(),
        "the least recently shown goes, its read stopped"
    );
    until("the stopped read", || peer.stopped.load(SeqCst) == 1).await;

    // The folder on screen settles first and stays, though the others still read.
    gates[16].notify_one();
    until("the list on screen", || {
        catalog_of(&engine, &others[16])
            .is_some_and(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    assert_eq!(engine.subscribe().snapshot.command_catalogs.len(), 16);

    // A Turn's list in another folder is kept; the least recently shown goes instead.
    start_session(&engine, "announcing", "announce");
    until("the reported list", || {
        catalog_of(&engine, &folder)
            .is_some_and(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    assert_eq!(engine.subscribe().snapshot.command_catalogs.len(), 16);
    assert!(catalog_of(&engine, &others[1]).is_none());
    assert!(catalog_of(&engine, &others[16]).is_some());
    peer.finish.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn a_catalog_a_queue_waits_on_outlives_sixteen_other_folders() {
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
    let gate = hold(&peer, &folder);
    peer.finish.notify_one();
    until("the read the queue started", || {
        peer.reads.load(SeqCst) == 1
    })
    .await;
    for n in 0..16 {
        show(&engine, &instance, &format!("/other/{n}"));
    }
    assert!(
        catalog_of(&engine, &folder).is_some(),
        "the catalog the queue waits on is kept"
    );
    assert!(
        catalog_of(&engine, "/other/0").is_none(),
        "another goes instead"
    );
    gate.notify_one();
    until("the queued message", || {
        peer.requests
            .lock()
            .unwrap()
            .iter()
            .any(|request| request.text == "again")
    })
    .await;
    assert_eq!(
        peer.reads.load(SeqCst),
        17,
        "the waited-on list was read once"
    );
    assert_eq!(peer.stopped.load(SeqCst), 0);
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
    // Meanwhile the stale list shows as refreshing, and a Send waits for the
    // read after the change instead of being refused against it.
    assert!(catalog_of(&engine, &folder).is_some_and(|catalog| catalog.refreshing));
    let early = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "during-reread".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: "focus on errors".into(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder, "review")]),
    });
    assert_eq!(
        early.error.as_deref(),
        Some("Reading Codex's Skills. Send again in a moment.")
    );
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

/// Startup recovery settles on its own plain thread, where nothing can be
/// spawned; a catalog shown while it cleaned up is rechecked inside the
/// engine's runtime once it settles. Failed, the catalog says why, and the
/// engine keeps working.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_catalog_shown_during_startup_recovery_says_why_once_recovery_fails() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let store = _directory.path().join("store");
    let workspace = bytebite_code_contracts::path_spelling::canonical(_directory.path()).unwrap();
    engine.shutdown().await;
    drop(engine);
    let db = rusqlite::Connection::open(store.join("history.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO owned_runtimes (id,token,provider_instance) VALUES ('owned','token',?1)",
        [&instance],
    )
    .unwrap();
    drop(db);
    peer.reap.fails.store(true, SeqCst);
    let engine = Engine::open(workspace, Arc::new(peer.clone()), store);
    until("recovery reaping", || peer.reap.entered.load(SeqCst)).await;
    show(&engine, &instance, &folder);
    assert_eq!(
        catalog_of(&engine, &folder).map(|catalog| catalog.state),
        Some(CommandCatalogState::Loading),
        "nothing is read while recovery cleans up"
    );
    *peer.reap.released.lock().unwrap() = true;
    peer.reap.resume.notify_one();
    until("the catalog showing why it cannot be read", || {
        catalog_of(&engine, &folder).is_some_and(|catalog| {
            matches!(catalog.state, CommandCatalogState::Unavailable { ref reason } if reason.contains("would not stop"))
        })
    })
    .await;
    assert_eq!(
        peer.reads.load(SeqCst),
        0,
        "a provider that cannot work is not read"
    );
    assert!(engine.read_command_catalog(instance, folder, true).is_ok());
    engine.shutdown().await;
}

/// Quitting while a slash menu read waits on its provider stops the read and
/// does not wait for its answer.
#[tokio::test]
async fn shutdown_stops_a_slash_menu_read_instead_of_waiting_for_it() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    peer.held
        .lock()
        .unwrap()
        .insert(folder.clone(), Arc::new(Notify::new()));
    show(&engine, &instance, &folder);
    until("the held read", || peer.reads.load(SeqCst) == 1).await;
    tokio::time::timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .expect("shutdown does not wait on a held slash menu read");
    assert_eq!(peer.stopped.load(SeqCst), 1, "the read was asked to stop");
}

/// A read still cleaning up when Quit stops waiting for shutdown is aborted,
/// so the provider process it started ends with it instead of outliving Quit.
#[tokio::test]
async fn a_slash_menu_read_cut_off_by_the_quit_limit_is_aborted() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    peer.stubborn.store(true, SeqCst);
    let _gate = hold(&peer, &folder);
    show(&engine, &instance, &folder);
    until("the held read", || peer.reads.load(SeqCst) == 1).await;
    let finished = engine.shutdown_within(Duration::from_millis(200)).await;
    assert!(!finished, "the read outlasts the limit");
    until("the cut-off read is aborted", || {
        peer.dropped.load(SeqCst) == 1
    })
    .await;
}

/// A read still running at Quit's grace is aborted, and Quit waits for the
/// abort to finish: whatever the read was ending, such as a Claude process
/// given its exit grace, ends before shutdown returns and the app exits
/// (GEN-298, sixth outside review).
#[tokio::test]
async fn shutdown_waits_for_a_slash_menu_read_it_aborts() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    peer.stubborn.store(true, SeqCst);
    let _gate = hold(&peer, &folder);
    show(&engine, &instance, &folder);
    until("the held read", || peer.reads.load(SeqCst) == 1).await;
    engine.shutdown().await;
    assert_eq!(
        peer.dropped.load(SeqCst),
        1,
        "shutdown returned before the aborted read ended"
    );
}

#[tokio::test]
async fn a_list_that_arrives_after_a_quick_turn_ends_is_kept() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        folder,
        _directory,
        ..
    } = started(&peer).await;
    start_session(&engine, "late", "late list");
    until("the list reported after the Turn", || {
        catalog_of(&engine, &folder).is_some_and(|catalog| {
            catalog.state == CommandCatalogState::Ready && !catalog.entries.is_empty()
        })
    })
    .await;
    assert_eq!(
        peer.reads.load(SeqCst),
        0,
        "taken from the report, not read"
    );
    engine.shutdown().await;
}

/// A message refused for its own reason says so, and its Skills start no read:
/// a first message from a draft that changed meanwhile, and a hidden command
/// or Skill sent to an archived Session.
#[tokio::test]
async fn a_message_refused_for_its_own_reason_starts_no_read() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    let stale = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "stale-draft".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: Some("an older draft".into()),
        },
        text: "focus on errors".into(),
        attachment_ids: vec![],
        skills: Some(vec![selection(&instance, &folder, "review")]),
    });
    assert_eq!(
        stale.error.as_deref(),
        Some(
            "The draft changed before this message was sent. Send it again from the current draft."
        )
    );
    assert_eq!(peer.reads.load(SeqCst), 0);

    let session = start_session(&engine, "archived", "first");
    until("the first Turn", || {
        peer.requests.lock().unwrap().len() == 1
    })
    .await;
    peer.finish.notify_one();
    until("the Turn ends", || {
        engine.subscribe().snapshot.sessions.iter().any(|summary| {
            summary.id == session
                && summary.latest_turn_status != bytebite_code_contracts::TurnStatus::Working
        })
    })
    .await;
    let archived = engine.dispatch(Command::ArchiveSession {
        command_id: "archive".into(),
        session_id: session.clone(),
    });
    assert!(archived.accepted, "{:?}", archived.error);
    let hidden = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "hidden".into(),
        target: AttachedMessageTarget::Session {
            session_id: session.clone(),
        },
        text: "/model opus".into(),
        attachment_ids: vec![],
        skills: None,
    });
    let refusal = hidden.error.unwrap_or_default();
    assert!(
        !refusal.contains("model picker"),
        "the archived Session's refusal comes first: {refusal}"
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_named_profile_whose_folder_is_gone_lists_nothing_and_says_why() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let directory = tempfile::tempdir().unwrap();
    let workspace = bytebite_code_contracts::path_spelling::canonical(directory.path()).unwrap();
    let home = workspace.join("profile-home");
    std::fs::create_dir(&home).unwrap();
    let registry = ProviderRegistry::new("default", Arc::new(peer.clone()))
        .unwrap()
        .with_named_provider_factory({
            let peer = peer.clone();
            move |_| Arc::new(peer.clone())
        });
    let engine = Engine::open_with_registry(workspace.clone(), registry, workspace.join("store"));
    engine.start_provider_checks();
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-profile".into(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Named".into(),
            config_home: home.to_string_lossy().into_owned(),
            executable_path: None,
        },
    });
    assert!(add.accepted, "{add:?}");
    let named = engine.subscribe().snapshot.provider_profiles[0]
        .provider_instance
        .clone();
    until("the named profile's check", || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| {
                check.provider_instance == named && !check.checking && check.availability.is_some()
            })
    })
    .await;
    let folder = workspace.to_string_lossy().into_owned();
    let named_catalog = || {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .into_iter()
            .find(|catalog| catalog.provider_instance == named)
    };
    show(&engine, &named, &folder);
    until("the named profile's list", || {
        named_catalog().is_some_and(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    assert_eq!(named_catalog().unwrap().entries, vec![skill("review")]);

    std::fs::remove_dir(&home).unwrap();
    engine
        .read_command_catalog(named.clone(), folder.clone(), true)
        .unwrap();
    until("the read to settle", || {
        named_catalog().is_some_and(|catalog| !catalog.refreshing)
    })
    .await;
    let catalog = named_catalog().unwrap();
    assert!(
        matches!(
            &catalog.state,
            CommandCatalogState::Unavailable { reason } if reason.contains("configuration directory")
        ),
        "{:?}",
        catalog.state
    );
    assert!(
        catalog.entries.is_empty(),
        "the old profile's list no longer applies"
    );
    assert_eq!(
        peer.reads.load(SeqCst),
        1,
        "nothing is read from a changed folder"
    );
    engine.shutdown().await;
}

// GEN-75 strict review: a listed catalog briefly unreadable (a check running)
// and then failing to read keeps its list, so a queued Skill still resolves
// instead of waiting on a read nothing starts.
#[tokio::test]
async fn a_queued_skill_resolves_in_kept_entries_after_a_check_and_a_failed_read() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        folder,
        _directory,
    } = started(&peer).await;
    show(&engine, &instance, &folder);
    until("the list", || {
        catalog_of(&engine, &folder)
            .is_some_and(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;

    let gate = Arc::new(Notify::new());
    *peer.check_gate.lock().unwrap() = Some(gate.clone());
    let recheck = engine.dispatch(Command::RecheckProvider {
        command_id: "recheck".into(),
        provider_instance: instance.clone(),
    });
    assert!(recheck.accepted, "{recheck:?}");
    until("the running check", || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| check.checking)
    })
    .await;
    show(&engine, &instance, &folder);
    assert_eq!(
        catalog_of(&engine, &folder).unwrap().entries,
        vec![skill("review")],
        "the list stays while the check runs"
    );
    peer.failing_reads.store(true, SeqCst);
    *peer.check_gate.lock().unwrap() = None;
    gate.notify_one();
    until("the settled check", || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .all(|check| !check.checking && check.availability.is_some())
    })
    .await;
    // A read now fails; the kept list stays usable.
    show(&engine, &instance, &folder);
    until("no read running", || {
        catalog_of(&engine, &folder).is_some_and(|catalog| !catalog.refreshing)
    })
    .await;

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
    until("the queued Skill message", || {
        peer.requests.lock().unwrap().len() == 2
    })
    .await;
    peer.finish.notify_one();
    engine.shutdown().await;
}

// GEN-75 strict review: a folder dropped while read and shown again reads
// anew; the stopped read of the dropped catalog is never taken for the new one.
#[tokio::test]
async fn a_stopped_read_of_a_dropped_catalog_does_not_settle_its_successor() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let Started {
        engine,
        instance,
        _directory,
        ..
    } = started(&peer).await;
    let again = "/again".to_string();
    let gate = hold(&peer, &again);
    show(&engine, &instance, &again);
    for n in 0..16 {
        show(&engine, &instance, &format!("/other/{n}"));
    }
    assert!(
        catalog_of(&engine, &again).is_none(),
        "dropped, its read stopped"
    );
    show(&engine, &instance, &again);
    until("the stopped read", || peer.stopped.load(SeqCst) == 1).await;
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    let catalog = catalog_of(&engine, &again).unwrap();
    assert_eq!(catalog.state, CommandCatalogState::Loading, "{catalog:?}");
    assert!(catalog.refreshing, "the new read still runs");
    gate.notify_one();
    until("the new read's list", || {
        catalog_of(&engine, &again)
            .is_some_and(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    engine.shutdown().await;
}

// GEN-75 strict review: a list reported after the Session's profile changed
// belongs to the old launch; it does not bring back the old profile's Skills.
#[tokio::test]
async fn a_list_reported_after_a_profile_change_is_dropped() {
    let peer = Peer::default();
    *peer.entries.lock().unwrap() = vec![skill("review")];
    let directory = tempfile::tempdir().unwrap();
    let workspace = bytebite_code_contracts::path_spelling::canonical(directory.path()).unwrap();
    let home = workspace.join("home");
    std::fs::create_dir(&home).unwrap();
    // Another installation: the profile keeps its instance, its launch changes.
    let other = workspace.join("codex");
    std::fs::write(&other, "#!/bin/sh\n").unwrap();
    // The fake peer never runs it; Windows has no mode bits to set.
    #[cfg(unix)]
    std::fs::set_permissions(&other, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let registry = ProviderRegistry::new("default", Arc::new(peer.clone()))
        .unwrap()
        .with_named_provider_factory({
            let peer = peer.clone();
            move |_| Arc::new(peer.clone())
        });
    let engine = Engine::open_with_registry(workspace.clone(), registry, workspace.join("store"));
    engine.start_provider_checks();
    let config = |executable: Option<&std::path::Path>| ProviderProfileConfig {
        driver: ProviderDriver::Codex,
        display_name: "Named".into(),
        config_home: home.to_string_lossy().into_owned(),
        executable_path: executable.map(|path| path.to_string_lossy().into_owned()),
    };
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-profile".into(),
        config: config(None),
    });
    assert!(add.accepted, "{add:?}");
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    let select = engine.dispatch(Command::SelectProvider {
        command_id: "select-profile".into(),
        provider_instance: profile.provider_instance.clone(),
    });
    assert!(select.accepted, "{select:?}");
    until("the named profile's draft", || {
        engine.subscribe().snapshot.draft.is_some_and(|draft| {
            draft.provider_instance == profile.provider_instance
                && draft.selection.is_some()
                && !draft.checking
        })
    })
    .await;
    let named_catalog = || {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .into_iter()
            .find(|catalog| catalog.provider_instance == profile.provider_instance)
    };

    let gate = Arc::new(Notify::new());
    *peer.late_gate.lock().unwrap() = Some(gate.clone());
    let session_id = start_session(&engine, "late", "late");
    until("the Turn ends", || {
        engine.subscribe().snapshot.sessions.iter().any(|session| {
            session.id == session_id
                && session.latest_turn_status == bytebite_code_contracts::TurnStatus::Completed
        })
    })
    .await;
    let edit = engine.dispatch(Command::EditProviderProfile {
        command_id: "reinstall-profile".into(),
        profile_id: profile.id.clone(),
        expected_revision: profile.revision.clone(),
        config: config(Some(&other)),
    });
    assert!(edit.accepted, "{edit:?}");
    until("the reinstalled profile's check", || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| {
                check.provider_instance == profile.provider_instance
                    && !check.checking
                    && check.availability.is_some()
            })
    })
    .await;
    assert!(named_catalog().is_none());
    gate.notify_one();
    // The list is sent right after the gate; give it time to be taken.
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(
        named_catalog().is_none(),
        "the old launch's list is not kept: {:?}",
        named_catalog()
    );
    engine.shutdown().await;
}
