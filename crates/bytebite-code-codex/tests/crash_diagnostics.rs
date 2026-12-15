#![cfg(target_os = "macos")]

use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, TurnStatus};
use bytebite_code_engine::{Engine, ErrorLog, ProviderRegistry};
use bytebite_code_provider::Provider;
use bytebite_code_provider_test_support::liveness::{process_alive, process_state};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, sync::Arc, time::Duration};

const EXCERPT: &str = "Error: permission denied while loading fixture 私";

fn providers(root: &Path, name: &str, crash: bool) -> ProviderRegistry {
    let binary = std::env::current_exe().unwrap();
    let executable = root.join(name);
    let (scenario, variables) = match (name, crash) {
        ("codex", true) => ("failure", "BYTEBITE_CODE_CODEX"),
        ("codex", false) => ("ordinary", "BYTEBITE_CODE_CODEX"),
        ("claude", true) => ("missing-terminal", "BYTEBITE_CODE_CLAUDE"),
        _ => ("text", "BYTEBITE_CODE_CLAUDE"),
    };
    let peer = binary
        .parent()
        .unwrap()
        .join(format!("bytebite-code-scripted-{name}"));
    let peer = peer.canonicalize().unwrap();
    let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
    fs::write(&executable, format!("#!/bin/sh\nexport {variables}_SCENARIO='{scenario}'\nexport {variables}_CONTROL_DIR={}\nexec {} \"$@\"\n", quote(root), quote(&peer))).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    let provider: Arc<dyn Provider> = if name == "codex" {
        Arc::new(CodexProvider::new(executable))
    } else {
        Arc::new(ClaudeProvider::new(executable))
    };
    ProviderRegistry::new(name, provider).unwrap()
}

async fn wait(mut predicate: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(12), async {
        while !predicate() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("provider failure did not settle");
}

#[tokio::test(flavor = "current_thread")]
async fn process_stderr_stays_with_failed_turn_and_owned_children_are_reaped() {
    for (name, crash) in [
        ("codex", true),
        ("claude", true),
        ("codex", false),
        ("claude", false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let store = root.path().join("store");
        let log = ErrorLog::start(&store).unwrap();
        let open = || {
            Engine::open_with_managed_workspaces_and_errors(
                root.path().into(),
                providers(root.path(), name, crash),
                store.clone(),
                Some(log.clone()),
            )
        };
        let engine = open();
        engine.start_provider_checks();
        wait(|| {
            engine
                .snapshot()
                .draft
                .is_some_and(|setup| !setup.checking && setup.selection.is_some())
        })
        .await;
        fs::write(root.path().join("emit-stderr"), "yes").unwrap();
        fs::write(root.path().join("continue"), "yes").unwrap();
        let receipt = engine.dispatch(Command::StartSession {
            command_id: "fixture-turn".into(),
            text: "Run fixture".into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{name}: {receipt:?}");
        let session = receipt.session_id.unwrap();
        let state = || engine.read_session_control(&session).unwrap();
        wait(|| {
            !state().runtime_present
                && state()
                    .latest_turn
                    .is_some_and(|turn| !turn.status.is_active())
        })
        .await;
        let turn = state().latest_turn.unwrap();
        assert_eq!(
            turn.status,
            if crash {
                TurnStatus::Failed
            } else {
                TurnStatus::Completed
            },
            "{name}: {turn:?}"
        );
        let turn = serde_json::to_value(turn).unwrap();
        assert_eq!(
            turn["failureDetail"].as_str(),
            crash.then_some(EXCERPT),
            "{name}: {turn}"
        );
        if crash {
            let pid: u32 = fs::read_to_string(root.path().join("stderr-child-pid"))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            assert!(
                !process_alive(pid),
                "{name}: child {pid} still alive: {:?}",
                process_state(pid)
            );
        }
        engine.shutdown().await;
        log.flush().unwrap();
        let record = log.read().unwrap();
        assert_eq!(
            record.content.contains("[provider.turn]"),
            crash,
            "{name}: {}",
            record.content
        );
        assert!(!record.content.contains(EXCERPT));
        if crash {
            assert!(!fs::read_to_string(record.path).unwrap().contains(EXCERPT));
        }
        drop(engine);
        let engine = open();
        let saved = engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .unwrap();
        assert_eq!(
            serde_json::to_value(saved).unwrap()["failureDetail"].as_str(),
            crash.then_some(EXCERPT)
        );
        engine.shutdown().await;
    }
}
