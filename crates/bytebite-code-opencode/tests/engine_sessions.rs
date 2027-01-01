//! An OpenCode Session through the engine: the runtime it keeps between
//! Turns, the conversation it reopens after a restart or a Stop that closed
//! its process, its permission modes, and Requests that end with a Stop.

use bytebite_code_contracts::{
    Command, InteractionMode, ItemKind, RequestStatus, TurnStatus, TurnUsageCoverage,
    TurnUsageSource, WorkModes, WorkStatus,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_opencode::OpenCodeProvider;
use bytebite_code_provider_test_support::{
    liveness::process_exists,
    staged_provider::{LaunchField, StagedProvider, scripted_peer},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

const FREE_MODEL: &str = "opencode/deepseek-v4.1-flash-free";

struct Fixture {
    root: TempDir,
    workspace: PathBuf,
    control: PathBuf,
    executable: PathBuf,
}

impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let control = root.path().join("control");
        for path in [&workspace, &control] {
            fs::create_dir(path).unwrap();
        }
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_OPENCODE").map_or_else(
            || scripted_peer("bytebite-code-scripted-opencode"),
            PathBuf::from,
        );
        let executable = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_OPENCODE_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_OPENCODE_CONTROL_DIR", &control)
            .record(control.join("launches"), ' ', [LaunchField::Arguments])
            .record(
                control.join("launch-folders"),
                '\t',
                [LaunchField::WorkingFolder, LaunchField::Arguments],
            )
            .stage(&control, "opencode");
        Self {
            root,
            workspace,
            control,
            executable,
        }
    }

    fn open(&self) -> Engine {
        let registry = ProviderRegistry::new(
            "opencode",
            Arc::new(OpenCodeProvider::new(self.executable.clone())),
        )
        .unwrap();
        Engine::open_with_registry(
            self.workspace.clone(),
            registry,
            self.root.path().join("store"),
        )
    }

    /// The engine as the desktop opens it, which can make worktrees, with
    /// no initial target.
    fn open_with_worktrees(&self) -> Engine {
        self.open_desktop(PathBuf::new())
    }

    fn open_desktop(&self, workspace: PathBuf) -> Engine {
        let registry = ProviderRegistry::new(
            "opencode",
            Arc::new(OpenCodeProvider::new(self.executable.clone())),
        )
        .unwrap();
        Engine::open_with_managed_workspaces(workspace, registry, self.root.path().join("store"))
    }

    /// The folder each `opencode acp` process was started in, in order.
    fn acp_folders(&self) -> Vec<PathBuf> {
        fs::read_to_string(self.control.join("launch-folders"))
            .unwrap_or_default()
            .lines()
            // Canonical, as `pwd -P` gives it on Unix.
            .filter_map(|line| line.strip_suffix("\tacp"))
            .map(|folder| PathBuf::from(folder).canonicalize().unwrap())
            .collect()
    }

    /// The frames the peer received from the app, in order.
    fn received(&self) -> Vec<serde_json::Value> {
        fs::read_to_string(self.control.join("received"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Each `acp` launch's process id, in order.
    fn acp_launches(&self) -> Vec<u64> {
        fs::read_to_string(self.control.join("launches.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let launch: serde_json::Value = serde_json::from_str(line).unwrap();
                launch["pid"].as_u64().unwrap()
            })
            .collect()
    }

    fn methods(&self) -> Vec<String> {
        self.received()
            .iter()
            .filter_map(|frame| frame["method"].as_str().map(str::to_owned))
            .collect()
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn passive_checks_reuse_one_opencode_project_across_restarts() {
    let fixture = Fixture::new("text");
    for _ in 0..2 {
        let engine = fixture.open_with_worktrees();
        engine.start_provider_checks();
        wait(|| {
            engine
                .subscribe()
                .snapshot
                .provider_checks
                .iter()
                .any(|check| !check.checking && check.availability.is_some())
        })
        .await;
        engine.shutdown().await;
    }
    let launches = fs::read_to_string(fixture.control.join("launch-folders")).unwrap();
    let folders: Vec<_> = launches
        .lines()
        .filter_map(|line| line.strip_suffix("\t--standalone models"))
        .collect();
    assert_eq!(folders.len(), 2, "{launches}");
    assert_eq!(folders[0], folders[1]);
}

/// Check the provider and choose the free model, which offers no effort
/// until a Session reports one (GEN-302 slice 5).
async fn configured(engine: &Engine, workspace: &Path) {
    engine.start_provider_checks();
    wait(|| engine.snapshot().draft.is_some_and(|setup| !setup.checking)).await;
    let setup = engine.snapshot().draft.unwrap();
    assert!(setup.selection.is_some(), "setup failed: {setup:?}");
    let configured = engine.dispatch(Command::Configure {
        command_id: "select-model".into(),
        workspace: workspace.to_string_lossy().into_owned(),
        model: Some(FREE_MODEL.into()),
        effort: None,
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(configured.accepted, "{configured:?}");
}

fn start(engine: &Engine) -> String {
    start_with(engine, "first", "first message")
}

fn start_with(engine: &Engine, id: &str, text: &str) -> String {
    let started = engine.dispatch(Command::StartSession {
        command_id: id.into(),
        text: text.into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    started.session_id.unwrap()
}

/// Whether the process `pid` still runs.
fn running(pid: u64) -> bool {
    process_exists(pid as u32)
}

/// The background tasks that carry the Session's children.
fn agent_tasks(engine: &Engine, session: &str) -> Vec<bytebite_code_contracts::BackgroundTask> {
    engine
        .read_background_tasks(session)
        .unwrap()
        .tasks
        .into_iter()
        .filter(|task| task.kind == bytebite_code_contracts::BackgroundTaskKind::Agent)
        .collect()
}

fn follow(engine: &Engine, session: &str, id: &str) {
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: id.into(),
        session_id: session.into(),
        text: "follow-up message".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

fn items(engine: &Engine, session: &str, kind: ItemKind) -> Vec<String> {
    engine
        .detail(session)
        .unwrap()
        .session
        .items
        .into_iter()
        .filter(|item| item.kind == kind)
        .map(|item| item.text)
        .collect()
}

fn assert_completed(engine: &Engine, session: &str, position: usize) {
    let saved = engine.detail(session).unwrap().session;
    assert_eq!(
        saved.turns[position].status,
        TurnStatus::Completed,
        "{:?}",
        saved.turns[position].error
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unavailable_diagnostics_do_not_resend_concurrent_prompts_or_lose_turns() {
    let fixture = Fixture::new("text");
    let engine = fixture.open_desktop(fixture.workspace.clone());
    configured(&engine, &fixture.workspace).await;
    let a = start(&engine);
    wait_turn(&engine, &a, 1).await;
    let b = start_with(&engine, "other", "another private message");
    wait_turn(&engine, &b, 1).await;
    let folder = engine.provider_log_directory().unwrap();
    let path = folder.join("events.jsonl");
    let held = folder.join("held");
    if path.exists() {
        fs::rename(&path, &held).unwrap();
    }
    fs::create_dir(&path).unwrap();
    follow(&engine, &a, "concurrent-a");
    follow(&engine, &b, "concurrent-b");
    for session in [&a, &b] {
        wait_turn(&engine, session, 2).await;
        assert_completed(&engine, session, 1);
    }
    assert!(engine.flush_provider_log().is_err());
    fs::remove_dir(&path).unwrap();
    follow(&engine, &a, "after-repair");
    wait_turn(&engine, &a, 3).await;
    assert_completed(&engine, &a, 2);
    engine.shutdown().await;
    engine.flush_provider_log().unwrap();
    assert_eq!(
        fixture
            .methods()
            .iter()
            .filter(|m| *m == "session/prompt")
            .count(),
        5
    );
    let log = fs::read_to_string(path).unwrap();
    assert!(!log.contains("follow-up message"));
    assert!(log.contains("\"dropped\""));
    assert_eq!(log.matches("\"queued\":\"prompt\"").count(), 1);
    assert!(log.contains("\"received\":\"completed\""));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_keeps_its_runtime_between_turns_and_reopens_its_conversation() {
    let fixture = Fixture::new("text");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);
    let first = engine.detail(&session).unwrap().session;
    assert_eq!(first.turns[0].resolved_model.as_deref(), Some(FREE_MODEL));
    assert_eq!(
        first.provider_conversation_reference.as_deref(),
        Some("ses_scripted1")
    );
    // The prompt result's usage is saved as the Turn's.
    let usage = first.turns[0]
        .progress
        .as_ref()
        .and_then(|progress| progress.usage)
        .expect("Turn usage");
    assert_eq!(usage.source, TurnUsageSource::OpenCodePromptResult);
    assert_eq!(usage.coverage, TurnUsageCoverage::Complete);
    assert_eq!(
        (usage.counts.input_tokens, usage.counts.output_tokens),
        (Some(550), Some(70))
    );

    // A follow-up runs on the same process with nothing to change.
    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    assert_completed(&engine, &session, 1);
    assert_eq!(
        items(&engine, &session, ItemKind::AssistantMessage),
        ["Hello, Turn 1.", "Hello, Turn 2."]
    );
    assert_eq!(fixture.acp_launches().len(), 1);
    engine.shutdown().await;
    drop(engine);

    // After a restart the saved conversation is loaded, not replaced or
    // replayed, and the effort it restored is set back to `default`.
    let engine = fixture.open();
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    follow(&engine, &session, "third");
    wait_turn(&engine, &session, 3).await;
    assert_completed(&engine, &session, 2);
    let restored = engine.detail(&session).unwrap().session;
    assert_eq!(
        restored.provider_conversation_reference.as_deref(),
        Some("ses_scripted1")
    );
    assert_eq!(
        items(&engine, &session, ItemKind::AssistantMessage),
        ["Hello, Turn 1.", "Hello, Turn 2.", "Resumed. Turn 1."]
    );
    assert!(
        restored
            .items
            .iter()
            .all(|item| !item.text.contains("REPLAYED")),
        "replayed history was written as new history"
    );
    assert_eq!(fixture.acp_launches().len(), 2);
    let methods = fixture.methods();
    assert_eq!(
        methods
            .iter()
            .filter(|method| *method == "session/new")
            .count(),
        1
    );
    let load = fixture
        .received()
        .into_iter()
        .find(|frame| frame["method"] == "session/load")
        .expect("the restarted runtime loads the conversation");
    assert_eq!(load["params"]["sessionId"], "ses_scripted1");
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
        [format!("model={FREE_MODEL}"), "effort=default".into()]
    );
    engine.shutdown().await;
}

/// New drafts respect the global approval level. An obsolete Plan
/// combination keeps Ask instead of widening to Full access.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_saved_in_plan_keeps_ask_without_widening() {
    let ask = WorkModes {
        runtime_mode: "manual".into(),
        interaction_mode: InteractionMode::Default,
    };
    let fixture = Fixture::new("text");
    let engine = fixture.open();
    let saved = engine.dispatch(Command::SaveSetting {
        command_id: "default-permissions".into(),
        setting: bytebite_code_contracts::Setting {
            key: "general.defaultRuntimeMode".into(),
            value: serde_json::json!("approval-required"),
        },
    });
    assert!(saved.accepted, "{saved:?}");
    configured(&engine, &fixture.workspace).await;
    let draft = engine.subscribe().snapshot.draft.unwrap();
    assert_eq!(draft.work_modes.unwrap().runtime_mode, "manual");
    assert_eq!(draft.runtime_mode, "Ask");
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);

    // An earlier build saved the Session in Manual with Plan on.
    let store =
        rusqlite::Connection::open(fixture.root.path().join("store/history.sqlite3")).unwrap();
    let changed = store
        .execute(
            "UPDATE sessions SET payload=json_set(payload,'$.nextWorkModes',json(?1)) WHERE id=?2",
            [
                r#"{"runtimeMode":"manual","interactionMode":"plan"}"#,
                session.as_str(),
            ],
        )
        .unwrap();
    assert_eq!(changed, 1);
    drop(store);

    let engine = fixture.open();
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    let summary = engine
        .subscribe()
        .snapshot
        .sessions
        .into_iter()
        .find(|summary| summary.id == session)
        .unwrap();
    assert_eq!(summary.next_work_modes.as_ref(), Some(&ask));
    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    assert_completed(&engine, &session, 1);
    let turn = &engine.detail(&session).unwrap().session.turns[1];
    assert_eq!(turn.work_modes.as_ref(), Some(&ask));
    assert_eq!(turn.runtime_mode, "Ask");
    engine.shutdown().await;
}

/// Stop during a question: the Request closes as cancelled, OpenCode
/// withdraws it, and nothing answers it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_during_a_question_cancels_its_request_without_an_answer() {
    let fixture = Fixture::new("stop-question");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    let control = || engine.read_session_control(&session).unwrap();
    wait(|| control().pending_requests.len() == 1).await;
    let turn = engine.detail(&session).unwrap().session.turns[0].id.clone();
    let stopped = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(stopped.accepted, "{stopped:?}");
    wait_turn(&engine, &session, 1).await;
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.turns[0].status, TurnStatus::Interrupted);
    assert_eq!(saved.requests[0].status, RequestStatus::Cancelled);
    assert!(fixture.methods().contains(&"session/cancel".to_owned()));
    assert_eq!(
        fixture.acp_launches().len(),
        1,
        "no child: the process stays"
    );
    assert!(
        fixture
            .received()
            .iter()
            .all(|frame| frame.get("method").is_some()),
        "a response was written"
    );
    assert!(!fixture.control.join("violation").exists());
    engine.shutdown().await;
}

/// A model offers effort once a Session reported it (slice 5): the first
/// Turn runs the free model at `default`, after which its efforts and label
/// are in the catalog without a recheck, and a follow-up runs at `low`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn efforts_reported_by_a_session_are_offered_for_the_next_turn() {
    let fixture = Fixture::new("text");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let free = || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .into_iter()
            .find(|check| check.provider_instance == "opencode")
            .and_then(|check| check.availability)
            .and_then(|availability| {
                availability
                    .models
                    .into_iter()
                    .find(|model| model.id == FREE_MODEL)
            })
            .unwrap()
    };
    assert!(free().efforts.is_empty());
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    wait(|| !free().efforts.is_empty()).await;
    let model = free();
    assert_eq!(model.efforts, ["low", "high", "max", "default"]);
    assert_eq!(model.default_effort, "default");
    assert_eq!(model.label, "opencode/DeepSeek V4.1 Flash Free");

    let catalog = engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == "opencode")
        .and_then(|check| check.catalog_revision)
        .unwrap();
    let chosen = engine.dispatch(Command::ConfigureSessionModel {
        command_id: "low".into(),
        session_id: session.clone(),
        expected_provider_instance: "opencode".into(),
        expected_catalog_revision: catalog,
        model_selection: bytebite_code_contracts::ModelSelection {
            provider: "OpenCode".into(),
            model: FREE_MODEL.into(),
            effort: Some("low".into()),
            modes: vec![],
        },
    });
    assert!(chosen.accepted, "{chosen:?}");
    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    assert_completed(&engine, &session, 1);
    let efforts: Vec<_> = fixture
        .received()
        .iter()
        .filter(|frame| {
            frame["method"] == "session/set_config_option"
                && frame["params"]["configId"] == "effort"
        })
        .map(|frame| frame["params"]["value"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(efforts, ["low"]);
    engine.shutdown().await;
}

/// Stop during a command: the command OpenCode fails after the cancel is
/// saved interrupted, not left running, and the stopped Turn keeps its
/// usage as partial.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_command_stopped_mid_run_is_saved_interrupted() {
    let fixture = Fixture::new("stop-command");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    let running = || {
        engine.detail(&session).is_ok_and(|detail| {
            detail
                .session
                .items
                .iter()
                .any(|item| item.kind == ItemKind::CommandExecution)
        })
    };
    wait(running).await;
    let turn = engine.detail(&session).unwrap().session.turns[0].id.clone();
    let stopped = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(stopped.accepted, "{stopped:?}");
    wait_turn(&engine, &session, 1).await;
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.turns[0].status, TurnStatus::Interrupted);
    let command = saved
        .items
        .iter()
        .find(|item| item.kind == ItemKind::CommandExecution)
        .unwrap();
    assert!(command.completed);
    assert_eq!(
        command.work.as_ref().map(|work| work.status),
        Some(WorkStatus::Interrupted)
    );
    let usage = saved.turns[0]
        .progress
        .as_ref()
        .and_then(|progress| progress.usage);
    assert_eq!(
        usage.map(|usage| usage.coverage),
        Some(TurnUsageCoverage::Partial)
    );
    engine.shutdown().await;
}

/// The Session's subagent entries, in the order they were recorded.
fn children(engine: &Engine, session: &str) -> Vec<bytebite_code_contracts::Item> {
    engine
        .detail(session)
        .unwrap()
        .session
        .items
        .into_iter()
        .filter(|item| item.kind == ItemKind::Subagent)
        .collect()
}

/// The completed text of one kind that a child's own work holds.
fn child_said(engine: &Engine, session: &str, child: &str, kind: ItemKind) -> Vec<String> {
    engine
        .detail(session)
        .unwrap()
        .session
        .items
        .into_iter()
        .filter(|item| item.kind == kind && item.child_item_id.as_deref() == Some(child))
        .map(|item| item.text)
        .collect()
}

/// GEN-68 on OpenCode (slice 4b): the delegation is a child of the parent's
/// Turn, its request is answered for the child, its command and reply are
/// its own, the child it starts is its child, and the parent's reply holds
/// none of it. The children and their work are history after a restart.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_delegation_is_a_child_with_its_own_work_also_after_a_restart() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);
    let child = children(&engine, &session)[0].clone();
    let subagent = child.subagent.clone().unwrap();
    assert_eq!(subagent.title, "Echo probe");
    assert_eq!(subagent.role.as_deref(), Some("general"));
    assert_eq!(subagent.brief.as_deref(), Some("Run echo probe-child."));
    // Full access answers the child's request itself; none is shown.
    assert!(engine.detail(&session).unwrap().session.requests.is_empty());

    let check = |engine: &Engine| {
        let entries = children(engine, &session);
        assert_eq!(entries.len(), 2, "the child and its own child");
        assert!(
            entries.iter().all(|entry| {
                entry.subagent.as_ref().unwrap().state == SubagentState::Completed
            })
        );
        let inner = &entries[1];
        assert_eq!(
            inner.subagent.as_ref().unwrap().brief.as_deref(),
            Some("Look inside.")
        );
        assert_eq!(
            child_said(engine, &session, &inner.id, ItemKind::AssistantMessage),
            ["inner done"]
        );
        assert_eq!(
            child_said(engine, &session, &child.id, ItemKind::AssistantMessage),
            ["probe-child"]
        );
        let saved = engine.detail(&session).unwrap().session;
        let command = saved
            .items
            .iter()
            .find(|item| item.kind == ItemKind::CommandExecution)
            .unwrap();
        assert_eq!(command.child_item_id.as_deref(), Some(child.id.as_str()));
        assert_eq!(command.work.as_ref().unwrap().status, WorkStatus::Succeeded);
        let replies: Vec<_> = saved
            .items
            .iter()
            .filter(|item| item.kind == ItemKind::AssistantMessage && item.child_item_id.is_none())
            .map(|item| item.text.as_str())
            .collect();
        assert_eq!(replies, ["launched"]);
        assert!(saved.items.iter().all(|item| !item.text.contains("LEAKED")));
    };
    check(&engine);
    engine.shutdown().await;
    drop(engine);
    let engine = fixture.open();
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    check(&engine);
    engine.shutdown().await;
}

/// OpenCode's children run on after the prompt (observed with 2.4.5): the
/// child stays running as background work when its Turn completes, reports
/// its later work between Turns, and ends with OpenCode's word. A request it
/// makes between Turns has no Turn to answer it and is refused (GEN-68).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_child_reports_between_turns_until_it_ends() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent-background");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);
    let ended = || {
        children(&engine, &session)
            .first()
            .is_some_and(|child| child.subagent.as_ref().unwrap().state == SubagentState::Completed)
    };
    wait(ended).await;
    let child = children(&engine, &session)[0].clone();
    assert!(
        child.subagent.as_ref().unwrap().background,
        "the child outlived its Turn as background work"
    );
    assert_eq!(
        child_said(&engine, &session, &child.id, ItemKind::AssistantMessage),
        ["done later"]
    );
    let saved = engine.detail(&session).unwrap().session;
    let command = saved
        .items
        .iter()
        .find(|item| item.kind == ItemKind::CommandExecution)
        .unwrap();
    assert_eq!(command.child_item_id.as_deref(), Some(child.id.as_str()));
    assert_eq!(command.work.as_ref().unwrap().status, WorkStatus::Failed);
    assert!(
        saved.requests.is_empty(),
        "no Request was shown between Turns"
    );
    let answers = fs::read_to_string(fixture.control.join("child-answers.jsonl")).unwrap();
    let answer: serde_json::Value = serde_json::from_str(answers.trim()).unwrap();
    assert_eq!(answer["id"], 1);
    assert!(answer.get("error").is_some(), "refused: {answer}");
    // A background task carried the child while it worked and ended with it.
    let tasks = agent_tasks(&engine, &session);
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    assert_eq!(tasks[0].item_id.as_deref(), Some(child.id.as_str()));
    assert!(!tasks[0].state.is_live(), "{:?}", tasks[0].state);
    assert!(!fixture.control.join("violation").exists());
    engine.shutdown().await;
}

/// A child that ends while the next Turn's settings are applied ends with
/// OpenCode's word: its reply and its end, which arrive while the app waits
/// for the setting, reach the child, so it does not stay running and keep
/// its Session from being archived (GEN-302, fourth outside review).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_child_that_ends_while_settings_are_applied_ends() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent-settings");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);
    let state = |engine: &Engine| {
        let child = children(engine, &session)[0].subagent.clone().unwrap();
        (child.state, child.background)
    };
    assert_eq!(state(&engine), (SubagentState::Running, true));
    // The free model's efforts, which its first Session reported.
    let catalog = || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .into_iter()
            .find(|check| check.provider_instance == "opencode")
            .unwrap()
    };
    wait(|| {
        catalog().availability.is_some_and(|availability| {
            availability
                .models
                .iter()
                .any(|model| model.id == FREE_MODEL && !model.efforts.is_empty())
        })
    })
    .await;
    let chosen = engine.dispatch(Command::ConfigureSessionModel {
        command_id: "low".into(),
        session_id: session.clone(),
        expected_provider_instance: "opencode".into(),
        expected_catalog_revision: catalog().catalog_revision.unwrap(),
        model_selection: bytebite_code_contracts::ModelSelection {
            provider: "OpenCode".into(),
            model: FREE_MODEL.into(),
            effort: Some("low".into()),
            modes: vec![],
        },
    });
    assert!(chosen.accepted, "{chosen:?}");
    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    assert_completed(&engine, &session, 1);
    wait(|| state(&engine).0 == SubagentState::Completed).await;
    let child = children(&engine, &session)[0].clone();
    assert_eq!(
        child_said(&engine, &session, &child.id, ItemKind::AssistantMessage),
        ["done later"]
    );
    let archived = engine.dispatch(Command::ArchiveSession {
        command_id: "archive".into(),
        session_id: session.clone(),
    });
    assert!(archived.accepted, "{archived:?}");
    assert!(!fixture.control.join("violation").exists());
    engine.shutdown().await;
}

