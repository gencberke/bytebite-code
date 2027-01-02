//! `task_wait` against the real engine (GEN-69; the owner's answer of
//! 2026-12-08), on the scripted peers of the agent call tests: a parent's
//! agent receives its children's results and questions inside its working
//! Turn, a result returned there is never delivered again as a message, a
//! Request it was shown is not reported twice, and the caller's Stop ends
//! the wait with nothing read.
use super::agent_delegate_tests::delegate_call;
use super::agent_messages_tests::send_call;
use super::*;
use crate::delegated_tasks::{DeliveryState, TaskState};
use bytebite_code_contracts::agent_calls::{
    AgentAnswer, AgentDelivery, AgentQuestionAnswer, AgentSendMode, AgentTaskAnswer,
    AgentTaskDelivery, AgentTaskStatus, AgentTaskWait, DelegateCall, TaskAnswerCall, TaskWaitCall,
};
use bytebite_code_contracts::{ItemKind, WorkItem, WorkStatus};

fn titled(brief: &str, title: &str) -> DelegateCall {
    DelegateCall {
        title: Some(title.into()),
        ..delegate_call(brief)
    }
}

impl Fixture {
    pub(super) async fn confirm_wait(
        &self,
        token: &str,
        ids: Vec<String>,
    ) -> Result<(), AgentCallFailure> {
        let call = AgentCall::TaskWait(TaskWaitCall {
            acknowledge: Some(ids),
            task_ids: None,
            timeout_seconds: None,
            all: false,
        });
        match self.call(token, call).await? {
            Some(AgentReply::TaskWait(reply)) if reply.tasks.is_empty() && !reply.timed_out => {
                Ok(())
            }
            other => panic!("unexpected answer {other:?}"),
        }
    }

    pub(super) async fn task_wait(
        &self,
        token: &str,
        task_ids: Option<Vec<String>>,
        seconds: u32,
    ) -> Result<AgentTaskWait, AgentCallFailure> {
        self.task_wait_for(token, task_ids, seconds, false).await
    }

