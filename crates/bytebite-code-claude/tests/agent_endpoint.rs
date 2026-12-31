//! The agent endpoint through a real Claude adapter (GEN-300): the scripted
//! Claude receives the server by `mcp_set_servers` and calls the app's real
//! endpoint from its own process with the header it was given.
use bytebite_code_agent_endpoint_conformance::{
    self as conformance, Fixture, ReceivedServer, Scripted, ScriptedAgent, answered_as, wait,
};
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_contracts::{Command, InteractionMode, RequestStatus, TurnStatus};
use bytebite_code_engine::Engine;
use bytebite_code_provider::Provider;
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

const SCRIPTED: Duration = Duration::from_secs(25);

/// The scripted `claude`.
struct Claude;

impl ScriptedAgent for Claude {
    const DEADLINE: Duration = SCRIPTED;
    const SELECTION: Option<(&'static str, Option<&'static str>)> = Some(("haiku", Some("medium")));

    fn stage(control: &Path, scenario: &str) -> PathBuf {
        StagedProvider::new(scripted_peer("bytebite-code-scripted-claude"))
            .variable("BYTEBITE_CODE_CLAUDE_CONTROL_DIR", control)
            .variable("BYTEBITE_CODE_CLAUDE_SCENARIO", scenario)
            .stage(control, "claude")
    }

    fn provider(executable: PathBuf) -> Arc<dyn Provider> {
        Arc::new(ClaudeProvider::new(executable))
    }

    fn servers(scripted: &Scripted<Self>) -> Vec<ReceivedServer> {
        scripted
            .journal("agent-servers.jsonl")
            .into_iter()
            .map(|row| ReceivedServer {
                process: row["pid"].as_u64().unwrap(),
                server: row["servers"]["bytebite-code"].clone(),
            })
            .collect()
    }

    fn token(server: &Value) -> String {
        server["headers"]["Authorization"]
            .as_str()
            .unwrap()
            .strip_prefix("Bearer ")
            .unwrap()
            .to_string()
    }

    fn calls(scripted: &Scripted<Self>) -> Vec<(u64, Result<String, u64>)> {
        scripted
            .journal("agent-calls.jsonl")
            .into_iter()
            .filter(|row| row["asked"] != true)
            .map(|row| (row["pid"].as_u64().unwrap(), answered_as(&row["reply"])))
            .collect()
    }

    /// Claude journals the entry it refuses like any other.
    fn refused_entries(scripted: &Scripted<Self>) -> usize {
        Self::servers(scripted).len()
    }

    /// It has no other entry, so every call it makes is with the refused one.
    fn refused_calls(scripted: &Scripted<Self>) -> Vec<Result<String, u64>> {
        let calls = Self::calls(scripted);
        calls.into_iter().map(|(_, answered)| answered).collect()
    }
}