/// The parts of a Session's first child that Stop settles: its state, its
/// command's status and whether its entry is complete.
fn stopped_child(
    engine: &Engine,
    session: &str,
) -> (bytebite_code_contracts::SubagentState, WorkStatus) {
    let saved = engine.detail(session).unwrap().session;
    let child = children(engine, session)[0].subagent.clone().unwrap();
    let command = saved
        .items
        .iter()
        .find(|item| item.kind == ItemKind::CommandExecution)
        .unwrap();
    assert!(command.completed);
    (child.state, command.work.as_ref().unwrap().status)
}

/// OpenCode's cancel ends the prompt but not a child, which ran on (observed
/// with 2.4.5); Stop with a child working therefore closes the process (D-76).
/// The child ends stopped, its command interrupted, the process is gone, and
/// the next Turn reopens the conversation in a new process.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_with_a_child_working_closes_the_process_and_the_next_turn_resumes() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent-stop");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    let working = || {
        engine.detail(&session).is_ok_and(|detail| {
            detail
                .session
                .items
                .iter()
                .any(|item| item.kind == ItemKind::CommandExecution)
        })
    };
    wait(working).await;
    let turn = engine.detail(&session).unwrap().session.turns[0].id.clone();
    let stopped = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(stopped.accepted, "{stopped:?}");
    wait_turn(&engine, &session, 1).await;
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.turns[0].status, TurnStatus::Interrupted);
    assert_eq!(
        stopped_child(&engine, &session),
        (SubagentState::Stopped, WorkStatus::Interrupted)
    );
    let first = fixture.acp_launches()[0];
    wait(|| !running(first)).await;

    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    assert_completed(&engine, &session, 1);
    assert_eq!(fixture.acp_launches().len(), 2);
    assert!(fixture.methods().contains(&"session/load".to_owned()));
    assert_eq!(
        items(&engine, &session, ItemKind::AssistantMessage),
        ["Resumed. Turn 1."]
    );
    // The child never came back: its later work died with the process.
    assert_eq!(
        stopped_child(&engine, &session),
        (SubagentState::Stopped, WorkStatus::Interrupted)
    );
    assert!(!fixture.control.join("violation").exists());
    engine.shutdown().await;
}

