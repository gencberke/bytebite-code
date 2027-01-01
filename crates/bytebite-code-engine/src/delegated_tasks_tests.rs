//! Delegated task settlement and result delivery against the real engine
//! (GEN-69), on the scripted peers of the agent call tests: a task settles
//! from its child's last Turn once the child owes nothing, and its result
//! reaches the parent's agent once, as a delivery Turn, also across Quit
//! and restart.
use super::agent_delegate_tests::delegate_call;
use super::agent_messages_tests::send_call;
use super::*;
use crate::delegated_tasks::{DelegatedTask, DeliveryState, TaskState};
use bytebite_code_contracts::agent_calls::{AgentDelegate, AgentDelivery, DelegateCall};
use bytebite_code_contracts::{
    ArchiveBlocker, ArchiveDelegatedTasks, ArchiveWait, ArchiveWaitState, ItemKind, MessageQueue,
    RunningDelegatedTask, SubagentState,
};

fn titled(brief: &str, title: &str) -> DelegateCall {
    DelegateCall {
        title: Some(title.into()),
        ..delegate_call(brief)
    }
}

impl Fixture {
    fn accept(&self, command: Command) {
        let receipt = self.engine.dispatch(command);
        assert!(receipt.accepted, "{receipt:?}");
    }

    fn queue_of(&self, session: &str) -> MessageQueue {
        self.engine
            .read_session_control(session)
            .unwrap()
            .summary
            .queue
    }

    fn task(&self, parent: &str, task_id: &str) -> DelegatedTask {
        self.tasks(parent)
            .into_iter()
            .find(|task| task.id == task_id)
            .unwrap()
    }

    async fn until_delivery(&self, parent: &str, task_id: &str, delivery: DeliveryState) {
        until(|| self.task(parent, task_id).delivery == delivery).await;
    }

    /// Every delivery Turn's provider input this app instance sent.
    fn delivery_prompts(&self) -> Vec<String> {
        self.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .map(|(_, prompt)| prompt.clone())
            .filter(|prompt| prompt.starts_with("[ByteBite Code] Delegated task "))
            .collect()
    }

    /// The saved notices that opened a delivery Turn in `session`.
    fn delivery_notices(&self, session: &str) -> Vec<String> {
        self.saved_items(session)
            .into_iter()
            .filter(|item| item.kind == ItemKind::Notice && item.text.starts_with("Delegated task"))
            .map(|item| item.text)
            .collect()
    }

    fn resume(&self, session: &str) {
        self.accept(Command::ResumeQueue {
            command_id: id(),
            session_id: session.into(),
        });
    }

    fn stop_turn(&self, session: &str) {
        self.accept(Command::Interrupt {
            command_id: id(),
            session_id: session.into(),
            turn_id: self.working_turn(session),
        });
    }
}

/// End the app without Quit, as a crash does. A crashed process is gone
/// with its lock on the history before the next launch opens it, while a
/// dropped engine's work on other threads (the queue kick and the changes
/// capture its parent's ended Turn started) holds it a moment longer; under
/// load the next launch then found the history locked and never became
/// ready (sixth outside review).
async fn crash(fixture: Fixture, store: &std::path::Path) {
    drop(fixture);
    until(|| crate::history_store::HistoryStore::open(store).is_ok()).await;
}

/// Quit, then launch again on the same history.
async fn relaunch(
    fixture: Fixture,
    workspace: &std::path::Path,
    store: &std::path::Path,
    endpoint: &'static TestEndpoint,
) -> Fixture {
    fixture.engine.shutdown().await;
    drop(fixture);
    let fixture = fixture_on(workspace, Some(store), endpoint);
    fixture.checked().await;
    fixture
}

/// Settlement and its delivery entry commit together, and the entry's start
/// records the delivery: a restart after either neither repeats nor loses
/// the result.
#[tokio::test]
async fn one_delivery_per_task_across_a_restart_after_it_queues_and_after_it_starts() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    // The user's pause keeps the delivery queued while the app restarts.
    fixture.accept(Command::PauseQueue {
        command_id: id(),
        session_id: parent.clone(),
    });
    fixture.script.release("hold:child");
    fixture
        .until_delivery(&parent, &task.task_id, DeliveryState::Queued)
        .await;

    let settled = fixture.task(&parent, &task.task_id);
    assert_eq!(settled.state, TaskState::Completed);
    assert_eq!(settled.result.as_deref(), Some("reply to hold:child"));
    assert!(settled.settled_at_ms.is_some());
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    let entry = &queue.entries[0];
    assert_eq!(
        settled.delivery_entry_id.as_deref(),
        Some(entry.id.as_str())
    );
    assert_eq!(
        entry.delegated_task_ids.as_deref(),
        Some(&[task.task_id.clone()][..])
    );
    assert_eq!(entry.text, "Delegated task ended: Child");
    // The child entry follows its task.
    let (item, child) = fixture.entries(&parent).pop().unwrap();
    assert!(item.completed);
    assert_eq!(child.state, SubagentState::Completed);
    assert_eq!(child.result.as_deref(), Some("reply to hold:child"));
    let entry_id = entry.id.clone();

    let fixture = relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await;
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].id, entry_id);
    let task_after = fixture.task(&parent, &task.task_id);
    assert_eq!(
        (task_after.delivery, task_after.delivery_entry_id.as_deref()),
        (DeliveryState::Queued, Some(entry_id.as_str()))
    );

    fixture.resume(&parent);
    fixture.settled(&parent, 1).await;
    assert_eq!(
        fixture.delivery_prompts(),
        [format!(
            "[ByteBite Code] Delegated task {} (Child) [completed]:\nreply to hold:child",
            task.task_id
        )]
    );
    assert_eq!(
        fixture.task(&parent, &task.task_id).delivery,
        DeliveryState::Delivered
    );
    assert!(fixture.queue_of(&parent).entries.is_empty());

    let fixture = relaunch(fixture, workspace.path(), store.path(), &ENDPOINT).await;
    assert!(fixture.queue_of(&parent).entries.is_empty());
    assert_eq!(
        fixture.task(&parent, &task.task_id).delivery,
        DeliveryState::Delivered
    );
    assert_eq!(
        fixture.delivery_notices(&parent),
        ["Delegated task ended: Child"]
    );
    assert!(fixture.delivery_prompts().is_empty());
}

/// Quit interrupts a running child; the next launch settles its task
/// interrupted and queues one delivery, held as Quit holds every queue,
/// also when the parent's own last Turn completed.
#[tokio::test]
async fn quit_then_relaunch_queues_one_held_delivery() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;

    let fixture = relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await;
    let settled = fixture.task(&parent, &task.task_id);
    assert_eq!(
        (settled.state, settled.delivery),
        (TaskState::Interrupted, DeliveryState::Queued)
    );
    let failure = settled.failure.clone().unwrap();
    assert!(failure.starts_with("Application closed"), "{failure}");
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    assert!(queue.paused);
    assert_eq!(
        queue.pause_reason.as_deref(),
        Some("Application restarted or closed")
    );
    assert_eq!(
        fixture.entries(&parent).pop().unwrap().1.state,
        SubagentState::Stopped
    );
    let entry_id = queue.entries[0].id.clone();

    let fixture = relaunch(fixture, workspace.path(), store.path(), &ENDPOINT).await;
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].id, entry_id);

    fixture.resume(&parent);
    fixture.settled(&parent, 1).await;
    let prompts = fixture.delivery_prompts();
    assert_eq!(prompts.len(), 1);
    assert!(
        prompts[0].starts_with(&format!(
            "[ByteBite Code] Delegated task {} (Child) [interrupted]:\n{failure}",
            task.task_id
        )),
        "{prompts:?}"
    );
    assert_eq!(
        fixture.task(&parent, &task.task_id).delivery,
        DeliveryState::Delivered
    );
}

