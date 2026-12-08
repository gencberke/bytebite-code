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

fn waiting(brief: &str, title: &str) -> DelegateCall {
    DelegateCall {
        wait: true,
        ..titled(brief, title)
    }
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
    assert_eq!(reply.next, None);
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
            AgentTaskDelivery::Acknowledged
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
        "[... {} bytes left out. task_status with task_id {} returns the whole result.]",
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
        result_truncated: false,
        failure: None,
        started_at_ms: 0.0,
        settled_at_ms: None,
        delivery: DeliveryState::Queued,
        delivery_entry_id: None,
    }
}

/// Each agent is told where it runs, in the endpoint's `initialize` answer
/// and with its launch: the user's Session that a child's result reaches it
/// by itself, a delegated child that another agent reads its final message.
#[tokio::test]
async fn a_parent_and_its_child_are_each_introduced_to_their_role() {
    let (fixture, _store) = checked_fixture().await;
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
    assert!(told[0].contains("a user directs") && told[0].contains("do not poll"));
    assert!(told[1].contains("another agent delegated") && told[1].contains("your report"));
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
