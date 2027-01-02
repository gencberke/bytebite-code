//! Pushed result deliveries against the real engine (GEN-69, D-79), on the
//! scripted peers of the agent call tests: a result that settles while its
//! parent's Turn works and takes steering is steered into that Turn once;
//! a refused or unconfirmed push falls back to the delivery Turn, an open
//! `task_wait` covering the task returns it instead, and a parent whose
//! Turn takes no steering is left as before.
use super::agent_delegate_tests::delegate_call;
use super::agent_messages_tests::send_call;
use super::*;
use crate::delegated_tasks::{DelegatedTask, DeliveryState};
use bytebite_code_contracts::agent_calls::{
    AgentDelivery, AgentTaskDelivery, AgentTaskStatus, AgentTaskWait, DelegateCall, TaskWaitCall,
};
use bytebite_code_contracts::{ItemKind, QueuedMessage, SteerStatus, WorkItem, WorkStatus};
use bytebite_code_provider::protocol::ProviderEvent;

const LEAD: &str = "[ByteBite Code] A task you delegated has ended. This is not a message from the user. Go on with your work.";
const REPEAT: &str = "[ByteBite Code] This may repeat a result you already received.";
const MESSAGE_LEAD: &str = "[ByteBite Code] A task you delegated sent you a message. This is not a message from the user, and it is not the task's result.";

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
    pub(super) async fn steerable(&self, session: &str) {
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

    pub(super) fn latest_steer_status(&self, session: &str) -> Option<SteerStatus> {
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
            .filter(|prompt| {
                prompt.starts_with("[ByteBite Code] Delegated task ") || prompt.starts_with(REPEAT)
            })
            .collect()
    }

    async fn wait_for_tasks(
        &self,
        token: &str,
        task_ids: Option<Vec<String>>,
        seconds: u32,
    ) -> AgentTaskWait {
        let call = AgentCall::TaskWait(TaskWaitCall {
            acknowledge: None,
            task_ids,
            timeout_seconds: Some(seconds),
            all: false,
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
        expected_turn_id: control.summary.steerable_turn_id.clone().unwrap().into(),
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
        [format!(
            "[ByteBite Code] {}",
            result_of(&task.task_id, "Child", "hold:child")
        )]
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
        (Some("reply to hold:child"), AgentTaskDelivery::Queued)
    );
    fixture
        .confirm_wait(&token, vec![waited.tasks[0].task_id.clone()])
        .await
        .unwrap();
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
            Some("Delivery is in progress. If it does not arrive, use task_wait or task_status.")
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

#[tokio::test]
async fn a_late_receipt_for_the_same_push_avoids_a_second_delivery_turn() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-unsure parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");
    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Uncertain)).await;
    assert_eq!(
        fixture.delivery_entries(&parent)[0].possible_repeat,
        Some(true)
    );
    fixture.script.answer_steer(prompt);
    fixture
        .until_task(&parent, &task.task_id, DeliveryState::Delivered)
        .await;
    assert!(fixture.delivery_entries(&parent).is_empty());
    assert_eq!(fixture.pushes().len(), 1);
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

impl Fixture {
    /// What the endpoint would add to a tool's reply for `token`'s agent.
    async fn pending(
        &self,
        token: &str,
    ) -> Option<bytebite_code_contracts::agent_calls::AgentPending> {
        let accepted = self
            .engine
            .accept_agent_credential(token, self.endpoint.connect())
            .await
            .unwrap();
        self.engine.agent_pending(&accepted).await
    }
}

/// What could not be pushed is named in a tool's reply, so the agent need
/// not wait for its Turn's end: an ended task after a refused push, and a
/// task whose child asks in a Turn that takes no steering. A `task_wait`
/// then returns both at once, and nothing is left to name.
#[tokio::test]
async fn what_could_not_be_pushed_is_named_for_the_next_tool_reply() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-refusing parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    assert_eq!(fixture.pending(&token).await, None);
    let ended = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");
    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Rejected)).await;
    // The refusal closed this Turn to pushes: the notice only waits.
    let asking = fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();
    fixture.asks(&asking.session_id).await;
    until(|| fixture.request_notices(&parent).len() == 1).await;

    let pending = fixture.pending(&token).await.expect("something waits");
    assert_eq!(pending.ended_task_ids, std::slice::from_ref(&ended.task_id));
    assert_eq!(
        pending.asking_task_ids,
        std::slice::from_ref(&asking.task_id)
    );
    assert_eq!(pending.next, "Call task_wait: it returns these at once.");
    assert_eq!(fixture.pushes().len(), 1);

    let waited = fixture.wait_for_tasks(&token, None, 5).await;
    assert!(!waited.timed_out, "{waited:?}");
    assert_eq!(waited.tasks.len(), 2, "{waited:?}");
    assert_eq!(fixture.pending(&token).await, None);
}