    async fn task_wait_for(
        &self,
        token: &str,
        task_ids: Option<Vec<String>>,
        seconds: u32,
        all: bool,
    ) -> Result<AgentTaskWait, AgentCallFailure> {
        let call = AgentCall::TaskWait(TaskWaitCall {
            acknowledge: None,
            task_ids,
            timeout_seconds: Some(seconds),
            all,
        });
        match self.call(token, call).await {
            Ok(Some(AgentReply::TaskWait(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    /// Prompts a parent's agent received as a delivery Turn or a child's
    /// Request notice.
    fn messages_from_children(&self) -> Vec<String> {
        self.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .map(|(_, prompt)| prompt.clone())
            .filter(|prompt| {
                prompt.starts_with("[ByteBite Code] Delegated task ") || prompt.starts_with(NOTICE)
            })
            .collect()
    }

    fn queued_in(&self, session: &str) -> Vec<bytebite_code_contracts::QueuedMessage> {
        self.engine
            .read_session_control(session)
            .unwrap()
            .summary
            .queue
            .entries
    }

    /// The parent's Turn ends, and a later Turn of the user's own takes the
    /// next position: no delivery or notice Turn took one between them.
    async fn ends_with_nothing_owed(&self, parent: &str) {
        self.script.release("hold:parent");
        self.settled(parent, 0).await;
        self.follow(parent, "next");
        self.settled(parent, 1).await;
        assert!(self.messages_from_children().is_empty());
    }
}

/// The parent waits in its Turn, the child ends, and the call returns its
/// result: the delivery is acknowledged and no delivery Turn follows the
/// parent's Turn. Before the child ends, a short wait times out with the
/// task still running.
#[tokio::test]
async fn a_result_returned_by_task_wait_is_not_delivered_again() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;

    let pending = fixture.task_wait(&token, None, 1).await.unwrap();
    assert_eq!((pending.timed_out, pending.running), (true, 1));
    assert_eq!(pending.tasks[0].status, AgentTaskStatus::Running);
    assert!(pending.next.unwrap().contains("task_wait again"));

    let (waited, ()) = tokio::join!(fixture.task_wait(&token, None, 10), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        fixture.script.release("hold:child");
    });
    let waited = waited.unwrap();
    assert_eq!(
        (waited.timed_out, waited.running, waited.unread),
        (false, 0, 0)
    );
    assert!(waited.next.unwrap().contains("acknowledge"));
    fixture
        .confirm_wait(&token, vec![task.task_id.clone()])
        .await
        .unwrap();
    let ended = &waited.tasks[..];
    assert_eq!(ended.len(), 1);
    assert_eq!(
        (
            ended[0].task_id.as_str(),
            ended[0].status,
            ended[0].result.as_deref(),
            ended[0].delivery
        ),
        (
            task.task_id.as_str(),
            AgentTaskStatus::Completed,
            Some("reply to hold:child"),
            AgentTaskDelivery::Queued
        )
    );
    let stored = &fixture.tasks(&parent)[0];
    assert_eq!(
        (stored.delivery, stored.delivery_entry_id.as_deref()),
        (DeliveryState::Acknowledged, None)
    );
    assert!(fixture.queued_in(&parent).is_empty());
    fixture.ends_with_nothing_owed(&parent).await;
}

/// Two children: each call returns the one that ended, once; the next
/// watches only what is left, and with nothing left it returns at once.
#[tokio::test]
async fn task_wait_returns_each_result_once_and_counts_what_still_runs() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let first = fixture
        .delegate(&token, titled("hold:a", "A"))
        .await
        .unwrap();
    let second = fixture
        .delegate(&token, titled("hold:b", "B"))
        .await
        .unwrap();
    fixture.received_all(&["hold:a", "hold:b"]).await;

    let both = fixture.task_wait(&token, None, 1).await.unwrap();
    assert_eq!(
        (both.timed_out, both.running, both.tasks.len()),
        (true, 2, 2)
    );

    let (one, ()) = tokio::join!(fixture.task_wait(&token, None, 10), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        fixture.script.release("hold:a");
    });
    let one = one.unwrap();
    assert_eq!((one.timed_out, one.running), (false, 1));
    assert_eq!(
        (
            one.tasks[0].task_id.as_str(),
            one.tasks[0].result.as_deref()
        ),
        (first.task_id.as_str(), Some("reply to hold:a"))
    );
    assert_eq!(
        (one.tasks[1].task_id.as_str(), one.tasks[1].status),
        (second.task_id.as_str(), AgentTaskStatus::Running)
    );

    fixture
        .confirm_wait(&token, vec![first.task_id.clone()])
        .await
        .unwrap();
    let (other, ()) = tokio::join!(fixture.task_wait(&token, None, 10), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        fixture.script.release("hold:b");
    });
    let other = other.unwrap();
    assert_eq!((other.timed_out, other.running), (false, 0));
    assert_eq!(other.tasks.len(), 1, "the first was returned already");
    assert_eq!(
        (
            other.tasks[0].task_id.as_str(),
            other.tasks[0].result.as_deref()
        ),
        (second.task_id.as_str(), Some("reply to hold:b"))
    );

    fixture
        .confirm_wait(&token, vec![second.task_id.clone()])
        .await
        .unwrap();
    // Nothing left to wait for: at once, nothing timed out.
    let none = fixture.task_wait(&token, None, 10).await.unwrap();
    assert_eq!(
        (none.tasks.len(), none.timed_out, none.running),
        (0, false, 0)
    );
    // Named, an ended task returns at once with its result again.
    let named = fixture
        .task_wait(&token, Some(vec![first.task_id.clone()]), 10)
        .await
        .unwrap();
    assert_eq!(named.tasks[0].result.as_deref(), Some("reply to hold:a"));
    assert_eq!(
        code(
            fixture
                .task_wait(&token, Some(vec!["no-such-task".into()]), 1)
                .await
        ),
        AgentErrorCode::TaskNotFound
    );
    assert!(
        fixture
            .tasks(&parent)
            .iter()
            .all(|task| task.delivery == DeliveryState::Acknowledged)
    );
    fixture.ends_with_nothing_owed(&parent).await;
}