/// Between Turns the task carrying a working child stops it: OpenCode cannot
/// stop one child, so every child ends stopped and the runtime closes once
/// the tasks end; the next Turn reopens the conversation (D-76).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stopping_a_background_child_closes_the_process_and_the_next_turn_resumes() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState, SubagentState};
    let fixture = Fixture::new("subagent-linger");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start_with(&engine, "linger", "linger please");
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);
    wait(|| agent_tasks(&engine, &session).len() == 1).await;
    let task = agent_tasks(&engine, &session).remove(0);
    assert_eq!(task.state, BackgroundTaskState::Running);
    let child = children(&engine, &session)[0].clone();
    assert_eq!(task.item_id.as_deref(), Some(child.id.as_str()));
    assert!(child.subagent.unwrap().background);

    let stop = engine.dispatch(Command::StopBackgroundTask {
        command_id: "stop-child".into(),
        session_id: session.clone(),
        task_id: task.id.clone(),
    });
    assert!(stop.accepted, "{stop:?}");
    wait(|| {
        children(&engine, &session)[0]
            .subagent
            .as_ref()
            .unwrap()
            .state
            == SubagentState::Stopped
    })
    .await;
    assert_eq!(
        stopped_child(&engine, &session),
        (SubagentState::Stopped, WorkStatus::Interrupted)
    );
    wait(|| !agent_tasks(&engine, &session)[0].state.is_live()).await;
    assert!(matches!(
        agent_tasks(&engine, &session)[0].state,
        BackgroundTaskState::Ended {
            reason: BackgroundTaskEnd::Stopped,
            ..
        }
    ));
    let first = fixture.acp_launches()[0];
    wait(|| !running(first)).await;

    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    assert_completed(&engine, &session, 1);
    assert_eq!(fixture.acp_launches().len(), 2);
    assert!(fixture.methods().contains(&"session/load".to_owned()));
    assert!(!fixture.control.join("violation").exists());
    engine.shutdown().await;
}

