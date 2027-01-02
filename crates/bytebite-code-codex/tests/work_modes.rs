use bytebite_code_codex::{CodexProvider, ExecutableSearch};
use bytebite_code_contracts::{
    CompactionState, InteractionMode, ItemKind, ModelSelection, WorkModes,
};
use bytebite_code_provider::{
    AttachmentStatus, Provider, RuntimeGeneration, RuntimeLaunch, TurnRequest,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::execution::StartRequest;
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, StagedProvider, provider_path, scripted_peer,
};
use std::{path::Path, time::Duration};
use tempfile::TempDir;
use tokio::{sync::mpsc, time::timeout};

fn setup(scenario: &str) -> (TempDir, CodexProvider) {
    let dir = TempDir::new().unwrap();
    let binary = scripted_peer("bytebite-code-scripted-codex");
    let exe = StagedProvider::new(binary)
        .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
        .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", dir.path())
        .record(
            dir.path().join("launches"),
            '\t',
            [
                LaunchField::Argument(1),
                LaunchField::Variable("CODEX_HOME".into()),
            ],
        )
        .stage(dir.path(), "codex");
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
        skills: Vec::new(),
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
            modes: vec![],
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
    for mode in ["read-only", "manual", "auto", "full-access"] {
        let (dir, provider) = setup("modes-ok");
        std::fs::write(
            dir.path().join("title-config.json"),
            serde_json::json!({
                "config":{"mcp_servers":{"external":{"enabled":true}}},
                "layers":[{"config":{"mcp_servers":{"workspace-tools":{}}}}]
            })
            .to_string(),
        )
        .unwrap();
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
            "read-only" | "manual" => "read-only",
            "full-access" => "danger-full-access",
            _ => "workspace-write",
        };
        for turn in turns {
            let params = &turn["value"]["params"];
            assert_eq!(
                params["approvalsReviewer"],
                if mode == "auto" {
                    "auto_review"
                } else {
                    "user"
                }
            );
            assert_eq!(
                params["approvalPolicy"],
                if matches!(mode, "read-only" | "full-access") {
                    "never"
                } else {
                    "on-request"
                }
            );
        }
        for method in ["thread/start", "thread/resume"] {
            let opened = records
                .iter()
                .filter(|e| e["stage"] == "received" && e["value"]["method"] == method)
                .collect::<Vec<_>>();
            assert_eq!(opened.len(), 1, "{mode}: {method}");
            let config = &opened[0]["value"]["params"]["config"];
            for key in [
                "mcp_servers.external.enabled",
                "mcp_servers.workspace-tools.enabled",
                "features.hooks",
                "features.plugins",
            ] {
                assert_eq!(
                    config[key].as_bool(),
                    (mode == "read-only").then_some(false)
                );
            }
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

async fn warm_turns(
    scenario: &str,
    interactions: &[InteractionMode],
) -> (Vec<(Result<Outcome, String>, bool)>, Vec<serde_json::Value>) {
    let (dir, provider) = setup(scenario);
    let (events, mut received) = mpsc::unbounded_channel();
    let (_control, mut controls) = mpsc::unbounded_channel();
    let selection = ModelSelection {
        provider: "Codex".into(),
        model: "scripted-model".into(),
        effort: (scenario != "modes-warm-partial").then(|| "low".into()),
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
    let mut results = Vec::new();
    for (index, interaction_mode) in interactions.iter().copied().enumerate() {
        let result = timeout(
            Duration::from_secs(5),
            runtime.send_turn(
                TurnRequest {
                    skills: Vec::new(),
                    model_selection: selection.clone(),
                    work_modes: Some(WorkModes {
                        runtime_mode: "manual".into(),
                        interaction_mode,
                    }),
                    attachments: vec![],
                    text: format!("Message {}", index + 1),
                    compaction: false,
                },
                &mut controls,
                &events,
            ),
        )
        .await
        .expect("scripted Turn deadline");
        let mut steering_ready = false;
        while let Ok(event) = received.try_recv() {
            steering_ready |= matches!(event, ProviderEvent::SteeringReady);
        }
        results.push((
            result.map(|end| end.expect("terminal Turn").outcome),
            steering_ready,
        ));
    }
    runtime.close().await.unwrap();
    (results, journal(dir.path()))
}

#[tokio::test]
async fn unchanged_settings_need_no_redundant_echo_on_the_live_conversation() {
    let (results, records) =
        warm_turns("modes-warm-unchanged", &[InteractionMode::Default; 2]).await;
    let turns: Vec<_> = records
        .iter()
        .filter(|entry| entry["stage"] == "received" && entry["value"]["method"] == "turn/start")
        .collect();
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0]["pid"], turns[1]["pid"]);
    let settings = |turn: &serde_json::Value| {
        let mut params = turn["value"]["params"].as_object().unwrap().clone();
        params.remove("input");
        params
    };
    assert_eq!(settings(turns[0]), settings(turns[1]));
    assert_eq!(
        records
            .iter()
            .filter(|entry| entry["stage"] == "sent"
                && entry["value"]["method"] == "thread/settings/updated")
            .count(),
        1
    );
    for (result, steering_ready) in results {
        assert!(matches!(result.unwrap(), Outcome::Completed));
        assert!(steering_ready);
    }
}

#[tokio::test]
async fn warm_turn_still_requires_current_complete_settings_for_its_own_thread() {
    use InteractionMode::{Default, Plan};
    for (scenario, modes, expected_error) in [
        (
            "modes-warm-drift",
            &[Default, Default][..],
            "did not confirm",
        ),
        ("modes-warm-partial", &[Default, Default], "did not confirm"),
        (
            "modes-warm-foreign-read",
            &[Default, Default],
            "did not confirm",
        ),
        (
            "modes-warm-foreign-echo",
            &[Default, Plan],
            "did not confirm",
        ),
        (
            "modes-warm-switch-back",
            &[Default, Plan, Default],
            "did not confirm",
        ),
        (
            "modes-warm-conflict",
            &[Default, Default],
            "different effective work mode",
        ),
    ] {
        let (mut results, _) = warm_turns(scenario, modes).await;
        let (unconfirmed, steering_ready) = results.pop().unwrap();
        assert!(
            unconfirmed.unwrap_err().contains(expected_error),
            "{scenario}"
        );
        assert!(!steering_ready, "{scenario}");
        for (earlier, _) in results {
            assert!(matches!(earlier.unwrap(), Outcome::Completed), "{scenario}");
        }
    }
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
    let workspace = provider_path(dir.path());
    default.inspect(workspace.clone(), None).await.unwrap();

    let launches = dir.path().join("launches");
    assert_eq!(
        std::fs::read_to_string(&launches).unwrap(),
        format!("--version\t{inherited}\napp-server\t{inherited}\n")
    );

    let exercise = |installed| async move {
        let (dir, fixed) = setup("modes-ok");
        let workspace = provider_path(dir.path());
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
    let workspace = provider_path(dir.path());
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

    // Creating a symlink needs a privilege on Windows that a test cannot
    // count on, so the substitution is tried where links are ordinary.
    #[cfg(unix)]
    substitute_with_symlink(&workspace, &home, bound.as_ref(), &launches, &before).await;
}

#[cfg(unix)]
async fn substitute_with_symlink(
    workspace: &Path,
    home: &Path,
    bound: &dyn Provider,
    launches: &Path,
    before: &str,
) {
    let replacement = workspace.join("different account");
    std::fs::create_dir(&replacement).unwrap();
    std::os::unix::fs::symlink(replacement, home).unwrap();
    let (result, _) = run(
        bound,
        workspace,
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
    assert_eq!(std::fs::read_to_string(launches).unwrap(), before);
}

#[tokio::test]
async fn sends_native_image_and_document_text_blocks() {
    use bytebite_code_provider::attached_input::PreparedAttachment;
    let (dir, provider) = setup("modes-ok");
    let (result, _) = run_request(
        &provider,
        StartRequest {
            skills: Vec::new(),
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
                runtime_mode: "manual".into(),
                interaction_mode: InteractionMode::Default,
            }),
            workspace: dir.path().canonicalize().unwrap(),
            text: "read these files".into(),
            model_selection: ModelSelection {
                provider: "Codex".into(),
                model: "scripted-model".into(),
                effort: Some("low".into()),
                modes: vec![],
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

/// A compaction Turn on the scripted Codex: its events and how it ended (GEN-73).
async fn compaction(scenario: &str) -> (TempDir, Result<(), String>, Vec<ProviderEvent>) {
    let (dir, provider) = setup(scenario);
    let request = StartRequest {
        skills: Vec::new(),
        attachments: vec![],
        work_modes: None,
        workspace: dir.path().canonicalize().unwrap(),
        text: "/compact".into(),
        model_selection: ModelSelection {
            provider: "Codex".into(),
            model: "scripted-model".into(),
            effort: Some("low".into()),
            modes: vec![],
        },
        conversation_reference: None,
        runtime_registry: None,
    };
    let (_control, controls) = mpsc::unbounded_channel();
    let (events, mut receiver) = mpsc::unbounded_channel();
    let result = timeout(
        Duration::from_secs(20),
        request.run_compaction(&provider, controls, events),
    )
    .await
    .expect("provider deadline");
    let mut recorded = vec![];
    while let Ok(event) = receiver.try_recv() {
        recorded.push(event);
    }
    (dir, result, recorded)
}

#[tokio::test]
async fn compact_starts_codexs_compaction_and_confirms_it_with_the_context_after() {
    let (dir, result, events) = compaction("ordinary").await;
    result.unwrap();
    assert!(
        journal(dir.path())
            .iter()
            .any(|entry| entry["stage"] == "compaction"),
        "Codex was asked to compact"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, ProviderEvent::Compacted { .. }))
    );
    assert!(
        !events.iter().any(|event| matches!(
            event,
            ProviderEvent::ItemUpdated {
                item_kind: ItemKind::Notice,
                ..
            }
        )),
        "the compaction's own notice settles instead of a second one: {events:?}"
    );
    assert!(events.iter().any(|event| matches!(event,
        ProviderEvent::UsageUpdated { context: Some(context), .. } if context.used_tokens == 10)));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed
        }
    )));
}

