#![cfg(unix)]
use sphyrna_codex::{CodexProvider, ExecutableSearch};
use sphyrna_contracts::{InteractionMode, ItemKind, ModelSelection, WorkModes};
use sphyrna_provider::{Provider, protocol::ProviderEvent};
use sphyrna_provider_test_support::execution::StartRequest;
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
    let script = format!(
        r#"#!/bin/sh
export SPHYRNA_CODEX_SCENARIO='{scenario}'
export SPHYRNA_CODEX_CONTROL_DIR={}
printf '%s\t%s\n' "$1" "${{CODEX_HOME-}}" >> "$SPHYRNA_CODEX_CONTROL_DIR/launches"
exec {} "$@"
"#,
        quote(dir.path()),
        quote(&binary)
    );
    std::fs::write(&exe, script).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    (dir, CodexProvider::new(exe))
}
async fn run(
    provider: &dyn Provider,
    path: &Path,
    mode: &str,
    interaction: InteractionMode,
    reference: Option<String>,
) -> (Result<(), String>, Vec<ProviderEvent>) {
    let request = StartRequest {
        attachments: vec![],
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

        runtime_registry: None,
    };
    run_request(provider, request).await
}

async fn run_request(
    provider: &dyn Provider,
    request: StartRequest,
) -> (Result<(), String>, Vec<ProviderEvent>) {
    let (_control, controls) = mpsc::unbounded_channel();
    let (events, mut receiver) = mpsc::unbounded_channel();
    let result = timeout(
        Duration::from_secs(20),
        request.run(provider, controls, events),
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
fn assert_plan_final_replaces_stream(events: &[ProviderEvent], mode: &str) {
    let streamed = events.iter().position(|e| matches!(e, ProviderEvent::ItemDelta {item_kind:ItemKind::Plan,text,..} if text=="Draft plan"));
    let finished = events.iter().position(|e| matches!(e, ProviderEvent::ItemUpdated {completed:true,item_kind:ItemKind::Plan,text,..} if text=="Authoritative plan"));
    match (streamed, finished) {
        (Some(streamed), Some(finished)) => assert!(streamed < finished, "{mode}: {events:?}"),
        _ => panic!("{mode}: streamed and final plan missing: {events:?}"),
    }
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
        assert_plan_final_replaces_stream(&events, mode);
        let (result, resumed_events) = run(
            &provider,
            dir.path(),
            mode,
            InteractionMode::Default,
            Some(reference),
        )
        .await;
        result.unwrap();
        assert_plan_final_replaces_stream(&resumed_events, mode);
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
        let sandbox = match mode {
            "read-only" => "read-only",
            "full-access" => "danger-full-access",
            _ => "workspace-write",
        };
        for method in ["thread/start", "thread/resume"] {
            let opened = records
                .iter()
                .filter(|e| e["stage"] == "received" && e["value"]["method"] == method)
                .collect::<Vec<_>>();
            assert_eq!(opened.len(), 1, "{mode}: {method}");
            assert_eq!(
                opened[0]["value"]["params"]["sandbox"], sandbox,
                "{mode}: {method}"
            );
        }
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

#[tokio::test]
async fn configured_home_reaches_codex_checks_admission_and_turns() {
    let inherited = std::env::var("CODEX_HOME").unwrap_or_default();
    let (dir, default) = setup("modes-ok");
    let workspace = dir.path().canonicalize().unwrap();
    default.inspect(workspace.clone(), None).await.unwrap();

    let launches = dir.path().join("launches");
    assert_eq!(
        std::fs::read_to_string(&launches).unwrap(),
        format!("--version\t{inherited}\napp-server\t{inherited}\n")
    );

    let exercise = |installed| async move {
        let (dir, fixed) = setup("modes-ok");
        let workspace = dir.path().canonicalize().unwrap();
        let home = workspace.join("separate Codex account");
        std::fs::create_dir(&home).unwrap();
        let provider = if installed {
            CodexProvider::installed(ExecutableSearch::new(vec![workspace.clone()], None, vec![]))
        } else {
            fixed
        }
        .with_home(home.clone());
        provider.inspect(workspace.clone(), None).await.unwrap();
        let first = provider.for_turn();
        first
            .clone()
            .prepare_version_owned(workspace.clone(), None)
            .await
            .unwrap();
        let (result, events) = run(
            first.as_ref(),
            &workspace,
            "workspace-write",
            InteractionMode::Default,
            None,
        )
        .await;
        result.unwrap();
        let reference = events
            .into_iter()
            .find_map(|event| match event {
                ProviderEvent::ConversationConfirmed { reference } => Some(reference),
                _ => None,
            })
            .unwrap();
        let (result, _) = run(
            provider.for_turn().as_ref(),
            &workspace,
            "workspace-write",
            InteractionMode::Default,
            Some(reference),
        )
        .await;
        result.unwrap();

        let launches = std::fs::read_to_string(workspace.join("launches")).unwrap();
        let expected: String = [
            "--version",
            "app-server", // passive setup
            "--version",
            "app-server", // prepared admission and first Turn
            "--version",
            "app-server", // version fallback and resumed Turn
        ]
        .into_iter()
        .map(|command| format!("{command}\t{}\n", home.display()))
        .collect();
        assert_eq!(launches, expected);
        assert!(journal(&workspace).iter().any(|event| {
            event["stage"] == "received" && event["value"]["method"] == "thread/resume"
        }));
    };
    tokio::join!(exercise(false), exercise(true));
    assert_eq!(std::env::var("CODEX_HOME").unwrap_or_default(), inherited);
}

#[tokio::test]
async fn configured_home_rejects_removal_and_symlink_substitution() {
    let (dir, provider) = setup("modes-ok");
    let workspace = dir.path().canonicalize().unwrap();
    let home = workspace.join("account");
    std::fs::create_dir(&home).unwrap();
    let provider = provider.with_home(home.clone());
    let bound = provider.for_turn();
    bound
        .clone()
        .prepare_version_owned(workspace.clone(), None)
        .await
        .unwrap();

    let launches = workspace.join("launches");
    let before = std::fs::read_to_string(&launches).unwrap();
    assert_eq!(before, format!("--version\t{}\n", home.display()));
    std::fs::remove_dir(&home).unwrap();
    let error = provider.inspect(workspace.clone(), None).await.unwrap_err();
    assert!(
        error.contains("configured provider directory is missing or has changed"),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&launches).unwrap(), before);

    let replacement = workspace.join("different account");
    std::fs::create_dir(&replacement).unwrap();
    std::os::unix::fs::symlink(replacement, home).unwrap();
    let (result, _) = run(
        bound.as_ref(),
        &workspace,
        "workspace-write",
        InteractionMode::Default,
        None,
    )
    .await;
    let error = result.unwrap_err();
    assert!(
        error.contains("configured provider directory is missing or has changed"),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&launches).unwrap(), before);
}

#[tokio::test]
async fn sends_native_image_and_document_text_blocks() {
    use sphyrna_provider::attached_input::PreparedAttachment;
    let (dir, provider) = setup("modes-ok");
    let (result, _) = run_request(
        &provider,
        StartRequest {
            attachments: vec![
                PreparedAttachment::Image {
                    name: "screenshot.png".into(),
                    path: std::path::PathBuf::from("/tmp/attachments/screenshot.png"),
                    mime_type: "image/png".into(),
                    bytes: vec![1, 2, 3],
                },
                PreparedAttachment::File {
                    name: "document.pdf".into(),
                    path: std::path::PathBuf::from("/tmp/attachments/document.pdf"),
                    mime_type: "application/pdf".into(),
                },
            ],
            work_modes: Some(WorkModes {
                runtime_mode: "workspace-write".into(),
                interaction_mode: InteractionMode::Default,
            }),
            workspace: dir.path().canonicalize().unwrap(),
            text: "read these files".into(),
            model_selection: ModelSelection {
                provider: "Codex".into(),
                model: "scripted-model".into(),
                effort: Some("low".into()),
            },
            conversation_reference: None,

            runtime_registry: None,
        },
    )
    .await;
    result.unwrap();
    let records = journal(dir.path());
    let frame = records
        .iter()
        .find(|e| e["stage"] == "received" && e["value"]["method"] == "turn/start")
        .unwrap();
    assert_eq!(
        frame["value"]["params"]["input"],
        serde_json::json!([
            {"type":"text","text":"read these files","text_elements":[]},
            {"type":"text","text":"[Attached image \"screenshot.png\" is saved at: /tmp/attachments/screenshot.png]","text_elements":[]},
            {"type":"image","url":"data:image/png;base64,AQID"},
            {"type":"text","text":"[Attached file \"document.pdf\" is saved at: /tmp/attachments/document.pdf]","text_elements":[]},
        ])
    );
}