/// Whether the task ended because the user stopped it.
fn ended_stopped(task: &bytebite_code_contracts::BackgroundTask) -> bool {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};
    matches!(
        task.state,
        BackgroundTaskState::Ended {
            reason: BackgroundTaskEnd::Stopped,
            ..
        }
    )
}

/// A child a background child starts between Turns works in the background
/// from the start, so a task carries it too; stopping the first child's
/// task ends both children and both tasks end stopped, as the user stopped
/// them, and the next Turn reopens the conversation (D-76, GEN-302 fifth
/// outside review).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grandchild_started_between_turns_is_carried_and_one_stop_ends_every_child() {
    use bytebite_code_contracts::{BackgroundTaskState, SubagentState};
    let fixture = Fixture::new("subagent-grandchild");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);
    wait(|| children(&engine, &session).len() == 2).await;
    wait(|| agent_tasks(&engine, &session).len() == 2).await;
    let tasks = agent_tasks(&engine, &session);
    assert!(
        tasks
            .iter()
            .all(|task| task.state == BackgroundTaskState::Running),
        "{tasks:?}"
    );
    let entries = children(&engine, &session);
    for entry in &entries {
        assert!(entry.subagent.as_ref().unwrap().background, "{entry:?}");
        assert!(
            tasks
                .iter()
                .any(|task| task.item_id.as_deref() == Some(entry.id.as_str())),
            "no task carries {entry:?}"
        );
    }
    let first = tasks
        .iter()
        .find(|task| task.item_id.as_deref() == Some(entries[0].id.as_str()))
        .unwrap();

    let stop = engine.dispatch(Command::StopBackgroundTask {
        command_id: "stop-child".into(),
        session_id: session.clone(),
        task_id: first.id.clone(),
    });
    assert!(stop.accepted, "{stop:?}");
    wait(|| {
        agent_tasks(&engine, &session)
            .iter()
            .all(|task| !task.state.is_live())
    })
    .await;
    let tasks = agent_tasks(&engine, &session);
    assert!(tasks.iter().all(ended_stopped), "{tasks:?}");
    let states: Vec<_> = children(&engine, &session)
        .into_iter()
        .map(|entry| entry.subagent.unwrap().state)
        .collect();
    assert_eq!(states, [SubagentState::Stopped; 2]);
    let pid = fixture.acp_launches()[0];
    wait(|| !running(pid)).await;

    follow(&engine, &session, "second");
    wait_turn(&engine, &session, 2).await;
    assert_completed(&engine, &session, 1);
    assert!(fixture.methods().contains(&"session/load".to_owned()));
    assert!(!fixture.control.join("violation").exists());
    engine.shutdown().await;
}

