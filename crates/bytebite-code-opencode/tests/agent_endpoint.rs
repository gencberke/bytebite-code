//! The agent endpoint through a real OpenCode adapter (GEN-302 slice 7): the
//! scripted agent receives the server in `mcpServers` of `session/new` and
//! `session/load`, asks for the app's tools as OpenCode does under a user's
//! ask rule, and calls the app's real endpoint with the header it was given,
//! from its own process and, for a child session, from a process below it.
use bytebite_code_agent_endpoint_conformance::{
    self as conformance, ReceivedServer, Scripted, ScriptedAgent, acp_peer, answered_as, wait,
};
use bytebite_code_contracts::{Command, TurnStatus};
use bytebite_code_opencode::OpenCodeProvider;
use bytebite_code_provider::Provider;
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::time::Duration;

const FREE_MODEL: &str = "opencode/deepseek-v4.1-flash-free";
const SCRIPTED: Duration = Duration::from_secs(25);

/// The scripted `opencode`.
struct OpenCode;

impl ScriptedAgent for OpenCode {
    const DEADLINE: Duration = SCRIPTED;
    const SELECTION: Option<(&'static str, Option<&'static str>)> = Some((FREE_MODEL, None));

    fn stage(control: &Path, scenario: &str) -> PathBuf {
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_OPENCODE").map_or_else(
            || scripted_peer("bytebite-code-scripted-opencode"),
            PathBuf::from,
        );
        StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_OPENCODE_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_OPENCODE_CONTROL_DIR", control)
            .stage(control, "opencode")
    }

    fn provider(executable: PathBuf) -> Arc<dyn Provider> {
        Arc::new(OpenCodeProvider::new(executable))
    }

    fn servers(scripted: &Scripted<Self>) -> Vec<ReceivedServer> {
        let opened = acp_peer::opened(scripted);
        opened.into_iter().map(|(_, server)| server).collect()
    }

    fn token(server: &Value) -> String {
        acp_peer::token(server)
    }

    fn calls(scripted: &Scripted<Self>) -> Vec<(u64, Result<String, u64>)> {
        answered(scripted)
            .into_iter()
            .filter(|(by, ..)| by == "conversation")
            .map(|(_, pid, _, answered)| (pid, answered))
            .collect()
    }

    fn refused_entries(scripted: &Scripted<Self>) -> usize {
        acp_peer::refused_entries(scripted)
    }

    fn refused_calls(scripted: &Scripted<Self>) -> Vec<Result<String, u64>> {
        acp_peer::refused_calls(scripted)
    }
}

/// Each scripted call: who made it (the conversation or a child), the
/// process that made it and its parent, and the Session the endpoint
/// answered it as, or the HTTP status.
fn answered(scripted: &Scripted<OpenCode>) -> Vec<(String, u64, u64, Result<String, u64>)> {
    scripted
        .journal("agent-calls.jsonl")
        .into_iter()
        .map(|row| {
            (
                row["by"].as_str().unwrap_or_default().to_owned(),
                row["pid"].as_u64().unwrap(),
                row["parent"].as_u64().unwrap_or(0),
                answered_as(&row["reply"]),
            )
        })
        .collect()
}