/// A child's question ends the wait with what it asks; a second wait does
/// not report it again. `task_answer` answers it, its queued notice leaves
/// and starts no Turn, and the next wait returns the child's result.
#[tokio::test]
async fn a_childs_question_ends_task_wait_and_its_answer_drops_the_notice() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();

    let asked = fixture.task_wait(&token, None, 10).await.unwrap();
    assert_eq!((asked.timed_out, asked.running), (false, 1));
    let entry = &asked.tasks[0];
    assert_eq!(
        (entry.status, entry.open_requests, entry.requests.len()),
        (AgentTaskStatus::Waiting, 1, 1)
    );
    let request = entry.requests[0].request_id.clone();
    assert_eq!(
        entry.requests[0].questions[0].prompt,
        "Which crate should I test?"
    );
    until(|| {
        fixture
            .queued_in(&parent)
            .iter()
            .any(|queued| queued.child_request_id.as_deref() == Some(request.as_str()))
    })
    .await;

    let again = fixture.task_wait(&token, None, 1).await.unwrap();
    assert_eq!((again.timed_out, again.running), (true, 1));
    assert_eq!(
        (
            again.tasks[0].status,
            again.tasks[0].open_requests,
            again.tasks[0].requests.len()
        ),
        (AgentTaskStatus::Waiting, 1, 0),
        "shown once in this Turn"
    );
    // The first reply may have been lost after the engine sent it.
    assert!(again.next.as_deref().unwrap().contains("task_status"));
    let lookup = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(lookup.requests[0].request_id, request);

    let answer = fixture
        .call(
            &token,
            AgentCall::TaskAnswer(TaskAnswerCall {
                task_id: task.task_id.clone(),
                request_id: request.clone(),
                decision: None,
                answers: Some(vec![AgentQuestionAnswer {
                    question_id: "crate".into(),
                    option_ids: vec!["engine".into()],
                    text: String::new(),
                }]),
            }),
        )
        .await;
    let Ok(Some(AgentReply::TaskAnswer(AgentTaskAnswer { answer, .. }))) = answer else {
        panic!("unexpected answer {answer:?}");
    };
    assert_eq!(answer, AgentAnswer::Answered);
    // The notice leaves; the child's result may already wait behind it.
    until(|| {
        fixture
            .queued_in(&parent)
            .iter()
            .all(|queued| queued.child_request_id.is_none())
    })
    .await;

    let ended = fixture.task_wait(&token, None, 10).await.unwrap();
    assert_eq!(ended.tasks[0].result.as_deref(), Some("tested engine"));
    fixture
        .confirm_wait(&token, vec![ended.tasks[0].task_id.clone()])
        .await
        .unwrap();
    assert_eq!(fixture.tasks(&parent)[0].state, TaskState::Completed);
    fixture.ends_with_nothing_owed(&parent).await;
}

/// A question shown by `task_wait` and left unanswered keeps its notice:
/// the agent may end its Turn without answering. The notice's Turn tells
/// it, so a wait in that Turn does not report the Request again.
#[tokio::test]
async fn an_unanswered_question_keeps_its_notice_and_is_reported_once_per_turn() {
    let (fixture, _store) = checked_fixture().await;
    fixture
        .script
        .hold_notices
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();
    let asked = fixture.task_wait(&token, None, 10).await.unwrap();
    assert_eq!(asked.tasks[0].requests.len(), 1);

    fixture.script.release("hold:parent");
    until(|| fixture.messages_from_children().len() == 1 && fixture.queued_in(&parent).is_empty())
        .await;
    let notice = fixture.messages_from_children().remove(0);
    assert!(notice.starts_with(NOTICE), "{notice}");
    let notice_token = fixture.script.token(&notice);
    let in_notice_turn = fixture.task_wait(&notice_token, None, 1).await.unwrap();
    assert_eq!(
        (
            in_notice_turn.timed_out,
            in_notice_turn.tasks[0].open_requests,
            in_notice_turn.tasks[0].requests.len()
        ),
        (true, 1, 0)
    );
    fixture.script.release(&notice);
    fixture.settled(&parent, 1).await;
}