/// Stopping a later Turn while a child from an earlier one still works in
/// the background ends the child and its task stopped, as the user stopped
/// it, not exited, and closes the process (D-76).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stopping_a_turn_ends_the_background_child_it_carries_as_stopped() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent-linger");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start_with(&engine, "linger", "linger please");
    wait_turn(&engine, &session, 1).await;
    wait(|| agent_tasks(&engine, &session).len() == 1).await;
    let sent = engine.dispatch(Command::SendMessage {
        command_id: "wait".into(),
        session_id: session.clone(),
        text: "wait please".into(),
    });
    assert!(sent.accepted, "{sent:?}");
    let working = || {
        engine.detail(&session).is_ok_and(|detail| {
            detail.session.turns.len() == 2
                && detail.session.items.iter().any(|item| {
                    item.kind == ItemKind::CommandExecution
                        && item.child_item_id.is_none()
                        && item
                            .work
                            .as_ref()
                            .is_some_and(|work| work.title.contains("sleep 90"))
                })
        })
    };
    wait(working).await;
    let turn = engine.detail(&session).unwrap().session.turns[1].id.clone();
    let stopped = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(stopped.accepted, "{stopped:?}");
    wait_turn(&engine, &session, 2).await;
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.turns[1].status, TurnStatus::Interrupted);
    let child = children(&engine, &session)[0].subagent.clone().unwrap();
    assert_eq!(child.state, SubagentState::Stopped);
    wait(|| !agent_tasks(&engine, &session)[0].state.is_live()).await;
    let task = agent_tasks(&engine, &session).remove(0);
    assert!(ended_stopped(&task), "{task:?}");
    let pid = fixture.acp_launches()[0];
    wait(|| !running(pid)).await;
    assert!(!fixture.control.join("violation").exists());
    engine.shutdown().await;
}

/// A working background child keeps its runtime: finishing Turns in five
/// other Sessions fills OpenCode's cap of quiet runtimes, and the cap closes
/// none that carries a child (D-76). The same pin holds the runtime past
/// the 30-minute quiet limit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_working_background_child_keeps_its_runtime_under_the_quiet_cap() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent-linger");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let lingering = start_with(&engine, "linger", "linger please");
    wait_turn(&engine, &lingering, 1).await;
    assert_completed(&engine, &lingering, 0);
    let pid = fixture.acp_launches()[0];
    let others: Vec<String> = (0..5)
        .map(|index| start_with(&engine, &format!("other-{index}"), "hello"))
        .collect();
    for session in &others {
        wait_turn(&engine, session, 1).await;
        assert_completed(&engine, session, 0);
    }
    // Give a close the cap would have asked for time to land.
    sleep(Duration::from_millis(500)).await;
    let child = children(&engine, &lingering)[0].subagent.clone().unwrap();
    assert_eq!(child.state, SubagentState::Running, "{child:?}");
    assert!(running(pid), "the runtime carrying the child was closed");
    assert!(agent_tasks(&engine, &lingering)[0].state.is_live());
    engine.shutdown().await;
}

fn git(directory: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .current_dir(directory)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// GEN-302 slice 8: worktrees need nothing of the provider (GEN-74). An
/// OpenCode Session started in a new worktree of its Project runs `opencode
/// acp` in the worktree and opens its conversation there, never in the
/// Project's own folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_in_a_new_worktree_runs_opencode_in_the_worktree() {
    let fixture = Fixture::new("text");
    let project_root = fixture.workspace.canonicalize().unwrap();
    git(&project_root, &["init", "--quiet", "--initial-branch=main"]);
    fs::write(project_root.join("notes.md"), "base\n").unwrap();
    git(&project_root, &["add", "-A"]);
    git(&project_root, &["commit", "--quiet", "-m", "base"]);
    let engine = fixture.open_with_worktrees();
    engine.start_provider_checks();
    let project = engine.dispatch(Command::AddProject {
        command_id: "add".into(),
        folder: project_root.to_string_lossy().into_owned(),
    });
    assert!(project.accepted, "{project:?}");
    let configured = engine.dispatch(Command::Configure {
        command_id: "configure".into(),
        workspace: String::new(),
        project_id: project.project_id,
        model: Some(FREE_MODEL.into()),
        effort: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(configured.accepted, "{configured:?}");
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|draft| draft.selection.is_some() && !draft.checking)
    })
    .await;
    let revision = engine.snapshot().draft.unwrap().work_mode_revision;
    let chosen = engine.dispatch(Command::ChooseDraftWorkspace {
        command_id: "choose".into(),
        choice: bytebite_code_contracts::WorkspaceChoice::NewWorktree {
            base: "main".into(),
        },
        expected_draft_revision: revision,
    });
    assert!(chosen.accepted, "{chosen:?}");
    // The choice is a new draft revision, which the first message names.
    let revision = engine.snapshot().draft.unwrap().work_mode_revision;
    let started = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first message".into(),
        expected_draft_revision: Some(revision),
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);

    let summary = engine.read_session_control(&session).unwrap().summary;
    let binding = summary
        .worktree
        .expect("the Session is bound to a worktree");
    assert_eq!(
        binding.state,
        bytebite_code_contracts::SessionWorktreeState::Ready
    );
    let worktree = PathBuf::from(&binding.path).canonicalize().unwrap();
    assert_ne!(worktree, project_root);
    assert_eq!(summary.workspace, binding.path);
    // The process runs in the worktree, not in the Project's folder.
    assert_eq!(fixture.acp_folders(), std::slice::from_ref(&worktree));
    // And OpenCode opens its conversation there.
    let opened = fixture
        .received()
        .into_iter()
        .find(|frame| frame["method"] == "session/new")
        .expect("the Turn opens a conversation");
    assert_eq!(
        PathBuf::from(opened["params"]["cwd"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        worktree
    );
    engine.shutdown().await;
}

/// The names the engine's slash menu holds for the folder, once it lists.
fn catalog(engine: &Engine) -> Option<Vec<String>> {
    engine
        .subscribe()
        .snapshot
        .command_catalogs
        .into_iter()
        .find(|catalog| catalog.state == bytebite_code_contracts::CommandCatalogState::Ready)
        .map(|catalog| {
            catalog
                .entries
                .into_iter()
                .map(|entry| entry.name)
                .collect()
        })
}

/// GEN-302 slice 6: the slash menu lists OpenCode's commands for a draft
/// before any Session exists, from a conversation it removes, and then
/// follows the list a Session's runtime reports, during a Turn and after it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_slash_menu_lists_opencodes_commands_and_follows_its_changes() {
    let fixture = Fixture::new("commands-changed");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let folder = fixture.workspace.to_string_lossy().into_owned();
    engine
        .read_command_catalog("opencode".into(), folder, false)
        .unwrap();
    let base = ["init", "review", "compact", "probe-skill"].map(String::from);
    wait(|| catalog(&engine).as_deref() == Some(&base[..])).await;
    assert_eq!(
        fixture.methods(),
        [
            "initialize",
            "session/new",
            "session/close",
            "session/delete"
        ],
        "the read sent no prompt"
    );
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_completed(&engine, &session, 0);
    // After the Turn the runtime waits, and the list it reports then is kept.
    let mut later = base.to_vec();
    later.push("between-turns".into());
    wait(|| catalog(&engine).as_ref() == Some(&later)).await;
    engine.shutdown().await;
}

/// Live acceptance (GEN-302 slices 4 and 5, OL1, OL2 and OL4-OL6), run explicitly from staged
/// binaries against the installed OpenCode on the only model and effort the
/// owner allows: `opencode/deepseek-v4.1-flash-free` at `low` (2026-12-06).
mod live {
    use super::*;
    use bytebite_code_contracts::QuestionAnswer;
    use bytebite_code_opencode::ExecutableSearch;

    const EFFORT: &str = "low";
    const TURN_LIMIT: Duration = Duration::from_secs(240);