/// Results that settle before their entry starts ride in it: three children
/// ending while their parent works reach it in one delivery Turn, which
/// records the three tasks.
#[tokio::test]
async fn three_children_settling_while_the_parent_works_ride_in_one_entry() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let mut tasks = vec![];
    for (brief, title) in [("hold:a", "A"), ("hold:b", "B"), ("hold:c", "C")] {
        tasks.push(
            fixture
                .delegate(&token, titled(brief, title))
                .await
                .unwrap(),
        );
    }
    fixture.received_all(&["hold:a", "hold:b", "hold:c"]).await;
    for (brief, task) in ["hold:a", "hold:b", "hold:c"].iter().zip(&tasks) {
        fixture.script.release(brief);
        fixture
            .until_delivery(&parent, &task.task_id, DeliveryState::Queued)
            .await;
    }
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].text, "Delegated tasks ended: A, B, C");
    let ids: Vec<String> = tasks.iter().map(|task| task.task_id.clone()).collect();
    assert_eq!(queue.entries[0].delegated_task_ids.as_ref(), Some(&ids));

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 1).await;
    let expected = tasks
        .iter()
        .zip(["a", "b", "c"])
        .map(|(task, name)| {
            format!(
                "Delegated task {} ({}) [completed]:\nreply to hold:{name}",
                task.task_id,
                name.to_uppercase()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    assert_eq!(
        fixture.delivery_prompts(),
        [format!("[ByteBite Code] {expected}")]
    );
    for task in &tasks {
        assert_eq!(
            fixture.task(&parent, &task.task_id).delivery,
            DeliveryState::Delivered
        );
    }
    assert_eq!(fixture.delivery_notices(&parent).len(), 1);
    // The delivery Turn records the tasks it delivers, so its opening line
    // can name each child instead of a bare notice.
    let turns = fixture
        .engine
        .read_session_history(&parent, HistoryWindow::Latest)
        .unwrap()
        .entries;
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0].delegated_task_ids, None);
    assert_eq!(turns[1].delegated_task_ids.as_ref(), Some(&ids));
}

/// A child whose Turn ends while a task it delegated runs still owes that
/// result: its task settles only after the delivery Turn that takes it.
#[tokio::test]
async fn a_child_whose_own_child_still_runs_stays_running() {
    let (fixture, _store) = checked_fixture().await;
    fixture.allow_depth(2);
    let (parent, token) = fixture.session("hold:parent").await;
    let child = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let child_token = fixture.script.token("hold:child");
    let grandchild = fixture
        .delegate(&child_token, titled("hold:grandchild", "Grandchild"))
        .await
        .unwrap();
    fixture.received_all(&["hold:grandchild"]).await;
    fixture.script.release("hold:child");
    fixture.settled(&child.session_id, 0).await;
    // Settlement runs in the commit that ended the Turn; nothing settled.
    assert_eq!(
        fixture.task(&parent, &child.task_id).state,
        TaskState::Running
    );
    assert!(fixture.queue_of(&parent).entries.is_empty());

    fixture.script.release("hold:grandchild");
    // The grandchild's result reaches the child as a delivery Turn of its own.
    fixture.settled(&child.session_id, 1).await;
    fixture
        .until_delivery(&parent, &child.task_id, DeliveryState::Queued)
        .await;
    let grandchild_prompt = format!(
        "[ByteBite Code] Delegated task {} (Grandchild) [completed]:\nreply to hold:grandchild",
        grandchild.task_id
    );
    let settled = fixture.task(&parent, &child.task_id);
    assert_eq!(settled.state, TaskState::Completed);
    assert_eq!(
        settled.result,
        Some(format!("reply to {grandchild_prompt}"))
    );
    assert_eq!(
        fixture
            .task(&child.session_id, &grandchild.task_id)
            .delivery,
        DeliveryState::Delivered
    );
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 1).await;
    assert_eq!(fixture.delivery_prompts().len(), 2);
}

/// The parent's Stop disposes a delivery queued and not started; the result
/// stays on the task and its child entry.
#[tokio::test]
async fn a_parent_stop_disposes_a_queued_delivery() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("quick", "Quick"))
        .await
        .unwrap();
    fixture
        .until_delivery(&parent, &task.task_id, DeliveryState::Queued)
        .await;
    fixture.stop_turn(&parent);
    fixture.settled(&parent, 0).await;
    let disposed = fixture.task(&parent, &task.task_id);
    assert_eq!(
        (disposed.state, disposed.delivery),
        (TaskState::Completed, DeliveryState::Disposed)
    );
    assert_eq!(disposed.result.as_deref(), Some("reply to quick"));
    assert!(fixture.queue_of(&parent).entries.is_empty());
    assert_eq!(
        fixture.entries(&parent).pop().unwrap().1.result.as_deref(),
        Some("reply to quick")
    );
    // Nothing starts afterwards either.
    fixture.follow(&parent, "next");
    fixture.settled(&parent, 1).await;
    assert!(fixture.delivery_prompts().is_empty());
}

/// A failed child's error leads its delivery text; a result too long for
/// the delivery's 16,000 bytes points to the child Session instead.
#[tokio::test]
async fn a_failed_childs_error_leads_and_a_long_result_points_to_its_session() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let failing = fixture
        .delegate(&token, titled("fail:child", "Failing"))
        .await
        .unwrap();
    let long = fixture
        .delegate(&token, titled(&"x".repeat(17_000), "Long"))
        .await
        .unwrap();
    for task in [&failing, &long] {
        fixture
            .until_delivery(&parent, &task.task_id, DeliveryState::Queued)
            .await;
    }
    let failed = fixture.task(&parent, &failing.task_id);
    assert_eq!(failed.state, TaskState::Failed);
    assert_eq!(failed.failure.as_deref(), Some("failed on fail:child"));
    assert!(fixture.task(&parent, &long.task_id).result_truncated);

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 1).await;
    let prompts = fixture.delivery_prompts();
    assert_eq!(prompts.len(), 1);
    assert!(
        prompts[0].contains(&format!(
            "Delegated task {} (Failing) [failed]:\nfailed on fail:child\n\npartial work",
            failing.task_id
        )),
        "{prompts:?}"
    );
    assert!(prompts[0].contains(&format!(
        "Delegated task {} (Long) [completed]. Use read_session with session_id `{}`",
        long.task_id, long.session_id
    )));
    assert!(prompts[0].len() < 1_000);
    let cursor = lookup_cursor(&prompts[0]);
    assert_eq!(
        fixture.read_report(&token, &long.session_id, cursor).await,
        format!("reply to {}", "x".repeat(17_000))
    );
}

/// A delivery Turn runs with the parent's latest model selection and work
/// modes, those the user chose for its next Turn while the child worked,
/// not those of the Turn that delegated (fifth outside review).
#[tokio::test]
async fn a_delivery_takes_the_parents_next_model_and_modes() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:child", "Child")])
        .await;
    fixture.configure(&parent, modes("full"));
    let revision = {
        let state = fixture.engine.0.lock_state().unwrap();
        provider_checks::session_catalog(&state, &state.sessions[&parent].summary)
            .unwrap()
            .1
            .to_string()
    };
    fixture.accept(Command::ConfigureSessionModel {
        command_id: id(),
        session_id: parent.clone(),
        expected_provider_instance: "default".into(),
        expected_catalog_revision: revision,
        model_selection: ModelSelection {
            provider: "Peer".into(),
            model: "model-b".into(),
            effort: None,
            modes: vec![],
        },
    });
    fixture.script.release("hold:child");
    fixture
        .until_delivery(&parent, &tasks[0].task_id, DeliveryState::Delivered)
        .await;
    fixture.settled(&parent, 1).await;
    let state = fixture.engine.0.lock_state().unwrap();
    let delivery = state.sessions[&parent].detail.turns.last().unwrap();
    assert_eq!(delivery.work_modes, Some(modes("full")));
    assert_eq!(delivery.runtime_mode, "full");
    assert_eq!(delivery.model_selection.model, "model-b");
}

