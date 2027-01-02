//! Text the app pushes into a working Codex Turn (a delegated task's result,
//! D-79) goes in as Codex's own subagent notice, not as a steer: a steer
//! interrupts the response being written.
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{InteractionMode, ModelSelection, WorkModes};
use bytebite_code_provider::{
    AttachmentStatus, Provider, ProviderControl, RuntimeGeneration, RuntimeLaunch, SteerPermit,
    TurnRequest,
    protocol::{Outcome, ProviderEvent, SteerResult},
};
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use serde_json::Value;
use std::{path::Path, time::Duration};
use tempfile::TempDir;
use tokio::{sync::mpsc, time::timeout};

fn setup(control_files: &[&str]) -> (TempDir, CodexProvider) {
    let dir = TempDir::new().unwrap();
    let binary = scripted_peer("bytebite-code-scripted-codex");
    let exe = StagedProvider::new(binary)
        .variable("BYTEBITE_CODE_CODEX_SCENARIO", "ordinary")
        .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", dir.path())
        .stage(dir.path(), "codex");
    for file in control_files {
        std::fs::write(dir.path().join(file), "").unwrap();
    }
    (dir, CodexProvider::new(exe))
}

fn requests(dir: &Path, method: &str) -> Vec<Value> {
    std::fs::read_to_string(dir.join("peer.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|entry| entry["stage"] == "received" && entry["value"]["method"] == method)
        .map(|entry| entry["value"].clone())
        .collect()
}

struct Pushed {
    /// What the adapter reported for the push while the Turn ran, if anything.
    result: Option<SteerResult>,
    outcome: Outcome,
    dir: TempDir,
}

/// Start a Turn, push `text` into it once it takes input, then let it end.
async fn push(control_files: &[&str], text: &str) -> Pushed {
    let (dir, provider) = setup(control_files);
    let (events, mut received) = mpsc::unbounded_channel();
    let (control, mut controls) = mpsc::unbounded_channel();
    let selection = ModelSelection {
        provider: "Codex".into(),
        model: "scripted-model".into(),
        effort: Some("low".into()),
        modes: vec![],
    };
    let launch = RuntimeLaunch {
        fork: None,
        reviewed_transcript: None,
        provider_instance: "codex".into(),
        generation: RuntimeGeneration::next(),
        workspace: dir.path().canonicalize().unwrap(),
        runtime_registry: None,
        conversation_reference: None,
        model_selection: selection.clone(),
        work_modes: None,
        agent_endpoint: None,
    };
    let mut runtime = provider.open_runtime(launch, &events).await.unwrap();
    assert!(matches!(
        runtime.attach(&mut controls, &events).await.unwrap(),
        AttachmentStatus::Ready
    ));
    let turn = runtime.send_turn(
        TurnRequest {
            skills: Vec::new(),
            model_selection: selection,
            work_modes: Some(WorkModes {
                runtime_mode: "manual".into(),
                interaction_mode: InteractionMode::Default,
            }),
            attachments: vec![],
            text: "Start working".into(),
            compaction: false,
        },
        &mut controls,
        &events,
    );
    let drive = async {
        loop {
            match received.recv().await.expect("adapter events") {
                ProviderEvent::SteeringReady => break,
                _ => continue,
            }
        }
        control
            .send(ProviderControl::Steer {
                attachments: vec![],
                command_id: "push".into(),
                text: text.into(),
                skills: Default::default(),
                permit: SteerPermit::default(),
                origin: bytebite_code_provider::SteerOrigin::App,
            })
            .unwrap();
        // The grace for a recorded note is one second.
        let result = timeout(Duration::from_secs(3), async {
            loop {
                if let Some(ProviderEvent::SteerResult { command_id, result }) =
                    received.recv().await
                {
                    assert_eq!(command_id, "push");
                    if control_files.contains(&"inject-late")
                        && matches!(result, SteerResult::Uncertain { .. })
                    {
                        continue;
                    }
                    return result;
                }
            }
        })
        .await
        .ok();
        std::fs::write(dir.path().join("finish-turn"), "").unwrap();
        result
    };
    let (end, result) = timeout(Duration::from_secs(20), async { tokio::join!(turn, drive) })
        .await
        .expect("scripted Turn deadline");
    let outcome = end.unwrap().expect("terminal Turn").outcome;
    runtime.close().await.unwrap();
    Pushed {
        result,
        outcome,
        dir,
    }
}

#[tokio::test]
async fn a_pushed_result_enters_as_a_subagent_notice_and_never_as_a_steer() {
    let control_files = &["inject-read"];
    let pushed = push(
        control_files,
        "Delegated task t1 (Storage) [completed]:\nSQLite",
    )
    .await;
    assert!(
        matches!(pushed.result, Some(SteerResult::Applied)),
        "{control_files:?}: {:?}",
        pushed.result
    );
    assert!(matches!(pushed.outcome, Outcome::Completed));
    assert!(requests(pushed.dir.path(), "turn/steer").is_empty());
    let notes = requests(pushed.dir.path(), "thread/inject_items");
    assert_eq!(notes.len(), 1);
    let item = &notes[0]["params"]["items"][0];
    assert_eq!(item["role"], "user");
    assert_eq!(
        item["content"][0]["text"],
        "<subagent_notification>\nDelegated task t1 (Storage) [completed]:\nSQLite\n</subagent_notification>"
    );
}

#[tokio::test]
async fn a_recorded_note_can_be_consumed_after_the_steer_slot_is_free() {
    let pushed = push(&["inject-late"], "Task t1 ended.").await;
    assert!(matches!(pushed.result, Some(SteerResult::Applied)));
    assert_eq!(requests(pushed.dir.path(), "thread/inject_items").len(), 1);
}

#[tokio::test]
async fn a_note_that_met_the_turns_end_is_not_reported_as_read() {
    // Codex answers `{}` for a Turn that was already ending too; the note is
    // then history, and the engine settles the push as unconfirmed.
    let pushed = push(
        &["inject-at-end"],
        "Delegated task t1 (Storage) [completed]:\nSQLite",
    )
    .await;
    assert_eq!(requests(pushed.dir.path(), "thread/inject_items").len(), 1);
    assert!(pushed.result.is_none(), "{:?}", pushed.result);
    assert!(matches!(pushed.outcome, Outcome::Completed));
}

#[tokio::test]
async fn recorded_input_needs_a_matching_turn_and_message() {
    for files in [
        &[][..],
        &["inject-work"],
        &["inject-other-turn"],
        &["inject-other-text"],
    ] {
        let pushed = push(files, "Task t1 ended.").await;
        assert!(
            matches!(pushed.result, Some(SteerResult::Uncertain { .. })),
            "{files:?}: {:?}",
            pushed.result
        );
        assert!(matches!(pushed.outcome, Outcome::Completed));
    }
}

#[tokio::test]
async fn a_refused_note_is_reported_refused() {
    let pushed = push(
        &["inject-refuse"],
        "Delegated task t1 (Storage) [completed]:\nSQLite",
    )
    .await;
    assert!(
        matches!(&pushed.result, Some(SteerResult::Rejected { reason }) if reason.contains("scripted inject refused")),
        "{:?}",
        pushed.result
    );
}
