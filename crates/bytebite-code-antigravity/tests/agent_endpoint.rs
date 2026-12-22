//! The agent endpoint through a real Antigravity adapter (GEN-300): the
//! scripted agent receives the server in `mcpServers` of `session/new` and
//! `session/load`, asks for the app's tool as Antigravity does, and calls the
//! app's real endpoint from its own process with the header it was given.
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_antigravity::AntigravityProvider;
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use bytebite_code_contracts::{Command, InteractionMode, ItemKind, TurnStatus, WorkModes};
use bytebite_code_engine::{AcceptedCredential, Engine};
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::PathBuf, sync::Arc};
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

/// One engine and the endpoint it hands out, as the host wires them.
struct Fixture {
    engine: Engine,
    endpoint: Arc<AgentEndpoint>,
    calls: Arc<RecordingCalls>,
}

impl Fixture {
    fn open(engine: Engine) -> Self {
        let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
        engine.set_agent_endpoint(endpoint.url().to_string());
        let calls = Arc::new(RecordingCalls(engine.clone(), Default::default()));
        let serving = endpoint.clone();
        let handler = calls.clone();
        tokio::spawn(async move { serving.serve(handler).await });
        Self {
            engine,
            endpoint,
            calls,
        }
    }

    async fn ready(&self, model: &str, effort: &str) {
        self.engine.start_provider_checks();
        self.draft_ready().await;
        let workspace = self.engine.snapshot().draft.unwrap().workspace;
        let receipt = self.engine.dispatch(Command::Configure {
            command_id: "select-model".into(),
            workspace,
            model: Some(model.into()),
            effort: Some(effort.into()),
            project_id: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    async fn draft_ready(&self) {
        wait(SCRIPTED, || {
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

    fn requests(&self, session: &str) -> usize {
        self.engine.detail(session).unwrap().session.requests.len()
    }

    async fn finish(self) {
        self.endpoint.close();
        self.engine.shutdown().await;
    }
}

/// A scripted `agy` in a disposable directory, and the journals it keeps.
struct Scripted {
    root: TempDir,
    workspace: PathBuf,
    control: PathBuf,
    executable: PathBuf,
}

impl Scripted {
    fn new(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let control = root.path().join("control");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::create_dir_all(&control).unwrap();
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_ANTIGRAVITY").map_or_else(
            || scripted_peer("bytebite-code-scripted-antigravity"),
            PathBuf::from,
        );
        let executable = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR", &control)
            .stage(&control, "agy");
        Self {
            root,
            workspace,
            control,
            executable,
        }
    }

    /// An engine on this directory's store, with its own endpoint.
    fn open(&self) -> Fixture {
        Fixture::open(Engine::open(
            self.workspace.clone(),
            Arc::new(AntigravityProvider::new(self.executable.clone())),
            self.root.path().join("store"),
        ))
    }

    fn journal(&self, name: &str) -> Vec<Value> {
        std::fs::read_to_string(self.control.join(name))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// The `bytebite-code` entry each opened session received, by process.
    fn servers(&self) -> Vec<(u64, String, Value)> {
        self.journal("agent-servers.jsonl")
            .into_iter()
            .map(|row| {
                let server = row["servers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|server| server["name"] == "bytebite-code")
                    .cloned()
                    .unwrap_or(Value::Null);
                (
                    row["pid"].as_u64().unwrap(),
                    row["method"].as_str().unwrap().to_owned(),
                    server,
                )
            })
            .collect()
    }

    /// The Session the endpoint answered each scripted call as, by process.
    fn answered(&self) -> Vec<(u64, Result<String, u64>)> {
        self.journal("agent-calls.jsonl")
            .into_iter()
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
    let headers = server["headers"].as_array().unwrap();
    assert_eq!(headers.len(), 1, "{headers:?}");
    assert_eq!(headers[0]["name"], "Authorization");
    headers[0]["value"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap()
        .to_string()
}

const SCRIPTED: Duration = Duration::from_secs(25);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_session_calls_as_itself_in_every_mode_without_a_request() {
    let scripted = Scripted::new("agent-endpoint");
    let fixture = scripted.open();
    fixture.ready("scripted-model", "medium").await;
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
    // shape, in `session/new`, and the endpoint answered it as that Session.
    let servers = scripted.servers();
    assert_eq!(servers.len(), 4);
    let answered = scripted.answered();
    assert_eq!(answered.len(), 4);
    for (index, session) in sessions.iter().enumerate() {
        let (pid, method, server) = &servers[index];
        assert_eq!(method, "session/new");
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], fixture.endpoint.url());
        assert!(token(server).starts_with("bbc_"));
        assert_eq!(answered[index], (*pid, Ok(session.clone())));
    }
    let tokens: std::collections::BTreeSet<_> =
        servers.iter().map(|(_, _, server)| token(server)).collect();
    assert_eq!(tokens.len(), 4);
    // Neither arguments nor environment hold a credential.
    let launches = scripted.journal("launches.jsonl");
    assert_eq!(launches.len(), 4);
    for launch in launches {
        assert_eq!(launch["arguments"], json!(["acp"]));
        assert_eq!(launch["credential_environment"], json!([]));
    }
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cold_resume_gets_a_new_credential_and_a_reused_runtime_none() {
    let scripted = Scripted::new("agent-endpoint");
    let fixture = scripted.open();
    fixture.ready("scripted-model", "medium").await;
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
    let servers = scripted.servers();
    assert_eq!(servers.len(), 1);
    let first_pid = servers[0].0;
    assert_eq!(
        scripted.answered(),
        [
            (first_pid, Ok(session.clone())),
            (first_pid, Ok(session.clone()))
        ]
    );
    fixture.finish().await;

    // After a restart the conversation is loaded in a new process, with the
    // new endpoint's address and a new credential.
    let fixture = scripted.open();
    fixture.follow(&session, "resumed");
    assert_eq!(
        fixture.settled(&session, 2, SCRIPTED).await,
        TurnStatus::Completed
    );
    let servers = scripted.servers();
    assert_eq!(servers.len(), 2);
    let (second_pid, method, server) = &servers[1];
    assert_ne!(*second_pid, first_pid);
    assert_eq!(method, "session/load");
    for entry in scripted.journal("agent-servers.jsonl") {
        assert!(
            entry["instructions"]
                .as_str()
                .unwrap()
                .contains("`update_progress`")
        );
    }
    assert_eq!(server["url"], fixture.endpoint.url());
    assert_ne!(token(&servers[0].2), token(server));
    assert_eq!(scripted.answered()[2], (*second_pid, Ok(session.clone())));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_credential_antigravity_echoes_never_reaches_history_or_failure_detail() {
    let scripted = Scripted::new("agent-endpoint-leak");
    let fixture = scripted.open();
    fixture.ready("scripted-model", "medium").await;
    let session = fixture.start("first").await;
    assert_eq!(
        fixture.settled(&session, 0, SCRIPTED).await,
        TurnStatus::Failed
    );
    // The next Turn's process prints the header to stderr and dies.
    fixture.follow(&session, "again");
    fixture.settled(&session, 1, SCRIPTED).await;
    let credential = token(&scripted.servers()[0].2);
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

/// The app's tools are optional: when Antigravity refuses the session request
/// that carries their server, the conversation opens once more without it,
/// the Turn goes on, and the refused entry's credential is never accepted
/// (GEN-300). The same holds for `session/load`, which takes the same path.
#[tokio::test]
async fn a_refused_server_entry_costs_the_tools_not_the_turn() {
    let scripted = Scripted::new("agent-endpoint");
    std::fs::write(scripted.control.join("refuse-agent-server"), "").unwrap();
    let fixture = scripted.open();
    fixture.ready("scripted-model", "medium").await;
    fixture.select_modes("manual", InteractionMode::Default);
    let session = fixture.start("first").await;
    let pending = || {
        fixture
            .engine
            .read_session_control(&session)
            .unwrap()
            .pending_requests
    };
    wait(SCRIPTED, || {
        !pending().is_empty() || !scripted.journal("fallback-decision.jsonl").is_empty()
    })
    .await;
    let requests = pending();
    assert_eq!(
        requests.len(),
        1,
        "no automatic approval after server refusal"
    );
    let denied = fixture.engine.dispatch(Command::AnswerRequest {
        command_id: "deny-fallback".into(),
        session_id: session.clone(),
        request_id: requests[0].id.clone(),
        option_id: "deny".into(),
    });
    assert!(denied.accepted, "{denied:?}");
    assert_eq!(
        fixture.settled(&session, 0, SCRIPTED).await,
        TurnStatus::Completed
    );
    assert_eq!(scripted.journal("agent-servers-refused.jsonl").len(), 1);
    let servers = scripted.servers();
    assert_eq!(servers.len(), 1, "{servers:?}");
    assert_eq!(servers[0].1, "session/new");
    assert!(servers[0].2.is_null(), "{servers:?}");
    let refused = scripted.journal("refused-server-calls.jsonl");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0]["reply"]["status"], 401, "{refused:?}");
    assert_eq!(
        scripted.journal("fallback-decision.jsonl"),
        [json!({"answer":"deny"})]
    );
    fixture.finish().await;
}

/// Live evidence (GEN-300 slice 2), run explicitly with the installed
/// Antigravity from staged binaries: Gemini 4 Hydrogen at low, one
/// short Turn in Manual asked to call `capabilities` once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live: runs a real Antigravity Turn"]
async fn live_antigravity_calls_capabilities_as_its_own_session_without_a_request() {
    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let provider =
        AntigravityProvider::installed(bytebite_code_antigravity::ExecutableSearch::environment());
    let fixture = Fixture::open(Engine::open(
        workspace,
        Arc::new(provider),
        root.path().join("store"),
    ));
    fixture.ready("gemini-4-hydrogen", "low").await;
    fixture.draft_ready().await;
    let selection = fixture.engine.snapshot().draft.unwrap().selection.unwrap();
    assert_eq!(selection.effort.as_deref(), Some("low"));
    fixture.select_modes("manual", InteractionMode::Default);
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
    let requests: Vec<_> = saved
        .requests
        .iter()
        .map(|request| format!("{request:?}").chars().take(600).collect::<String>())
        .collect();
    println!("LIVE antigravity requests: {requests:?}");
    let answered = fixture.calls.1.lock().unwrap().clone();
    let tools: Vec<_> = saved
        .items
        .iter()
        .filter(|item| matches!(item.kind, ItemKind::McpToolCall | ItemKind::Tool))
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
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .map(|item| item.text.clone());
    println!(
        "LIVE antigravity: session {session} model {:?} resolved {:?} turn {:?} runtime {:?} error {:?} requests {} answered-as-this-session {} tool items {tools:?} reply {reply:?}",
        turn.model_selection,
        turn.resolved_model,
        turn.status,
        turn.runtime_mode,
        turn.error,
        saved.requests.len(),
        answered.iter().filter(|caller| **caller == session).count(),
    );
    assert_eq!(turn.status, TurnStatus::Completed, "{turn:?}");
    assert!(saved.requests.is_empty(), "{:?}", saved.requests);
    assert_eq!(answered, [session], "the endpoint answered exactly once");
    assert!(
        saved
            .items
            .iter()
            .any(|item| item.kind == ItemKind::McpToolCall
                && item
                    .work
                    .as_ref()
                    .is_some_and(|work| work.title == "bytebite-code.capabilities")),
        "the transcript identifies the endpoint call: {tools:?}"
    );
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_optional_server_retries_the_same_native_fork() {
    let scripted = Scripted::new("text");
    let fixture = scripted.open();
    fixture.ready("scripted-model", "medium").await;
    let source = fixture.start("source").await;
    assert_eq!(
        fixture.settled(&source, 0, SCRIPTED).await,
        TurnStatus::Completed
    );
    std::fs::write(scripted.control.join("refuse-agent-server"), "").unwrap();
    let receipt = fixture.engine.dispatch(Command::CreateFork {
        command_id: "fork".into(),
        session_id: source,
        turn_id: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let fork = receipt.session_id.unwrap();
    fixture.follow(&fork, "branch");
    assert_eq!(
        fixture.settled(&fork, 0, SCRIPTED).await,
        TurnStatus::Completed
    );
    assert_eq!(scripted.journal("agent-servers-refused.jsonl").len(), 1);
    let servers = scripted.servers();
    let (_, method, server) = servers.last().unwrap();
    assert_eq!(method, "session/fork");
    assert!(server.is_null(), "{servers:?}");
    fixture.finish().await;
}
