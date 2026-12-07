//! `task_answer` and the Requests `task_status` lists, against the real
//! engine (GEN-69), on the scripted peers of the agent call tests: a parent's
//! agent answers its child's question and the child goes on, races the
//! user for one Request, allows only what it could do itself, and a retry
//! of its answer replays across a restart without answering twice.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::TaskState;
use sphyrna_contracts::agent_calls::{
    AgentAnswer, AgentDecision, AgentQuestionAnswer, AgentRequestKind, AgentTaskAnswer,
    AgentTaskStatus, DelegateCall, TaskAnswerCall,
};

impl Fixture {
    async fn task_answer(
        &self,
        token: &str,
        call: TaskAnswerCall,
    ) -> Result<AgentTaskAnswer, AgentCallFailure> {
        match self.call(token, AgentCall::TaskAnswer(call)).await {
            Ok(Some(AgentReply::TaskAnswer(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    /// The child's first open Request, once it asks.
    async fn asked(&self, child: &str) -> String {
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

    fn open_in(&self, child: &str) -> usize {
        self.engine
            .read_session_control(child)
            .unwrap()
            .pending_requests
            .len()
    }

    fn answers(&self) -> Vec<String> {
        self.script.answers.lock().unwrap().clone()
    }
}

fn decide(task_id: &str, request_id: &str, decision: AgentDecision) -> TaskAnswerCall {
    TaskAnswerCall {
        task_id: task_id.into(),
        request_id: request_id.into(),
        decision: Some(decision),
        answers: None,
    }
}

fn reply(task_id: &str, request_id: &str, option: &str, text: &str) -> TaskAnswerCall {
    TaskAnswerCall {
        task_id: task_id.into(),
        request_id: request_id.into(),
        decision: None,
        answers: Some(vec![AgentQuestionAnswer {
            question_id: "crate".into(),
            option_ids: if option.is_empty() {
                vec![]
            } else {
                vec![option.into()]
            },
            text: text.into(),
        }]),
    }
}

/// `task_status` lists the child's question with its options; only the
/// parent can answer it, with answers that fit; the answer reaches the
/// child's provider, whose Turn goes on to its result, and the parent's
/// count of the child's Requests clears as for the user's answer.
#[tokio::test]
async fn a_parent_answers_its_childs_question_and_the_child_goes_on() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, delegate_call("question: which crate"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;

    let status = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(status.status, AgentTaskStatus::Waiting);
    assert_eq!(status.requests.len(), 1);
    let listed = &status.requests[0];
    assert_eq!(
        (listed.request_id.as_str(), listed.kind),
        (request.as_str(), AgentRequestKind::Question)
    );
    assert!(listed.decisions.is_empty());
    let question = &listed.questions[0];
    assert_eq!(
        (
            question.question_id.as_str(),
            question.prompt.as_str(),
            question.options[0].option_id.as_str(),
            question.allow_free_text,
        ),
        ("crate", "Which crate should I test?", "engine", true)
    );

    let (_, other) = fixture.session("hold:other").await;
    let child_token = fixture.script.token("question: which crate");
    for token in [&other, &child_token] {
        assert_eq!(
            code(
                fixture
                    .task_answer(token, reply(&task.task_id, &request, "engine", ""))
                    .await
            ),
            AgentErrorCode::TaskNotFound
        );
    }
    for wrong in [
        reply(&task.task_id, &request, "no-such-option", ""),
        reply(&task.task_id, &request, "", ""),
        decide(&task.task_id, &request, AgentDecision::Deny),
    ] {
        assert_eq!(
            code(fixture.task_answer(&token, wrong).await),
            AgentErrorCode::InvalidRequest
        );
    }
    assert_eq!(
        fixture.open_in(&task.session_id),
        1,
        "refusals change nothing"
    );

    let answered = fixture
        .task_answer(&token, reply(&task.task_id, &request, "engine", ""))
        .await
        .unwrap();
    assert_eq!(
        (answered.answer, answered.replayed),
        (AgentAnswer::Answered, false)
    );
    until(|| fixture.answers() == ["engine"]).await;
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .any(|stored| stored.state == TaskState::Completed)
    })
    .await;
    assert_eq!(
        fixture.tasks(&parent)[0].result.as_deref(),
        Some("tested engine"),
        "the child's Turn went on with the answer"
    );
    until(|| {
        fixture
            .engine
            .read_session_control(&parent)
            .unwrap()
            .summary
            .child_requests
            .is_none()
    })
    .await;
    for prompt in ["hold:parent", "hold:other"] {
        fixture.script.release(prompt);
    }
}

/// The user's answer and the parent's agent's answer to one approval race;
/// exactly one reaches the child's provider and the other is refused, the
/// agent's as `already_answered`.
#[tokio::test]
async fn the_users_answer_and_the_agents_race_and_exactly_one_wins() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, delegate_call("hold:asking child"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;

    let engine = fixture.engine.clone();
    let (child, user_request) = (task.session_id.clone(), request.clone());
    let user = tokio::task::spawn_blocking(move || {
        engine.dispatch(Command::AnswerRequest {
            command_id: id(),
            session_id: child,
            request_id: user_request,
            option_id: "allow".into(),
        })
    });
    let agent = fixture.task_answer(&token, decide(&task.task_id, &request, AgentDecision::Deny));
    let (user, agent) = tokio::join!(user, agent);
    let user = user.unwrap();
    match &agent {
        Ok(reply) => {
            assert_eq!(reply.answer, AgentAnswer::Denied);
            assert!(!user.accepted, "{user:?}");
        }
        Err(failure) => {
            assert!(user.accepted, "{user:?}");
            let refused: Result<AgentTaskAnswer, _> = Err(failure.clone());
            assert_eq!(code(refused), AgentErrorCode::AlreadyAnswered);
        }
    }
    until(|| fixture.answers().len() == 1).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fixture.answers().len(), 1, "one answer reached the child");

    // Once the Request has resolved, the agent's retry replays its own
    // answer, or finds the user's.
    until(|| fixture.open_in(&task.session_id) == 0).await;
    let late = fixture
        .task_answer(&token, decide(&task.task_id, &request, AgentDecision::Deny))
        .await;
    match agent {
        Ok(first) => assert_eq!(
            late.unwrap(),
            AgentTaskAnswer {
                replayed: true,
                ..first
            }
        ),
        Err(_) => assert_eq!(code(late), AgentErrorCode::AlreadyAnswered),
    }
    assert_eq!(fixture.answers().len(), 1);
    fixture.script.release("hold:asking child");
    fixture.script.release("hold:parent");
}

/// A parent allows an approval only when its own Turn would run any action
/// unasked (full access, not Plan), and only with the option that allows
/// the one action once; otherwise the Request stays the user's and nothing
/// is saved, so the parent can still deny it. A parent whose Turn ended
/// can answer nothing.
#[tokio::test]
async fn a_parent_allows_only_what_it_could_do_itself_and_can_deny() {
    let (fixture, _store) = checked_fixture().await;

    // At the narrowest level: deny only.
    let (_, narrow) = fixture.session_in("safe", "hold:narrow").await;
    let task = fixture
        .delegate(&narrow, delegate_call("hold:asking narrow child"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    let status = fixture.task_status(&narrow, &task.task_id).await.unwrap();
    assert_eq!(status.requests[0].kind, AgentRequestKind::Approval);
    assert_eq!(status.requests[0].subject, "cargo test");
    assert_eq!(status.requests[0].decisions, [AgentDecision::Deny]);
    assert_eq!(
        code(
            fixture
                .task_answer(
                    &narrow,
                    decide(&task.task_id, &request, AgentDecision::Allow)
                )
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    assert_eq!(fixture.open_in(&task.session_id), 1, "it stays the user's");
    assert!(fixture.answers().is_empty());
    let denied = fixture
        .task_answer(
            &narrow,
            decide(&task.task_id, &request, AgentDecision::Deny),
        )
        .await
        .unwrap();
    assert_eq!(denied.answer, AgentAnswer::Denied);
    until(|| fixture.answers() == ["deny"]).await;

    // At full access in Plan: Plan counts as the narrowest level.
    let (_, planning) = fixture
        .session_with(
            WorkModes {
                runtime_mode: "full".into(),
                interaction_mode: InteractionMode::Plan,
            },
            "hold:planning",
        )
        .await;
    let planned = fixture
        .delegate(&planning, delegate_call("hold:asking planned child"))
        .await
        .unwrap();
    let planned_request = fixture.asked(&planned.session_id).await;
    assert_eq!(
        code(
            fixture
                .task_answer(
                    &planning,
                    decide(&planned.task_id, &planned_request, AgentDecision::Allow)
                )
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );

    // At full access: allowed once, its child asking at a narrower level.
    let (full_parent, full) = fixture.session_in("full", "hold:full").await;
    let allowed_task = fixture
        .delegate(
            &full,
            DelegateCall {
                permission_level: Some("safe".into()),
                ..delegate_call("hold:asking full child")
            },
        )
        .await
        .unwrap();
    let allowed_request = fixture.asked(&allowed_task.session_id).await;
    let status = fixture
        .task_status(&full, &allowed_task.task_id)
        .await
        .unwrap();
    assert_eq!(
        status.requests[0].decisions,
        [AgentDecision::Allow, AgentDecision::Deny]
    );

    // Its Turn ended, the parent can answer nothing.
    fixture.script.release("hold:full");
    fixture.settled(&full_parent, 1).await;
    assert_eq!(
        code(
            fixture
                .task_answer(
                    &full,
                    decide(
                        &allowed_task.task_id,
                        &allowed_request,
                        AgentDecision::Allow
                    )
                )
                .await
        ),
        AgentErrorCode::CallerNotActive
    );
    assert_eq!(fixture.open_in(&allowed_task.session_id), 1);

    fixture.follow(&full_parent, "hold:full again");
    fixture.received_all(&["hold:full again"]).await;
    let full = fixture.script.token("hold:full again");
    let allowed = fixture
        .task_answer(
            &full,
            decide(
                &allowed_task.task_id,
                &allowed_request,
                AgentDecision::Allow,
            ),
        )
        .await
        .unwrap();
    assert_eq!(allowed.answer, AgentAnswer::Allowed);
    until(|| fixture.answers() == ["deny", "allow"]).await;

    for prompt in [
        "hold:asking narrow child",
        "hold:asking planned child",
        "hold:asking full child",
        "hold:narrow",
        "hold:planning",
        "hold:full again",
    ] {
        fixture.script.release(prompt);
    }
}

/// The same answer again returns the first receipt, also after Quit and
/// relaunch, and never answers twice; another answer to the answered
/// Request is `already_answered`.
#[tokio::test]
async fn an_answer_replays_across_a_restart_and_answers_once() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, delegate_call("question: which crate"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    let call = reply(&task.task_id, &request, "", "the app");
    let first = fixture.task_answer(&token, call.clone()).await.unwrap();
    let again = fixture.task_answer(&token, call.clone()).await.unwrap();
    assert_eq!(
        again,
        AgentTaskAnswer {
            replayed: true,
            ..first.clone()
        }
    );
    assert_eq!(
        code(
            fixture
                .task_answer(&token, reply(&task.task_id, &request, "engine", ""))
                .await
        ),
        AgentErrorCode::AlreadyAnswered
    );
    until(|| fixture.answers() == ["the app"]).await;
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .any(|stored| stored.state == TaskState::Completed)
    })
    .await;
    fixture.engine.shutdown().await;
    drop(fixture);

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    fixture.engine.dispatch(Command::ResumeQueue {
        command_id: id(),
        session_id: parent.clone(),
    });
    fixture.settled(&parent, 1).await;
    fixture.follow(&parent, "hold:parent again");
    fixture.received_all(&["hold:parent again"]).await;
    let token = fixture.script.token("hold:parent again");
    let replayed = fixture.task_answer(&token, call).await.unwrap();
    assert_eq!(
        replayed,
        AgentTaskAnswer {
            replayed: true,
            ..first
        }
    );
    assert!(fixture.answers().is_empty(), "nothing was answered again");
    fixture.script.release("hold:parent again");
}