/// A parent whose Turn ran in a mode its provider no longer offers after a
/// restart (OpenCode keeping only Full access, D-76) gets its delivery in
/// the mode it continues in, so Resume delivers the result instead of
/// holding it as a mode no longer supported (fifth outside review).
#[tokio::test]
async fn a_delivery_queued_after_its_parents_mode_was_dropped_still_starts() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session_in("edits", "hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 1).await;
    fixture.engine.shutdown().await;
    drop(fixture);

    let fixture = fixture_offering(
        workspace.path(),
        Some(store.path()),
        &RELAUNCHED,
        Some("edits"),
    );
    fixture.checked().await;
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].work_modes, Some(modes("safe")));
    assert_eq!(queue.entries[0].runtime_mode, "safe");
    fixture.resume(&parent);
    fixture
        .until_delivery(&parent, &task.task_id, DeliveryState::Delivered)
        .await;
    fixture.settled(&parent, 2).await;
    assert_eq!(fixture.delivery_prompts().len(), 1);
}

/// A background task's continuation repeats the latest Turn's settings, as
/// the queued messages spec says, but never a mode the provider no longer
/// offers, so the queue cannot hold it as unsupported.
#[tokio::test]
async fn a_background_continuation_never_carries_a_dropped_mode() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (session, _) = fixture.session_in("edits", "quick").await;
    fixture.settled(&session, 1).await;
    fixture.engine.shutdown().await;
    drop(fixture);

    let fixture = fixture_offering(
        workspace.path(),
        Some(store.path()),
        &RELAUNCHED,
        Some("edits"),
    );
    fixture.checked().await;
    let mut state = fixture.engine.0.lock_state().unwrap();
    fixture
        .engine
        .load_latest_turn(&mut state, &session)
        .unwrap();
    let record = BackgroundTaskRecord {
        generation: "generation".into(),
        provider_id: "task".into(),
        task: BackgroundTask {
            short_label: None,
            id: "task".into(),
            turn_id: None,
            item_id: None,
            kind: BackgroundTaskKind::Command,
            label: "build".into(),
            started_at_ms: 0,
            state: BackgroundTaskState::Ended {
                after_turn: None,
                reason: BackgroundTaskEnd::Exited,
                exit_code: Some(0),
                at_ms: 0,
            },
            output_revision: "0".into(),
            output_while_running: false,
        },
        output: BackgroundTaskOutput {
            tail: String::new(),
            revision: "0".into(),
            dropped_bytes: "0".into(),
        },
    };
    let Some(EntityUpdate::SessionChanged { session: summary }) =
        crate::provider_continuation::enqueue(&state, &session, &record)
    else {
        panic!("no continuation queued");
    };
    let entry = summary.queue.entries.last().unwrap();
    assert_eq!(entry.work_modes, Some(modes("safe")));
    assert_eq!(entry.runtime_mode, "safe");
}

/// A parent, its child and the child's child, each with a Turn held
/// working: the tasks, root first. Past the owner's depth 1, for the paths
/// a deeper tree takes.
async fn three_levels(fixture: &Fixture) -> (String, AgentDelegate, AgentDelegate) {
    fixture.allow_depth(2);
    let (parent, token) = fixture.session("hold:parent").await;
    let child = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let grandchild = fixture
        .delegate(
            &fixture.script.token("hold:child"),
            titled("hold:grandchild", "Grandchild"),
        )
        .await
        .unwrap();
    fixture.received_all(&["hold:grandchild"]).await;
    (parent, child, grandchild)
}

/// The parent's Stop reaches every delegated descendant in its own hold of
/// the lock: when the Stop's receipt returns, each descendant's Turn is
/// already stopping and each task cancelled, and no result is delivered.
#[tokio::test]
async fn a_tree_stopped_from_its_root_leaves_no_active_turn_and_no_delivery() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, child, grandchild) = three_levels(&fixture).await;
    fixture.stop_turn(&parent);
    for (owner, task) in [(&parent, &child), (&child.session_id, &grandchild)] {
        assert_ne!(fixture.latest_status(&task.session_id), TurnStatus::Working);
        let cancelled = fixture.task(owner, &task.task_id);
        assert_eq!(
            (cancelled.state, cancelled.delivery),
            (TaskState::Cancelled, DeliveryState::Disposed)
        );
    }
    for (session, position) in [
        (&parent, 0),
        (&child.session_id, 0),
        (&grandchild.session_id, 0),
    ] {
        fixture.settled(session, position).await;
        assert_eq!(fixture.latest_status(session), TurnStatus::Interrupted);
        assert!(fixture.queue_of(session).entries.is_empty());
    }
    for (owner, task) in [(&parent, &child), (&child.session_id, &grandchild)] {
        assert_eq!(
            fixture.task(owner, &task.task_id).state,
            TaskState::Cancelled
        );
        assert_eq!(
            fixture.entries(owner).pop().unwrap().1.state,
            SubagentState::Stopped
        );
    }
    assert!(fixture.delivery_prompts().is_empty());
}

/// A sibling that settled before the Stop keeps its result; its owed
/// delivery is disposed with the rest.
#[tokio::test]
async fn a_settled_sibling_keeps_its_result_when_the_parent_stops() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let settled = fixture
        .delegate(&token, titled("quick", "Quick"))
        .await
        .unwrap();
    let running = fixture
        .delegate(&token, titled("hold:slow", "Slow"))
        .await
        .unwrap();
    fixture
        .until_delivery(&parent, &settled.task_id, DeliveryState::Queued)
        .await;
    fixture.received_all(&["hold:slow"]).await;
    fixture.stop_turn(&parent);
    fixture.settled(&running.session_id, 0).await;
    let kept = fixture.task(&parent, &settled.task_id);
    assert_eq!(
        (kept.state, kept.result.as_deref(), kept.delivery),
        (
            TaskState::Completed,
            Some("reply to quick"),
            DeliveryState::Disposed
        )
    );
    assert_eq!(
        fixture.task(&parent, &running.task_id).state,
        TaskState::Cancelled
    );
    let entries = fixture.entries(&parent);
    assert_eq!(entries[0].1.state, SubagentState::Completed);
    assert_eq!(entries[0].1.result.as_deref(), Some("reply to quick"));
    assert_eq!(entries[1].1.state, SubagentState::Stopped);
    fixture.settled(&parent, 0).await;
    assert!(fixture.delivery_prompts().is_empty());
}

/// `stop_session` on the caller's own child is the user's Stop there, as T3
/// Code's thread interrupt is: the child's descendants are stopped with no
/// delivery, and the child's task ends interrupted and its result is
/// delivered. Cancelling is `task_cancel`'s.
#[tokio::test]
async fn stop_session_on_ones_own_child_is_the_users_stop_and_delivers_its_result() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, child, grandchild) = three_levels(&fixture).await;
    let token = fixture.script.token("hold:parent");
    let stopped = fixture.stop(&token, &child.session_id, None).await.unwrap();
    assert_eq!(stopped.result, AgentStopResult::Stopping);
    let cancelled = fixture.task(&child.session_id, &grandchild.task_id);
    assert_eq!(
        (cancelled.state, cancelled.delivery),
        (TaskState::Cancelled, DeliveryState::Disposed)
    );
    fixture
        .until_delivery(&parent, &child.task_id, DeliveryState::Queued)
        .await;
    assert_eq!(
        fixture.task(&parent, &child.task_id).state,
        TaskState::Interrupted
    );
    assert!(fixture.queue_of(&child.session_id).entries.is_empty());
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 1).await;
    let prompts = fixture.delivery_prompts();
    assert_eq!(prompts.len(), 1);
    assert!(
        prompts[0].starts_with(&format!(
            "[ByteBite Code] Delegated task {} (Child) [interrupted]",
            child.task_id
        )),
        "{prompts:?}"
    );
}