/// A Request whose notice started the parent's Turn was told in that Turn:
/// a wait there does not report it again.
#[tokio::test]
async fn a_request_its_notice_told_is_not_reported_again_in_that_turn() {
    let (fixture, _store) = checked_fixture().await;
    fixture
        .script
        .hold_notices
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();
    until(|| !fixture.queued_in(&parent).is_empty()).await;
    fixture.script.release("hold:parent");
    until(|| fixture.messages_from_children().len() == 1 && fixture.queued_in(&parent).is_empty())
        .await;
    let notice = fixture.messages_from_children().remove(0);
    let waited = fixture
        .task_wait(&fixture.script.token(&notice), None, 1)
        .await
        .unwrap();
    assert_eq!(
        (waited.timed_out, waited.tasks[0].requests.len()),
        (true, 0)
    );
    fixture.script.release(&notice);
    fixture.settled(&parent, 1).await;
}

/// The caller's Stop ends a wait with `caller_not_active` and reads
/// nothing: the Stop cancels the task with no delivery, as it does without
/// a wait. A caller with no working Turn cannot wait.
#[tokio::test]
async fn the_callers_stop_ends_task_wait_with_nothing_read() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let turn = fixture.working_turn(&parent);

    let (waited, ()) = tokio::join!(fixture.task_wait(&token, None, 10), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let receipt = fixture.engine.dispatch(Command::Interrupt {
            command_id: id(),
            session_id: parent.clone(),
            turn_id: turn.clone(),
        });
        assert!(receipt.accepted, "{receipt:?}");
    });
    assert_eq!(code(waited), AgentErrorCode::CallerNotActive);
    let stored = &fixture.tasks(&parent)[0];
    assert_eq!(
        (stored.state, stored.delivery),
        (TaskState::Cancelled, DeliveryState::Disposed)
    );
    fixture.settled(&parent, 0).await;
    assert_eq!(
        code(fixture.task_wait(&token, None, 1).await),
        AgentErrorCode::CallerNotActive
    );
    assert!(fixture.messages_from_children().is_empty());
}

/// With `all`, the wait goes on past the first child's end, keeping its
/// result unread, and returns once the last ends, carrying both.
#[tokio::test]
async fn task_wait_for_all_returns_once_the_last_ends_with_every_result() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let first = fixture
        .delegate(&token, titled("hold:a", "A"))
        .await
        .unwrap();
    let second = fixture
        .delegate(&token, titled("hold:b", "B"))
        .await
        .unwrap();
    fixture.received_all(&["hold:a", "hold:b"]).await;

    let (waited, ()) = tokio::join!(fixture.task_wait_for(&token, None, 10, true), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        fixture.script.release("hold:a");
        until(|| {
            fixture
                .tasks(&parent)
                .iter()
                .any(|task| task.id == first.task_id && task.state == TaskState::Completed)
        })
        .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let a = fixture
            .tasks(&parent)
            .into_iter()
            .find(|task| task.id == first.task_id)
            .unwrap();
        assert_ne!(a.delivery, DeliveryState::Acknowledged, "still unread");
        fixture.script.release("hold:b");
    });
    let waited = waited.unwrap();
    assert_eq!(
        (waited.timed_out, waited.running, waited.unread),
        (false, 0, 0)
    );
    let mut results: Vec<_> = waited
        .tasks
        .iter()
        .map(|task| (task.task_id.clone(), task.result.clone(), task.delivery))
        .collect();
    results.sort_by(|a, b| a.0.cmp(&b.0));
    let mut expected = vec![
        (
            first.task_id.clone(),
            Some("reply to hold:a".to_string()),
            AgentTaskDelivery::Queued,
        ),
        (
            second.task_id.clone(),
            Some("reply to hold:b".to_string()),
            AgentTaskDelivery::Queued,
        ),
    ];
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(results, expected);
    fixture
        .confirm_wait(&token, vec![first.task_id, second.task_id])
        .await
        .unwrap();
    fixture.ends_with_nothing_owed(&parent).await;
}

