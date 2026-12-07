//! Delegated task settlement and result delivery against the real engine
//! (GEN-69), on the scripted peers of the agent call tests: a task settles
//! from its child's last Turn once the child owes nothing, and its result
//! reaches the parent's agent once, as a delivery Turn, also across Quit
//! and restart.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::{DelegatedTask, DeliveryState, TaskState};
use sphyrna_contracts::agent_calls::{AgentDelegate, DelegateCall};
use sphyrna_contracts::{ItemKind, MessageQueue, SubagentState};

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
            .filter(|prompt| prompt.starts_with("Delegated task "))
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
            "Delegated task {} (Child) [completed]:\nreply to hold:child",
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
            "Delegated task {} (Child) [interrupted]:\n{failure}",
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
/// ending while their parent works reach it in one delivery Turn.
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
    assert_eq!(fixture.delivery_prompts(), [expected]);
    for task in &tasks {
        assert_eq!(
            fixture.task(&parent, &task.task_id).delivery,
            DeliveryState::Delivered
        );
    }
    assert_eq!(fixture.delivery_notices(&parent).len(), 1);
}

/// A child whose Turn ends while a task it delegated runs still owes that
/// result: its task settles only after the delivery Turn that takes it.
#[tokio::test]
async fn a_child_whose_own_child_still_runs_stays_running() {
    let (fixture, _store) = checked_fixture().await;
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
        "Delegated task {} (Grandchild) [completed]:\nreply to hold:grandchild",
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
        "Delegated task {} (Long) [completed]. Use read_session with session_id `{}` to read the result.",
        long.task_id, long.session_id
    )));
    assert!(prompts[0].len() < 1_000);
}

/// A parent, its child and the child's child, each with a Turn held
/// working: the tasks, root first.
async fn three_levels(fixture: &Fixture) -> (String, AgentDelegate, AgentDelegate) {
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

/// `stop_session` on the caller's own child cancels that task and stops its
/// descendants, delivering nothing; the user's Stop in a child stops its
/// descendants and delivers the child's interrupted result.
#[tokio::test]
async fn stopping_a_child_cancels_it_for_its_parent_and_delivers_it_for_the_user() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, child, grandchild) = three_levels(&fixture).await;
    let token = fixture.script.token("hold:parent");
    let stopped = fixture.stop(&token, &child.session_id, None).await.unwrap();
    assert_eq!(stopped.result, AgentStopResult::Stopping);
    assert_eq!(
        fixture.task(&parent, &child.task_id).state,
        TaskState::Cancelled
    );
    assert_eq!(
        fixture.task(&child.session_id, &grandchild.task_id).state,
        TaskState::Cancelled
    );
    fixture.settled(&grandchild.session_id, 0).await;
    fixture.settled(&child.session_id, 0).await;
    assert!(fixture.queue_of(&parent).entries.is_empty());
    assert!(fixture.queue_of(&child.session_id).entries.is_empty());

    // Another tree, stopped by the user inside the child.
    let child = fixture
        .delegate(&token, titled("hold:second child", "Second"))
        .await
        .unwrap();
    fixture.received_all(&["hold:second child"]).await;
    let grandchild = fixture
        .delegate(
            &fixture.script.token("hold:second child"),
            titled("hold:second grandchild", "Grandchild"),
        )
        .await
        .unwrap();
    fixture.received_all(&["hold:second grandchild"]).await;
    fixture.stop_turn(&child.session_id);
    assert_eq!(
        fixture.task(&child.session_id, &grandchild.task_id).state,
        TaskState::Cancelled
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
            "Delegated task {} (Second) [interrupted]",
            child.task_id
        )),
        "{prompts:?}"
    );
}
