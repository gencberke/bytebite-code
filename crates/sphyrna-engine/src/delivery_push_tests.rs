//! Pushed result deliveries against the real engine (GEN-69, D-79), on the
//! scripted peers of the agent call tests: a result that settles while its
//! parent's Turn works and takes steering is steered into that Turn once;
//! a refused or unconfirmed push falls back to the delivery Turn, an open
//! `task_wait` covering the task returns it instead, and a parent whose
//! Turn takes no steering is left as before.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::{DelegatedTask, DeliveryState};
use sphyrna_contracts::agent_calls::{
    AgentTaskDelivery, AgentTaskStatus, AgentTaskWait, DelegateCall, TaskWaitCall,
};
use sphyrna_contracts::{QueuedMessage, SteerStatus};

const LEAD: &str = "[ByteBite Code] A task you delegated has ended. This is not a message from the user. Go on with your work.";
const REPEAT: &str = "This may repeat a result you already received.";

fn titled(brief: &str, title: &str) -> DelegateCall {
    DelegateCall {
        title: Some(title.into()),
        ..delegate_call(brief)
    }
}

/// What the provider receives for one completed task.
fn result_of(task_id: &str, title: &str, brief: &str) -> String {
    format!("Delegated task {task_id} ({title}) [completed]:\nreply to {brief}")
}

impl Fixture {
    async fn steerable(&self, session: &str) {
        until(|| {
            self.engine
                .read_session_control(session)
                .is_ok_and(|control| control.summary.steerable_turn_id.is_some())
        })
        .await;
    }

    fn pushes(&self) -> Vec<String> {
        self.script.steers.lock().unwrap().clone()
    }

    async fn until_pushes(&self, count: usize) {
        until(|| self.script.steers.lock().unwrap().len() == count).await;
    }

    fn delivery_entries(&self, session: &str) -> Vec<QueuedMessage> {
        self.engine
            .read_session_control(session)
            .unwrap()
            .summary
            .queue
            .entries
    }

    fn pushed_task(&self, parent: &str, task_id: &str) -> DelegatedTask {
        self.tasks(parent)
            .into_iter()
            .find(|task| task.id == task_id)
            .unwrap()
    }

    async fn until_task(&self, parent: &str, task_id: &str, delivery: DeliveryState) {
        until(|| self.pushed_task(parent, task_id).delivery == delivery).await;
    }

    fn latest_steer_status(&self, session: &str) -> Option<SteerStatus> {
        self.engine
            .read_session_control(session)
            .unwrap()
            .summary
            .latest_steer
            .map(|steer| steer.status)
    }

    /// Every delivery Turn's provider input, a repeated one included.
    fn delivery_turn_prompts(&self) -> Vec<String> {
        self.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .map(|(_, prompt)| prompt.clone())
            .filter(|prompt| prompt.starts_with("Delegated task ") || prompt.starts_with(REPEAT))
            .collect()
    }

    async fn wait_for_tasks(
        &self,
        token: &str,
        task_ids: Option<Vec<String>>,
        seconds: u32,
    ) -> AgentTaskWait {
        let call = AgentCall::TaskWait(TaskWaitCall {
            task_ids,
            timeout_seconds: Some(seconds),
        });
        match self.call(token, call).await {
            Ok(Some(AgentReply::TaskWait(reply))) => reply,
            other => panic!("unexpected answer {other:?}"),
        }
    }

    /// The parent's Turn `prompt` ends and the user's next message takes
    /// the next position: no delivery Turn started between them.
    async fn ends_without_delivery_turn(&self, parent: &str, prompt: &str) {
        self.script.release(prompt);
        self.settled(parent, 0).await;
        self.follow(parent, "next");
        self.settled(parent, 1).await;
        assert!(self.delivery_turn_prompts().is_empty());
    }
}

/// A child ends while its parent works in a steerable Turn: its result is
/// steered into that Turn behind the lead line, the steer's notice shows
/// the entry's text and names the task, and once the provider applies it
/// the task is delivered, its entry gone, and no delivery Turn follows.
#[tokio::test]
async fn a_result_is_pushed_into_the_working_turn_and_never_delivered_again() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");

    fixture
        .until_task(&parent, &task.task_id, DeliveryState::Delivered)
        .await;
    assert_eq!(
        fixture.pushes(),
        [format!(
            "{LEAD}\n{}",
            result_of(&task.task_id, "Child", "hold:child")
        )]
    );
    assert!(fixture.delivery_entries(&parent).is_empty());
    assert_eq!(
        fixture.latest_steer_status(&parent),
        Some(SteerStatus::Applied)
    );
    let notice = fixture
        .saved_items(&parent)
        .into_iter()
        .find(|item| item.delegated_task_ids.is_some())
        .expect("the push's notice");
    assert_eq!(
        (notice.kind, notice.text.as_str()),
        (ItemKind::Notice, "Delegated task ended: Child")
    );
    assert_eq!(
        notice.delegated_task_ids,
        Some(vec![task.task_id.clone()].into_boxed_slice())
    );

    fixture.ends_without_delivery_turn(&parent, prompt).await;
    assert_eq!(fixture.pushes().len(), 1);
}