/// A child that asks before it ends ends a waiting `delegate` with its
/// Request, as `task_wait` reports one; answered, `task_wait` returns the
/// result and nothing is delivered again.
#[tokio::test]
async fn a_childs_question_ends_a_waiting_delegate() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let reply = fixture
        .delegate(
            &token,
            DelegateCall {
                wait: true,
                ..titled("question: which crate", "Crate check")
            },
        )
        .await
        .unwrap();
    assert!(reply.next.as_deref().unwrap().contains("task_answer"));
    let task = reply.task.expect("the asking task");
    assert_eq!(
        (task.status, task.requests.len()),
        (AgentTaskStatus::Waiting, 1)
    );
    assert_eq!(
        task.requests[0].questions[0].prompt,
        "Which crate should I test?"
    );
    let answer = fixture
        .call(
            &token,
            AgentCall::TaskAnswer(TaskAnswerCall {
                task_id: reply.task_id.clone(),
                request_id: task.requests[0].request_id.clone(),
                decision: None,
                answers: Some(vec![AgentQuestionAnswer {
                    question_id: "crate".into(),
                    option_ids: vec!["engine".into()],
                    text: String::new(),
                }]),
            }),
        )
        .await;
    assert!(
        matches!(answer, Ok(Some(AgentReply::TaskAnswer(_)))),
        "{answer:?}"
    );
    let ended = fixture.task_wait(&token, None, 10).await.unwrap();
    assert_eq!(ended.tasks[0].result.as_deref(), Some("tested engine"));
    fixture
        .confirm_wait(&token, vec![ended.tasks[0].task_id.clone()])
        .await
        .unwrap();
    fixture.ends_with_nothing_owed(&parent).await;
}

/// A parent's message to its own child whose task has ended starts a new
/// task on that child Session: its own entry in the parent's working Turn,
/// its own result returned by `task_wait`, and the earlier task unchanged.
/// A message to a Session that is not the caller's child starts no task.
#[tokio::test]
async fn a_message_to_ones_own_settled_child_starts_a_new_task_on_it() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let first = fixture
        .delegate(&token, titled("first brief", "Child"))
        .await
        .unwrap();
    let ended = fixture.task_wait(&token, None, 10).await.unwrap();
    assert_eq!(
        ended.tasks[0].result.as_deref(),
        Some("reply to first brief")
    );

    fixture
        .confirm_wait(&token, vec![first.task_id.clone()])
        .await
        .unwrap();
    let sent = fixture
        .send(&token, send_call(&first.session_id, "hold:second", None))
        .await
        .unwrap();
    assert_eq!(sent.delivery, AgentDelivery::Started);
    let second = sent.task_id.clone().expect("a new task");
    assert_ne!(second, first.task_id);
    fixture.received_all(&["hold:second"]).await;
    let running = fixture.task_wait(&token, None, 1).await.unwrap();
    assert_eq!((running.timed_out, running.running), (true, 1));
    assert_eq!(running.tasks[0].task_id, second);

    let (waited, ()) = tokio::join!(fixture.task_wait(&token, None, 10), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        fixture.script.release("hold:second");
    });
    let waited = waited.unwrap();
    assert_eq!(
        (
            waited.tasks[0].task_id.as_str(),
            waited.tasks[0].status,
            waited.tasks[0].result.as_deref()
        ),
        (
            second.as_str(),
            AgentTaskStatus::Completed,
            Some("reply to hold:second")
        )
    );
    let stored = fixture.tasks(&parent);
    assert_eq!(stored.len(), 2);
    assert_eq!(
        (
            stored[0].result.as_deref(),
            stored[1].child_session_id.as_str(),
            stored[1].child_turn_id.as_str(),
            stored[1].brief.as_str()
        ),
        (
            Some("reply to first brief"),
            first.session_id.as_str(),
            sent.turn_id.as_deref().unwrap(),
            "hold:second"
        )
    );
    let entries = fixture.entries(&parent);
    assert_eq!(entries.len(), 2);
    assert_eq!(
        (
            entries[1].1.task_id.as_deref(),
            entries[1].1.child_session_id.as_deref(),
            entries[1].1.state,
            entries[1].1.result.as_deref()
        ),
        (
            Some(second.as_str()),
            Some(first.session_id.as_str()),
            SubagentState::Completed,
            Some("reply to hold:second")
        )
    );

    fixture.confirm_wait(&token, vec![second]).await.unwrap();
    // A Session the caller started but did not delegate to takes a message
    // as ordinary work.
    let other = fixture.start("other");
    fixture.settled(&other, 0).await;
    let plain = fixture
        .send(&token, send_call(&other, "more", None))
        .await
        .unwrap();
    assert_eq!(
        (plain.delivery, plain.task_id),
        (AgentDelivery::Started, None)
    );
    fixture.ends_with_nothing_owed(&parent).await;
}