impl Fixture {
    fn archive(&self, session: &str) -> CommandReceipt {
        self.engine.dispatch(Command::ArchiveSession {
            command_id: id(),
            session_id: session.into(),
        })
    }

    fn archive_with_tasks(&self, session: &str, tasks: ArchiveDelegatedTasks) -> CommandReceipt {
        self.engine.dispatch(Command::ArchiveWithDelegatedTasks {
            command_id: id(),
            session_id: session.into(),
            tasks,
        })
    }

    fn archived(&self, session: &str) -> bool {
        self.engine.0.lock_state().unwrap().sessions[session]
            .summary
            .archive
            .is_some()
    }

    /// The request to archive once the tasks end, as the Session publishes it.
    fn archive_wait(&self, session: &str) -> Option<ArchiveWait> {
        self.engine
            .read_session_control(session)
            .unwrap()
            .summary
            .archive_wait
            .map(|wait| *wait)
    }

    fn latest_turn_id(&self, session: &str) -> Option<String> {
        self.engine
            .read_session_control(session)
            .unwrap()
            .latest_turn
            .map(|turn| turn.id)
    }

    /// A parent whose Turn has settled while its children, held working,
    /// run on: the parent and the tasks.
    async fn idle_parent_with(
        &self,
        prompt: &str,
        children: &[(&str, &str)],
    ) -> (String, Vec<AgentDelegate>) {
        let (parent, token) = self.session(prompt).await;
        let mut tasks = vec![];
        for (brief, title) in children {
            tasks.push(self.delegate(&token, titled(brief, title)).await.unwrap());
        }
        let briefs: Vec<&str> = children.iter().map(|(brief, _)| *brief).collect();
        self.received_all(&briefs).await;
        self.script.release(prompt);
        self.settled(&parent, 0).await;
        (parent, tasks)
    }
}

/// Archive never interrupts work (owner, 2026-12-07): a parent whose
/// delegated tasks run is refused with a blocker of its own that names
/// them, and nothing changes.
#[tokio::test]
async fn archiving_a_parent_whose_tasks_run_is_refused_naming_them() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with(
            "hold:parent",
            &[("hold:a", "Review the diff"), ("hold:b", "Run the tests")],
        )
        .await;
    let refused = fixture.archive(&parent);
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some(
            "This Session has delegated tasks running: Review the diff, Run the tests. \
             Archive it when they end, or stop them and archive."
        )
    );
    // The refusal also names them typed, for the choice the archive offers.
    let named = tasks
        .iter()
        .map(|task| {
            let record = fixture.task(&parent, &task.task_id);
            RunningDelegatedTask {
                task_id: record.id,
                title: record.title,
                provider: record.provider,
                started_at_ms: record.started_at_ms,
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        refused.archive_blocker,
        Some(ArchiveBlocker::DelegatedTasks { tasks: named })
    );
    assert!(!fixture.archived(&parent));
    fixture.script.release("hold:a");
    until(|| fixture.task(&parent, &tasks[0].task_id).state != TaskState::Running).await;
    // The delivery Turn of the first runs, then one task still blocks.
    fixture.settled(&parent, 1).await;
    assert_eq!(
        fixture.archive(&parent).error.as_deref(),
        Some(
            "This Session has a delegated task running: Run the tests. Archive it when the \
             task ends, or stop it and archive."
        )
    );
    fixture.script.release("hold:b");
}

/// Stop them and archive: past every other blocker, the running tasks end
/// cancelled with no delivery, their children stop, and the parent is
/// archived in the same command. Another blocker refuses it untouched.
#[tokio::test]
async fn stopping_the_tasks_and_archiving_cancels_them_and_archives_now() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    // The parent's own working Turn still blocks it.
    let refused = fixture.archive_with_tasks(&parent, ArchiveDelegatedTasks::StopThem);
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains("working turn"));
    assert_eq!(
        fixture.task(&parent, &task.task_id).state,
        TaskState::Running
    );

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    let mut updates = fixture.engine.subscribe().events;
    let archived = fixture.archive_with_tasks(&parent, ArchiveDelegatedTasks::StopThem);
    assert!(archived.accepted, "{archived:?}");
    assert!(fixture.archived(&parent));
    let cancelled = fixture.task(&parent, &task.task_id);
    assert_eq!(
        (cancelled.state, cancelled.delivery),
        (TaskState::Cancelled, DeliveryState::Disposed)
    );
    fixture.settled(&task.session_id, 0).await;
    assert_eq!(
        fixture.latest_status(&task.session_id),
        TurnStatus::Interrupted
    );
    assert!(fixture.queue_of(&parent).entries.is_empty());
    assert!(fixture.delivery_prompts().is_empty());
    // The archive is announced once: its commit already carries no
    // running task (sixth outside review).
    let mut announced = 0;
    while let Ok(event) = updates.try_recv() {
        if matches!(&event.update, EngineUpdate::SessionArchived { session_id } if *session_id == parent)
        {
            announced += 1;
        }
    }
    assert_eq!(announced, 1);
}

/// Archive when they end: the parent stays until its last task ends, each
/// result is kept on its task and owed until the archive commits, and then
/// it is archived with every result disposed in that commit.
#[tokio::test]
async fn archiving_after_the_tasks_end_waits_for_the_last_and_delivers_nothing() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:a", "A"), ("hold:b", "B")])
        .await;
    let asked_at = fixture.latest_turn_id(&parent);
    let asked = fixture.archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd);
    assert!(asked.accepted, "{asked:?}");
    assert!(!fixture.archived(&parent));
    let waiting = Some(ArchiveWait {
        turn_id: asked_at,
        state: ArchiveWaitState::Waiting,
    });
    assert_eq!(
        fixture.archive_wait(&parent),
        waiting,
        "the Session says it waits"
    );
    // The plain archive is still refused, naming what it waits for.
    assert!(fixture.archive(&parent).archive_blocker.is_some());

    fixture.script.release("hold:a");
    until(|| fixture.task(&parent, &tasks[0].task_id).state == TaskState::Completed).await;
    let first = fixture.task(&parent, &tasks[0].task_id);
    assert_eq!(
        (first.delivery, first.result.as_deref()),
        (DeliveryState::Pending, Some("reply to hold:a"))
    );
    assert!(fixture.queue_of(&parent).entries.is_empty());
    assert!(!fixture.archived(&parent));

    assert_eq!(fixture.archive_wait(&parent), waiting);

    fixture.script.release("hold:b");
    until(|| fixture.archived(&parent)).await;
    assert_eq!(
        fixture.engine.0.lock_state().unwrap().sessions[&parent]
            .summary
            .archive_wait,
        None,
        "an archived Session waits for nothing"
    );
    for task in &tasks {
        assert_eq!(
            fixture.task(&parent, &task.task_id).delivery,
            DeliveryState::Disposed
        );
    }
    assert!(fixture.delivery_prompts().is_empty());
}