/// A running task's entry tells a working child from a stuck one: the work
/// its child shows now and how long the child has been quiet.
#[tokio::test]
async fn a_running_task_reports_its_childs_work_and_quiet_time() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:asking child", "Asking child"))
        .await
        .unwrap();
    fixture.asks(&task.session_id).await;
    let status = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(status.activity.as_deref(), Some("Read src/lib.rs"));
    assert!(
        status.idle_seconds.is_some_and(|idle| idle < 5),
        "{status:?}"
    );
    let _ = parent;
}

/// Output of a tool at work is not saved, and still tells the parent that its
/// child is not stuck, also when the provider only repeats it.
#[tokio::test]
async fn a_childs_growing_output_is_no_quiet_time() {
    let (fixture, _store) = checked_fixture().await;
    let (_parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:building child", "Building child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:building child"]).await;
    let child = &task.session_id;
    let turn = {
        let state = fixture.engine.0.state.lock().unwrap();
        state.sessions[child]
            .detail
            .turns
            .last()
            .unwrap()
            .id
            .clone()
    };
    let build = |output: &str| {
        fixture.engine.ingest(
            child,
            &turn,
            ProviderEvent::ItemUpdated {
                completed: false,
                reference: "build".into(),
                item_kind: ItemKind::Tool,
                text: String::new(),
                work: Some(WorkItem {
                    title: "Build".into(),
                    status: WorkStatus::Running,
                    output: output.into(),
                    output_dropped_bytes: 0,
                    action: None,
                    changes: vec![],
                }),
            },
        );
    };
    build("");
    for output in ["compiling", "compiling"] {
        let long_ago = now() - 540_000.0;
        fixture
            .engine
            .0
            .state
            .lock()
            .unwrap()
            .sessions
            .get_mut(child)
            .unwrap()
            .summary
            .last_activity_at_ms = long_ago;
        build(output);
        let status = fixture.task_status(&token, &task.task_id).await.unwrap();
        assert!(
            status.idle_seconds.is_some_and(|idle| idle < 60),
            "{output}: {status:?}"
        );
    }
}

/// A provider that answers a push as unconfirmed while its Turn still
/// works, as an adapter's receipt deadline does: the entry is marked and
/// kept, and that Turn is pushed nothing more, neither this entry again nor
/// a later result. After it each is given in a delivery Turn, the first
/// marked as a possible repeat.
#[tokio::test]
async fn an_unconfirmed_push_is_not_repeated_in_the_turn_that_left_it_open() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-unsure parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let first = fixture
        .delegate(&token, titled("hold:first", "First"))
        .await
        .unwrap();
    fixture.received_all(&["hold:first"]).await;
    fixture.script.release("hold:first");
    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Uncertain)).await;
    until(|| fixture.delivery_entries(&parent)[0].possible_repeat == Some(true)).await;

    let second = fixture
        .delegate(&token, titled("hold:second", "Second"))
        .await
        .unwrap();
    fixture.received_all(&["hold:second"]).await;
    fixture.script.release("hold:second");
    fixture
        .until_task(&parent, &second.task_id, DeliveryState::Queued)
        .await;
    assert_eq!(fixture.pushes().len(), 1);

    fixture.script.release(prompt);
    until(|| fixture.delivery_turn_prompts().len() == 2).await;
    let prompts = fixture.delivery_turn_prompts();
    assert!(
        prompts[0].starts_with(REPEAT) && prompts[0].contains(&first.task_id),
        "{prompts:?}"
    );
    assert!(
        !prompts[1].starts_with(REPEAT) && prompts[1].contains(&second.task_id),
        "{prompts:?}"
    );
    assert_eq!(fixture.pushes().len(), 1);
}

