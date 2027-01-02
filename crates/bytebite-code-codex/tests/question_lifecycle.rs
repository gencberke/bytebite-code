use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, QuestionAnswer, RequestStatus, TurnStatus};
use bytebite_code_engine::{Engine, HistorySnapshot as Snapshot};
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tempfile::TempDir;
use tokio::time::timeout;

struct Harness {
    engine: Engine,
    dir: TempDir,
}
impl Harness {
    fn new(scenario: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let binary = scripted_peer("bytebite-code-scripted-codex");
        let executable = StagedProvider::new(binary)
            .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", dir.path())
            .stage(dir.path(), "codex");
        let mut provider = CodexProvider::new(executable);
        provider.trace_dir = Some(dir.path().join("trace"));
        let engine = Engine::open(
            dir.path().into(),
            Arc::new(provider),
            dir.path().join("store"),
        );
        Self { engine, dir }
    }
    async fn wait(&self, predicate: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut subscription = self.engine.subscribe();
        let initial = self.engine.snapshot();
        if predicate(&initial) {
            return initial;
        }
        timeout(Duration::from_secs(8), async {
            loop {
                subscription.events.recv().await.unwrap();
                let snapshot = self.engine.snapshot();
                if predicate(&snapshot) {
                    return snapshot;
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("deadline: {:?}", self.engine.snapshot()))
    }
    async fn start(&self) {
        self.start_in(false).await;
    }
    async fn start_in(&self, auto: bool) {
        assert!(
            self.engine
                .dispatch(Command::Configure {
                    project_id: None,
                    command_id: "setup".into(),
                    workspace: self.dir.path().to_string_lossy().into(),
                    model: None,
                    effort: None,
                    modes: vec![],
                    provider_instance: None,
                })
                .accepted
        );
        self.wait(|s| {
            s.draft
                .as_ref()
                .is_some_and(|setup| setup.selection.is_some())
        })
        .await;
        if auto {
            assert!(
                self.engine
                    .dispatch(Command::SaveSetting {
                        command_id: "use-auto".into(),
                        setting: bytebite_code_contracts::Setting {
                            key: "general.defaultRuntimeMode".into(),
                            value: json!("auto")
                        },
                    })
                    .accepted
            );
        }
        assert!(
            self.engine
                .dispatch(Command::StartSession {
                    command_id: "submit".into(),
                    text: "fixture".into(),
                    expected_draft_revision: None,
                })
                .accepted
        );
    }
    fn gate(&self, name: &str) {
        std::fs::write(self.dir.path().join(name), "release").unwrap();
    }
    fn answer(
        &self,
        command: &str,
        index: usize,
        answers: Vec<QuestionAnswer>,
    ) -> bytebite_code_contracts::CommandReceipt {
        let snapshot = self.engine.snapshot();
        self.engine.dispatch(Command::AnswerQuestion {
            command_id: command.into(),
            session_id: snapshot.sessions[0].id.clone(),
            request_id: snapshot.sessions[0].requests[index].id.clone(),
            answers,
        })
    }
    fn stop(&self) {
        let snapshot = self.engine.snapshot();
        assert!(
            self.engine
                .dispatch(Command::Interrupt {
                    command_id: "stop".into(),
                    session_id: snapshot.sessions[0].id.clone(),
                    turn_id: snapshot.sessions[0].turns[0].id.clone()
                })
                .accepted
        );
    }
    fn journal(&self, stage: &str) -> Vec<Value> {
        std::fs::read_to_string(self.dir.path().join("peer.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|entry| entry["stage"] == stage)
            .map(|entry| entry["value"].clone())
            .collect()
    }
}
fn answers(snapshot: &Snapshot, index: usize) -> Vec<QuestionAnswer> {
    let questions = &snapshot.sessions[0].requests[index]
        .question
        .as_ref()
        .unwrap()
        .questions;
    vec![
        QuestionAnswer {
            question_id: "color".into(),
            option_ids: vec![questions[0].options[0].id.clone()],
            text: String::new(),
        },
        QuestionAnswer {
            question_id: "shape".into(),
            option_ids: vec![],
            text: "violet-lantern".into(),
        },
    ]
}
fn request_count(snapshot: &Snapshot, count: usize) -> bool {
    snapshot
        .sessions
        .first()
        .is_some_and(|session| session.requests.len() >= count)
}
fn ended(snapshot: &Snapshot) -> bool {
    snapshot
        .sessions
        .first()
        .and_then(|s| s.turns.first())
        .is_some_and(|turn| {
            matches!(
                turn.status,
                TurnStatus::Completed | TurnStatus::Interrupted | TurnStatus::Failed
            )
        })
}

#[tokio::test]
async fn preserves_exact_answers_without_claiming_outcomeless_closure_confirms_delivery() {
    for scenario in [
        "question-number",
        "question-string",
        "question-unknown",
        "question-optional-flags",
    ] {
        let h = Harness::new(scenario);
        h.start().await;
        let pending = h.wait(|s| request_count(s, 1) || ended(s)).await;
        let turn = &pending.sessions[0].turns[0];
        assert_eq!(
            turn.status,
            TurnStatus::Working,
            "{scenario}: {:?}",
            turn.error
        );
        let request = &pending.sessions[0].requests[0];
        if scenario == "question-optional-flags" {
            assert!(!request.question.as_ref().unwrap().questions[0].allow_free_text);
        }
        let reference: Value = serde_json::from_str(&request.provider_reference).unwrap();
        assert_eq!(reference["turnId"], "native-turn");
        assert_eq!(reference["itemId"], "question-item-one");
        assert!(!reference["threadId"].as_str().unwrap().is_empty());
        let proposed = answers(&pending, 0);
        let receipt = h.answer("answer", 0, proposed.clone());
        assert!(receipt.accepted);
        assert_eq!(h.answer("answer", 0, proposed.clone()), receipt);
        assert!(!h.answer("competing", 0, proposed.clone()).accepted);
        h.wait(|s| s.sessions[0].requests[0].response_submitted)
            .await;
        h.gate("wrong");
        let wrong = h
            .wait(|s| {
                s.sessions[0]
                    .items
                    .iter()
                    .any(|i| i.text.contains("Wrong notification sent."))
            })
            .await;
        assert_eq!(wrong.sessions[0].requests[0].status, RequestStatus::Pending);
        h.gate("resolution");
        let after_resolution = h
            .wait(|s| {
                s.sessions[0]
                    .items
                    .iter()
                    .any(|i| i.text.contains("Resolution notification sent."))
            })
            .await;
        let session = &after_resolution.sessions[0];
        assert_eq!(session.turns[0].status, TurnStatus::Working);
        assert_eq!(session.requests[0].status, RequestStatus::Expired);
        assert!(session.requests[0].uncertain);
        let control = h.engine.read_session_control(&session.id).unwrap();
        assert!(control.pending_requests.is_empty());
        assert_eq!(control.summary.pending_questions, 0);
        h.gate("continue");
        let terminal = h.wait(ended).await;
        assert_eq!(terminal.sessions[0].turns[0].status, TurnStatus::Completed);
        assert_eq!(
            terminal.sessions[0].requests[0].status,
            RequestStatus::Expired
        );
        assert!(terminal.sessions[0].requests[0].uncertain);
        assert_eq!(
            terminal.sessions[0].requests[0]
                .question
                .as_ref()
                .unwrap()
                .answers,
            Some(proposed.clone())
        );
        assert!(!h.answer("late", 0, proposed).accepted);
        h.engine.shutdown().await;
        let initializations: Vec<_> = h
            .journal("received")
            .into_iter()
            .filter(|message| message["method"] == "initialize")
            .collect();
        assert!(
            initializations
                .iter()
                .any(|message| message["params"]["capabilities"]["experimentalApi"] == false)
        );
        assert!(
            initializations
                .iter()
                .any(|message| message["params"]["capabilities"]["experimentalApi"] == true)
        );
        let native = h.journal("answer");
        assert_eq!(native.len(), 1);
        assert_eq!(
            native[0]["id"],
            if scenario == "question-string" {
                json!("7")
            } else {
                json!(7)
            }
        );
        assert_eq!(
            native[0]["result"],
            json!({"answers":{"color":{"answers":["Amber"]},"shape":{"answers":["violet-lantern"]}}})
        );
    }
}

#[tokio::test]
async fn another_question_can_arrive_while_the_first_answer_is_unconfirmed() {
    let h = Harness::new("question-pair");
    h.start().await;
    let first = h.wait(|s| request_count(s, 1)).await;
    assert!(h.answer("first", 0, answers(&first, 0)).accepted);
    h.wait(|s| s.sessions[0].requests[0].response_submitted)
        .await;
    h.gate("resolution");
    let pair = h.wait(|s| request_count(s, 2)).await;
    assert_eq!(pair.sessions[0].requests[0].status, RequestStatus::Expired);
    assert!(pair.sessions[0].requests[0].uncertain);
    let control = h.engine.read_session_control(&pair.sessions[0].id).unwrap();
    assert_eq!(control.summary.pending_questions, 1);
    assert_eq!(
        control.pending_requests[0].id,
        pair.sessions[0].requests[1].id
    );
    let second = &pair.sessions[0].requests[1]
        .question
        .as_ref()
        .unwrap()
        .questions[0];
    assert!(!second.allow_free_text);
    assert!(
        h.answer(
            "second",
            1,
            vec![QuestionAnswer {
                question_id: second.id.clone(),
                option_ids: vec![second.options[1].id.clone()],
                text: String::new()
            }]
        )
        .accepted
    );
    h.wait(|s| s.sessions[0].requests[1].response_submitted)
        .await;
    h.gate("second-resolution");
    h.gate("continue");
    let terminal = h.wait(ended).await;
    assert_eq!(terminal.sessions[0].turns[0].status, TurnStatus::Completed);
    assert!(
        terminal.sessions[0]
            .requests
            .iter()
            .all(|request| request.status == RequestStatus::Expired && request.uncertain)
    );
    h.engine.shutdown().await;
    let native = h.journal("answer");
    assert_eq!(native.len(), 2);
    assert_eq!(native[0]["id"], json!(7));
    assert_eq!(native[1]["id"], json!("7"));
    assert_eq!(
        native[1]["result"],
        json!({"answers":{"color":{"answers":["Blue"]}}})
    );
}

#[tokio::test]
async fn reused_native_rpc_id_is_refused_instead_of_misrouting_a_late_resolution() {
    let h = Harness::new("question-reused-id");
    h.start().await;
    let first = h.wait(|s| request_count(s, 1)).await;
    assert!(h.answer("first", 0, answers(&first, 0)).accepted);
    h.wait(|s| s.sessions[0].requests[0].response_submitted)
        .await;
    h.gate("resolution");
    let failed = h.wait(ended).await;
    assert_eq!(failed.sessions[0].turns[0].status, TurnStatus::Failed);
    assert_eq!(
        failed.sessions[0].turns[0].error.as_deref(),
        Some("Codex reused a request id that cannot be safely correlated")
    );
    assert_eq!(failed.sessions[0].requests.len(), 1);
    assert_eq!(
        failed.sessions[0].requests[0].status,
        RequestStatus::Expired
    );
    assert!(failed.sessions[0].requests[0].uncertain);
    h.engine.shutdown().await;
    assert_eq!(h.journal("answer").len(), 1);
}

#[tokio::test]
async fn unsupported_and_unverifiable_requests_fail_without_answering() {
    for (scenario, error) in [
        (
            "question-secret",
            "Unsupported Codex secret or unverifiable question",
        ),
        (
            "question-unverifiable-secret",
            "Unsupported Codex secret or unverifiable question",
        ),
        (
            "question-unverifiable-other",
            "Codex question: unverifiable Other support",
        ),
        (
            "question-duplicate-label",
            "Codex question: ambiguous duplicate option label",
        ),
        (
            "question-missing-option-description",
            "Codex question: missing option description",
        ),
        (
            "question-duplicate-id",
            "Codex question: duplicate question id",
        ),
        (
            "question-missing-item",
            "Codex question: missing or empty itemId",
        ),
        ("question-not-live", "Codex did not confirm a live turn"),
        (
            "question-fractional-id",
            "Codex request id must be an integer or string",
        ),
        (
            "question-auto",
            "Unsupported Codex question with automatic resolution",
        ),
        (
            "question-null-options",
            "Unsupported Codex question without choices",
        ),
    ] {
        let h = Harness::new(scenario);
        h.start().await;
        let snapshot = h.wait(ended).await;
        assert_eq!(
            snapshot.sessions[0].turns[0].status,
            TurnStatus::Failed,
            "{scenario}"
        );
        assert_eq!(
            snapshot.sessions[0].turns[0].error.as_deref(),
            Some(error),
            "{scenario}"
        );
        assert!(snapshot.sessions[0].requests.is_empty(), "{scenario}");
        h.engine.shutdown().await;
        assert!(h.journal("answer").is_empty(), "{scenario}");
    }
}

#[tokio::test]
async fn a_request_for_another_turn_is_refused_without_affecting_live_work() {
    let h = Harness::new("question-request-wrong-turn");
    h.start().await;
    h.gate("continue");
    let completed = h.wait(ended).await;
    assert_eq!(completed.sessions[0].turns[0].status, TurnStatus::Completed);
    assert!(completed.sessions[0].requests.is_empty());
    h.engine.shutdown().await;
    assert_eq!(h.journal("refusal").len(), 1);
    assert!(h.journal("answer").is_empty());
}

#[tokio::test]
async fn refused_secret_question_is_omitted_from_diagnostic_trace() {
    for scenario in ["question-secret", "question-unverifiable-secret"] {
        let h = Harness::new(scenario);
        h.start().await;
        let failed = h.wait(ended).await;
        assert_eq!(
            failed.sessions[0].turns[0].status,
            TurnStatus::Failed,
            "{scenario}"
        );
        assert_eq!(
            failed.sessions[0].turns[0].error.as_deref(),
            Some("Unsupported Codex secret or unverifiable question"),
            "{scenario}"
        );
        h.engine.shutdown().await;
        assert!(h.journal("answer").is_empty());
        let trace = std::fs::read_to_string(h.dir.path().join("trace/codex.jsonl")).unwrap();
        assert!(trace.contains("Secret or unverifiable question omitted"));
        assert!(!trace.contains("SECRET_PROVIDER_PAYLOAD"));
        assert!(!trace.contains("Which color?"));
        assert!(
            !trace.contains("Which shape?"),
            "the entire mixed request is omitted"
        );
    }
}

#[tokio::test]
async fn nonblocking_question_with_a_timer_is_refused_and_the_turn_continues() {
    let h = Harness::new("question-nonblocking");
    h.start().await;
    let notice = h
        .wait(|s| {
            s.sessions.first().is_some_and(|session| {
                session
                    .items
                    .iter()
                    .any(|item| item.text.contains("nonblocking input"))
            })
        })
        .await;
    assert!(notice.sessions[0].requests.is_empty());
    h.gate("continue");
    let completed = h.wait(ended).await;
    assert_eq!(completed.sessions[0].turns[0].status, TurnStatus::Completed);
    h.engine.shutdown().await;
    assert!(h.journal("answer").is_empty());
    let refusals = h.journal("refusal");
    assert_eq!(refusals.len(), 1);
    assert!(
        refusals[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("automatic resolution")
    );
}

#[tokio::test]
async fn events_from_another_codex_thread_do_not_end_the_turn() {
    // Codex's own subagents report in other threads; T3 Code ignores those
    // notifications and refuses their blocking requests (GEN-157).
    let h = Harness::new("other-thread");
    h.start().await;
    let terminal = h.wait(ended).await;
    let session = &terminal.sessions[0];
    assert_eq!(session.turns[0].status, TurnStatus::Completed);
    assert_eq!(session.turns[0].error, None);
    assert!(session.requests.is_empty());
    assert!(
        !session
            .items
            .iter()
            .any(|item| item.text.contains("Subagent"))
    );
    h.engine.shutdown().await;
    let refusals = h.journal("refusal");
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0]["id"], "foreign-approval");
}

#[tokio::test]
async fn a_question_from_another_thread_is_refused_and_the_turn_continues() {
    let h = Harness::new("question-request-wrong-thread");
    h.start().await;
    timeout(Duration::from_secs(8), async {
        while h.journal("refusal").is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the foreign question is refused");
    assert!(h.engine.snapshot().sessions[0].requests.is_empty());
    h.gate("continue");
    let completed = h.wait(ended).await;
    assert_eq!(completed.sessions[0].turns[0].status, TurnStatus::Completed);
    h.engine.shutdown().await;
    assert!(h.journal("answer").is_empty());
}

#[tokio::test]
async fn a_resolution_from_another_thread_is_ignored() {
    let h = Harness::new("question-wrong-thread");
    h.start().await;
    let pending = h.wait(|s| request_count(s, 1)).await;
    assert!(h.answer("answer", 0, answers(&pending, 0)).accepted);
    h.wait(|s| s.sessions[0].requests[0].response_submitted)
        .await;
    h.gate("wrong");
    h.wait(|s| {
        s.sessions[0]
            .items
            .iter()
            .any(|item| item.text.contains("Wrong notification sent."))
    })
    .await;
    let running = h.engine.snapshot();
    assert_eq!(running.sessions[0].turns[0].status, TurnStatus::Working);
    assert_eq!(
        running.sessions[0].requests[0].status,
        RequestStatus::Pending
    );
    h.gate("resolution");
    h.gate("continue");
    let terminal = h.wait(ended).await;
    assert_eq!(terminal.sessions[0].turns[0].status, TurnStatus::Completed);
    // The Turn settles the question as an ordinary outcomeless closure does.
    assert_eq!(
        terminal.sessions[0].requests[0].status,
        RequestStatus::Expired
    );
    assert!(terminal.sessions[0].requests[0].uncertain);
    h.engine.shutdown().await;
    assert_eq!(h.journal("answer").len(), 1);
}

#[tokio::test]
async fn invalid_answers_never_reach_the_native_peer() {
    let h = Harness::new("question-number");
    h.start().await;
    let pending = h.wait(|s| request_count(s, 1)).await;
    let valid = answers(&pending, 0);
    let mut wrong = valid.clone();
    wrong[0].option_ids = vec!["missing".into()];
    assert!(!h.answer("unknown-option", 0, wrong).accepted);
    let mut mixed = valid.clone();
    mixed[0].text = "other".into();
    assert!(!h.answer("option-and-other", 0, mixed).accepted);
    assert!(
        !h.answer("missing-answer", 0, vec![valid[0].clone()])
            .accepted
    );
    let mut duplicate = valid.clone();
    duplicate[1] = duplicate[0].clone();
    assert!(!h.answer("duplicate", 0, duplicate).accepted);
    h.stop();
    h.gate("interrupt-terminal");
    h.wait(ended).await;
    h.engine.shutdown().await;
    assert!(h.journal("answer").is_empty());
}

#[tokio::test]
async fn stop_after_submission_before_provider_closure_remains_uncertain() {
    let h = Harness::new("question-number");
    h.start().await;
    let pending = h.wait(|s| request_count(s, 1)).await;
    assert!(h.answer("answer", 0, answers(&pending, 0)).accepted);
    h.wait(|s| s.sessions[0].requests[0].response_submitted)
        .await;
    h.stop();
    h.gate("interrupt-terminal");
    let stopped = h.wait(ended).await;
    assert_eq!(stopped.sessions[0].turns[0].status, TurnStatus::Interrupted);
    assert_eq!(
        stopped.sessions[0].requests[0].status,
        RequestStatus::Cancelled
    );
    assert!(stopped.sessions[0].requests[0].uncertain);
    h.engine.shutdown().await;
    assert_eq!(h.journal("answer").len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn stop_revokes_a_queued_answer_before_any_native_write() {
    let h = Harness::new("question-number");
    h.start().await;
    let pending = h.wait(|s| request_count(s, 1)).await;
    assert!(h.answer("answer", 0, answers(&pending, 0)).accepted);
    h.stop();
    h.gate("interrupt-terminal");
    let stopped = h.wait(ended).await;
    assert_eq!(stopped.sessions[0].turns[0].status, TurnStatus::Interrupted);
    assert_eq!(
        stopped.sessions[0].requests[0].status,
        RequestStatus::Cancelled
    );
    assert!(!stopped.sessions[0].requests[0].response_submitted);
    h.engine.shutdown().await;
    assert!(h.journal("answer").is_empty());
}

#[tokio::test]
async fn native_preclosure_expires_without_failing_the_turn() {
    let h = Harness::new("question-preclose");
    h.start().await;
    let pending = h.wait(|s| request_count(s, 1)).await;
    h.gate("preclose");
    let closed = h
        .wait(|s| s.sessions[0].requests[0].status == RequestStatus::Expired)
        .await;
    assert!(!closed.sessions[0].requests[0].response_submitted);
    assert!(!closed.sessions[0].requests[0].uncertain);
    assert!(!h.answer("late", 0, answers(&pending, 0)).accepted);
    h.gate("continue");
    let terminal = h.wait(ended).await;
    assert_eq!(terminal.sessions[0].turns[0].status, TurnStatus::Completed);
    h.engine.shutdown().await;
    assert!(h.journal("answer").is_empty());
}

#[tokio::test]
async fn cleanup_or_wrong_identity_after_write_leaves_delivery_uncertain() {
    for (scenario, error) in [
        (
            "question-cleanup-exit",
            "Codex exited before the turn finished.",
        ),
        ("question-wrong-turn", "Codex event belongs to another Turn"),
    ] {
        let h = Harness::new(scenario);
        h.start().await;
        let pending = h.wait(|s| request_count(s, 1)).await;
        assert!(h.answer("answer", 0, answers(&pending, 0)).accepted);
        h.wait(|s| s.sessions[0].requests[0].response_submitted)
            .await;
        h.gate(if scenario == "question-cleanup-exit" {
            "resolution"
        } else {
            "wrong"
        });
        let terminal = h.wait(ended).await;
        assert_eq!(
            terminal.sessions[0].turns[0].status,
            TurnStatus::Failed,
            "{scenario}"
        );
        assert_eq!(
            terminal.sessions[0].turns[0].error.as_deref(),
            Some(error),
            "{scenario}"
        );
        let request = &terminal.sessions[0].requests[0];
        assert_eq!(request.status, RequestStatus::Expired, "{scenario}");
        assert!(request.uncertain, "{scenario}");
        h.engine.shutdown().await;
        assert_eq!(h.journal("answer").len(), 1, "{scenario}");
    }
}

/// GEN-68: Codex's own subagents. A `spawnAgent` with two receivers makes two children; each
/// child thread's Items are that child's activity, its approval is a Request of the parent
/// answered on its own id, and its ends come from its own Turn and `agentsStates`.
#[tokio::test]
async fn linked_subagent_threads_become_children_of_the_parent_turn() {
    use bytebite_code_contracts::{ItemKind, SubagentState};

    let h = Harness::new("subagents");
    h.start_in(true).await;
    let waiting = h.wait(|snapshot| request_count(snapshot, 1)).await;
    let session = &waiting.sessions[0];
    let child = |title: &str| {
        session
            .items
            .iter()
            .find(|item| {
                item.subagent
                    .as_ref()
                    .is_some_and(|child| child.title == title)
            })
            .unwrap()
            .clone()
    };
    let ping = child("Ping");
    assert_eq!(
        child("Pong Check").subagent.unwrap().progress.as_deref(),
        Some("B is reading.")
    );
    assert!(
        ping.subagent
            .as_ref()
            .unwrap()
            .progress
            .as_deref()
            .unwrap()
            .contains("read-fixture.sh")
    );
    assert_eq!(
        child("Pong Check").subagent.unwrap().brief.as_deref(),
        Some("Find where the reader stops.")
    );
    let request = &session.requests[0];
    assert_eq!(request.child_item_id.as_deref(), Some(ping.id.as_str()));
    assert_eq!(session.turns[0].status, TurnStatus::Working);
    // Codex's own `wait` holds the parent, whose work has ended; a child's Request is no work of it.
    let held = h
        .engine
        .read_session_control(&session.id)
        .unwrap()
        .summary
        .subagent_wait
        .expect("the parent only waits");
    assert_eq!(held.turn_id, session.turns[0].id);
    assert_eq!(held.resumed_at_ms, None);
    let receipt = h.engine.dispatch(Command::AnswerRequest {
        command_id: "allow-child".into(),
        session_id: session.id.clone(),
        request_id: request.id.clone(),
        option_id: request.options[0].id.clone(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    let terminal = h.wait(ended).await;
    let session = &terminal.sessions[0];
    assert_eq!(session.turns[0].status, TurnStatus::Completed);
    let children: Vec<_> = session
        .items
        .iter()
        .filter_map(|item| item.subagent.as_ref().map(|child| (item, child)))
        .collect();
    assert_eq!(children.len(), 2, "one child per receiver");
    let (_, ping_child) = children
        .iter()
        .find(|(item, _)| item.id == ping.id)
        .unwrap();
    assert_eq!(ping_child.state, SubagentState::Completed);
    assert_eq!(
        ping_child.result.as_deref(),
        Some("The reader stops at line 88."),
        "`wait` reports the result of a child whose own Turn already ended"
    );
    let (pong, pong_child) = children
        .iter()
        .find(|(item, _)| item.id != ping.id)
        .unwrap();
    assert_eq!(pong_child.state, SubagentState::Failed);
    assert_eq!(pong_child.failure.as_deref(), Some("Pong crashed."));
    // Settled details read their stored headers. A duplicate spawn cannot replace Ping's
    // resolved settings, and Pong's older activity frames leave its requested settings intact.
    let stored = h
        .engine
        .read_session_subagents(&session.id, bytebite_code_contracts::HistoryWindow::Latest)
        .unwrap();
    let settings: Vec<_> = stored
        .entries
        .iter()
        .filter_map(|item| item.subagent.as_ref())
        .map(|child| {
            (
                child.title.as_str(),
                child.model.as_deref(),
                child.effort.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        settings,
        [
            ("Ping", Some("gpt-6-sol"), Some("high")),
            ("Pong Check", Some("gpt-6-luna"), Some("medium")),
        ]
    );
    let replies = |owner: Option<&str>| {
        session
            .items
            .iter()
            .filter(|item| {
                item.kind == ItemKind::AssistantMessage && item.child_item_id.as_deref() == owner
            })
            .map(|item| item.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(replies(Some(&ping.id)), ["A is reading."]);
    assert_eq!(replies(Some(&pong.id)), ["B is reading."]);
    assert!(!replies(None).iter().any(|text| text.contains("reading")));
    assert!(
        !session
            .items
            .iter()
            .any(|item| item.text.starts_with("Codex activity")),
        "collaboration Items are no unsupported-activity notices"
    );
    assert!(
        session
            .items
            .iter()
            .any(|item| item.kind == ItemKind::Notice
                && item.child_item_id.as_deref() == Some(pong.id.as_str())),
        "the refused request is noted on its child"
    );
    h.engine.shutdown().await;
    assert_eq!(h.journal("answer").len(), 1);
    let refusals = h.journal("refusal");
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0]["id"], "child-unsupported");
}

/// Gemini round 2, 2.3: Stop refuses a child's open approval in the Turn's own loop, as the
/// end of the parent's Turn does, rather than dropping it unanswered. The shared host's own
/// decline at `turn/completed` carries another message, so only the Turn's refusal passes
/// (Gemini round 3, 6.1).
#[tokio::test]
async fn stop_refuses_a_childs_open_approval() {
    let h = Harness::new("subagents");
    h.gate("reopen-child");
    h.start_in(true).await;
    let waiting = h.wait(|snapshot| request_count(snapshot, 1)).await;
    assert!(waiting.sessions[0].requests[0].child_item_id.is_some());
    std::fs::write(h.dir.path().join("interrupt-terminal"), "").unwrap();
    h.stop();
    h.wait(ended).await;
    h.engine.shutdown().await;
    let refusals = h.journal("refusal");
    let refusal = refusals
        .iter()
        .find(|refusal| refusal["id"] == "child-approval")
        .unwrap_or_else(|| panic!("{refusals:?}"));
    assert_eq!(
        refusal["error"]["message"], "The parent Codex Turn ended",
        "Stop refuses it before the Turn ends: {refusals:?}"
    );
    // Stop reaches the running child's own Turn, which it followed from `turn/started`.
    let interrupts = h.journal("interrupt");
    assert_eq!(
        interrupts
            .iter()
            .filter(|entry| entry["threadId"] == "child-b")
            .map(|entry| entry["turnId"].as_str())
            .collect::<Vec<_>>(),
        [Some("follow-up")],
        "late traffic from the first child Turn must not redirect Stop"
    );
    assert!(
        interrupts
            .iter()
            .any(|entry| entry["threadId"] == "grandchild" && entry["turnId"] == "nested-work"),
        "an old collaboration report cannot settle new nested work: {interrupts:?}"
    );
    assert!(waiting.sessions[0].items.iter().any(|item| {
        item.subagent
            .as_ref()
            .is_some_and(|child| child.progress.as_deref() == Some("Checking the follow-up."))
    }));
    assert!(
        interrupts
            .iter()
            .any(|interrupt| interrupt["threadId"] == "child-a"),
        "{interrupts:?}"
    );
}

#[tokio::test]
async fn async_questions_answer_the_live_turn_once_and_do_not_duplicate_the_message() {
    for refusal in [false, true] {
        let h = Harness::new("question-async");
        if refusal {
            h.gate("steer-refuse");
        }
        h.start().await;
        let pending = h.wait(|s| request_count(s, 1) || ended(s)).await;
        let questions = &pending.sessions[0].requests[0]
            .question
            .as_ref()
            .unwrap()
            .questions;
        assert_eq!(questions.len(), 2);
        assert_eq!(questions[0].options[1].label, "Blue");
        assert!(questions[1].allow_free_text && questions[1].options.is_empty());
        let answers = vec![
            QuestionAnswer {
                question_id: questions[0].id.clone(),
                option_ids: vec![questions[0].options[1].id.clone()],
                text: String::new(),
            },
            QuestionAnswer {
                question_id: questions[1].id.clone(),
                option_ids: vec![],
                text: "custom shape".into(),
            },
        ];
        let receipt = h.answer("answer", 0, answers.clone());
        assert!(receipt.accepted);
        assert_eq!(receipt, h.answer("answer", 0, answers));
        let settled = h
            .wait(|s| s.sessions[0].requests[0].status != RequestStatus::Pending)
            .await;
        let r = &settled.sessions[0].requests[0];
        assert!(r.response_submitted);
        assert_eq!(
            r.status,
            if refusal {
                RequestStatus::Expired
            } else {
                RequestStatus::Resolved
            }
        );
        let sent = h.journal("async-answer");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["expectedTurnId"], "native-turn");
        assert_eq!(
            sent[0]["input"][0]["text"],
            "Which color?\nBlue\n\nWhich shape?\ncustom shape"
        );
        h.gate("continue");
        let terminal = h.wait(ended).await;
        let session = &terminal.sessions[0];
        assert_eq!(session.turns[0].status, TurnStatus::Completed);
        assert_eq!(session.requests.len(), 1);
        assert!(
            !session
                .items
                .iter()
                .any(|i| i.text.contains("Duplicate markdown"))
        );
    }
}

#[tokio::test]
async fn async_oversized_answer_explains_expiry_without_sending_or_ending_the_turn() {
    let h = Harness::new("question-async");
    h.start().await;
    let snapshot = h.wait(|s| request_count(s, 1)).await;
    let questions = &snapshot.sessions[0].requests[0]
        .question
        .as_ref()
        .unwrap()
        .questions;
    let answers = questions
        .iter()
        .map(|q| QuestionAnswer {
            question_id: q.id.clone(),
            option_ids: vec![],
            text: "x".repeat(bytebite_code_runtime::FRAME_LIMIT / 2),
        })
        .collect();
    assert!(h.answer("answer", 0, answers).accepted);
    let expired = h
        .wait(|s| s.sessions[0].requests[0].status == RequestStatus::Expired)
        .await;
    let session = &expired.sessions[0];
    assert!(!session.requests[0].response_submitted);
    assert_eq!(session.turns[0].status, TurnStatus::Working);
    assert!(
        session
            .items
            .iter()
            .any(|i| i.text.contains("not sent") && i.text.contains("8 MiB"))
    );
    h.gate("continue");
    assert_eq!(
        h.wait(ended).await.sessions[0].turns[0].status,
        TurnStatus::Completed
    );
    assert!(h.journal("async-answer").is_empty());
}

#[tokio::test]
async fn auto_routes_a_supported_child_mcp_approval_to_the_user() {
    let h = Harness::new("subagents");
    h.gate("child-mcp");
    h.start_in(true).await;
    let waiting = h
        .wait(|snapshot| request_count(snapshot, 1) || ended(snapshot))
        .await;
    let session = &waiting.sessions[0];
    let request = session.requests.first().expect("child MCP approval");
    assert!(request.child_item_id.is_some());
    assert!(h.journal("answer").is_empty());
    assert!(
        h.engine
            .dispatch(Command::AnswerRequest {
                command_id: "user-approval".into(),
                session_id: session.id.clone(),
                request_id: request.id.clone(),
                option_id: request
                    .options
                    .iter()
                    .find(|o| o.label == "Allow once")
                    .unwrap()
                    .id
                    .clone(),
            })
            .accepted
    );
    h.wait(ended).await;
    h.engine.shutdown().await;
    assert_eq!(h.journal("answer")[0]["action"], "accept");
}

#[tokio::test]
async fn ask_child_cannot_escalate_or_leave_an_approval_card() {
    let h = Harness::new("subagents");
    h.start().await;
    let settled = h.wait(ended).await;
    assert!(settled.sessions[0].requests.is_empty());
    assert!(
        h.journal("answer")
            .iter()
            .any(|entry| entry["decision"] == "decline")
    );
    h.engine.shutdown().await;
}