/// The user's message ends a request to archive after the tasks end, and
/// a result that settled before it is delivered as usual, not lost (fifth
/// outside review).
#[tokio::test]
async fn a_message_after_one_task_ended_ends_the_request_and_delivers_its_result() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:a", "A"), ("hold:b", "B")])
        .await;
    let asked_at = fixture.latest_turn_id(&parent);
    assert!(
        fixture
            .archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd)
            .accepted
    );
    fixture.script.release("hold:a");
    until(|| fixture.task(&parent, &tasks[0].task_id).state == TaskState::Completed).await;
    fixture.follow(&parent, "more work");
    // The request ended without an archive, and the Session says why where it was asked.
    assert_eq!(
        fixture.archive_wait(&parent),
        Some(ArchiveWait {
            turn_id: asked_at,
            state: ArchiveWaitState::NewWork,
        })
    );
    fixture
        .until_delivery(&parent, &tasks[0].task_id, DeliveryState::Delivered)
        .await;
    // Force the delivery Turn to overtake the poll for the user's Turn.
    fixture.settled(&parent, 1).await;
    fixture.script.release("hold:b");
    fixture
        .until_delivery(&parent, &tasks[1].task_id, DeliveryState::Delivered)
        .await;
    until(|| fixture.delivery_prompts().len() == 2).await;
    assert!(!fixture.archived(&parent));
}

/// Work an agent starts in the Session ends the request as the user's
/// message does: its result is delivered and the Session stays (fifth
/// outside review).
#[tokio::test]
async fn an_agents_message_ends_a_request_to_archive_after_the_tasks_end() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:child", "Child")])
        .await;
    assert!(
        fixture
            .archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd)
            .accepted
    );
    let (_, sender) = fixture.session("hold:sender").await;
    let sent = fixture
        .send(&sender, send_call(&parent, "from another Session", None))
        .await
        .unwrap();
    assert_eq!(sent.delivery, AgentDelivery::Started);
    fixture.settled(&parent, 1).await;
    fixture.script.release("hold:child");
    fixture
        .until_delivery(&parent, &tasks[0].task_id, DeliveryState::Delivered)
        .await;
    fixture.settled(&parent, 2).await;
    assert!(!fixture.archived(&parent));
    fixture.script.release("hold:sender");
}

/// The user cancels a waiting archive: the Session no longer shows it,
/// a result owed meanwhile is delivered as usual, and the last task's end
/// archives nothing.
#[tokio::test]
async fn cancelling_a_waiting_archive_delivers_the_results_and_keeps_the_session() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:a", "A"), ("hold:b", "B")])
        .await;
    assert!(
        fixture
            .archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd)
            .accepted
    );
    fixture.script.release("hold:a");
    until(|| fixture.task(&parent, &tasks[0].task_id).state == TaskState::Completed).await;
    assert_eq!(
        fixture.task(&parent, &tasks[0].task_id).delivery,
        DeliveryState::Pending
    );

    fixture.accept(Command::CancelArchiveWait {
        command_id: id(),
        session_id: parent.clone(),
    });
    assert_eq!(fixture.archive_wait(&parent), None);
    fixture
        .until_delivery(&parent, &tasks[0].task_id, DeliveryState::Delivered)
        .await;
    fixture.settled(&parent, 1).await;
    fixture.script.release("hold:b");
    fixture
        .until_delivery(&parent, &tasks[1].task_id, DeliveryState::Delivered)
        .await;
    fixture.settled(&parent, 2).await;
    assert!(!fixture.archived(&parent));
    assert_eq!(fixture.archive_wait(&parent), None);
    // Without a request, Cancel changes nothing.
    fixture.accept(Command::CancelArchiveWait {
        command_id: id(),
        session_id: parent.clone(),
    });
}

#[tokio::test]
async fn delayed_cancel_cannot_drop_a_new_archive_wait_on_the_same_turn() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, _) = fixture
        .idle_parent_with("hold:parent", &[("hold:child", "Child")])
        .await;
    let request = || {
        assert!(
            fixture
                .archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd)
                .accepted
        );
        let control = fixture.engine.read_session_control(&parent).unwrap();
        crate::LocalTarget::cancel_archive_wait(&control.epoch, &parent, control.sequence)
    };
    let cancel = || Command::CancelArchiveWait {
        command_id: id(),
        session_id: parent.clone(),
    };
    let old = request();
    let first = fixture.archive_wait(&parent).unwrap();
    fixture.accept(cancel());
    let current = request();
    assert_eq!(fixture.archive_wait(&parent), Some(first.clone()));
    let stale = fixture.engine.dispatch_current(cancel(), &old);
    assert!(!stale.accepted);
    assert_eq!(fixture.archive_wait(&parent), Some(first));
    // A repeated request is idempotent, and other engine events do not
    // change the identity of an existing wait.
    request();
    assert!(fixture.engine.dispatch_current(cancel(), &current).accepted);
    assert!(fixture.archive_wait(&parent).is_none());
    fixture.script.release("hold:child");
}

/// When the last task ends and something else blocks the archive, the
/// request ends, the Session says why, and the owed result is queued as
/// usual.
#[tokio::test]
async fn a_waiting_archive_another_blocker_refuses_says_why() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:child", "Child")])
        .await;
    let asked_at = fixture.latest_turn_id(&parent);
    assert!(
        fixture
            .archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd)
            .accepted
    );
    // A worktree cleanup cut off by a restart blocks every archive meanwhile.
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .recovering_worktrees
        .insert(parent.clone());
    fixture.script.release("hold:child");
    until(|| {
        fixture
            .archive_wait(&parent)
            .is_some_and(|wait| wait.state != ArchiveWaitState::Waiting)
    })
    .await;
    assert_eq!(
        fixture.archive_wait(&parent),
        Some(ArchiveWait {
            turn_id: asked_at,
            state: ArchiveWaitState::Blocked {
                reason: crate::session_worktrees::CLEANING_UP_WORKTREE.into(),
            },
        })
    );
    assert!(!fixture.archived(&parent));
    assert_ne!(
        fixture.task(&parent, &tasks[0].task_id).delivery,
        DeliveryState::Pending,
        "the result is queued as usual"
    );
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .recovering_worktrees
        .remove(&parent);
}

/// A restart drops a waiting archive and says nothing (owner, 2026-12-07):
/// the Session stays, shows no wait, and its tasks recover as after Quit.
#[tokio::test]
async fn a_restart_drops_a_waiting_archive_silently() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:child", "Child")])
        .await;
    assert!(
        fixture
            .archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd)
            .accepted
    );
    assert!(fixture.archive_wait(&parent).is_some());

    let fixture = relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await;
    assert_eq!(fixture.archive_wait(&parent), None);
    assert!(!fixture.archived(&parent));
    let settled = fixture.task(&parent, &tasks[0].task_id);
    assert_eq!(
        (settled.state, settled.delivery),
        (TaskState::Interrupted, DeliveryState::Queued)
    );
}

/// Stopping the tasks and archiving is all or nothing: when the archive
/// cannot be written, no task is cancelled and no child stopped (fifth
/// outside review).
#[tokio::test]
async fn stopping_the_tasks_and_archiving_commits_nothing_when_the_archive_fails() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, tasks) = fixture
        .idle_parent_with("hold:parent", &[("hold:a", "A"), ("hold:b", "B")])
        .await;
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .execute_batch(
            "CREATE TRIGGER reject_archive BEFORE UPDATE ON sessions
             WHEN json_extract(NEW.payload,'$.archive') IS NOT NULL
             BEGIN SELECT RAISE(ABORT,'injected archive failure'); END;",
        )
        .unwrap();
    let refused = fixture.archive_with_tasks(&parent, ArchiveDelegatedTasks::StopThem);
    assert!(!refused.accepted, "{refused:?}");
    assert!(!fixture.archived(&parent));
    for task in &tasks {
        assert_eq!(
            fixture.task(&parent, &task.task_id).state,
            TaskState::Running
        );
        assert_eq!(fixture.latest_status(&task.session_id), TurnStatus::Working);
    }
}