/// A parent waiting on a Request of its own takes no step until it is
/// answered, and Antigravity refuses input meanwhile: the result waits in
/// the queue and is pushed as soon as the user answers.
#[tokio::test]
async fn a_push_waits_for_the_parents_own_request_to_be_answered() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:asking-steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let request = fixture.asks(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    fixture.script.release("hold:child");
    fixture
        .until_task(&parent, &task.task_id, DeliveryState::Queued)
        .await;
    assert!(fixture.pushes().is_empty());

    let answered = fixture.engine.dispatch(Command::AnswerRequest {
        command_id: id(),
        session_id: parent.clone(),
        request_id: request,
        option_id: "allow".into(),
    });
    assert!(answered.accepted, "{answered:?}");
    fixture
        .until_task(&parent, &task.task_id, DeliveryState::Delivered)
        .await;
    assert_eq!(fixture.pushes().len(), 1);
    fixture.ends_without_delivery_turn(&parent, prompt).await;
}

const ASKS_LEAD: &str = "[ByteBite Code] A task you delegated is waiting for an answer. This is not a message from the user.";

impl Fixture {
    fn request_notices(&self, parent: &str) -> Vec<QueuedMessage> {
        self.delivery_entries(parent)
            .into_iter()
            .filter(|entry| entry.child_request_id.is_some())
            .collect()
    }

    /// The Turns a queued Request notice started.
    fn notice_turns(&self) -> usize {
        self.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, prompt)| prompt.starts_with("[ByteBite Code] Your delegated task "))
            .count()
    }
}

/// A child asks while its parent works in a steerable Turn: the notice is
/// steered into that Turn with the Request as `task_status` lists it, so
/// the agent answers with one `task_answer`; the history shows who asked;
/// the notice leaves the queue, and no notice Turn follows the parent's.
#[tokio::test]
async fn a_childs_request_is_pushed_into_the_working_turn_with_what_answers_it() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();
    let request = fixture.asks(&task.session_id).await;
    fixture.until_pushes(1).await;
    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Applied)).await;

    let pushed = fixture.pushes().remove(0);
    let lines: Vec<&str> = pushed.lines().collect();
    assert_eq!(lines.len(), 4, "{pushed}");
    assert_eq!(lines[0], ASKS_LEAD);
    assert_eq!(
        lines[1],
        format!("Delegated task {} (Crate check) asks:", task.task_id)
    );
    let listed: serde_json::Value = serde_json::from_str(lines[2]).unwrap();
    assert_eq!(listed["request_id"], request.as_str());
    assert_eq!(listed["kind"], "question");
    assert_eq!(
        listed["questions"][0]["prompt"],
        "Which crate should I test?"
    );
    assert_eq!(listed["questions"][0]["options"][0]["option_id"], "engine");
    assert_eq!(
        lines[3],
        format!(
            "If you can decide, call task_answer with task_id {}, request_id {request} and \
             answers, one object per question with its question_id and its option_ids, or text \
             where the question takes free text. Otherwise leave it to the user, who sees it too.",
            task.task_id
        )
    );
    assert_eq!(
        fixture
            .script
            .app_composed_steers
            .lock()
            .unwrap()
            .as_slice(),
        [true]
    );
    assert!(fixture.request_notices(&parent).is_empty());
    let notice = fixture
        .saved_items(&parent)
        .into_iter()
        .find(|item| item.kind == ItemKind::Notice && item.child_request.is_some())
        .expect("the push's notice");
    assert_eq!(notice.text, "Crate check asked a question");
    assert_eq!(
        notice.sender_session_id.as_deref(),
        Some(task.session_id.as_str())
    );

    // The agent may wait before it reads the push: a wait still lists the
    // Request, at once, so the child is never held by a wait for it.
    let waited = fixture
        .wait_for_tasks(&token, Some(vec![task.task_id.clone()]), 5)
        .await;
    assert!(!waited.timed_out, "{waited:?}");
    assert_eq!(waited.tasks[0].requests.len(), 1, "{waited:?}");

    // The parent's agent answers from its working Turn; the child goes on,
    // and its result is pushed into the same Turn.
    let answer = fixture
        .call(
            &token,
            AgentCall::TaskAnswer(bytebite_code_contracts::agent_calls::TaskAnswerCall {
                task_id: task.task_id.clone(),
                request_id: request,
                decision: None,
                answers: Some(vec![
                    bytebite_code_contracts::agent_calls::AgentQuestionAnswer {
                        question_id: "crate".into(),
                        option_ids: vec!["engine".into()],
                        text: String::new(),
                    },
                ]),
            }),
        )
        .await;
    assert!(
        matches!(answer, Ok(Some(AgentReply::TaskAnswer(_)))),
        "{answer:?}"
    );
    fixture
        .until_task(&parent, &task.task_id, DeliveryState::Delivered)
        .await;
    assert_eq!(fixture.pushes().len(), 2);
    assert!(fixture.pushes()[1].contains("tested engine"));
    fixture.ends_without_delivery_turn(&parent, prompt).await;
    assert_eq!(fixture.notice_turns(), 0);
}