    /// What a first Session would have taught the engine about the free
    /// model (slice 5). A fresh store has learned nothing, and that first
    /// Session would run at the model's `default`, which the owner's rule
    /// (`low` only) forbids, so each case starts from a store that holds the
    /// efforts OpenCode reported for it (GEN-288), saved under the engine's
    /// own setting. The live Turns then report the real values over it.
    fn learned_free_model() -> bytebite_code_contracts::Setting {
        bytebite_code_contracts::Setting {
            key: "bytebite-code.reportedModelOptions".into(),
            value: serde_json::json!({"opencode": {"efforts": {FREE_MODEL: {
                "efforts": ["low", "high", "max", "default"],
                "default_effort": "default"}}}}),
        }
    }

    struct Live {
        root: TempDir,
        workspace: PathBuf,
        engine: Engine,
    }

    impl Live {
        async fn new() -> Self {
            let root = TempDir::new().unwrap();
            let workspace = root.path().join("workspace");
            fs::create_dir(&workspace).unwrap();
            let engine = Self::engine(&root, &workspace);
            let live = Self {
                root,
                workspace,
                engine,
            };
            let seeded = live.engine.dispatch(Command::SaveSetting {
                command_id: "learned-free-model".into(),
                setting: learned_free_model(),
            });
            assert!(seeded.accepted, "{seeded:?}");
            live.engine.start_provider_checks();
            let ready = timeout(Duration::from_secs(60), async {
                while !live
                    .engine
                    .snapshot()
                    .draft
                    .is_some_and(|setup| !setup.checking && setup.selection.is_some())
                {
                    sleep(Duration::from_millis(200)).await;
                }
            })
            .await;
            let checks = live.engine.subscribe().snapshot.provider_checks;
            assert!(ready.is_ok(), "OpenCode setup did not finish: {checks:?}");
            let configured = live.engine.dispatch(Command::Configure {
                command_id: "select-model".into(),
                workspace: live.workspace.to_string_lossy().into_owned(),
                model: Some(FREE_MODEL.into()),
                effort: Some(EFFORT.into()),
                project_id: None,
                modes: vec![],
                provider_instance: None,
            });
            assert!(configured.accepted, "{configured:?}");
            live
        }

        fn engine(root: &TempDir, workspace: &Path) -> Engine {
            let provider = OpenCodeProvider::installed(ExecutableSearch::environment());
            let registry = ProviderRegistry::new("opencode", Arc::new(provider)).unwrap();
            Engine::open_with_registry(workspace.into(), registry, root.path().join("store"))
        }

        /// Quit and relaunch: the old engine lets go of the store first.
        async fn reopen(self) -> Self {
            let Self {
                root,
                workspace,
                engine,
            } = self;
            engine.shutdown().await;
            drop(engine);
            let engine = Self::engine(&root, &workspace);
            wait_long(Duration::from_secs(30), || {
                engine.subscribe().snapshot.runtime_recovery_error.is_none()
            })
            .await;
            Self {
                root,
                workspace,
                engine,
            }
        }

        fn start(&self, text: &str) -> String {
            let started = self.engine.dispatch(Command::StartSession {
                command_id: format!("start-{text}"),
                text: text.into(),
                expected_draft_revision: None,
            });
            assert!(started.accepted, "{started:?}");
            started.session_id.unwrap()
        }

        fn follow(&self, session: &str, text: &str) {
            let receipt = self.engine.dispatch(Command::SendMessage {
                command_id: format!("follow-{text}"),
                session_id: session.into(),
                text: text.into(),
            });
            assert!(receipt.accepted, "{receipt:?}");
        }

        /// Wait until the Turn settles or, with `or_request`, asks.
        async fn settled_or_asking(&self, session: &str, turns: usize, or_request: bool) {
            wait_long(TURN_LIMIT, || {
                self.engine.detail(session).is_ok_and(|detail| {
                    let saved = detail.session;
                    let settled =
                        saved.turns.len() == turns && !saved.turns[turns - 1].status.is_active();
                    let asking = saved
                        .requests
                        .iter()
                        .any(|request| request.status == RequestStatus::Pending);
                    settled || (or_request && asking)
                })
            })
            .await;
        }

        fn pending(&self, session: &str) -> bytebite_code_contracts::ApprovalRequest {
            self.engine
                .detail(session)
                .unwrap()
                .session
                .requests
                .into_iter()
                .find(|request| request.status == RequestStatus::Pending)
                .expect("a pending request")
        }

        /// What engine state shows for the Session, as the live record.
        fn record(&self, case: &str, session: &str) {
            let saved = self.engine.detail(session).unwrap().session;
            let turns: Vec<_> = saved
                .turns
                .iter()
                .map(|turn| {
                    format!(
                        "{:?} model={:?} resolved={:?} mode={:?} error={:?} usage={:?}",
                        turn.status,
                        turn.model_selection,
                        turn.resolved_model,
                        turn.runtime_mode,
                        turn.error,
                        turn.progress.as_ref().and_then(|progress| progress.usage)
                    )
                })
                .collect();
            let items: Vec<_> = saved
                .items
                .iter()
                .map(|item| {
                    let text: String = item.text.chars().take(160).collect();
                    match &item.work {
                        Some(work) => format!(
                            "{:?} {:?} {:?} changes={}",
                            item.kind,
                            work.title.chars().take(120).collect::<String>(),
                            work.status,
                            work.changes.len()
                        ),
                        None => format!("{:?} {text:?}", item.kind),
                    }
                })
                .collect();
            let requests: Vec<_> = saved
                .requests
                .iter()
                .map(|request| {
                    format!(
                        "{} {:?} subject={:?} question={} selected={:?}",
                        request.title,
                        request.status,
                        request.subject,
                        request.question.is_some(),
                        request.selected_option
                    )
                })
                .collect();
            println!(
                "LIVE {case}: conversation={:?}\n  turns={turns:#?}\n  items={items:#?}\n  requests={requests:#?}",
                saved.provider_conversation_reference
            );
        }

        /// Remove the conversations the case opened from OpenCode's own list,
        /// its subagents' first, through `session/delete` in a process this
        /// test owns, so nothing starts OpenCode's background service.
        async fn finish(self, sessions: &[&str]) {
            let mut references: Vec<String> = vec![];
            for session in sessions {
                let Ok(detail) = self.engine.detail(session) else {
                    continue;
                };
                // A child's entry names its OpenCode session last.
                references.extend(detail.session.items.iter().filter_map(|item| {
                    let reference = item.provider_reference.as_deref()?;
                    item.subagent.as_ref()?;
                    reference.rsplit('\u{1f}').next().map(str::to_owned)
                }));
                references.extend(detail.session.provider_conversation_reference);
            }
            self.engine.shutdown().await;
            let executable = ExecutableSearch::environment()
                .resolve(&bytebite_code_runtime_executable())
                .await
                .unwrap();
            let mut connection = bytebite_code_acp::Connection::spawn(
                "OpenCode",
                &executable,
                &self.workspace,
                &["acp"],
                None,
                None,
            )
            .await
            .unwrap();
            connection
                .initialize("bytebite-code", "ByteBite Code", "live", false)
                .await
                .unwrap();
            for reference in references {
                let deleted = connection
                    .call(
                        "session/delete",
                        serde_json::json!({"sessionId": reference}),
                        Duration::from_secs(15),
                    )
                    .await;
                println!("LIVE cleanup: session/delete {reference} -> {deleted:?}");
            }
            connection.close();
            connection.cleanup().await.unwrap();
        }
    }

    /// Answers like the host does, keeping the Session each `capabilities`
    /// reply named and, for each accepted connection, the process holding
    /// its client end, as `lsof` reports it.
    struct LiveCalls(Engine, std::sync::Mutex<(Vec<String>, Vec<String>)>);

    #[async_trait::async_trait]
    impl bytebite_code_agent_endpoint::AgentCallHandler for LiveCalls {
        type Caller = bytebite_code_engine::AcceptedCredential;