/// Only the push is marked as the app's own text: the user's steer into the
/// same Turn reaches the provider unmarked.
#[tokio::test]
async fn only_a_pushed_result_is_marked_as_the_apps_own_text() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let control = fixture.engine.read_session_control(&parent).unwrap();
    let receipt = fixture.engine.dispatch(Command::SteerTurn {
        command_id: id(),
        session_id: parent.clone(),
        expected_turn_id: control.summary.steerable_turn_id.clone().unwrap(),
        expected_provider_instance: control.summary.provider_instance.clone(),
        text: "Also check the tests.".into(),
        skills: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Applied)).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");
    fixture
        .until_task(&parent, &task.task_id, DeliveryState::Delivered)
        .await;

    assert_eq!(fixture.pushes()[0], "Also check the tests.");
    assert_eq!(
        *fixture.script.app_composed_steers.lock().unwrap(),
        [false, true]
    );
    fixture.ends_without_delivery_turn(&parent, prompt).await;
}

/// The provider refuses the push: the entry and its task stay queued, no
/// second push is offered to that Turn, and one delivery Turn takes the
/// result after the Turn ends.
#[tokio::test]
async fn a_refused_push_leaves_the_result_to_the_delivery_turn() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-refusing parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");

    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Rejected)).await;
    assert_eq!(fixture.pushes().len(), 1);
    let queued = fixture.pushed_task(&parent, &task.task_id);
    assert_eq!(queued.delivery, DeliveryState::Queued);
    let entries = fixture.delivery_entries(&parent);
    assert_eq!(entries.len(), 1);
    assert_eq!(
        queued.delivery_entry_id.as_deref(),
        Some(entries[0].id.as_str())
    );
    assert_eq!(entries[0].possible_repeat, None);

    fixture.script.release(prompt);
    fixture.settled(&parent, 1).await;
    assert_eq!(
        fixture.delivery_turn_prompts(),
        [result_of(&task.task_id, "Child", "hold:child")]
    );
    assert_eq!(
        fixture.pushed_task(&parent, &task.task_id).delivery,
        DeliveryState::Delivered
    );
    assert_eq!(fixture.pushes().len(), 1);
}

/// The parent's agent waits for its task in a steerable Turn: the wait
/// returns the result, nothing is pushed, and nothing is delivered again.
#[tokio::test]
async fn an_open_task_wait_covering_the_task_returns_it_instead_of_a_push() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;

    let (waited, ()) = tokio::join!(
        fixture.wait_for_tasks(&token, Some(vec![task.task_id.clone()]), 10),
        async {
            until(|| {
                fixture
                    .engine
                    .0
                    .lock_state()
                    .unwrap()
                    .open_task_waits
                    .open_for(&parent)
            })
            .await;
            fixture.script.release("hold:child");
        }
    );
    assert_eq!(waited.tasks.len(), 1);
    assert_eq!(
        (waited.tasks[0].result.as_deref(), waited.tasks[0].delivery),
        (Some("reply to hold:child"), AgentTaskDelivery::Acknowledged)
    );
    // The wait's end offers the Turn nothing more.
    until(|| {
        !fixture
            .engine
            .0
            .lock_state()
            .unwrap()
            .open_task_waits
            .open_for(&parent)
    })
    .await;
    assert!(fixture.pushes().is_empty());
    assert!(fixture.delivery_entries(&parent).is_empty());
    fixture.ends_without_delivery_turn(&parent, prompt).await;
    assert!(fixture.pushes().is_empty());
}

