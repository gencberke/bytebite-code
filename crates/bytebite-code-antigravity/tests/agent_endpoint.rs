//! The agent endpoint through a real Antigravity adapter (GEN-300): the
//! scripted agent receives the server in `mcpServers` of `session/new` and
//! `session/load`, asks for the app's tool as Antigravity does, and calls the
//! app's real endpoint from its own process with the header it was given.
use bytebite_code_agent_endpoint_conformance::{
    self as conformance, Fixture, ReceivedServer, Scripted, ScriptedAgent, acp_peer, answered_as,
    wait,
};
use bytebite_code_antigravity::AntigravityProvider;
use bytebite_code_contracts::{Command, InteractionMode, ItemKind, TurnStatus};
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

/// The scripted `agy`.
struct Antigravity;

impl ScriptedAgent for Antigravity {
    const DEADLINE: Duration = SCRIPTED;
    const SELECTION: Option<(&'static str, Option<&'static str>)> =
        Some(("scripted-model", Some("medium")));

    fn stage(control: &Path, scenario: &str) -> PathBuf {
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_ANTIGRAVITY").map_or_else(
            || scripted_peer("bytebite-code-scripted-antigravity"),
            PathBuf::from,
        );
        StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR", control)
            .stage(control, "agy")
    }

    fn provider(executable: PathBuf) -> Arc<dyn Provider> {
        Arc::new(AntigravityProvider::new(executable))
    }

    fn servers(scripted: &Scripted<Self>) -> Vec<ReceivedServer> {
        let opened = acp_peer::opened(scripted);
        opened.into_iter().map(|(_, server)| server).collect()
    }

    fn token(server: &Value) -> String {
        acp_peer::token(server)
    }

    fn calls(scripted: &Scripted<Self>) -> Vec<(u64, Result<String, u64>)> {
        scripted
            .journal("agent-calls.jsonl")
            .into_iter()
            .map(|row| (row["pid"].as_u64().unwrap(), answered_as(&row["reply"])))
            .collect()
    }

    fn refused_entries(scripted: &Scripted<Self>) -> usize {
        acp_peer::refused_entries(scripted)
    }

    fn refused_calls(scripted: &Scripted<Self>) -> Vec<Result<String, u64>> {
        acp_peer::refused_calls(scripted)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_session_calls_as_itself_in_every_mode_without_a_request() {
    let scripted = Scripted::<Antigravity>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let mut sessions = vec![];
    for (runtime_mode, interaction) in [
        ("manual", InteractionMode::Default),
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
    // shape, in `session/new`, and the endpoint answered it as that Session.
    let servers = acp_peer::opened(&scripted);
    assert_eq!(servers.len(), 4);
    let answered = Antigravity::calls(&scripted);
    assert_eq!(answered.len(), 4);
    for (index, session) in sessions.iter().enumerate() {
        let (method, ReceivedServer { process, server }) = &servers[index];
        assert_eq!(method, "session/new");
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], fixture.endpoint.url());
        assert!(acp_peer::token(server).starts_with("bbc_"));
        assert_eq!(answered[index], (*process, Ok(session.clone())));
    }
    let tokens: std::collections::BTreeSet<_> = servers
        .iter()
        .map(|(_, opened)| acp_peer::token(&opened.server))
        .collect();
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
    let scripted = Scripted::<Antigravity>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let session = conformance::a_reused_runtime_gets_no_new_credential(&scripted, &fixture).await;
    fixture.finish().await;

    // After a restart the conversation is loaded in a new process, with the
    // new endpoint's address and a new credential.
    let fixture = scripted.open();
    conformance::a_cold_resume_gets_a_new_credential(&scripted, &fixture, &session).await;
    assert_eq!(acp_peer::opened(&scripted)[1].0, "session/load");
    for entry in scripted.journal("agent-servers.jsonl") {
        assert!(
            entry["instructions"]
                .as_str()
                .unwrap()
                .contains("`update_progress`")
        );
    }
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_credential_antigravity_echoes_never_reaches_history_or_failure_detail() {
    conformance::an_echoed_credential_never_reaches_history::<Antigravity>().await;
}

/// The app's tools are optional: when Antigravity refuses the session request
/// that carries their server, the conversation opens once more without it,
/// the Turn goes on, and the refused entry's credential is never accepted
/// (GEN-300). The same holds for `session/load`, which takes the same path.
#[tokio::test]
async fn a_refused_server_entry_costs_the_tools_not_the_turn() {
    let scripted = Scripted::<Antigravity>::new("agent-endpoint");
    scripted.refuse_server_entries();
    let fixture = scripted.ready().await;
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
    conformance::a_refused_server_entry_costs_the_tools_not_the_turn(&scripted, &fixture, &session)
        .await;
    let (method, opened) = &acp_peer::opened(&scripted)[0];
    assert_eq!(method, "session/new");
    assert!(opened.server.is_null(), "{opened:?}");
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
    let engine = Engine::open(workspace, Arc::new(provider), root.path().join("store"));
    let fixture = Fixture::open(engine, SCRIPTED);
    fixture
        .ready(Some(("gemini-4-hydrogen", Some("low"))))
        .await;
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
    let answered = fixture.answered_callers();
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
    let scripted = Scripted::<Antigravity>::new("text");
    let fixture = scripted.ready().await;
    let source = fixture.start("source").await;
    assert_eq!(fixture.settled(&source, 0).await, TurnStatus::Completed);
    scripted.refuse_server_entries();
    let receipt = fixture.engine.dispatch(Command::CreateFork {
        command_id: "fork".into(),
        session_id: source,
        turn_id: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let fork = receipt.session_id.unwrap();
    fixture.follow(&fork, "branch");
    assert_eq!(fixture.settled(&fork, 0).await, TurnStatus::Completed);
    assert_eq!(scripted.journal("agent-servers-refused.jsonl").len(), 1);
    let servers = acp_peer::opened(&scripted);
    let (method, opened) = servers.last().unwrap();
    assert_eq!(method, "session/fork");
    assert!(opened.server.is_null(), "{servers:?}");
    fixture.finish().await;
}
