#![cfg(target_os = "macos")]
//! The agent endpoint through a real Claude adapter (GEN-300): the scripted
//! Claude receives the server by `mcp_set_servers` and calls the app's real
//! endpoint from its own process with the header it was given.
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use bytebite_code_contracts::{Command, InteractionMode, RequestStatus, TurnStatus, WorkModes};
use bytebite_code_engine::{AcceptedCredential, Engine};
use serde_json::{Value, json};
use std::{net::SocketAddr, os::unix::fs::PermissionsExt, path::Path, path::PathBuf, sync::Arc};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

/// Answers like the host does and keeps the caller each `capabilities` reply
/// named, which is what the engine decided the call's Session was.
struct RecordingCalls(Engine, std::sync::Mutex<Vec<String>>);

#[async_trait]
impl AgentCallHandler for RecordingCalls {
    type Caller = AcceptedCredential;

    async fn accept(&self, token: &str, client: SocketAddr) -> Option<AcceptedCredential> {
        self.0.accept_agent_credential(token, client).await
    }

    async fn handle(
        &self,
        caller: &AcceptedCredential,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        let reply = self.0.agent_call(caller, call).await;
        if let Ok(Some(AgentReply::Capabilities(capabilities))) = &reply {
            self.1
                .lock()
                .unwrap()
                .push(capabilities.caller.session_id.clone());
        }
        reply
    }
}

struct Fixture {
    engine: Engine,
    control: PathBuf,
    endpoint: Arc<AgentEndpoint>,
    calls: Arc<RecordingCalls>,
    _root: TempDir,
}

impl Fixture {
    fn open(engine: Engine, control: PathBuf, root: TempDir) -> Self {
        let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
        engine.set_agent_endpoint(endpoint.url().to_string());
        let calls = Arc::new(RecordingCalls(engine.clone(), Default::default()));
        let serving = endpoint.clone();
        let handler = calls.clone();
        tokio::spawn(async move { serving.serve(handler).await });
        Self {
            engine,
            control,
            endpoint,
            calls,
            _root: root,
        }
    }