        async fn accept(
            &self,
            token: &str,
            client: std::net::SocketAddr,
        ) -> Option<bytebite_code_engine::AcceptedCredential> {
            let holder = std::process::Command::new("/usr/sbin/lsof")
                .args(["-nP", "-Fpc", &format!("-iTCP@{client}")])
                .output()
                .map(|output| String::from_utf8_lossy(&output.stdout).replace('\n', " "))
                .unwrap_or_default();
            let accepted = self.0.accept_agent_credential(token, client).await;
            self.1
                .lock()
                .unwrap()
                .1
                .push(format!("{holder}accepted={}", accepted.is_some()));
            accepted
        }

        async fn handle(
            &self,
            caller: &bytebite_code_engine::AcceptedCredential,
            call: Option<bytebite_code_contracts::agent_calls::AgentCall>,
        ) -> Result<
            Option<bytebite_code_contracts::agent_calls::AgentReply>,
            bytebite_code_contracts::agent_calls::AgentCallFailure,
        > {
            let reply = self.0.agent_call(caller, call).await;
            if let Ok(Some(bytebite_code_contracts::agent_calls::AgentReply::Capabilities(
                answer,
            ))) = &reply
            {
                self.1
                    .lock()
                    .unwrap()
                    .0
                    .push(answer.caller.session_id.clone());
            }
            reply
        }
    }

    /// GEN-302 slice 7, once: an OpenCode Turn in Full access calls the
    /// app's `capabilities` through the endpoint as its own Session, with no
    /// Request.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live: runs real OpenCode Turns"]
    async fn live_opencode_calls_capabilities_as_its_own_session_without_a_request() {
        let live = Live::new().await;
        let endpoint = Arc::new(bytebite_code_agent_endpoint::AgentEndpoint::bind().unwrap());
        live.engine.set_agent_endpoint(endpoint.url().to_string());
        let calls = Arc::new(LiveCalls(live.engine.clone(), Default::default()));
        let (serving, handler) = (endpoint.clone(), calls.clone());
        tokio::spawn(async move { serving.serve(handler).await });
        let session = live.start(
            "Call the bytebite-code capabilities tool exactly once, then reply with only the caller session_id it returned.",
        );
        live.settled_or_asking(&session, 1, true).await;
        live.record("slice 7 capabilities", &session);
        let saved = live.engine.detail(&session).unwrap().session;
        let tools: Vec<_> = saved
            .items
            .iter()
            .filter_map(|item| item.work.as_ref().map(|work| work.title.clone()))
            .collect();
        let (answered, holders) = calls.1.lock().unwrap().clone();
        println!(
            "LIVE slice 7: requests {} answered {answered:?} tool items {tools:?} connections {holders:?}",
            saved.requests.len()
        );
        let status = status(&live, &session, 0);
        endpoint.close();
        live.finish(&[&session]).await;
        assert_eq!(status, TurnStatus::Completed);
        assert!(saved.requests.is_empty(), "{:?}", saved.requests);
        assert!(answered.contains(&session), "{answered:?}");
    }

    /// Binds the app's endpoint for `engine` and answers it as the host does.
    fn serve_endpoint(
        engine: &Engine,
    ) -> (
        Arc<bytebite_code_agent_endpoint::AgentEndpoint>,
        Arc<LiveCalls>,
    ) {
        let endpoint = Arc::new(bytebite_code_agent_endpoint::AgentEndpoint::bind().unwrap());
        engine.set_agent_endpoint(endpoint.url().to_string());
        let calls = Arc::new(LiveCalls(engine.clone(), Default::default()));
        let (serving, handler) = (endpoint.clone(), calls.clone());
        tokio::spawn(async move { serving.serve(handler).await });
        (endpoint, calls)
    }

    fn bytebite_code_runtime_executable() -> bytebite_code_runtime::ProviderExecutable {
        bytebite_code_runtime::ProviderExecutable {
            binary: "opencode",
            product: "OpenCode",
            home_folders: &[".opencode/bin"],
            names_searched_folders: true,
        }
    }

    async fn wait_long(limit: Duration, mut condition: impl FnMut() -> bool) {
        timeout(limit, async {
            while !condition() {
                sleep(Duration::from_millis(200)).await;
            }
        })
        .await
        .expect("live deadline");
    }

    fn status(live: &Live, session: &str, position: usize) -> TurnStatus {
        live.engine.detail(session).unwrap().session.turns[position].status
    }

    /// OL1 and OL2: a first message and a follow-up on one runtime, then a
    /// restart, `session/load` and a follow-up after it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live: runs real OpenCode Turns"]
    async fn live_first_message_follow_up_restart_and_resume() {
        let live = Live::new().await;
        // The app's endpoint, as the host serves it, so each `opencode acp` gets its entry; the
        // connections it accepts are printed by holder process, never with their credential.
        let (endpoint, calls) = serve_endpoint(&live.engine);
        let session = live.start("Reply with only the word one.");
        live.settled_or_asking(&session, 1, false).await;
        live.follow(&session, "Reply with only the word two.");
        live.settled_or_asking(&session, 2, false).await;
        live.record("OL1", &session);
        // OpenCode's own report replaced the seed: its label for the model
        // was in no seed.
        let learned = live
            .engine
            .read_settings()
            .unwrap()
            .settings
            .into_iter()
            .find(|setting| setting.key == learned_free_model().key)
            .map(|setting| setting.value)
            .unwrap();
        println!("LIVE OL1 learned options: {learned}");
        let label = learned["opencode"]["labels"][FREE_MODEL].clone();
        let before = calls.1.lock().unwrap().1.clone();
        println!("LIVE OL1 endpoint connections: {before:?}");
        // The handler holds the engine: let it go with the endpoint, so the old
        // engine releases the store before the relaunch opens it.
        endpoint.close();
        wait_long(Duration::from_secs(10), || Arc::strong_count(&calls) == 1).await;
        drop(calls);
        let live = live.reopen().await;
        let (endpoint, calls) = serve_endpoint(&live.engine);
        live.follow(&session, "Reply with only the word three.");
        live.settled_or_asking(&session, 3, false).await;
        live.record("OL2", &session);
        let after = calls.1.lock().unwrap().1.clone();
        println!("LIVE OL2 endpoint connections: {after:?}");
        endpoint.close();
        let statuses: Vec<_> = (0..3).map(|turn| status(&live, &session, turn)).collect();
        let usage: Vec<_> = live
            .engine
            .detail(&session)
            .unwrap()
            .session
            .turns
            .iter()
            .map(|turn| turn.progress.as_ref().and_then(|progress| progress.usage))
            .collect();
        live.finish(&[&session]).await;
        assert_eq!(statuses, [TurnStatus::Completed; 3]);
        assert!(label.is_string(), "OpenCode reported no label: {label}");
        assert!(
            usage.iter().all(|usage| usage.is_some_and(|usage| {
                usage.source == bytebite_code_contracts::TurnUsageSource::OpenCodePromptResult
                    && usage.coverage == bytebite_code_contracts::TurnUsageCoverage::Complete
            })),
            "{usage:?}"
        );
    }