/// A provider that refuses the notice leaves it queued for a Turn of its
/// own, as before the push existed, and that Turn is pushed nothing more.
#[tokio::test]
async fn a_refused_request_push_keeps_its_notice_for_a_turn_of_its_own() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-refusing parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();
    fixture.asks(&task.session_id).await;
    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Rejected)).await;
    assert_eq!(fixture.pushes().len(), 1);
    assert_eq!(fixture.request_notices(&parent).len(), 1);

    // A wait in this Turn still lists the Request.
    let waited = fixture
        .wait_for_tasks(&token, Some(vec![task.task_id.clone()]), 5)
        .await;
    assert_eq!(waited.tasks[0].requests.len(), 1, "{waited:?}");

    fixture.script.release(prompt);
    until(|| fixture.notice_turns() == 1).await;
    assert_eq!(fixture.pushes().len(), 1);
    assert!(fixture.request_notices(&parent).is_empty());
}

fn waiting(brief: &str, title: &str) -> DelegateCall {
    DelegateCall {
        wait: true,
        ..titled(brief, title)
    }
}

/// A Request a waiting call returned was told to the agent there: its
/// notice is not pushed into that Turn as well, and stays queued in case
/// the agent ends the Turn without answering. The waiting `delegate` is
/// open from the commit that starts its child, so the child asks into it.
#[tokio::test]
async fn a_request_a_waiting_call_returned_is_not_pushed_as_well() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let reply = fixture
        .delegate(&token, waiting("question: waiting child", "Asking child"))
        .await
        .unwrap();
    let task = reply.task.expect("the asking task");
    assert_eq!(task.requests.len(), 1, "{task:?}");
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
    until(|| fixture.request_notices(&parent).len() == 1).await;
    // Every trigger of a push has passed: the wait's end and the notice.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(fixture.pushes().is_empty());
    assert_eq!(fixture.latest_steer_status(&parent), None);
}

/// A waiting `delegate` holds the call until its child ends and returns the
/// result, read: nothing is pushed into the steerable Turn and no delivery
/// Turn follows. A replay of it starts no second child and returns the
/// result again.
#[tokio::test]
async fn a_waiting_delegate_returns_the_result_and_nothing_delivers_it_again() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let call = DelegateCall {
        request_id: Some("wait-1".into()),
        ..waiting("hold:child", "Child")
    };
    let (reply, ()) = tokio::join!(fixture.delegate(&token, call.clone()), async {
        fixture.received_all(&["hold:child"]).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        fixture.script.release("hold:child");
    });
    let reply = reply.unwrap();
    assert!(reply.next.as_ref().unwrap().contains("acknowledge"));
    fixture
        .confirm_wait(&token, vec![reply.task_id.clone()])
        .await
        .unwrap();
    let task = reply.task.clone().expect("the ended task");
    assert_eq!(
        (
            task.task_id.as_str(),
            task.status,
            task.result.as_deref(),
            task.delivery
        ),
        (
            reply.task_id.as_str(),
            AgentTaskStatus::Completed,
            Some("reply to hold:child"),
            AgentTaskDelivery::Queued
        )
    );
    assert_eq!(
        fixture.pushed_task(&parent, &reply.task_id).delivery,
        DeliveryState::Acknowledged
    );
    assert!(fixture.delivery_entries(&parent).is_empty());

    let sessions = fixture.session_count();
    let replayed = fixture.delegate(&token, call).await.unwrap();
    assert!(replayed.replayed);
    assert_eq!(
        (
            replayed.task_id.as_str(),
            replayed.task.and_then(|task| task.result).as_deref()
        ),
        (reply.task_id.as_str(), Some("reply to hold:child"))
    );
    assert_eq!(fixture.session_count(), sessions);
    assert_eq!(fixture.tasks(&parent).len(), 1);

    fixture.ends_without_delivery_turn(&parent, prompt).await;
    assert!(fixture.pushes().is_empty());
}