/// Explicit Queue cannot start untracked work on an idle child. Its new
/// task occupies a slot, and the parent's Stop reaches the child's Turn.
#[tokio::test]
async fn queue_on_a_settled_child_obeys_the_task_limit_and_parent_stop() {
    let (fixture, _store) = checked_fixture().await;
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .delegation_limits
        .running = 1;
    let (parent, token) = fixture.session("hold:parent").await;
    let mut children = vec![];
    for brief in ["first", "second"] {
        let child = fixture
            .delegate(&token, titled(brief, brief))
            .await
            .unwrap();
        let ended = fixture.task_wait(&token, None, 10).await.unwrap();
        assert_eq!(ended.tasks[0].task_id, child.task_id);
        fixture
            .confirm_wait(&token, vec![child.task_id])
            .await
            .unwrap();
        children.push(child.session_id);
    }
    let queue = |child: &str, text: &str| send_call(child, text, Some(AgentSendMode::Queue));
    let sent = fixture
        .send(&token, queue(&children[0], "hold:follow-up"))
        .await
        .unwrap();
    assert_eq!(sent.delivery, AgentDelivery::Started);
    let task_id = sent.task_id.expect("the parent owns the follow-up");
    fixture.received_all(&["hold:follow-up"]).await;
    assert_eq!(
        fixture.capabilities(&token).await.delegation.running_tasks,
        1
    );
    let refused = fixture
        .send(&token, queue(&children[1], "over limit"))
        .await;
    assert_eq!(code(refused), AgentErrorCode::LimitReached);
    assert!(fixture.queued_in(&children[1]).is_empty());

    let receipt = fixture.engine.dispatch(Command::Interrupt {
        command_id: id(),
        session_id: parent.clone(),
        turn_id: fixture.working_turn(&parent),
    });
    assert!(receipt.accepted, "{receipt:?}");
    fixture.settled(&children[0], 1).await;
    assert_eq!(fixture.latest_status(&children[0]), TurnStatus::Interrupted);
    let follow_up = fixture
        .tasks(&parent)
        .into_iter()
        .find(|task| task.id == task_id)
        .unwrap();
    assert_eq!(
        (follow_up.state, follow_up.delivery),
        (TaskState::Cancelled, DeliveryState::Disposed)
    );
    fixture.settled(&parent, 0).await;
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 4);
}

/// A message the parent queues behind its running child's Turn belongs to
/// the task: the task ends with the reply to that message, not with the
/// Turn before it.
#[tokio::test]
async fn a_task_ends_with_the_reply_to_what_its_parent_queued_behind_it() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let queued = fixture
        .send(
            &token,
            send_call(&task.session_id, "and this", Some(AgentSendMode::Queue)),
        )
        .await
        .unwrap();
    assert_eq!(
        (queued.delivery, queued.task_id),
        (AgentDelivery::Queued, None)
    );

    let (waited, ()) = tokio::join!(fixture.task_wait(&token, None, 10), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        fixture.script.release("hold:child");
    });
    let waited = waited.unwrap();
    assert_eq!(
        (waited.tasks[0].status, waited.tasks[0].result.as_deref()),
        (AgentTaskStatus::Completed, Some("reply to and this"))
    );
    assert_eq!(fixture.tasks(&parent).len(), 1);
    fixture
        .confirm_wait(&token, vec![waited.tasks[0].task_id.clone()])
        .await
        .unwrap();
    fixture.ends_with_nothing_owed(&parent).await;
}