/// The conversation and its child call the app's tools as the Session, the
/// child from a process below the runtime's root, as OpenCode's own server
/// below `opencode acp` would; the request OpenCode asks for each of the
/// app's tools is answered once with Allow once, and none is a Request.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_conversation_and_its_child_call_as_the_session_without_a_request() {
    let scripted = Scripted::<OpenCode>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Completed);
    assert_eq!(fixture.requests(&session), 0);
    let servers = acp_peer::opened(&scripted);
    assert_eq!(servers.len(), 1, "{servers:?}");
    let (
        method,
        ReceivedServer {
            process: root,
            server,
        },
    ) = &servers[0];
    assert_eq!(method, "session/new");
    assert_eq!(server["type"], "http");
    assert_eq!(server["url"], fixture.endpoint.url());
    assert!(acp_peer::token(server).starts_with("bbc_"));
    let answered = answered(&scripted);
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
        fixture.answered_callers(),
        [session.clone(), session.clone()]
    );
    // Every request for the app's tools got one answer, Allow once.
    let responses: Vec<_> = scripted
        .journal("received")
        .into_iter()
        .filter(|frame| frame.get("method").is_none() && frame["result"]["outcome"].is_object())
        .collect();
    assert_eq!(responses.len(), 13, "{responses:?}");
    let ids: std::collections::BTreeSet<_> = responses
        .iter()
        .map(|frame| frame["id"].to_string())
        .collect();
    assert_eq!(ids.len(), 13, "one answer per request");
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
    let scripted = Scripted::<OpenCode>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let session = conformance::a_reused_runtime_gets_no_new_credential(&scripted, &fixture).await;
    fixture.finish().await;

    // After a restart the conversation is loaded in a new process, with the
    // new endpoint's address and a new credential.
    let fixture = scripted.open();
    conformance::a_cold_resume_gets_a_new_credential(&scripted, &fixture, &session).await;
    assert_eq!(acp_peer::opened(&scripted)[1].0, "session/load");
    let last = answered(&scripted).pop().unwrap();
    assert_eq!(
        (last.1, last.3),
        (OpenCode::servers(&scripted)[1].process, Ok(session.clone()))
    );
    assert_eq!(fixture.requests(&session), 0);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_credential_opencode_echoes_never_reaches_history_or_failure_detail() {
    conformance::an_echoed_credential_never_reaches_history::<OpenCode>().await;
}

/// The app's tools are optional: when OpenCode refuses the conversation
/// request that carries their server, the conversation opens once more
/// without it, the Turn goes on, and the refused entry's credential is never
/// accepted (GEN-300).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_server_entry_costs_the_tools_not_the_turn() {
    let scripted = Scripted::<OpenCode>::new("agent-endpoint");
    scripted.refuse_server_entries();
    let fixture = scripted.ready().await;
    let session = fixture.start("first").await;
    conformance::a_refused_server_entry_costs_the_tools_not_the_turn(&scripted, &fixture, &session)
        .await;
    let (method, opened) = &acp_peer::opened(&scripted)[0];
    assert_eq!(method, "session/new");
    assert!(opened.server.is_null(), "{opened:?}");
    fixture.finish().await;
}

/// D-76: Stop with a child working closes the process. The credential is
/// withdrawn as the runtime's teardown begins, so the process, still its
/// root while it closes, is refused; the next Turn's `session/load` carries
/// a new credential, answered as the Session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_with_a_child_working_withdraws_the_credential_and_the_next_turn_gets_another() {
    let scripted = Scripted::<OpenCode>::new("agent-endpoint-stop");
    let fixture = scripted.ready().await;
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
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Interrupted);
    wait(SCRIPTED, || {
        !scripted.journal("closing-calls.jsonl").is_empty()
    })
    .await;
    let closing = scripted.journal("closing-calls.jsonl");
    let first = acp_peer::opened(&scripted)[0].1.process;
    assert_eq!(closing[0]["pid"], first);
    assert_eq!(closing[0]["reply"]["status"], 401, "{closing:?}");

    fixture.follow(&session, "again");
    assert_eq!(fixture.settled(&session, 1).await, TurnStatus::Completed);
    let servers = acp_peer::opened(&scripted);
    assert_eq!(servers.len(), 2);
    let (
        method,
        ReceivedServer {
            process: second,
            server,
        },
    ) = &servers[1];
    assert_ne!(*second, first);
    assert_eq!(method, "session/load");
    assert_ne!(
        acp_peer::token(&servers[0].1.server),
        acp_peer::token(server)
    );
    let answered = answered(&scripted);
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