#[tokio::test]
async fn each_session_calls_as_itself_in_every_mode_without_a_request() {
    let scripted = Scripted::<Claude>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let mut sessions = vec![];
    for (runtime_mode, interaction) in [
        ("manual", InteractionMode::Default),
        ("read-only", InteractionMode::Default),
        ("auto", InteractionMode::Default),
        ("full-access", InteractionMode::Default),
        ("manual", InteractionMode::Plan),
    ] {
        fixture.draft_ready().await;
        fixture.select_modes(runtime_mode, interaction);
        let session = fixture
            .start(&format!("{runtime_mode}-{interaction:?}"))
            .await;
        let status = fixture.settled(&session, 0).await;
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
    let servers = scripted.journal("agent-servers.jsonl");
    assert_eq!(servers.len(), sessions.len());
    let answered = Claude::calls(&scripted);
    assert_eq!(answered.len(), sessions.len());
    // Plan mode asked past the allowed-tools rule, as the live Claude Code
    // does; the adapter allowed the call without a Request.
    let asked: Vec<_> = scripted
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
        assert!(Claude::token(server).starts_with("bbc_"));
        assert_eq!(
            answered[index],
            (servers[index]["pid"].as_u64().unwrap(), Ok(session.clone()))
        );
    }
    let tokens: std::collections::BTreeSet<_> = servers
        .iter()
        .map(|row| Claude::token(&row["servers"]["bytebite-code"]))
        .collect();
    assert_eq!(tokens.len(), sessions.len());
    // The rule names tools only; neither arguments nor environment hold a credential.
    for launch in scripted.journal("launches.jsonl") {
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
    let scripted = Scripted::<Claude>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let session = conformance::a_reused_runtime_gets_no_new_credential(&scripted, &fixture).await;

    // The process is lost; the next Turn resumes the conversation in a new one.
    scripted.lose_process().await;
    conformance::a_cold_resume_gets_a_new_credential(&scripted, &fixture, &session).await;
    let second = Claude::servers(&scripted)[1].process;
    let resumed = scripted
        .journal("launches.jsonl")
        .into_iter()
        .find(|launch| launch["pid"].as_u64() == Some(second))
        .unwrap();
    assert!(
        resumed["arguments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|argument| argument == "--resume")
    );
    fixture.finish().await;
}

#[tokio::test]
async fn a_credential_claude_echoes_never_reaches_history_or_failure_detail() {
    conformance::an_echoed_credential_never_reaches_history::<Claude>().await;
}

/// In Plan, a background child of an earlier Turn asking for the app's tool
/// before the next Turn's `init` is not allowed by the adapter: that Turn's
/// mode and workspace are not verified yet (GEN-300, outside review item 7).
/// The Request expires with that Turn, and Claude is told so: the child gets a
/// denial and waits on nothing.
#[tokio::test]
async fn plan_allows_the_apps_tool_for_a_child_only_after_the_turn_is_verified() {
    let scripted = Scripted::<Claude>::new("subagents");
    for marker in ["child-before-init", "child-agent-tool-before-init"] {
        std::fs::write(scripted.control.join(marker), "").unwrap();
    }
    let fixture = scripted.ready().await;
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
    fixture.settled(&session, 0).await;
    // Turn 2: the background child asks for the app's tool before `init`.
    fixture.follow(&session, "next");
    fixture.settled(&session, 1).await;
    // The Turn's end denies it to Claude; an answer that never comes is a failure,
    // not a pass (it once was: the scripted peer had exited before reading it).
    wait(SCRIPTED, || {
        !scripted.journal("child-agent-tool.jsonl").is_empty()
    })
    .await;
    let answers: Vec<_> = scripted
        .journal("child-agent-tool.jsonl")
        .into_iter()
        .map(|response| response["response"]["behavior"].clone())
        .collect();
    assert_eq!(answers, [json!("deny")]);
    // It was shown as a normal approval of the child's instead, and expired with the Turn.
    let detail = fixture.engine.detail(&session).unwrap().session;
    assert!(
        detail.requests.iter().any(|request| request
            .subject
            .contains("bytebite-code.capabilities")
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
    let scripted = Scripted::<Claude>::new("agent-endpoint");
    scripted.refuse_server_entries();
    let fixture = scripted.ready().await;
    let session = fixture.start("first").await;
    conformance::a_refused_server_entry_costs_the_tools_not_the_turn(&scripted, &fixture, &session)
        .await;
    let process = Claude::servers(&scripted)[0].process;
    assert_eq!(Claude::calls(&scripted), [(process, Err(401))]);
    fixture.finish().await;
}

/// Stop right after the first message does not wait for Claude to answer the
/// handover of the app's agent tools (GEN-300, outside review item 2).
#[tokio::test]
async fn stop_does_not_wait_for_claude_to_answer_the_agent_tools() {
    let scripted = Scripted::<Claude>::new("agent-endpoint");
    std::fs::write(scripted.control.join("hold-agent-server"), "").unwrap();
    let fixture = scripted.ready().await;
    let session = fixture.start("first").await;
    wait(SCRIPTED, || {
        !scripted.journal("agent-servers.jsonl").is_empty()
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
    let status = fixture.settled(&session, 0).await;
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
    let fixture = Fixture::open(engine, SCRIPTED);
    fixture.ready(Claude::SELECTION).await;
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
    let answered = fixture.answered_callers();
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
