//! Delegated task settlement and result delivery against the real engine
//! (GEN-69), on the scripted peers of the agent call tests: a task settles
//! from its child's last Turn once the child owes nothing, and its result
//! reaches the parent's agent once, as a delivery Turn, also across Quit
//! and restart.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::{DelegatedTask, DeliveryState, TaskState};
use sphyrna_contracts::agent_calls::DelegateCall;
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
