use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, RequestStatus, TurnStatus};
use bytebite_code_engine::{Engine, HistorySnapshot as Snapshot};
use bytebite_code_provider_test_support::{
    liveness::{kill_process, process_alive, process_state},
    staged_provider::{StagedProvider, scripted_peer, staged_executable},
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use tokio::time::timeout;

struct Harness {
    engine: Engine,
    dir: TempDir,
}
impl Harness {
    fn new(scenario: &str) -> Self {
        Self::with_instances(scenario, false)
    }

    fn with_instances(scenario: &str, separate_instance: bool) -> Self {
        let dir = TempDir::new().unwrap();
        let binary = scripted_peer("bytebite-code-scripted-codex");
        let executable = StagedProvider::new(binary)
            .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", dir.path())
            .stage(dir.path(), "codex");
        let provider = Arc::new(CodexProvider::new(executable));
        let mut providers =
            bytebite_code_engine::ProviderRegistry::new("default", provider.clone()).unwrap();
        if separate_instance {
            providers.register("separate", provider).unwrap();
        }
        let engine =
            Engine::open_with_registry(dir.path().into(), providers, dir.path().join("store"));
        Self { engine, dir }
    }
    async fn wait(&self, predicate: impl Fn(&Snapshot) -> bool) -> Snapshot {
        self.wait_with_timeout(Duration::from_secs(5), predicate)
            .await
    }

    async fn wait_with_timeout(
        &self,
        limit: Duration,
        predicate: impl Fn(&Snapshot) -> bool,
    ) -> Snapshot {
        let mut subscription = self.engine.subscribe();
        let initial = self.engine.snapshot();
        if predicate(&initial) {
            return initial;
        }
        timeout(limit, async {
            loop {
                subscription.events.recv().await.unwrap();
                let s = self.engine.snapshot();
                if predicate(&s) {
                    return s;
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("deadline: {:?}", self.engine.snapshot()))
    }
    async fn start(&self) {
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
        self.wait(|s| s.draft.as_ref().is_some_and(|x| x.selection.is_some()))
            .await;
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
        request: &str,
        option: &str,
    ) -> bytebite_code_contracts::CommandReceipt {
        self.engine.dispatch(Command::AnswerRequest {
            command_id: command.into(),
            session_id: self.engine.snapshot().sessions[0].id.clone(),
            request_id: request.into(),
            option_id: option.into(),
        })
    }
    fn stop(&self) {
        let s = self.engine.snapshot();
        assert!(
            self.engine
                .dispatch(Command::Interrupt {
                    command_id: "stop".into(),
                    session_id: s.sessions[0].id.clone(),
                    turn_id: s.sessions[0].turns[0].id.clone()
                })
                .accepted
        );
    }
    fn answers(&self) -> Vec<serde_json::Value> {
        journal(self.dir.path(), "answer")
    }
}

fn journal(dir: &std::path::Path, stage: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(dir.join("peer.jsonl"))
        .unwrap_or_default()
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|event| event["stage"] == stage)
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_before_codex_confirms_settings_writes_no_provider_prompt() {
    let h = Harness::new("ordinary");
    h.gate("hold-before-settings-ack");
    h.gate("interrupt-terminal");
    h.start().await;
    timeout(Duration::from_secs(5), async {
        while !journal(h.dir.path(), "received")
            .iter()
            .any(|event| event["value"]["method"] == "thread/settings/update")
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    h.stop();
    std::fs::remove_file(h.dir.path().join("hold-before-settings-ack")).unwrap();
    let settled = h.wait(|s| !s.sessions[0].turns[0].status.is_active()).await;
    let prompts = journal(h.dir.path(), "turn-started").len();
    h.engine.shutdown().await;
    assert_eq!(prompts, 0, "provider prompts written after Stop");
    assert_eq!(settled.sessions[0].turns[0].status, TurnStatus::Interrupted);
}

#[tokio::test]
async fn mcp_connector_approval_reaches_codex_and_the_turn_finishes() {
    for (label, response) in [
        (
            "Allow once",
            serde_json::json!({"action":"accept","content":{"approval":"once"}}),
        ),
        (
            "Allow for this session",
            serde_json::json!({"action":"accept","content":{"approval":"always_allow_this_session"},"_meta":{"persist":"session"}}),
        ),
        ("Decline", serde_json::json!({"action":"decline"})),
        ("Cancel", serde_json::json!({"action":"cancel"})),
    ] {
        let h = Harness::new("mcp-approval-string");
        h.start().await;
        let pending = h
            .wait(|s| {
                s.sessions.first().is_some_and(|session| {
                    !session.requests.is_empty() || session.turns[0].status == TurnStatus::Failed
                })
            })
            .await;
        let session = &pending.sessions[0];
        assert_eq!(
            session.turns[0].status,
            TurnStatus::Working,
            "{:?}",
            session.turns[0].error
        );
        let request = &session.requests[0];
        assert_eq!(request.status, RequestStatus::Pending);
        assert_eq!(request.subject, "Calendar");
        assert_eq!(request.reason, "Allow Codex to use Calendar?");
        assert!(
            !request
                .options
                .iter()
                .any(|o| o.label.contains("Always allow Calendar"))
        );
        assert!(h.answers().is_empty());
        let choice = request.options.iter().find(|o| o.label == label).unwrap();
        assert!(h.answer("mcp-answer", &request.id, &choice.id).accepted);
        h.gate("resolution");
        let completed = h
            .wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
            .await;
        assert_eq!(
            completed.sessions[0].requests[0].status,
            RequestStatus::Resolved
        );
        assert_eq!(h.answers()[0]["value"], response);
        assert_eq!(h.answers().len(), 1);
        h.engine.shutdown().await;
    }
}

#[tokio::test]
async fn mcp_allow_once_overrides_persistent_defaults() {
    let h = Harness::new("mcp-approval-persistence");
    h.start().await;
    let pending = h
        .wait(|s| {
            s.sessions
                .first()
                .is_some_and(|session| !session.requests.is_empty())
        })
        .await;
    let request = &pending.sessions[0].requests[0];
    assert_eq!(
        request
            .options
            .iter()
            .map(|option| option.label.as_str())
            .collect::<Vec<_>>(),
        ["Allow once", "Decline", "Cancel"]
    );
    assert!(
        h.answer("mcp-once", &request.id, &request.options[0].id)
            .accepted
    );
    h.gate("resolution");
    h.wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
        .await;
    let answers = h.answers();
    assert_eq!(answers.len(), 1);
    assert_eq!(
        answers[0]["value"],
        serde_json::json!({"action":"accept","content":{"persist":"once","remember":false,"rememberChoice":false,"persistApproval":false}})
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn unsupported_mcp_requests_are_declined_and_the_turn_finishes() {
    for (scenario, reason) in [
        ("mcp-approval-input", Some("requires form input")),
        ("mcp-approval-url", Some("needs a URL")),
        ("mcp-approval-unnamed", Some("has no server name")),
        ("mcp-approval-no-turn", None),
        ("mcp-approval-wrong-turn", None),
        ("mcp-approval-wrong-thread", None),
    ] {
        let h = Harness::new(scenario);
        h.start().await;
        let terminal = h.wait(settled).await;
        let session = &terminal.sessions[0];
        assert_eq!(session.turns[0].status, TurnStatus::Completed, "{scenario}");
        assert!(session.requests.is_empty(), "{scenario}");
        let notice = session
            .items
            .iter()
            .find(|item| item.kind == bytebite_code_contracts::ItemKind::Notice);
        if let Some(reason) = reason {
            let notice = notice.expect("a visible decline receipt for the matching Turn");
            assert!(notice.completed);
            assert!(notice.text.starts_with("Codex declined an MCP request."));
            assert!(notice.text.contains(reason), "{scenario}: {}", notice.text);
        } else {
            assert!(
                notice.is_none(),
                "{scenario}: unrelated Request reached this Turn"
            );
        }
        assert_eq!(h.answers().len(), 1);
        assert_eq!(
            h.answers()[0]["value"],
            serde_json::json!({"action":"decline"})
        );
        h.engine.shutdown().await;
    }
}

fn settled(snapshot: &Snapshot) -> bool {
    snapshot.sessions.first().is_some_and(|session| {
        matches!(
            session.turns[0].status,
            TurnStatus::Completed | TurnStatus::Failed | TurnStatus::Interrupted
        )
    })
}

#[tokio::test]
async fn stopping_with_an_mcp_approval_declines_a_late_request_and_interrupts() {
    let h = Harness::new("mcp-approval-stop");
    h.start().await;
    h.wait(|s| !s.sessions[0].requests.is_empty()).await;
    h.stop();
    h.gate("interrupt-terminal");
    let terminal = h.wait(settled).await;
    let session = &terminal.sessions[0];
    assert_eq!(session.turns[0].status, TurnStatus::Interrupted);
    assert_eq!(session.requests.len(), 1);
    assert_eq!(session.requests[0].status, RequestStatus::Cancelled);
    assert!(!session.requests[0].response_submitted);
    let answers = h.answers();
    assert_eq!(answers.len(), 1);
    assert_eq!(
        answers[0]["value"],
        serde_json::json!({"id":"late-mcp","result":{"action":"decline"}})
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn exiting_with_an_mcp_approval_expires_the_unanswered_request() {
    let h = Harness::new("mcp-approval-exit");
    h.start().await;
    let pending = h.wait(|s| !s.sessions[0].requests.is_empty()).await;
    let request = &pending.sessions[0].requests[0];
    h.gate("exit-mcp-approval");
    let terminal = h.wait(settled).await;
    let session = &terminal.sessions[0];
    assert_eq!(session.turns[0].status, TurnStatus::Failed);
    assert_eq!(session.requests[0].status, RequestStatus::Expired);
    assert!(
        !h.answer("late", &request.id, &request.options[0].id)
            .accepted
    );
    assert!(h.answers().is_empty());
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "current_thread")]
async fn shutdown_releases_a_silent_passive_setup_before_returning_to_the_host() {
    let h = Harness::new("setup-hold");
    assert!(
        h.engine
            .dispatch(Command::Configure {
                project_id: None,
                command_id: "setup".into(),
                workspace: h.dir.path().to_string_lossy().into(),
                model: None,
                effort: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    let pid = timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(log) = std::fs::read_to_string(h.dir.path().join("peer.jsonl"))
                && let Some(pid) = log
                    .lines()
                    .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                    .find(|v| v["stage"] == "setup-held")
                    .and_then(|v| v["pid"].as_u64())
            {
                break pid;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    h.engine.shutdown().await;
    // A host may exit immediately now. Do not yield to the runtime to finish
    // an abort that shutdown should already have awaited.
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if !process_alive(pid as u32) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "setup runtime is still alive after shutdown returned: {:?}",
            process_state(pid as u32)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[tokio::test]
async fn native_ids_competing_answers_and_resolution_racing_stop_stay_separate() {
    let h = Harness::new("correlation");
    h.start().await;
    let s = h
        .wait(|s| s.sessions.first().is_some_and(|s| s.requests.len() == 2))
        .await;
    let first = &s.sessions[0].requests[0];
    let second = &s.sessions[0].requests[1];
    assert_ne!(first.id, second.id);
    assert_eq!(first.title, "Run this command?");
    assert!(
        first
            .scope
            .contains("Network access: example.invalid (https)")
    );
    assert!(first.scope.contains("Write access: "));
    assert!(first.scope.contains("first.txt"));
    assert!(first.details.is_empty());
    let amendment = first
        .options
        .iter()
        .find(|o| o.label == "Allow matching commands")
        .unwrap();
    assert_eq!(
        amendment.detail,
        "Allow future commands that start with \"fixture-command\" \"--safe\"."
    );
    let receipt = h.answer("answer-first", &first.id, &amendment.id);
    assert!(receipt.accepted);
    assert_eq!(h.answer("answer-first", &first.id, &amendment.id), receipt);
    assert!(
        !h.answer("competing-first", &first.id, &first.options[0].id)
            .accepted
    );
    assert!(!h.answer("wrong-request", "missing", &amendment.id).accepted);
    h.wait(|s| s.sessions[0].requests[0].response_submitted)
        .await;
    h.gate("resolve-first");
    let s = h
        .wait(|s| s.sessions[0].requests[0].status == RequestStatus::Resolved)
        .await;
    assert_eq!(s.sessions[0].requests[1].status, RequestStatus::Pending);
    assert_eq!(
        std::fs::read_to_string(h.dir.path().join("first.txt")).unwrap(),
        "approved"
    );
    let deny = second
        .options
        .iter()
        .find(|o| o.label == "Decline")
        .unwrap();
    assert!(h.answer("deny-second", &second.id, &deny.id).accepted);
    h.wait(|s| s.sessions[0].requests[1].response_submitted)
        .await;
    h.stop();
    h.gate("interrupt-terminal");
    let terminal = h
        .wait(|s| s.sessions[0].turns[0].status == TurnStatus::Interrupted)
        .await;
    h.engine.shutdown().await;
    assert_eq!(
        terminal.sessions[0].requests[0].status,
        RequestStatus::Resolved
    );
    assert_eq!(
        terminal.sessions[0].requests[1].status,
        RequestStatus::Cancelled
    );
    assert!(!h.answer("stale", &second.id, &deny.id).accepted);
    let answers = h.answers();
    assert_eq!(answers.len(), 2);
    assert!(answers[0]["value"]["id"].is_number());
    assert!(answers[1]["value"]["id"].is_string());
    assert_eq!(
        answers[1]["value"]["result"],
        serde_json::json!({"permissions":{},"scope":"turn"})
    );
    assert!(!h.dir.path().join("second.txt").exists());
}

#[tokio::test(flavor = "current_thread")]
async fn accepted_but_unsent_answer_is_revoked_by_stop() {
    let h = Harness::new("correlation");
    h.start().await;
    let s = h
        .wait(|s| s.sessions.first().is_some_and(|s| s.requests.len() == 2))
        .await;
    let request = &s.sessions[0].requests[0];
    // No await between acceptance and Stop: the adapter has not consumed the answer.
    assert!(
        h.answer("selected", &request.id, &request.options[0].id)
            .accepted
    );
    h.stop();
    h.gate("interrupt-terminal");
    let terminal = h
        .wait(|s| s.sessions[0].turns[0].status == TurnStatus::Interrupted)
        .await;
    h.engine.shutdown().await;
    assert!(h.answers().is_empty());
    assert_eq!(
        terminal.sessions[0].requests[0].status,
        RequestStatus::Cancelled
    );
    assert!(!terminal.sessions[0].requests[0].response_submitted);
}

#[tokio::test(flavor = "current_thread")]
async fn closed_input_completion_is_drained_before_a_racing_stop_fails() {
    let h = Harness::new("closed-input");
    h.start().await;
    let partial = h
        .wait(|s| {
            s.sessions.first().is_some_and(|s| {
                s.items
                    .iter()
                    .any(|i| i.provider_reference.as_deref() == Some("work"))
            })
        })
        .await;
    h.gate("continue");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let log = std::fs::read_to_string(h.dir.path().join("peer.jsonl")).unwrap();
        let entries = log
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .collect::<Vec<_>>();
        if let Some(pid) = entries
            .iter()
            .find(|v| v["stage"] == "turn-started")
            .and_then(|v| v["pid"].as_u64())
            && !process_alive(pid as u32)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "peer has not exited with pending final output"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(h.engine.snapshot(), partial);
    h.stop();
    let final_state = h
        .wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
        .await;
    h.engine.shutdown().await;
    assert!(
        final_state.sessions[0]
            .items
            .iter()
            .any(|i| i.text == "Codex peer finished.")
    );
}

#[derive(Clone)]
struct CloseBeforeIngest {
    inner: CodexProvider,
    engine: Arc<std::sync::Mutex<Option<Engine>>>,
    accepted: Arc<std::sync::atomic::AtomicBool>,
}
#[async_trait::async_trait]
impl bytebite_code_provider::Provider for CloseBeforeIngest {
    fn for_turn(&self) -> Arc<dyn bytebite_code_provider::Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        self.inner.descriptor()
    }
    async fn inspect(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn bytebite_code_provider::RuntimeRegistry>>,
    ) -> Result<bytebite_code_contracts::ProviderAvailability, String> {
        self.inner.inspect(workspace, registry).await
    }
    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        self.inner.reap_runtime(token)
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, controls, events| async move {
                    use bytebite_code_provider::protocol::ProviderEvent;
                    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                    let work = request.run(&self.inner, controls, tx);
                    tokio::pin!(work);
                    loop {
                        tokio::select! {biased;
                            event=rx.recv()=>match event {
                                Some(event)=>{
                                    if matches!(event,ProviderEvent::RequestResolved{..}) {
                                        // The real adapter has retired its native response path; its
                                        // closure event has not reached the engine's ingest loop yet.
                                        let engine=self.engine.lock().unwrap().as_ref().unwrap().clone();let snapshot=engine.snapshot();let session=&snapshot.sessions[0];let request=&session.requests[0];
                                        let receipt=engine.dispatch(Command::AnswerRequest {command_id:"racing-selection".into(),session_id:session.id.clone(),request_id:request.id.clone(),option_id:request.options[0].id.clone()});
                                        self.accepted.store(receipt.accepted,std::sync::atomic::Ordering::SeqCst);
                                    }
                                    let _=events.send(event);
                                },
                                None=>return work.await,
                            },
                            result=&mut work=>{while let Ok(event)=rx.try_recv(){let _=events.send(event);}return result;}
                        }
                    }
                },
            ),
        )
    }
}

#[tokio::test(flavor = "current_thread")]
async fn provider_closure_expires_a_racing_unsent_selection() {
    let mut h = Harness::new("resolve-without-answer");
    let holder = Arc::new(std::sync::Mutex::new(None));
    let accepted = Arc::new(std::sync::atomic::AtomicBool::new(false));
    h.engine = Engine::new(
        h.dir.path().into(),
        Arc::new(CloseBeforeIngest {
            inner: CodexProvider::new(staged_executable(h.dir.path(), "codex")),
            engine: holder.clone(),
            accepted: accepted.clone(),
        }),
    );
    *holder.lock().unwrap() = Some(h.engine.clone());
    h.start().await;
    h.wait(|s| !s.sessions[0].requests.is_empty()).await;
    h.gate("resolve-without-answer");
    let snapshot = h
        .wait(|s| s.sessions[0].requests[0].status != RequestStatus::Pending)
        .await;
    h.gate("continue");
    h.wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
        .await;
    h.engine.shutdown().await;
    holder.lock().unwrap().take();
    let request = &snapshot.sessions[0].requests[0];
    println!(
        "{}",
        serde_json::json!({"selectionAccepted":accepted.load(std::sync::atomic::Ordering::SeqCst),"request":request,"nativeReplies":h.answers().len()})
    );
    assert!(accepted.load(std::sync::atomic::Ordering::SeqCst));
    assert!(request.selected_option.is_some());
    assert!(!request.response_submitted);
    assert!(!request.uncertain);
    assert!(h.answers().is_empty());
    assert_eq!(request.status, RequestStatus::Expired);
    assert!(
        !h.answer("late", &request.id, &request.options[0].id)
            .accepted
    );
}

#[tokio::test]
async fn sqlite_answer_failure_preserves_pending_selection_and_never_sends_response() {
    let h = Harness::new("approval-command");
    h.start().await;
    let pending = h.wait(|s| !s.sessions[0].requests.is_empty()).await;
    let request = &pending.sessions[0].requests[0];
    let db = rusqlite::Connection::open(h.dir.path().join("store/history.sqlite3")).unwrap();
    let rows = || {
        [
            "sessions",
            "paging_positions",
            "paging_turns",
            "paging_items",
            "requests",
            "paging_requests",
            "paging_files",
            "paging_questions",
            "paging_selections",
            "paging_texts",
            "paging_text_tombstones",
            "paging_text_parts",
            "receipts",
        ]
        .map(|table| {
            let mut query = db
                .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
                .unwrap();
            let columns = query.column_count();
            query
                .query_map([], |r| {
                    Ok((0..columns)
                        .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                        .collect::<Vec<_>>())
                })
                .unwrap()
                .map(Result::unwrap)
                .collect::<Vec<_>>()
        })
    };
    let before = rows();
    db.execute_batch("CREATE TRIGGER reject_effect BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT, 'injected answer transaction failure'); END;").unwrap();
    let receipt = h.answer("failed-answer", &request.id, &request.options[0].id);
    assert!(!receipt.accepted);
    assert_eq!(
        rows(),
        before,
        "entity rows and receipt must roll back together"
    );
    assert_eq!(h.engine.snapshot().sessions, pending.sessions);
    h.engine.shutdown().await;
    let journal = std::fs::read_to_string(h.dir.path().join("peer.jsonl")).unwrap();
    assert!(
        !journal
            .lines()
            .any(|line| line.contains("\"stage\":\"answer\""))
    );
    db.execute_batch("DROP TRIGGER reject_effect").unwrap();
    drop(db);
    let Harness { engine, dir } = h;
    drop(engine);
    let restored = Engine::open(
        dir.path().join("missing-workspace"),
        Arc::new(CodexProvider::new(dir.path().join("missing-codex"))),
        dir.path().join("store"),
    );
    let snapshot = restored.snapshot();
    assert_eq!(
        snapshot.storage.as_ref().and_then(|s| s.error.as_deref()),
        None,
        "reopened store must be owned and readable"
    );
    assert_eq!(
        snapshot.sessions[0].requests[0].status,
        RequestStatus::Expired
    );
    assert!(!snapshot.sessions[0].requests[0].uncertain);
    assert!(
        !restored
            .dispatch(Command::AnswerRequest {
                command_id: "stale-answer".into(),
                session_id: snapshot.sessions[0].id.clone(),
                request_id: request.id.clone(),
                option_id: request.options[0].id.clone()
            })
            .accepted
    );
    assert!(
        restored
            .dispatch(Command::StartSession {
                command_id: "submit".into(),
                text: "duplicate after restart".into(),
                expected_draft_revision: None,
            })
            .accepted
    );
    assert_eq!(
        journal
            .lines()
            .filter(|line| line.contains("\"stage\":\"turn-started\""))
            .count(),
        1
    );
    restored.shutdown().await;
}

#[tokio::test(flavor = "current_thread")]
async fn accepted_unsubmitted_answer_is_durable_uncertain_and_never_replayed() {
    let h = Harness::new("approval-command");
    h.start().await;
    let pending = h.wait(|s| !s.sessions[0].requests.is_empty()).await;
    let request = &pending.sessions[0].requests[0];
    // dispatch and the SQLite read are synchronous on this single executor
    // thread. The real provider cannot consume Answer before this checkpoint.
    let receipt = h.answer("selected-before-write", &request.id, &request.options[0].id);
    assert!(receipt.accepted);
    let db = rusqlite::Connection::open(h.dir.path().join("store/history.sqlite3")).unwrap();
    let payload: String = db
        .query_row("SELECT payload FROM requests", [], |r| r.get(0))
        .unwrap();
    let saved: serde_json::Value = serde_json::from_str(&payload).unwrap();
    let saved_request = &saved;
    assert_eq!(saved_request["selectedOption"], request.options[0].id);
    assert_eq!(saved_request["responseSubmitted"], false);
    let count: u32 = db
        .query_row(
            "SELECT count(*) FROM receipts WHERE command_id='selected-before-write'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        count, 1,
        "selection and accepted receipt committed before any provider write"
    );
    drop(db);
    h.engine.shutdown().await;
    let journal = std::fs::read_to_string(h.dir.path().join("peer.jsonl")).unwrap();
    assert!(
        !journal
            .lines()
            .any(|line| line.contains("\"stage\":\"answer\""))
    );
    let Harness { engine, dir } = h;
    drop(engine);
    let restored = Engine::open(
        dir.path().join("missing-workspace"),
        Arc::new(CodexProvider::new(dir.path().join("missing-codex"))),
        dir.path().join("store"),
    );
    let saved = restored.snapshot();
    assert_eq!(
        saved.storage.as_ref().and_then(|s| s.error.as_deref()),
        None,
        "reopened store must be owned and readable"
    );
    let recovered = &saved.sessions[0].requests[0];
    assert_eq!(recovered.status, RequestStatus::Expired);
    assert!(recovered.uncertain);
    assert!(!recovered.response_submitted);
    assert_eq!(
        recovered.selected_option.as_deref(),
        Some(request.options[0].id.as_str())
    );
    assert_eq!(
        restored.dispatch(Command::AnswerRequest {
            command_id: "selected-before-write".into(),
            session_id: saved.sessions[0].id.clone(),
            request_id: request.id.clone(),
            option_id: request.options[0].id.clone()
        }),
        receipt
    );
    restored.shutdown().await;
    assert_eq!(
        std::fs::read_to_string(dir.path().join("peer.jsonl")).unwrap(),
        journal
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn background_task_stops_and_output_are_scoped_across_sessions_sharing_a_folder() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let h = Harness::new("multiplexed-background");
    h.start().await;
    let first = h.engine.snapshot().sessions[0].id.clone();
    let other = h.engine.dispatch(Command::StartSession {
        command_id: "second-session".into(),
        text: "independent work".into(),
        expected_draft_revision: None,
    });
    assert!(other.accepted, "{other:?}");
    let second = other.session_id.unwrap();
    let roster = |session: &str| h.engine.read_background_tasks(session).unwrap().tasks;
    h.wait(|_| roster(&first).len() == 2 && roster(&second).len() == 2)
        .await;
    let starts = journal(h.dir.path(), "turn-started");
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0]["pid"], starts[1]["pid"]);
    assert_eq!(starts[0]["value"]["cwd"], starts[1]["value"]["cwd"]);
    assert_ne!(
        starts[0]["value"]["threadId"],
        starts[1]["value"]["threadId"]
    );
    let first_turn = h.engine.detail(&first).unwrap().session.turns[0].id.clone();
    h.wait(|_| {
        roster(&first)
            .iter()
            .all(|task| task.turn_id.as_deref() == Some(&first_turn) && task.item_id.is_some())
    })
    .await;
    let a = roster(&first)
        .into_iter()
        .find(|task| task.label.ends_with("job-1"))
        .unwrap();
    let b = roster(&second)
        .into_iter()
        .find(|task| task.label.ends_with("job-1"))
        .unwrap();
    assert_ne!(a.id, b.id);
    assert!(
        h.engine
            .read_background_task_output(&second, &a.id)
            .is_err()
    );
    assert!(
        !h.engine
            .dispatch(Command::StopBackgroundTask {
                command_id: "foreign-stop".into(),
                session_id: second.clone(),
                task_id: a.id.clone(),
            })
            .accepted
    );

    assert!(
        h.engine
            .dispatch(Command::Interrupt {
                command_id: "turn-stop".into(),
                session_id: first.clone(),
                turn_id: first_turn,
            })
            .accepted
    );
    h.wait(|_| h.engine.detail(&first).unwrap().session.turns[0].status == TurnStatus::Interrupted)
        .await;
    assert!(
        roster(&first)
            .iter()
            .all(|task| task.state == BackgroundTaskState::Running)
    );
    assert!(
        h.engine.detail(&second).unwrap().session.turns[0]
            .status
            .is_active()
    );
    assert!(
        h.engine
            .dispatch(Command::StopBackgroundTask {
                command_id: "one-task-stop".into(),
                session_id: first.clone(),
                task_id: a.id.clone(),
            })
            .accepted
    );
    h.wait(|_| {
        roster(&first).iter().any(|task| {
            task.id == a.id
                && matches!(
                    task.state,
                    BackgroundTaskState::Ended {
                        reason: BackgroundTaskEnd::Stopped,
                        ..
                    }
                )
        }) && h
            .engine
            .read_background_task_output(&first, &a.id)
            .unwrap()
            .tail
            .ends_with(" finished in Codex")
    })
    .await;
    assert_eq!(
        roster(&first)
            .iter()
            .filter(|task| task.state.is_live())
            .count(),
        1
    );
    assert!(
        roster(&second)
            .iter()
            .all(|task| task.state == BackgroundTaskState::Running)
    );
    let output = h.engine.read_background_task_output(&first, &a.id).unwrap();
    assert!(
        h.engine
            .read_session_control(&first)
            .unwrap()
            .summary
            .queue
            .entries
            .is_empty()
    );
    assert!(output.tail.len() <= 256 * 1024);
    assert_eq!(
        output.dropped_bytes.parse::<usize>().unwrap() + output.tail.len(),
        280_000 + " finished in Codex".len()
    );

    let second_thread = h
        .engine
        .detail(&second)
        .unwrap()
        .session
        .provider_conversation_reference
        .unwrap();
    h.gate(&format!("complete-{second_thread}"));
    h.wait(|_| h.engine.detail(&second).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    h.gate(&format!("finish-task-{second_thread}"));
    h.wait(|_| {
        h.engine
            .detail(&second)
            .unwrap()
            .session
            .turns
            .get(1)
            .is_some_and(|turn| {
                turn.origin == bytebite_code_contracts::TurnOrigin::Provider
                    && turn.status == TurnStatus::Completed
            })
    })
    .await;
    assert_eq!(h.engine.detail(&first).unwrap().session.turns.len(), 1);
    assert!(
        h.engine
            .dispatch(Command::SendMessage {
                command_id: "after-early-terminal".into(),
                session_id: second.clone(),
                text: "another prompt after the task continuation".into(),
            })
            .accepted
    );
    h.wait(|_| {
        h.engine
            .detail(&second)
            .unwrap()
            .session
            .turns
            .get(2)
            .is_some_and(|turn| turn.status == TurnStatus::Completed)
    })
    .await;

    let process = starts[0]["pid"].as_u64().unwrap() as u32;
    let first_thread = h
        .engine
        .detail(&first)
        .unwrap()
        .session
        .provider_conversation_reference
        .unwrap();
    h.gate(&format!("hold-stop-{first_thread}"));
    assert!(
        h.engine
            .dispatch(Command::StopAllBackgroundTasks {
                command_id: "stop-all-first".into(),
                session_id: first.clone(),
            })
            .accepted
    );
    h.wait_with_timeout(Duration::from_secs(8), |_| {
        roster(&first).iter().all(|task| {
            matches!(
                task.state,
                BackgroundTaskState::Ended {
                    reason: BackgroundTaskEnd::Stopped,
                    ..
                }
            )
        })
    })
    .await;
    assert!(journal(h.dir.path(), "received").iter().any(|event| {
        event["value"]["method"] == "thread/backgroundTerminals/clean"
            && event["value"]["params"]["threadId"] == first_thread
    }));
    let deletion = h
        .engine
        .dispatch_delete("delete-first".into(), first.clone(), false)
        .await;
    assert!(deletion.accepted, "{deletion:?}");
    assert!(process_alive(process));
    assert!(roster(&second).iter().any(|task| task.state.is_live()));

    h.engine.shutdown().await;
    assert!(!process_alive(process));
    assert!(roster(&second).iter().all(|task| matches!(
        task.state,
        BackgroundTaskState::Ended {
            reason: BackgroundTaskEnd::Closed | BackgroundTaskEnd::Exited,
            ..
        }
    )));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_terminal_cleanup_marks_tasks_lost_and_keeps_the_codex_sibling_alive() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let h = Harness::new("multiplexed-background");
    h.start().await;
    let first = h.engine.snapshot().sessions[0].id.clone();
    let other = h.engine.dispatch(Command::StartSession {
        command_id: "sibling-session".into(),
        text: "independent work".into(),
        expected_draft_revision: None,
    });
    assert!(other.accepted, "{other:?}");
    let sibling = other.session_id.unwrap();
    let roster = |session: &str| h.engine.read_background_tasks(session).unwrap().tasks;
    h.wait(|_| roster(&first).len() == 2 && roster(&sibling).len() == 2)
        .await;
    let saved = |session| h.engine.detail(session).unwrap().session;
    let thread = saved(&first).provider_conversation_reference.unwrap();
    let sibling_thread = saved(&sibling).provider_conversation_reference.unwrap();
    let starts = journal(h.dir.path(), "turn-started");
    assert_eq!(starts[0]["pid"], starts[1]["pid"]);
    let pid = starts[0]["pid"].as_u64().unwrap() as u32;

    h.gate(&format!("complete-{thread}"));
    h.wait(|_| saved(&first).turns[0].status == TurnStatus::Completed)
        .await;
    h.gate(&format!("hold-stop-{thread}"));
    h.gate(&format!("fail-clean-{thread}"));
    let receipt = h.engine.dispatch(Command::StopAllBackgroundTasks {
        command_id: "stop-all-with-cleanup-error".into(),
        session_id: first.clone(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    h.wait_with_timeout(Duration::from_secs(8), |_| {
        roster(&first).iter().all(|task| !task.state.is_live())
    })
    .await;
    assert!(
        roster(&first).iter().all(|task| matches!(
            task.state,
            BackgroundTaskState::Ended {
                reason: BackgroundTaskEnd::Lost,
                ..
            }
        )),
        "{:?}",
        roster(&first)
    );
    assert!(process_alive(pid));
    h.gate(&format!("complete-{sibling_thread}"));
    h.wait(|_| saved(&sibling).turns[0].status == TurnStatus::Completed)
        .await;
    assert!(roster(&sibling).iter().all(|task| task.state.is_live()));
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_codex_turn_grant_drains_background_work_before_a_fresh_attachment_sends() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let h = Harness::new("background-grant");
    h.start().await;
    let snapshot = h
        .wait(|s| {
            s.sessions[0]
                .requests
                .iter()
                .any(|request| request.status == RequestStatus::Pending)
        })
        .await;
    let session = snapshot.sessions[0].id.clone();
    let request = snapshot.sessions[0].requests[0].id.clone();
    assert!(h.answer("allow-for-turn", &request, "choice-1").accepted);
    h.wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
        .await;

    let receipt = h.engine.dispatch(Command::SendMessage {
        command_id: "after-grant".into(),
        session_id: session.clone(),
        text: "follow up after scoped grant".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    assert!(receipt.turn_id.is_none());
    let held = h.engine.read_session_control(&session).unwrap();
    assert!(
        held.has_background_tasks == Some(true) && held.waiting_for_background_tasks == Some(true)
    );
    assert_eq!(held.summary.queue.entries.len(), 1);
    assert_eq!(h.engine.detail(&session).unwrap().session.turns.len(), 1);

    h.gate("finish-background");
    h.gate("complete-user-turn");
    let settled = h
        .wait(|s| {
            s.sessions[0].turns.len() == 4 && s.sessions[0].turns[3].status == TurnStatus::Completed
        })
        .await;
    use bytebite_code_contracts::TurnOrigin;
    assert_eq!(settled.sessions[0].turns[1].origin, TurnOrigin::User);
    assert!(
        settled.sessions[0].turns[2..]
            .iter()
            .all(|turn| turn.origin == TurnOrigin::Provider)
    );
    let prompts = background_prompts(h.dir.path());
    assert_eq!(prompts.len(), 4);
    assert_eq!(
        prompts[0]["pid"], prompts[1]["pid"],
        "a confirmed unload retires the scoped grant on the same process"
    );
    assert!(
        prompts[1..]
            .iter()
            .all(|prompt| prompt["pid"] == prompts[1]["pid"])
    );
    let tasks = h.engine.read_background_tasks(&session).unwrap().tasks;
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().all(|task| matches!(
        task.state,
        BackgroundTaskState::Ended {
            reason: BackgroundTaskEnd::Exited,
            ..
        }
    )));
    assert!(
        std::fs::read_to_string(h.dir.path().join("peer.jsonl"))
            .unwrap()
            .lines()
            .any(|line| {
                serde_json::from_str::<serde_json::Value>(line).unwrap()["stage"]
                    == "conversation-resume"
            })
    );
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_discovers_unseen_background_tasks_and_reconciles_roster_disappearance() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let h = Harness::new("background-roster");
    h.start().await;
    let session = h.engine.snapshot().sessions[0].id.clone();
    h.gate("complete-user-turn");
    let roster = || h.engine.read_background_tasks(&session).unwrap().tasks;
    h.wait(|_| roster().len() == 2).await;
    assert!(
        roster()
            .iter()
            .all(|task| task.turn_id.is_none() && task.item_id.is_none())
    );
    h.gate("drop-from-task-roster");
    h.wait(|_| {
        roster().iter().any(|task| {
            task.label.ends_with("job-1")
                && matches!(
                    task.state,
                    BackgroundTaskState::Ended {
                        reason: BackgroundTaskEnd::Unknown,
                        ..
                    }
                )
        })
    })
    .await;
    assert!(
        roster()
            .iter()
            .any(|task| task.label.ends_with("job-2") && task.state.is_live())
    );
    h.engine.shutdown().await;
}

fn background_prompts(dir: &std::path::Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(dir.join("peer.jsonl"))
        .unwrap()
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|event| event["stage"] == "background-prompt")
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_late_discovery_roster_exposes_a_stoppable_terminal() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let h = Harness::new("background-roster");
    h.gate("return-first-roster-on-retry");
    h.start().await;
    let session = h.engine.snapshot().sessions[0].id.clone();
    h.gate("complete-user-turn");
    let tasks = || h.engine.read_background_tasks(&session).unwrap().tasks;
    h.wait_with_timeout(Duration::from_secs(10), |_| !tasks().is_empty())
        .await;
    let task = tasks().remove(0).id;
    assert!(
        h.engine
            .dispatch(Command::StopBackgroundTask {
                command_id: "stop-late-terminal".into(),
                session_id: session.clone(),
                task_id: task.clone()
            })
            .accepted
    );
    h.wait(|_| {
        tasks().iter().any(|t| {
            t.id == task
                && matches!(
                    t.state,
                    BackgroundTaskState::Ended {
                        reason: BackgroundTaskEnd::Stopped,
                        ..
                    }
                )
        })
    })
    .await;
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_discovery_roster_is_not_asked_again() {
    let h = Harness::new("background-roster");
    h.gate("refuse-roster");
    h.start().await;
    h.gate("complete-user-turn");
    let listings = || {
        journal(h.dir.path(), "received")
            .into_iter()
            .filter(|event| event["value"]["method"] == "thread/backgroundTerminals/list")
            .count()
    };
    timeout(Duration::from_secs(5), async {
        while listings() == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("a discovery roster request");
    // Polling every two seconds would have asked again by now.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(listings(), 1);
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_foreground_pty_command_does_not_create_a_task_or_a_followup() {
    let h = Harness::new("background-foreground");
    h.start().await;
    let session = h.engine.snapshot().sessions[0].id.clone();
    // Installed Codex reports a PTY id even for a foreground command. The
    // command may also appear in the terminal roster while it is being awaited.
    h.wait(|s| {
        s.sessions[0]
            .items
            .iter()
            .any(|item| item.provider_reference.as_deref() == Some("job-1"))
    })
    .await;
    h.gate("finish-background");
    h.wait(|s| {
        s.sessions[0]
            .items
            .iter()
            .any(|item| item.provider_reference.as_deref() == Some("job-1") && item.completed)
    })
    .await;
    h.gate("complete-user-turn");
    h.wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
        .await;
    assert!(
        h.engine
            .read_background_tasks(&session)
            .unwrap()
            .tasks
            .is_empty()
    );
    assert!(
        h.engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .queue
            .entries
            .is_empty()
    );
    assert_eq!(h.engine.detail(&session).unwrap().session.turns.len(), 1);
    h.engine.shutdown().await;
}

/// GEN-285: a Stop with nothing queued still names itself when a background task
/// later queues its continuation, rather than reading as a failed Turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_continuation_after_a_stop_holds_as_stopped_by_the_user() {
    check_late_continuation(TurnStatus::Interrupted).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_late_background_exit_waits_for_resume_when_completion_wins_stop() {
    check_late_continuation(TurnStatus::Completed).await;
}

async fn check_late_continuation(expected: TurnStatus) {
    let h = Harness::new("background-continuation");
    if expected == TurnStatus::Completed {
        h.gate("completion-wins-stop");
    }
    h.start().await;
    let session_id = h.engine.snapshot().sessions[0].id.clone();
    h.wait(|_| {
        h.engine
            .read_background_tasks(&session_id)
            .unwrap()
            .tasks
            .len()
            == 1
    })
    .await;
    h.stop();
    h.wait(|s| s.sessions[0].turns[0].status == expected).await;
    h.gate("finish-background");
    h.wait(|_| {
        !h.engine
            .read_session_control(&session_id)
            .unwrap()
            .summary
            .queue
            .entries
            .is_empty()
    })
    .await;
    let queue = h
        .engine
        .read_session_control(&session_id)
        .unwrap()
        .summary
        .queue;
    assert!(queue.paused);
    assert_eq!(queue.pause_reason.as_deref(), Some("Stopped by the user"));
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(background_prompts(h.dir.path()).len(), 1);
    h.gate("complete-user-turn");
    let resumed = h.engine.dispatch(Command::ResumeQueue {
        command_id: "release-held-task".into(),
        session_id: session_id.clone(),
    });
    assert!(resumed.accepted, "{resumed:?}");
    h.wait(|s| {
        s.sessions[0].turns.len() == 2 && s.sessions[0].turns[1].status == TurnStatus::Completed
    })
    .await;
    assert_eq!(background_prompts(h.dir.path()).len(), 2);
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_task_completion_queues_once_after_stop_and_survives_relaunch_in_fifo_order() {
    use bytebite_code_contracts::{HistoryWindow, ItemKind, TurnOrigin};

    let h = Harness::new("background-continuation");
    h.start().await;
    let session_id = h.engine.snapshot().sessions[0].id.clone();
    h.wait(|_| {
        h.engine
            .read_background_tasks(&session_id)
            .unwrap()
            .tasks
            .len()
            == 1
    })
    .await;
    let active = h.engine.read_session_control(&session_id).unwrap();
    let queued = h.engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queued-user".into(),
        session_id: session_id.clone(),
        text: "older queued user work".into(),
        model_selection: active.summary.latest_model_selection,
    });
    assert!(queued.accepted, "{queued:?}");

    h.stop();
    h.wait(|s| s.sessions[0].turns[0].status == TurnStatus::Interrupted)
        .await;
    h.gate("finish-background");
    h.wait(|_| {
        h.engine
            .read_session_control(&session_id)
            .unwrap()
            .summary
            .queue
            .entries
            .len()
            == 2
    })
    .await;
    let task = h
        .engine
        .read_background_tasks(&session_id)
        .unwrap()
        .tasks
        .remove(0);
    let queued = h
        .engine
        .read_session_control(&session_id)
        .unwrap()
        .summary
        .queue;
    assert!(queued.paused);
    assert_eq!(queued.pause_reason.as_deref(), Some("Stopped by the user"));
    assert_eq!(queued.entries[0].text, "older queued user work");
    assert_eq!(
        queued.entries[1].background_task_id.as_deref(),
        Some(task.id.as_str())
    );
    assert!(
        queued.entries[1]
            .text
            .contains("fixture background command job-1")
    );
    assert_eq!(background_prompts(h.dir.path()).len(), 1);

    h.engine.shutdown().await;
    let Harness { engine, dir } = h;
    drop(engine);
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(CodexProvider::new(staged_executable(dir.path(), "codex"))),
        dir.path().join("store"),
    );
    let h = Harness { engine, dir };
    assert_eq!(
        h.engine
            .read_session_control(&session_id)
            .unwrap()
            .summary
            .queue,
        queued
    );
    h.gate("complete-user-turn");
    let resumed = h.engine.dispatch(Command::ResumeQueue {
        command_id: "release-queue".into(),
        session_id: session_id.clone(),
    });
    assert!(resumed.accepted, "{resumed:?}");
    let settled = h
        .wait(|s| {
            s.sessions[0].turns.len() == 3 && s.sessions[0].turns[2].status == TurnStatus::Completed
        })
        .await;
    let session = &settled.sessions[0];
    let wake = &session.turns[2];
    assert_eq!(session.turns[1].origin, TurnOrigin::User);
    assert_eq!(wake.origin, TurnOrigin::Provider);
    assert!(
        session
            .items
            .iter()
            .all(|item| item.turn_id != wake.id || item.kind != ItemKind::UserMessage)
    );
    let history = h
        .engine
        .read_session_history(&session_id, HistoryWindow::Latest)
        .unwrap();
    let wake_overview = history.entries.last().unwrap();
    assert_eq!(wake.background_task_id.as_deref(), Some(task.id.as_str()));
    assert_eq!(
        wake_overview.background_task_id.as_deref(),
        Some(task.id.as_str())
    );
    assert!(wake_overview.user_message.is_none());
    assert!(
        wake_overview
            .opening_notice
            .as_ref()
            .unwrap()
            .text
            .preview
            .contains("fixture background command job-1")
    );
    let prompts = background_prompts(h.dir.path());
    assert_eq!(prompts.len(), 3);
    assert_eq!(prompts[1]["value"][0]["text"], "older queued user work");
    let input = prompts[2]["value"][0]["text"].as_str().unwrap();
    assert!(input.starts_with("[ByteBite Code] "));
    let output = h
        .engine
        .read_background_task_output(&session_id, &task.id)
        .unwrap();
    assert!(input.contains("Task: fixture background command job-1\nExit code: 0\n"));
    assert!(input.contains(&format!(
        "Earlier output bytes omitted: {}",
        output.dropped_bytes
    )));
    assert!(input.ends_with(&output.tail));
    assert!(output.tail.len() <= 256 * 1024);
    h.engine.shutdown().await;
    let Harness { engine, dir } = h;
    drop(engine);
    let reopened = Engine::open(
        dir.path().into(),
        Arc::new(CodexProvider::new(staged_executable(dir.path(), "codex"))),
        dir.path().join("store"),
    );
    let saved = reopened.detail(&session_id).unwrap().session;
    assert_eq!(
        saved.turns[2].background_task_id.as_deref(),
        Some(task.id.as_str())
    );
    let history = reopened
        .read_session_history(&session_id, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(
        history
            .entries
            .last()
            .unwrap()
            .background_task_id
            .as_deref(),
        Some(task.id.as_str())
    );
    reopened.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_codex_attachment_continues_a_completed_task_without_a_new_user_turn() {
    use bytebite_code_contracts::{BackgroundTaskState, HistoryWindow, TurnOrigin};

    let h = Harness::new("background-continuation");
    h.start().await;
    h.gate("complete-user-turn");
    let settled = h
        .wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
        .await;
    let session = &settled.sessions[0].id;
    h.gate("finish-background");
    h.wait(|s| {
        s.sessions[0].turns.len() == 2 && s.sessions[0].turns[1].status == TurnStatus::Completed
    })
    .await;
    assert!(matches!(
        h.engine.read_background_tasks(session).unwrap().tasks[0].state,
        BackgroundTaskState::Ended {
            after_turn: Some(true),
            ..
        }
    ));
    let history = h
        .engine
        .read_session_history(session, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(history.entries[0].origin, TurnOrigin::User);
    let continued = &history.entries[1];
    assert_eq!(continued.origin, TurnOrigin::Provider);
    assert!(continued.user_message.is_none());
    assert!(continued.opening_notice.is_some());
    let prompts = background_prompts(h.dir.path());
    assert_eq!(prompts.len(), 2);
    assert_eq!(prompts[0]["pid"], prompts[1]["pid"]);
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_that_ends_inside_its_own_turn_starts_no_continuation() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let h = Harness::new("background-continuation");
    h.start().await;
    let session = h.engine.snapshot().sessions[0].id.clone();
    let tasks = || h.engine.read_background_tasks(&session).unwrap().tasks;
    h.wait(|_| tasks().len() == 1).await;
    // The model polls its command and sees it exit before the Turn ends.
    h.gate("finish-background");
    h.wait(|_| {
        tasks().iter().all(|task| {
            matches!(
                task.state,
                BackgroundTaskState::Ended {
                    reason: BackgroundTaskEnd::Exited,
                    ..
                }
            )
        })
    })
    .await;
    assert!(matches!(
        tasks()[0].state,
        BackgroundTaskState::Ended {
            after_turn: Some(false),
            ..
        }
    ));
    let queue = || {
        h.engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .queue
    };
    assert!(queue().entries.is_empty(), "{:?}", queue());
    h.gate("complete-user-turn");
    h.wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed)
        .await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(queue().entries.is_empty());
    assert_eq!(h.engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(background_prompts(h.dir.path()).len(), 1);
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scoped_grant_waits_for_unload_then_shared_process_loss_leaves_another_instance_live() {
    let h = Harness::with_instances("multiplexed-approval", true);
    h.start().await;
    let first = h.engine.snapshot().sessions[0].id.clone();
    let start = |command: &str| {
        let receipt = h.engine.dispatch(Command::StartSession {
            command_id: command.into(),
            text: command.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    };
    let second = start("second-session");
    assert!(
        h.engine
            .dispatch(Command::SelectProvider {
                command_id: "choose-separate".into(),
                provider_instance: "separate".into(),
            })
            .accepted
    );
    h.wait(|s| {
        s.draft
            .as_ref()
            .is_some_and(|draft| draft.provider_instance == "separate" && draft.selection.is_some())
    })
    .await;
    let separate = start("separate-session");
    let saved = |session: &str| h.engine.detail(session).unwrap().session;
    h.wait(|_| {
        [&first, &second, &separate]
            .iter()
            .all(|session| saved(session).requests.len() == 1)
    })
    .await;
    let reference = |id: &str| saved(id).provider_conversation_reference.unwrap();
    let first_thread = reference(&first);
    let second_thread = reference(&second);
    let separate_thread = reference(&separate);
    let started = journal(h.dir.path(), "turn-started");
    let pid = |thread: &str| {
        started
            .iter()
            .find(|event| event["value"]["threadId"] == thread)
            .unwrap()["pid"]
            .as_u64()
            .unwrap() as u32
    };
    let shared = pid(&first_thread);
    let isolated = pid(&separate_thread);
    assert_eq!(pid(&second_thread), shared);
    assert_ne!(isolated, shared);
    let database = rusqlite::Connection::open(h.dir.path().join("store/history.sqlite3")).unwrap();
    let owned = |instance: &str| {
        database
            .query_row(
                "SELECT count(*) FROM owned_runtimes WHERE provider_instance = ?1",
                [instance],
                |row| row.get::<_, u32>(0),
            )
            .unwrap()
    };
    assert_eq!(owned("default"), 1);
    assert_eq!(owned("separate"), 1);

    let answer = |session: &str, label: &str| {
        let request = saved(session)
            .requests
            .into_iter()
            .find(|request| request.status == RequestStatus::Pending)
            .unwrap();
        let option = request
            .options
            .iter()
            .find(|option| option.label == label)
            .unwrap();
        let receipt = h.engine.dispatch(Command::AnswerRequest {
            command_id: format!("answer-{session}"),
            session_id: session.into(),
            request_id: request.id,
            option_id: option.id.clone(),
        });
        assert!(receipt.accepted, "{receipt:?}");
    };
    let hold = format!("hold-unload-{first_thread}");
    h.gate(&hold);
    answer(&first, "Allow for this turn");
    h.gate(&format!("resolve-{first_thread}"));
    h.wait(|_| saved(&first).turns[0].status == TurnStatus::Completed)
        .await;
    let follow = h.engine.dispatch(Command::SendMessage {
        command_id: "after-unload".into(),
        session_id: first.clone(),
        text: "after unload".into(),
    });
    assert!(follow.accepted, "{follow:?}");
    let second_request = saved(&second).requests[0].clone();
    answer(&second, "Run once");
    h.wait(|_| saved(&second).requests[0].response_submitted)
        .await;
    assert_eq!(saved(&second).requests[0].id, second_request.id);
    let starts = journal(h.dir.path(), "turn-started");
    assert_eq!(
        starts.len(),
        3,
        "an unsubscribe acknowledgement alone cannot permit a new Turn"
    );
    assert!(journal(h.dir.path(), "received").iter().any(|event| {
        event["value"]["method"] == "thread/unsubscribe"
            && event["value"]["params"]["threadId"] == first_thread
    }));
    assert!(journal(h.dir.path(), "unloaded").is_empty());

    std::fs::remove_file(h.dir.path().join(hold)).unwrap();
    h.wait(|_| saved(&first).requests.len() == 2).await;
    let latest = journal(h.dir.path(), "turn-started").pop().unwrap();
    assert_eq!(latest["value"]["threadId"], first_thread);
    assert_eq!(latest["pid"], shared);
    assert!(kill_process(shared));
    h.wait(|_| {
        saved(&first).turns[1].status == TurnStatus::Failed
            && saved(&second).turns[0].status == TurnStatus::Failed
    })
    .await;
    assert_eq!(saved(&first).requests[1].status, RequestStatus::Expired);
    assert_eq!(saved(&second).requests[0].status, RequestStatus::Expired);
    assert!(saved(&second).requests[0].uncertain);
    assert_eq!(saved(&separate).requests[0].status, RequestStatus::Pending);
    assert!(process_alive(isolated));

    // A fresh launch resumes the original conversation after the dead shared
    // process record is removed. An answer for its old Request stays expired.
    let again = h.engine.dispatch(Command::SendMessage {
        command_id: "after-process-loss".into(),
        session_id: first.clone(),
        text: "recover the original conversation".into(),
    });
    assert!(again.accepted, "{again:?}");
    h.wait(|_| saved(&first).requests.len() == 3).await;
    let latest = journal(h.dir.path(), "turn-started").pop().unwrap();
    assert_eq!(latest["value"]["threadId"], first_thread);
    assert_ne!(latest["pid"], shared);
    assert_eq!(saved(&first).requests[1].status, RequestStatus::Expired);

    h.engine.shutdown().await;
    assert!(!process_alive(shared));
    assert!(!process_alive(isolated));
    assert!(!process_alive(latest["pid"].as_u64().unwrap() as u32));
    assert_eq!(owned("default"), 0);
    assert_eq!(owned("separate"), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_only_and_writable_sessions_start_while_a_sibling_is_busy() {
    use bytebite_code_contracts::{InteractionMode, WorkModes};

    let h = Harness::new("multiplexed-background");
    h.start().await;
    let first = h.engine.snapshot().sessions[0].id.clone();
    let running = |id: &str| h.engine.read_background_tasks(id).unwrap().tasks.len() == 2;
    h.wait(|_| running(&first)).await;
    for mode in ["read-only", "full-access"] {
        let setup = h.engine.subscribe().snapshot.draft.unwrap();
        let changed = h.engine.dispatch(Command::ConfigureWorkModes {
            command_id: format!("mode-{mode}"),
            session_id: None,
            expected_provider_instance: setup.provider_instance,
            expected_draft_revision: Some(setup.work_mode_revision),
            modes: WorkModes {
                runtime_mode: mode.into(),
                interaction_mode: InteractionMode::Default,
            },
        });
        assert!(changed.accepted, "{changed:?}");
        let receipt = h.engine.dispatch(Command::StartSession {
            command_id: format!("start-{mode}"),
            text: mode.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let session = receipt.session_id.unwrap();
        h.wait(|_| running(&session)).await;
    }
    let starts = journal(h.dir.path(), "turn-started");
    assert_eq!(starts.len(), 3);
    assert!(starts.iter().all(|turn| turn["pid"] == starts[0]["pid"]));
    assert!(
        h.engine
            .snapshot()
            .sessions
            .iter()
            .all(|s| s.turns[0].status.is_active())
    );
    let threads: Vec<_> = journal(h.dir.path(), "received")
        .into_iter()
        .filter(|event| event["value"]["method"] == "thread/start")
        .map(|event| event["value"]["params"].clone())
        .collect();
    assert_eq!(threads.len(), 3);
    assert_eq!(threads[1]["sandbox"], "read-only");
    assert_eq!(threads[1]["config"]["features.hooks"], false);
    assert_eq!(threads[2]["sandbox"], "danger-full-access");
    assert!(threads[2]["config"].get("features.hooks").is_none());
    h.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_codex_version_replaces_the_host_after_its_other_turn_finishes() {
    let h = Harness::new("multiplexed-approval");
    h.start().await;
    let first = h.engine.snapshot().sessions[0].id.clone();
    let receipt = h.engine.dispatch(Command::StartSession {
        command_id: "start-sibling".into(),
        text: "work on the older host".into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let sibling = receipt.session_id.unwrap();
    let saved = |id: &str| h.engine.detail(id).unwrap().session;
    h.wait(|_| !saved(&first).requests.is_empty() && !saved(&sibling).requests.is_empty())
        .await;
    let old_pid = journal(h.dir.path(), "turn-started")[0]["pid"]
        .as_u64()
        .unwrap() as u32;
    let answer = |id: &str| {
        let request = &saved(id).requests[0];
        assert!(
            h.engine
                .dispatch(Command::AnswerRequest {
                    command_id: format!("answer-{id}"),
                    session_id: id.into(),
                    request_id: request.id.clone(),
                    option_id: "choice-0".into(),
                })
                .accepted
        );
    };
    let first_thread = saved(&first).provider_conversation_reference.unwrap();
    answer(&first);
    h.gate(&format!("resolve-{first_thread}"));
    h.wait(|_| saved(&first).turns[0].status == TurnStatus::Completed)
        .await;

    h.gate("newer-version");
    let receipt = h.engine.dispatch(Command::SendMessage {
        command_id: "on-newer-host".into(),
        session_id: first.clone(),
        text: "resume with the new version".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    answer(&sibling);
    h.wait(|_| saved(&sibling).requests[0].response_submitted)
        .await;
    assert_eq!(journal(h.dir.path(), "turn-started").len(), 2);
    assert!(process_alive(old_pid));
    let sibling_thread = saved(&sibling).provider_conversation_reference.unwrap();
    h.gate(&format!("resolve-{sibling_thread}"));
    h.wait(|_| saved(&first).requests.len() == 2).await;

    assert_eq!(saved(&sibling).turns[0].status, TurnStatus::Completed);
    let replacement = journal(h.dir.path(), "turn-started").pop().unwrap();
    assert_eq!(replacement["value"]["threadId"], first_thread);
    assert_ne!(replacement["pid"], old_pid);
    assert!(!process_alive(old_pid));
    h.engine.shutdown().await;
}
