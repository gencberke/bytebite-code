//! An Antigravity Session through the engine: its history, the runtime it
//! keeps between Turns and the conversation it reopens after a restart.

use bytebite_code_antigravity::AntigravityProvider;
use bytebite_code_contracts::{Command, ItemKind, ModelSelection, TurnStatus};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, StagedProvider, scripted_peer,
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

struct Fixture {
    root: TempDir,
    workspace: PathBuf,
    control: PathBuf,
    executable: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        Self::with_scenario("text")
    }

    fn with_scenario(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let control = root.path().join("control");
        for path in [&workspace, &control] {
            fs::create_dir(path).unwrap();
        }
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_ANTIGRAVITY").map_or_else(
            || scripted_peer("bytebite-code-scripted-antigravity"),
            PathBuf::from,
        );
        let executable = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR", &control)
            .record(control.join("launches"), ' ', [LaunchField::Arguments])
            .stage(&control, "agy");
        Self {
            root,
            workspace,
            control,
            executable,
        }
    }

    fn open(&self) -> Engine {
        let registry = ProviderRegistry::new(
            "antigravity",
            Arc::new(AntigravityProvider::new(self.executable.clone())),
        )
        .unwrap();
        Engine::open_with_registry(
            self.workspace.clone(),
            registry,
            self.root.path().join("store"),
        )
    }

    /// The frames the peer received from the app, in order.
    fn received(&self) -> Vec<serde_json::Value> {
        fs::read_to_string(self.control.join("received"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn acp_launches(&self) -> usize {
        fs::read_to_string(self.control.join("launches"))
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "acp")
            .count()
    }
}

async fn wait(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(25), async {
        while !condition() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("engine fixture deadline");
}

async fn wait_turn(engine: &Engine, session: &str, count: usize) {
    wait(|| {
        engine.detail(session).is_ok_and(|detail| {
            detail.session.turns.len() == count
                && !detail.session.turns[count - 1].status.is_active()
        })
    })
    .await;
}

fn follow(engine: &Engine, session: &str, id: &str) {
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: id.into(),
        session_id: session.into(),
        text: "follow-up message".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

/// The assistant replies of a Session, in order.
fn replies(engine: &Engine, session: &str) -> Vec<String> {
    engine
        .detail(session)
        .unwrap()
        .session
        .items
        .into_iter()
        .filter(|item| item.kind == ItemKind::AssistantMessage)
        .map(|item| item.text)
        .collect()
}

async fn first_turn(fixture: &Fixture) -> (Engine, String) {
    let engine = fixture.open();
    engine.start_provider_checks();
    wait(|| engine.snapshot().draft.is_some_and(|setup| !setup.checking)).await;
    let setup = engine.snapshot().draft.unwrap();
    assert!(setup.selection.is_some(), "setup failed: {setup:?}");
    let configured = engine.dispatch(Command::Configure {
        command_id: "select-model".into(),
        workspace: fixture.workspace.to_string_lossy().into_owned(),
        model: Some("scripted-model".into()),
        effort: Some("medium".into()),
        project_id: None,
    });
    assert!(configured.accepted, "{configured:?}");

    let started = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first message".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    wait_turn(&engine, &session, 1).await;
    (engine, session)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_opens_only_at_the_latest_turn_and_prompts_the_new_session() {
    let fixture = Fixture::new();
    let (engine, source) = first_turn(&fixture).await;
    follow(&engine, &source, "second");
    wait_turn(&engine, &source, 2).await;
    let original = engine.detail(&source).unwrap().session;
    let create = |index: usize| {
        engine.dispatch(Command::CreateFork {
            command_id: format!("fork-{index}"),
            session_id: source.clone(),
            turn_id: Some(original.turns[index].id.clone()),
        })
    };
    assert!(!create(0).accepted);
    let fork = create(1).session_id.unwrap();
    follow(&engine, &fork, "branch");
    wait_turn(&engine, &fork, 1).await;
    assert_eq!(replies(&engine, &fork), ["Independent answer."]);
    assert_eq!(
        engine
            .detail(&fork)
            .unwrap()
            .session
            .provider_conversation_reference
            .as_deref(),
        Some("forked-session")
    );
    assert_eq!(
        fixture
            .received()
            .iter()
            .filter(|f| f["method"] == "session/fork")
            .count(),
        1
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_keeps_its_runtime_between_turns_and_reopens_its_conversation() {
    let fixture = Fixture::new();
    let (engine, session) = first_turn(&fixture).await;
    let first = engine.detail(&session).unwrap().session;
    assert_eq!(
        first.turns[0].status,
        TurnStatus::Completed,
        "{:?}",
        first.turns[0].error
    );
    assert_eq!(
        first.turns[0].resolved_model.as_deref(),
        Some("scripted-model")
    );
    assert_eq!(
        first.provider_conversation_reference.as_deref(),
        Some("scripted-session-1")
    );
    assert_eq!(replies(&engine, &session), ["Hello, Turn 1."]);

    // A follow-up with another thinking level changes one setting on the same process.
    let check = engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == "antigravity")
        .unwrap();
    let adjusted = engine.dispatch(Command::ConfigureSessionModel {
        command_id: "raise-thinking".into(),
        session_id: session.clone(),
        expected_provider_instance: "antigravity".into(),
        expected_catalog_revision: check.catalog_revision.unwrap(),
        model_selection: ModelSelection {
            provider: "Antigravity".into(),
            model: "scripted-model".into(),
            effort: Some("high".into()),
        },
    });
    assert!(adjusted.accepted, "{adjusted:?}");
    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    let second = engine.detail(&session).unwrap().session;
    assert_eq!(
        second.turns[1].status,
        TurnStatus::Completed,
        "{:?}",
        second.turns[1].error
    );
    assert_eq!(
        replies(&engine, &session),
        ["Hello, Turn 1.", "Hello, Turn 2."]
    );
    assert_eq!(fixture.acp_launches(), 1);
    let settings: Vec<_> = fixture
        .received()
        .iter()
        .filter(|frame| frame["method"] == "session/set_config_option")
        .map(|frame| {
            format!(
                "{}={}",
                frame["params"]["configId"].as_str().unwrap(),
                frame["params"]["value"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        settings,
        [
            "model=scripted-model",
            "thought_level=medium",
            "thought_level=high"
        ]
    );
    engine.shutdown().await;
    drop(engine);

    // After a restart the saved conversation is loaded, not replaced or replayed.
    let engine = fixture.open();
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    follow(&engine, &session, "third");
    wait_turn(&engine, &session, 3).await;
    let restored = engine.detail(&session).unwrap().session;
    assert_eq!(
        restored.turns[2].status,
        TurnStatus::Completed,
        "{:?}",
        restored.turns[2].error
    );
    assert_eq!(
        restored.provider_conversation_reference.as_deref(),
        Some("scripted-session-1")
    );
    assert_eq!(
        replies(&engine, &session),
        ["Hello, Turn 1.", "Hello, Turn 2.", "Resumed. Turn 1."]
    );
    assert!(
        restored
            .items
            .iter()
            .all(|item| !item.text.contains("REPLAYED")),
        "replayed history was written as new history"
    );
    assert_eq!(fixture.acp_launches(), 2);
    let received = fixture.received();
    let methods: Vec<_> = received
        .iter()
        .filter_map(|frame| frame["method"].as_str())
        .collect();
    assert_eq!(
        methods
            .iter()
            .filter(|method| **method == "session/new")
            .count(),
        1
    );
    let load = received
        .iter()
        .find(|frame| frame["method"] == "session/load")
        .expect("the restarted runtime loads the conversation");
    assert_eq!(load["params"]["sessionId"], "scripted-session-1");
    engine.shutdown().await;
}

/// GEN-68: an `invoke_subagent` launch is a child of the parent's Turn, not a tool row. The
/// child's prefixed calls and its permission request are its own, and it ends with the Turn
/// because agy reports no end of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_invoked_subagent_is_a_child_that_ends_with_its_turn() {
    use bytebite_code_contracts::{SubagentFact, SubagentState};

    let fixture = Fixture::with_scenario("subagents");
    let engine = fixture.open();
    assert!(
        engine
            .dispatch(Command::SaveSetting {
                command_id: "use-auto".into(),
                setting: bytebite_code_contracts::Setting {
                    key: "general.defaultRuntimeMode".into(),
                    value: serde_json::json!("auto")
                },
            })
            .accepted
    );
    engine.start_provider_checks();
    wait(|| engine.snapshot().draft.is_some_and(|setup| !setup.checking)).await;
    let configured = engine.dispatch(Command::Configure {
        command_id: "select-model".into(),
        workspace: fixture.workspace.to_string_lossy().into_owned(),
        model: Some("scripted-model".into()),
        effort: Some("medium".into()),
        project_id: None,
    });
    assert!(configured.accepted, "{configured:?}");
    let started = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first message".into(),
        expected_draft_revision: None,
    });
    let session = started.session_id.unwrap();
    let control = || engine.read_session_control(&session).unwrap();
    wait(|| control().pending_requests.len() == 1).await;
    let child = || {
        engine
            .detail(&session)
            .unwrap()
            .session
            .items
            .into_iter()
            .find(|item| item.kind == ItemKind::Subagent)
            .unwrap()
    };
    let running = child();
    let subagent = running.subagent.clone().unwrap();
    assert_eq!(subagent.title, "Researcher");
    assert_eq!(subagent.brief.as_deref(), Some("Map the pause tests."));
    assert_eq!(
        subagent.state,
        SubagentState::Running,
        "the launch's completion is not the child's"
    );
    assert_eq!(
        subagent.unreported,
        [SubagentFact::Messages, SubagentFact::Outcome]
    );
    let request = control().pending_requests[0].clone();
    assert_eq!(request.child_item_id.as_deref(), Some(running.id.as_str()));
    let answer = engine.dispatch(Command::AnswerRequest {
        command_id: "allow-child".into(),
        session_id: session.clone(),
        request_id: request.id.clone(),
        option_id: "allow".into(),
    });
    assert!(answer.accepted, "{answer:?}");
    wait_turn(&engine, &session, 1).await;
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.turns[0].status, TurnStatus::Completed);
    let ended = child();
    assert_eq!(ended.subagent.as_ref().unwrap().state, SubagentState::Ended);
    assert!(
        !ended.subagent.as_ref().unwrap().background,
        "an ended child is no background work"
    );
    let tools: Vec<_> = saved
        .items
        .iter()
        .filter(|item| item.work.is_some())
        .map(|item| item.child_item_id.as_deref())
        .collect();
    assert_eq!(
        tools,
        [Some(running.id.as_str()); 2],
        "the launch is no tool row; the child's calls are its own"
    );
    assert_eq!(replies(&engine, &session), ["The researcher is done."]);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_resumes_only_the_last_confirmed_matching_question() {
    use bytebite_code_contracts::{DashboardQuery, TitleModelSelection};
    use serde_json::{Value, json};
    let fixture = Fixture::with_scenario("dashboard");
    let engine = fixture.open();
    engine.start_provider_checks();
    wait(|| engine.snapshot().draft.is_some_and(|setup| !setup.checking)).await;
    let ask = |id: &str, previous: Option<&str>, question: &str, history: Value, notes: Value| {
        let input = json!({
            "task": "ask", "projects": [], "notes": notes, "history": history, "question": question
        });
        DashboardQuery {
            request_id: id.into(),
            previous_request_id: previous.map(str::to_owned),
            selection: TitleModelSelection {
                provider_instance: "antigravity".into(),
                model: "scripted-model".into(),
                effort: Some("medium".into()),
            },
            input: input.to_string(),
        }
    };
    let calls = || {
        fs::read_to_string(fixture.control.join("dashboard.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    let mut history = vec![];
    let mut previous = None;
    for id in ["a", "b", "c", "d", "e", "f"] {
        let question = if id == "a" { "Name?" } else { "Color?" };
        let answer = engine
            .dashboard_request(ask(id, previous, question, json!(history), json!(["plum"])))
            .await
            .unwrap()
            .answer;
        history.push(json!({"question":question, "answer":answer}));
        previous = Some(id);
    }
    let stopped = ask(
        "g",
        previous,
        "Hold this question",
        json!(history),
        json!(["plum"]),
    );
    let running = tokio::spawn({
        let engine = engine.clone();
        async move { engine.dashboard_request(stopped).await }
    });
    wait(|| {
        fs::read_to_string(fixture.control.join("dashboard.jsonl"))
            .unwrap_or_default()
            .matches('\n')
            .count()
            == 7
    })
    .await;
    engine.cancel_dashboard_request("g").unwrap();
    assert!(running.await.unwrap().is_err());
    engine
        .dashboard_request(ask(
            "retry",
            previous,
            "Retry?",
            json!(history),
            json!(["plum"]),
        ))
        .await
        .unwrap();
    engine
        .dashboard_request(ask("new", None, "Name?", json!([]), json!(["plum"])))
        .await
        .unwrap();
    engine
        .dashboard_request(ask(
            "edited",
            Some("new"),
            "Without notes?",
            json!([{"question":"Name?", "answer":"Scripted Antigravity answer"}]),
            json!([]),
        ))
        .await
        .unwrap();
    let records = calls();
    assert_eq!(records.len(), 10);
    for (i, record) in records.iter().enumerate() {
        let args = record["args"].as_array().unwrap();
        let resumed = args.contains(&json!("--conversation"));
        assert_eq!(resumed, matches!(i, 1..=6));
        assert_ne!(record["cwd"], json!(fixture.workspace));
        assert!(!args.contains(&json!("--dangerously-skip-permissions")));
        assert!(args.iter().any(|v| {
            v.as_str()
                .is_some_and(|s| s.contains("command(*)") && s.contains("mcp(*)"))
        }));
        if resumed {
            assert_eq!(record["cwd"], records[0]["cwd"]);
            assert!(record["payload"].get("history").is_none());
            assert!(record["payload"].get("notes").is_none());
        }
    }
    assert_eq!(records[1]["payload"]["question"], "Color?");
    assert_eq!(
        records[7]["payload"]["history"].as_array().unwrap().len(),
        6
    );
    assert_eq!(fixture.acp_launches(), 0);
    engine.shutdown().await;
}
