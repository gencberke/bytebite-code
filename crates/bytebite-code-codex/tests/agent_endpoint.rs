//! The agent endpoint through a real Codex adapter (GEN-300): the scripted
//! Codex receives the server entry on its thread's configuration and calls
//! the app's real endpoint from its own process with the header it was given.
use bytebite_code_agent_endpoint_conformance::{
    self as conformance, Fixture, ReceivedServer, Scripted, ScriptedAgent, answered_as,
};
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, InteractionMode, TurnStatus, WorkModes};
use bytebite_code_engine::Engine;
use bytebite_code_provider::Provider;
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

const SCRIPTED: Duration = Duration::from_secs(10);

/// The scripted `codex`.
struct Codex;

impl ScriptedAgent for Codex {
    const DEADLINE: Duration = SCRIPTED;
    const SELECTION: Option<(&'static str, Option<&'static str>)> = None;

    fn stage(control: &Path, scenario: &str) -> PathBuf {
        StagedProvider::new(scripted_peer("bytebite-code-scripted-codex"))
            .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", control)
            .stage(control, "codex")
    }

    fn provider(executable: PathBuf) -> Arc<dyn Provider> {
        Arc::new(CodexProvider::new(executable))
    }

    fn servers(scripted: &Scripted<Self>) -> Vec<ReceivedServer> {
        journal(scripted, "agent-server")
            .into_iter()
            .map(|row| ReceivedServer {
                process: row["pid"].as_u64().unwrap(),
                server: row["value"]["server"].clone(),
            })
            .collect()
    }

    fn token(server: &Value) -> String {
        server["http_headers"]["Authorization"]
            .as_str()
            .unwrap()
            .strip_prefix("Bearer ")
            .unwrap()
            .to_string()
    }

    fn calls(scripted: &Scripted<Self>) -> Vec<(u64, Result<String, u64>)> {
        journal(scripted, "agent-call")
            .into_iter()
            .map(|row| {
                let answered = answered_as(&row["value"]["reply"]);
                (row["pid"].as_u64().unwrap(), answered)
            })
            .collect()
    }

    fn refused_entries(scripted: &Scripted<Self>) -> usize {
        journal(scripted, "agent-server-refused").len()
    }

    fn refused_calls(scripted: &Scripted<Self>) -> Vec<Result<String, u64>> {
        journal(scripted, "refused-server-call")
            .iter()
            .map(|row| answered_as(&row["value"]["reply"]))
            .collect()
    }
}

/// The rows of one stage in the peer's single journal.
fn journal(scripted: &Scripted<Codex>, stage: &str) -> Vec<Value> {
    let mut rows = scripted.journal("peer.jsonl");
    rows.retain(|row| row["stage"] == stage);
    rows
}

/// Each call the peer made: the thread whose header it used and the
/// Session the endpoint answered as, or the HTTP status when refused.
fn thread_calls(scripted: &Scripted<Codex>) -> Vec<(String, Result<String, u64>)> {
    journal(scripted, "agent-call")
        .into_iter()
        .map(|row| {
            (
                row["value"]["thread"].as_str().unwrap().to_string(),
                answered_as(&row["value"]["reply"]),
            )
        })
        .collect()
}

fn thread_of(fixture: &Fixture, session: &str) -> String {
    let saved = fixture.engine.detail(session).unwrap().session;
    saved.provider_conversation_reference.unwrap()
}

/// The spec's entry: the endpoint's address, this attachment's header, and
/// approval of its tools, set as one key so the user's servers stay.
fn assert_server_entry(server: &Value, url: &str) {
    assert_eq!(server["url"], url);
    assert_eq!(server["default_tools_approval_mode"], "approve");
    let token = Codex::token(server);
    assert!(token.starts_with("bbc_") && token.len() == 47, "{server}");
}