/// Losing all reply bytes after the worker finished is the worst disconnect:
/// the caller still has neither a result nor a task id for an explicit lookup.
#[tokio::test]
async fn a_lost_wait_reply_can_be_replayed_without_a_task_id() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("immediate", "Child"))
        .await
        .unwrap();
    drop(fixture.task_wait(&token, None, 10).await.unwrap());
    let replay = fixture.task_wait(&token, None, 1).await.unwrap();
    assert_eq!(replay.tasks.len(), 1);
    assert_eq!(
        replay.tasks[0].result.as_deref(),
        Some("reply to immediate")
    );
    assert_eq!(fixture.tasks(&parent)[0].delivery, DeliveryState::Queued);
    let id = replay.tasks[0].task_id.clone();
    assert!(
        fixture
            .confirm_wait(&token, vec![id.clone(), "unknown".into()])
            .await
            .is_err()
    );
    assert_eq!(fixture.tasks(&parent)[0].delivery, DeliveryState::Queued);
    for _ in 0..2 {
        fixture
            .confirm_wait(&token, vec![id.clone()])
            .await
            .unwrap();
    }
    assert!(
        fixture
            .task_wait(&token, None, 1)
            .await
            .unwrap()
            .tasks
            .is_empty()
    );
    assert_eq!(
        fixture.tasks(&parent)[0].delivery,
        DeliveryState::Acknowledged
    );
}

#[tokio::test]
async fn a_wait_excerpt_names_the_lookup_and_stays_within_the_reply_limit() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("large result", "Child"))
        .await
        .unwrap();
    let reply = fixture.task_wait(&token, None, 10).await.unwrap();
    assert!(serde_json::to_vec(&reply).unwrap().len() <= AGENT_RESULT_BYTES);
    let result = &reply.tasks[0];
    assert!(result.result_truncated);
    assert!(result.next.as_deref().unwrap().contains("task_status"));
    let lookup = fixture.task_status(&token, &result.task_id).await.unwrap();
    assert!(serde_json::to_vec(&lookup).unwrap().len() <= AGENT_RESULT_BYTES);
    if lookup.result_truncated {
        assert!(lookup.next.unwrap().contains("read_session"));
    }
}

fn tool(reference: &str, title: &str, status: WorkStatus) -> ProviderEvent {
    ProviderEvent::ItemUpdated {
        reference: reference.into(),
        item_kind: ItemKind::Tool,
        text: String::new(),
        completed: status != WorkStatus::Running,
        work: Some(WorkItem {
            title: title.into(),
            status,
            output: String::new(),
            output_dropped_bytes: 0,
            changes: vec![],
            action: None,
        }),
    }
}