/// While a child belongs to a task, a crash settles that task. A later
/// independent Turn in the same Session follows the ordinary setting.
#[tokio::test]
async fn only_independent_work_in_a_child_counts_down_after_a_crash() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    fixture.accept(Command::SaveSetting {
        command_id: id(),
        setting: Setting {
            key: "general.autoContinue".into(),
            value: true.into(),
        },
    });
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:stream-task", "Child"))
        .await
        .unwrap();
    let child = &task.session_id;
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;

    // A prompt alone is not eligible. Wait for an actual saved provider Item.
    async fn observe_work(fixture: &Fixture, child: &str, prompt: &str) {
        let turn = fixture.working_turn(child);
        fixture.script.release(&format!("{prompt}#stream"));
        until(move || {
            fixture
                .saved_items(child)
                .iter()
                .any(|item| item.turn_id == turn && item.kind == ItemKind::AssistantMessage)
        })
        .await;
    }
    observe_work(&fixture, child, "hold:stream-task").await;
    crash(fixture, store.path()).await;

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    let offer = fixture
        .engine
        .read_session_control(child)
        .unwrap()
        .restart_continuation
        .unwrap();
    assert!(offer.can_continue && offer.auto_continue_at.is_none());
    assert_eq!(offer.turn_id, task.turn_id);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(11)).await;
    tokio::time::resume();
    assert!(fixture.script.prompts.lock().unwrap().is_empty());
    fixture.accept(Command::ContinueInterruptedTurn {
        command_id: id(),
        session_id: child.clone(),
        turn_id: offer.turn_id,
    });
    fixture.settled(child, 1).await;
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 1);
    assert_eq!(
        fixture.task(&parent, &task.task_id).state,
        TaskState::Interrupted
    );
    assert!(fixture.queue_of(&parent).paused);

    fixture.follow(child, "hold:stream-user");
    observe_work(&fixture, child, "hold:stream-user").await;
    crash(fixture, store.path()).await;
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let offer = fixture
        .engine
        .read_session_control(child)
        .unwrap()
        .restart_continuation
        .unwrap();
    assert!(offer.auto_continue_at.is_some());
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(11)).await;
    tokio::time::resume();
    fixture.settled(child, 3).await;
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_delegated_limit_waits_for_resume_but_a_later_user_turn_can_arm() {
    let (fixture, _store) = checked_fixture().await;
    fixture.accept(Command::SaveSetting {
        command_id: id(),
        setting: Setting {
            key: "general.autoResumeLimited".into(),
            value: true.into(),
        },
    });
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("fail:future reset", "Child"))
        .await
        .unwrap();
    let child = &task.session_id;
    fixture.settled(child, 0).await;
    let limit = || {
        fixture
            .engine
            .read_session_control(child)
            .unwrap()
            .summary
            .limit
            .unwrap()
    };
    assert_eq!(
        fixture.task(&parent, &task.task_id).state,
        TaskState::Failed
    );
    assert!(limit().resets_at_ms.is_some());
    assert!(limit().auto_resume_at_ms.is_none());

    fixture.accept(Command::ResumeLimitedTurn {
        command_id: id(),
        session_id: child.clone(),
        turn_id: task.turn_id,
    });
    fixture.settled(child, 1).await;
    assert_eq!(fixture.latest_status(child), TurnStatus::Completed);
    fixture.follow(child, "fail:future reset");
    fixture.settled(child, 2).await;
    let armed = limit();
    assert!(armed.auto_resume_at_ms.is_some());
    assert_eq!(armed.auto_resume_at_ms, armed.resets_at_ms);
    fixture.accept(Command::SetLimitAutoResume {
        command_id: id(),
        session_id: child.clone(),
        turn_id: armed.turn_id,
        enabled: false,
    });
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 4);
    fixture.stop_turn(&parent);
}

/// An unexpected restart (no Quit) cuts a running child: the next launch
/// settles its task interrupted, its child entry shows it stopped, and one
/// delivery waits in the parent's queue, held, as after Quit; nothing else
/// alerts (the owner's answer of 2026-12-07 to question 6).
#[tokio::test]
async fn a_child_cut_by_an_unexpected_restart_settles_interrupted_and_waits_held() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    // No shutdown: the child's Turn is still saved working.
    crash(fixture, store.path()).await;

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    assert_eq!(
        fixture.latest_status(&task.session_id),
        TurnStatus::Interrupted
    );
    let settled = fixture.task(&parent, &task.task_id);
    assert_eq!(
        (settled.state, settled.delivery),
        (TaskState::Interrupted, DeliveryState::Queued)
    );
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    assert!(queue.paused);
    assert_eq!(
        queue.pause_reason.as_deref(),
        Some("Application restarted or closed")
    );
    assert_eq!(
        fixture.entries(&parent).pop().unwrap().1.state,
        SubagentState::Stopped
    );
    fixture.resume(&parent);
    fixture.settled(&parent, 1).await;
    let prompts = fixture.delivery_prompts();
    assert_eq!(prompts.len(), 1);
    assert!(
        prompts[0].starts_with(&format!(
            "[ByteBite Code] Delegated task {} (Child) [interrupted]",
            task.task_id
        )),
        "{prompts:?}"
    );
}

/// A failed child whose partial reply is too long for the delivery still
/// reports its failure, ahead of the pointer to its Session (fifth outside
/// review).
#[test]
fn a_failure_leads_its_delivery_also_when_the_result_is_cut() {
    let task = DelegatedTask {
        id: "task".into(),
        parent_session_id: "parent".into(),
        origin_turn_id: "turn".into(),
        entry_item_id: "entry".into(),
        child_session_id: "child".into(),
        child_turn_id: "child turn".into(),
        parent_task_id: None,
        brief: "brief".into(),
        role: None,
        title: "Failing".into(),
        provider_instance: "default".into(),
        provider: "Peer".into(),
        model: "model-a".into(),
        effort: None,
        runtime_mode: None,
        interaction_mode: None,
        isolation: Default::default(),
        state: TaskState::Failed,
        result: Some("x".repeat(crate::delegated_tasks::DELIVERY_BYTES)),
        result_item_id: None,
        result_truncated: true,
        failure: Some("The provider stopped".into()),
        started_at_ms: 0.0,
        settled_at_ms: Some(1.0),
        delivery: DeliveryState::Queued,
        delivery_entry_id: Some("entry".into()),
    };
    let mut first = task.clone();
    first.id = id();
    first.failure = None;
    first.state = TaskState::Completed;
    first.result = Some("y".repeat(15_900));
    first.result_truncated = false;
    let mut second = task.clone();
    second.id = id();
    second.result_item_id = Some(id());
    let mut failure = task.clone();
    failure.id = id();
    failure.result_truncated = false;
    failure.result = None;
    let combined = crate::delegated_tasks::delivery_prompt(
        &[first.clone(), second.clone(), failure.clone()],
        |_| true,
    );
    assert!(
        combined.len() <= crate::delegated_tasks::DELIVERY_BYTES,
        "batch size {}",
        combined.len()
    );
    assert!(
        [first, second, failure]
            .iter()
            .all(|record| combined.contains(&record.id))
    );
    assert!(combined.contains("The provider stopped"));
    assert_eq!(
        crate::delegated_tasks::delivery_prompt(&[task], |_| true),
        "Delegated task task (Failing) [failed]:\nThe provider stopped\n\n\
         Use read_session with session_id `child` to read the result."
    );
}

