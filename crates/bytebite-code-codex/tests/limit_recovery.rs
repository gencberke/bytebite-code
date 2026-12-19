//! A Codex Turn stopped by the account's usage limit (GEN-72), through the
//! real engine and Codex adapter with only the app-server scripted.

use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, SessionControl, TurnStatus};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

fn fixture(root: &Path, scenario: &str) -> (Engine, PathBuf) {
    let control = root.join("control");
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&control).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let peer = scripted_peer("bytebite-code-scripted-codex");
    let executable = StagedProvider::new(peer)
        .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
        .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", &control)
        .stage(&control, "codex");
    // Every Turn after the limited one completes without waiting.
    std::fs::write(control.join("continue"), "").unwrap();
    let engine = Engine::open_with_managed_workspaces(
        workspace,
        ProviderRegistry::new("default", Arc::new(CodexProvider::new(executable))).unwrap(),
        root.join("store"),
    );
    engine.start_provider_checks();
    (engine, control)
}

async fn settled(engine: &Engine, session: &str, turns: u32) -> SessionControl {
    timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(control) = engine.read_session_control(session)
                && control
                    .latest_turn
                    .as_ref()
                    .is_some_and(|turn| turn.position + 1 == turns && !turn.status.is_active())
            {
                return control;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the Turn did not settle")
}

async fn start(engine: &Engine) -> String {
    timeout(Duration::from_secs(15), async {
        while !engine
            .snapshot()
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
        {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("provider setup did not finish");
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "work".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    started.session_id.unwrap()
}

fn sent(control: &Path, method: &str) -> usize {
    std::fs::read_to_string(control.join("peer.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|entry| entry["stage"] == "received" && entry["value"]["method"] == method)
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_usage_limit_with_a_full_window_reports_its_reset_and_resumes_the_thread() {
    let root = TempDir::new().unwrap();
    let (engine, control) = fixture(root.path(), "usage-limit");
    std::fs::write(control.join("limit-reset-seconds"), "7200").unwrap();
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as f64;
    let session = start(&engine).await;
    let limited = settled(&engine, &session, 1).await;
    let turn = limited.latest_turn.unwrap();
    assert_eq!(turn.status, TurnStatus::Failed);
    let reset = turn
        .limit
        .and_then(|limit| limit.resets_at_ms)
        .expect("reset");
    assert!(reset >= (before + 7200.0) * 1000.0 && reset <= (before + 7260.0) * 1000.0);
    let limit = limited.summary.limit.unwrap();
    assert_eq!(limit.turn_id, turn.id);
    assert_eq!(limit.resets_at_ms, Some(reset));
    assert_eq!(
        limit.auto_resume_at_ms, None,
        "automatic resume is off by default"
    );

    let resumed = engine.dispatch(Command::ResumeLimitedTurn {
        command_id: "resume".into(),
        session_id: session.clone(),
        turn_id: turn.id.clone(),
    });
    assert!(resumed.accepted, "{resumed:?}");
    let continued = settled(&engine, &session, 2).await;
    let continuation = continued.latest_turn.unwrap();
    assert_eq!(continuation.status, TurnStatus::Completed);
    assert_eq!(
        continuation.user_message.map(|item| item.text.preview),
        Some("Continue where you left off.".into())
    );
    assert_eq!(continued.summary.limit, None);
    assert_eq!(sent(&control, "thread/start"), 1, "no new conversation");
    assert_eq!(sent(&control, "turn/start"), 2);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_usage_limit_without_a_reported_reset_offers_resume_only() {
    let root = TempDir::new().unwrap();
    let (engine, _) = fixture(root.path(), "usage-limit-no-reset");
    let enable = engine.dispatch(Command::SaveSetting {
        command_id: "auto".into(),
        setting: bytebite_code_contracts::Setting {
            key: "general.autoResumeLimited".into(),
            value: true.into(),
        },
    });
    assert!(enable.accepted, "{enable:?}");
    let session = start(&engine).await;
    let limited = settled(&engine, &session, 1).await;
    let turn = limited.latest_turn.unwrap();
    assert_eq!(turn.status, TurnStatus::Failed);
    assert_eq!(turn.limit.unwrap().resets_at_ms, None);
    let limit = limited.summary.limit.unwrap();
    assert_eq!(limit.auto_resume_at_ms, None);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rate_limit_codex_retries_is_not_a_usage_limit() {
    let root = TempDir::new().unwrap();
    let (engine, peer) = fixture(root.path(), "rate-limit-retry");
    let session = start(&engine).await;
    let control = settled(&engine, &session, 1).await;
    let turn = control.latest_turn.unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    assert_eq!(turn.limit, None);
    assert_eq!(control.summary.limit, None);
    engine.shutdown().await;
    assert_eq!(sent(&peer, "turn/start"), 1);
    let folder = engine.provider_log_directory().unwrap();
    let log = std::fs::read_to_string(folder.join("events.jsonl")).unwrap();
    let received: Vec<_> = log
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter_map(|row| row["event"]["received"].as_str().map(str::to_owned))
        .collect();
    assert!(received.iter().any(|event| event == "retrying"));
    assert!(!received.iter().any(|event| event == "failed"));
    assert!(received.iter().any(|event| event == "completed"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_fatal_error_that_is_not_a_limit_decides_the_failure() {
    let root = TempDir::new().unwrap();
    let (engine, _) = fixture(root.path(), "usage-limit-superseded");
    let session = start(&engine).await;
    let control = settled(&engine, &session, 1).await;
    let turn = control.latest_turn.unwrap();
    assert_eq!(turn.status, TurnStatus::Failed);
    assert_eq!(turn.limit, None);
    assert_eq!(control.summary.limit, None);
    engine.shutdown().await;
}