/// The caller's provider holds a call 1 s: `capabilities` says so, a
/// waiting `delegate` returns at that cap with its task running, and a
/// `task_wait` asking for longer is clamped to it. The result is then
/// pushed into the Turn as any unread one is.
#[tokio::test]
async fn a_waiting_delegate_at_its_providers_cap_returns_running_and_the_result_is_pushed() {
    let (fixture, _store) = checked_fixture().await;
    fixture
        .script
        .call_seconds
        .store(1, std::sync::atomic::Ordering::Relaxed);
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    assert_eq!(fixture.capabilities(&token).await.wait_max_seconds, 1);

    let started = tokio::time::Instant::now();
    let reply = fixture
        .delegate(&token, waiting("hold:child", "Child"))
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(reply.task, None);
    let next = reply.next.unwrap();
    assert!(
        next.contains("this Turn") && next.contains("task_wait"),
        "{next}"
    );

    let started = tokio::time::Instant::now();
    let waited = fixture.wait_for_tasks(&token, None, 600).await;
    assert!(waited.timed_out && waited.running == 1);
    assert!(started.elapsed() < Duration::from_secs(5));

    fixture.script.release("hold:child");
    fixture
        .until_task(&parent, &reply.task_id, DeliveryState::Delivered)
        .await;
    assert_eq!(
        fixture.pushes(),
        [format!(
            "{LEAD}\n{}",
            result_of(&reply.task_id, "Child", "hold:child")
        )]
    );
    fixture.ends_without_delivery_turn(&parent, prompt).await;
}

/// A result past 4,000 bytes is pushed as its first and last bytes, cut at
/// line breaks, around a line naming what was left out; `task_status`
/// afterwards returns the whole result.
#[tokio::test]
async fn a_long_result_is_pushed_as_its_head_and_tail() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let brief: String = (0..120)
        .map(|line| format!("line {line:03} {}\n", "x".repeat(40)))
        .collect();
    let task = fixture
        .delegate(&token, titled(&brief, "Long"))
        .await
        .unwrap();
    fixture
        .until_task(&parent, &task.task_id, DeliveryState::Delivered)
        .await;

    let result = format!("reply to {brief}");
    let pushed = fixture.pushes().remove(0);
    let head_end = result[..3_000].rfind('\n').unwrap();
    let tail_start = result.len() - 1_000 + result[result.len() - 1_000..].find('\n').unwrap() + 1;
    let marker = format!(
        "[... {} bytes left out. Use task_status with task_id {} and follow next if truncated.]",
        tail_start - head_end,
        task.task_id
    );
    assert_eq!(
        pushed,
        format!(
            "{LEAD}\nDelegated task {} (Long) [completed]:\n{}\n{marker}\n{}",
            task.task_id,
            &result[..head_end],
            &result[tail_start..]
        )
    );
    assert!(!pushed.contains("line 060"));

    let status = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(status.delivery, AgentTaskDelivery::Delivered);
    assert!(!status.result_truncated);
    assert_eq!(status.result.unwrap(), result);
    fixture.ends_without_delivery_turn(&parent, prompt).await;
}

/// A result of multi-byte characters with no line break is cut on
/// character boundaries, and the bytes named left out are exactly those
/// between head and tail.
#[test]
fn a_long_result_without_line_breaks_is_cut_on_character_boundaries() {
    let result = "é".repeat(3_001);
    let task = DelegatedTask {
        result: Some(result.clone()),
        ..fixture_task()
    };
    let pushed = crate::delivery_push::shortened(&task).result.unwrap();
    let (head, rest) = pushed.split_once("\n[... ").unwrap();
    let (marker, tail) = rest.split_once(".]\n").unwrap();
    assert_eq!((head.len(), tail.len()), (3_000, 1_000));
    let left_out: usize = marker.split(' ').next().unwrap().parse().unwrap();
    assert_eq!(head.len() + left_out + tail.len(), result.len());
    assert!(result.starts_with(head) && result.ends_with(tail));
}

fn fixture_task() -> DelegatedTask {
    DelegatedTask {
        id: "task".into(),
        parent_session_id: "parent".into(),
        origin_turn_id: "turn".into(),
        entry_item_id: "entry".into(),
        child_session_id: "child".into(),
        child_turn_id: "child-turn".into(),
        parent_task_id: None,
        brief: String::new(),
        role: None,
        title: "Long".into(),
        provider_instance: "default".into(),
        provider: "Peer".into(),
        model: "model-a".into(),
        effort: None,
        runtime_mode: None,
        interaction_mode: None,
        isolation: Default::default(),
        state: crate::delegated_tasks::TaskState::Completed,
        result: None,
        result_item_id: None,
        result_truncated: false,
        failure: None,
        started_at_ms: 0.0,
        settled_at_ms: None,
        delivery: DeliveryState::Queued,
        delivery_entry_id: None,
    }
}