/// A brief past what an entry keeps is cut on the child entry, whose saved
/// header holds it, and stays whole in the task; an entry saved whole
/// before the cut, past the size a history read accepts, is cut as the
/// history opens, so the parent's history still reads (sixth outside
/// review).
#[tokio::test]
async fn a_long_brief_is_cut_on_its_entry_and_an_older_one_as_history_opens() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let brief = format!("hold:child {}", "word ".repeat(23_000));
    fixture
        .delegate(&token, titled(&brief, "Long"))
        .await
        .unwrap();
    let (entry, saved) = fixture.entries(&parent).pop().unwrap();
    let kept = saved.brief.unwrap();
    assert!(kept.len() <= 8 * 1024, "{}", kept.len());
    assert!(kept.starts_with("hold:child word") && kept.ends_with('…'));
    assert_eq!(
        fixture.tasks(&parent)[0].brief,
        brief,
        "the task keeps it whole"
    );

    // As an entry saved before the cut: 300,000 bytes of brief.
    {
        let state = fixture.engine.0.lock_state().unwrap();
        let changed = state
            .store
            .as_ref()
            .unwrap()
            .connection
            .execute(
                "UPDATE paging_items SET header=json_set(header,'$.subagent.brief',?2) WHERE id=?1",
                rusqlite::params![entry.id, "é".repeat(150_000)],
            )
            .unwrap();
        assert_eq!(changed, 1);
    }
    let fixture = relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await;
    let entries = fixture
        .engine
        .read_session_subagents(&parent, HistoryWindow::Latest)
        .unwrap()
        .entries;
    let brief = entries[0].subagent.as_ref().unwrap().brief.clone().unwrap();
    assert!(brief.len() <= 8 * 1024 && brief.ends_with('…'));
    let state = fixture.engine.0.lock_state().unwrap();
    assert!(
        state
            .storage
            .as_ref()
            .is_none_or(|storage| storage.fault.is_none()),
        "{:?}",
        state.storage
    );
}

/// A settled child deleted before its result reaches the parent: with the
/// owner's depth 1 this is what a deleted "middle" child can still be, a
/// child gone while its task, its entry and its delivery remain. The task
/// and the parent's line keep the result, and it is delivered once (spec,
/// "The child is deleted"). The relaunch releases the child's runtime, as
/// a Session holding one cannot be deleted.
#[tokio::test]
async fn a_deleted_settled_child_still_delivers_its_result_once() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let large = fixture
        .delegate(&token, titled(&"x".repeat(17_000), "Large"))
        .await
        .unwrap();
    fixture
        .until_delivery(&parent, &large.task_id, DeliveryState::Queued)
        .await;
    let task = fixture
        .delegate(&token, titled("quick", "Quick"))
        .await
        .unwrap();
    fixture
        .until_delivery(&parent, &task.task_id, DeliveryState::Queued)
        .await;
    let fixture = relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await;
    fixture.accept(Command::DeleteSession {
        command_id: id(),
        session_id: large.session_id.clone(),
        remove_worktree: false,
    });
    fixture.accept(Command::DeleteSession {
        command_id: id(),
        session_id: task.session_id.clone(),
        remove_worktree: false,
    });
    assert!(
        fixture
            .engine
            .read_session_control(&task.session_id)
            .is_err()
    );
    let kept = fixture.task(&parent, &task.task_id);
    assert_eq!(
        (kept.state, kept.delivery, kept.result.as_deref()),
        (
            TaskState::Completed,
            DeliveryState::Queued,
            Some("reply to quick")
        )
    );
    assert_eq!(
        fixture.entries(&parent).pop().unwrap().1.result.as_deref(),
        Some("reply to quick")
    );
    fixture.resume(&parent);
    fixture
        .until_delivery(&parent, &task.task_id, DeliveryState::Delivered)
        .await;
    fixture.settled(&parent, 1).await;
    let delivered = fixture.delivery_prompts();
    assert_eq!(delivered.len(), 1, "{delivered:?}");
    assert!(
        !delivered[0].contains("read_session"),
        "no pointer to a deleted Session"
    );
    assert!(delivered[0].contains("task_status"));
    assert!(delivered[0].contains("reply to quick"), "{delivered:?}");
    fixture.follow(&parent, "hold:inspect deleted");
    until(|| {
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, text)| text == "hold:inspect deleted")
    })
    .await;
    let token = fixture.script.token("hold:inspect deleted");
    let batch = fixture
        .task_wait(&token, Some(vec![large.task_id.clone()]), 1)
        .await
        .unwrap();
    let excerpt = &batch.tasks[0];
    let full = fixture.task_status(&token, &large.task_id).await.unwrap();
    assert!(full.result.as_ref().unwrap().len() > excerpt.result.as_ref().unwrap().len());
    assert!(excerpt.next.as_deref().unwrap().contains("task_status"));
    assert!(full.next.as_deref().unwrap().contains("deleted"));
}

#[tokio::test]
async fn an_unconfirmed_delivery_survives_failure_stop_and_reopen() {
    enum Gap {
        Failure,
        Stop,
        LateReply,
        LateSuccess,
        Crash,
        Limit,
    }
    for gap in [
        Gap::Failure,
        Gap::Stop,
        Gap::Crash,
        Gap::Limit,
        Gap::LateReply,
        Gap::LateSuccess,
    ] {
        let store = tempfile::tempdir().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let fixture = fixture_in(workspace.path(), Some(store.path()));
        fixture.checked().await;
        let (parent, token) = fixture.session("hold:parent").await;
        let task = fixture
            .delegate(&token, titled("hold:child", "Child"))
            .await
            .unwrap();
        fixture.script.release("hold:child");
        fixture
            .until_delivery(&parent, &task.task_id, DeliveryState::Queued)
            .await;
        let entry = fixture.queue_of(&parent).entries[0].id.clone();
        fixture
            .script
            .block_delivery
            .store(true, std::sync::atomic::Ordering::SeqCst);
        fixture.script.release("hold:parent");
        tokio::time::timeout(
            Duration::from_secs(5),
            fixture.script.delivery_entered.notified(),
        )
        .await
        .unwrap();
        let attempt = fixture.working_turn(&parent);
        // A child status arriving in the same window is not a new launch.
        fixture.engine.ingest(
            &parent,
            &attempt,
            ProviderEvent::Subagent {
                event: bytebite_code_provider::protocol::SubagentEvent {
                    reference: "late-result".into(),
                    state: Some(SubagentState::Completed),
                    ..Default::default()
                },
            },
        );
        let fixture = if matches!(gap, Gap::Crash) {
            crash(fixture, store.path()).await;
            let fresh = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
            fresh.checked().await;
            fresh
        } else {
            match gap {
                Gap::Stop => fixture.stop_turn(&parent),
                Gap::LateReply | Gap::LateSuccess => {
                    fixture.stop_turn(&parent);
                    let event = if matches!(gap, Gap::LateReply) {
                        ProviderEvent::Text {
                            text: "Already processed".into(),
                        }
                    } else {
                        ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        }
                    };
                    fixture.engine.ingest(&parent, &attempt, event);
                }
                Gap::Limit => fixture.script.limit_delivery.notify_one(),
                Gap::Failure => fixture.script.fail_delivery.notify_one(),
                Gap::Crash => unreachable!(),
            }
            fixture.settled(&parent, 1).await;
            relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await
        };
        if matches!(gap, Gap::LateReply | Gap::LateSuccess) {
            assert_eq!(
                fixture.task(&parent, &task.task_id).delivery,
                DeliveryState::Delivered
            );
            assert!(fixture.queue_of(&parent).entries.is_empty());
            assert!(fixture.delivery_prompts().is_empty());
            continue;
        }
        assert_eq!(
            fixture.task(&parent, &task.task_id).delivery,
            DeliveryState::Queued
        );
        let queue = fixture.queue_of(&parent);
        assert!(queue.paused);
        assert_eq!(queue.entries[0].id, entry);
        assert_eq!(
            queue.entries[0].delivery_turn_id.as_deref(),
            Some(attempt.as_str())
        );
        if matches!(gap, Gap::Limit) {
            fixture.accept(Command::ResumeLimitedTurn {
                command_id: id(),
                session_id: parent.clone(),
                turn_id: attempt,
            });
        } else {
            fixture.resume(&parent);
        }
        fixture.settled(&parent, 2).await;
        let delivered = fixture
            .engine
            .read_session_control(&parent)
            .unwrap()
            .latest_turn
            .unwrap();
        assert_eq!(
            delivered.delegated_task_ids.as_deref(),
            Some(std::slice::from_ref(&task.task_id))
        );
        assert!(delivered.user_message.is_none());
        assert!(delivered.opening_notice.is_some());
        let prompts = fixture.script.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 1);
        assert!(
            prompts[0]
                .1
                .starts_with("[ByteBite Code] This may repeat a result")
        );
        assert!(prompts[0].1.ends_with("reply to hold:child"));
        let generation = prompts[0].0;
        drop(prompts);
        if matches!(gap, Gap::Limit) {
            use bytebite_code_provider::background_task::{BackgroundEvent, DescribedTask};
            for event in [
                BackgroundEvent::Observed(DescribedTask {
                    id: "job".into(),
                    item_reference: None,
                    kind: bytebite_code_contracts::BackgroundTaskKind::Command,
                    label: "job".into(),
                    output_while_running: true,
                }),
                BackgroundEvent::Ended {
                    id: "job".into(),
                    exit_code: Some(0),
                    stopped: false,
                    request_continuation: false,
                },
            ] {
                fixture.engine.ingest_background_task(
                    &parent,
                    Some(&delivered.id),
                    generation,
                    event,
                );
            }
            let crate::provider_continuation::Admission::Started(wake, _) = fixture
                .engine
                .admit_provider_continuation(&parent, generation, "job", std::time::Instant::now())
            else {
                panic!("the verified retry must allow a background continuation")
            };
            fixture.engine.ingest(
                &parent,
                &wake,
                ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                },
            );
        }
        assert!(fixture.queue_of(&parent).entries.is_empty());
        assert_eq!(
            fixture.task(&parent, &task.task_id).delivery,
            DeliveryState::Delivered
        );
    }
}