fn assert_no_credential_in_launches(scripted: &Scripted<Codex>) {
    let launches = journal(scripted, "spawned");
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

#[tokio::test]
async fn two_sessions_on_one_codex_process_each_call_as_themselves_until_released() {
    let scripted = Scripted::<Codex>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let first = fixture.start("first").await;
    assert_eq!(fixture.settled(&first, 0).await, TurnStatus::Completed);
    let second = fixture.start("second").await;
    assert_eq!(fixture.settled(&second, 0).await, TurnStatus::Completed);
    let (first_thread, second_thread) = (thread_of(&fixture, &first), thread_of(&fixture, &second));

    // One process, two threads, each with its own entry and credential.
    let servers = Codex::servers(&scripted);
    assert_eq!(servers.len(), 2);
    let process = servers[0].process;
    assert_eq!(servers[1].process, process);
    for ReceivedServer { server, .. } in &servers {
        assert_server_entry(server, fixture.endpoint.url());
    }
    assert_ne!(
        Codex::token(&servers[0].server),
        Codex::token(&servers[1].server)
    );
    assert_no_credential_in_launches(&scripted);
    assert_eq!(
        thread_calls(&scripted),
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
    assert!(
        Codex::calls(&scripted)
            .iter()
            .all(|(pid, _)| *pid == process)
    );
    assert_eq!(
        thread_calls(&scripted)[3..],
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
    let scripted = Scripted::<Codex>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let mut sessions = vec![];
    for mode in ["read-only", "manual", "auto", "full-access"] {
        fixture.draft_ready().await;
        fixture.select_modes(mode, InteractionMode::Default);
        let session = fixture.start(mode).await;
        assert_eq!(
            fixture.settled(&session, 0).await,
            TurnStatus::Completed,
            "{mode}"
        );
        sessions.push(session);
    }
    assert!(journal(&scripted, "agent-approval-asked").is_empty());
    let snapshot = fixture.engine.snapshot();
    for session in &sessions {
        let saved = snapshot
            .sessions
            .iter()
            .find(|saved| &saved.id == session)
            .unwrap();
        assert!(saved.requests.is_empty(), "{:?}", saved.requests);
        let thread = thread_of(&fixture, session);
        assert!(
            thread_calls(&scripted).contains(&(thread, Ok(session.clone()))),
            "{:?}",
            thread_calls(&scripted)
        );
    }
    fixture.finish().await;
}

#[tokio::test]
async fn crossing_read_only_reopens_the_thread_with_new_permissions_on_the_same_process() {
    let scripted = Scripted::<Codex>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    fixture.select_modes("full-access", InteractionMode::Default);
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Completed);
    let thread = thread_of(&fixture, &session);
    let process = Codex::servers(&scripted)[0].process;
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
        assert_eq!(thread_of(&fixture, &session), thread);
    }
    let resumes: Vec<_> = journal(&scripted, "received")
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
    let servers = Codex::servers(&scripted);
    assert_eq!(servers.len(), 3);
    assert!(servers.iter().all(|server| server.process == process));
    assert!(
        servers
            .windows(2)
            .all(|pair| Codex::token(&pair[0].server) != Codex::token(&pair[1].server))
    );
    fixture.finish().await;
}

#[tokio::test]
async fn a_cold_resume_gets_a_new_credential_and_a_reused_attachment_none() {
    let scripted = Scripted::<Codex>::new("agent-endpoint");
    let fixture = scripted.ready().await;
    let session = conformance::a_reused_runtime_gets_no_new_credential(&scripted, &fixture).await;
    let thread = thread_of(&fixture, &session);

    // The process is lost; the next Turn resumes the thread in a new one.
    scripted.lose_process().await;
    conformance::a_cold_resume_gets_a_new_credential(&scripted, &fixture, &session).await;
    assert!(
        journal(&scripted, "received")
            .iter()
            .any(|row| row["value"]["method"] == "thread/resume"
                && row["value"]["params"]["threadId"] == thread)
    );
    assert_server_entry(&Codex::servers(&scripted)[1].server, fixture.endpoint.url());
    let call = (thread, Ok(session));
    assert_eq!(
        thread_calls(&scripted)[..3],
        [call.clone(), call.clone(), call]
    );
    assert_no_credential_in_launches(&scripted);
    fixture.finish().await;
}

#[tokio::test]
async fn a_credential_codex_echoes_never_reaches_history_or_failure_detail() {
    conformance::an_echoed_credential_never_reaches_history::<Codex>().await;
}

/// The app's tools are optional: when Codex refuses the request that carries
/// their server, the conversation opens once more without it, the Turn goes
/// on, and the refused entry's credential is never accepted (GEN-300).
#[tokio::test]
async fn a_refused_server_entry_costs_the_tools_not_the_turn() {
    let scripted = Scripted::<Codex>::new("agent-endpoint");
    scripted.refuse_server_entries();
    let fixture = scripted.ready().await;
    let session = fixture.start("first").await;
    conformance::a_refused_server_entry_costs_the_tools_not_the_turn(&scripted, &fixture, &session)
        .await;
    // The second request carried no entry and opened the conversation.
    let opened = &Codex::servers(&scripted)[0];
    assert!(opened.server.is_null(), "{opened:?}");
    fixture.finish().await;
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
    let fixture = Fixture::open(engine.clone(), SCRIPTED);
    engine.start_provider_checks();
    let configured = engine.dispatch(Command::Configure {
        project_id: None,
        command_id: "live-model".into(),
        workspace: workspace.to_string_lossy().into(),
        model: Some("gpt-6-luna".into()),
        effort: Some("medium".into()),
        modes: vec![],
        provider_instance: None,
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
    let answered = fixture.answered_callers();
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
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_optional_server_retries_the_same_native_fork() {
    let scripted = Scripted::<Codex>::new("agent-endpoint");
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
    assert_eq!(journal(&scripted, "conversation-fork").len(), 2);
    assert_eq!(journal(&scripted, "agent-server-refused").len(), 1);
    assert!(Codex::servers(&scripted).last().unwrap().server.is_null());
    fixture.finish().await;
}

#[tokio::test]
async fn remote_start_from_legacy_workspace_write_requires_user_approval() {
    use bytebite_code_contracts::{
        RemoteAgentCall as Call, RemoteAgentReply as Reply, RemoteSendStatus,
    };

    let scripted = Scripted::<Codex>::new("agent-endpoint");
    let f = scripted.ready().await;
    let source = f.start("original").await;
    assert_eq!(f.settled(&source, 0).await, TurnStatus::Completed);
    // Startup restores the next mode to Ask but preserves the historical Turn.
    let db =
        rusqlite::Connection::open(scripted.root.path().join("store/history.sqlite3")).unwrap();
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