/// While a wait holds the parent's agent and it does nothing else, the
/// parent says so, live only. A wait that ran out of time is about to be
/// called again; other work, or a result, marks where the agent went on.
#[tokio::test]
async fn a_parent_shows_that_its_agent_only_waits_and_where_it_went_on() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let control = || fixture.engine.read_session_control(&parent).unwrap();
    let wait = || control().summary.subagent_wait;
    let turn = control().latest_turn.unwrap().id;
    let ingest = |event| fixture.engine.ingest(&parent, &turn, event);
    assert_eq!(wait(), None, "a running child alone is no wait");

    // The wait's own call is no work, whichever way its provider names it.
    ingest(tool(
        "call",
        "mcp__bytebite-code__task_wait",
        WorkStatus::Running,
    ));
    let (first, ()) = tokio::join!(fixture.task_wait(&token, None, 1), async {
        until(|| wait().is_some_and(|wait| wait.resumed_at_ms.is_none())).await;
        let state = fixture.engine.0.lock_state().unwrap();
        let saved = state.store.as_ref().unwrap().summaries().unwrap();
        let saved = saved.iter().find(|summary| summary.id == parent).unwrap();
        assert_eq!(saved.subagent_wait, None, "live only");
    });
    assert!(first.unwrap().timed_out);
    ingest(tool(
        "call",
        "mcp__bytebite-code__task_wait",
        WorkStatus::Succeeded,
    ));
    assert!(
        wait().unwrap().resumed_at_ms.is_none(),
        "a wait that timed out is called again"
    );

    ingest(tool("build", "Build", WorkStatus::Running));
    let resumed = wait().unwrap();
    assert!(resumed.resumed_at_ms.is_some(), "other work ends the wait");
    let build = fixture.engine.0.lock_state().unwrap().sessions[&parent].next_item - 1;
    assert_eq!(
        u64::from(resumed.position),
        build,
        "the work that ended the wait comes after it"
    );
    ingest(tool("build", "Build", WorkStatus::Succeeded));
    assert_eq!(wait(), Some(resumed), "work that ended is no wait");

    let (second, ()) = tokio::join!(fixture.task_wait(&token, None, 10), async {
        until(|| wait().is_some_and(|wait| wait.resumed_at_ms.is_none())).await;
        fixture.script.release("hold:child");
    });
    assert!(!second.unwrap().timed_out);
    until(|| wait().is_some_and(|wait| wait.resumed_at_ms.is_some())).await;

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    assert_eq!(wait(), None, "the ended Turn is one Turn");
}

#[tokio::test]
async fn a_timeout_ends_on_compaction_or_a_call_reported_only_at_its_end() {
    use bytebite_code_contracts::CompactionState;
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let control = || fixture.engine.read_session_control(&parent).unwrap();
    let turn = control().latest_turn.unwrap().id;
    let wait = || control().summary.subagent_wait.unwrap();
    let compact = |state| {
        fixture.engine.ingest(
            &parent,
            &turn,
            ProviderEvent::InlineCompaction {
                reference: "compact".into(),
                state,
            },
        )
    };
    assert!(fixture.task_wait(&token, None, 1).await.unwrap().timed_out);
    assert!(wait().resumed_at_ms.is_none());
    compact(CompactionState::Running);
    assert!(wait().resumed_at_ms.is_some(), "the provider is compacting");
    compact(CompactionState::Completed);
    assert!(fixture.task_wait(&token, None, 1).await.unwrap().timed_out);
    assert!(wait().resumed_at_ms.is_none());
    fixture.engine.ingest(
        &parent,
        &turn,
        tool("ls", "List files", WorkStatus::Succeeded),
    );
    assert!(wait().resumed_at_ms.is_some(), "a short call is work too");
    fixture.script.release("hold:child");
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn an_older_open_message_does_not_split_a_repeated_wait() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, titled("hold:child", "Child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let control = || fixture.engine.read_session_control(&parent).unwrap();
    let turn = control().latest_turn.unwrap().id;
    let wait = || control().summary.subagent_wait;
    let ingest = |event| fixture.engine.ingest(&parent, &turn, event);
    let message = |completed| ProviderEvent::ItemUpdated {
        reference: "words".into(),
        item_kind: ItemKind::AssistantMessage,
        text: "Checking the queue.".into(),
        completed,
        work: None,
    };
    ingest(message(false));
    ingest(tool("call", "bytebite-code.task_wait", WorkStatus::Running));
    assert!(fixture.task_wait(&token, None, 1).await.unwrap().timed_out);
    let first = wait().unwrap();
    assert!(first.resumed_at_ms.is_none());
    ingest(tool(
        "call",
        "bytebite-code.task_wait",
        WorkStatus::Succeeded,
    ));
    assert_eq!(
        wait().as_ref(),
        Some(&first),
        "the earlier message is still open"
    );
    ingest(message(true));
    assert_eq!(wait(), Some(first), "a late completion is not new work");
    fixture.script.release("hold:child");
    fixture.script.release("hold:parent");
}
