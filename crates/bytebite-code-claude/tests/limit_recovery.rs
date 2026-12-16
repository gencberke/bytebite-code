#![cfg(target_os = "macos")]
//! A Claude Code Turn stopped by the account's usage limit (GEN-72), through
//! the real engine and Claude adapter with only the CLI scripted.

use bytebite_code_claude::ClaudeProvider;
use bytebite_code_contracts::{Command, SessionControl, TurnStatus};
use bytebite_code_engine::Engine;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

fn quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

struct Fixture {
    root: TempDir,
    workspace: PathBuf,
    control: PathBuf,
}

impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let control = root.path().join("control");
        for path in [&workspace, &control] {
            fs::create_dir(path).unwrap();
        }
        let current = std::env::current_exe().unwrap();
        let parent = current.parent().unwrap();
        let peer = [
            parent.join("bytebite-code-scripted-claude"),
            parent.join("../bytebite-code-scripted-claude"),
        ]
        .into_iter()
        .find(|path| path.is_file())
        .expect("build and stage scripted Claude first")
        .canonicalize()
        .unwrap();
        let executable = control.join("claude");
        fs::write(
            &executable,
            format!(
                "#!/bin/sh\nexport BYTEBITE_CODE_CLAUDE_CONTROL_DIR={}\nexport BYTEBITE_CODE_CLAUDE_SCENARIO='{scenario}'\nprintf '%s\\n' \"$*\" >> {}\nexec {} \"$@\"\n",
                quote(&control),
                quote(&control.join("invocations")),
                quote(&peer)
            ),
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            root,
            workspace,
            control,
        }
    }

    async fn open(&self) -> Engine {
        let engine = Engine::open(
            self.workspace.clone(),
            Arc::new(ClaudeProvider::new(self.control.join("claude"))),
            self.root.path().join("store"),
        );
        engine.start_provider_checks();
        wait(|| engine.snapshot().draft.is_some_and(|setup| !setup.checking)).await;
        let configured = engine.dispatch(Command::Configure {
            command_id: "select-haiku".into(),
            workspace: self.workspace.to_string_lossy().into_owned(),
            model: Some("haiku".into()),
            effort: Some("medium".into()),
            project_id: None,
        });
        assert!(configured.accepted, "{configured:?}");
        engine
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

async fn settled(engine: &Engine, session: &str, turns: u32) -> SessionControl {
    let mut control = None;
    wait(|| {
        control = engine.read_session_control(session).ok().filter(|control| {
            control
                .latest_turn
                .as_ref()
                .is_some_and(|turn| turn.position + 1 == turns && !turn.status.is_active())
        });
        control.is_some()
    })
    .await;
    control.unwrap()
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

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_window_stops_the_turn_with_its_reset_and_resume_continues_the_conversation() {
    let f = Fixture::new("usage-limit");
    fs::write(f.control.join("limit-reset-seconds"), "5400").unwrap();
    let engine = f.open().await;
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as f64;
    let session = start(&engine);
    let limited = settled(&engine, &session, 1).await;
    let turn = limited.latest_turn.unwrap();
    assert_eq!(turn.status, TurnStatus::Failed);
    let items = engine.detail(&session).unwrap().session.items;
    assert!(items.iter().any(
        |item| item.kind == bytebite_code_contracts::ItemKind::Notice
            && item.text == "Allowance exhausted"
    ));
    assert!(
        !items
            .iter()
            .any(|item| item.kind == bytebite_code_contracts::ItemKind::AssistantMessage)
    );
    let reset = turn
        .limit
        .and_then(|limit| limit.resets_at_ms)
        .expect("reset");
    assert!(reset >= (before + 5400.0) * 1000.0 && reset <= (before + 5460.0) * 1000.0);
    assert_eq!(limited.summary.limit.unwrap().resets_at_ms, Some(reset));

    let resumed = engine.dispatch(Command::ResumeLimitedTurn {
        command_id: "resume".into(),
        session_id: session.clone(),
        turn_id: turn.id,
    });
    assert!(resumed.accepted, "{resumed:?}");
    let continued = settled(&engine, &session, 2).await;
    assert_eq!(continued.latest_turn.unwrap().status, TurnStatus::Completed);
    assert_eq!(continued.summary.limit, None);
    // The continuation went to the same live conversation: no second Turn process.
    let invocations = fs::read_to_string(f.control.join("invocations")).unwrap();
    assert_eq!(
        invocations
            .lines()
            .filter(|line| line.contains("--include-partial-messages"))
            .count(),
        1,
        "{invocations}"
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_window_without_a_reset_offers_resume_only() {
    let f = Fixture::new("usage-limit-no-reset");
    let engine = f.open().await;
    // With the setting on, a limit without a reset still does not arm.
    let saved = engine.dispatch(Command::SaveSetting {
        command_id: "auto resume".into(),
        setting: bytebite_code_contracts::Setting {
            key: "general.autoResumeLimited".into(),
            value: true.into(),
        },
    });
    assert!(saved.accepted, "{saved:?}");
    let session = start(&engine);
    let limited = settled(&engine, &session, 1).await;
    let turn = limited.latest_turn.unwrap();
    assert_eq!(turn.status, TurnStatus::Failed);
    assert_eq!(turn.limit.unwrap().resets_at_ms, None);
    let summary = limited.summary.limit.expect("Session limit");
    assert_eq!(summary.auto_resume_at_ms, None);
    let resumed = engine.dispatch(Command::ResumeLimitedTurn {
        command_id: "resume".into(),
        session_id: session.clone(),
        turn_id: turn.id,
    });
    assert!(resumed.accepted, "{resumed:?}");
    let continued = settled(&engine, &session, 2).await;
    assert_eq!(continued.latest_turn.unwrap().status, TurnStatus::Completed);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_overloaded_api_is_an_ordinary_failure() {
    let f = Fixture::new("overloaded");
    let engine = f.open().await;
    let session = start(&engine);
    let control = settled(&engine, &session, 1).await;
    let turn = control.latest_turn.unwrap();
    assert_eq!(turn.status, TurnStatus::Failed);
    assert_eq!(turn.limit, None);
    assert_eq!(control.summary.limit, None);
    engine.shutdown().await;
}
