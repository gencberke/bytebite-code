//! `task_status` and `task_cancel` against the real engine (GEN-69), on the
//! scripted peers of the agent call tests: a parent follows and cancels its
//! own delegated tasks, and a result it read itself is not delivered again.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::{DelegatedTask, DeliveryState, TaskState};
use bytebite_code_contracts::SubagentState;
use bytebite_code_contracts::agent_calls::{
    AgentTask, AgentTaskCancel, AgentTaskDelivery, AgentTaskStatus, DelegateCall, TaskCall,
};

fn titled(brief: &str, title: &str) -> DelegateCall {
    DelegateCall {
        title: Some(title.into()),
        ..delegate_call(brief)
    }
}

impl Fixture {
    pub(super) async fn task_status(
        &self,
        token: &str,
        task_id: &str,
    ) -> Result<AgentTask, AgentCallFailure> {
        let call = AgentCall::TaskStatus(TaskCall {
            task_id: task_id.into(),
        });
        match self.call(token, call).await {
            Ok(Some(AgentReply::TaskStatus(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    async fn task_cancel(
        &self,
        token: &str,
        task_id: &str,
    ) -> Result<AgentTaskCancel, AgentCallFailure> {
        let call = AgentCall::TaskCancel(TaskCall {
            task_id: task_id.into(),
        });
        match self.call(token, call).await {
            Ok(Some(AgentReply::TaskCancel(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    fn stored_task(&self, parent: &str, task_id: &str) -> DelegatedTask {
        self.tasks(parent)
            .into_iter()
            .find(|task| task.id == task_id)
            .unwrap()
    }

    fn delivered_prompts(&self) -> Vec<String> {
        self.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .map(|(_, prompt)| prompt.clone())
            .filter(|prompt| prompt.starts_with("[ByteBite Code] Delegated task "))
            .collect()
    }

    fn queued(&self, session: &str) -> Vec<bytebite_code_contracts::QueuedMessage> {
        self.engine
            .read_session_control(session)
            .unwrap()
            .summary
            .queue
            .entries
    }
}

/// A result its parent read through `task_status` before its delivery entry
/// started is acknowledged: it leaves the entry it shared, and the delivery
/// Turn carries only the others (spec, result delivery).
#[tokio::test]
async fn a_result_read_before_its_entry_starts_leaves_the_entry_and_is_not_delivered() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let first = fixture
        .delegate(&token, titled("quick a", "A"))
        .await
        .unwrap();
    let second = fixture
        .delegate(&token, titled("quick b", "B"))
        .await
        .unwrap();
    for task in [&first, &second] {
        until(|| fixture.stored_task(&parent, &task.task_id).delivery == DeliveryState::Queued)
            .await;
    }
    // The two settle in either order and ride in one entry.
    let mut carried = fixture.queued(&parent)[0]
        .delegated_task_ids
        .clone()
        .unwrap();
    carried.sort();
    let mut both = vec![first.task_id.clone(), second.task_id.clone()];
    both.sort();
    assert_eq!(carried, both);

    let read = fixture.task_status(&token, &first.task_id).await.unwrap();
    assert_eq!(
        (read.status, read.result.as_deref(), read.delivery),
        (
            AgentTaskStatus::Completed,
            Some("reply to quick a"),
            AgentTaskDelivery::Acknowledged
        )
    );
    assert_eq!(
        (read.session_id.as_str(), read.next),
        (first.session_id.as_str(), None)
    );
    let acknowledged = fixture.stored_task(&parent, &first.task_id);
    assert_eq!(
        (acknowledged.delivery, acknowledged.delivery_entry_id),
        (DeliveryState::Acknowledged, None)
    );
    let queue = fixture.queued(&parent);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].text, "Delegated task ended: B");
    assert_eq!(
        queue[0].delegated_task_ids.as_deref(),
        Some(&[second.task_id.clone()][..])
    );
    // Reading it again changes nothing.
    let again = fixture.task_status(&token, &first.task_id).await.unwrap();
    assert_eq!(again.delivery, AgentTaskDelivery::Acknowledged);

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 1).await;
    assert_eq!(
        fixture.delivered_prompts(),
        [format!(
            "[ByteBite Code] Delegated task {} (B) [completed]:\nreply to quick b",
            second.task_id
        )]
    );
    assert_eq!(
        fixture.stored_task(&parent, &first.task_id).delivery,
        DeliveryState::Acknowledged
    );
    assert_eq!(
        fixture.stored_task(&parent, &second.task_id).delivery,
        DeliveryState::Delivered
    );
}

/// An entry whose only result was read leaves the queue: no delivery Turn
/// follows the parent's Turn.
#[tokio::test]
async fn an_entry_left_empty_by_a_read_leaves_the_queue() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("quick", "Quick"))
        .await
        .unwrap();
    until(|| fixture.stored_task(&parent, &task.task_id).delivery == DeliveryState::Queued).await;
    fixture.task_status(&token, &task.task_id).await.unwrap();
    assert!(fixture.queued(&parent).is_empty());

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    // A later Turn of the user's own starts at the next position: no
    // delivery Turn took one.
    fixture.follow(&parent, "next");
    fixture.settled(&parent, 1).await;
    assert!(fixture.delivered_prompts().is_empty());
}

/// A running task reports its child and what to do next, and only its
/// parent can read or cancel it.
#[tokio::test]
async fn the_task_tools_answer_only_the_parent_and_report_a_running_task() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let running = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(
        (running.status, running.delivery, running.open_requests),
        (AgentTaskStatus::Running, AgentTaskDelivery::Pending, 0)
    );
    assert_eq!(running.title, "Child");
    assert_eq!(running.result, None);
    assert!(running.next.unwrap().contains("task_wait"));

    let (_, other) = fixture.session("hold:other").await;
    let child_token = fixture.script.token("hold:child");
    for token in [&other, &child_token] {
        assert_eq!(
            code(fixture.task_status(token, &task.task_id).await),
            AgentErrorCode::TaskNotFound
        );
        assert_eq!(
            code(fixture.task_cancel(token, &task.task_id).await),
            AgentErrorCode::TaskNotFound
        );
    }
    assert_eq!(
        code(fixture.task_status(&token, "no-such-task").await),
        AgentErrorCode::TaskNotFound
    );
    assert_eq!(
        fixture.stored_task(&parent, &task.task_id).state,
        TaskState::Running
    );
    for prompt in ["hold:child", "hold:other", "hold:parent"] {
        fixture.script.release(prompt);
    }
}

/// `task_cancel` ends a running task cancelled with no delivery and stops
/// its child; an ended task keeps its state, result and delivery; a caller
/// whose Turn ended can cancel nothing.
#[tokio::test]
async fn task_cancel_cancels_a_running_task_and_keeps_an_ended_ones_result() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let slow = fixture
        .delegate(&token, titled("hold:slow", "Slow"))
        .await
        .unwrap();
    let quick = fixture
        .delegate(&token, titled("quick", "Quick"))
        .await
        .unwrap();
    fixture.received_all(&["hold:slow"]).await;
    until(|| fixture.stored_task(&parent, &quick.task_id).delivery == DeliveryState::Queued).await;

    let cancelled = fixture.task_cancel(&token, &slow.task_id).await.unwrap();
    assert_eq!(cancelled.status, AgentTaskStatus::Cancelled);
    let stored = fixture.stored_task(&parent, &slow.task_id);
    assert_eq!(
        (stored.state, stored.delivery),
        (TaskState::Cancelled, DeliveryState::Disposed)
    );
    assert_ne!(fixture.latest_status(&slow.session_id), TurnStatus::Working);
    fixture.settled(&slow.session_id, 0).await;
    assert_eq!(fixture.entries(&parent)[0].1.state, SubagentState::Stopped);

    let kept = fixture.task_cancel(&token, &quick.task_id).await.unwrap();
    assert_eq!(kept.status, AgentTaskStatus::Completed);
    let stored = fixture.stored_task(&parent, &quick.task_id);
    assert_eq!(
        (stored.state, stored.delivery, stored.result.as_deref()),
        (
            TaskState::Completed,
            DeliveryState::Queued,
            Some("reply to quick")
        )
    );

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 1).await;
    assert_eq!(
        fixture.delivered_prompts(),
        [format!(
            "[ByteBite Code] Delegated task {} (Quick) [completed]:\nreply to quick",
            quick.task_id
        )]
    );
    assert_eq!(
        code(fixture.task_cancel(&token, &quick.task_id).await),
        AgentErrorCode::CallerNotActive
    );
}

/// A cancellation the store refuses is the call's failure: the agent is
/// not told its task still runs as if it had been asked nothing (fifth
/// outside review).
#[tokio::test]
async fn task_cancel_reports_a_refused_write_as_an_endpoint_error() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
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
            "CREATE TRIGGER reject_task_write BEFORE UPDATE ON delegated_tasks
             BEGIN SELECT RAISE(ABORT,'injected task failure'); END;",
        )
        .unwrap();
    assert_eq!(
        code(fixture.task_cancel(&token, &task.task_id).await),
        AgentErrorCode::EndpointError
    );
    assert_eq!(
        fixture.stored_task(&parent, &task.task_id).state,
        TaskState::Running
    );
}
