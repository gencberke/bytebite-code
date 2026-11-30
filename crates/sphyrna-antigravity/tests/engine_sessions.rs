#![cfg(target_os = "macos")]
//! An Antigravity Session through the engine: its history, the runtime it
//! keeps between Turns and the conversation it reopens after a restart.

use sphyrna_antigravity::AntigravityProvider;
use sphyrna_contracts::{Command, ItemKind, ModelSelection, TurnStatus};
use sphyrna_engine::{Engine, ProviderRegistry};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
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
    executable: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let control = root.path().join("control");
        for path in [&workspace, &control] {
            fs::create_dir(path).unwrap();
        }
        let current = std::env::current_exe().unwrap();
        let parent = current.parent().unwrap();
        let peer = std::env::var("SPHYRNA_TEST_ANTIGRAVITY")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                [
                    parent.join("sphyrna-scripted-antigravity"),
                    parent.join("../sphyrna-scripted-antigravity"),
                ]
                .into_iter()
                .find(|path| path.is_file())
                .expect("build the scripted Antigravity peer first")
                .canonicalize()
                .unwrap()
            });
        let executable = control.join("agy");
        let script = format!(
            "#!/bin/sh\nexport SPHYRNA_ANTIGRAVITY_SCENARIO=text\nexport SPHYRNA_ANTIGRAVITY_CONTROL_DIR={}\nprintf '%s\\n' \"$*\" >> {}\nexec {} \"$@\"\n",
            quote(&control),
            quote(&control.join("launches")),
            quote(&peer)
        );
        fs::write(&executable, script).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_keeps_its_runtime_between_turns_and_reopens_its_conversation() {
    let fixture = Fixture::new();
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
