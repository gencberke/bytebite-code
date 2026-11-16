#![cfg(unix)]
use sphyrna_codex::CodexProvider;
use sphyrna_contracts::{InteractionMode, ItemKind, ModelSelection, WorkModes};
use sphyrna_provider::{Provider, StartRequest, protocol::ProviderEvent};
use std::{path::Path, time::Duration};
use tempfile::TempDir;
use tokio::{sync::mpsc, time::timeout};

fn setup(scenario: &str) -> (TempDir, CodexProvider) {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let exe = dir.path().join("codex");
    let current = std::env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let binary = [
        parent.join("sphyrna-scripted-codex"),
        parent.join("../sphyrna-scripted-codex"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .expect("scripted Codex binary")
    .canonicalize()
    .unwrap();
    let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
    std::fs::write(&exe, format!("#!/bin/sh\nexport SPHYRNA_CODEX_SCENARIO='{scenario}'\nexport SPHYRNA_CODEX_CONTROL_DIR={}\nexec {} \"$@\"\n", quote(dir.path()), quote(&binary))).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    (dir, CodexProvider::new(exe))
}
async fn run(
    provider: &CodexProvider,
    path: &Path,
    mode: &str,
    interaction: InteractionMode,
    reference: Option<String>,
) -> (Result<(), String>, Vec<ProviderEvent>) {
    let request = StartRequest {
        work_modes: Some(WorkModes {
            runtime_mode: mode.into(),
            interaction_mode: interaction,
        }),
        workspace: path.canonicalize().unwrap(),
        text: "fixture".into(),
        model_selection: ModelSelection {
            provider: "Codex".into(),
            model: "scripted-model".into(),
            effort: Some("low".into()),
        },
        conversation_reference: reference,
        acknowledged_versions: vec![],
        runtime_registry: None,
    };
    let (_control, controls) = mpsc::unbounded_channel();
    let (events, mut receiver) = mpsc::unbounded_channel();
    let result = timeout(
        Duration::from_secs(20),
        provider.run(request, controls, events),
    )
    .await
    .expect("provider deadline");
    let mut recorded = vec![];
    while let Ok(event) = receiver.try_recv() {
        recorded.push(event);
    }
    (result, recorded)
}
fn journal(dir: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(dir.join("peer.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}
#[tokio::test]
async fn modes_are_applied_and_plan_final_replaces_stream_on_first_and_resumed_turns() {
    for mode in ["read-only", "workspace-write", "full-access"] {
        let (dir, provider) = setup("modes-ok");
        let (result, events) = run(&provider, dir.path(), mode, InteractionMode::Plan, None).await;
        result.unwrap();
        let reference = events
            .iter()
            .find_map(|e| match e {
                ProviderEvent::ConversationConfirmed { reference } => Some(reference.clone()),
                _ => None,
            })
            .unwrap();
        assert!(events.iter().any(|e| matches!(e, ProviderEvent::ItemDelta {item_kind:ItemKind::Plan,text,..} if text=="Draft plan")));
        assert!(events.iter().any(|e| matches!(e, ProviderEvent::ItemUpdated {completed:true,item_kind:ItemKind::Plan,text,..} if text=="Authoritative plan")));
        let (result, _) = run(
            &provider,
            dir.path(),
            mode,
            InteractionMode::Default,
            Some(reference),
        )
        .await;
        result.unwrap();
        let records = journal(dir.path());
        let turns: Vec<_> = records
            .iter()
            .filter(|e| e["stage"] == "received" && e["value"]["method"] == "turn/start")
            .collect();
        assert_eq!(turns.len(), 2);
        assert_eq!(
            turns[0]["value"]["params"]["collaborationMode"]["mode"],
            "plan"
        );
        assert_eq!(
            turns[1]["value"]["params"]["collaborationMode"]["mode"],
            "default"
        );
        let resumed = records
            .iter()
            .find(|e| e["stage"] == "received" && e["value"]["method"] == "thread/resume")
            .unwrap();
        assert_eq!(
            resumed["value"]["params"]["sandbox"],
            match mode {
                "read-only" => "read-only",
                "full-access" => "danger-full-access",
                _ => "workspace-write",
            }
        );
    }
}
#[tokio::test]
async fn policy_and_plan_conflicts_fail_closed() {
    let (dir, provider) = setup("modes-thread-conflict");
    let (result, _) = run(
        &provider,
        dir.path(),
        "read-only",
        InteractionMode::Plan,
        None,
    )
    .await;
    assert!(result.unwrap_err().contains("did not enforce"));
    assert!(
        !journal(dir.path())
            .iter()
            .any(|e| e["stage"] == "received" && e["value"]["method"] == "turn/start")
    );
    let (dir, provider) = setup("modes-settings-conflict");
    let (result, _) = run(
        &provider,
        dir.path(),
        "workspace-write",
        InteractionMode::Plan,
        None,
    )
    .await;
    assert!(
        result
            .unwrap_err()
            .contains("different effective work mode")
    );
    let (dir, provider) = setup("modes-ok");
    let (result, _) = run(
        &provider,
        dir.path(),
        "unknown",
        InteractionMode::Default,
        None,
    )
    .await;
    assert!(result.unwrap_err().contains("Unsupported Codex work mode"));
}

#[tokio::test]
async fn completion_without_native_mode_acknowledgement_is_not_success() {
    let (dir, provider) = setup("modes-no-settings");
    let (result, _) = run(
        &provider,
        dir.path(),
        "workspace-write",
        InteractionMode::Plan,
        None,
    )
    .await;
    assert!(
        result
            .unwrap_err()
            .contains("did not confirm the selected work mode")
    );
}

#[tokio::test]
async fn resume_requires_matching_mode_or_a_fresh_settings_acknowledgement() {
    for (scenario, expect_success) in [
        ("modes-resume-match", true),
        ("modes-resume-absent", false),
        ("modes-resume-mismatch", false),
        ("modes-resume-stale", false),
        ("modes-resume-effort-conflict", false),
        ("modes-resume-changed", true),
    ] {
        let (dir, provider) = setup(scenario);
        let (initial, events) = run(
            &provider,
            dir.path(),
            "workspace-write",
            InteractionMode::Plan,
            None,
        )
        .await;
        initial.unwrap();
        let reference = events
            .iter()
            .find_map(|event| match event {
                ProviderEvent::ConversationConfirmed { reference } => Some(reference.clone()),
                _ => None,
            })
            .unwrap();
        let (result, _) = run(
            &provider,
            dir.path(),
            "full-access",
            InteractionMode::Default,
            Some(reference),
        )
        .await;
        if expect_success {
            result.unwrap_or_else(|error| panic!("{scenario}: {error}"));
        } else {
            assert!(
                result
                    .unwrap_err()
                    .contains("did not confirm the selected work mode"),
                "{scenario}"
            );
        }
    }
}