/// A pushed approval names the decisions the agent may make, one the agent
/// may not decide says so, and one too long to carry goes as the queued
/// notice's line, which points to `task_status`.
#[test]
fn a_pushed_approval_says_how_to_answer_or_that_only_the_user_can() {
    use crate::child_request_notices::push_text;
    use bytebite_code_contracts::agent_calls::{AgentDecision, AgentRequestKind, AgentTaskRequest};
    let task = fixture_task();
    let mut listed = AgentTaskRequest {
        request_id: "request".into(),
        kind: AgentRequestKind::Approval,
        title: "Run this command?".into(),
        subject: "cargo test".into(),
        scope: String::new(),
        truncated: false,
        user_only: false,
        reason: String::new(),
        details: String::new(),
        decisions: vec![AgentDecision::Allow, AgentDecision::Deny],
        questions: vec![],
    };
    let text = push_text(&task, &listed, "queued line");
    assert!(
        text.contains(
            "call task_answer with task_id task, request_id request and decision \"allow\" or \"deny\"."
        ),
        "{text}"
    );
    assert!(text.contains("\"subject\":\"cargo test\""), "{text}");

    listed.decisions = vec![AgentDecision::Deny];
    let text = push_text(&task, &listed, "queued line");
    assert!(
        text.contains("Only the user can allow this") && text.contains("task_answer"),
        "{text}"
    );
    listed.decisions.clear();
    listed.user_only = true;
    let text = push_text(&task, &listed, "queued line");
    assert!(text.ends_with(
        "Only the user can answer this one; it is shown to them. Go on with your work."
    ));
    assert!(!text.contains("task_answer"), "{text}");

    listed.details = "x".repeat(7_000);
    let text = push_text(&task, &listed, "queued line");
    assert_eq!(text, format!("{ASKS_LEAD}\nqueued line"));
}

/// Each agent is told where it runs, in the endpoint's `initialize` answer
/// and with its launch. The user's Session can discover app capabilities
/// and a child Session can address its parent.
#[tokio::test]
async fn a_parent_and_its_child_are_each_introduced_to_their_role() {
    for enabled in [false, true] {
        check_introductions(enabled).await;
    }
}

async fn check_introductions(enabled: bool) {
    let (fixture, _store) = checked_fixture().await;
    fixture.engine.set_page_previews(enabled).unwrap();
    let (_parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    until(|| {
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, prompt)| prompt == "hold:child")
    })
    .await;
    let mut told = vec![];
    for prompt in ["hold:parent", "hold:child"] {
        let accepted = fixture
            .engine
            .accept_agent_credential(&fixture.script.token(prompt), fixture.endpoint.connect())
            .await
            .unwrap();
        told.push(fixture.engine.agent_introduction(&accepted).await.unwrap());
    }
    // Codex shows only a short prefix for a deferred server.
    let visible = told
        .iter()
        .map(|text| text.chars().take(247).collect::<String>())
        .collect::<Vec<_>>();
    for text in &visible {
        assert!(text.contains("`update_progress`") && text.contains("done as soon as it finishes"));
        assert!(
            text.contains("User's language") && text.contains("2-4 word subagent task names"),
            "{text}"
        );
        assert!(text.contains("![alt](path.png)"), "{text}");
    }
    assert!(visible[0].contains("`capabilities`") && visible[0].contains("[ByteBite Code]"));
    assert!(
        visible
            .iter()
            .all(|text| text.contains("subject + purpose")),
        "{visible:?}"
    );
    assert!(told[0].contains("mermaid/math") && told[0].contains("only if clearer"));
    assert!(told[0].contains("data-expr") && !told[1].contains("data-expr"));
    assert_eq!(told[0].contains("workspace .html"), enabled);
    assert!(!told[1].contains(".html"));
    assert!(told[0].contains(".mp3") && !told[1].contains(".mp3"));
    assert!(visible[1].contains("`send_message`") && visible[1].contains("session_id \"parent\""));
    let launched: Vec<String> = fixture
        .script
        .grants
        .lock()
        .unwrap()
        .values()
        .map(|grant| grant.introduction.clone())
        .collect();
    assert!(
        told.iter().all(|text| launched.contains(text)),
        "{launched:?}"
    );
    fixture.script.release("hold:child");
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn a_child_auto_message_waits_only_for_the_current_steer() {
    use bytebite_code_contracts::agent_calls::AgentSendMode;
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable-deferred parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let child = fixture.script.token("hold:child");
    fixture
        .send(&child, send_call("parent", "First", None))
        .await
        .unwrap();
    fixture.until_pushes(1).await;
    for (text, mode) in [("Next turn", Some(AgentSendMode::Queue)), ("Second", None)] {
        let reply = fixture
            .send(&child, send_call("parent", text, mode))
            .await
            .unwrap();
        assert_eq!(reply.delivery, AgentDelivery::Queued);
    }
    assert_eq!(fixture.pushes().len(), 1);
    fixture.script.answer_steer(prompt);
    fixture.until_pushes(2).await;
    assert!(fixture.pushes()[1].starts_with(MESSAGE_LEAD));
    assert!(fixture.pushes()[1].contains("Second"));
    fixture.script.answer_steer(prompt);
    until(|| fixture.delivery_entries(&parent).len() == 1).await;
    assert_eq!(fixture.delivery_entries(&parent)[0].text, "Next turn");
}