    fn scripted(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let control = root.path().join("control");
        let workspace = root.path().join("workspace");
        std::fs::create_dir_all(&control).unwrap();
        std::fs::create_dir_all(&workspace).unwrap();
        let current = std::env::current_exe().unwrap();
        let parent = current.parent().unwrap();
        let peer = [
            parent.join("bytebite-code-scripted-claude"),
            parent.join("../bytebite-code-scripted-claude"),
        ]
        .into_iter()
        .find(|path| path.is_file())
        .expect("build and stage scripted Claude first")
        .canonicalize()
        .unwrap();
        let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
        let executable = control.join("claude");
        std::fs::write(
            &executable,
            format!(
                "#!/bin/sh\nexport BYTEBITE_CODE_CLAUDE_CONTROL_DIR={}\nexport BYTEBITE_CODE_CLAUDE_SCENARIO='{scenario}'\nexec {} \"$@\"\n",
                quote(&control),
                quote(&peer)
            ),
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        let engine = Engine::open(
            workspace,
            Arc::new(ClaudeProvider::new(executable)),
            root.path().join("store"),
        );
        Self::open(engine, control, root)
    }

    async fn ready(&self, model: &str) {
        self.engine.start_provider_checks();
        self.draft_ready().await;
        let workspace = self.engine.snapshot().draft.unwrap().workspace;
        let receipt = self.engine.dispatch(Command::Configure {
            command_id: "select-model".into(),
            workspace,
            model: Some(model.into()),
            effort: Some("medium".into()),
            project_id: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    async fn draft_ready(&self) {
        wait(Duration::from_secs(25), || {
            self.engine
                .snapshot()
                .draft
                .is_some_and(|setup| !setup.checking && setup.selection.is_some())
        })
        .await;
    }

    fn select_modes(&self, runtime_mode: &str, interaction_mode: InteractionMode) {
        let setup = self.engine.subscribe().snapshot.draft.unwrap();
        let changed = self.engine.dispatch(Command::ConfigureWorkModes {
            command_id: format!("mode-{runtime_mode}-{interaction_mode:?}"),
            session_id: None,
            expected_provider_instance: setup.provider_instance,
            expected_draft_revision: Some(setup.work_mode_revision),
            modes: WorkModes {
                runtime_mode: runtime_mode.into(),
                interaction_mode,
            },
        });
        assert!(changed.accepted, "{changed:?}");
    }

    async fn start(&self, text: &str) -> String {
        self.draft_ready().await;
        let receipt = self.engine.dispatch(Command::StartSession {
            command_id: format!("start-{text}"),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    }

    fn follow(&self, session: &str, text: &str) {
        let receipt = self.engine.dispatch(Command::SendMessage {
            command_id: format!("follow-{text}"),
            session_id: session.into(),
            text: text.into(),
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    async fn settled(&self, session: &str, position: u32, limit: Duration) -> TurnStatus {
        let mut status = None;
        wait(limit, || {
            status = self
                .engine
                .read_session_control(session)
                .ok()
                .and_then(|control| control.latest_turn)
                .filter(|turn| {
                    turn.position == position
                        && !matches!(turn.status, TurnStatus::Working | TurnStatus::Stopping)
                })
                .map(|turn| turn.status);
            status.is_some()
        })
        .await;
        status.unwrap()
    }

    fn journal(&self, name: &str) -> Vec<Value> {
        std::fs::read_to_string(self.control.join(name))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// The Session the endpoint answered each scripted call as, by process.
    fn answered(&self) -> Vec<(u64, Result<String, u64>)> {
        self.journal("agent-calls.jsonl")
            .into_iter()
            .filter(|row| row["asked"] != true)
            .map(|row| {
                let reply = &row["reply"];
                let answered = reply["body"]["result"]["structuredContent"]["caller"]["session_id"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| reply["status"].as_u64().unwrap_or(0));
                (row["pid"].as_u64().unwrap(), answered)
            })
            .collect()
    }

    fn owned_runtimes(&self) -> u32 {
        let db =
            rusqlite::Connection::open(self._root.path().join("store/history.sqlite3")).unwrap();
        db.query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
            .unwrap()
    }

    fn requests(&self, session: &str) -> usize {
        self.engine.detail(session).unwrap().session.requests.len()
    }

    async fn finish(self) {
        self.endpoint.close();
        self.engine.shutdown().await;
    }
}

#[track_caller]
fn wait(
    limit: Duration,
    mut condition: impl FnMut() -> bool,
) -> impl std::future::Future<Output = ()> {
    let caller = std::panic::Location::caller();
    async move {
        timeout(limit, async {
            while !condition() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("agent endpoint fixture deadline at {caller}"));
    }
}

fn token(server: &Value) -> String {
    server["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap()
        .to_string()
}

const SCRIPTED: Duration = Duration::from_secs(25);

#[tokio::test]
async fn each_session_calls_as_itself_in_every_mode_without_a_request() {
    let fixture = Fixture::scripted("agent-endpoint");
    fixture.ready("haiku").await;
    let mut sessions = vec![];
    for (runtime_mode, interaction) in [
        ("manual", InteractionMode::Default),
        ("accept-edits", InteractionMode::Default),
        ("full-access", InteractionMode::Default),
        ("manual", InteractionMode::Plan),
    ] {
        fixture.draft_ready().await;
        fixture.select_modes(runtime_mode, interaction);
        let session = fixture
            .start(&format!("{runtime_mode}-{interaction:?}"))
            .await;
        let status = fixture.settled(&session, 0, SCRIPTED).await;
        assert_eq!(
            status,
            TurnStatus::Completed,
            "{runtime_mode} {interaction:?}"
        );
        assert_eq!(
            fixture.requests(&session),
            0,
            "{runtime_mode} {interaction:?}"
        );
        sessions.push(session);
    }
    // Each Session's own process received its own server, in the spec's
    // shape, by control request, and the endpoint answered it as that Session.
    let servers = fixture.journal("agent-servers.jsonl");
    assert_eq!(servers.len(), 4);
    let answered = fixture.answered();
    assert_eq!(answered.len(), 4);
    // Plan mode asked past the allowed-tools rule, as the live Claude Code
    // does; the adapter allowed the call without a Request.
    let asked: Vec<_> = fixture
        .journal("agent-calls.jsonl")
        .into_iter()
        .filter(|row| row["asked"] == true)
        .map(|row| row["mode"].clone())
        .collect();
    assert_eq!(asked, [json!("plan")]);
    for (index, session) in sessions.iter().enumerate() {
        let server = &servers[index]["servers"]["bytebite-code"];
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], fixture.endpoint.url());
        assert!(token(server).starts_with("bbc_"));
        assert_eq!(
            answered[index],
            (servers[index]["pid"].as_u64().unwrap(), Ok(session.clone()))
        );
    }
    let tokens: std::collections::BTreeSet<_> = servers
        .iter()
        .map(|row| token(&row["servers"]["bytebite-code"]))
        .collect();
    assert_eq!(tokens.len(), 4);
    // The rule names tools only; neither arguments nor environment hold a credential.
    for launch in fixture.journal("launches.jsonl") {
        let arguments: Vec<String> = serde_json::from_value(launch["arguments"].clone()).unwrap();
        assert!(
            arguments.iter().all(|argument| !argument.contains("bbc_")),
            "{arguments:?}"
        );
        if arguments.iter().any(|argument| argument == "--session-id") {
            assert!(
                arguments
                    .windows(2)
                    .any(|pair| pair == ["--allowedTools", "mcp__bytebite-code__*"]),
                "{arguments:?}"
            );
        }
        assert_eq!(launch["credential_environment"], json!([]));
    }
    fixture.finish().await;
}

#[tokio::test]
async fn a_cold_resume_gets_a_new_credential_and_a_reused_runtime_none() {
    let fixture = Fixture::scripted("agent-endpoint");
    fixture.ready("haiku").await;
    let session = fixture.start("first").await;
    assert_eq!(
        fixture.settled(&session, 0, SCRIPTED).await,
        TurnStatus::Completed
    );
    fixture.follow(&session, "again");
    assert_eq!(
        fixture.settled(&session, 1, SCRIPTED).await,
        TurnStatus::Completed
    );
    let servers = fixture.journal("agent-servers.jsonl");
    assert_eq!(servers.len(), 1);
    let first_pid = servers[0]["pid"].as_u64().unwrap();
    assert_eq!(
        fixture.answered(),
        [
            (first_pid, Ok(session.clone())),
            (first_pid, Ok(session.clone()))
        ]
    );

    // The process is lost; the next Turn resumes the conversation in a new one.
    let killed = std::process::Command::new("/bin/kill")
        .args(["-KILL", &first_pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    wait(SCRIPTED, || fixture.owned_runtimes() == 0).await;
    fixture.follow(&session, "resumed");
    let status = fixture.settled(&session, 2, SCRIPTED).await;
    assert_eq!(
        status,
        TurnStatus::Completed,
        "{:?}\nlaunches {:?}\nservers {:?}\ncalls {:?}\nprompts {:?}",
        fixture
            .engine
            .detail(&session)
            .unwrap()
            .session
            .turns
            .last()
            .map(|turn| &turn.error),
        fixture
            .journal("launches.jsonl")
            .iter()
            .map(|row| (
                row["pid"].clone(),
                row["arguments"].as_array().map(|a| a.len())
            ))
            .collect::<Vec<_>>(),
        fixture
            .journal("agent-servers.jsonl")
            .iter()
            .map(|row| row["pid"].clone())
            .collect::<Vec<_>>(),
        fixture
            .journal("agent-calls.jsonl")
            .iter()
            .map(|row| (row["pid"].clone(), row["reply"]["status"].clone()))
            .collect::<Vec<_>>(),
        fixture
            .journal("prompts.jsonl")
            .iter()
            .map(|row| row["pid"].clone())
            .collect::<Vec<_>>(),
    );
    let servers = fixture.journal("agent-servers.jsonl");
    assert_eq!(servers.len(), 2);
    let second_pid = servers[1]["pid"].as_u64().unwrap();
    assert_ne!(second_pid, first_pid);
    assert_ne!(
        token(&servers[0]["servers"]["bytebite-code"]),
        token(&servers[1]["servers"]["bytebite-code"])
    );
    let resumed = fixture
        .journal("launches.jsonl")
        .into_iter()
        .find(|launch| launch["pid"].as_u64() == Some(second_pid))
        .unwrap();
    assert!(
        resumed["arguments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|argument| argument == "--resume")
    );
    assert_eq!(fixture.answered()[2], (second_pid, Ok(session.clone())));
    fixture.finish().await;
}

#[tokio::test]
async fn a_credential_claude_echoes_never_reaches_history_or_failure_detail() {
    let fixture = Fixture::scripted("agent-endpoint-leak");
    fixture.ready("haiku").await;
    let session = fixture.start("first").await;
    assert_eq!(
        fixture.settled(&session, 0, SCRIPTED).await,
        TurnStatus::Failed
    );
    // The next Turn's process prints the header to stderr and dies.
    fixture.follow(&session, "again");
    fixture.settled(&session, 1, SCRIPTED).await;
    let credential = token(&fixture.journal("agent-servers.jsonl")[0]["servers"]["bytebite-code"]);
    let saved = serde_json::to_string(&fixture.engine.detail(&session).unwrap().session).unwrap();
    assert!(!saved.contains(&credential), "{saved}");
    for echo in [
        "Connected with Bearer bbc_[redacted].",
        "MCP server bytebite-code failed with header Bearer bbc_[redacted]",
        "Error: bytebite-code refused Authorization: Bearer bbc_[redacted]",
    ] {
        assert!(saved.contains(echo), "{echo} missing from {saved}");
    }
    fixture.finish().await;
}

/// In Plan, a background child of an earlier Turn asking for the app's tool
/// before the next Turn's `init` is not allowed by the adapter: that Turn's
/// mode and workspace are not verified yet (GEN-300, outside review item 7).
/// The Request expires with that Turn, and Claude is told so: the child gets a
/// denial and waits on nothing.
#[tokio::test]
async fn plan_allows_the_apps_tool_for_a_child_only_after_the_turn_is_verified() {
    let fixture = Fixture::scripted("subagents");
    for marker in ["child-before-init", "child-agent-tool-before-init"] {
        std::fs::write(fixture.control.join(marker), "").unwrap();
    }
    fixture.ready("haiku").await;
    fixture.draft_ready().await;
    fixture.select_modes("manual", InteractionMode::Plan);
    let session = fixture.start("first").await;
    // Turn 1: the foreground child asks for a shell command; allow it.
    let control = || fixture.engine.read_session_control(&session).unwrap();
    wait(SCRIPTED, || control().pending_requests.len() == 1).await;
    let request = control().pending_requests[0].clone();
    let answer = fixture.engine.dispatch(Command::AnswerRequest {
        command_id: "allow-child".into(),
        session_id: session.clone(),
        request_id: request.id.clone(),
        option_id: "allow".into(),
    });
    assert!(answer.accepted, "{answer:?}");
    fixture.settled(&session, 0, SCRIPTED).await;
    // Turn 2: the background child asks for the app's tool before `init`.
    fixture.follow(&session, "next");
    fixture.settled(&session, 1, SCRIPTED).await;
    // The Turn's end denies it to Claude; an answer that never comes is a failure,
    // not a pass (it once was: the scripted peer had exited before reading it).
    wait(SCRIPTED, || {
        !fixture.journal("child-agent-tool.jsonl").is_empty()
    })
    .await;
    let answers: Vec<_> = fixture
        .journal("child-agent-tool.jsonl")
        .into_iter()
        .map(|response| response["response"]["behavior"].clone())
        .collect();
    assert_eq!(answers, [json!("deny")]);
    // It was shown as a normal approval of the child's instead, and expired with the Turn.
    let detail = fixture.engine.detail(&session).unwrap().session;
    assert!(
        detail.requests.iter().any(|request| request
            .title
            .contains("mcp__bytebite-code__capabilities")
            && request.child_item_id.is_some()
            && request.status == RequestStatus::Expired),
        "{:?}",
        detail.requests
    );
    fixture.finish().await;
}

/// A handover Claude refuses leaves the attachment working without the
/// tools, and the refused entry's credential is never accepted, even when
/// Claude presents it anyway (GEN-300, second outside review item 7).
#[tokio::test]
async fn a_refused_handover_works_on_and_its_credential_is_refused() {
    let fixture = Fixture::scripted("agent-endpoint");
    std::fs::write(fixture.control.join("refuse-agent-server"), "").unwrap();
    fixture.ready("haiku").await;
    let session = fixture.start("first").await;
    assert_eq!(
        fixture.settled(&session, 0, SCRIPTED).await,
        TurnStatus::Completed
    );
    let servers = fixture.journal("agent-servers.jsonl");
    assert_eq!(servers.len(), 1);
    assert_eq!(
        fixture.answered(),
        [(servers[0]["pid"].as_u64().unwrap(), Err(401))]
    );
    fixture.finish().await;
}

/// Stop right after the first message does not wait for Claude to answer the
/// handover of the app's agent tools (GEN-300, outside review item 2).
#[tokio::test]
async fn stop_does_not_wait_for_claude_to_answer_the_agent_tools() {
    let fixture = Fixture::scripted("agent-endpoint");
    std::fs::write(fixture.control.join("hold-agent-server"), "").unwrap();
    fixture.ready("haiku").await;
    let session = fixture.start("first").await;
    wait(SCRIPTED, || {
        !fixture.journal("agent-servers.jsonl").is_empty()
    })
    .await;
    let turn = fixture.engine.detail(&session).unwrap().session.turns[0]
        .id
        .clone();
    let stopped = std::time::Instant::now();
    let receipt = fixture.engine.dispatch(Command::Interrupt {
        command_id: "stop-during-handover".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let status = fixture.settled(&session, 0, SCRIPTED).await;
    assert_eq!(status, TurnStatus::Interrupted);
    assert!(
        stopped.elapsed() < Duration::from_secs(5),
        "Stop waited {:?}",
        stopped.elapsed()
    );
    fixture.finish().await;
}

/// Live evidence (GEN-300 slice 2), run explicitly with the installed Claude
/// Code from staged binaries: Claude Haiku 5.5 at medium (D-63), one short
/// Turn in Plan, the one mode slice 0 did not probe, asked to call
/// `capabilities` once.
#[tokio::test]
#[ignore = "live: runs a real Claude Code Turn"]
async fn live_claude_calls_capabilities_as_its_own_session_without_a_request() {
    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let provider = ClaudeProvider::installed(bytebite_code_claude::ExecutableSearch::environment());
    let engine = Engine::open(workspace, Arc::new(provider), root.path().join("store"));
    let fixture = Fixture::open(engine, root.path().join("control"), root);
    fixture.ready("haiku").await;
    fixture.draft_ready().await;
    let selection = fixture.engine.snapshot().draft.unwrap().selection.unwrap();
    assert_eq!(selection.effort.as_deref(), Some("medium"));
    fixture.select_modes("manual", InteractionMode::Plan);
    let session = fixture
        .start("Call the bytebite-code capabilities tool exactly once, then reply with only the caller session_id it returned.")
        .await;
    // Stop at settlement or at the first Request, whichever comes first.
    let _ = timeout(Duration::from_secs(240), async {
        loop {
            let saved = fixture.engine.detail(&session).unwrap().session;
            let settled = saved.turns.last().is_some_and(|turn| {
                !matches!(turn.status, TurnStatus::Working | TurnStatus::Stopping)
            });
            if settled || !saved.requests.is_empty() {
                break;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await;
    let saved = fixture.engine.detail(&session).unwrap().session;
    let turn = saved.turns.last().unwrap();
    let status = turn.status;
    let requests: Vec<_> = saved
        .requests
        .iter()
        .map(|request| format!("{request:?}").chars().take(600).collect::<String>())
        .collect();
    println!("LIVE claude plan requests: {requests:?}");
    let answered = fixture.calls.1.lock().unwrap().clone();
    let tools: Vec<_> = saved
        .items
        .iter()
        .filter(|item| {
            matches!(
                item.kind,
                bytebite_code_contracts::ItemKind::McpToolCall
                    | bytebite_code_contracts::ItemKind::Tool
            )
        })
        .map(|item| {
            format!(
                "{:?} {:?}",
                item.kind,
                item.work.as_ref().map(|work| &work.title)
            )
        })
        .collect();
    let reply = saved
        .items
        .iter()
        .rev()
        .find(|item| item.kind == bytebite_code_contracts::ItemKind::AssistantMessage)
        .map(|item| item.text.clone());
    println!(
        "LIVE claude plan: session {session} model {:?} resolved {:?} turn {status:?} runtime {:?} requests {} answered-as-this-session {} tool items {tools:?} reply {reply:?}",
        turn.model_selection,
        turn.resolved_model,
        turn.runtime_mode,
        saved.requests.len(),
        answered.iter().filter(|caller| **caller == session).count(),
    );
    assert_eq!(status, TurnStatus::Completed, "{turn:?}");
    assert!(saved.requests.is_empty(), "{:?}", saved.requests);
    assert!(answered.contains(&session), "{answered:?}");
    fixture.finish().await;
}