/// While a push is submitting, `task_status` and `task_wait` neither return
/// nor acknowledge its result, and a task that settles meanwhile takes a
/// new entry, pushed once the first push is applied.
#[tokio::test]
async fn a_result_being_pushed_is_not_read_and_a_later_one_waits_for_its_own_push() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-deferred parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let first = fixture
        .delegate(&token, titled("hold:first", "First"))
        .await
        .unwrap();
    let second = fixture
        .delegate(&token, titled("hold:second", "Second"))
        .await
        .unwrap();
    fixture.received_all(&["hold:first", "hold:second"]).await;
    fixture.script.release("hold:first");
    fixture.until_pushes(1).await;
    assert_eq!(
        fixture.latest_steer_status(&parent),
        Some(SteerStatus::Submitting)
    );

    let status = fixture.task_status(&token, &first.task_id).await.unwrap();
    assert_eq!(
        (
            status.status,
            status.result.as_deref(),
            status.delivery,
            status.next.as_deref()
        ),
        (
            AgentTaskStatus::Completed,
            None,
            AgentTaskDelivery::Queued,
            Some("Its result is being delivered to you in this Turn.")
        )
    );
    let waited = fixture
        .wait_for_tasks(
            &token,
            Some(vec![first.task_id.clone(), second.task_id.clone()]),
            1,
        )
        .await;
    assert!(waited.timed_out);
    assert_eq!(
        waited
            .tasks
            .iter()
            .map(|task| task.task_id.as_str())
            .collect::<Vec<_>>(),
        [second.task_id.as_str()]
    );
    assert_eq!(
        fixture.pushed_task(&parent, &first.task_id).delivery,
        DeliveryState::Queued
    );

    fixture.script.release("hold:second");
    until(|| fixture.delivery_entries(&parent).len() == 2).await;
    let entries = fixture.delivery_entries(&parent);
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.delegated_task_ids.clone().unwrap())
            .collect::<Vec<_>>(),
        [vec![first.task_id.clone()], vec![second.task_id.clone()]]
    );
    assert_eq!(fixture.pushes().len(), 1);

    fixture.script.answer_steer(prompt);
    fixture
        .until_task(&parent, &first.task_id, DeliveryState::Delivered)
        .await;
    fixture.until_pushes(2).await;
    assert_eq!(
        fixture.pushes()[1],
        format!(
            "{LEAD}\n{}",
            result_of(&second.task_id, "Second", "hold:second")
        )
    );
    fixture.script.answer_steer(prompt);
    fixture
        .until_task(&parent, &second.task_id, DeliveryState::Delivered)
        .await;
    assert!(fixture.delivery_entries(&parent).is_empty());
    fixture.ends_without_delivery_turn(&parent, prompt).await;
}

/// The Turn ends before the provider answers the push: the entry stays,
/// marked, and the delivery Turn that takes it says it may repeat.
#[tokio::test]
async fn an_unconfirmed_push_is_delivered_again_marked_as_a_possible_repeat() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-silent parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");
    fixture.until_pushes(1).await;

    fixture.script.release(prompt);
    fixture.settled(&parent, 1).await;
    assert_eq!(
        fixture.latest_steer_status(&parent),
        Some(SteerStatus::Uncertain)
    );
    assert_eq!(
        fixture.delivery_turn_prompts(),
        [format!(
            "{REPEAT}\n{}",
            result_of(&task.task_id, "Child", "hold:child")
        )]
    );
    assert_eq!(
        fixture.pushed_task(&parent, &task.task_id).delivery,
        DeliveryState::Delivered
    );
}

/// The app ends unexpectedly while a push is submitting: the next launch
/// records it uncertain, keeps the entry held and marked, and its delivery
/// Turn says it may repeat.
#[tokio::test]
async fn a_push_cut_by_an_unexpected_restart_is_delivered_again_marked() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let prompt = "hold:steerable-silent parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");
    fixture.until_pushes(1).await;
    // No shutdown, as a crash: the push is saved submitting.
    drop(fixture);
    until(|| crate::history_store::HistoryStore::open(store.path()).is_ok()).await;

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    assert_eq!(
        fixture.latest_steer_status(&parent),
        Some(SteerStatus::Uncertain)
    );
    let entries = fixture.delivery_entries(&parent);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].possible_repeat, Some(true));
    let queue = fixture
        .engine
        .read_session_control(&parent)
        .unwrap()
        .summary
        .queue;
    assert!(queue.paused);
    assert_eq!(
        fixture.pushed_task(&parent, &task.task_id).delivery,
        DeliveryState::Queued
    );

    let receipt = fixture.engine.dispatch(Command::ResumeQueue {
        command_id: id(),
        session_id: parent.clone(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    fixture.settled(&parent, 1).await;
    assert_eq!(
        fixture.delivery_turn_prompts(),
        [format!(
            "{REPEAT}\n{}",
            result_of(&task.task_id, "Child", "hold:child")
        )]
    );
    assert_eq!(
        fixture.pushed_task(&parent, &task.task_id).delivery,
        DeliveryState::Delivered
    );
}
