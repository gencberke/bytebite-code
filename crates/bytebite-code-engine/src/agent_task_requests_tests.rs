//! `task_answer` and the Requests `task_status` lists, against the real
//! engine (GEN-69), on the scripted peers of the agent call tests: a parent's
//! agent answers its child's question and the child goes on, races the
//! user for one Request, allows only what it could do itself, and a retry
//! of its answer replays across a restart without answering twice.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::TaskState;
use bytebite_code_contracts::agent_calls::{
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

/// A parent's agent allows its child's approval only while its own Turn
/// would run any action unasked (full access, not Plan), and only with the
/// option that allows the one action once, never the lasting one; in a
/// narrower mode the refusal leaves the Request to the user and saves
/// nothing, so the parent can still deny it (owner's answer of
/// 2026-12-08). A parent whose Turn ended can answer nothing.
#[tokio::test]
async fn a_parent_allows_only_what_it_could_do_itself_and_can_deny() {
    let (fixture, _store) = checked_fixture().await;
    let plan_at_full = WorkModes {
        runtime_mode: "full".into(),
        interaction_mode: InteractionMode::Plan,
    };
    for (name, parent_modes) in [
        ("safe", modes("safe")),
        ("edits", modes("edits")),
        ("plan", plan_at_full),
    ] {
        let parent_prompt = format!("hold:{name} parent");
        let child_prompt = format!("hold:asking {name} child");
        let (parent, token) = fixture.session_with(parent_modes, &parent_prompt).await;
        let task = fixture
            .delegate(
                &token,
                DelegateCall {
                    permission_level: Some("safe".into()),
                    ..delegate_call(&child_prompt)
                },
            )
            .await
            .unwrap();
        let request = fixture.asked(&task.session_id).await;
        let status = fixture.task_status(&token, &task.task_id).await.unwrap();
        let listed = &status.requests[0];
        assert_eq!(
            (listed.kind, listed.subject.as_str()),
            (AgentRequestKind::Approval, "cargo test")
        );
        assert_eq!(listed.decisions, [AgentDecision::Deny], "in {name}");
        assert_eq!(
            code(
                fixture
                    .task_answer(
                        &token,
                        decide(&task.task_id, &request, AgentDecision::Allow)
                    )
                    .await
            ),
            AgentErrorCode::PermissionEscalationDenied,
            "in {name}"
        );
        assert_eq!(fixture.open_in(&task.session_id), 1, "it stays the user's");
        let denied = fixture
            .task_answer(&token, decide(&task.task_id, &request, AgentDecision::Deny))
            .await
            .unwrap();
        assert_eq!(denied.answer, AgentAnswer::Denied);
        // Released only once its denial arrived, which a release would cut.
        until(|| fixture.answers().last().map(String::as_str) == Some("deny")).await;
        fixture.script.answers.lock().unwrap().clear();
        fixture.script.release(&child_prompt);
        fixture.script.release(&parent_prompt);
        fixture.settled(&parent, 1).await;
    }

    // At full access: allowed once, its child asking at a narrower level.
    let (parent, token) = fixture.session_in("full", "hold:full parent").await;
    let task = fixture
        .delegate(
            &token,
            DelegateCall {
                permission_level: Some("safe".into()),
                ..delegate_call("hold:asking full child")
            },
        )
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    let status = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(
        status.requests[0].decisions,
        [AgentDecision::Allow, AgentDecision::Deny]
    );

    // The approval never starts another parent Turn.
    fixture.script.release("hold:full parent");
    fixture.settled(&parent, 1).await;
    assert_eq!(
        code(
            fixture
                .task_answer(
                    &token,
                    decide(&task.task_id, &request, AgentDecision::Allow)
                )
                .await
        ),
        AgentErrorCode::CallerNotActive
    );
    assert_eq!(fixture.open_in(&task.session_id), 1);

    fixture.follow(&parent, "hold:full again");
    fixture.received_all(&["hold:full again"]).await;
    let token = fixture.script.token("hold:full again");
    let allowed = fixture
        .task_answer(
            &token,
            decide(&task.task_id, &request, AgentDecision::Allow),
        )
        .await
        .unwrap();
    assert_eq!(allowed.answer, AgentAnswer::Allowed);
    // The option that allows once, never the lasting "always".
    until(|| fixture.answers() == ["allow"]).await;
    fixture.script.release("hold:asking full child");
    fixture.script.release("hold:full again");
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

/// An answer that would reach the child's provider after its Turn's driver
/// ended, before the Turn's end is recorded, is refused and commits
/// nothing: the controls it would go by are closed. The user's answer goes
/// by the same check (sixth outside review).
#[tokio::test]
async fn an_answer_after_the_childs_controls_closed_is_refused_and_kept_by_none() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, delegate_call("question: which crate"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    let child = task.session_id.clone();
    // As when the child's Turn driver has just returned: its controls'
    // receiver is gone while the runtime still records the Turn.
    let open = {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let (closed, receiver) = tokio::sync::mpsc::unbounded_channel();
        drop(receiver);
        std::mem::replace(
            &mut state.runtime_turn_mut(&child).unwrap().controls,
            closed,
        )
    };
    assert_eq!(
        code(
            fixture
                .task_answer(&token, reply(&task.task_id, &request, "engine", ""))
                .await
        ),
        AgentErrorCode::RequestNotOpen
    );
    let user = fixture.engine.dispatch(Command::AnswerQuestion {
        command_id: id(),
        session_id: child.clone(),
        request_id: request.clone(),
        answers: vec![bytebite_code_contracts::QuestionAnswer {
            question_id: "crate".into(),
            option_ids: vec!["engine".into()],
            text: String::new(),
        }],
    });
    assert!(!user.accepted, "{user:?}");
    {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let saved = state
            .store
            .as_ref()
            .unwrap()
            .agent_request(&parent, &format!("task_answer:{request}"))
            .unwrap();
        assert_eq!(saved, None, "no receipt");
        state.runtime_turn_mut(&child).unwrap().controls = open;
    }
    assert_eq!(fixture.open_in(&child), 1, "the Request stays open");

    // With the path open again the same answer goes through.
    fixture
        .task_answer(&token, reply(&task.task_id, &request, "engine", "  "))
        .await
        .unwrap();
    until(|| fixture.answers() == ["engine"]).await;
    // Only a task the caller delegated answers for a receipt it holds.
    assert_eq!(
        code(
            fixture
                .task_answer(&token, reply("no-such-task", &request, "engine", ""))
                .await
        ),
        AgentErrorCode::TaskNotFound
    );
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn plan_parent_cannot_answer_an_ordinary_read_only_child() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session_in("safe", "hold:parent").await;
    let task = fixture
        .delegate(&token, delegate_call("question: which crate"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    assert!(
        !fixture
            .task_status(&token, &task.task_id)
            .await
            .unwrap()
            .requests[0]
            .user_only
    );
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 2).await;
    fixture.configure(
        &parent,
        WorkModes {
            interaction_mode: InteractionMode::Plan,
            ..modes("safe")
        },
    );
    fixture.follow(&parent, "hold:planning");
    until(|| {
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, prompt)| prompt == "hold:planning")
    })
    .await;
    let token = fixture.script.token("hold:planning");
    let status = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert!(status.requests[0].user_only);
    assert_eq!(
        code(
            fixture
                .task_answer(&token, reply(&task.task_id, &request, "engine", ""))
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    assert_eq!(fixture.open_in(&task.session_id), 1);
    let cancel = AgentCall::TaskCancel(bytebite_code_contracts::agent_calls::TaskCall {
        task_id: task.task_id.clone(),
    });
    assert!(matches!(
        fixture.call(&token, cancel).await,
        Ok(Some(AgentReply::TaskCancel(_)))
    ));
    fixture.script.release("hold:planning");
}

/// Answering directs the child as a message would: once the user narrows
/// the parent, its agent cannot answer a child that works wider, which is
/// the user's to answer. An answer of more than a message's length, and a
/// `request_id` among the answers' receipt keys, are refused (sixth outside
/// review).
#[tokio::test]
async fn a_narrowed_parent_cannot_answer_a_wider_child_and_answers_stay_bounded() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, wide) = fixture.session_in("full", "hold:parent").await;
    let task = fixture
        .delegate(&wide, delegate_call("question: which crate"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    fixture.script.release("hold:parent");
    // The notice of the child's question starts the next Turn.
    fixture.settled(&parent, 2).await;
    fixture.configure(&parent, modes("safe"));
    fixture.follow(&parent, "hold:parent narrowed");
    until(|| {
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, prompt)| prompt == "hold:parent narrowed")
    })
    .await;
    let narrow = fixture.script.token("hold:parent narrowed");
    let status = fixture.task_status(&narrow, &task.task_id).await.unwrap();
    assert!(status.requests[0].user_only);
    assert!(!status.next.unwrap().contains("task_answer"));

    assert_eq!(
        code(
            fixture
                .task_answer(&narrow, reply(&task.task_id, &request, "engine", ""))
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    assert_eq!(
        code(
            fixture
                .task_answer(
                    &narrow,
                    reply(&task.task_id, &request, "", &"x".repeat(120_001))
                )
                .await
        ),
        AgentErrorCode::InvalidRequest
    );
    assert_eq!(
        code(
            fixture
                .start_session(
                    &narrow,
                    StartSessionCall {
                        request_id: Some(format!("task_answer:{request}")),
                        ..start_call("hold:never")
                    }
                )
                .await
        ),
        AgentErrorCode::InvalidRequest
    );
    assert_eq!(
        fixture.open_in(&task.session_id),
        1,
        "refusals change nothing"
    );
    fixture.script.release("hold:parent narrowed");
}

/// A Request whose answer is submitting is nothing left for the parent to
/// answer: `task_status` reads the task running, counting no open Request,
/// as it lists none (sixth outside review).
#[tokio::test]
async fn a_request_whose_answer_is_submitting_leaves_the_task_running() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, delegate_call("hold:asking child"))
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    let waiting = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(
        (
            waiting.status,
            waiting.open_requests,
            waiting.requests.len()
        ),
        (AgentTaskStatus::Waiting, 1, 1)
    );
    // As between the answer's commit and the provider's resolution.
    {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let session = state.sessions.get_mut(&task.session_id).unwrap();
        let index = session.requests[&request];
        session.detail.requests[index].selected_option = Some("deny".into());
    }
    let submitting = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert_eq!(
        (
            submitting.status,
            submitting.open_requests,
            submitting.requests.len()
        ),
        (AgentTaskStatus::Running, 0, 0)
    );
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn approvals_show_long_commands_and_never_allow_an_omitted_tail() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session_in("full", "hold:parent").await;
    for (length, fits) in [(1000, true), (8000, false)] {
        let command = format!("cargo test {} --workspace", "ş".repeat(length));
        let prompt = format!("hold:asking command {command}");
        let task = fixture
            .delegate(
                &token,
                DelegateCall {
                    permission_level: Some("safe".into()),
                    ..delegate_call(&prompt)
                },
            )
            .await
            .unwrap();
        fixture.asked(&task.session_id).await;
        let task = fixture.task_status(&token, &task.task_id).await.unwrap();
        let listed = &task.requests[0];
        let wire = serde_json::to_value(listed).unwrap();
        assert_eq!(listed.decisions.contains(&AgentDecision::Allow), fits);
        if fits {
            assert_eq!(listed.subject, command);
            assert_eq!(wire["scope"], "workspace");
        } else {
            assert_eq!(wire["truncated"], true);
            assert!(task.next.as_deref().unwrap().contains("user"));
            assert_eq!(
                code(
                    fixture
                        .task_answer(
                            &token,
                            decide(&task.task_id, &listed.request_id, AgentDecision::Allow)
                        )
                        .await
                ),
                AgentErrorCode::PermissionEscalationDenied
            );
            assert_eq!(fixture.open_in(&task.session_id), 1);
        }
        let decision = if fits {
            AgentDecision::Allow
        } else {
            AgentDecision::Deny
        };
        fixture
            .task_answer(&token, decide(&task.task_id, &listed.request_id, decision))
            .await
            .unwrap();
        fixture.script.release(&prompt);
    }
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn a_question_crowded_out_by_a_result_returns_after_confirmation() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let ended = fixture
        .delegate(&token, delegate_call("large result"))
        .await
        .unwrap();
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .any(|task| task.state == TaskState::Completed)
    })
    .await;
    let asking = fixture
        .delegate(&token, delegate_call("question: which crate"))
        .await
        .unwrap();
    let id = fixture.asked(&asking.session_id).await;
    let first = fixture.task_wait(&token, None, 10).await.unwrap();
    assert_eq!(first.tasks.len(), 1);
    assert_eq!(first.tasks[0].task_id, ended.task_id);
    fixture
        .confirm_wait(&token, vec![ended.task_id])
        .await
        .unwrap();
    let second = fixture.task_wait(&token, None, 2).await.unwrap();
    assert!(!second.timed_out);
    assert_eq!(second.tasks[0].requests[0].request_id, id);
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn oversized_question_is_reported_once_and_stays_open_for_the_user() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session("hold:parent").await;
    let child = fixture
        .delegate(&token, delegate_call("question: oversized"))
        .await
        .unwrap();
    let first = fixture.task_wait(&token, None, 10).await.unwrap();
    let request = &first.tasks[0].requests[0];
    assert_eq!(serde_json::to_value(request).unwrap()["truncated"], true);
    assert!(first.next.unwrap().contains("user"));
    assert_eq!(
        code(
            fixture
                .task_answer(&token, reply(&child.task_id, &request.request_id, "0", ""))
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    assert!(fixture.task_wait(&token, None, 1).await.unwrap().timed_out);
    assert_eq!(fixture.open_in(&child.session_id), 1);
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn auto_approval_stays_in_the_parent_dock_without_a_model_turn() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session_in("full", "hold:parent").await;
    let task = fixture
        .delegate(
            &token,
            DelegateCall {
                permission_level: Some("edits".into()),
                ..delegate_call("hold:asking auto")
            },
        )
        .await
        .unwrap();
    let request = fixture.asked(&task.session_id).await;
    let waited = fixture.task_wait(&token, None, 1).await.unwrap();
    assert!(
        waited.timed_out,
        "an approval must not wake the waiting parent"
    );
    let status = fixture.task_status(&token, &task.task_id).await.unwrap();
    assert!(status.requests[0].user_only && status.requests[0].decisions.is_empty());
    for decision in [AgentDecision::Allow, AgentDecision::Deny] {
        assert_eq!(
            code(
                fixture
                    .task_answer(&token, decide(&task.task_id, &request, decision))
                    .await
            ),
            AgentErrorCode::PermissionEscalationDenied
        );
    }
    let summary = fixture
        .engine
        .read_session_control(&parent)
        .unwrap()
        .summary;
    assert!(summary.queue.entries.is_empty());
    assert_eq!(
        summary.child_requests.unwrap()[0].session_id,
        task.session_id
    );
    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    assert_eq!(fixture.open_in(&task.session_id), 1);
    assert!(
        fixture
            .engine
            .dispatch(Command::AnswerRequest {
                command_id: id(),
                session_id: task.session_id,
                request_id: request,
                option_id: "deny".into()
            })
            .accepted
    );
    fixture.script.release("hold:asking auto");
}