    /// OL4: Stop during a command, and the command's process is gone
    /// afterwards.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live: runs real OpenCode Turns"]
    async fn live_stop_during_a_command_ends_its_process() {
        let live = Live::new().await;
        let session = live.start(
            "Run the shell command `sleep 47` with your shell tool and wait for it to finish. Then reply done.",
        );
        let running = || {
            live.engine.detail(&session).is_ok_and(|detail| {
                detail.session.items.iter().any(|item| {
                    item.kind == ItemKind::CommandExecution
                        && item
                            .work
                            .as_ref()
                            .is_some_and(|work| work.title.contains("sleep 47"))
                })
            })
        };
        wait_long(TURN_LIMIT, running).await;
        sleep(Duration::from_secs(2)).await;
        let sleeping_before = sleeping("sleep 47");
        let turn = live.engine.detail(&session).unwrap().session.turns[0]
            .id
            .clone();
        let stopped = live.engine.dispatch(Command::Interrupt {
            command_id: "stop".into(),
            session_id: session.clone(),
            turn_id: turn,
        });
        assert!(stopped.accepted, "{stopped:?}");
        live.settled_or_asking(&session, 1, false).await;
        sleep(Duration::from_secs(2)).await;
        let sleeping_after = sleeping("sleep 47");
        println!(
            "LIVE OL4: `sleep 47` processes before Stop {sleeping_before}, after {sleeping_after}"
        );
        live.record("OL4", &session);
        let turn_status = status(&live, &session, 0);
        let command = live
            .engine
            .detail(&session)
            .unwrap()
            .session
            .items
            .into_iter()
            .find(|item| item.kind == ItemKind::CommandExecution)
            .unwrap();
        live.finish(&[&session]).await;
        assert_eq!(turn_status, TurnStatus::Interrupted);
        assert_eq!(sleeping_after, 0);
        assert!(command.completed, "the stopped command is still running");
        assert_eq!(
            command.work.map(|work| work.status),
            Some(WorkStatus::Interrupted)
        );
    }

    fn sleeping(pattern: &str) -> usize {
        let output = std::process::Command::new("/usr/bin/pgrep")
            .args(["-f", pattern])
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).lines().count()
    }

    /// OL5: one question answered on its card.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live: runs real OpenCode Turns"]
    async fn live_question_answered_on_its_card() {
        let live = Live::new().await;
        let session = live.start(
            "Use your question tool to ask me whether I prefer Red or Blue, offering exactly those two options. After I answer, reply with only my choice.",
        );
        live.settled_or_asking(&session, 1, true).await;
        let request = live.pending(&session);
        let question = request.question.clone().expect("a question card");
        let first = &question.questions[0];
        let blue = first
            .options
            .iter()
            .find(|option| option.label.contains("Blue"))
            .expect("a Blue option");
        let answered = live.engine.dispatch(Command::AnswerQuestion {
            command_id: "answer".into(),
            session_id: session.clone(),
            request_id: request.id.clone(),
            answers: vec![QuestionAnswer {
                question_id: first.id.clone(),
                option_ids: vec![blue.id.clone()],
                text: String::new(),
            }],
        });
        assert!(answered.accepted, "{answered:?}");
        live.settled_or_asking(&session, 1, false).await;
        live.record("OL5", &session);
        let turn_status = status(&live, &session, 0);
        let replies = items(&live.engine, &session, ItemKind::AssistantMessage);
        live.finish(&[&session]).await;
        assert_eq!(turn_status, TurnStatus::Completed);
        assert!(
            replies.iter().any(|reply| reply.contains("Blue")),
            "{replies:?}"
        );
    }

    /// OL6: one delegation to a subagent that works on after its Turn, the
    /// user stops the background task carrying it, then a follow-up.
    /// OpenCode's prompt ends while its child works (observed), so this stops
    /// the child where it really runs: between Turns. The stop closes the
    /// process, so the child ends stopped and its `sleep 127` with it, and
    /// the follow-up reopens the same conversation with `session/load` in a
    /// new process (D-76).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live: runs real OpenCode Turns"]
    async fn live_stopping_a_childs_task_ends_it_and_the_next_turn_resumes() {
        use bytebite_code_contracts::{BackgroundTaskState, SubagentState};
        let live = Live::new().await;
        let session = live.start(
            "Use the subagent tool exactly once: start a `general` subagent with the \
             description `Sleep probe` and the prompt `Run the shell command: sleep 127. \
             Then reply: slept.` After launching it, do not wait for it: reply at once \
             with the single word: launched.",
        );
        let child = || {
            live.engine
                .detail(&session)
                .unwrap()
                .session
                .items
                .into_iter()
                .find(|item| item.kind == ItemKind::Subagent)
        };
        let child_sleeping = || {
            live.engine.detail(&session).is_ok_and(|detail| {
                detail.session.items.iter().any(|item| {
                    item.child_item_id.is_some()
                        && item
                            .work
                            .as_ref()
                            .is_some_and(|work| work.title.contains("sleep 127"))
                })
            })
        };
        live.settled_or_asking(&session, 1, false).await;
        wait_long(TURN_LIMIT, child_sleeping).await;
        let carried = || {
            agent_tasks(&live.engine, &session)
                .into_iter()
                .find(|task| task.state == BackgroundTaskState::Running)
        };
        wait_long(Duration::from_secs(30), || carried().is_some()).await;
        let task = carried().unwrap();
        let reference = live
            .engine
            .detail(&session)
            .unwrap()
            .session
            .provider_conversation_reference;
        sleep(Duration::from_secs(2)).await;
        let sleeping_before = sleeping("sleep 127");
        let stop = live.engine.dispatch(Command::StopBackgroundTask {
            command_id: "stop-child".into(),
            session_id: session.clone(),
            task_id: task.id.clone(),
        });
        println!(
            "LIVE OL6: stopping the child's task accepted={}",
            stop.accepted
        );
        let closed = || {
            live.engine
                .read_session_control(&session)
                .is_ok_and(|control| !control.runtime_present)
        };
        wait_long(Duration::from_secs(30), || {
            agent_tasks(&live.engine, &session)
                .iter()
                .all(|task| !task.state.is_live())
                && closed()
        })
        .await;
        sleep(Duration::from_secs(2)).await;
        let sleeping_after = sleeping("sleep 127");
        println!(
            "LIVE OL6: `sleep 127` processes before the stop {sleeping_before}, after {sleeping_after}"
        );
        live.record("OL6 after the stop", &session);
        let stopped = child().unwrap().subagent.unwrap();
        let tasks = agent_tasks(&live.engine, &session);
        println!("LIVE OL6 child: {stopped:?}\n  tasks: {tasks:?}");
        live.follow(&session, "Reply with only the word again.");
        live.settled_or_asking(&session, 2, false).await;
        live.record("OL6 after the follow-up", &session);
        let statuses = (status(&live, &session, 0), status(&live, &session, 1));
        let saved = live.engine.detail(&session).unwrap().session;
        // The child's state after the follow-up: it never came back.
        let after = child().unwrap().subagent.unwrap().state;
        live.finish(&[&session]).await;
        assert!(stop.accepted, "{stop:?}");
        assert_eq!(stopped.state, SubagentState::Stopped);
        assert_eq!(stopped.role.as_deref(), Some("general"));
        assert!(tasks.iter().all(ended_stopped), "{tasks:?}");
        assert!(sleeping_before > 0, "the child's command was not running");
        assert_eq!(sleeping_after, 0);
        assert_eq!(statuses, (TurnStatus::Completed, TurnStatus::Completed));
        assert_eq!(saved.provider_conversation_reference, reference);
        assert_eq!(after, SubagentState::Stopped);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_without_steering_reports_it_only_for_the_working_turn() {
    let fixture = Fixture::new("no-steering");
    let engine = fixture.open();
    configured(&engine, &fixture.workspace).await;
    let session = start(&engine);
    let summary = || engine.read_session_control(&session).unwrap().summary;
    wait(|| summary().steering_unavailable == Some(true)).await;
    assert!(summary().steerable_turn_id.is_none());
    let stopped = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: engine.detail(&session).unwrap().session.turns[0].id.clone(),
    });
    assert!(stopped.accepted, "{stopped:?}");
    wait_turn(&engine, &session, 1).await;
    assert!(summary().steering_unavailable.is_none());
    engine.shutdown().await;
}
