#![cfg(target_os = "macos")]
//! The agent endpoint through a real OpenCode adapter (GEN-302 slice 7): the
//! scripted agent receives the server in `mcpServers` of `session/new` and
//! `session/load`, asks for the app's tools as OpenCode does under a user's
//! ask rule, and calls the app's real endpoint with the header it was given,
//! from its own process and, for a child session, from a process below it.
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use bytebite_code_contracts::{Command, TurnStatus};
use bytebite_code_engine::{AcceptedCredential, Engine};
use bytebite_code_opencode::OpenCodeProvider;
use serde_json::{Value, json};
use std::{net::SocketAddr, os::unix::fs::PermissionsExt, path::Path, path::PathBuf, sync::Arc};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

const FREE_MODEL: &str = "opencode/deepseek-v4.1-flash-free";
const SCRIPTED: Duration = Duration::from_secs(25);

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

    /// Check the provider and choose `model`, with `effort` when it offers one.
    async fn ready(&self, model: &str, effort: Option<&str>) {
        self.engine.start_provider_checks();
        self.draft_ready().await;
        let workspace = self.engine.snapshot().draft.unwrap().workspace;
        let receipt = self.engine.dispatch(Command::Configure {
            command_id: "select-model".into(),
            workspace,
            model: Some(model.into()),
            effort: effort.map(str::to_owned),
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

/// A scripted `opencode` in a disposable directory, and the journals it keeps.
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
        let current = std::env::current_exe().unwrap();
        let parent = current.parent().unwrap();
        let peer = std::env::var("BYTEBITE_CODE_TEST_OPENCODE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                [
                    parent.join("bytebite-code-scripted-opencode"),
                    parent.join("../bytebite-code-scripted-opencode"),
                ]
                .into_iter()
                .find(|path| path.is_file())
                .expect("build the scripted OpenCode peer first")
                .canonicalize()
                .unwrap()
            });
        let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
        let executable = control.join("opencode");
        std::fs::write(
            &executable,
            format!(
                "#!/bin/sh\nexport BYTEBITE_CODE_OPENCODE_SCENARIO={scenario}\nexport BYTEBITE_CODE_OPENCODE_CONTROL_DIR={}\nexec {} \"$@\"\n",
                quote(&control),
                quote(&peer)
            ),
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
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
            Arc::new(OpenCodeProvider::new(self.executable.clone())),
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

    /// The `bytebite-code` entry each opened conversation received, by process.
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

    /// Each scripted call: who made it (the conversation or a child), the
    /// process that made it and its parent, and the Session the endpoint
    /// answered it as, or the HTTP status.
    fn answered(&self, journal: &str) -> Vec<(String, u64, u64, Result<String, u64>)> {
        self.journal(journal)
            .into_iter()
            .map(|row| {
                let reply = &row["reply"];
                let answered = reply["body"]["result"]["structuredContent"]["caller"]["session_id"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| reply["status"].as_u64().unwrap_or(0));
                (
                    row["by"].as_str().unwrap_or_default().to_owned(),
                    row["pid"].as_u64().unwrap(),
                    row["parent"].as_u64().unwrap_or(0),
                    answered,
                )
            })
            .collect()
    }

    /// The frames the peer received from the app, in order.
    fn received(&self) -> Vec<Value> {
        self.journal("received")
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

/// The conversation and its child call the app's tools as the Session, the
/// child from a process below the runtime's root, as OpenCode's own server
/// below `opencode acp` would; the request OpenCode asks for each of the
/// app's tools is answered once with Allow once, and none is a Request.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_conversation_and_its_child_call_as_the_session_without_a_request() {
    let scripted = Scripted::new("agent-endpoint");
    let fixture = scripted.open();
    fixture.ready(FREE_MODEL, None).await;
    let session = fixture.start("first").await;
    assert_eq!(
        fixture.settled(&session, 0, SCRIPTED).await,
        TurnStatus::Completed
    );
    assert_eq!(fixture.requests(&session), 0);
    let servers = scripted.servers();
    assert_eq!(servers.len(), 1, "{servers:?}");
    let (root, method, server) = &servers[0];
    assert_eq!(method, "session/new");
    assert_eq!(server["type"], "http");
    assert_eq!(server["url"], fixture.endpoint.url());
    assert!(token(server).starts_with("bbc_"));
    let answered = scripted.answered("agent-calls.jsonl");
    assert_eq!(answered.len(), 2, "{answered:?}");
    assert_eq!(answered[0].0, "conversation");
    assert_eq!(answered[0].1, *root);
    assert_eq!(answered[0].3, Ok(session.clone()));
    // The child's call came from a process below the root, and counts as
    // the Session's own.
    assert_eq!(answered[1].0, "child");
    assert_ne!(answered[1].1, *root);
    assert_eq!(answered[1].2, *root);
    assert_eq!(answered[1].3, Ok(session.clone()));
    assert_eq!(
        *fixture.calls.1.lock().unwrap(),
        [session.clone(), session.clone()]
    );
    // Every request for the app's tools got one answer, Allow once.
    let responses: Vec<_> = scripted
        .received()
        .into_iter()
        .filter(|frame| frame.get("method").is_none() && frame["result"]["outcome"].is_object())
        .collect();
    assert_eq!(responses.len(), 12, "{responses:?}");
    let ids: std::collections::BTreeSet<_> = responses
        .iter()
        .map(|frame| frame["id"].to_string())
        .collect();
    assert_eq!(ids.len(), 12, "one answer per request");
    assert!(
        responses
            .iter()
            .all(|frame| frame["result"]["outcome"]["optionId"] == "once"),
        "{responses:?}"
    );
    // The call is one tool item of the conversation, and the child's its own.
    let saved = fixture.engine.detail(&session).unwrap().session;
    let calls: Vec<_> = saved
        .items
        .iter()
        .filter(|item| {
            item.work
                .as_ref()
                .is_some_and(|work| work.title.contains("bytebite-code_capabilities"))
        })
        .map(|item| item.child_item_id.is_some())
        .collect();
    assert_eq!(
        calls,
        [false, true],
        "the conversation's call, then the child's"
    );
    // Neither arguments nor environment hold a credential.
    let launches = scripted.journal("launches.jsonl");
    assert_eq!(launches.len(), 1);
    assert_eq!(launches[0]["arguments"], json!(["acp"]));
    assert_eq!(launches[0]["credential_environment"], json!([]));
    assert!(!scripted.control.join("violation").exists());
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cold_resume_gets_a_new_credential_and_a_reused_runtime_none() {
    let scripted = Scripted::new("agent-endpoint");
    let fixture = scripted.open();
    fixture.ready(FREE_MODEL, None).await;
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
    // The follow-up ran on the same process, which got the server once.
    let servers = scripted.servers();
    assert_eq!(servers.len(), 1);
    let first = servers[0].0;
    let conversation: Vec<_> = scripted
        .answered("agent-calls.jsonl")
        .into_iter()
        .filter(|(by, ..)| by == "conversation")
        .map(|(_, pid, _, answered)| (pid, answered))
        .collect();
    assert_eq!(
        conversation,
        [(first, Ok(session.clone())), (first, Ok(session.clone()))]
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
    let (second, method, server) = &servers[1];
    assert_ne!(*second, first);
    assert_eq!(method, "session/load");
    assert_eq!(server["url"], fixture.endpoint.url());
    assert_ne!(token(&servers[0].2), token(server));
    let last = scripted.answered("agent-calls.jsonl").pop().unwrap();
    assert_eq!((last.1, last.3), (*second, Ok(session.clone())));
    assert_eq!(fixture.requests(&session), 0);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_credential_opencode_echoes_never_reaches_history_or_failure_detail() {
    let scripted = Scripted::new("agent-endpoint-leak");
    let fixture = scripted.open();
    fixture.ready(FREE_MODEL, None).await;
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

/// The app's tools are optional: when OpenCode refuses the conversation
/// request that carries their server, the conversation opens once more
/// without it, the Turn goes on, and the refused entry's credential is never
/// accepted (GEN-300).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_server_entry_costs_the_tools_not_the_turn() {
    let scripted = Scripted::new("agent-endpoint");
    std::fs::write(scripted.control.join("refuse-agent-server"), "").unwrap();
    let fixture = scripted.open();
    fixture.ready(FREE_MODEL, None).await;
    let session = fixture.start("first").await;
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
    fixture.finish().await;
}

/// D-76: Stop with a child working closes the process. The credential is
/// withdrawn as the runtime's teardown begins, so the process, still its
/// root while it closes, is refused; the next Turn's `session/load` carries
/// a new credential, answered as the Session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_with_a_child_working_withdraws_the_credential_and_the_next_turn_gets_another() {
    let scripted = Scripted::new("agent-endpoint-stop");
    let fixture = scripted.open();
    fixture.ready(FREE_MODEL, None).await;
    let session = fixture.start("first").await;
    wait(SCRIPTED, || {
        !scripted.journal("agent-calls.jsonl").is_empty()
    })
    .await;
    let turn = fixture.engine.detail(&session).unwrap().session.turns[0]
        .id
        .clone();
    let stopped = fixture.engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(stopped.accepted, "{stopped:?}");
    assert_eq!(
        fixture.settled(&session, 0, SCRIPTED).await,
        TurnStatus::Interrupted
    );
    wait(SCRIPTED, || {
        !scripted.journal("closing-calls.jsonl").is_empty()
    })
    .await;
    let closing = scripted.journal("closing-calls.jsonl");
    let first = scripted.servers()[0].0;
    assert_eq!(closing[0]["pid"], first);
    assert_eq!(closing[0]["reply"]["status"], 401, "{closing:?}");

    fixture.follow(&session, "again");
    assert_eq!(
        fixture.settled(&session, 1, SCRIPTED).await,
        TurnStatus::Completed
    );
    let servers = scripted.servers();
    assert_eq!(servers.len(), 2);
    let (second, method, server) = &servers[1];
    assert_ne!(*second, first);
    assert_eq!(method, "session/load");
    assert_ne!(token(&servers[0].2), token(server));
    let answered = scripted.answered("agent-calls.jsonl");
    assert_eq!(answered.len(), 2, "{answered:?}");
    assert_eq!(
        (answered[0].1, &answered[0].3),
        (first, &Ok(session.clone()))
    );
    assert_eq!(
        (answered[1].1, &answered[1].3),
        (*second, &Ok(session.clone()))
    );
    assert!(!scripted.control.join("violation").exists());
    fixture.finish().await;
}
