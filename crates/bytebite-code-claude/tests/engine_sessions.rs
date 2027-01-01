use bytebite_code_claude::ClaudeProvider;
use bytebite_code_contracts::{
    Command, InteractionMode, ItemKind, ModelMode, ModelSelection, TurnStatus, WorkModes,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider_test_support::{
    liveness::process_exists,
    staged_provider::{LaunchField, StagedProvider, provider_path, scripted_peer},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

struct Fixture {
    root: TempDir,
    workspace: PathBuf,
    control: PathBuf,
    executable: PathBuf,
    other_control: PathBuf,
    other_executable: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let control = root.path().join("control");
        let other_control = root.path().join("other-control");
        for path in [&workspace, &control, &other_control] {
            fs::create_dir(path).unwrap();
        }
        let peer = scripted_peer("bytebite-code-scripted-claude");
        let wrapper = |control: &Path| {
            fs::write(control.join("scenario"), "resume").unwrap();
            StagedProvider::new(&peer)
                .variable("BYTEBITE_CODE_CLAUDE_CONTROL_DIR", control)
                .variable_from_file("BYTEBITE_CODE_CLAUDE_SCENARIO", control.join("scenario"))
                .record(control.join("invocations"), ' ', [LaunchField::Arguments])
                .stage(control, "claude")
        };
        let executable = wrapper(&control);
        let other_executable = wrapper(&other_control);
        Self {
            root,
            workspace,
            control,
            executable,
            other_control,
            other_executable,
        }
    }
    fn open_named(&self) -> Engine {
        let registry = ProviderRegistry::new(
            "claude",
            Arc::new(ClaudeProvider::new(self.executable.clone())),
        )
        .unwrap()
        .with_named_provider_factory(|profile| {
            Arc::new(
                ClaudeProvider::new(PathBuf::from(profile.executable_path.as_ref().unwrap()))
                    .with_home(PathBuf::from(&profile.config_home)),
            )
        });
        Engine::open_with_registry(
            self.workspace.clone(),
            registry,
            self.root.path().join("store"),
        )
    }

    fn open(&self, primary: &str) -> Engine {
        let original = Arc::new(ClaudeProvider::new(self.executable.clone()));
        let other = Arc::new(ClaudeProvider::new(self.other_executable.clone()));
        let registry = if primary == "claude" {
            let mut registry = ProviderRegistry::new("claude", original).unwrap();
            registry.register("other", other).unwrap();
            registry
        } else {
            let mut registry = ProviderRegistry::new("other", other).unwrap();
            registry.register("claude", original).unwrap();
            registry
        };
        Engine::open_with_registry(
            self.workspace.clone(),
            registry,
            self.root.path().join("store"),
        )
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

async fn ready(engine: &Engine, workspace: &Path) {
    engine.start_provider_checks();
    wait(|| engine.snapshot().draft.is_some_and(|setup| !setup.checking)).await;
    let setup = engine.snapshot().draft.unwrap();
    assert!(setup.selection.is_some(), "setup failed: {setup:?}");
    let receipt = engine.dispatch(Command::Configure {
        command_id: "select-haiku".into(),
        workspace: workspace.to_string_lossy().into_owned(),
        model: Some("haiku".into()),
        effort: Some("medium".into()),
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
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

fn start(engine: &Engine) -> String {
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first message".into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    receipt.session_id.unwrap()
}

fn follow(engine: &Engine, session: &str, id: &str) {
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: id.into(),
        session_id: session.into(),
        text: "follow-up message".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

fn prompts(control: &Path) -> Vec<serde_json::Value> {
    journal(control, "prompts.jsonl")
}

fn journal(control: &Path, name: &str) -> Vec<serde_json::Value> {
    fs::read_to_string(control.join(name))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn select_model(engine: &Engine, session: &str, id: &str, model: &str, effort: &str) {
    let provider_instance = engine
        .read_session_control(session)
        .unwrap()
        .summary
        .provider_instance;
    let revision = engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == provider_instance)
        .unwrap()
        .catalog_revision
        .unwrap();
    let adjusted = engine.dispatch(Command::ConfigureSessionModel {
        command_id: id.into(),
        session_id: session.into(),
        expected_provider_instance: provider_instance,
        expected_catalog_revision: revision,
        model_selection: ModelSelection {
            provider: "Claude".into(),
            model: model.into(),
            effort: Some(effort.into()),
            modes: vec![],
        },
    });
    assert!(adjusted.accepted, "{adjusted:?}");
}

/// The setup fails before the prompt is written, so the Session takes the next
/// message; once a prompt was written and its conversation is not confirmed, it
/// does not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_prompt_held_back_by_ultracode_can_be_sent_again_without_it() {
    let fixture = Fixture::new();
    let available = fixture.control.join("ultracode-available");
    fs::write(&available, "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let chosen = engine.dispatch(Command::Configure {
        command_id: "ultracode".into(),
        workspace: fixture.workspace.to_string_lossy().into_owned(),
        model: Some("scripted-model".into()),
        effort: Some("medium".into()),
        project_id: None,
        modes: vec![ModelMode::Ultracode],
        provider_instance: None,
    });
    assert!(chosen.accepted, "{chosen:?}");
    fs::remove_file(&available).unwrap();
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let summary = || engine.read_session_control(&session).unwrap().summary;
    assert_eq!(summary().latest_turn_status, TurnStatus::Failed);
    assert!(summary().prompt_unsent);
    assert_eq!(summary().continuation_unavailable_reason, None);
    assert!(!fixture.control.join("prompts.jsonl").exists());

    select_model(&engine, &session, "plain", "scripted-model", "medium");
    let sent = engine.dispatch(Command::SendMessage {
        command_id: "again".into(),
        session_id: session.clone(),
        text: "first message".into(),
    });
    assert!(sent.accepted, "{sent:?}");
    assert!(!summary().prompt_unsent);
    wait_turn(&engine, &session, 2).await;
    assert_eq!(summary().latest_turn_status, TurnStatus::Completed);
    assert!(summary().provider_conversation_reference.is_some());
    engine.shutdown().await;
}

fn select_mode(
    engine: &Engine,
    session: &str,
    id: &str,
    runtime: &str,
    interaction: InteractionMode,
) {
    let adjusted = engine.dispatch(Command::ConfigureWorkModes {
        command_id: id.into(),
        expected_provider_instance: "claude".into(),
        expected_draft_revision: None,
        session_id: Some(session.into()),
        modes: WorkModes {
            runtime_mode: runtime.into(),
            interaction_mode: interaction,
        },
    });
    assert!(adjusted.accepted, "{adjusted:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_reuses_its_runtime_and_acknowledges_each_changed_setting() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert!(
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    );

    select_model(&engine, &session, "raise-effort", "haiku", "high");
    follow(&engine, &session, "new-effort");
    wait_turn(&engine, &session, 2).await;
    select_model(&engine, &session, "pick-model", "scripted-model", "high");
    follow(&engine, &session, "new-model");
    wait_turn(&engine, &session, 3).await;
    select_mode(
        &engine,
        &session,
        "pick-mode",
        "auto",
        InteractionMode::Default,
    );
    follow(&engine, &session, "new-mode");
    wait_turn(&engine, &session, 4).await;
    follow(&engine, &session, "same-settings");
    wait_turn(&engine, &session, 5).await;

    let all = prompts(&fixture.control);
    assert_eq!(all.len(), 5);
    for prompt in &all {
        assert_eq!(prompt["pid"], all[0]["pid"]);
        assert_eq!(prompt["session"], all[0]["session"]);
    }
    assert!(
        all.windows(2)
            .all(|pair| pair[0]["uuid"] != pair[1]["uuid"])
    );
    assert_eq!(all[1]["effort"], "high");
    assert_eq!(all[2]["model"], "scripted-model");
    assert_eq!(all[3]["mode"], "auto");
    let wire = journal(&fixture.control, "turn-wire.jsonl");
    assert_eq!(wire.len(), 11, "{wire:?}");
    assert_eq!(wire[0]["event"], "prompt");
    for (triplet, subtype) in wire[1..10].as_chunks::<3>().0.iter().zip([
        "apply_flag_settings",
        "set_model",
        "set_permission_mode",
    ]) {
        assert_eq!(triplet[0]["event"], "settings-request");
        assert_eq!(triplet[0]["request"]["subtype"], subtype);
        assert_eq!(triplet[1]["event"], "settings-ack");
        assert_eq!(triplet[1]["id"], triplet[0]["id"]);
        assert_eq!(triplet[2]["event"], "prompt");
    }
    assert_eq!(wire[10]["event"], "prompt");
    for turn in engine.detail(&session).unwrap().session.turns {
        assert_eq!(turn.status, TurnStatus::Completed, "{:?}", turn.error);
    }
    let invocations = fs::read_to_string(fixture.control.join("invocations")).unwrap();
    let mut launches = invocations
        .lines()
        .filter(|line| line.contains("--session-id") || line.contains("--resume"));
    let launch = launches.next().unwrap();
    assert!(launches.next().is_none());
    // A persistent shell cwd would leak into the next prompt's system/init.
    let mut args = launch.split_whitespace();
    args.find(|arg| *arg == "--settings").unwrap();
    let settings: serde_json::Value = serde_json::from_str(args.next().unwrap()).unwrap();
    assert_eq!(
        settings["env"]["CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR"],
        "1"
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_replaces_an_unpinned_runtime_after_refused_or_missing_settings_acknowledgement() {
    async fn check(behavior: &str) {
        let fixture = Fixture::new();
        let engine = fixture.open("claude");
        ready(&engine, &fixture.workspace).await;
        let session = start(&engine);
        wait_turn(&engine, &session, 1).await;
        let first = prompts(&fixture.control).remove(0);
        fs::write(fixture.control.join("settings-response"), behavior).unwrap();
        fs::write(
            fixture.control.join("require-exited-before-prompt"),
            first["pid"].to_string(),
        )
        .unwrap();

        select_model(&engine, &session, "pick-model", "scripted-model", "high");
        follow(&engine, &session, "new-settings");
        wait_turn(&engine, &session, 2).await;

        let saved = engine.detail(&session).unwrap().session;
        assert_eq!(
            saved.turns[1].status,
            TurnStatus::Completed,
            "{:?}",
            saved.turns[1].error
        );
        assert_eq!(
            saved
                .items
                .iter()
                .filter(|item| item.kind == ItemKind::UserMessage)
                .count(),
            2
        );
        let all = prompts(&fixture.control);
        assert_eq!(all.len(), 2);
        assert_ne!(all[1]["pid"], first["pid"]);
        assert_eq!(all[1]["session"], first["session"]);
        assert_eq!(all[1]["model"], "scripted-model");
        assert_eq!(all[1]["effort"], "high");
        let wire = journal(&fixture.control, "turn-wire.jsonl");
        assert_eq!(wire[1]["event"], "settings-request");
        assert_eq!(wire[1]["pid"], first["pid"]);
        assert_eq!(wire[1]["request"]["subtype"], "set_model");
        let events: Vec<_> = wire
            .iter()
            .map(|entry| entry["event"].as_str().unwrap())
            .collect();
        if behavior == "refuse" {
            assert_eq!(
                events,
                ["prompt", "settings-request", "settings-refused", "prompt"]
            );
        } else {
            assert_eq!(events, ["prompt", "settings-request", "prompt"]);
        }
        engine.shutdown().await;
    }
    tokio::join!(check("refuse"), check("timeout"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_launches_with_plan_restrictions_and_replaces_again_when_leaving_plan() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;

    for (index, id, interaction, expected_mode, tools) in [
        (1, "plan", InteractionMode::Plan, "plan", "EnterPlanMode"),
        (
            2,
            "default",
            InteractionMode::Default,
            "default",
            "EnterPlanMode,ExitPlanMode",
        ),
    ] {
        let old = prompts(&fixture.control).pop().unwrap();
        fs::write(
            fixture.control.join("require-exited-before-prompt"),
            old["pid"].to_string(),
        )
        .unwrap();
        select_mode(
            &engine,
            &session,
            &format!("select-{id}"),
            "manual",
            interaction,
        );
        follow(&engine, &session, id);
        wait_turn(&engine, &session, index + 1).await;
        let all = prompts(&fixture.control);
        assert_ne!(all[index]["pid"], old["pid"]);
        assert_eq!(all[index]["session"], old["session"]);
        assert_eq!(all[index]["mode"], expected_mode);
        assert_eq!(all[index]["disallowedTools"], tools);
        assert_eq!(
            engine.detail(&session).unwrap().session.turns[index].status,
            TurnStatus::Completed
        );
    }
    assert!(
        journal(&fixture.control, "turn-wire.jsonl")
            .iter()
            .all(|entry| entry["event"] == "prompt")
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_rejects_a_reported_model_mismatch_after_a_live_acknowledgement() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    fs::write(fixture.control.join("report-model-mismatch"), "").unwrap();
    select_model(&engine, &session, "pick-model", "scripted-model", "medium");
    follow(&engine, &session, "new-model");
    wait_turn(&engine, &session, 2).await;
    let saved = engine.detail(&session).unwrap().session;
    let turn = &saved.turns[1];
    assert_eq!(turn.status, TurnStatus::Failed);
    assert!(turn.error.as_deref().unwrap().contains("Claude model mismatch: requested scripted-model or scripted-model, reported unexpected-model"));
    assert!(
        saved
            .items
            .iter()
            .all(|item| item.turn_id != turn.id || item.kind == ItemKind::UserMessage)
    );
    let wire = journal(&fixture.control, "turn-wire.jsonl");
    let events: Vec<_> = wire
        .iter()
        .map(|entry| entry["event"].as_str().unwrap())
        .collect();
    assert_eq!(
        events,
        ["prompt", "settings-request", "settings-ack", "prompt"]
    );
    assert!(wire.iter().all(|entry| entry["pid"] == wire[0]["pid"]));
    engine.shutdown().await;
}

async fn select_named_profile(
    fixture: &Fixture,
) -> (
    Engine,
    bytebite_code_contracts::ProviderProfile,
    bytebite_code_contracts::ProviderProfileConfig,
) {
    use bytebite_code_contracts::{ProviderDriver, ProviderProfileConfig};
    let home = fixture.root.path().join("profile-home");
    fs::create_dir(&home).unwrap();
    let engine = fixture.open_named();
    ready(&engine, &fixture.workspace).await;
    let config = ProviderProfileConfig {
        driver: ProviderDriver::Claude,
        display_name: "Claude profile".into(),
        config_home: home.to_str().unwrap().into(),
        executable_path: Some(fixture.executable.to_str().unwrap().into()),
    };
    let added = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-profile".into(),
        config: config.clone(),
    });
    assert!(added.accepted, "{added:?}");
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    let selected = engine.dispatch(Command::SelectProvider {
        command_id: "select-profile".into(),
        provider_instance: profile.provider_instance.clone(),
    });
    assert!(selected.accepted, "{selected:?}");
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|draft| !draft.checking && draft.selection.is_some())
    })
    .await;
    (engine, profile, config)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editing_a_profile_executable_closes_its_quiet_attachment_before_a_followup() {
    let fixture = Fixture::new();
    let (engine, profile, mut config) = select_named_profile(&fixture).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let original = prompts(&fixture.control);
    let pid = original[0]["pid"].as_u64().unwrap() as u32;
    let alive = || process_exists(pid);
    assert!(
        alive(),
        "quiet process should still be alive before the edit"
    );

    config.executable_path = Some(fixture.other_executable.to_str().unwrap().into());
    let edited = engine.dispatch(Command::EditProviderProfile {
        command_id: "edit-profile".into(),
        profile_id: profile.id,
        expected_revision: profile.revision,
        config,
    });
    assert!(edited.accepted, "{edited:?}");
    wait(|| !alive()).await;
    fs::copy(
        fixture.control.join("session"),
        fixture.other_control.join("session"),
    )
    .unwrap();
    follow(&engine, &session, "after-profile-edit");
    wait_turn(&engine, &session, 2).await;
    let replacement = prompts(&fixture.other_control);
    assert_eq!(replacement.len(), 1);
    assert_ne!(replacement[0]["pid"], original[0]["pid"]);
    assert_eq!(replacement[0]["session"], original[0]["session"]);
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[1].status,
        TurnStatus::Completed
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn profile_edit_during_claude_initialization_blocks_the_first_prompt() {
    profile_edit_before_prompt(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn profile_edit_after_claude_settings_ack_blocks_the_followup_prompt() {
    profile_edit_before_prompt(true).await;
}

#[tokio::test]
async fn stopping_a_followup_before_claude_wakes_writes_no_second_prompt() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;

    // On this current-thread runtime both commands commit before the
    // attachment can wake and write the follow-up to Claude.
    follow(&engine, &session, "follow-before-stop");
    let turn = engine.detail(&session).unwrap().session.turns[1].id.clone();
    let receipt = engine.dispatch(Command::Interrupt {
        command_id: "stop-before-write".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait_turn(&engine, &session, 2).await;
    let status = engine.detail(&session).unwrap().session.turns[1].status;
    let sent = prompts(&fixture.control).len();
    follow(&engine, &session, "next-intentional-send");
    wait_turn(&engine, &session, 3).await;
    engine.shutdown().await;
    assert_eq!(sent, 1, "the stopped follow-up reached Claude");
    assert_eq!(status, TurnStatus::Interrupted);
    assert_eq!(prompts(&fixture.control).len(), 2);
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[2].status,
        TurnStatus::Completed
    );
}

async fn profile_edit_before_prompt(warm: bool) {
    let fixture = Fixture::new();
    let (engine, profile, mut config) = select_named_profile(&fixture).await;
    let (turn_count, pending_request) = if warm {
        fs::write(fixture.control.join("background-tasks"), "").unwrap();
        let session = start(&engine);
        wait_turn(&engine, &session, 1).await;
        fs::write(fixture.control.join("wake-after-settings-ack"), "").unwrap();
        let model = engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .latest_model_selection
            .model;
        select_model(&engine, &session, "raise-effort", &model, "high");
        follow(&engine, &session, "warm-prompt");
        let read = || engine.read_session_control(&session).unwrap();
        wait(|| !read().pending_requests.is_empty()).await;
        assert!(
            journal(&fixture.control, "turn-wire.jsonl")
                .iter()
                .any(|event| event["event"] == "settings-ack")
        );
        let request = read().pending_requests[0].id.clone();
        (2, Some((session, request)))
    } else {
        fs::write(fixture.control.join("hold-initialize"), "").unwrap();
        (1, None)
    };
    let session = match &pending_request {
        Some((session, _)) => session.clone(),
        None => {
            let session = start(&engine);
            wait(|| fixture.control.join("initialize-waiting").exists()).await;
            session
        }
    };
    config.executable_path = Some(fixture.other_executable.to_str().unwrap().into());
    let edited = engine.dispatch(Command::EditProviderProfile {
        command_id: "edit-before-prompt".into(),
        profile_id: profile.id,
        expected_revision: profile.revision,
        config,
    });
    assert!(edited.accepted, "{edited:?}");
    if let Some((_, request_id)) = pending_request {
        let answer = engine.dispatch(Command::AnswerRequest {
            command_id: "deny-leading-tool".into(),
            session_id: session.clone(),
            request_id,
            option_id: "deny".into(),
        });
        assert!(answer.accepted, "{answer:?}");
    } else {
        fs::remove_file(fixture.control.join("hold-initialize")).unwrap();
    }
    wait_turn(&engine, &session, turn_count).await;
    let wire = fixture.control.join("turn-wire.jsonl");
    let sent = if wire.exists() {
        journal(&fixture.control, "turn-wire.jsonl")
            .iter()
            .filter(|entry| entry["event"] == "prompt")
            .count()
    } else {
        0
    };
    assert_eq!(sent, usize::from(warm), "old process received the prompt");
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[turn_count - 1].status,
        TurnStatus::Failed
    );
    engine.shutdown().await;
}

// The install is a symlink the test points at a moved, rewritten shell
// script; Windows makes symlinks only with Developer Mode or elevation, and
// its provider is no script to rewrite.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_moved_newer_install_runs_the_next_turn_and_refreshes_the_catalog() {
    let fixture = Fixture::new();
    let bin = fixture.root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let link = bin.join("claude");
    std::os::unix::fs::symlink(&fixture.executable, &link).unwrap();
    let engine = Engine::open(
        fixture.workspace.clone(),
        Arc::new(ClaudeProvider::installed(
            bytebite_code_claude::ExecutableSearch::new(vec![bin], None, vec![]),
        )),
        fixture.root.path().join("store"),
    );
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    wait(|| {
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    })
    .await;
    let reference = engine
        .detail(&session)
        .unwrap()
        .session
        .provider_conversation_reference;

    let first = prompts(&fixture.control);
    assert_eq!(first.len(), 1);
    let pid = &first[0]["pid"];
    fs::write(
        fixture.control.join("require-exited-before-prompt"),
        pid.to_string(),
    )
    .unwrap();

    let moved = fixture.root.path().join("updated-claude");
    fs::rename(&fixture.executable, &moved).unwrap();
    let script = fs::read_to_string(&moved).unwrap().replacen(
        "#!/bin/sh\n",
        "#!/bin/sh\nif [ \"$1\" = '--version' ]; then echo '2.1.312 (Claude Code)'; exit 0; fi\n",
        1,
    );
    fs::write(&moved, script).unwrap();
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&moved, &link).unwrap();

    follow(&engine, &session, "after-update");
    wait_turn(&engine, &session, 2).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns[1].status, TurnStatus::Completed);
    assert_eq!(detail.provider_conversation_reference, reference);
    let prompts = prompts(&fixture.control);
    assert_eq!(prompts.len(), 2);
    assert_ne!(prompts[1]["pid"], *pid);
    assert_eq!(prompts[1]["session"], first[0]["session"]);
    let moved = moved.canonicalize().unwrap().to_str().unwrap().to_owned();
    wait(|| {
        engine
            .snapshot()
            .draft
            .and_then(|setup| setup.availability)
            .is_some_and(|availability| {
                availability.executable == moved && availability.version == "2.1.312 (Claude Code)"
            })
    })
    .await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_resumes_at_the_assistant_frame_on_a_distinct_session() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let source = start(&engine);
    wait_turn(&engine, &source, 1).await;
    follow(&engine, &source, "second");
    wait_turn(&engine, &source, 2).await;
    let original = engine.detail(&source).unwrap().session;
    let receipt = engine.dispatch(Command::CreateFork {
        command_id: "earlier".into(),
        session_id: source.clone(),
        turn_id: Some(original.turns[0].id.clone()),
    });
    assert!(receipt.accepted, "{receipt:?}");
    let fork = receipt.session_id.unwrap();
    follow(&engine, &fork, "branch");
    wait_turn(&engine, &fork, 1).await;
    let result = engine.detail(&fork).unwrap().session;
    assert_eq!(
        result.turns[0].status,
        TurnStatus::Completed,
        "{:?}",
        result.turns[0].error
    );
    let parent = original.provider_conversation_reference.unwrap();
    let child = result.provider_conversation_reference.unwrap();
    assert_ne!(parent, child);
    let launches = invocations(&fixture.control);
    let launch = launches
        .lines()
        .find(|line| line.contains("--fork-session"))
        .unwrap();
    assert!(launch.contains(&format!("--resume {parent}")));
    assert!(launch.contains(&format!("--session-id {child}")));
    assert!(launch.contains("--resume-session-at 22222222-2222-4222-8222-222222222222"));
    let sent = prompts(&fixture.control);
    assert_eq!(sent.last().unwrap()["session"], child);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restored_session_resumes_original_claude_instance_and_alias() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let first = engine.detail(&session).unwrap().session;
    assert_eq!(
        first.turns[0].status,
        TurnStatus::Completed,
        "{:?}",
        first.turns[0].error
    );
    assert_eq!(first.provider_instance, "claude");
    assert_eq!(first.turns[0].model_selection.model, "haiku");
    assert_eq!(
        first.turns[0].resolved_model.as_deref(),
        Some("claude-haiku-5-5")
    );
    let reference = first
        .provider_conversation_reference
        .clone()
        .expect("confirmed session reference");
    assert_eq!(
        fs::read_to_string(fixture.control.join("session")).unwrap(),
        reference
    );
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open("other");
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    follow(&engine, &session, "follow");
    wait_turn(&engine, &session, 2).await;
    let restored = engine.detail(&session).unwrap().session;
    assert_eq!(restored.provider_instance, "claude");
    assert_eq!(
        restored.provider_conversation_reference.as_deref(),
        Some(reference.as_str())
    );
    assert_eq!(
        restored.turns[1].status,
        TurnStatus::Completed,
        "{:?}",
        restored.turns[1].error
    );
    assert_eq!(
        restored.turns[0].resolved_model.as_deref(),
        Some("claude-haiku-5-5")
    );
    assert_eq!(restored.turns[1].model_selection.model, "haiku");
    assert_eq!(
        restored.turns[1].resolved_model.as_deref(),
        Some("claude-haiku-5-5")
    );
    assert!(!fixture.other_control.join("user-received").exists());
    engine.shutdown().await;
    drop(engine);
    let engine = fixture.open("other");
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.provider_instance, "claude");
    assert_eq!(
        saved.provider_conversation_reference.as_deref(),
        Some(reference.as_str())
    );
    assert_eq!(saved.turns[1].model_selection.model, "haiku");
    assert_eq!(
        saved.turns[1].resolved_model.as_deref(),
        Some("claude-haiku-5-5")
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_native_conversation_fails_followup_without_replacement() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[0].status,
        TurnStatus::Completed
    );
    let reference = engine
        .detail(&session)
        .unwrap()
        .session
        .provider_conversation_reference
        .unwrap();
    engine.shutdown().await;
    drop(engine);
    fs::remove_file(fixture.control.join("session")).unwrap();
    let engine = fixture.open("other");
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    follow(&engine, &session, "missing");
    wait_turn(&engine, &session, 2).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns[1].status, TurnStatus::Failed);
    assert_eq!(
        detail.provider_conversation_reference.as_deref(),
        Some(reference.as_str())
    );
    assert!(
        detail
            .items
            .iter()
            .any(|item| item.text == "follow-up message")
    );
    assert!(!fixture.control.join("session").exists());
    assert!(!fixture.other_control.join("user-received").exists());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_mode_verification_never_sends_the_user_message() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    fs::write(fixture.control.join("scenario"), "mode-mismatch").unwrap();
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns[0].status, TurnStatus::Failed);
    let error = detail.turns[0].error.as_deref().unwrap();
    assert!(error.contains("permission mode mismatch"), "{error}");
    assert!(detail.provider_conversation_reference.is_none());
    assert!(!fixture.control.join("user-received").exists());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_resumes_captured_queue_and_then_sends_persisted_next_selection() {
    let fixture = Fixture::new();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let reference = engine
        .detail(&session)
        .unwrap()
        .session
        .provider_conversation_reference
        .unwrap();
    let catalog = |engine: &Engine, instance: &str| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .into_iter()
            .find(|check| check.provider_instance == instance)
            .unwrap()
    };
    wait(|| catalog(&engine, "other").catalog_revision.is_some()).await;
    let original_catalog = catalog(&engine, "claude");
    let revision = original_catalog.catalog_revision.unwrap();
    let selection = |model: &str, effort: &str| ModelSelection {
        provider: original_catalog.provider.clone(),
        model: model.into(),
        effort: Some(effort.into()),
        modes: vec![],
    };
    let configure = |command_id: &str, instance: &str, revision: String, model_selection| {
        engine.dispatch(Command::ConfigureSessionModel {
            command_id: command_id.into(),
            session_id: session.clone(),
            expected_provider_instance: instance.into(),
            expected_catalog_revision: revision,
            model_selection,
        })
    };
    let captured = selection("scripted-model", "high");
    let next = selection("haiku", "low");
    let other_revision = catalog(&engine, "other").catalog_revision.unwrap();
    let mismatch = configure(
        "wrong-instance",
        "other",
        other_revision.clone(),
        captured.clone(),
    );
    assert!(!mismatch.accepted && mismatch.error.unwrap().contains("provider instance"));
    let mismatch = configure("wrong-catalog", "claude", other_revision, captured.clone());
    assert!(!mismatch.accepted && mismatch.error.unwrap().contains("catalog changed"));
    let configured = configure(
        "configure-captured",
        "claude",
        revision.clone(),
        captured.clone(),
    );
    assert!(configured.accepted, "{configured:?}");
    let paused = engine.dispatch(Command::PauseQueue {
        command_id: "pause".into(),
        session_id: session.clone(),
    });
    assert!(paused.accepted, "{paused:?}");
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue".into(),
        session_id: session.clone(),
        text: "captured queued message".into(),
        model_selection: captured.clone(),
    });
    assert!(queued.accepted, "{queued:?}");
    let configured = configure("configure-next", "claude", revision, next.clone());
    assert!(configured.accepted, "{configured:?}");
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open("other");
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    let restored = engine.detail(&session).unwrap().session;
    assert_eq!(restored.next_model_selection, Some(next.clone()));
    assert!(restored.queue.paused);
    assert_eq!(restored.queue.entries[0].model_selection, captured);
    let resume = engine.dispatch(Command::ResumeQueue {
        command_id: "resume".into(),
        session_id: session.clone(),
    });
    assert!(resume.accepted, "{resume:?}");
    wait_turn(&engine, &session, 2).await;
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open("other");
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    follow(&engine, &session, "direct");
    wait_turn(&engine, &session, 3).await;
    let restored = engine.detail(&session).unwrap().session;
    assert_eq!(
        restored.turns[0].model_selection,
        selection("haiku", "medium")
    );
    assert_eq!(restored.turns[1].model_selection, captured);
    assert_eq!(restored.turns[2].model_selection, next);
    assert_eq!(
        restored.provider_conversation_reference.as_deref(),
        Some(reference.as_str())
    );
    for turn in restored.turns {
        assert_eq!(turn.status, TurnStatus::Completed, "{:?}", turn.error);
    }
    let invocations = fs::read_to_string(fixture.control.join("invocations")).unwrap();
    let resumed: Vec<_> = invocations
        .lines()
        .filter(|args| args.contains("--resume"))
        .map(|args| {
            let args: Vec<_> = args.split_whitespace().collect();
            let value = |flag| args[args.iter().position(|arg| *arg == flag).unwrap() + 1];
            (value("--model"), value("--effort"), value("--resume"))
        })
        .collect();
    assert_eq!(
        resumed,
        [
            ("scripted-model", "high", reference.as_str()),
            ("haiku", "low", reference.as_str()),
        ]
    );
    assert!(!fixture.other_control.join("user-received").exists());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_elicitation_declines_unsupported_forms_and_correlates_consent() {
    use bytebite_code_contracts::{ItemKind, RequestStatus};
    use serde_json::{Value, json};

    for (option, response) in [
        (
            Some("once"),
            Some(json!({"action":"accept","content":{"approval":"allow_once","persist":false}})),
        ),
        (Some("decline"), Some(json!({"action":"decline"}))),
        (Some("cancel"), Some(json!({"action":"cancel"}))),
        (None, None),
    ] {
        let fixture = Fixture::new();
        fs::write(fixture.control.join("scenario"), "mcp-approval").unwrap();
        let engine = fixture.open("claude");
        ready(&engine, &fixture.workspace).await;
        let session_id = start(&engine);
        let control = || engine.read_session_control(&session_id).unwrap();
        wait(|| {
            let state = control();
            !state.pending_requests.is_empty()
                || state
                    .latest_turn
                    .is_some_and(|turn| !turn.status.is_active())
        })
        .await;
        let pending = control();
        let turn = pending.latest_turn.unwrap();
        assert_eq!(turn.status, TurnStatus::Working, "{:?}", turn.error);
        assert_eq!(pending.pending_requests.len(), 1);
        let request = &pending.pending_requests[0];
        assert_eq!(request.provider_reference, "mcp-consent");
        assert_eq!(request.subject, "Calendar");
        assert_eq!(request.scope, "calendar-tools");
        assert_eq!(request.reason, "Allow Claude to use Calendar?");
        assert_eq!(
            request
                .options
                .iter()
                .map(|option| option.id.as_str())
                .collect::<Vec<_>>(),
            ["once", "decline", "cancel"]
        );
        let answer = |command_id: &str, option: &str| {
            engine.dispatch(Command::AnswerRequest {
                command_id: command_id.into(),
                session_id: session_id.clone(),
                request_id: request.id.clone(),
                option_id: option.into(),
            })
        };
        if let Some(option) = option {
            assert!(answer("answer-elicitation", option).accepted);
        } else {
            assert!(
                engine
                    .dispatch(Command::Interrupt {
                        command_id: "stop-elicitation".into(),
                        session_id: session_id.clone(),
                        turn_id: turn.id,
                    })
                    .accepted
            );
            assert!(control().pending_requests.is_empty());
            assert!(!answer("answer-after-stop", "once").accepted);
            fs::write(fixture.control.join("terminal"), "").unwrap();
        }
        wait_turn(&engine, &session_id, 1).await;
        let saved = engine.detail(&session_id).unwrap().session;
        assert_eq!(
            saved.turns[0].status,
            if option.is_some() {
                TurnStatus::Completed
            } else {
                TurnStatus::Interrupted
            }
        );
        let receipt = &saved.requests[0];
        assert_eq!(
            receipt.status,
            if option.is_some() {
                RequestStatus::Resolved
            } else {
                RequestStatus::Cancelled
            }
        );
        assert_eq!(receipt.selected_option.as_deref(), option);
        assert_eq!(receipt.response_submitted, option.is_some());
        assert!(!receipt.uncertain);
        let notices = saved
            .items
            .iter()
            .filter(|item| item.kind == ItemKind::Notice)
            .collect::<Vec<_>>();
        assert_eq!(notices.len(), 2);
        assert!(notices[0].text.contains("URL"));
        assert!(notices[1].text.contains("form input"));

        let mut expected = vec![
            json!({"subtype":"success","request_id":"mcp-url","response":{"action":"decline"}}),
            json!({"subtype":"success","request_id":"mcp-input","response":{"action":"decline"}}),
        ];
        if let Some(response) = response {
            expected
                .push(json!({"subtype":"success","request_id":"mcp-consent","response":response}));
        }
        let answers = fs::read_to_string(fixture.control.join("mcp-answers.jsonl")).unwrap();
        let answers = answers
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(answers, expected);
        engine.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn question_withdrawal_and_tool_confirmation_have_distinct_durable_receipts() {
    use bytebite_code_contracts::{QuestionAnswer, RequestStatus};

    for (scenario, send_answer, expected_status, uncertain) in [
        ("question-cancel", false, RequestStatus::Cancelled, false),
        ("question-cancel", true, RequestStatus::Cancelled, true),
        ("question", true, RequestStatus::Resolved, false),
    ] {
        let fixture = Fixture::new();
        fs::write(fixture.control.join("scenario"), scenario).unwrap();
        let engine = fixture.open("claude");
        ready(&engine, &fixture.workspace).await;
        let session_id = start(&engine);
        let control = || engine.read_session_control(&session_id).unwrap();
        wait(|| control().summary.pending_questions == 1).await;
        let pending = control();
        let request = &pending.pending_requests[0];
        assert_eq!(request.status, RequestStatus::Pending);
        assert_eq!(pending.latest_turn.unwrap().status, TurnStatus::Working);
        let answers: Vec<_> = request
            .question
            .as_ref()
            .unwrap()
            .questions
            .iter()
            .map(|question| QuestionAnswer {
                question_id: question.id.clone(),
                option_ids: vec![question.options[0].id.clone()],
                text: String::new(),
            })
            .collect();
        let answer = |command_id: &str| {
            engine.dispatch(Command::AnswerQuestion {
                command_id: command_id.into(),
                session_id: session_id.clone(),
                request_id: request.id.clone(),
                answers: answers.clone(),
            })
        };
        if send_answer {
            assert!(answer("answer").accepted);
        }
        if scenario == "question-cancel" {
            if send_answer {
                wait(|| {
                    fixture.control.join("answer-received").exists()
                        && control().pending_requests[0].response_submitted
                })
                .await;
            }
            fs::write(fixture.control.join("withdraw"), "").unwrap();
            wait(|| control().pending_requests.is_empty()).await;
            let closed = control();
            assert_eq!(closed.latest_turn.unwrap().status, TurnStatus::Working);
            assert_eq!(closed.summary.pending_questions, 0);
            assert!(!answer("after-withdrawal").accepted);
            fs::write(fixture.control.join("complete"), "").unwrap();
        }

        wait_turn(&engine, &session_id, 1).await;
        assert_eq!(control().latest_turn.unwrap().status, TurnStatus::Completed);
        assert!(control().pending_requests.is_empty());
        assert!(!fixture.control.join("late-answer-received").exists());
        engine.shutdown().await;
        drop(engine);

        let restarted = fixture.open("claude");
        let saved = restarted.detail(&session_id).unwrap().session;
        let receipt = &saved.requests[0];
        assert_eq!(receipt.id, request.id);
        assert_eq!(receipt.status, expected_status);
        assert_eq!(receipt.response_submitted, send_answer);
        assert_eq!(receipt.uncertain, uncertain);
        assert_eq!(
            receipt.question.as_ref().unwrap().answers,
            send_answer.then_some(answers),
        );
        restarted.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_root_usage_and_tasks_survive_resume_without_counting_cumulative_results() {
    use bytebite_code_contracts::{
        EngineUpdate, HistoryWindow, TaskStatus, TurnUsageCoverage, TurnUsageScope, TurnUsageSource,
    };
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "turn-progress").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
    })
    .await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open("other");
    let first = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap()
        .entries
        .pop()
        .unwrap();
    assert_eq!(first.status, TurnStatus::Completed);
    let first = first.progress.unwrap();
    let original = first.usage.unwrap();
    assert_eq!(original.source, TurnUsageSource::ClaudeResult);
    assert_eq!(original.scope, TurnUsageScope::MainAgent);
    assert_eq!(original.coverage, TurnUsageCoverage::Complete);
    assert_eq!(original.counts.input_tokens, Some(41));
    assert_eq!(original.counts.cached_input_tokens, Some(9));
    assert_eq!(original.counts.cache_creation_input_tokens, Some(2));
    assert_eq!(original.counts.output_tokens, Some(14));
    assert_eq!(original.counts.reasoning_output_tokens, Some(5));
    assert_eq!(first.context.unwrap().used_tokens, 24);
    assert_eq!(first.context.unwrap().max_tokens, Some(2000));
    let tasks = first.tasks.unwrap();
    assert_eq!(tasks.steps[0].id, "todo-1");
    assert_eq!(tasks.steps[0].status, TaskStatus::Completed);

    let mut events = engine.subscribe().events;
    follow(&engine, &session, "follow-progress");
    wait_turn(&engine, &session, 2).await;
    wait(|| {
        engine
            .read_session_control(&session)
            .is_ok_and(|control| !control.runtime_present)
    })
    .await;
    let mut statuses = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::TurnChanged { turn, .. } = event.update
            && let Some(tasks) = turn.progress.and_then(|p| p.tasks)
        {
            assert_eq!(tasks.steps[0].id, "42");
            statuses.push(tasks.steps[0].status);
        }
    }
    assert!(statuses.contains(&TaskStatus::Pending));
    assert_eq!(statuses.last(), Some(&TaskStatus::InProgress));
    fs::write(fixture.control.join("no-progress"), "").unwrap();
    follow(&engine, &session, "follow-without-progress");
    wait_turn(&engine, &session, 3).await;
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open("claude");
    let restored = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(restored.entries.len(), 3);
    assert_eq!(
        restored.entries[0].progress.as_ref().unwrap().usage,
        Some(original)
    );
    let second = restored.entries[1].progress.as_ref().unwrap();
    let usage = second.usage.unwrap();
    assert_eq!(usage.source, TurnUsageSource::ClaudeAssistantReports);
    assert_eq!(usage.coverage, TurnUsageCoverage::Partial);
    assert_eq!(usage.counts.input_tokens, Some(10));
    assert_eq!(usage.counts.output_tokens, Some(5));
    assert_eq!(usage.counts.reasoning_output_tokens, None);
    assert_eq!(second.context.unwrap().used_tokens, 15);
    assert_eq!(
        second.tasks.as_ref().unwrap().steps[0].status,
        TaskStatus::InProgress
    );
    assert_eq!(restored.entries[2].status, TurnStatus::Completed);
    assert!(restored.entries[2].progress.is_none());
}

/// The saved title binding, among the other settings the engine keeps (such as its model memory).
fn title_setting(snapshot: bytebite_code_contracts::SettingsSnapshot) -> serde_json::Value {
    snapshot
        .settings
        .into_iter()
        .find(|setting| setting.key == bytebite_code_contracts::TITLE_MODEL_SETTING_KEY)
        .map(|setting| setting.value)
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_title_binding_is_independent_and_same_text_manual_rename_wins() {
    let fixture = Fixture::new();
    let home = fixture.root.path().join("named account");
    fs::create_dir(&home).unwrap();
    let home = provider_path(&home);
    let engine = fixture.open_named();
    ready(&engine, &fixture.workspace).await;
    let added = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-title-account".into(),
        config: bytebite_code_contracts::ProviderProfileConfig {
            driver: bytebite_code_contracts::ProviderDriver::Claude,
            display_name: "Title account".into(),
            config_home: home.to_str().unwrap().into(),
            executable_path: Some(fixture.other_executable.to_str().unwrap().into()),
        },
    });
    assert!(added.accepted, "{added:?}");
    let binding = engine
        .subscribe()
        .snapshot
        .provider_profiles
        .into_iter()
        .find(|profile| Some(&profile.id) == added.provider_profile_id.as_ref())
        .unwrap()
        .provider_instance;
    wait(|| {
        let snapshot = engine.subscribe().snapshot;
        snapshot
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
            && snapshot.provider_checks.iter().any(|check| {
                check.provider_instance == binding
                    && !check.checking
                    && check.availability.is_some()
            })
    })
    .await;
    let setting = Command::SaveSetting {
        command_id: "title-model".into(),
        setting: bytebite_code_contracts::Setting {
            key: bytebite_code_contracts::TITLE_MODEL_SETTING_KEY.into(),
            value: serde_json::json!({"providerInstance":binding,"model":"scripted-model","effort":"high"}),
        },
    };
    let saved = engine.dispatch(setting.clone());
    assert!(saved.accepted, "{saved:?}");
    let first = start(&engine);
    wait(|| engine.read_session_control(&first).unwrap().summary.title == "Generated Claude title")
        .await;
    let args: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(fixture.other_control.join("title-call")).unwrap(),
    )
    .unwrap();
    assert_eq!(args["configHome"], serde_json::json!(home));
    let probes = fs::read_to_string(fixture.other_control.join("version-probes.jsonl")).unwrap();
    assert!(
        probes.lines().any(|line| {
            let probe: serde_json::Value = serde_json::from_str(line).unwrap();
            probe["workspace"] == args["workspace"] && probe["configHome"] == args["configHome"]
        }),
        "{probes}"
    );
    let arguments: Vec<_> = args["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert!(
        arguments
            .windows(2)
            .any(|pair| pair == ["--model", "scripted-model"])
    );
    assert!(
        arguments
            .windows(2)
            .any(|pair| pair == ["--effort", "high"])
    );
    assert_eq!(
        engine.detail(&first).unwrap().session.turns[0]
            .model_selection
            .model,
        "haiku"
    );
    assert_ne!(
        Path::new(args["workspace"].as_str().unwrap()),
        provider_path(&fixture.workspace)
    );
    assert!(args["input"].as_str().unwrap().ends_with("first message"));
    assert!(!fixture.control.join("title-call").exists());
    assert!(!fixture.other_control.join("session").exists());
    assert!(!fixture.other_control.join("user-received").exists());
    wait(|| !engine.read_session_control(&first).unwrap().runtime_present).await;

    fs::remove_file(fixture.other_control.join("title-call")).unwrap();
    fs::write(fixture.other_control.join("hold-title"), "").unwrap();
    let delayed = engine.dispatch(Command::StartSession {
        command_id: "delayed-title".into(),
        text: "Keep this manual title".into(),
        expected_draft_revision: None,
    });
    assert!(delayed.accepted, "{delayed:?}");
    let delayed = delayed.session_id.unwrap();
    wait(|| fixture.other_control.join("title-call").exists()).await;
    let current_title = engine.read_session_control(&delayed).unwrap().summary.title;
    let renamed = engine.dispatch(Command::RenameSession {
        command_id: "explicit-rename".into(),
        session_id: delayed.clone(),
        title: current_title,
    });
    assert!(renamed.accepted, "{renamed:?}");
    fs::remove_file(fixture.other_control.join("hold-title")).unwrap();
    wait(|| {
        !engine
            .read_session_control(&delayed)
            .unwrap()
            .runtime_present
    })
    .await;
    fs::remove_file(fixture.other_control.join("title-call")).unwrap();
    fs::write(fixture.other_control.join("hold-title"), "").unwrap();
    let deleted = engine.dispatch(Command::StartSession {
        command_id: "delete-title".into(),
        text: "Delete the Session during generation".into(),
        expected_draft_revision: None,
    });
    assert!(deleted.accepted, "{deleted:?}");
    let deleted = deleted.session_id.unwrap();
    wait(|| {
        fixture.other_control.join("title-call").exists()
            && !engine
                .read_session_control(&deleted)
                .unwrap()
                .runtime_present
    })
    .await;
    let removed = engine
        .dispatch_delete("delete".into(), deleted.clone(), false)
        .await;
    assert!(removed.accepted, "{removed:?}");
    fs::remove_file(fixture.other_control.join("hold-title")).unwrap();
    fs::remove_file(fixture.other_control.join("title-call")).unwrap();
    fs::write(fixture.other_control.join("hold-title"), "").unwrap();
    let shutdown = engine.dispatch(Command::StartSession {
        command_id: "shutdown-title".into(),
        text: "Keep this shutdown title".into(),
        expected_draft_revision: None,
    });
    assert!(shutdown.accepted, "{shutdown:?}");
    let shutdown = shutdown.session_id.unwrap();
    let mut call: Option<serde_json::Value> = None;
    wait(|| {
        call = fs::read(fixture.other_control.join("title-call"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        call.is_some()
    })
    .await;
    let call = call.unwrap();
    let title_workspace = Path::new(call["workspace"].as_str().unwrap());
    assert!(title_workspace.is_dir());
    timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .unwrap();
    assert!(!title_workspace.exists());
    drop(engine);
    fs::remove_file(fixture.other_control.join("hold-title")).unwrap();

    let recovered = fixture.open_named();
    assert_eq!(
        recovered
            .read_session_control(&shutdown)
            .unwrap()
            .summary
            .title,
        "Keep this shutdown title"
    );
    assert_eq!(recovered.dispatch(setting), saved);
    assert_eq!(
        title_setting(recovered.read_settings().unwrap())["providerInstance"],
        binding
    );
    assert_eq!(
        recovered
            .read_session_control(&first)
            .unwrap()
            .summary
            .title,
        "Generated Claude title"
    );
    assert_eq!(
        recovered
            .read_session_control(&delayed)
            .unwrap()
            .summary
            .title,
        "Keep this manual title"
    );
    assert!(recovered.read_session_control(&deleted).is_err());
    recovered.shutdown().await;
    drop(recovered);

    let without_title_provider = Engine::open_with_registry(
        fixture.workspace.clone(),
        ProviderRegistry::new(
            "claude",
            Arc::new(ClaudeProvider::new(fixture.executable.clone())),
        )
        .unwrap(),
        fixture.root.path().join("store"),
    );
    ready(&without_title_provider, &fixture.workspace).await;
    let fallback = without_title_provider.dispatch(Command::StartSession {
        command_id: "unavailable-title".into(),
        text: "Fallback from the first message".into(),
        expected_draft_revision: None,
    });
    assert!(fallback.accepted, "{fallback:?}");
    let fallback = fallback.session_id.unwrap();
    wait_turn(&without_title_provider, &fallback, 1).await;
    without_title_provider.shutdown().await;
    assert_eq!(
        without_title_provider
            .read_session_control(&fallback)
            .unwrap()
            .summary
            .title,
        "Fallback from the first message"
    );
    assert_eq!(
        title_setting(without_title_provider.read_settings().unwrap())["providerInstance"],
        binding
    );
    assert!(!fixture.control.join("title-call").exists());
}

async fn usage_limits(
    engine: &Engine,
    instance: &str,
    condition: impl Fn(&bytebite_code_contracts::ProviderUsageLimits) -> bool,
) -> bytebite_code_contracts::ProviderUsageLimits {
    let found = || {
        engine
            .subscribe()
            .snapshot
            .usage_limits
            .into_iter()
            .find(|limits| limits.provider_instance == instance && condition(limits))
    };
    wait(|| found().is_some()).await;
    found().unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_plan_limits_come_from_its_usage_read_and_a_turn_updates_them() {
    use bytebite_code_contracts::UsageWindowKind;
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "turn-progress").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let limits = usage_limits(&engine, "claude", |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(limits.provider, "Claude");
    assert_eq!(limits.plan.as_deref(), Some("max"));
    assert_eq!(limits.unavailable, None);
    let windows = |limits: &bytebite_code_contracts::ProviderUsageLimits| {
        limits
            .windows
            .iter()
            .map(|w| {
                (
                    w.id.clone(),
                    w.kind,
                    w.scope.clone(),
                    w.used_percent,
                    w.resets_at_ms,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        windows(&limits),
        vec![
            (
                "five_hour".into(),
                UsageWindowKind::Session,
                None,
                20.0,
                Some(1_900_000_000_000.0)
            ),
            (
                "seven_day".into(),
                UsageWindowKind::Weekly,
                None,
                30.0,
                Some(1_900_400_000_000.0)
            ),
            (
                "seven_day_fable".into(),
                UsageWindowKind::Weekly,
                Some("Fable".into()),
                64.5,
                Some(1_900_400_000_000.0)
            ),
        ]
    );

    // The Turn's rate-limit event moves the session and weekly windows; the
    // model-scoped window it does not report keeps its last reading.
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let updated = usage_limits(&engine, "claude", |limits| {
        limits
            .windows
            .first()
            .is_some_and(|w| w.used_percent == 12.0)
    })
    .await;
    let used: Vec<_> = updated
        .windows
        .iter()
        .map(|w| (w.id.as_str(), w.used_percent))
        .collect();
    assert_eq!(
        used,
        vec![
            ("five_hour", 12.0),
            ("seven_day", 31.0),
            ("seven_day_fable", 64.5)
        ]
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_claude_account_without_plan_limits_reports_none() {
    use bytebite_code_contracts::UsageLimitsUnavailable;
    let fixture = Fixture::new();
    fs::write(fixture.control.join("api-key-account"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let limits = usage_limits(&engine, "claude", |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(
        limits.unavailable,
        Some(UsageLimitsUnavailable::Unsupported)
    );
    assert!(limits.windows.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn background_output_and_end_are_routed_while_claude_acknowledges_settings() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState, EngineUpdate};

    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let first = engine.detail(&session).unwrap().session.turns.remove(0);
    assert_eq!(first.status, TurnStatus::Completed, "{:?}", first.error);
    let mut subscription = engine.subscribe();
    let snapshot = engine.read_background_tasks(&session).unwrap();
    assert_eq!(snapshot.tasks.len(), 1);
    let task = &snapshot.tasks[0];
    assert_eq!(task.state, BackgroundTaskState::Running);
    assert_eq!(
        task.turn_id.as_deref(),
        Some(
            engine.detail(&session).unwrap().session.turns[0]
                .id
                .as_str()
        )
    );
    let item = task.item_id.as_ref().expect("task origin Item");
    assert_eq!(
        engine
            .read_background_tasks_for_item(&session, item)
            .unwrap()
            .tasks,
        snapshot.tasks
    );
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .has_background_tasks
            .unwrap()
    );

    let task_id = task.id.clone();
    let output = || {
        engine
            .read_background_task_output(&session, &task_id)
            .unwrap()
    };
    let initial = output();
    wait(|| output().tail == "running fixture").await;
    assert_ne!(initial.revision, output().revision);
    assert_eq!(
        journal(&fixture.control, "turn-wire.jsonl")
            .iter()
            .filter(|event| event["event"] == "task-output")
            .count(),
        1
    );

    fs::write(fixture.control.join("hold-settings-acks"), "").unwrap();
    select_model(&engine, &session, "background-settings", "haiku", "high");
    follow(&engine, &session, "background-settings-follow-up");
    wait(|| {
        journal(&fixture.control, "turn-wire.jsonl")
            .iter()
            .any(|e| e["event"] == "settings-request")
    })
    .await;
    assert_eq!(prompts(&fixture.control).len(), 1);
    fs::write(fixture.control.join("finish-background"), "").unwrap();
    wait(|| output().tail.ends_with(" finished in Claude")).await;
    let final_output = output();
    assert!(final_output.tail.len() <= 256 * 1024);
    assert_eq!(
        final_output.dropped_bytes.parse::<usize>().unwrap() + final_output.tail.len(),
        280_000 + " finished in Claude".len()
    );
    let ended = engine.read_background_tasks(&session).unwrap();
    assert!(matches!(
        ended.tasks[0].state,
        BackgroundTaskState::Ended {
            reason: BackgroundTaskEnd::Exited,
            exit_code: Some(0),
            ..
        }
    ));
    assert_eq!(ended.tasks[0].output_revision, final_output.revision);
    assert!(
        !engine
            .read_session_control(&session)
            .unwrap()
            .has_background_tasks
            .unwrap()
    );
    let mut task_sequences = Vec::new();
    while let Ok(event) = subscription.events.try_recv() {
        if matches!(event.update, EngineUpdate::BackgroundTaskChanged { .. }) {
            task_sequences.push(event.sequence);
        }
    }
    assert!(task_sequences.len() >= 3);
    assert!(
        task_sequences
            .windows(2)
            .all(|window| window[0] < window[1])
    );
    assert!(
        task_sequences
            .iter()
            .all(|sequence| *sequence > snapshot.sequence)
    );
    assert!(
        engine
            .read_background_task_output("another-session", &task_id)
            .is_err()
    );

    fs::write(fixture.control.join("release-apply_flag_settings"), "").unwrap();
    wait_turn(&engine, &session, 2).await;
    assert_eq!(
        prompts(&fixture.control)[0]["pid"],
        prompts(&fixture.control)[1]["pid"]
    );
    engine.shutdown().await;
    drop(engine);
    let reopened = fixture.open("claude");
    assert_eq!(
        reopened
            .read_background_task_output(&session, &task_id)
            .unwrap(),
        final_output
    );
    assert_eq!(
        reopened.read_background_tasks(&session).unwrap().tasks[0],
        ended.tasks[0]
    );
    reopened.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rejected_followup_keeps_background_work_until_exit_then_retires_claude() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "prompt-auth-rejected").unwrap();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let task = || {
        engine
            .read_background_tasks(&session)
            .unwrap()
            .tasks
            .remove(0)
    };
    let running = task();
    assert_eq!(running.state, BackgroundTaskState::Running);
    let account = || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .into_iter()
            .find(|check| check.provider_instance == "claude")
            .unwrap()
    };
    let recheck = |id: &str| {
        let receipt = engine.dispatch(Command::RecheckProvider {
            command_id: id.into(),
            provider_instance: "claude".into(),
        });
        assert!(receipt.accepted, "{receipt:?}");
    };
    // The next prompt uses the existing process but the new check generation.
    let before = account().catalog_revision.unwrap();
    recheck("check-while-pinned");
    wait(|| account().catalog_revision.is_some_and(|id| id != before)).await;
    assert!(account().availability.is_some());
    follow(&engine, &session, "rejected-followup");
    wait_turn(&engine, &session, 2).await;
    let failed = engine.detail(&session).unwrap().session.turns.remove(1);
    assert_eq!(failed.status, TurnStatus::Failed);
    assert!(failed.error.unwrap().contains("rejected authentication"));
    assert!(account().availability.is_none());
    let sent = prompts(&fixture.control);
    assert_eq!(sent[0]["pid"], sent[1]["pid"]);

    fs::write(fixture.control.join("finish-background"), "").unwrap();
    wait(|| matches!(task().state, BackgroundTaskState::Ended { .. })).await;
    assert!(matches!(
        task().state,
        BackgroundTaskState::Ended {
            reason: BackgroundTaskEnd::Exited,
            exit_code: Some(0),
            ..
        }
    ));
    wait(|| {
        engine
            .read_background_task_output(&session, &running.id)
            .unwrap()
            .tail
            .ends_with(" finished in Claude")
    })
    .await;

    fs::write(fixture.control.join("scenario"), "resume").unwrap();
    recheck("restore-auth");
    wait(|| account().availability.is_some()).await;
    follow(&engine, &session, "after-task-exit");
    wait_turn(&engine, &session, 3).await;
    let sent = prompts(&fixture.control);
    assert_eq!(sent.len(), 3);
    assert_ne!(sent[1]["pid"], sent[2]["pid"]);
    assert_eq!(sent[1]["session"], sent[2]["session"]);
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[2].status,
        TurnStatus::Completed
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unconfirmed_task_stop_keeps_claude_pinned_until_stop_all_releases_it() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let fixture = Fixture::new();
    for file in ["background-tasks", "ignore-task-stop"] {
        fs::write(fixture.control.join(file), "").unwrap();
    }
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let task = || {
        engine
            .read_background_tasks(&session)
            .unwrap()
            .tasks
            .remove(0)
    };
    let running = task();
    assert!(
        engine
            .dispatch(Command::StopBackgroundTask {
                command_id: "first-task-stop".into(),
                session_id: session.clone(),
                task_id: running.id,
            })
            .accepted
    );
    wait(|| task().state == BackgroundTaskState::Stopping { timed_out: true }).await;
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .has_background_tasks
            .unwrap()
    );
    assert_eq!(prompts(&fixture.control).len(), 1);
    assert!(
        engine
            .dispatch(Command::StopAllBackgroundTasks {
                command_id: "all-task-stop".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    wait(|| {
        matches!(
            task().state,
            BackgroundTaskState::Ended {
                reason: BackgroundTaskEnd::Stopped,
                ..
            }
        )
    })
    .await;
    assert!(
        !engine
            .read_session_control(&session)
            .unwrap()
            .has_background_tasks
            .unwrap()
    );
    assert!(engine.detail(&session).unwrap().session.turns[0].status == TurnStatus::Completed);
    follow(&engine, &session, "after-stop-all");
    wait_turn(&engine, &session, 2).await;
    assert_ne!(
        prompts(&fixture.control)[0]["pid"],
        prompts(&fixture.control)[1]["pid"]
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_claude_exit_marks_background_work_lost_across_relaunch() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    assert_eq!(
        engine.read_background_tasks(&session).unwrap().tasks[0].state,
        BackgroundTaskState::Running
    );
    fs::write(fixture.control.join("lose-background"), "").unwrap();
    let ended = || {
        engine
            .read_background_tasks(&session)
            .unwrap()
            .tasks
            .remove(0)
    };
    wait(|| {
        matches!(
            ended().state,
            BackgroundTaskState::Ended {
                reason: BackgroundTaskEnd::Lost,
                ..
            }
        )
    })
    .await;
    let lost = ended();
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[0].status,
        TurnStatus::Completed
    );
    engine.shutdown().await;
    drop(engine);

    let reopened = fixture.open("claude");
    assert_eq!(
        reopened.read_background_tasks(&session).unwrap().tasks,
        vec![lost]
    );
    assert_eq!(
        reopened
            .read_session_control(&session)
            .unwrap()
            .has_background_tasks,
        Some(false)
    );
    follow(&reopened, &session, "resume-after-loss");
    wait_turn(&reopened, &session, 2).await;
    assert_eq!(
        reopened.detail(&session).unwrap().session.turns[1].status,
        TurnStatus::Completed
    );
    reopened.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_holds_a_launch_setting_change_until_its_task_and_final_output_finish() {
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};

    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let task = engine
        .read_background_tasks(&session)
        .unwrap()
        .tasks
        .remove(0);

    select_mode(
        &engine,
        &session,
        "background-plan",
        "manual",
        InteractionMode::Plan,
    );
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: "held-plan-turn".into(),
        session_id: session.clone(),
        text: "Plan the next change".into(),
    });
    assert!(receipt.accepted && receipt.turn_id.is_none(), "{receipt:?}");
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(control.waiting_for_background_tasks, Some(true));
    assert_eq!(control.summary.queue.entries.len(), 1);
    assert_eq!(prompts(&fixture.control).len(), 1);

    fs::write(fixture.control.join("finish-background"), "").unwrap();
    wait_turn(&engine, &session, 2).await;
    let all = prompts(&fixture.control);
    assert_ne!(all[0]["pid"], all[1]["pid"]);
    assert_ne!(all[0]["disallowedTools"], all[1]["disallowedTools"]);
    assert_eq!(all[0]["session"], all[1]["session"]);
    let record = engine
        .read_background_tasks(&session)
        .unwrap()
        .tasks
        .remove(0);
    assert!(matches!(
        record.state,
        BackgroundTaskState::Ended {
            reason: BackgroundTaskEnd::Exited,
            exit_code: Some(0),
            ..
        }
    ));
    assert!(
        engine
            .read_background_task_output(&session, &task.id)
            .unwrap()
            .tail
            .ends_with(" finished in Claude")
    );
    assert_eq!(
        engine
            .read_session_control(&session)
            .unwrap()
            .waiting_for_background_tasks,
        Some(false)
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn held_queue_mutations_publish_current_background_waiting_state() {
    use bytebite_code_contracts::EngineUpdate;

    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    select_mode(
        &engine,
        &session,
        "plan-after-background",
        "manual",
        InteractionMode::Plan,
    );
    let held = engine.dispatch(Command::SendMessage {
        command_id: "held-prompt".into(),
        session_id: session.clone(),
        text: "Plan the next change".into(),
    });
    assert!(held.accepted && held.turn_id.is_none(), "{held:?}");
    let read = || engine.read_session_control(&session).unwrap();
    let control = read();
    assert_eq!(control.waiting_for_background_tasks, Some(true));

    for (command, waiting) in [
        (
            Command::PauseQueue {
                command_id: "pause-held".into(),
                session_id: session.clone(),
            },
            false,
        ),
        (
            Command::ResumeQueue {
                command_id: "resume-held".into(),
                session_id: session.clone(),
            },
            true,
        ),
        (
            Command::RemoveQueuedMessage {
                command_id: "remove-held".into(),
                session_id: session.clone(),
                message_id: control.summary.queue.entries[0].id.clone(),
            },
            false,
        ),
    ] {
        let mut events = engine.subscribe().events;
        let receipt = engine.dispatch(command);
        assert!(receipt.accepted, "{receipt:?}");
        assert_eq!(read().waiting_for_background_tasks, Some(waiting));
        assert!(
            std::iter::from_fn(|| events.try_recv().ok()).any(|event| matches!(
                event.update,
                EngineUpdate::SessionControlChanged {
                    session_id,
                    has_background_tasks: Some(true),
                    waiting_for_background_tasks: Some(actual),
                    ..
                } if session_id == session && actual == waiting
            )),
            "queue mutation omitted SessionControlChanged with waiting={waiting}"
        );
    }
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_records_the_idle_wake_before_its_request_in_the_owning_session() {
    use bytebite_code_contracts::{EngineUpdate, HistoryWindow, TurnOrigin};

    let fixture = Fixture::new();
    for file in ["background-tasks", "wake-background", "wake-approval"] {
        fs::write(fixture.control.join(file), "").unwrap();
    }
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let task = engine
        .read_background_tasks(&session)
        .unwrap()
        .tasks
        .remove(0);
    assert_eq!(
        engine
            .read_background_tasks_for_task(&session, &task.id)
            .unwrap()
            .tasks,
        vec![task.clone()]
    );
    assert!(
        engine
            .read_background_tasks_for_task(&session, "missing")
            .unwrap()
            .tasks
            .is_empty()
    );
    let conversation = prompts(&fixture.control)[0]["session"]
        .as_str()
        .unwrap()
        .to_owned();

    // A separate runtime is active in the exact same workspace.
    fs::write(fixture.control.join("leave-turn-active"), "").unwrap();
    let other = engine.dispatch(Command::StartSession {
        command_id: "other-session".into(),
        text: "independent work".into(),
        expected_draft_revision: None,
    });
    assert!(other.accepted, "{other:?}");
    let other = other.session_id.unwrap();
    wait(|| prompts(&fixture.control).len() == 2).await;
    assert!(
        engine
            .read_background_tasks_for_task(&other, &task.id)
            .unwrap()
            .tasks
            .is_empty()
    );
    let mut subscription = engine.subscribe();
    fs::write(
        fixture
            .control
            .join(format!("finish-background-{conversation}")),
        "",
    )
    .unwrap();

    let (wake, request) = timeout(Duration::from_secs(10), async {
        let mut started = None;
        loop {
            let event = subscription.events.recv().await.unwrap();
            match event.update {
                EngineUpdate::TurnChanged { session_id, turn }
                    if session_id == session && turn.origin == TurnOrigin::Provider =>
                {
                    assert_eq!(turn.background_task_id.as_deref(), Some(task.id.as_str()));
                    assert!(turn.user_message.is_none());
                    assert_eq!(turn.status, TurnStatus::Working);
                    assert!(
                        turn.opening_notice
                            .as_ref()
                            .unwrap()
                            .text
                            .preview
                            .contains("Fixture background command")
                    );
                    started = Some(turn.id);
                }
                EngineUpdate::RequestChanged {
                    session_id,
                    request: Some(request),
                    ..
                } if session_id == session => {
                    assert_eq!(started.as_deref(), Some(request.turn_id.as_str()));
                    break (started.unwrap(), request.id);
                }
                _ => {}
            }
        }
    })
    .await
    .expect("a durable provider Turn before an actionable request");
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(control.latest_turn.as_ref().unwrap().id, wake);
    assert_eq!(control.pending_requests.len(), 1);
    let independent = engine.read_session_control(&other).unwrap();
    assert_eq!(
        independent.latest_turn.as_ref().unwrap().origin,
        TurnOrigin::User
    );
    assert_eq!(
        independent.latest_turn.as_ref().unwrap().status,
        TurnStatus::Working
    );
    assert!(independent.pending_requests.is_empty());
    assert_eq!(
        prompts(&fixture.control).len(),
        2,
        "Claude initiated the work"
    );

    fs::remove_file(fixture.control.join("leave-turn-active")).unwrap();
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "after-wake".into(),
        session_id: session.clone(),
        text: "the next user message".into(),
        model_selection: control.summary.latest_model_selection,
    });
    assert!(queued.accepted, "{queued:?}");
    let answer = engine.dispatch(Command::AnswerRequest {
        command_id: "deny-wake-tool".into(),
        session_id: session.clone(),
        request_id: request,
        option_id: "deny".into(),
    });
    assert!(answer.accepted, "{answer:?}");
    wait_turn(&engine, &session, 3).await;
    assert_eq!(prompts(&fixture.control).len(), 3);
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.turns[1].id, wake);
    assert_eq!(saved.turns[1].origin, TurnOrigin::Provider);
    assert_eq!(saved.turns[1].status, TurnStatus::Completed);
    assert_eq!(saved.turns[2].origin, TurnOrigin::User);
    assert!(saved.items.iter().any(|item| item.turn_id == wake
        && item.kind == ItemKind::AssistantMessage
        && item.text == "Claude handled the background result."));
    assert!(
        saved
            .items
            .iter()
            .all(|item| item.turn_id != wake || item.kind != ItemKind::UserMessage)
    );

    engine.shutdown().await;
    drop(engine);
    let reopened = fixture.open("claude");
    let saved = reopened.detail(&session).unwrap().session;
    assert_eq!(saved.turns[1].id, wake);
    assert_eq!(saved.turns[1].origin, TurnOrigin::Provider);
    assert_eq!(
        saved.turns[1].background_task_id.as_deref(),
        Some(task.id.as_str())
    );
    let history = reopened
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(
        history
            .entries
            .iter()
            .find(|turn| turn.id == wake)
            .unwrap()
            .background_task_id
            .as_deref(),
        Some(task.id.as_str())
    );
    reopened.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_claude_wake_after_stop_does_not_release_the_users_queue() {
    use bytebite_code_contracts::TurnOrigin;

    let fixture = Fixture::new();
    for file in [
        "background-tasks",
        "wake-background",
        "leave-turn-active",
        "terminal",
    ] {
        fs::write(fixture.control.join(file), "").unwrap();
    }
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    let read = || engine.read_session_control(&session).unwrap();
    wait(|| read().has_background_tasks == Some(true)).await;
    let turn = read().latest_turn.unwrap();
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "held-input".into(),
        session_id: session.clone(),
        text: "Only after Resume".into(),
        model_selection: read().summary.latest_model_selection,
    });
    assert!(queued.accepted, "{queued:?}");
    let entry = read().summary.queue.entries[0].clone();
    let stop = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn.id,
    });
    assert!(stop.accepted, "{stop:?}");
    wait_turn(&engine, &session, 1).await;
    assert_eq!(read().latest_turn.unwrap().status, TurnStatus::Interrupted);
    assert!(read().summary.queue.paused);
    assert_eq!(prompts(&fixture.control).len(), 1);

    fs::remove_file(fixture.control.join("leave-turn-active")).unwrap();
    fs::write(fixture.control.join("finish-background"), "").unwrap();
    wait_turn(&engine, &session, 2).await;
    let wake = read().latest_turn.unwrap();
    assert_eq!(wake.origin, TurnOrigin::Provider);
    assert_eq!(wake.status, TurnStatus::Completed);
    assert!(wake.user_message.is_none());
    assert_eq!(prompts(&fixture.control).len(), 1, "the peer woke itself");
    let held = read().summary.queue;
    assert!(held.paused);
    assert_eq!(held.pause_reason.as_deref(), Some("Stopped by the user"));
    assert_eq!(held.entries, [entry]);

    let resumed = engine.dispatch(Command::ResumeQueue {
        command_id: "resume".into(),
        session_id: session.clone(),
    });
    assert!(resumed.accepted, "{resumed:?}");
    wait_turn(&engine, &session, 3).await;
    assert_eq!(read().latest_turn.unwrap().origin, TurnOrigin::User);
    assert_eq!(prompts(&fixture.control).len(), 2);
    assert!(read().summary.queue.entries.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_admitted_claude_prompt_waits_through_a_wake_during_settings_acknowledgement() {
    use bytebite_code_contracts::{HistoryWindow, TurnOrigin};

    let fixture = Fixture::new();
    for file in ["background-tasks", "wake-background", "wake-approval"] {
        fs::write(fixture.control.join(file), "").unwrap();
    }
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    fs::write(fixture.control.join("hold-settings-acks"), "").unwrap();

    select_model(&engine, &session, "raise-effort-for-wake", "haiku", "high");
    follow(&engine, &session, "competing-user-turn");
    wait(|| {
        journal(&fixture.control, "turn-wire.jsonl")
            .iter()
            .any(|event| event["event"] == "settings-request")
    })
    .await;
    fs::write(fixture.control.join("finish-background"), "").unwrap();
    let read = || engine.read_session_control(&session).unwrap();
    wait(|| !read().pending_requests.is_empty()).await;
    let control = read();
    let user = control.latest_turn.unwrap();
    assert_eq!(user.origin, TurnOrigin::User);
    assert!(user.user_message.is_some());
    assert_eq!(control.pending_requests[0].turn_id, user.id);
    assert_eq!(prompts(&fixture.control).len(), 1);

    // The in-flight acknowledgement belongs to settings, not to either Turn.
    fs::write(fixture.control.join("release-apply_flag_settings"), "").unwrap();
    wait(|| {
        journal(&fixture.control, "turn-wire.jsonl")
            .iter()
            .any(|event| event["event"] == "settings-ack")
    })
    .await;
    let answer = engine.dispatch(Command::AnswerRequest {
        command_id: "deny-leading-tool".into(),
        session_id: session.clone(),
        request_id: control.pending_requests[0].id.clone(),
        option_id: "deny".into(),
    });
    assert!(answer.accepted, "{answer:?}");
    wait_turn(&engine, &session, 2).await;
    let history = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(history.entries.len(), 2);
    assert_eq!(history.entries[1].id, user.id);
    assert_eq!(history.entries[1].status, TurnStatus::Completed);
    assert_eq!(prompts(&fixture.control).len(), 2);
    assert_eq!(prompts(&fixture.control)[1]["effort"], "high");
    assert!(
        !history.entries[1]
            .final_assistant_message
            .as_ref()
            .unwrap()
            .text
            .preview
            .contains("background result")
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wake_at_write_cannot_verify_an_unanswered_prompt() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    for flag in ["wake-before-user-init", "disconnect-after-wake"] {
        fs::write(fixture.control.join(flag), "").unwrap();
    }
    follow(&engine, &session, "prompt-racing-claude-wake");
    wait_turn(&engine, &session, 2).await;
    let detail = engine.detail(&session).unwrap().session;
    let turn = &detail.turns[1];
    assert_eq!(turn.status, TurnStatus::Failed);
    assert!(
        detail
            .items
            .iter()
            .any(|item| item.text == "Earlier background work.")
    );
    assert!(turn.resolved_model.is_none(), "only the wake initialized");
    assert_eq!(prompts(&fixture.control).len(), 2);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn attributed_output_opens_steering_after_an_ambiguous_init() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    for flag in ["wake-before-user-init", "prompt-during-wake"] {
        fs::write(fixture.control.join(flag), "").unwrap();
    }
    follow(&engine, &session, "prompt-racing-claude-wake");
    wait(|| {
        engine
            .detail(&session)
            .unwrap()
            .session
            .items
            .iter()
            .any(|item| item.text.contains("Working on this prompt."))
    })
    .await;
    let detail = engine.detail(&session).unwrap().session;
    let summary = engine.read_session_control(&session).unwrap().summary;
    assert_eq!(
        summary.steerable_turn_id.as_deref(),
        Some(detail.turns.last().unwrap().id.as_str())
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_matching_prompt_result_after_a_wake_can_complete_without_another_init() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    for flag in ["wake-before-user-init", "result-after-wake"] {
        fs::write(fixture.control.join(flag), "").unwrap();
    }
    follow(&engine, &session, "prompt-racing-claude-wake");
    wait_turn(&engine, &session, 2).await;
    let detail = engine.detail(&session).unwrap().session;
    let turn = &detail.turns[1];
    assert_eq!(turn.status, TurnStatus::Completed);
    assert!(turn.resolved_model.is_some(), "the prompt itself succeeded");
    assert_eq!(prompts(&fixture.control).len(), 2);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_distinguishes_a_wake_at_prompt_write_from_the_user_result_without_echoes() {
    use bytebite_code_contracts::{HistoryWindow, TurnOrigin};

    let fixture = Fixture::new();
    fs::write(fixture.control.join("background-tasks"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;

    fs::write(fixture.control.join("wake-before-user-init"), "").unwrap();
    follow(&engine, &session, "prompt-racing-claude-wake");
    wait_turn(&engine, &session, 2).await;
    let history = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    let turn = &history.entries[1];
    assert_eq!(turn.origin, TurnOrigin::User);
    assert_eq!(turn.status, TurnStatus::Completed, "{:?}", turn.error);
    assert_eq!(
        turn.user_message.as_ref().unwrap().text.preview,
        "follow-up message"
    );
    assert!(
        turn.final_assistant_message
            .as_ref()
            .unwrap()
            .text
            .preview
            .starts_with("Hello, ")
    );
    assert_eq!(prompts(&fixture.control).len(), 2);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_followup_remembers_echo_support_before_its_first_echo() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "result-only").unwrap();
    fs::write(fixture.control.join("echo-on-attachment"), "").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    follow(&engine, &session, "second");
    wait(|| {
        let detail = engine.detail(&session).unwrap().session;
        detail
            .turns
            .get(1)
            .is_some_and(|turn| !turn.status.is_active())
            || detail
                .items
                .iter()
                .any(|item| item.text == "Waiting for the answer.")
    })
    .await;
    let active = engine.detail(&session).unwrap().session.turns[1]
        .status
        .is_active();
    fs::write(fixture.control.join("release-second-answer"), "").unwrap();
    assert!(active, "the background result settled the follow-up");
    wait_turn(&engine, &session, 2).await;
    let detail = engine.detail(&session).unwrap().session;
    let turn = &detail.turns[1];
    assert_eq!(turn.status, TurnStatus::Completed);
    let replies: Vec<_> = detail
        .items
        .iter()
        .filter(|item| item.turn_id == turn.id && item.kind == ItemKind::AssistantMessage)
        .map(|item| item.text.as_str())
        .collect();
    assert_eq!(replies, ["answer"]);
    let sent = prompts(&fixture.control);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0]["pid"], sent[1]["pid"]);
    assert_eq!(sent[0]["session"], sent[1]["session"]);
    assert_ne!(sent[0]["uuid"], sent[1]["uuid"]);
    engine.shutdown().await;
}

/// GEN-68: Claude's own subagents become children of the parent's Turn. Their streams, tools and
/// permission request are theirs, never the parent's reply, and a backgrounded child keeps
/// reporting to its Turn after that Turn's result.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_subagents_are_children_with_their_own_activity_and_requests() {
    use bytebite_code_contracts::SubagentState;

    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "subagents").unwrap();
    let engine = fixture.open("claude");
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
    ready(&engine, &fixture.workspace).await;
    let session_id = start(&engine);
    let control = || engine.read_session_control(&session_id).unwrap();
    wait(|| control().pending_requests.len() == 1).await;
    let request = control().pending_requests[0].clone();
    let items = || engine.detail(&session_id).unwrap().session.items;
    let child_id = |title: &str| {
        items()
            .into_iter()
            .find(|item| {
                item.subagent
                    .as_ref()
                    .is_some_and(|child| child.title == title)
            })
            .map(|item| item.id)
            .unwrap()
    };
    let ping = child_id("Ping");
    assert_eq!(request.child_item_id.as_deref(), Some(ping.as_str()));
    assert_eq!(control().latest_turn.unwrap().status, TurnStatus::Working);
    let answer = engine.dispatch(Command::AnswerRequest {
        command_id: "allow-child".into(),
        session_id: session_id.clone(),
        request_id: request.id.clone(),
        option_id: "allow".into(),
    });
    assert!(answer.accepted, "{answer:?}");
    wait_turn(&engine, &session_id, 1).await;
    assert!(
        invocations(&fixture.control).contains("--forward-subagent-text"),
        "the child's own text is requested"
    );
    let subagent = |title: &str| {
        items()
            .into_iter()
            .find_map(|item| item.subagent.filter(|child| child.title == title))
    };
    assert_eq!(control().latest_turn.unwrap().status, TurnStatus::Completed);
    let pong = child_id("Pong");
    let child_texts = |owner: &str| {
        items()
            .into_iter()
            .filter(|item| {
                item.kind == ItemKind::AssistantMessage
                    && item.child_item_id.as_deref() == Some(owner)
            })
            .count()
    };
    // Between Turns the background child still reports, and it keeps running.
    wait(|| child_texts(&pong) == 2).await;
    let running = subagent("Pong").unwrap();
    assert_eq!(running.state, SubagentState::Running);
    assert!(running.background);
    let first_turn = control().latest_turn.unwrap().id;
    // The next Turn starts while the background child still runs; its reports and its end
    // still reach the Turn that launched it.
    follow(&engine, &session_id, "next");
    wait_turn(&engine, &session_id, 2).await;
    wait(|| subagent("Pong").is_some_and(|child| child.state == SubagentState::Completed)).await;
    let grep = items()
        .into_iter()
        .find(|item| item.kind == ItemKind::Tool && item.child_item_id.as_deref() == Some(&pong))
        .expect("the background child's tool in the next Turn is its activity");
    assert_eq!(grep.turn_id, first_turn);
    assert!(grep.text.contains("flaky"), "{grep:?}");
    assert_eq!(grep.work.as_ref().unwrap().output, "pause.rs:12");

    let ping_child = subagent("Ping").unwrap();
    assert_eq!(ping_child.state, SubagentState::Completed);
    assert_eq!(ping_child.role.as_deref(), Some("Explore"));
    assert_eq!(
        ping_child.brief.as_deref(),
        Some("Find where the reader stops.")
    );
    assert_eq!(
        ping_child.result.as_deref(),
        Some("The reader stops at line 88.")
    );
    assert_eq!(ping_child.total_tokens, Some(1500));
    assert!(!ping_child.background);
    let pong_child = subagent("Pong").unwrap();
    assert!(pong_child.background, "it outlived its Turn");
    assert_eq!(
        pong_child.result.as_deref(),
        Some("Two pause tests are flaky.")
    );

    let saved = items();
    let texts = |owner: Option<&str>| {
        saved
            .iter()
            .filter(|item| {
                item.kind == ItemKind::AssistantMessage && item.child_item_id.as_deref() == owner
            })
            .map(|item| item.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        texts(None),
        ["Hello, world.", "Hello, world."],
        "no child text, attributed or not, joins a parent's reply"
    );
    assert!(
        !saved.iter().any(|item| item.text.contains("Orphan")),
        "a frame of an unseen launch reaches no Turn"
    );
    assert_eq!(texts(Some(&ping)), ["A is reading."]);
    assert_eq!(
        texts(Some(&pong)),
        ["B is reading.", "B found two flaky tests."]
    );
    let ping_tools = saved
        .iter()
        .filter(|item| item.kind == ItemKind::Tool && item.child_item_id.as_deref() == Some(&ping))
        .count();
    assert_eq!(ping_tools, 2, "the child's Read and Bash are its activity");
    assert!(
        !saved
            .iter()
            .any(|item| item.kind == ItemKind::Tool && item.child_item_id.is_none()),
        "a launching Agent call is the child's line, and an unseen launch's tool is no row"
    );
    assert_eq!(
        fs::read_to_string(fixture.control.join("child-answer")).unwrap(),
        "\"allow\""
    );
    engine.shutdown().await;
}

/// Gemini round 2, 2.3: Stop denies a child's open permission request, which would otherwise
/// wait on an answer no one can give once the Turn ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_denies_a_childs_open_request() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "subagents").unwrap();
    let engine = fixture.open("claude");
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
    ready(&engine, &fixture.workspace).await;
    let session_id = start(&engine);
    let control = || engine.read_session_control(&session_id).unwrap();
    wait(|| control().pending_requests.len() == 1).await;
    assert!(control().pending_requests[0].child_item_id.is_some());
    let receipt = engine.dispatch(Command::Interrupt {
        command_id: "stop-with-child-request".into(),
        session_id: session_id.clone(),
        turn_id: control().latest_turn.unwrap().id,
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| !control().latest_turn.unwrap().status.is_active()).await;
    assert_eq!(
        fs::read_to_string(fixture.control.join("child-answer"))
            .ok()
            .as_deref(),
        Some("\"deny\""),
        "the child's request was answered with a denial"
    );
    // The child's work through Stop's grace period is still its own (2.5).
    wait(|| {
        engine
            .detail(&session_id)
            .unwrap()
            .session
            .items
            .iter()
            .any(|item| {
                item.child_item_id.is_some()
                    && item.work.as_ref().is_some_and(|work| {
                        work.title == "cargo test"
                            && work.status != bytebite_code_contracts::WorkStatus::Running
                    })
            })
    })
    .await;
    engine.shutdown().await;
}

/// Gemini round 3, 1.2: a background child of Turn 1 that reports after Turn 2's prompt and
/// before Turn 2's `init` is that child's work, never a failure of Turn 2.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_background_childs_frame_before_the_next_turns_init_is_its_own() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "subagents").unwrap();
    fs::write(fixture.control.join("child-before-init"), "").unwrap();
    let engine = fixture.open("claude");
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
    ready(&engine, &fixture.workspace).await;
    let session_id = start(&engine);
    let control = || engine.read_session_control(&session_id).unwrap();
    wait(|| control().pending_requests.len() == 1).await;
    let request = control().pending_requests[0].clone();
    let answer = engine.dispatch(Command::AnswerRequest {
        command_id: "allow-child".into(),
        session_id: session_id.clone(),
        request_id: request.id.clone(),
        option_id: "allow".into(),
    });
    assert!(answer.accepted, "{answer:?}");
    wait_turn(&engine, &session_id, 1).await;
    follow(&engine, &session_id, "next");
    wait_turn(&engine, &session_id, 2).await;
    let detail = engine.detail(&session_id).unwrap().session;
    assert_eq!(
        detail.turns[1].status,
        TurnStatus::Completed,
        "{:?}",
        detail.turns[1]
    );
    let pong = detail
        .items
        .iter()
        .find(|item| {
            item.subagent
                .as_ref()
                .is_some_and(|child| child.title == "Pong")
        })
        .map(|item| item.id.clone())
        .unwrap();
    assert!(
        detail.items.iter().any(|item| item.text == "B before init."
            && item.child_item_id.as_deref() == Some(pong.as_str())),
        "the early frame is the background child's"
    );
    engine.shutdown().await;
}

/// Gemini round 3, 1.1: a child's requests that name it only by its task are its own. A refused
/// plan change is the child's plan, a malformed request is declined with a notice on the child
/// and never fails the parent, an MCP request is the child's Request, and Stop declines it and
/// one the child sends while its parent stops.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_childs_requests_by_task_are_its_own_and_stop_declines_them() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "child-requests").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    // Manual denies child permission requests immediately. Exercise Stop
    // with a mode where the child can leave an elicitation pending.
    let mode = engine.dispatch(Command::ConfigureWorkModes {
        command_id: "allow-child-requests".into(),
        expected_provider_instance: "claude".into(),
        expected_draft_revision: Some(engine.snapshot().draft.unwrap().work_mode_revision),
        session_id: None,
        modes: WorkModes {
            runtime_mode: "auto".into(),
            interaction_mode: InteractionMode::Default,
        },
    });
    assert!(mode.accepted, "{mode:?}");
    let session_id = start(&engine);
    let control = || engine.read_session_control(&session_id).unwrap();
    wait(|| control().pending_requests.len() == 1).await;
    let items = || engine.detail(&session_id).unwrap().session.items;
    let ping = items()
        .into_iter()
        .find(|item| {
            item.subagent
                .as_ref()
                .is_some_and(|child| child.title == "Ping")
        })
        .map(|item| item.id)
        .unwrap();
    assert_eq!(
        control().pending_requests[0].child_item_id.as_deref(),
        Some(ping.as_str())
    );
    assert_eq!(control().latest_turn.unwrap().status, TurnStatus::Working);
    let child_item = |kind: ItemKind| {
        items()
            .into_iter()
            .find(|item| item.kind == kind && item.child_item_id.as_deref() == Some(ping.as_str()))
    };
    assert_eq!(
        child_item(ItemKind::Plan).map(|item| item.text).as_deref(),
        Some("Child plan")
    );
    assert!(
        child_item(ItemKind::Notice).is_some(),
        "the malformed request is noted on the child"
    );
    let responses = || -> Vec<serde_json::Value> {
        fs::read_to_string(fixture.control.join("child-responses.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    };
    let answered = |id: &str| {
        responses()
            .into_iter()
            .find(|response| response["request_id"] == id)
            .map(|response| response["response"].clone())
    };
    wait(|| answered("child-malformed").is_some()).await;
    assert_eq!(answered("child-malformed").unwrap()["behavior"], "deny");
    fs::write(fixture.control.join("terminal"), "").unwrap();
    let receipt = engine.dispatch(Command::Interrupt {
        command_id: "stop-child-requests".into(),
        session_id: session_id.clone(),
        turn_id: control().latest_turn.unwrap().id,
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| !control().latest_turn.unwrap().status.is_active()).await;
    let decline = serde_json::json!({"action":"decline"});
    wait(|| answered("late-elicitation").is_some()).await;
    assert_eq!(answered("child-elicitation"), Some(decline.clone()));
    assert_eq!(answered("late-elicitation"), Some(decline));
    engine.shutdown().await;
}

fn invocations(control: &Path) -> String {
    fs::read_to_string(control.join("invocations")).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_late_authentication_failure_cannot_replace_a_newer_account_check() {
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "prompt-auth-rejected").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let account = || {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .into_iter()
            .find(|check| check.provider_instance == "claude")
            .unwrap()
    };
    let before = account().catalog_revision.unwrap();
    fs::write(fixture.control.join("hold-initialize"), "").unwrap();
    let session = start(&engine);
    wait(|| fixture.control.join("initialize-waiting").exists()).await;
    let receipt = engine.dispatch(Command::RecheckProvider {
        command_id: "check-during-prompt".into(),
        provider_instance: "claude".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| account().catalog_revision.is_some_and(|id| id != before)).await;
    let current = account().catalog_revision;
    fs::remove_file(fixture.control.join("hold-initialize")).unwrap();
    wait_turn(&engine, &session, 1).await;
    let failed = &engine.detail(&session).unwrap().session.turns[0];
    assert_eq!(failed.status, TurnStatus::Failed);
    assert!(
        failed
            .error
            .as_ref()
            .unwrap()
            .contains("rejected authentication")
    );
    assert_eq!(account().catalog_revision, current);
    assert!(account().availability.is_some());
    assert!(account().error.is_none());
    assert_eq!(prompts(&fixture.control).len(), 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rejected_prompt_invalidates_only_its_account_and_recheck_never_resends() {
    const MESSAGE: &str = "Claude Code rejected authentication for this request. Check the account in Settings → Providers or sign in again.";
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "prompt-auth-rejected").unwrap();
    let engine = fixture.open("claude");
    ready(&engine, &fixture.workspace).await;
    let check = |instance: &str| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .into_iter()
            .find(|check| check.provider_instance == instance)
            .unwrap()
    };
    wait(|| check("other").availability.is_some()).await;
    let catalog = check("claude").last_successful_catalog.unwrap();
    let session = start(&engine);
    wait_turn(&engine, &session, 1).await;
    let failed = engine.detail(&session).unwrap().session;
    let first = &failed.turns[0];
    assert_eq!(first.status, TurnStatus::Failed);
    assert_eq!(first.error.as_deref(), Some(MESSAGE));
    assert!(first.limit.is_none());
    assert!(
        failed
            .items
            .iter()
            .any(|item| item.kind == ItemKind::Notice && item.text.contains("Not logged in"))
    );
    let rejected = check("claude");
    assert_eq!(rejected.error.as_deref(), Some(MESSAGE));
    assert!(rejected.availability.is_none());
    assert!(rejected.catalog_revision.is_none());
    assert_eq!(rejected.last_successful_catalog, Some(catalog));
    assert!(check("other").availability.is_some());
    assert_eq!(prompts(&fixture.control).len(), 1);

    fs::write(fixture.control.join("scenario"), "resume").unwrap();
    let receipt = engine.dispatch(Command::RecheckProvider {
        command_id: "check-after-auth".into(),
        provider_instance: "claude".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| check("claude").availability.is_some()).await;
    assert_eq!(prompts(&fixture.control).len(), 1);
    follow(&engine, &session, "explicit-follow-up");
    wait_turn(&engine, &session, 2).await;
    let sent = prompts(&fixture.control);
    assert_eq!(sent.len(), 2);
    assert_ne!(sent[0]["pid"], sent[1]["pid"]);
    assert_eq!(sent[0]["session"], sent[1]["session"]);
    let restored = engine.detail(&session).unwrap().session;
    assert_eq!(restored.turns[1].status, TurnStatus::Completed);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_signed_out_check_is_logged_as_signed_out_without_the_clis_output() {
    // GEN-298: a sign-out shows in the local error log as its own reason.
    let fixture = Fixture::new();
    fs::write(fixture.control.join("scenario"), "bad-auth").unwrap();
    let data = fixture.root.path().join("store");
    let log = bytebite_code_engine::ErrorLog::start(&data).unwrap();
    let registry = ProviderRegistry::new(
        "claude",
        Arc::new(ClaudeProvider::new(fixture.executable.clone())),
    )
    .unwrap();
    let engine = Engine::open_with_managed_workspaces_and_errors(
        fixture.workspace.clone(),
        registry,
        data,
        Some(log.clone()),
    );
    engine.start_provider_checks();
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| {
                check
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("not signed in"))
            })
    })
    .await;
    engine.shutdown().await;
    log.flush().unwrap();
    let read = log.read().unwrap();
    assert!(
        read.content
            .contains("[provider.signed_out] Claude reported it is not signed in."),
        "{}",
        read.content
    );
    assert!(
        !read.content.contains("[provider.check]"),
        "{}",
        read.content
    );
    // The CLI's own answer, which names the account, never reaches the log.
    let stored = fs::read_to_string(read.path).unwrap();
    for private in ["loggedIn", "claude.ai", "firstParty"] {
        assert!(!stored.contains(private), "{stored}");
    }
}