/// A running child's message to its parent rides the push: the parent's
/// provider receives the app's own text naming the task, in the working
/// Turn, while the chat records the child's words as an agent's steer.
/// The same words from a Session that is not the parent's running child
/// arrive as they were written.
#[tokio::test]
async fn a_running_childs_message_reaches_its_parent_as_the_apps_marked_text() {
    let (fixture, _store) = checked_fixture().await;
    let prompt = "hold:steerable parent";
    let (parent, token) = fixture.session(prompt).await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let child = fixture.script.token("hold:child");

    // The child is never told its parent's id: it names it `parent`.
    let sent = fixture
        .send(
            &child,
            send_call("parent", "Halfway: two of four done.", None),
        )
        .await
        .unwrap();
    assert_eq!(sent.session_id, parent);
    // The child is not held until its parent's provider has read it.
    assert_eq!(sent.steer, Some(SteerStatus::Submitting));
    fixture.until_pushes(1).await;
    until(|| fixture.latest_steer_status(&parent) == Some(SteerStatus::Applied)).await;
    // The receipt revealed the actual Session id. Retrying with it must
    // not deliver the same report through a second steer.
    let retry = fixture
        .send(
            &child,
            send_call(&parent, "Halfway: two of four done.", None),
        )
        .await
        .unwrap();
    assert!(retry.replayed);
    assert_eq!(retry.message_id, sent.message_id);
    assert_eq!(
        fixture.pushes(),
        [format!(
            "{MESSAGE_LEAD}\nDelegated task {} (Child) says:\nHalfway: two of four done.\nTo \
             reply, call send_message with session_id {}. Go on with your work.",
            task.task_id, task.session_id
        )]
    );
    let notice = fixture
        .saved_items(&parent)
        .into_iter()
        .find(|item| item.id == sent.message_id)
        .expect("the steer's notice");
    assert!(notice.text.ends_with("Halfway: two of four done."));
    assert!(!notice.text.contains("[ByteBite Code]"));
    assert_eq!(
        notice.sender_session_id.as_deref(),
        Some(task.session_id.as_str())
    );

    let (_, other) = fixture.session("hold:other").await;
    let plain = fixture
        .send(
            &other,
            send_call(&parent, "Halfway: two of four done.", None),
        )
        .await
        .unwrap();
    assert_eq!(plain.steer, Some(SteerStatus::Applied));
    assert_eq!(fixture.pushes()[1], "Halfway: two of four done.");
    assert_eq!(
        *fixture.script.app_composed_steers.lock().unwrap(),
        [true, false]
    );
    let refused = fixture
        .send(&other, send_call("parent", "Anyone there?", None))
        .await
        .unwrap_err();
    assert!(
        format!("{refused:?}").contains("has a parent"),
        "{refused:?}"
    );
}