/// The provider's first work can be a native spawn, without any parent text.
#[tokio::test]
async fn a_native_launch_only_confirms_delivery_after_the_prompt() {
    for race in [
        DeliveryRace::Settings,
        DeliveryRace::LeadingWake,
        DeliveryRace::WakeAtWrite,
        DeliveryRace::PromptAtWrite,
        DeliveryRace::AfterWrite,
    ] {
        let sent = !matches!(race, DeliveryRace::Settings | DeliveryRace::LeadingWake);
        let confirmed = matches!(race, DeliveryRace::PromptAtWrite | DeliveryRace::AfterWrite);
        let store = tempfile::tempdir().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let fixture = fixture_in(workspace.path(), Some(store.path()));
        fixture.checked().await;
        let (parent, token) = fixture.session("hold:parent").await;
        let task = fixture
            .delegate(&token, titled("hold:child", "Child"))
            .await
            .unwrap();
        fixture.script.release("hold:child");
        fixture
            .until_delivery(&parent, &task.task_id, DeliveryState::Queued)
            .await;
        let entry = fixture.queue_of(&parent).entries[0].id.clone();
        *fixture.script.delivery_race.lock().unwrap() = Some(race);
        fixture.script.release("hold:parent");
        fixture.settled(&parent, 1).await;
        assert_eq!(fixture.delivery_prompts().len(), usize::from(sent));
        assert_eq!(fixture.latest_status(&parent), TurnStatus::Failed);
        let fixture = relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await;
        assert!(fixture.saved_items(&parent).iter().any(|item| {
            item.subagent
                .as_ref()
                .is_some_and(|child| child.title == "Native check")
        }));
        assert_eq!(
            fixture.task(&parent, &task.task_id).delivery,
            if confirmed {
                DeliveryState::Delivered
            } else {
                DeliveryState::Queued
            }
        );
        let queue = fixture.queue_of(&parent);
        if confirmed {
            assert!(queue.entries.is_empty());
        } else {
            assert!(queue.paused);
            assert_eq!(queue.entries[0].id, entry);
        }
        assert!(fixture.script.prompts.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn a_failed_request_notice_stays_queued_while_the_child_still_asks() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();
    until(|| !fixture.queue_of(&parent).entries.is_empty()).await;
    let request = fixture.queue_of(&parent).entries[0]
        .child_request_id
        .clone()
        .unwrap();
    fixture
        .script
        .block_delivery
        .store(true, std::sync::atomic::Ordering::SeqCst);
    fixture.script.release("hold:parent");
    fixture.script.fail_delivery.notify_one();
    fixture.settled(&parent, 1).await;
    let queue = fixture.queue_of(&parent);
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].child_request_id.as_ref(), Some(&request));
    fixture.resume(&parent);
    fixture.settled(&parent, 2).await;
    assert!(fixture.queue_of(&parent).entries.is_empty());
    assert!(
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, text)| text.starts_with(NOTICE))
    );
}

#[tokio::test]
async fn deleting_a_parent_removes_only_its_delegated_sessions_atomically() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (other, _) = fixture.session("other").await;
    let (parent, token) = fixture.session("hold:parent").await;
    let child = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    fixture.accept(Command::PauseQueue {
        command_id: id(),
        session_id: parent.clone(),
    });
    let delete = || fixture.engine.dispatch_delete(id(), parent.clone(), false);
    assert!(!delete().await.accepted);
    for session in [&parent, &child.session_id] {
        assert!(fixture.engine.read_session_control(session).is_ok());
    }
    fixture.script.release("hold:child");
    fixture
        .until_delivery(&parent, &child.task_id, DeliveryState::Queued)
        .await;
    let receipt = delete().await;
    assert!(receipt.accepted, "{receipt:?}");
    let fixture = relaunch(fixture, workspace.path(), store.path(), &RELAUNCHED).await;
    for session in [&parent, &child.session_id] {
        assert!(
            fixture.engine.read_session_control(session).is_err(),
            "{session}"
        );
    }
    assert!(fixture.engine.read_session_control(&other).is_ok());
    assert!(fixture.tasks(&parent).is_empty());
    fixture.engine.shutdown().await;
}

#[tokio::test]
async fn archive_expiry_removes_the_parents_unarchived_children() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, children) = fixture
        .idle_parent_with("hold:parent", &[("hold:a", "A"), ("hold:b", "B")])
        .await;
    assert!(
        fixture
            .archive_with_tasks(&parent, ArchiveDelegatedTasks::AfterTheyEnd)
            .accepted
    );
    fixture.script.release("hold:a");
    fixture.script.release("hold:b");
    until(|| fixture.archived(&parent)).await;
    for child in &children {
        assert!(!fixture.archived(&child.session_id));
    }
    let child = &children[0].session_id;
    fixture.accept(Command::PauseQueue {
        command_id: id(),
        session_id: child.clone(),
    });
    fixture.accept(Command::QueueMessage {
        command_id: id(),
        session_id: child.clone(),
        text: "pending work".into(),
        stopping_turn_id: None,
        model_selection: fixture.engine.detail(child).unwrap().session.turns[0]
            .model_selection
            .clone(),
    });
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .archive_clock_offset_ms = 4.0 * 86_400_000.0;
    fixture.accept(Command::SaveSetting {
        command_id: id(),
        setting: Setting {
            key: ARCHIVE_RETENTION_SETTING_KEY.into(),
            value: 3.into(),
        },
    });
    assert!(fixture.archived(&parent));
    assert!(!fixture.archived(&children[1].session_id));
    fixture.accept(Command::RemoveQueuedMessage {
        command_id: id(),
        session_id: child.clone(),
        message_id: fixture.queue_of(child).entries[0].id.clone(),
    });
    fixture
        .engine
        .sweep_inactive(&mut fixture.engine.0.lock_state().unwrap());
    until(|| fixture.engine.read_session_control(&parent).is_err()).await;
    assert!(fixture.tasks(&parent).is_empty());
    for child in children {
        assert!(
            fixture
                .engine
                .read_session_control(&child.session_id)
                .is_err()
        );
    }
    fixture.engine.shutdown().await;
}
