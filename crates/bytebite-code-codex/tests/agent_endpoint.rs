//! The agent endpoint through a real Codex adapter (GEN-300): the scripted
//! Codex receives the server entry on its thread's configuration and calls
//! the app's real endpoint from its own process with the header it was given.
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use bytebite_code_contracts::{Command, InteractionMode, TurnStatus, WorkModes};
use bytebite_code_engine::{AcceptedCredential, Engine};
use bytebite_code_provider_test_support::{
    liveness::kill_process,
    staged_provider::{StagedProvider, scripted_peer},
};
use serde_json::Value;
use std::{net::SocketAddr, path::PathBuf, sync::Arc};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

struct EngineCalls(Engine);

#[async_trait]
impl AgentCallHandler for EngineCalls {
    type Caller = AcceptedCredential;

    async fn accept(&self, token: &str, client: SocketAddr) -> Option<AcceptedCredential> {
        self.0.accept_agent_credential(token, client).await
    }

    async fn handle(
        &self,
        caller: &AcceptedCredential,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        self.0.agent_call(caller, call).await
    }
}

struct Fixture {
    engine: Engine,
    control: PathBuf,
    endpoint: Arc<AgentEndpoint>,
    _root: TempDir,
}

impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let control = root.path().join("control");
        let workspace = root.path().join("workspace");
        std::fs::create_dir_all(&control).unwrap();
        std::fs::create_dir_all(&workspace).unwrap();
        let peer = scripted_peer("bytebite-code-scripted-codex");
        let executable = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", &control)
            .stage(&control, "codex");
        let engine = Engine::open(
            workspace,
            Arc::new(CodexProvider::new(executable)),
            root.path().join("store"),
        );
        let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
        engine.set_agent_endpoint(endpoint.url().to_string());
        let serving = endpoint.clone();
        let handler = Arc::new(EngineCalls(engine.clone()));
        tokio::spawn(async move { serving.serve(handler).await });
        Self {
            engine,
            control,
            endpoint,
            _root: root,
        }
    }

    async fn ready(&self) {
        self.engine.start_provider_checks();
        self.draft_ready().await;
    }

    async fn draft_ready(&self) {
        wait(|| {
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

    async fn settled(&self, session: &str, position: u32) -> TurnStatus {
        let mut status = None;
        wait(|| {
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

    fn select_mode(&self, mode: &str) {
        let setup = self.engine.subscribe().snapshot.draft.unwrap();
        let changed = self.engine.dispatch(Command::ConfigureWorkModes {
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
    }

    fn journal(&self, stage: &str) -> Vec<Value> {
        std::fs::read_to_string(self.control.join("peer.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|row| row["stage"] == stage)
            .collect()
    }

    /// The server entries the peer received, in order, with their thread.
    fn servers(&self) -> Vec<(String, Value)> {
        self.journal("agent-server")
            .into_iter()
            .map(|row| {
                (
                    row["value"]["thread"].as_str().unwrap().to_string(),
                    row["value"]["server"].clone(),
                )
            })
            .collect()
    }

    /// Each call the peer made: the thread whose header it used and the
    /// Session the endpoint answered as, or the HTTP status when refused.
    fn calls(&self) -> Vec<(String, Result<String, u64>)> {
        self.journal("agent-call")
            .into_iter()
            .map(|row| {
                let reply = &row["value"]["reply"];
                let answered = reply["body"]["result"]["structuredContent"]["caller"]["session_id"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| reply["status"].as_u64().unwrap_or(0));
                (
                    row["value"]["thread"].as_str().unwrap().to_string(),
                    answered,
                )
            })
            .collect()
    }

    fn owned_runtimes(&self) -> u32 {
        let db =
            rusqlite::Connection::open(self._root.path().join("store/history.sqlite3")).unwrap();
        db.query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
            .unwrap()
    }

    fn thread_of(&self, session: &str) -> String {
        self.engine
            .detail(session)
            .unwrap()
            .session
            .provider_conversation_reference
            .unwrap()
    }

    fn token(server: &Value) -> String {
        server["http_headers"]["Authorization"]
            .as_str()
            .unwrap()
            .strip_prefix("Bearer ")
            .unwrap()
            .to_string()
    }

    async fn finish(self) {
        self.endpoint.close();
        self.engine.shutdown().await;
    }
}

#[track_caller]
fn wait(mut condition: impl FnMut() -> bool) -> impl std::future::Future<Output = ()> {
    let caller = std::panic::Location::caller();
    async move {
        timeout(Duration::from_secs(10), async {
            while !condition() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("agent endpoint fixture deadline at {caller}"));
    }
}

/// The spec's entry: the endpoint's address, this attachment's header, and
/// approval of its tools, set as one key so the user's servers stay.
fn assert_server_entry(server: &Value, url: &str) {
    assert_eq!(server["url"], url);
    assert_eq!(server["default_tools_approval_mode"], "approve");
    let token = Fixture::token(server);
    assert!(token.starts_with("bbc_") && token.len() == 47, "{server}");
}

fn assert_no_credential_in_launches(fixture: &Fixture) {
    let launches = fixture.journal("spawned");
    assert!(!launches.is_empty());
    for launch in launches {
        let arguments = launch["value"]["arguments"].to_string();
        assert!(!arguments.contains("bbc_"), "{arguments}");
        assert_eq!(
            launch["value"]["credential_environment"],
            serde_json::json!([])
        );
    }
}

/// The process that received each server entry.
fn server_processes(fixture: &Fixture) -> Vec<i32> {
    fixture
        .journal("agent-server")
        .iter()
        .map(|row| row["pid"].as_i64().unwrap() as i32)
        .collect()
}

#[tokio::test]
async fn two_sessions_on_one_codex_process_each_call_as_themselves_until_released() {
    let fixture = Fixture::new("agent-endpoint");
    fixture.ready().await;
    let first = fixture.start("first").await;
    assert_eq!(fixture.settled(&first, 0).await, TurnStatus::Completed);
    let second = fixture.start("second").await;
    assert_eq!(fixture.settled(&second, 0).await, TurnStatus::Completed);
    let (first_thread, second_thread) = (fixture.thread_of(&first), fixture.thread_of(&second));

    // One process, two threads, each with its own entry and credential.
    let processes = server_processes(&fixture);
    assert_eq!(processes.len(), 2);
    assert_eq!(processes[0], processes[1]);
    let servers = fixture.servers();
    assert_eq!(servers.len(), 2);
    for (_, server) in &servers {
        assert_server_entry(server, fixture.endpoint.url());
    }
    assert_ne!(Fixture::token(&servers[0].1), Fixture::token(&servers[1].1));
    assert_no_credential_in_launches(&fixture);
    assert_eq!(
        fixture.calls(),
        [
            (first_thread.clone(), Ok(first.clone())),
            (first_thread.clone(), Ok(first.clone())),
            (second_thread.clone(), Ok(second.clone())),
        ]
    );

    // Releasing the first Session's attachment revokes only its credential.
    let deleted = fixture
        .engine
        .dispatch_delete("delete-first".into(), first.clone(), false)
        .await;
    assert!(deleted.accepted, "{deleted:?}");
    fixture.follow(&second, "again");
    assert_eq!(fixture.settled(&second, 1).await, TurnStatus::Completed);
    let turn_processes: Vec<_> = fixture
        .journal("agent-call")
        .iter()
        .map(|row| row["pid"].as_i64().unwrap() as i32)
        .collect();
    assert!(turn_processes.iter().all(|pid| *pid == processes[0]));
    assert_eq!(
        fixture.calls()[3..],
        [
            (first_thread, Err(401)),
            (second_thread, Ok(second.clone()))
        ]
    );
    assert!(
        fixture
            .engine
            .snapshot()
            .sessions
            .iter()
            .all(|session| session.requests.is_empty())
    );
    fixture.finish().await;
}

#[tokio::test]
async fn the_apps_tools_never_ask_in_any_mode() {
    let fixture = Fixture::new("agent-endpoint");
    fixture.ready().await;
    let mut sessions = vec![];
    for mode in ["read-only", "manual", "auto", "full-access"] {
        fixture.draft_ready().await;
        fixture.select_mode(mode);
        let session = fixture.start(mode).await;
        assert_eq!(
            fixture.settled(&session, 0).await,
            TurnStatus::Completed,
            "{mode}"
        );
        sessions.push(session);
    }
    assert!(fixture.journal("agent-approval-asked").is_empty());
    let snapshot = fixture.engine.snapshot();
    for session in &sessions {
        let saved = snapshot
            .sessions
            .iter()
            .find(|saved| &saved.id == session)
            .unwrap();
        assert!(saved.requests.is_empty(), "{:?}", saved.requests);
        let thread = fixture.thread_of(session);
        assert!(
            fixture.calls().contains(&(thread, Ok(session.clone()))),
            "{:?}",
            fixture.calls()
        );
    }
    fixture.finish().await;
}

#[tokio::test]
async fn crossing_read_only_reopens_the_thread_with_new_permissions_on_the_same_process() {
    let fixture = Fixture::new("agent-endpoint");
    fixture.ready().await;
    fixture.select_mode("full-access");
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Completed);
    let thread = fixture.thread_of(&session);
    let pid = server_processes(&fixture)[0];
    for (position, mode) in [(1, "read-only"), (2, "full-access")] {
        let control = fixture.engine.read_session_control(&session).unwrap();
        let changed = fixture.engine.dispatch(Command::ConfigureWorkModes {
            command_id: format!("change-{mode}"),
            session_id: Some(session.clone()),
            expected_provider_instance: control.summary.provider_instance,
            expected_draft_revision: None,
            modes: WorkModes {
                runtime_mode: mode.into(),
                interaction_mode: InteractionMode::Default,
            },
        });
        assert!(changed.accepted, "{changed:?}");
        fixture.follow(&session, mode);
        assert_eq!(
            fixture.settled(&session, position).await,
            TurnStatus::Completed
        );
        assert_eq!(fixture.thread_of(&session), thread);
    }
    let resumes: Vec<_> = fixture
        .journal("received")
        .into_iter()
        .filter(|row| {
            row["value"]["method"] == "thread/resume" && row["value"]["params"].get("cwd").is_some()
        })
        .map(|row| row["value"]["params"].clone())
        .collect();
    assert_eq!(resumes.len(), 2);
    assert_eq!(resumes[0]["sandbox"], "read-only");
    assert_eq!(resumes[0]["config"]["features.plugins"], false);
    assert_eq!(resumes[1]["sandbox"], "danger-full-access");
    assert!(resumes[1]["config"].get("features.plugins").is_none());
    assert_eq!(server_processes(&fixture), [pid; 3]);
    let servers = fixture.servers();
    assert!(
        servers
            .windows(2)
            .all(|pair| Fixture::token(&pair[0].1) != Fixture::token(&pair[1].1))
    );
    fixture.finish().await;
}

#[tokio::test]
async fn a_cold_resume_gets_a_new_credential_and_a_reused_attachment_none() {
    let fixture = Fixture::new("agent-endpoint");
    fixture.ready().await;
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Completed);
    // A later Turn on the same attachment sends no new entry and keeps working.
    fixture.follow(&session, "again");
    assert_eq!(fixture.settled(&session, 1).await, TurnStatus::Completed);
    let servers = fixture.servers();
    assert_eq!(servers.len(), 1);
    let thread = fixture.thread_of(&session);
    assert_eq!(
        fixture.calls(),
        [
            (thread.clone(), Ok(session.clone())),
            (thread.clone(), Ok(session.clone()))
        ]
    );

    // The process is lost; the next Turn resumes the thread in a new one.
    let pid = server_processes(&fixture)[0];
    assert!(kill_process(pid as u32));
    wait(|| fixture.owned_runtimes() == 0).await;
    fixture.follow(&session, "resumed");
    let status = fixture.settled(&session, 2).await;
    assert_eq!(
        status,
        TurnStatus::Completed,
        "{:?}\n{}",
        fixture
            .engine
            .detail(&session)
            .unwrap()
            .session
            .turns
            .last(),
        std::fs::read_to_string(fixture.control.join("peer.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .map(|row| format!("{} {} {}", row["pid"], row["stage"], row["value"]["method"]))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let resumed = fixture.journal("received");
    assert!(
        resumed
            .iter()
            .any(|row| row["value"]["method"] == "thread/resume"
                && row["value"]["params"]["threadId"] == thread)
    );
    let servers = fixture.servers();
    assert_eq!(servers.len(), 2);
    assert_server_entry(&servers[1].1, fixture.endpoint.url());
    assert_ne!(Fixture::token(&servers[0].1), Fixture::token(&servers[1].1));
    assert_eq!(fixture.calls()[2], (thread, Ok(session.clone())));
    assert_no_credential_in_launches(&fixture);
    fixture.finish().await;
}

#[tokio::test]
async fn a_credential_codex_echoes_never_reaches_history_or_failure_detail() {
    let fixture = Fixture::new("agent-endpoint-leak");
    fixture.ready().await;
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Failed);
    // The next Turn's process prints the header to stderr and dies.
    fixture.follow(&session, "again");
    fixture.settled(&session, 1).await;
    let token = Fixture::token(&fixture.servers()[0].1);
    let saved = serde_json::to_string(&fixture.engine.detail(&session).unwrap().session).unwrap();
    assert!(!saved.contains(&token), "{saved}");
    // Each echo arrived, with the credential removed: the reply text, the
    // Turn's error and the stderr line kept as failure detail.
    for echo in [
        "Connected with Bearer bbc_[redacted].",
        "MCP server bytebite-code failed with header Bearer bbc_[redacted]",
        "Error: bytebite-code refused Authorization: Bearer bbc_[redacted]",
    ] {
        assert!(saved.contains(echo), "{echo} missing from {saved}");
    }
    fixture.finish().await;
}

/// The app's tools are optional: when Codex refuses the request that carries
/// their server, the conversation opens once more without it, the Turn goes
/// on, and the refused entry's credential is never accepted (GEN-300).
#[tokio::test]
async fn a_refused_server_entry_costs_the_tools_not_the_turn() {
    let fixture = Fixture::new("agent-endpoint");
    std::fs::write(fixture.control.join("refuse-agent-server"), "").unwrap();
    fixture.ready().await;
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Completed);
    assert_eq!(fixture.journal("agent-server-refused").len(), 1);
    // The second request carried no entry and opened the conversation.
    let servers = fixture.servers();
    assert_eq!(servers.len(), 1, "{servers:?}");
    assert!(servers[0].1.is_null(), "{servers:?}");
    // The refused credential, presented from the runtime's own process.
    let refused = fixture.journal("refused-server-call");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0]["value"]["reply"]["status"], 401, "{refused:?}");
    fixture.finish().await;
}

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

/// Live evidence (GEN-300 slice 2), run explicitly with the installed Codex:
/// `cargo test -p bytebite-code-codex --test agent_endpoint --features
/// bytebite-code-engine/diagnostics -- --ignored --nocapture`. GPT-6 Luna at medium
/// (D-63), one short Turn in Read only and one in Full access on one Codex
/// process, each asked to call `capabilities` once.
#[tokio::test]
#[ignore = "live: runs real Codex Turns"]
async fn live_codex_calls_capabilities_as_its_own_session_without_a_request() {
    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let provider = CodexProvider::installed(bytebite_code_codex::ExecutableSearch::environment());
    let engine = Engine::open(
        workspace.clone(),
        Arc::new(provider),
        root.path().join("store"),
    );
    let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
    engine.set_agent_endpoint(endpoint.url().to_string());
    let calls = Arc::new(RecordingCalls(engine.clone(), Default::default()));
    let serving = endpoint.clone();
    let handler = calls.clone();
    tokio::spawn(async move { serving.serve(handler).await });
    engine.start_provider_checks();
    let configured = engine.dispatch(Command::Configure {
        project_id: None,
        command_id: "live-model".into(),
        workspace: workspace.to_string_lossy().into(),
        model: Some("gpt-6-luna".into()),
        effort: Some("medium".into()),
    });
    assert!(configured.accepted, "{configured:?}");
    let ready = || {
        engine
            .snapshot()
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
    };
    let prompt = "Call the bytebite-code capabilities tool exactly once, then reply with only the caller session_id it returned.";
    let mut sessions = vec![];
    for mode in ["read-only", "full-access"] {
        timeout(Duration::from_secs(60), async {
            while !ready() {
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "Codex draft not ready: {:?} {:?}",
                engine.snapshot().draft,
                engine.subscribe().snapshot.provider_checks
            )
        });
        let setup = engine.subscribe().snapshot.draft.unwrap();
        let selection = setup.selection.clone().unwrap();
        assert_eq!(
            (selection.model.as_str(), selection.effort.as_deref()),
            ("gpt-6-luna", Some("medium"))
        );
        let changed = engine.dispatch(Command::ConfigureWorkModes {
            command_id: format!("live-{mode}"),
            session_id: None,
            expected_provider_instance: setup.provider_instance,
            expected_draft_revision: Some(setup.work_mode_revision),
            modes: WorkModes {
                runtime_mode: mode.into(),
                interaction_mode: InteractionMode::Default,
            },
        });
        assert!(changed.accepted, "{changed:?}");
        let receipt = engine.dispatch(Command::StartSession {
            command_id: format!("live-start-{mode}"),
            text: prompt.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let session = receipt.session_id.unwrap();
        timeout(Duration::from_secs(240), async {
            while engine
                .read_session_control(&session)
                .ok()
                .and_then(|control| control.latest_turn)
                .is_none_or(|turn| {
                    matches!(turn.status, TurnStatus::Working | TurnStatus::Stopping)
                })
            {
                sleep(Duration::from_millis(200)).await;
            }
        })
        .await
        .expect("live Turn settled");
        sessions.push((mode, session));
    }
    let answered = calls.1.lock().unwrap().clone();
    for (mode, session) in &sessions {
        let saved = engine.detail(session).unwrap().session;
        let turn = saved.turns.last().unwrap();
        let tools: Vec<_> = saved
            .items
            .iter()
            .filter(|item| item.kind == bytebite_code_contracts::ItemKind::McpToolCall)
            .map(|item| {
                format!(
                    "{} {:?}",
                    item.text.chars().take(160).collect::<String>(),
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
            "LIVE codex {mode}: session {session} turn {:?} runtime {:?} requests {} answered-as-this-session {} tool items {tools:?} reply {reply:?}",
            turn.status,
            turn.runtime_mode,
            saved.requests.len(),
            answered.iter().filter(|caller| *caller == session).count(),
        );
        assert_eq!(turn.status, TurnStatus::Completed, "{mode}: {turn:?}");
        assert!(saved.requests.is_empty(), "{mode}: {:?}", saved.requests);
        assert!(answered.contains(session), "{mode}: answered {answered:?}");
    }
    endpoint.close();
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_optional_server_retries_the_same_native_fork() {
    let fixture = Fixture::new("agent-endpoint");
    fixture.ready().await;
    let source = fixture.start("source").await;
    assert_eq!(fixture.settled(&source, 0).await, TurnStatus::Completed);
    std::fs::write(fixture.control.join("refuse-agent-server"), "").unwrap();
    let receipt = fixture.engine.dispatch(Command::CreateFork {
        command_id: "fork".into(),
        session_id: source,
        turn_id: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let fork = receipt.session_id.unwrap();
    fixture.follow(&fork, "branch");
    assert_eq!(fixture.settled(&fork, 0).await, TurnStatus::Completed);
    assert_eq!(fixture.journal("conversation-fork").len(), 2);
    assert_eq!(fixture.journal("agent-server-refused").len(), 1);
    assert!(fixture.servers().last().unwrap().1.is_null());
    fixture.finish().await;
}

#[tokio::test]
async fn remote_start_from_legacy_workspace_write_requires_user_approval() {
    use bytebite_code_contracts::{
        RemoteAgentCall as Call, RemoteAgentReply as Reply, RemoteSendStatus,
    };

    let f = Fixture::new("agent-endpoint");
    f.ready().await;
    let source = f.start("original").await;
    assert_eq!(f.settled(&source, 0).await, TurnStatus::Completed);
    // Startup restores the next mode to Ask but preserves the historical Turn.
    let db = rusqlite::Connection::open(f._root.path().join("store/history.sqlite3")).unwrap();
    let view = || {
        f.engine.remote_call(
            "account/host/phone",
            "account",
            Call::SessionView {
                session_id: source.clone(),
            },
        )
    };
    for (old, interaction, next, allowed) in [
        ("unknown", "default", "manual", false),
        ("workspace-write", "default", "auto", false),
        ("workspace-write", "default", "full-access", false),
        ("workspace-write", "plan", "manual", false),
        ("workspace-write", "default", "manual", true),
    ] {
        let updated = db
            .execute(
                "UPDATE paging_turns SET header=json_set(header,
                '$.workModes.runtimeMode',?1,'$.workModes.interactionMode',?2)
             WHERE session_id=?3",
                rusqlite::params![old, interaction, source],
            )
            .unwrap();
        assert_eq!(updated, 1);
        let case = format!("{old}-{interaction}-{next}");
        let changed = f.engine.dispatch(Command::ConfigureWorkModes {
            command_id: format!("mode-{case}"),
            session_id: Some(source.clone()),
            expected_provider_instance: f.engine.detail(&source).unwrap().session.provider_instance,
            expected_draft_revision: None,
            modes: WorkModes {
                runtime_mode: next.into(),
                interaction_mode: InteractionMode::Default,
            },
        });
        assert!(changed.accepted, "{changed:?}");
        let Reply::SessionView {
            template, revision, ..
        } = view().await.unwrap()
        else {
            panic!()
        };
        assert_eq!(
            template.as_ref().map(|t| t.mode.as_str()),
            allowed.then_some("Ask"),
            "{case}"
        );
        let reply = f
            .engine
            .remote_call(
                "account/host/phone",
                "account",
                Call::Start {
                    harness_revision: None,
                    files: None,
                    session_id: source.clone(),
                    revision,
                    intent_id: case.clone(),
                    text: "new session".into(),
                    selection: None,
                },
            )
            .await
            .unwrap();
        if !allowed {
            assert!(
                matches!(
                    reply,
                    Reply::Receipt {
                        status: RemoteSendStatus::Refused,
                        ..
                    }
                ),
                "{case}"
            );
            continue;
        }
        let Reply::Receipt {
            status: RemoteSendStatus::Admitted,
            session_id: Some(created),
            ..
        } = reply
        else {
            panic!("remote start refused")
        };
        assert_eq!(f.settled(&created, 0).await, TurnStatus::Completed);
        assert_eq!(
            f.engine
                .read_session_control(&created)
                .unwrap()
                .latest_turn
                .unwrap()
                .work_modes
                .unwrap()
                .runtime_mode,
            "manual"
        );
    }
    f.finish().await;
}
