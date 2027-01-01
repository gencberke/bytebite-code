use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, CommandReceipt, ModelInfo, ModelSelection, ProviderAvailability, QuestionAnswer,
    RequestStatus, Session, TurnStatus,
};
use bytebite_code_engine::{Engine, LocalTarget};
use bytebite_code_provider::{Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry};
use bytebite_code_provider_test_support::ProcessProvider;
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tempfile::TempDir;
use tokio::time::{sleep, timeout};

/// No public signal marks a queue kick that declined to start, so a wrong start gets this long to
/// appear before the test checks that nothing started. A correct engine cannot fail on a busy
/// machine: declined work never starts however long the test waits.
const QUEUE_START_WINDOW: Duration = Duration::from_millis(100);

struct Harness {
    engine: Engine,
    root: TempDir,
    provider: Arc<ProcessProvider>,
}

impl Harness {
    fn new(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let executable = std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/debug/bytebite-code-fake-provider")
            });
        assert!(executable.is_file(), "build the fake provider first");
        let mut provider = ProcessProvider::new(executable);
        provider.scenario = scenario.into();
        provider.control_dir = Some(root.path().into());
        let provider = Arc::new(provider);
        let engine = Engine::open(
            root.path().into(),
            provider.clone(),
            root.path().join("store"),
        );
        Self {
            engine,
            root,
            provider,
        }
    }
    fn start(&self, text: &str) -> CommandReceipt {
        self.engine.dispatch(Command::StartSession {
            command_id: "start".into(),
            text: text.into(),
            expected_draft_revision: None,
        })
    }
    fn queue(&self, command: &str, session: &str, text: &str, model: &str) -> CommandReceipt {
        self.engine.dispatch(Command::QueueMessage {
            stopping_turn_id: None,
            command_id: command.into(),
            session_id: session.into(),
            text: text.into(),
            model_selection: ModelSelection {
                provider: "Scripted fake provider".into(),
                model: model.into(),
                effort: None,
                modes: vec![],
            },
        })
    }
    fn session(&self, id: &str) -> Session {
        self.engine.detail(id).unwrap().session
    }
    fn release(&self, gate: &str) {
        std::fs::write(self.root.path().join(gate), "release").unwrap();
    }
    fn journal(&self) -> Vec<serde_json::Value> {
        std::fs::read_to_string(self.root.path().join("peer.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }
    async fn wait(&self, condition: impl Fn() -> bool) {
        timeout(Duration::from_secs(5), async {
            while !condition() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("engine state deadline");
    }
}

#[tokio::test]
async fn fifo_captures_selection_and_runs_in_background_after_cleanup() {
    let h = Harness::new("queue");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(
        h.engine
            .dispatch(Command::SelectSession {
                command_id: "deselect".into(),
                session_id: None
            })
            .accepted
    );
    let accepted = h.queue("queue-2", &session, "second", "model-a");
    assert!(accepted.accepted);
    assert_eq!(h.queue("queue-2", &session, "second", "model-a"), accepted);
    assert!(
        h.queue("queue-delete", &session, "delete", "model-a")
            .accepted
    );
    assert!(h.queue("queue-3", &session, "third", "model-b").accepted);
    let queued = h.session(&session).queue.entries;
    let deleted = queued[1].id.clone();
    assert!(
        h.engine
            .dispatch(Command::RemoveQueuedMessage {
                command_id: "remove".into(),
                session_id: session.clone(),
                message_id: deleted.clone(),
            })
            .accepted
    );
    assert!(
        !h.engine
            .dispatch(Command::RemoveQueuedMessage {
                command_id: "remove-again".into(),
                session_id: session.clone(),
                message_id: deleted,
            })
            .accepted
    );
    assert!(
        !h.engine
            .dispatch(Command::SendMessage {
                command_id: "overtake".into(),
                session_id: session.clone(),
                text: "overtake".into()
            })
            .accepted
    );
    assert_eq!(h.session(&session).turns.len(), 1);
    h.release("continue-first");
    h.wait(|| h.session(&session).turns.len() == 2).await;
    assert_eq!(
        h.session(&session).turns[1].model_selection.model,
        "model-a"
    );
    h.release("continue-second");
    h.wait(|| h.session(&session).turns.len() == 3).await;
    assert_eq!(
        h.session(&session).turns[2].model_selection.model,
        "model-b"
    );
    h.release("continue-third");
    h.wait(|| h.session(&session).turns[2].status == TurnStatus::Completed)
        .await;
    let detail = h.session(&session);
    assert!(detail.queue.entries.is_empty());
    assert!(detail.unread);
    assert_eq!(
        detail
            .items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        ["first", "second", "third"]
    );
    h.engine.shutdown().await;
    let journal = h.journal();
    let inputs: Vec<_> = journal
        .iter()
        .filter(|event| event["stage"] == "input")
        .collect();
    assert_eq!(
        inputs
            .iter()
            .map(|event| event["text"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["first", "second", "third"]
    );
    assert_eq!(inputs[1]["conversation_reference"], "fake-conversation");
    assert_eq!(inputs[1]["model_selection"]["model"], "model-a");
    assert_eq!(inputs[2]["model_selection"]["model"], "model-b");
    for pair in journal.windows(2) {
        if pair[1]["stage"] == "started" {
            assert_eq!(pair[0]["stage"], "finished");
        }
    }
}

#[tokio::test]
async fn first_message_queued_during_stop_waits_even_when_completion_wins() {
    let h = Harness::new("queue-complete-on-stop");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.stop("stop", &session).accepted);
    assert_eq!(h.session(&session).turns[0].status, TurnStatus::Stopping);
    assert!(h.queue("q", &session, "second", "model-a").accepted);
    assert!(h.session(&session).queue.paused);
    h.release("continue-first");
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Completed)
        .await;
    let held = h.session(&session);
    assert!(held.queue.paused);
    assert_eq!(
        held.queue.pause_reason.as_deref(),
        Some("Stopped by the user")
    );
    assert_eq!(held.queue.entries[0].text, "second");
    assert_eq!(held.turns.len(), 1);
    assert!(
        h.engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    h.release("continue-second");
    h.wait(|| h.settled(&session, 2)).await;
    assert_eq!(h.session(&session).turns[1].status, TurnStatus::Completed);
    h.engine.shutdown().await;
}

#[tokio::test]
async fn queue_from_stopping_composer_stays_held_if_terminal_arrived_first() {
    let h = Harness::new("queue-complete-on-stop");
    let first = h.start("first");
    let session = first.session_id.unwrap();
    let turn = first.turn_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.stop("stop", &session).accepted);
    h.release("continue-first");
    h.wait(|| h.settled(&session, 1)).await;
    assert_eq!(h.session(&session).turns[0].status, TurnStatus::Completed);
    assert!(!h.session(&session).queue.paused);

    // WebKit submitted from Stopping, but its Queue IPC arrived after cleanup.
    let queue = |id: &str, stopping: &str| -> Command {
        serde_json::from_value(serde_json::json!({
            "kind": "queueMessage", "commandId": id, "sessionId": session, "text": "second",
            "modelSelection": {"provider": "Scripted fake provider", "model": "model-a", "effort": null},
            "stoppingTurnId": stopping
        })).unwrap()
    };
    let command = queue("held", &turn);
    let receipt = h.engine.dispatch(command.clone());
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(h.engine.dispatch(command), receipt);
    let held = h.session(&session);
    assert!(held.queue.paused);
    assert_eq!(held.queue.entries.len(), 1);
    assert_eq!(
        held.queue.pause_reason.as_deref(),
        Some("Stopped by the user")
    );
    assert!(
        h.engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    h.release("continue-second");
    h.wait(|| h.settled(&session, 2)).await;
    assert!(!h.engine.dispatch(queue("stale", &turn)).accepted);
    let latest = h.session(&session);
    assert!(latest.queue.entries.is_empty());
    assert!(!latest.queue.paused);
    h.engine.shutdown().await;
}

#[tokio::test]
async fn local_pending_stop_holds_a_first_queue_message_after_completion() {
    let h = Harness::new("queue-complete-on-stop");
    let first = h.start("first");
    let session = first.session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    let control = h.engine.read_session_control(&session).unwrap();
    let target = LocalTarget::message(
        &control.epoch,
        &control.summary,
        control.latest_turn.as_ref(),
    )
    .unwrap();
    assert!(h.stop("stop", &session).accepted);
    h.release("continue-first");
    h.wait(|| h.settled(&session, 1)).await;
    let receipt = h.engine.dispatch_current(
        Command::QueueMessage {
            command_id: "late-queue".into(),
            stopping_turn_id: first.turn_id,
            session_id: session.clone(),
            text: "second".into(),
            model_selection: control.summary.latest_model_selection,
        },
        &target,
    );
    assert!(receipt.accepted, "{receipt:?}");
    assert!(h.session(&session).queue.paused);
    h.engine.shutdown().await;
}

#[tokio::test]
async fn local_stop_after_completion_still_holds_the_same_turn_queue() {
    let h = Harness::new("queue-cleanup");
    let first = h.start("first");
    let session = first.session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    let stop = LocalTarget::stop(&h.engine.read_session_control(&session).unwrap().epoch);
    h.release("continue-first");
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Completed)
        .await;
    let receipt = h.engine.dispatch_current(
        Command::Interrupt {
            command_id: "stop-gap".into(),
            session_id: session.clone(),
            turn_id: first.turn_id.unwrap(),
        },
        &stop,
    );
    h.release("exit");
    assert!(receipt.accepted, "{receipt:?}");
    assert!(h.session(&session).queue.paused);
    h.engine.shutdown().await;
}

#[tokio::test]
async fn queue_during_local_stop_accepts_the_hold_but_not_an_edit_of_the_same_entry() {
    let h = Harness::new("queue-complete-on-stop");
    let first = h.start("first");
    let session = first.session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    let control = h.engine.read_session_control(&session).unwrap();
    let observe = |control: &bytebite_code_contracts::SessionControl| {
        LocalTarget::message(
            &control.epoch,
            &control.summary,
            control.latest_turn.as_ref(),
        )
        .unwrap()
    };
    let before_edit = observe(&control);
    let entry = &control.summary.queue.entries[0];
    assert!(h.edit("edit", &session, &entry.id, "corrected").accepted);
    let before_stop = observe(&h.engine.read_session_control(&session).unwrap());
    let command = Command::QueueMessage {
        command_id: "pending-stop".into(),
        stopping_turn_id: first.turn_id,
        session_id: session.clone(),
        text: "third".into(),
        model_selection: entry.model_selection.clone(),
    };
    assert!(h.stop("stop", &session).accepted);
    h.release("continue-first");
    h.wait(|| h.settled(&session, 1)).await;
    assert!(
        !h.engine
            .dispatch_current(command.clone(), &before_edit)
            .accepted
    );
    let accepted = h.engine.dispatch_current(command, &before_stop);
    assert!(accepted.accepted, "{accepted:?}");
    let queue = h.session(&session).queue;
    assert!(queue.paused);
    assert_eq!(queue.entries.len(), 2);
    assert_eq!(queue.entries[0].text, "corrected");
    assert_eq!(queue.entries[1].text, "third");
    h.engine.shutdown().await;
}

#[tokio::test]
async fn stop_after_terminal_before_cleanup_pauses_queue_until_resume() {
    let h = Harness::new("queue-cleanup");
    let first = h.start("first");
    let session = first.session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    h.release("continue-first");
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Completed)
        .await;
    assert!(
        h.engine
            .dispatch(Command::Interrupt {
                command_id: "stop-gap".into(),
                session_id: session.clone(),
                turn_id: first.turn_id.unwrap()
            })
            .accepted
    );
    assert!(h.session(&session).queue.paused);
    h.release("exit");
    h.wait(|| h.journal().iter().any(|event| event["stage"] == "finished"))
        .await;
    assert!(h.queue("q2", &session, "third", "model-b").accepted);
    sleep(QUEUE_START_WINDOW).await;
    assert_eq!(h.session(&session).turns.len(), 1);
    assert!(
        h.engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone()
            })
            .accepted
    );
    h.wait(|| h.session(&session).turns.len() == 2).await;
    h.release("continue-second");
    h.wait(|| h.session(&session).turns.len() == 3).await;
    h.release("continue-third");
    h.wait(|| h.session(&session).turns[2].status == TurnStatus::Completed)
        .await;
    h.engine.shutdown().await;
}

#[tokio::test]
async fn failure_and_restart_retain_and_pause_accepted_messages() {
    let h = Harness::new("queue");
    let session = h.start("fail-first").session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    h.release("continue-fail-first");
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Failed)
        .await;
    assert!(h.session(&session).queue.paused);
    h.engine.shutdown().await;
    let root = h.root.path().to_path_buf();
    let provider = h.provider.clone();
    drop(h.engine);
    let restored = Engine::open(root.clone(), provider, root.join("store"));
    let detail = restored.detail(&session).unwrap().session;
    assert!(detail.queue.paused);
    assert_eq!(detail.queue.entries[0].text, "second");
    assert!(
        restored
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone()
            })
            .accepted
    );
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns.len() != 2 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    std::fs::write(root.join("continue-second"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns[1].status != TurnStatus::Completed {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    restored.shutdown().await;
}

#[tokio::test]
async fn explicit_pause_and_restart_do_not_release_the_queue() {
    let h = Harness::new("queue");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    assert!(
        h.engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone()
            })
            .accepted
    );
    h.release("continue-first");
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Completed)
        .await;
    h.wait(|| h.journal().iter().any(|entry| entry["stage"] == "finished"))
        .await;
    assert!(h.queue("q2", &session, "third", "model-b").accepted);
    sleep(QUEUE_START_WINDOW).await;
    assert_eq!(h.session(&session).turns.len(), 1);
    assert!(h.session(&session).queue.paused);
    h.engine.shutdown().await;
    let root = h.root.path().to_path_buf();
    let provider = h.provider.clone();
    drop(h.engine);
    let restored = Engine::open(root.clone(), provider, root.join("store"));
    assert!(restored.detail(&session).unwrap().session.queue.paused);
    assert_eq!(
        restored
            .detail(&session)
            .unwrap()
            .session
            .queue
            .entries
            .len(),
        2
    );
    assert!(
        restored
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone()
            })
            .accepted
    );
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns.len() != 2 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    std::fs::write(root.join("continue-second"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns.len() != 3 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    std::fs::write(root.join("continue-third"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns[2].status != TurnStatus::Completed {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    restored.shutdown().await;
}

impl Harness {
    fn edit(&self, command: &str, session: &str, message: &str, text: &str) -> CommandReceipt {
        self.engine.dispatch(Command::EditQueuedMessage {
            skills: None,
            command_id: command.into(),
            session_id: session.into(),
            message_id: message.into(),
            text: text.into(),
            attachment_ids: vec![],
        })
    }
}

#[tokio::test]
async fn an_edit_keeps_position_and_captured_choices_survives_restart_and_is_refused_once_started()
{
    let h = Harness::new("queue");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    assert!(h.queue("q2", &session, "third", "model-b").accepted);
    let [first, second] = h.session(&session).queue.entries.try_into().unwrap();

    // A waiting entry takes new text in place; its captured model stays.
    let edited = h.edit("edit-1", &session, &second.id, "revised");
    assert!(edited.accepted, "{edited:?}");
    assert_eq!(h.edit("edit-1", &session, &second.id, "ignored"), edited);
    let entries = h.session(&session).queue.entries;
    assert_eq!(
        entries
            .iter()
            .map(|entry| (
                entry.id.as_str(),
                entry.text.as_str(),
                entry.model_selection.model.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (first.id.as_str(), "second", "model-a"),
            (second.id.as_str(), "revised", "model-b")
        ]
    );
    assert_eq!(entries[1].runtime_mode, second.runtime_mode);
    assert_eq!(entries[1].work_modes, second.work_modes);
    let empty = h.edit("edit-empty", &session, &second.id, "  ");
    assert_eq!(empty.error.as_deref(), Some("Enter a message"));

    // A paused queue's entries can be edited, and the edit is saved with the queue.
    assert!(
        h.engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone()
            })
            .accepted
    );
    assert!(h.edit("edit-2", &session, &first.id, "amended").accepted);
    h.release("continue-first");
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Completed)
        .await;
    h.wait(|| h.journal().iter().any(|entry| entry["stage"] == "finished"))
        .await;
    h.engine.shutdown().await;
    let root = h.root.path().to_path_buf();
    let provider = h.provider.clone();
    drop(h.engine);
    let restored = Engine::open(root.clone(), provider, root.join("store"));
    let detail = restored.detail(&session).unwrap().session;
    assert!(detail.queue.paused);
    assert_eq!(
        detail
            .queue
            .entries
            .iter()
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>(),
        ["amended", "revised"]
    );
    // A repeated command id after restart returns its recorded receipt.
    assert_eq!(
        restored.dispatch(Command::EditQueuedMessage {
            skills: None,
            command_id: "edit-1".into(),
            session_id: session.clone(),
            message_id: second.id.clone(),
            text: "ignored".into(),
            attachment_ids: vec![],
        }),
        edited
    );
    assert!(
        restored
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone()
            })
            .accepted
    );
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns.len() != 2 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    // The started entry is no longer queued, so editing it is refused.
    let late = restored.dispatch(Command::EditQueuedMessage {
        skills: None,
        command_id: "edit-late".into(),
        session_id: session.clone(),
        message_id: first.id.clone(),
        text: "too late".into(),
        attachment_ids: vec![],
    });
    assert!(!late.accepted);
    assert_eq!(
        late.error.as_deref(),
        Some("Queued message is no longer queued")
    );
    std::fs::write(root.join("continue-amended"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns.len() != 3 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    std::fs::write(root.join("continue-revised"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while restored.detail(&session).unwrap().session.turns[2].status != TurnStatus::Completed {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let items = restored.detail(&session).unwrap().session.items;
    assert_eq!(
        items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        ["first", "amended", "revised"]
    );
    restored.shutdown().await;
}

#[tokio::test]
async fn shutdown_of_active_turn_pauses_even_an_unpaused_queue() {
    let h = Harness::new("queue");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    assert!(!h.session(&session).queue.paused);
    h.engine.shutdown().await;
    let root = h.root.path().to_path_buf();
    let provider = h.provider.clone();
    drop(h.engine);
    let restored = Engine::open(root.clone(), provider, h.root.path().join("store"));
    let session = restored.detail(&session).unwrap().session;
    assert_eq!(session.turns[0].status, TurnStatus::Interrupted);
    assert!(session.queue.paused);
    assert_eq!(session.queue.entries[0].text, "second");
    sleep(QUEUE_START_WINDOW).await;
    let journal = std::fs::read_to_string(root.join("peer.jsonl")).unwrap();
    assert_eq!(
        journal
            .lines()
            .filter(|line| line.contains("\"stage\":\"started\""))
            .count(),
        1
    );
    restored.shutdown().await;
}

#[tokio::test]
async fn unconfirmed_conversation_keeps_the_message_and_pauses_dispatch() {
    let h = Harness::new("queue-unconfirmed");
    let session = h.start("first").session_id.unwrap();
    assert!(h.queue("q1", &session, "second", "model-a").accepted);
    h.release("continue-first");
    h.wait(|| h.session(&session).queue.paused).await;
    let detail = h.session(&session);
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(detail.queue.entries[0].text, "second");
    assert!(detail.queue.pause_reason.unwrap().contains("not confirmed"));
    h.engine.shutdown().await;
}

fn answers() -> Vec<QuestionAnswer> {
    vec![
        QuestionAnswer {
            question_id: "color".into(),
            option_ids: vec!["red".into()],
            text: String::new(),
        },
        QuestionAnswer {
            question_id: "extras".into(),
            option_ids: vec!["cat".into(), "dog".into()],
            text: "other".into(),
        },
    ]
}

#[tokio::test]
async fn failed_enqueue_rolls_back_before_publication_and_can_retry_once_after_restart() {
    let h = Harness::new("queue");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| {
        h.session(&session)
            .provider_conversation_reference
            .is_some()
    })
    .await;
    h.release("continue-first");
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Completed)
        .await;
    h.wait(|| h.journal().iter().any(|entry| entry["stage"] == "finished"))
        .await;
    let command = Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "retry-enqueue".into(),
        session_id: session.clone(),
        text: "second".into(),
        model_selection: ModelSelection {
            provider: "Scripted fake provider".into(),
            model: "model-a".into(),
            effort: None,
            modes: vec![],
        },
    };
    let db = rusqlite::Connection::open(h.root.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_enqueue BEFORE INSERT ON receipts WHEN NEW.command_id='retry-enqueue' BEGIN SELECT RAISE(ABORT,'injected queue receipt failure'); END;").unwrap();
    let mut subscription = h.engine.subscribe();
    let refused = h.engine.dispatch(command.clone());
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains("write failed"));
    assert!(h.session(&session).queue.entries.is_empty());
    while let Ok(event) = subscription.events.try_recv() {
        assert!(!matches!(
            event.update,
            bytebite_code_contracts::EngineUpdate::SessionChanged { .. }
        ));
    }
    let payload: String = db
        .query_row(
            "SELECT payload FROM sessions WHERE id=?1",
            [&session],
            |row| row.get(0),
        )
        .unwrap();
    let saved: bytebite_code_contracts::SessionSummary = serde_json::from_str(&payload).unwrap();
    assert!(saved.queue.entries.is_empty());
    let receipts: u32 = db
        .query_row(
            "SELECT count(*) FROM receipts WHERE command_id='retry-enqueue'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(receipts, 0);
    assert_eq!(
        h.journal()
            .iter()
            .filter(|entry| entry["stage"] == "input")
            .count(),
        1
    );
    h.engine.shutdown().await;
    drop(subscription);
    drop(h.engine);
    db.execute_batch("DROP TRIGGER reject_enqueue").unwrap();
    drop(db);

    let root = h.root.path();
    let restored = Engine::open(root.into(), h.provider.clone(), root.join("store"));
    let accepted = restored.dispatch(command.clone());
    assert!(accepted.accepted);
    assert_eq!(restored.dispatch(command.clone()), accepted);
    std::fs::write(root.join("continue-second"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        loop {
            let detail = restored.detail(&session).unwrap().session;
            if detail.turns.len() == 2 && detail.turns[1].status == TurnStatus::Completed {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    restored.shutdown().await;
    drop(restored);

    let replay = Engine::open(root.into(), h.provider.clone(), root.join("store"));
    assert_eq!(replay.dispatch(command), accepted);
    assert_eq!(replay.detail(&session).unwrap().session.turns.len(), 2);
    let journal = std::fs::read_to_string(root.join("peer.jsonl")).unwrap();
    let inputs = journal
        .lines()
        .filter(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["stage"] == "input")
        .count();
    assert_eq!(inputs, 2);
    replay.shutdown().await;
}

#[tokio::test]
async fn question_answers_are_validated_correlated_and_resolved_once() {
    let h = Harness::new("question");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| !h.session(&session).requests.is_empty()).await;
    let request = h.session(&session).requests[0].id.clone();
    let asked = h.session(&session);
    let anchor = asked.items.last().unwrap().id.clone();
    assert_eq!(asked.requests[0].item_id.as_ref(), Some(&anchor));
    let command = |id: &str, answers| Command::AnswerQuestion {
        command_id: id.into(),
        session_id: session.clone(),
        request_id: request.clone(),
        answers,
    };
    assert!(
        !h.engine
            .dispatch(command(
                "invalid",
                vec![QuestionAnswer {
                    question_id: "color".into(),
                    option_ids: vec!["unknown".into()],
                    text: String::new()
                }]
            ))
            .accepted
    );
    assert!(
        !h.engine
            .dispatch(Command::AnswerRequest {
                command_id: "wrong-kind".into(),
                session_id: session.clone(),
                request_id: request.clone(),
                option_id: "red".into()
            })
            .accepted
    );
    let accepted = h.engine.dispatch(command("answer", answers()));
    assert!(accepted.accepted);
    assert_eq!(h.engine.dispatch(command("answer", answers())), accepted);
    assert!(!h.engine.dispatch(command("duplicate", answers())).accepted);
    h.wait(|| h.session(&session).requests[0].response_submitted)
        .await;
    let journal = h.journal();
    let submitted: Vec<_> = journal
        .iter()
        .filter(|entry| entry["stage"] == "answer")
        .collect();
    assert_eq!(submitted.len(), 1);
    assert_eq!(submitted[0]["reference"], "question-native");
    assert_eq!(
        submitted[0]["answers"][1]["optionIds"],
        serde_json::json!(["cat", "dog"])
    );
    h.release("resolve");
    h.wait(|| h.session(&session).requests[0].status == RequestStatus::Resolved)
        .await;
    assert_eq!(
        h.session(&session).requests[0].item_id.as_ref(),
        Some(&anchor)
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn stop_cancels_unanswered_question_and_marks_submitted_response_uncertain() {
    for submitted in [false, true] {
        let h = Harness::new("question");
        let first = h.start("first");
        let session = first.session_id.unwrap();
        h.wait(|| !h.session(&session).requests.is_empty()).await;
        let request = h.session(&session).requests[0].id.clone();
        if submitted {
            assert!(
                h.engine
                    .dispatch(Command::AnswerQuestion {
                        command_id: "answer".into(),
                        session_id: session.clone(),
                        request_id: request.clone(),
                        answers: answers()
                    })
                    .accepted
            );
            h.wait(|| h.session(&session).requests[0].response_submitted)
                .await;
        }
        assert!(
            h.engine
                .dispatch(Command::Interrupt {
                    command_id: "stop".into(),
                    session_id: session.clone(),
                    turn_id: first.turn_id.unwrap()
                })
                .accepted
        );
        assert!(
            !h.engine
                .dispatch(Command::AnswerQuestion {
                    command_id: "late".into(),
                    session_id: session.clone(),
                    request_id: request,
                    answers: answers()
                })
                .accepted
        );
        h.wait(|| h.session(&session).turns[0].status == TurnStatus::Interrupted)
            .await;
        let request = &h.session(&session).requests[0];
        assert_eq!(request.status, RequestStatus::Cancelled);
        assert_eq!(request.uncertain, submitted);
        h.engine.shutdown().await;
        assert_eq!(
            h.journal()
                .iter()
                .filter(|event| event["stage"] == "answer")
                .count(),
            usize::from(submitted)
        );
    }
}

#[tokio::test]
async fn malformed_question_fails_the_turn_without_exposing_a_request() {
    let h = Harness::new("question-malformed");
    let session = h.start("first").session_id.unwrap();
    h.wait(|| h.session(&session).turns[0].status == TurnStatus::Failed)
        .await;
    let detail = h.session(&session);
    assert!(detail.requests.is_empty());
    assert!(
        detail.turns[0]
            .error
            .as_ref()
            .unwrap()
            .contains("invalid question")
    );
    h.engine.shutdown().await;
}

#[derive(Default)]
struct VersionGate {
    unsupported: AtomicBool,
    block: AtomicBool,
    entered: AtomicBool,
    checks: AtomicUsize,
    release: (Mutex<bool>, Condvar),
}

#[derive(Clone)]
struct VersionPeer {
    process: ProcessProvider,
    gate: Arc<VersionGate>,
}

#[async_trait]
impl Provider for VersionPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Scripted fake provider".into(),
            requires_setup: true,
            runtime_mode: "Scripted peer".into(),
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                continuation: true,
                interrupt: true,
                ..Default::default()
            },
        }
    }
    async fn inspect(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "fake".into(),
            title_unavailable_reason: None,
            version: "v1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model-a".into(),
                label: "Model A".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }
    fn prepare_version(&self) -> Result<Option<ProviderVersion>, String> {
        if self.gate.block.load(Ordering::SeqCst) {
            self.gate.entered.store(true, Ordering::SeqCst);
            let (lock, ready) = &self.gate.release;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = ready.wait(released).unwrap();
            }
        }
        let unsupported = self.gate.unsupported.load(Ordering::SeqCst);
        Ok(Some(ProviderVersion {
            version: if unsupported { "v2" } else { "v1" }.into(),
            compatibility: if unsupported {
                bytebite_code_contracts::ProviderCompatibility::Unsupported {
                    message: "Older provider version".into(),
                }
            } else {
                Default::default()
            },
        }))
    }
    async fn prepare_version_owned(
        self: Arc<Self>,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        self.gate.checks.fetch_add(1, Ordering::SeqCst);
        tokio::task::spawn_blocking(move || self.prepare_version())
            .await
            .map_err(|error| error.to_string())?
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        events: &tokio::sync::mpsc::UnboundedSender<
            bytebite_code_provider::protocol::ProviderEvent,
        >,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        self.process.open_runtime(launch, events).await
    }
}

async fn version_fixture() -> (TempDir, Arc<VersionGate>, Arc<VersionPeer>, Engine, String) {
    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let executable = std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/debug/bytebite-code-fake-provider")
        });
    let mut process = ProcessProvider::new(executable);
    process.scenario = "queue".into();
    process.control_dir = Some(root.path().into());
    let gate = Arc::new(VersionGate::default());
    let provider = Arc::new(VersionPeer {
        process,
        gate: gate.clone(),
    });
    let engine = Engine::open(
        workspace.clone(),
        provider.clone(),
        root.path().join("store"),
    );
    assert!(
        engine
            .dispatch(Command::Configure {
                command_id: "setup".into(),
                workspace: workspace.to_string_lossy().into(),
                model: None,
                effort: None,
                project_id: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    timeout(Duration::from_secs(5), async {
        while engine
            .snapshot()
            .draft
            .as_ref()
            .is_none_or(|draft| draft.selection.is_none())
        {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let first = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.unwrap();
    timeout(Duration::from_secs(5), async {
        while engine
            .detail(&session)
            .unwrap()
            .session
            .provider_conversation_reference
            .is_none()
        {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    (root, gate, provider, engine, session)
}

fn enqueue_versioned(engine: &Engine, session: &str) {
    assert!(
        engine
            .dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queue".into(),
                session_id: session.into(),
                text: "second".into(),
                model_selection: ModelSelection {
                    provider: "Scripted fake provider".into(),
                    model: "model-a".into(),
                    effort: Some("medium".into()),
                    modes: vec![],
                }
            })
            .accepted
    );
}

// Deletes the workspace while the first Turn's provider runs in it; Windows keeps a
// process's working folder in use, so it cannot vanish under a live runtime (P10, W4).
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_workspace_pauses_queue_before_provider_preparation() {
    let (root, gate, _provider, engine, session) = version_fixture().await;
    enqueue_versioned(&engine, &session);
    assert_eq!(gate.checks.load(Ordering::SeqCst), 1);
    std::fs::remove_dir_all(root.path().join("workspace")).unwrap();
    std::fs::write(root.path().join("continue-first"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while !engine.detail(&session).unwrap().session.queue.paused {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(detail.queue.entries[0].text, "second");
    assert!(detail.queue.pause_reason.unwrap().contains("workspace"));
    assert_eq!(gate.checks.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_recovery_pauses_queue_before_provider_preparation() {
    let (root, gate, provider, engine, session) = version_fixture().await;
    enqueue_versioned(&engine, &session);
    assert_eq!(gate.checks.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
    drop(engine);
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO owned_runtimes (id, token, provider_instance) VALUES ('unreapable', 'invalid', 'default')",
        [],
    )
    .unwrap();
    drop(db);
    let restored = Engine::open(
        root.path().join("workspace"),
        provider,
        root.path().join("store"),
    );
    timeout(Duration::from_secs(5), async {
        while restored
            .subscribe()
            .snapshot
            .runtime_recovery_error
            .is_none_or(|error| error.starts_with("Cleaning up"))
        {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        restored
            .dispatch(Command::ResumeQueue {
                command_id: "resume-recovery".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    timeout(Duration::from_secs(5), async {
        while !restored.detail(&session).unwrap().session.queue.paused {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let detail = restored.detail(&session).unwrap().session;
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(detail.queue.entries[0].text, "second");
    assert!(
        detail
            .queue
            .pause_reason
            .unwrap()
            .contains("Could not clean up previous provider work")
    );
    assert_eq!(gate.checks.load(Ordering::SeqCst), 1);
    restored.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn older_version_preserves_queue_dispatch() {
    let (root, gate, _provider, engine, session) = version_fixture().await;
    enqueue_versioned(&engine, &session);
    gate.unsupported.store(true, Ordering::SeqCst);
    std::fs::write(root.path().join("continue-first"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns.len() != 2 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    std::fs::write(root.path().join("continue-second"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns[1].status != TurnStatus::Completed {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blocked_queue_preflight_does_not_retain_store_after_shutdown() {
    let (root, gate, provider, engine, session) = version_fixture().await;
    enqueue_versioned(&engine, &session);
    gate.block.store(true, Ordering::SeqCst);
    std::fs::write(root.path().join("continue-first"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while !gate.entered.load(Ordering::SeqCst) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    engine.shutdown().await;
    drop(engine);
    let restored = Engine::open(root.path().into(), provider, root.path().join("store"));
    let storage_error = restored.snapshot().storage.unwrap().error;
    let (lock, ready) = &gate.release;
    *lock.lock().unwrap() = true;
    ready.notify_all();
    assert_eq!(
        storage_error, None,
        "slow queue preflight retained store ownership"
    );
    let detail = restored.detail(&session).unwrap().session;
    assert!(detail.queue.paused);
    assert_eq!(detail.queue.entries[0].text, "second");
    restored.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_fences_a_queued_dispatch_still_checking_the_version() {
    let (root, gate, _provider, engine, session) = version_fixture().await;
    let first_turn = engine.detail(&session).unwrap().session.turns[0].id.clone();
    enqueue_versioned(&engine, &session);
    gate.block.store(true, Ordering::SeqCst);
    std::fs::write(root.path().join("continue-first"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while !gate.entered.load(Ordering::SeqCst) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let stopped = engine.dispatch(Command::Interrupt {
        command_id: "stop-check".into(),
        session_id: session.clone(),
        turn_id: first_turn,
    });
    let (lock, ready) = &gate.release;
    *lock.lock().unwrap() = true;
    ready.notify_all();
    assert!(stopped.accepted);
    assert!(engine.detail(&session).unwrap().session.queue.paused);
    sleep(QUEUE_START_WINDOW).await;
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone()
            })
            .accepted
    );
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns.len() != 2 {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    std::fs::write(root.path().join("continue-second"), "release").unwrap();
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns[1].status != TurnStatus::Completed {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    engine.shutdown().await;
}

impl Harness {
    fn settled(&self, session: &str, turns: usize) -> bool {
        // The count and the latest Turn come from one read, so a queued Turn that starts between
        // two reads is not taken for a settled one. The runtime is read afterwards.
        let detail = self.session(session);
        detail.turns.len() == turns
            && detail
                .turns
                .last()
                .is_some_and(|turn| !turn.status.is_active())
            && !self
                .engine
                .read_session_control(session)
                .unwrap()
                .runtime_present
    }
    fn stop(&self, command: &str, session: &str) -> CommandReceipt {
        let turn = self.session(session).turns.last().unwrap().id.clone();
        self.engine.dispatch(Command::Interrupt {
            command_id: command.into(),
            session_id: session.into(),
            turn_id: turn,
        })
    }
}

#[tokio::test]
async fn failure_and_stop_pause_only_waiting_entries_so_later_work_runs() {
    let h = Harness::new("queue");
    let session = h.start("fail-first").session_id.unwrap();
    h.release("continue-fail-first");
    h.wait(|| h.settled(&session, 1)).await;
    assert_eq!(h.session(&session).turns[0].status, TurnStatus::Failed);
    // Nothing was waiting, so the failure holds nothing back.
    assert!(!h.session(&session).queue.paused);
    let direct = h.engine.dispatch(Command::SendMessage {
        command_id: "direct-second".into(),
        session_id: session.clone(),
        text: "second".into(),
    });
    assert!(direct.accepted, "{direct:?}");
    // Stop with nothing queued pauses nothing either.
    assert!(h.stop("stop-second", &session).accepted);
    assert!(!h.session(&session).queue.paused);
    h.wait(|| h.settled(&session, 2)).await;
    assert!(h.queue("q-third", &session, "third", "model-a").accepted);
    h.release("continue-third");
    h.wait(|| h.settled(&session, 3)).await;
    assert_eq!(h.session(&session).turns[2].status, TurnStatus::Completed);
    h.engine.shutdown().await;
}

#[tokio::test]
async fn a_stale_pause_on_an_empty_queue_is_cleared_by_new_work_but_an_explicit_pause_stays() {
    let h = Harness::new("queue");
    let session = h.start("first").session_id.unwrap();
    // A waiting entry paused by Stop, then removed, leaves an automatic pause with nothing to
    // hold, as older saved Sessions also have after a failure, Stop or restart.
    let leave_stale_pause = |label: &str, turns: usize| {
        let h = &h;
        let session = session.clone();
        let label = label.to_owned();
        async move {
            assert!(
                h.queue(&format!("q-{label}"), &session, &label, "model-a")
                    .accepted
            );
            assert!(h.stop(&format!("stop-{label}"), &session).accepted);
            h.wait(|| h.settled(&session, turns)).await;
            let held = h.session(&session).queue.entries[0].id.clone();
            let removed = h.engine.dispatch(Command::RemoveQueuedMessage {
                command_id: format!("remove-{label}"),
                session_id: session.clone(),
                message_id: held,
            });
            assert!(removed.accepted, "{removed:?}");
            let stale = h.session(&session).queue;
            assert!(stale.entries.is_empty() && stale.paused, "{stale:?}");
        }
    };
    leave_stale_pause("held", 1).await;

    // A direct send clears it.
    let direct = h.engine.dispatch(Command::SendMessage {
        command_id: "direct-second".into(),
        session_id: session.clone(),
        text: "second".into(),
    });
    assert!(direct.accepted, "{direct:?}");
    assert!(!h.session(&session).queue.paused);
    leave_stale_pause("held-again", 2).await;

    // So does a new entry, which then runs.
    assert!(h.queue("q-third", &session, "third", "model-a").accepted);
    assert!(!h.session(&session).queue.paused);
    h.release("continue-third");
    h.wait(|| h.settled(&session, 3)).await;
    assert_eq!(h.session(&session).turns[2].status, TurnStatus::Completed);

    // An explicit pause is the user's and stays through new entries.
    assert!(
        h.engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    assert!(h.queue("q-fourth", &session, "fourth", "model-a").accepted);
    sleep(QUEUE_START_WINDOW).await;
    let detail = h.session(&session);
    assert!(detail.queue.paused);
    assert_eq!(detail.turns.len(), 3);
    assert!(!h.journal().iter().any(|event| event["text"] == "fourth"));
    h.engine.shutdown().await;
}