/// A child working at a narrower level than its parent still reports to it
/// (owner, 2026-12-08); the ceiling holds for every other Session.
#[tokio::test]
async fn a_narrower_child_may_message_the_parent_that_delegated_it() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture
        .session_in("full", "hold:steerable wide parent")
        .await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(
            &token,
            DelegateCall {
                permission_level: Some("safe".into()),
                ..titled("hold:narrow child", "Child")
            },
        )
        .await
        .unwrap();
    fixture.received_all(&["hold:narrow child"]).await;
    let child = fixture.script.token("hold:narrow child");

    let sent = fixture
        .send(&child, send_call("parent", "Halfway.", None))
        .await
        .unwrap();
    assert_eq!(sent.session_id, parent);
    fixture.until_pushes(1).await;
    assert!(
        fixture.pushes()[0].contains(&format!(
            "Delegated task {} (Child) says:\nHalfway.",
            task.task_id
        )),
        "{:?}",
        fixture.pushes()
    );

    // Any other wider Session stays out of the child's reach.
    let (wide, _) = fixture.session_in("full", "hold:wide other").await;
    let refused = fixture
        .send(&child, send_call(&wide, "widen", None))
        .await
        .unwrap_err();
    assert!(
        format!("{refused:?}").contains("PermissionEscalationDenied"),
        "{refused:?}"
    );
}

/// A child's long message is pushed as its head and tail, with where the
/// whole of it is read.
#[tokio::test]
async fn a_long_message_from_a_child_is_pushed_shortened() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:steerable parent").await;
    fixture.steerable(&parent).await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let child = fixture.script.token("hold:child");
    // The head's search for a line break starts inside `é` at byte 2,800.
    let long = format!(
        "start {}é{} 🐟 omitted {} end",
        "x".repeat(2_793),
        "x".repeat(850),
        "x".repeat(70_000)
    );

    fixture
        .send(&child, send_call(&parent, &long, None))
        .await
        .unwrap();
    fixture.until_pushes(1).await;
    let pushed = &fixture.pushes()[0];
    assert!(pushed.len() < 4_700, "{}", pushed.len());
    assert!(pushed.contains("says:\nstart xxx"));
    assert!(pushed.contains("xxxéxxx"));
    assert!(!pushed.contains("omitted"));
    assert!(pushed.contains("xxx end\nTo reply, call send_message"));
    assert!(pushed.contains(&format!("read_session with session_id `{parent}`")));
    let cursor = lookup_cursor(pushed);
    assert!(
        fixture
            .call(
                &child,
                AgentCall::ReadSession(read_call(&parent, Some(cursor.clone()), None))
            )
            .await
            .is_err()
    );
    assert!(
        fixture
            .call(
                &token,
                AgentCall::ReadSession(read_call(&task.session_id, Some(cursor.clone()), None))
            )
            .await
            .is_err()
    );
    assert_eq!(fixture.read_report(&token, &parent, cursor).await, long);
    assert_eq!(fixture.pushes().len(), 1);
}

/// A child's message that cannot be read in a working Turn is marked the
/// same way: queued behind a Turn that takes no steering, and starting a
/// Turn on an idle parent, the provider receives the app's text naming the
/// task while the Turn opens with the child's own words.
#[tokio::test]
async fn a_childs_message_that_starts_a_turn_names_its_task_to_the_provider() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let child = fixture.script.token("hold:child");
    let marked = |message: &str| {
        format!(
            "{MESSAGE_LEAD}\nDelegated task {} (Child) says:\n{message}\nTo reply, call \
             send_message with session_id {}.",
            task.task_id, task.session_id
        )
    };

    let queued = fixture
        .send(&child, send_call("parent", "First report.", None))
        .await
        .unwrap();
    assert_eq!(queued.delivery, AgentDelivery::Queued);
    fixture.script.release("hold:parent");
    fixture.received_all(&[&marked("First report.")]).await;
    fixture.settled(&parent, 1).await;

    let started = fixture
        .send(&child, send_call("parent", "Second report.", None))
        .await
        .unwrap();
    assert_eq!(started.delivery, AgentDelivery::Started);
    fixture.received_all(&[&marked("Second report.")]).await;
    fixture.settled(&parent, 2).await;

    let shown: Vec<_> = fixture
        .saved_items(&parent)
        .into_iter()
        .filter(|item| item.sender_session_id.as_deref() == Some(task.session_id.as_str()))
        .map(|item| (item.kind, item.text))
        .collect();
    assert_eq!(
        shown,
        [
            (ItemKind::UserMessage, "First report.".to_string()),
            (ItemKind::UserMessage, "Second report.".to_string())
        ]
    );
}
