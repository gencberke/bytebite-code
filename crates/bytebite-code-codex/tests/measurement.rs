#![cfg(unix)]
//! A measured send through the real Codex adapter and the scripted Codex peer
//! records the version probe, the app-server start, the first output and the
//! answer's durable acceptance apart from the provider's confirmation.
//! Run with `--features measure,bytebite-code-engine/measure,bytebite-code-engine/diagnostics`.

use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, TurnStatus};
use bytebite_code_engine::{Engine, HistorySnapshot as Snapshot};
use serde_json::Value;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;
use tokio::time::timeout;

fn scripted_codex(dir: &Path, scenario: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let executable = dir.join("codex");
    let current = std::env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let binary = [
        parent.join("bytebite-code-scripted-codex"),
        parent.join("../bytebite-code-scripted-codex"),
    ]
    .into_iter()
    .find(|path| path.is_file())
    .expect("scripted peer beside test build")
    .canonicalize()
    .unwrap();
    let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\nexport BYTEBITE_CODE_CODEX_SCENARIO='{scenario}'\nexport BYTEBITE_CODE_CODEX_CONTROL_DIR={}\nexec {} \"$@\"\n",
            quote(dir),
            quote(&binary)
        ),
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    executable
}

async fn wait(engine: &Engine, predicate: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let mut subscription = engine.subscribe();
    timeout(Duration::from_secs(10), async {
        loop {
            let snapshot = engine.snapshot();
            if predicate(&snapshot) {
                return snapshot;
            }
            subscription.events.recv().await.unwrap();
        }
    })
    .await
    .unwrap_or_else(|_| panic!("deadline: {:?}", engine.snapshot()))
}

fn events(directory: &Path) -> Vec<Value> {
    std::fs::read_to_string(directory.join("events.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

async fn wait_for_event(directory: &Path, name: &str) -> Vec<Value> {
    timeout(Duration::from_secs(5), async {
        loop {
            let lines = events(directory);
            if lines.iter().any(|line| line["event"] == name) {
                return lines;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {name}: {:#?}", events(directory)))
}

fn at(lines: &[Value], name: &str) -> f64 {
    lines
        .iter()
        .find(|line| line["event"] == name)
        .unwrap_or_else(|| panic!("no {name} in {lines:#?}"))["at"]
        .as_f64()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn measured_codex_send_records_probe_spawn_output_and_answer() {
    let dir = TempDir::new().unwrap();
    let measured = dir.path().join("measure");
    // SAFETY: set before the engine or adapter starts any thread.
    unsafe { std::env::set_var("BYTEBITE_CODE_MEASURE_DIR", &measured) };
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        * 1000.0;
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(CodexProvider::new(scripted_codex(
            dir.path(),
            "mcp-approval-persistence",
        ))),
        dir.path().join("store"),
    );
    assert!(
        engine
            .dispatch(Command::Configure {
                project_id: None,
                command_id: "setup".into(),
                workspace: dir.path().to_string_lossy().into(),
                model: None,
                effort: None
            })
            .accepted
    );
    wait(&engine, |s| {
        s.draft.as_ref().is_some_and(|x| x.selection.is_some())
    })
    .await;
    let send = engine.dispatch(Command::StartSession {
        command_id: "send".into(),
        text: "fixture".into(),
        expected_draft_revision: None,
    });
    assert!(send.accepted, "{send:?}");
    let pending = wait(&engine, |s| {
        s.sessions
            .first()
            .is_some_and(|session| !session.requests.is_empty())
    })
    .await;
    let session = &pending.sessions[0];
    let request = &session.requests[0];
    let answer = engine.dispatch(Command::AnswerRequest {
        command_id: "answer".into(),
        session_id: session.id.clone(),
        request_id: request.id.clone(),
        option_id: request.options[0].id.clone(),
    });
    assert!(answer.accepted, "{answer:?}");
    std::fs::write(dir.path().join("resolution"), "release").unwrap();
    wait(&engine, |s| {
        s.sessions[0].turns[0].status == TurnStatus::Completed
    })
    .await;
    let lines = wait_for_event(&measured, "turn.terminal").await;

    let spawned = lines
        .iter()
        .find(|line| line["event"] == "send.provider.spawned")
        .unwrap_or_else(|| panic!("{lines:#?}"));
    assert!(spawned["detail"]["pid"].as_u64().unwrap() > 1);
    // The workspace ties the spawn to the engine's Turn: one active Turn per workspace.
    let provider_started = lines
        .iter()
        .find(|line| line["event"] == "send.provider.started")
        .unwrap();
    assert_eq!(
        spawned["detail"]["workspace"],
        provider_started["detail"]["workspace"]
    );
    assert_eq!(provider_started["turnId"], send.turn_id.as_deref().unwrap());
    assert!(at(&lines, "send.versionProbe.start") >= started);
    assert!(at(&lines, "send.versionProbe.start") <= at(&lines, "send.versionProbe.end"));
    assert!(at(&lines, "send.versionProbe.end") <= at(&lines, "send.provider.started"));
    assert!(at(&lines, "send.provider.started") <= at(&lines, "send.provider.spawned"));
    assert!(at(&lines, "send.provider.spawned") <= at(&lines, "send.provider.firstOutput"));
    let answer_durable = lines
        .iter()
        .find(|line| line["event"] == "command.durable" && line["commandId"] == "answer")
        .unwrap_or_else(|| panic!("{lines:#?}"));
    assert_eq!(answer_durable["detail"]["kind"], "answerRequest");
    let durable = answer_durable["at"].as_f64().unwrap();
    assert!(durable <= at(&lines, "request.answer.submitted"));
    assert!(durable <= at(&lines, "request.answer.providerConfirmed"));
    engine.shutdown().await;
}
