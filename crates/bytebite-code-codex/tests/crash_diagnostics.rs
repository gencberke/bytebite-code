use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, TurnStatus};
use bytebite_code_engine::{Engine, ErrorLog, ProviderRegistry};
use bytebite_code_provider::Provider;
use bytebite_code_provider_test_support::{
    liveness::{process_alive, process_state},
    staged_provider::{StagedProvider, scripted_peer},
};
use std::{fs, path::Path, sync::Arc, time::Duration};

const EXCERPT: &str = "Error: permission denied while loading fixture 私";

fn providers(root: &Path, name: &str, crash: bool) -> ProviderRegistry {
    let (scenario, variables) = match (name, crash) {
        ("codex", true) => ("failure", "BYTEBITE_CODE_CODEX"),
        ("codex", false) => ("ordinary", "BYTEBITE_CODE_CODEX"),
        ("claude", true) => ("missing-terminal", "BYTEBITE_CODE_CLAUDE"),
        _ => ("text", "BYTEBITE_CODE_CLAUDE"),
    };
    let executable = StagedProvider::new(scripted_peer(&format!("bytebite-code-scripted-{name}")))
        .variable(&format!("{variables}_SCENARIO"), scenario)
        .variable(&format!("{variables}_CONTROL_DIR"), root)
        .stage(root, name);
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
        let logs = engine.provider_log_directory().unwrap();
        assert_eq!(logs, store.join("diagnostics/provider"));
        let raw = fs::read_to_string(logs.join("events.jsonl")).unwrap();
        for excluded in [
            EXCERPT,
            "Run fixture",
            session.as_str(),
            root.path().to_str().unwrap(),
        ] {
            assert!(!raw.contains(excluded), "{name} leaked private data");
        }
        let rows: Vec<serde_json::Value> = raw
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let prompt = rows
            .iter()
            .position(|row| {
                row["agent"] == name
                    && (row["event"]["queued"] == "prompt" || row["event"]["written"] == "prompt")
            })
            .expect("the provider received a prompt attempt");
        let connection = &rows[prompt]["connection"];
        let mut events = rows[prompt + 1..]
            .iter()
            .filter(|row| row["connection"] == *connection);
        if crash {
            assert!(
                events
                    .clone()
                    .filter(|row| row["event"] == "outputClosed")
                    .count()
                    <= 1,
                "{name} logged a closed output twice for one connection"
            );
            assert!(
                events.any(|row| matches!(
                    row["event"].as_str(),
                    Some("outputClosed" | "readFailed" | "transportFailed")
                )),
                "{name} failed without a diagnostic"
            );
        } else {
            assert!(
                events.any(|row| row["event"]["received"] == "completed"),
                "{name} did not record completion"
            );
        }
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