#[tokio::test]
async fn a_compaction_codex_ends_without_completing_its_item_is_not_confirmed() {
    let (_dir, result, events) = compaction("compact-fail").await;
    result.unwrap();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::Compacted { .. }))
    );
    assert!(events.iter().any(|event| matches!(event,
        ProviderEvent::Terminal { outcome: Outcome::Failed { message, .. } }
            if message == "Codex could not compact the conversation.")));
}

/// The Turn's own compaction shows while it runs, and the Item Codex replays
/// as the Turn ends adds nothing.
#[tokio::test]
async fn a_compaction_inside_a_turn_is_reported_as_it_starts_and_ends() {
    let (dir, provider) = setup("inline-compaction");
    let (result, events) = run(
        &provider,
        dir.path(),
        "workspace-write",
        InteractionMode::Default,
        None,
    )
    .await;
    result.unwrap();
    let reported: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::InlineCompaction { reference, state } => {
                Some((reference.as_str(), *state))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        reported,
        [
            ("auto-compaction", CompactionState::Running),
            ("auto-compaction", CompactionState::Completed),
        ]
    );
    assert!(!events.iter().any(|event| matches!(
        event,
        ProviderEvent::Compacted { .. }
            | ProviderEvent::ItemUpdated {
                item_kind: ItemKind::Notice,
                ..
            }
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed
        }
    )));
}

#[tokio::test]
async fn default_mode_preserves_async_prose_without_claiming_interrupted_items_completed() {
    let (dir, provider) = setup("question-async-prose");
    let (result, events) = run(
        &provider,
        dir.path(),
        "workspace-write",
        InteractionMode::Default,
        None,
    )
    .await;
    result.unwrap();
    let mut messages = vec![];
    for event in &events {
        match event {
            ProviderEvent::ItemDelta {
                reference,
                item_kind: ItemKind::AssistantMessage,
                text,
            } => messages.push((reference.as_str(), text.as_str(), false)),
            ProviderEvent::ItemUpdated {
                reference,
                item_kind: ItemKind::AssistantMessage,
                text,
                completed,
                ..
            } => messages.push((reference.as_str(), text.as_str(), *completed)),
            ProviderEvent::Question { .. } => panic!("ordinary prose opened a question"),
            _ => {}
        }
    }
    // The peer also streams a normal startup message.
    messages.retain(|(id, _, _)| *id != "assistant");
    messages.sort_unstable();
    assert_eq!(
        messages,
        [
            ("empty", "Some prose", true),
            ("finished", "Some prose.", true),
            ("partial", "Some prose", false),
            ("replayed", "Some prose", false),
        ]
    );
}
