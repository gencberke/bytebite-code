//! A delegated child's Request told to its parent's agent (GEN-69; the
//! owner's answer of 2026-12-08), against the real engine on the scripted
//! peers of the agent call tests: one queued message per Request, the child
//! as its sender, also across a restart; dropped once the Request is
//! answered first, and checked again as it starts; held with a held queue;
//! cleared by the parent's Stop and by its archive; and a parent's agent
//! that reads it answers with `task_answer` and the child goes on.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::TaskState;
use bytebite_code_contracts::agent_calls::{
    AgentAnswer, AgentQuestionAnswer, AgentTaskAnswer, DelegateCall, TaskAnswerCall,
};
use bytebite_code_contracts::{
    ArchiveDelegatedTasks, ChildRequestKind, ChildRequestNotice, EntityUpdate, QueuedMessage,
};

impl Fixture {
    /// The child's Request notices queued in `parent`.
    fn notices(&self, parent: &str) -> Vec<QueuedMessage> {
        self.engine
            .read_session_control(parent)
            .unwrap()
            .summary
            .queue
            .entries
            .into_iter()
            .filter(|entry| entry.child_request_id.is_some())
            .collect()
    }

    /// Every notice a parent's agent received in this app instance.
    fn notice_prompts(&self) -> Vec<String> {
        self.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .map(|(_, prompt)| prompt.clone())
            .filter(|prompt| prompt.starts_with(NOTICE))
            .collect()
    }

    fn notice_receipt(&self, parent: &str, request: &str) -> bool {
        let state = self.engine.0.lock_state().unwrap();
        state
            .store
            .as_ref()
            .unwrap()
            .agent_request(parent, &format!("child_request:{request}"))
            .unwrap()
            .is_some()
    }

    /// The child's first open Request, once it asks.
    pub(super) async fn asks(&self, child: &str) -> String {
        until(|| {
            !self
                .engine
                .read_session_control(child)
                .unwrap()
                .pending_requests
                .is_empty()
        })
        .await;
        self.engine
            .read_session_control(child)
            .unwrap()
            .pending_requests[0]
            .id
            .clone()
    }

    /// The child's Request committed again as it stands, as a provider
    /// reporting it twice would.
    fn commit_request_again(&self, child: &str, request: &str) {
        let mut state = self.engine.0.lock_state().unwrap();
        let session = &state.sessions[child];
        let request = session.detail.requests[session.requests[request]].clone();
        assert!(self.engine.transition(
            &mut state,
            vec![EntityUpdate::RequestChanged {
                session_id: child.into(),
                request,
            }],
            None,
            true,
        ));
    }

    fn accepted(&self, command: Command) {
        let receipt = self.engine.dispatch(command);
        assert!(receipt.accepted, "{receipt:?}");
    }
}

fn titled(brief: &str, title: &str) -> DelegateCall {
    DelegateCall {
        title: Some(title.into()),
        ..delegate_call(brief)
    }
}

/// The child asks while its parent's Turn works: one message waits in the
/// parent's queue, sent by the child and naming the Request and the tools
/// that read and answer it, and it can be neither edited nor steered. It
/// starts once the parent's Turn ends; the parent's agent answers with
/// `task_answer` and the child goes on to its result. The Request committed
/// again after its notice started queues no second one.
#[tokio::test]
async fn a_parents_agent_is_told_once_and_its_answer_continues_the_child() {
    let (fixture, _store) = checked_fixture().await;
    fixture
        .script
        .hold_notices
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("question: which crate", "Crate check"))
        .await
        .unwrap();
    let request = fixture.asks(&task.session_id).await;
    until(|| fixture.notices(&parent).len() == 1).await;
    let notice = fixture.notices(&parent).remove(0);
    assert_eq!(
        (
            notice.sender_session_id.as_deref(),
            notice.child_request_id.as_deref()
        ),
        (Some(task.session_id.as_str()), Some(request.as_str()))
    );
    // The reader is shown what the child asked, never the ids.
    let shown = Some(ChildRequestNotice {
        task_title: "Crate check".into(),
        kind: ChildRequestKind::Question,
    });
    assert_eq!(notice.child_request, shown);
    assert_eq!(
        notice.text,
        format!(
            "[ByteBite Code] Your delegated task Crate check asks: Which crate should I test? Read task_status (task_id {}) before deciding. Leave incomplete or user-only decisions to the user.",
            task.task_id
        )
    );
    let edit = fixture.engine.dispatch(Command::EditQueuedMessage {
        command_id: id(),
        session_id: parent.clone(),
        message_id: notice.id.clone(),
        text: "Something else".into(),
        attachment_ids: vec![],
        skills: None,
    });
    assert!(!edit.accepted, "{edit:?}");
    assert!(fixture.notice_prompts().is_empty(), "it waits for the Turn");

    fixture.script.release("hold:parent");
    until(|| fixture.notice_prompts() == [notice.text.clone()]).await;
    assert!(fixture.notices(&parent).is_empty());
    let started = fixture.saved_items(&parent);
    let message = started
        .iter()
        .find(|item| item.text == notice.text)
        .expect("the notice opened the parent's Turn");
    assert_eq!(
        message.sender_session_id.as_deref(),
        Some(task.session_id.as_str())
    );
    assert_eq!(message.child_request, shown, "saved with the message");

    // Reported again while the parent's agent reads it: no second notice.
    fixture.commit_request_again(&task.session_id, &request);
    assert!(fixture.notices(&parent).is_empty());
    assert!(fixture.notice_receipt(&parent, &request));

    let notice_token = fixture.script.token(&notice.text);
    let answer = fixture
        .call(
            &notice_token,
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
    until(|| fixture.script.answers.lock().unwrap().as_slice() == ["engine"]).await;
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .any(|stored| stored.state == TaskState::Completed)
    })
    .await;
    assert_eq!(
        fixture.tasks(&parent)[0].result.as_deref(),
        Some("tested engine")
    );
    fixture.script.release(&notice.text);
    assert_eq!(fixture.notice_prompts().len(), 1);
}

/// A notice queued behind the parent's Turn leaves the queue once the user
/// answers the Request first. One whose Request closed without a change the
/// queue heard of is checked again as it would start, and leaves then.
#[tokio::test]
async fn a_notice_leaves_once_its_request_is_answered_and_is_checked_as_it_starts() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let first = fixture
        .delegate(&token, titled("question: first", "First"))
        .await
        .unwrap();
    let request = fixture.asks(&first.session_id).await;
    until(|| fixture.notices(&parent).len() == 1).await;
    fixture.accepted(Command::AnswerQuestion {
        command_id: id(),
        session_id: first.session_id.clone(),
        request_id: request,
        answers: vec![bytebite_code_contracts::QuestionAnswer {
            question_id: "crate".into(),
            option_ids: vec!["engine".into()],
            text: String::new(),
        }],
    });
    until(|| fixture.notices(&parent).is_empty()).await;

    let second = fixture
        .delegate(&token, titled("question: second", "Second"))
        .await
        .unwrap();
    let request = fixture.asks(&second.session_id).await;
    until(|| fixture.notices(&parent).len() == 1).await;
    // As between an answer's commit and the provider's resolution, with no
    // change the parent's queue heard of.
    {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let session = state.sessions.get_mut(&second.session_id).unwrap();
        let index = session.requests[&request];
        session.detail.requests[index]
            .question
            .as_mut()
            .unwrap()
            .answers = Some(vec![]);
    }
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    until(|| fixture.notices(&parent).is_empty()).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(fixture.notice_prompts().is_empty(), "no notice started");
    assert_eq!(fixture.latest_status(&parent), TurnStatus::Completed);
    for prompt in ["question: first", "question: second"] {
        fixture.script.release(prompt);
    }
}

/// A notice joins a held queue and stays held: it never releases the queue,
/// and nothing starts it, also once the parent's Turn ends. An archive that
/// stops the parent's tasks takes it with them.
#[tokio::test]
async fn a_notice_waits_in_a_held_queue_and_goes_with_the_archive() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture.accepted(Command::PauseQueue {
        command_id: id(),
        session_id: parent.clone(),
    });
    let task = fixture
        .delegate(&token, titled("question: child", "Child"))
        .await
        .unwrap();
    let request = fixture.asks(&task.session_id).await;
    until(|| fixture.notices(&parent).len() == 1).await;
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let queue = fixture
        .engine
        .read_session_control(&parent)
        .unwrap()
        .summary
        .queue;
    assert!(queue.paused, "the notice never releases the held queue");
    assert_eq!(fixture.notices(&parent).len(), 1);
    assert!(fixture.notice_prompts().is_empty());
    assert!(fixture.notice_receipt(&parent, &request));

    fixture.accepted(Command::ArchiveWithDelegatedTasks {
        command_id: id(),
        session_id: parent.clone(),
        tasks: ArchiveDelegatedTasks::StopThem,
    });
    let archived = fixture
        .engine
        .read_session_control(&parent)
        .unwrap()
        .summary;
    assert!(archived.archive.is_some());
    assert!(archived.queue.entries.is_empty());
    assert!(fixture.notice_prompts().is_empty());
}

/// The parent's Stop clears a notice waiting behind its Turn, as it
/// disposes an owed result; nothing starts it afterwards.
#[tokio::test]
async fn the_parents_stop_clears_a_waiting_notice() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("question: child", "Child"))
        .await
        .unwrap();
    fixture.asks(&task.session_id).await;
    until(|| fixture.notices(&parent).len() == 1).await;
    fixture.accepted(Command::Interrupt {
        command_id: id(),
        session_id: parent.clone(),
        turn_id: fixture.working_turn(&parent),
    });
    assert!(fixture.notices(&parent).is_empty());
    fixture.settled(&parent, 0).await;
    fixture.follow(&parent, "next");
    fixture.settled(&parent, 1).await;
    assert!(fixture.notice_prompts().is_empty());
}

/// A notice waiting when the app quits does not outlive the restart: its
/// Request expired and its task ended interrupted, so the next launch holds
/// only the task's result, and its receipt stays, so the Request is never
/// told twice.
#[tokio::test]
async fn a_notice_waiting_at_quit_is_dropped_on_relaunch_and_never_repeated() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, titled("question: child", "Child"))
        .await
        .unwrap();
    let request = fixture.asks(&task.session_id).await;
    until(|| fixture.notices(&parent).len() == 1).await;
    fixture.engine.shutdown().await;
    drop(fixture);

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    let queue = fixture
        .engine
        .read_session_control(&parent)
        .unwrap()
        .summary
        .queue;
    assert!(fixture.notices(&parent).is_empty(), "{queue:?}");
    assert_eq!(queue.entries.len(), 1);
    assert!(queue.entries[0].delegated_task_ids.is_some());
    assert!(fixture.notice_receipt(&parent, &request));
    assert_eq!(fixture.tasks(&parent)[0].state, TaskState::Interrupted);
    fixture.accepted(Command::ResumeQueue {
        command_id: id(),
        session_id: parent.clone(),
    });
    fixture.settled(&parent, 1).await;
    assert!(fixture.notice_prompts().is_empty());
}
