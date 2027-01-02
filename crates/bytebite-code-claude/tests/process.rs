use bytebite_code_claude::{ClaudeProvider, ExecutableSearch};
use bytebite_code_contracts::{
    CompactionState, InteractionMode, ItemKind, ModelMode, ModelSelection, ToolActionKind,
    WorkModes, WorkStatus,
};
use bytebite_code_provider::{
    AttachmentStatus, ProviderRuntime, RuntimeGeneration, RuntimeLaunch, TurnRequest,
    execution::{FollowupSettings, run_single_turn},
};
use bytebite_code_provider::{
    Provider, ProviderControl, ResponsePermit,
    attached_input::PreparedAttachment,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::{
    liveness::process_exists,
    staged_provider::{LaunchField, Rule, StagedProvider, provider_path, scripted_peer},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::mpsc, time::timeout};

struct Fixture {
    root: PathBuf,
    /// How the scripted Claude is staged, for a test to stage it again changed.
    staging: StagedProvider,
    executable: PathBuf,
    provider: Arc<ClaudeProvider>,
}
impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "bytebite-code-claude-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(root.join("workspace")).unwrap();
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_CLAUDE").map_or_else(
            || scripted_peer("bytebite-code-scripted-claude"),
            PathBuf::from,
        );
        let staging = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_CLAUDE_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_CLAUDE_CONTROL_DIR", &root)
            .record(
                root.join("launches"),
                '\t',
                [
                    LaunchField::Phase(vec![
                        "--safe-mode".into(),
                        "--session-id".into(),
                        "--resume".into(),
                    ]),
                    LaunchField::Variable("CLAUDE_CONFIG_DIR".into()),
                    LaunchField::Variable("HOME".into()),
                ],
            );
        let executable = staging.stage(&root, "claude");
        Self {
            root,
            staging,
            provider: Arc::new(ClaudeProvider::new(executable.clone())),
            executable,
        }
    }
    fn start(
        &self,
    ) -> (
        mpsc::UnboundedSender<ProviderControl>,
        mpsc::UnboundedReceiver<ProviderEvent>,
        tokio::task::JoinHandle<Result<(), String>>,
    ) {
        self.start_with_modes(None)
    }
    fn start_with_modes(
        &self,
        work_modes: Option<WorkModes>,
    ) -> (
        mpsc::UnboundedSender<ProviderControl>,
        mpsc::UnboundedReceiver<ProviderEvent>,
        tokio::task::JoinHandle<Result<(), String>>,
    ) {
        self.start_turn(self.provider.clone(), work_modes, None, vec![])
    }

    /// A compaction Turn of `/compact` on a confirmed conversation (GEN-73).
    fn start_compaction(
        &self,
    ) -> (
        mpsc::UnboundedSender<ProviderControl>,
        mpsc::UnboundedReceiver<ProviderEvent>,
        tokio::task::JoinHandle<Result<(), String>>,
    ) {
        let (ct, cr) = mpsc::unbounded_channel();
        let (et, er) = mpsc::unbounded_channel();
        let model_selection = ModelSelection {
            provider: "claude".into(),
            model: "scripted-model".into(),
            effort: Some("medium".into()),
            modes: vec![],
        };
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "claude".into(),
            generation: RuntimeGeneration::next(),
            model_selection: model_selection.clone(),
            work_modes: None,
            workspace: self.root.join("workspace"),
            conversation_reference: None,
            runtime_registry: None,
            agent_endpoint: None,
        };
        let request = TurnRequest {
            skills: Vec::new(),
            model_selection,
            work_modes: None,
            attachments: vec![],
            text: "/compact".into(),
            compaction: true,
        };
        let provider = self.provider.clone();
        (
            ct,
            er,
            tokio::spawn(async move {
                run_single_turn(provider.as_ref(), launch, request, cr, et)
                    .await
                    .1
            }),
        )
    }

    fn start_turn(
        &self,
        provider: Arc<dyn Provider>,
        work_modes: Option<WorkModes>,
        conversation_reference: Option<String>,
        attachments: Vec<PreparedAttachment>,
    ) -> (
        mpsc::UnboundedSender<ProviderControl>,
        mpsc::UnboundedReceiver<ProviderEvent>,
        tokio::task::JoinHandle<Result<(), String>>,
    ) {
        let (ct, cr) = mpsc::unbounded_channel();
        let (et, er) = mpsc::unbounded_channel();
        let model_selection = ModelSelection {
            provider: "claude".into(),
            model: "scripted-model".into(),
            effort: Some("medium".into()),
            modes: vec![],
        };
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "claude".into(),
            generation: RuntimeGeneration::next(),
            model_selection: model_selection.clone(),
            work_modes: work_modes.clone(),
            workspace: self.root.join("workspace"),
            conversation_reference,
            runtime_registry: None,
            agent_endpoint: None,
        };
        let request = TurnRequest {
            skills: Vec::new(),
            model_selection,
            work_modes,
            attachments,
            text: "Hello".into(),
            compaction: false,
        };
        (
            ct,
            er,
            tokio::spawn(async move {
                run_single_turn(provider.as_ref(), launch, request, cr, et)
                    .await
                    .1
            }),
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
async fn next(events: &mut mpsc::UnboundedReceiver<ProviderEvent>) -> ProviderEvent {
    timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .expect("provider stopped before event")
}
#[tokio::test]
async fn fragmented_text_stream_and_completed_share_identity() {
    let f = Fixture::new("fragmented-output");
    let (_controls, mut events, task) = f.start();
    let mut deltas = String::new();
    let mut id = None;
    let mut completed = Vec::new();
    loop {
        match next(&mut events).await {
            ProviderEvent::ItemDelta {
                reference, text, ..
            } => {
                if let Some(existing) = &id {
                    assert_eq!(existing, &reference)
                } else {
                    id = Some(reference)
                }
                deltas.push_str(&text)
            }
            ProviderEvent::ItemUpdated {
                reference,
                text,
                item_kind: bytebite_code_contracts::ItemKind::AssistantMessage,
                completed: done,
                ..
            } => {
                assert_eq!(Some(&reference), id.as_ref());
                completed.push((text, done))
            }
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            } => break,
            _ => {}
        }
    }
    assert_eq!(deltas, "Hello, world.");
    assert_eq!(completed, [("Hello, world.".to_string(), true)]);
    task.await.unwrap().unwrap();
}
#[tokio::test]
async fn approval_allow_uses_original_input_once() {
    let f = Fixture::new("approval");
    let (controls, mut events, task) = f.start();
    loop {
        match next(&mut events).await {
            ProviderEvent::Approval {
                reference,
                subject,
                scope,
                is_command,
                ..
            } => {
                assert!(
                    Path::new(&subject).ends_with("workspace/approved.txt"),
                    "{subject}"
                );
                assert!(scope.is_empty(), "{scope}");
                assert!(!is_command);
                controls
                    .send(ProviderControl::Answer {
                        reference,
                        option_id: "allow".into(),
                        permit: ResponsePermit::default(),
                    })
                    .unwrap();
            }
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    assert_eq!(
        std::fs::read_to_string(f.root.join("workspace/approved.txt")).unwrap(),
        "approved\n"
    );
}
#[tokio::test]
async fn initialization_mismatches_do_not_publish_output_or_reference() {
    for scenario in ["cwd-mismatch", "model-mismatch", "session-mismatch"] {
        let f = Fixture::new(scenario);
        let (_controls, mut events, task) = f.start();
        let error = timeout(Duration::from_secs(10), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert!(error.contains("mismatch"), "{scenario}: {error}");
        while let Ok(event) = events.try_recv() {
            assert!(
                !matches!(
                    event,
                    ProviderEvent::ConversationConfirmed { .. }
                        | ProviderEvent::ItemDelta { .. }
                        | ProviderEvent::ItemUpdated { .. }
                ),
                "{scenario}: {event:?}"
            );
        }
        assert!(f.root.join("user-received").exists());
    }
}
#[tokio::test]
async fn stop_without_terminal_settles_after_deadline() {
    let f = Fixture::new("interrupt-no-terminal");
    let (controls, mut events, task) = f.start();
    loop {
        if matches!(next(&mut events).await, ProviderEvent::ItemDelta { .. }) {
            break;
        }
    }
    controls.send(ProviderControl::Interrupt).unwrap();
    loop {
        if let ProviderEvent::Terminal { outcome } = next(&mut events).await {
            assert!(matches!(outcome, Outcome::Interrupted));
            break;
        }
    }
    task.await.unwrap().unwrap();
}
/// Quit after a Stop Claude never answers ends the Turn at once: Stop's 3 s
/// deadline does not hold up shutdown, and the process, still working, is
/// asked to end at once (GEN-298, sixth outside review).
#[tokio::test]
async fn quit_after_stop_does_not_wait_for_the_stop_deadline() {
    let f = Fixture::new("interrupt-no-terminal");
    let (controls, mut events, task) = f.start();
    loop {
        if matches!(next(&mut events).await, ProviderEvent::ItemDelta { .. }) {
            break;
        }
    }
    controls.send(ProviderControl::Interrupt).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let quit = std::time::Instant::now();
    controls.send(ProviderControl::Shutdown).unwrap();
    timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        quit.elapsed() < Duration::from_secs(2),
        "shutdown waited {:?}",
        quit.elapsed()
    );
    while let Ok(event) = events.try_recv() {
        assert!(
            !matches!(event, ProviderEvent::Terminal { .. }),
            "the Turn was left to shutdown: {event:?}"
        );
    }
}
#[tokio::test]
async fn setup_uses_the_refreshed_claude_catalog_without_a_prompt() {
    let f = Fixture::new("refresh-catalog");
    let cache = f.root.join("cache/model-catalog");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("test-org-key-cc.json"), r#"{"staleAt":1}"#).unwrap();
    std::fs::write(
        cache.join("test-org-key-ccd.json"),
        r#"{"staleAt":4102444800000}"#,
    )
    .unwrap();
    let provider = ClaudeProvider::new(f.executable.clone()).with_home(f.root.clone());
    let available = provider
        .inspect(f.root.join("workspace"), None)
        .await
        .unwrap();
    assert_eq!(available.models[0].id, "new-release");
}

#[tokio::test]
async fn setup_is_passive_and_reports_catalog() {
    let f = Fixture::new("text");
    let available = f
        .provider
        .inspect(f.root.join("workspace"), None)
        .await
        .unwrap();
    assert_eq!(
        available.compatibility,
        bytebite_code_contracts::ProviderCompatibility::Supported
    );
    assert_eq!(available.models[0].id, "scripted-model");
    assert_eq!(available.models[0].default_effort, "medium");
    assert!(!f.root.join("user-received").exists());
}
#[tokio::test]
async fn malformed_and_oversized_frames_fail() {
    for scenario in ["malformed-output", "oversized-output"] {
        let f = Fixture::new(scenario);
        let (_controls, _events, task) = f.start();
        let error = timeout(Duration::from_secs(10), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert!(error.contains("protocol"), "{scenario}: {error}");
    }
}
#[tokio::test]
async fn rejected_tool_completes_as_failed() {
    let f = Fixture::new("tool-error");
    let (_controls, mut events, task) = f.start();
    let mut failed = false;
    loop {
        match next(&mut events).await {
            ProviderEvent::ItemUpdated {
                completed: true,
                work: Some(work),
                ..
            } => {
                if matches!(work.status, WorkStatus::Failed) {
                    failed = true;
                }
            }
            ProviderEvent::Approval { .. } => panic!("rejected tool must not request approval"),
            ProviderEvent::Terminal { .. } => break,
            _ => {}
        }
    }
    assert!(failed);
    task.await.unwrap().unwrap();
}
#[tokio::test]
async fn withdrawn_request_rejects_late_answer() {
    let f = Fixture::new("approval-cancel");
    let (controls, mut events, task) = f.start();
    let reference = loop {
        if let ProviderEvent::Approval { reference, .. } = next(&mut events).await {
            break reference;
        }
    };
    std::fs::write(f.root.join("withdraw"), "").unwrap();
    loop {
        if let ProviderEvent::RequestCancelled { reference: r } = next(&mut events).await {
            assert_eq!(r, reference);
            break;
        }
    }
    controls
        .send(ProviderControl::Answer {
            reference,
            option_id: "allow".into(),
            permit: ResponsePermit::default(),
        })
        .unwrap();
    std::fs::write(f.root.join("complete"), "").unwrap();
    loop {
        if matches!(next(&mut events).await, ProviderEvent::Terminal { .. }) {
            break;
        }
    }
    task.await.unwrap().unwrap();
    assert!(!f.root.join("late-answer-received").exists());
    assert!(!f.root.join("workspace/approved.txt").exists());
}
#[tokio::test]
async fn denial_does_not_apply_tool_input() {
    let f = Fixture::new("approval");
    let (controls, mut events, task) = f.start();
    let mut approval_item = None;
    let mut result = None;
    loop {
        match next(&mut events).await {
            ProviderEvent::Approval {
                reference,
                item_reference,
                ..
            } => {
                approval_item = Some(item_reference);
                controls
                    .send(ProviderControl::Answer {
                        reference,
                        option_id: "deny".into(),
                        permit: ResponsePermit::default(),
                    })
                    .unwrap();
            }
            ProviderEvent::ItemUpdated {
                reference,
                completed: true,
                work: Some(work),
                ..
            } => result = Some((reference, work.status)),
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    assert_eq!(
        result,
        Some((
            approval_item.expect("approval for the tool"),
            WorkStatus::Declined
        ))
    );
    assert!(!f.root.join("workspace/approved.txt").exists());
}
#[tokio::test]
async fn exit_without_result_fails() {
    let f = Fixture::new("missing-terminal");
    let (_controls, _events, task) = f.start();
    let error = timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert!(error.contains("without a result"), "{error}");
}
// The holder is a job-controlled background `sleep` the shell script starts
// in its own process group; the Windows provider is no script, and every
// process it starts stays in its Job Object.
#[cfg(unix)]
#[tokio::test]
async fn exit_while_a_descendant_holds_output_fails_within_the_watchdog() {
    // During the Turn, a background child in its own process group (so launchd
    // does not end it with the job) inherits Claude's output and keeps it open
    // after the scripted Claude exits without a result (GEN-157).
    let f = Fixture::new("missing-terminal");
    let executable = f.root.join("claude");
    let script = std::fs::read_to_string(&executable).unwrap();
    let holder = f.root.join("holder-pid");
    let script = script.replacen(
        "exec ",
        &format!(
            "if [ \"$phase\" = --session-id ]; then set -m; /bin/sleep 120 & echo $! > '{}'; set +m; fi\nexec ",
            holder.display()
        ),
        1,
    );
    std::fs::write(&executable, script).unwrap();
    let (_controls, _events, task) = f.start();
    let error = timeout(Duration::from_secs(10), task)
        .await
        .expect("the Turn ends while the descendant still holds output")
        .unwrap()
        .unwrap_err();
    assert!(error.contains("without a result"), "{error}");
    let pid = std::fs::read_to_string(holder).unwrap();
    assert!(!process_exists(pid.trim().parse().unwrap()));
}
#[tokio::test]
async fn unsupported_effort_is_rejected_before_user_message() {
    let f = Fixture::new("text");
    let (_ct, cr) = mpsc::unbounded_channel();
    let (et, _er) = mpsc::unbounded_channel();
    let model_selection = ModelSelection {
        provider: "claude".into(),
        model: "scripted-model".into(),
        effort: Some("unavailable".into()),
        modes: vec![],
    };
    let launch = RuntimeLaunch {
        fork: None,
        reviewed_transcript: None,
        provider_instance: "claude".into(),
        generation: RuntimeGeneration::next(),
        model_selection: model_selection.clone(),
        work_modes: None,
        workspace: f.root.join("workspace"),
        conversation_reference: None,
        runtime_registry: None,
        agent_endpoint: None,
    };
    let request = TurnRequest {
        skills: Vec::new(),
        model_selection,
        work_modes: None,
        attachments: vec![],
        text: "Hello".into(),
        compaction: false,
    };
    let error = run_single_turn(f.provider.as_ref(), launch, request, cr, et)
        .await
        .1
        .unwrap_err();
    assert!(error.contains("effort is unavailable"));
    assert!(!f.root.join("user-received").exists());
}
#[tokio::test]
async fn signed_out_setup_explains_the_cause() {
    let f = Fixture::new("bad-auth");
    let error = f
        .provider
        .inspect(f.root.join("workspace"), None)
        .await
        .unwrap_err();
    assert!(error.contains("not signed in"), "{error}");
    assert!(!f.root.join("user-received").exists());
}
/// A status that does not say `loggedIn` is not taken for a sign-out, which
/// would send the user to sign in again for nothing (GEN-298, sixth outside
/// review).
#[tokio::test]
async fn an_unknown_sign_in_status_is_not_a_sign_out() {
    let f = Fixture::new("auth-unknown");
    let error = f
        .provider
        .inspect(f.root.join("workspace"), None)
        .await
        .unwrap_err();
    assert_eq!(error, "Claude authentication status is invalid");
}
#[tokio::test]
async fn stop_cleans_up_descendant() {
    let f = Fixture::new("descendant");
    let (controls, mut events, task) = f.start();
    loop {
        if matches!(next(&mut events).await, ProviderEvent::ItemDelta { .. }) {
            break;
        }
    }
    let pid = std::fs::read_to_string(f.root.join("descendant-pid")).unwrap();
    controls.send(ProviderControl::Interrupt).unwrap();
    std::fs::write(f.root.join("terminal"), "").unwrap();
    loop {
        if matches!(
            next(&mut events).await,
            ProviderEvent::Terminal {
                outcome: Outcome::Interrupted
            }
        ) {
            break;
        }
    }
    task.await.unwrap().unwrap();
    assert!(!process_exists(pid.trim().parse().unwrap()));
}
#[tokio::test]
async fn stop_revokes_pending_approval() {
    let f = Fixture::new("approval");
    let (controls, mut events, task) = f.start();
    let reference = loop {
        if let ProviderEvent::Approval { reference, .. } = next(&mut events).await {
            break reference;
        }
    };
    controls.send(ProviderControl::Interrupt).unwrap();
    controls
        .send(ProviderControl::Answer {
            reference,
            option_id: "allow".into(),
            permit: ResponsePermit::default(),
        })
        .unwrap();
    loop {
        if matches!(
            next(&mut events).await,
            ProviderEvent::Terminal {
                outcome: Outcome::Interrupted
            }
        ) {
            break;
        }
    }
    task.await.unwrap().unwrap();
    assert!(!f.root.join("workspace/approved.txt").exists());
}
#[tokio::test]
async fn newer_version_starts_without_confirmation() {
    let f = Fixture::new("text");
    f.staging
        .clone()
        .rule(
            Rule::launch(&["--version"])
                .stdout("2.1.999 (Claude Code)")
                .exit(0),
        )
        .stage(&f.root, "claude");
    let model_selection = ModelSelection {
        provider: "claude".into(),
        model: "scripted-model".into(),
        effort: Some("medium".into()),
        modes: vec![],
    };
    let launch = RuntimeLaunch {
        fork: None,
        reviewed_transcript: None,
        provider_instance: "claude".into(),
        generation: RuntimeGeneration::next(),
        model_selection: model_selection.clone(),
        work_modes: None,
        workspace: f.root.join("workspace"),
        conversation_reference: None,
        runtime_registry: None,
        agent_endpoint: None,
    };
    let request = TurnRequest {
        skills: Vec::new(),
        model_selection,
        work_modes: None,
        attachments: vec![],
        text: "Hello".into(),
        compaction: false,
    };
    let (_ct, cr) = mpsc::unbounded_channel();
    let (et, mut er) = mpsc::unbounded_channel();
    run_single_turn(f.provider.as_ref(), launch, request, cr, et)
        .await
        .1
        .unwrap();
    assert!(std::iter::from_fn(|| er.try_recv().ok()).any(|e| matches!(
        e,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed
        }
    )));
}
/// A child's own event as the parent's events are matched; any other event as it came.
fn unwrap_child(event: ProviderEvent) -> ProviderEvent {
    match event {
        ProviderEvent::Child { event, .. } => *event,
        event => event,
    }
}
#[tokio::test]
async fn interleaved_subagent_streams_keep_message_identity() {
    use std::collections::HashMap;
    let f = Fixture::new("interleaved-streams");
    let (_controls, mut events, task) = f.start();
    let mut deltas: HashMap<String, String> = HashMap::new();
    let mut completed = HashMap::new();
    loop {
        // A child's own stream arrives as its activity (GEN-68), with its own identity.
        match unwrap_child(next(&mut events).await) {
            ProviderEvent::ItemDelta {
                reference, text, ..
            } => deltas.entry(reference).or_default().push_str(&text),
            ProviderEvent::ItemUpdated {
                reference,
                text,
                completed: true,
                ..
            } => {
                completed.insert(reference, text);
            }
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    assert_eq!(deltas.len(), 2);
    assert_eq!(deltas, completed);
    assert_eq!(
        deltas
            .get("22222222-2222-4222-8222-222222222222:0")
            .map(String::as_str),
        Some("Hello, world.")
    );
    assert_eq!(
        deltas
            .get("66666666-6666-4666-8666-666666666666:0")
            .map(String::as_str),
        Some("Child")
    );
}
#[tokio::test]
async fn stream_delta_before_message_is_rejected() {
    let f = Fixture::new("invalid-stream-order");
    let (_controls, _events, task) = f.start();
    let error = timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert!(error.contains("delta arrived before message"), "{error}");
}
#[tokio::test]
async fn permission_before_assistant_preserves_tool_result() {
    let f = Fixture::new("early-permission");
    let (controls, mut events, task) = f.start();
    let mut result = None;
    loop {
        match next(&mut events).await {
            ProviderEvent::Approval { reference, .. } => controls
                .send(ProviderControl::Answer {
                    reference,
                    option_id: "allow".into(),
                    permit: ResponsePermit::default(),
                })
                .unwrap(),
            ProviderEvent::ItemUpdated {
                reference,
                completed: true,
                work: Some(work),
                ..
            } => result = Some((reference, work.title, work.output)),
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    assert_eq!(
        result,
        Some(("tool-1".into(), "Write".into(), "Written".into()))
    );
}
#[tokio::test]
async fn write_titles_require_a_successful_structured_creation_result() {
    for (reported, choice, expected) in [
        (Some("create"), "allow", ToolActionKind::Create),
        (Some("update"), "allow", ToolActionKind::Edit),
        (None, "allow", ToolActionKind::Edit),
        (Some("create"), "deny", ToolActionKind::Edit),
    ] {
        let f = Fixture::new("approval");
        if let Some(kind) = reported {
            std::fs::write(f.root.join("write-result-type"), kind).unwrap();
        }
        let (controls, mut events, task) = f.start();
        let mut actions = Vec::new();
        loop {
            match next(&mut events).await {
                ProviderEvent::Approval { reference, .. } => controls
                    .send(ProviderControl::Answer {
                        reference,
                        option_id: choice.into(),
                        permit: ResponsePermit::default(),
                    })
                    .unwrap(),
                ProviderEvent::ItemUpdated {
                    completed,
                    work: Some(work),
                    ..
                } => {
                    if let Some(action) = work.action {
                        actions.push((completed, action.kind, action.target));
                    }
                }
                ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                } => break,
                _ => {}
            }
        }
        task.await.unwrap().unwrap();
        assert_eq!(
            actions,
            [
                (false, ToolActionKind::Edit, "approved.txt".into()),
                (true, expected, "approved.txt".into()),
            ]
        );
    }
}

#[tokio::test]
async fn orphan_tool_result_is_preserved() {
    let f = Fixture::new("orphan-tool-result");
    let (_controls, mut events, task) = f.start();
    let mut result = None;
    loop {
        match next(&mut events).await {
            ProviderEvent::ItemUpdated {
                reference,
                completed: true,
                work: Some(work),
                ..
            } => result = Some((reference, work.title, work.output)),
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    assert_eq!(
        result,
        Some((
            "orphan-tool".into(),
            "Tool result".into(),
            "orphan output".into()
        ))
    );
}
#[tokio::test]
async fn completed_per_block_snapshots_keep_stream_identity() {
    use std::collections::HashMap;
    for (scenario, thinking) in [("blocks-empty", ""), ("blocks-thinking", "Reason")] {
        let f = Fixture::new(scenario);
        let (_controls, mut events, task) = f.start();
        let mut deltas = HashMap::<String, String>::new();
        let mut completed = HashMap::<String, (bytebite_code_contracts::ItemKind, String)>::new();
        loop {
            match next(&mut events).await {
                ProviderEvent::ItemDelta {
                    reference, text, ..
                } => deltas.entry(reference).or_default().push_str(&text),
                ProviderEvent::ItemUpdated {
                    reference,
                    item_kind,
                    text,
                    completed: true,
                    ..
                } => {
                    completed.insert(reference, (item_kind, text));
                }
                ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                } => break,
                _ => {}
            }
        }
        task.await.unwrap().unwrap();
        assert_eq!(completed.len(), if thinking.is_empty() { 2 } else { 3 });
        for (reference, (_, text)) in &completed {
            assert_eq!(deltas.get(reference), Some(text));
        }
        assert_eq!(
            completed
                .get("22222222-2222-4222-8222-222222222222:1")
                .map(|v| v.1.as_str()),
            Some("First")
        );
        assert_eq!(
            completed
                .get("22222222-2222-4222-8222-222222222222:2")
                .map(|v| v.1.as_str()),
            Some("Second")
        );
    }
}
#[tokio::test]
async fn question_answers_map_choices_and_free_text() {
    for (format, choice_count, other, expected_sections) in [
        ("Brief", 2, "", vec!["Header", "Findings"]),
        (
            "Custom",
            1,
            "My own section",
            vec!["Header", "My own section"],
        ),
        ("Brief", 0, "My own section", vec!["My own section"]),
    ] {
        let f = Fixture::new("question");
        let (controls, mut events, task) = f.start();
        let mut result = None;
        loop {
            match next(&mut events).await {
                ProviderEvent::Question {
                    reference,
                    questions,
                    ..
                } => {
                    assert_eq!(questions.len(), 2);
                    let first = format == "Brief";
                    let answers = vec![
                        bytebite_code_contracts::QuestionAnswer {
                            question_id: questions[0].id.clone(),
                            option_ids: if first {
                                vec![questions[0].options[0].id.clone()]
                            } else {
                                vec![]
                            },
                            text: if first { String::new() } else { format.into() },
                        },
                        bytebite_code_contracts::QuestionAnswer {
                            question_id: questions[1].id.clone(),
                            option_ids: questions[1]
                                .options
                                .iter()
                                .take(choice_count)
                                .map(|o| o.id.clone())
                                .collect(),
                            text: other.into(),
                        },
                    ];
                    controls
                        .send(ProviderControl::AnswerQuestion {
                            reference,
                            answers,
                            permit: ResponsePermit::default(),
                        })
                        .unwrap();
                }
                ProviderEvent::ItemUpdated {
                    completed: true,
                    work: Some(work),
                    ..
                } => result = Some(work.output),
                ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                } => break,
                _ => {}
            }
        }
        task.await.unwrap().unwrap();
        let actual: serde_json::Value = serde_json::from_str(&result.unwrap()).unwrap();
        assert_eq!(
            actual,
            serde_json::json!({
                "Choose a format": format,
                "Which sections?": expected_sections
            })
        );
    }
}

#[tokio::test]
async fn snapshot_only_child_blocks_keep_distinct_identity() {
    use std::collections::HashMap;
    let f = Fixture::new("snapshot-only-child");
    let (_controls, mut events, task) = f.start();
    let mut items = HashMap::new();
    loop {
        match unwrap_child(next(&mut events).await) {
            ProviderEvent::ItemUpdated {
                reference,
                item_kind,
                text,
                completed: true,
                ..
            } => {
                items.insert(reference, (item_kind, text));
            }
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    // Only a subagent wrote text, so the result's text is the root reply.
    let root = items
        .iter()
        .filter(|(reference, _)| reference.starts_with("claude-result:"))
        .map(|(_, (_, text))| text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(root, ["FirstSecond"]);
    items.retain(|reference, _| !reference.starts_with("claude-result:"));
    assert_eq!(items.len(), 3);
    assert!(items.values().any(|(kind, text)| *kind
        == bytebite_code_contracts::ItemKind::Reasoning
        && text == "Reason"));
    assert!(items.values().any(|(kind, text)| *kind
        == bytebite_code_contracts::ItemKind::AssistantMessage
        && text == "First"));
    assert!(items.values().any(|(kind, text)| *kind
        == bytebite_code_contracts::ItemKind::AssistantMessage
        && text == "Second"));
}

/// Gemini round 2, 2.4: a child's refused plan transition reaches the child that proposed it,
/// at once, never the sibling whose frame happens to come next.
#[tokio::test]
async fn a_childs_plan_proposal_stays_with_that_child() {
    let f = Fixture::new("child-plan");
    let (_controls, mut events, task) = f.start();
    let mut plans = vec![];
    loop {
        match next(&mut events).await {
            ProviderEvent::Child { child, event } => {
                if let ProviderEvent::ItemUpdated {
                    item_kind: bytebite_code_contracts::ItemKind::Plan,
                    text,
                    ..
                } = *event
                {
                    plans.push((child, text));
                }
            }
            ProviderEvent::Terminal { .. } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    assert_eq!(plans, [("agent-a".to_string(), "Child plan".to_string())]);
}

/// Gemini round 1 #8: a child's malformed frame loses that frame, never its parent's Turn.
#[tokio::test]
async fn a_childs_malformed_frame_never_fails_its_parent_turn() {
    let f = Fixture::new("child-malformed");
    let (_controls, mut events, task) = f.start();
    let mut child_texts = vec![];
    let outcome = loop {
        match next(&mut events).await {
            ProviderEvent::Child { event, .. } => {
                if let ProviderEvent::ItemUpdated { text, .. } = *event {
                    child_texts.push(text);
                }
            }
            ProviderEvent::Terminal { outcome } => break outcome,
            _ => {}
        }
    };
    task.await.unwrap().unwrap();
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
    assert_eq!(child_texts, ["A reports."]);
}

#[tokio::test]
async fn chosen_modes_are_verified_per_turn() {
    for (runtime, interaction, expected) in [
        ("manual", InteractionMode::Default, "default"),
        ("read-only", InteractionMode::Default, "dontAsk"),
        ("read-only", InteractionMode::Plan, "dontAsk"),
        ("auto", InteractionMode::Default, "auto"),
        ("full-access", InteractionMode::Default, "bypassPermissions"),
        ("full-access", InteractionMode::Plan, "plan"),
    ] {
        let f = Fixture::new("text");
        let (_controls, mut events, task) = f.start_with_modes(Some(WorkModes {
            runtime_mode: runtime.into(),
            interaction_mode: interaction,
        }));
        while !matches!(next(&mut events).await, ProviderEvent::Terminal { .. }) {}
        task.await.unwrap().unwrap();
        assert_eq!(
            std::fs::read_to_string(f.root.join("effective-mode")).unwrap(),
            expected
        );
        let denied = std::fs::read_to_string(f.root.join("disallowed-tools")).unwrap();
        assert_eq!(
            denied,
            if expected == "dontAsk" {
                "EnterPlanMode,ExitPlanMode,Write,Edit,NotebookEdit,Bash,PowerShell,Agent"
            } else if expected == "plan" {
                "EnterPlanMode"
            } else {
                "EnterPlanMode,ExitPlanMode"
            }
        );
    }
}

#[tokio::test]
async fn plan_transition_is_denied_and_plan_is_preserved() {
    for scenario in ["enter-plan", "exit-plan"] {
        let f = Fixture::new(scenario);
        let interaction = if scenario == "exit-plan" {
            InteractionMode::Plan
        } else {
            InteractionMode::Default
        };
        let (_controls, mut events, task) = f.start_with_modes(Some(WorkModes {
            runtime_mode: "manual".into(),
            interaction_mode: interaction,
        }));
        let mut plan = None;
        loop {
            match next(&mut events).await {
                ProviderEvent::ItemUpdated {
                    item_kind: bytebite_code_contracts::ItemKind::Plan,
                    text,
                    ..
                } => plan = Some(text),
                ProviderEvent::Approval { .. } => {
                    panic!("mode transition must not be exposed as an ordinary approval")
                }
                ProviderEvent::Terminal { .. } => break,
                _ => {}
            }
        }
        task.await.unwrap().unwrap();
        let answer: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(f.root.join("mode-answer")).unwrap())
                .unwrap();
        assert_eq!(answer["behavior"], "deny");
        assert!(answer["message"].as_str().unwrap().contains("next turn"));
        if scenario == "exit-plan" {
            assert_eq!(plan.as_deref(), Some("# Plan\n1. Inspect files"));
        } else {
            assert!(plan.is_none());
        }
    }
}

#[tokio::test]
async fn later_permission_mode_mismatch_fails_the_turn() {
    let f = Fixture::new("status-mismatch");
    let (_controls, _events, task) = f.start();
    let error = timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert!(error.contains("permission mode mismatch"), "{error}");
}

#[tokio::test]
async fn rejected_full_access_never_sends_user_message() {
    let f = Fixture::new("mode-mismatch");
    let (_controls, _events, task) = f.start_with_modes(Some(WorkModes {
        runtime_mode: "full-access".into(),
        interaction_mode: InteractionMode::Default,
    }));
    let error = timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert!(error.contains("permission mode mismatch"), "{error}");
    assert!(!f.root.join("user-received").exists());
}

#[tokio::test]
async fn configured_home_reaches_claude_checks_admission_and_turns() {
    let inherited = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let os_home = std::env::var("HOME").unwrap_or_default();
    let default = Fixture::new("text");
    default
        .provider
        .inspect(default.root.join("workspace"), None)
        .await
        .unwrap();
    let expected: String = ["--version", "auth", "--safe-mode"]
        .into_iter()
        .map(|command| format!("{command}\t{inherited}\t{os_home}\n"))
        .collect();
    assert_eq!(
        std::fs::read_to_string(default.root.join("launches")).unwrap(),
        expected
    );

    let expected_os_home = os_home.as_str();
    let exercise = |installed| async move {
        let f = Fixture::new("text");
        let root = provider_path(&f.root);
        let workspace = root.join("workspace");
        let home = root.join("separate Claude account");
        std::fs::create_dir(&home).unwrap();
        let provider = if installed {
            ClaudeProvider::installed(ExecutableSearch::new(vec![root.clone()], None, vec![]))
        } else {
            ClaudeProvider::new(root.join(f.executable.file_name().unwrap()))
        }
        .with_home(home.clone());
        provider.inspect(workspace.clone(), None).await.unwrap();

        let first = provider.for_turn();
        first
            .clone()
            .prepare_version_owned(workspace, None)
            .await
            .unwrap();
        let (_controls, mut events, task) = f.start_turn(first, None, None, vec![]);
        timeout(Duration::from_secs(20), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let reference = std::iter::from_fn(|| events.try_recv().ok())
            .find_map(|event| match event {
                ProviderEvent::ConversationConfirmed { reference } => Some(reference),
                _ => None,
            })
            .unwrap();
        let (_controls, _events, task) =
            f.start_turn(provider.for_turn(), None, Some(reference), vec![]);
        timeout(Duration::from_secs(20), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();

        let launches = std::fs::read_to_string(root.join("launches")).unwrap();
        let expected: String = [
            "--version",
            "auth",
            "--safe-mode", // passive setup
            "--version",
            "--session-id", // prepared admission and first Turn
            "--version",
            "--resume", // version fallback and resumed Turn
        ]
        .into_iter()
        .map(|command| format!("{command}\t{}\t{expected_os_home}\n", home.display()))
        .collect();
        assert_eq!(launches, expected);
    };
    tokio::join!(exercise(false), exercise(true));
    assert_eq!(
        std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default(),
        inherited
    );
    assert_eq!(std::env::var("HOME").unwrap_or_default(), os_home);
}

#[tokio::test]
async fn sends_native_image_and_document_text_blocks() {
    let fixture = Fixture::new("text");
    let (_controls, _events, task) =
        fixture.start_turn(
            fixture.provider.clone(),
            None,
            None,
            vec![
                PreparedAttachment::Image {
                    name: "screenshot.png".into(),
                    path: std::path::PathBuf::from("/tmp/attachments/screenshot.png"),
                    mime_type: "image/png".into(),
                    bytes: vec![1, 2, 3],
                },
                PreparedAttachment::File {
                    name: "document.docx".into(),
                    path: std::path::PathBuf::from("/tmp/attachments/document.docx"),
                    mime_type:
                        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                            .into(),
                },
            ],
        );
    timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let content: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture.root.join("attached-user-content")).unwrap())
            .unwrap();
    assert_eq!(
        content,
        serde_json::json!([
            {"type":"text","text":"Hello"},
            {"type":"text","text":"[Attached image \"screenshot.png\" is saved at: /tmp/attachments/screenshot.png]"},
            {"type":"image","source":{"type":"base64","media_type":"image/png","data":"AQID"}},
            {"type":"text","text":"[Attached file \"document.docx\" is saved at: /tmp/attachments/document.docx]"},
        ])
    );
}
#[tokio::test]
async fn missing_executable_check_names_the_searched_locations() {
    let root = std::env::temp_dir().join(format!(
        "bytebite-code-claude-missing-{}",
        uuid::Uuid::new_v4()
    ));
    let (path_dir, home, system) = (root.join("path"), root.join("home"), root.join("system"));
    for dir in [&path_dir, &home, &system, &root.join("workspace")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let search = ExecutableSearch::new(
        vec![path_dir.clone()],
        Some(home.clone()),
        vec![system.clone()],
    );
    let error = ClaudeProvider::installed(search)
        .inspect(root.join("workspace"), None)
        .await
        .unwrap_err();
    assert!(
        error.starts_with("Claude Code is not available in PATH"),
        "{error}"
    );
    for searched in [
        path_dir,
        home.join(".local").join("bin"),
        home.join("bin"),
        system,
    ] {
        assert!(error.contains(&searched.display().to_string()), "{error}");
    }

    let configured = root.join("configured/claude");
    let error = ClaudeProvider::new(configured.clone())
        .inspect(root.join("workspace"), None)
        .await
        .unwrap_err();
    assert!(error.contains(&configured.display().to_string()), "{error}");
}

/// Fails removal of every runtime record except the first one stored, so the
/// version check cleans up and only the Turn's own cleanup fails.
#[derive(Default)]
struct TurnCleanupFails {
    first: std::sync::Mutex<Option<String>>,
}
impl bytebite_code_provider::RuntimeRegistry for TurnCleanupFails {
    fn store(&self, id: &str, _token: &str) -> Result<(), String> {
        self.first.lock().unwrap().get_or_insert_with(|| id.into());
        Ok(())
    }
    fn remove(&self, id: &str) -> Result<(), String> {
        if self.first.lock().unwrap().as_deref() == Some(id) {
            Ok(())
        } else {
            Err("simulated record removal failure".into())
        }
    }
}

// A cleanup failure is reported together with the Turn's first error, never instead of it.
#[tokio::test]
async fn a_cleanup_failure_joins_the_first_turn_error() {
    let f = Fixture::new("mode-mismatch");
    let (_controls, controls) = mpsc::unbounded_channel();
    let (events, _received) = mpsc::unbounded_channel();
    let model_selection = ModelSelection {
        provider: "claude".into(),
        model: "scripted-model".into(),
        effort: Some("medium".into()),
        modes: vec![],
    };
    let launch = RuntimeLaunch {
        fork: None,
        reviewed_transcript: None,
        provider_instance: "claude".into(),
        generation: RuntimeGeneration::next(),
        model_selection: model_selection.clone(),
        work_modes: None,
        workspace: f.root.join("workspace"),
        conversation_reference: None,
        runtime_registry: Some(Arc::new(TurnCleanupFails::default())),
        agent_endpoint: None,
    };
    let request = TurnRequest {
        skills: Vec::new(),
        model_selection,
        work_modes: None,
        attachments: vec![],
        text: "Hello".into(),
        compaction: false,
    };
    let error = timeout(
        Duration::from_secs(10),
        run_single_turn(f.provider.as_ref(), launch, request, controls, events),
    )
    .await
    .unwrap()
    .1
    .unwrap_err();
    assert!(error.contains("permission mode mismatch"), "{error}");
    assert!(
        error.contains("simulated record removal failure"),
        "{error}"
    );
}

/// Every event up to and including the Turn's terminal.
async fn until_terminal(events: &mut mpsc::UnboundedReceiver<ProviderEvent>) -> Vec<ProviderEvent> {
    let mut seen = vec![];
    loop {
        let event = next(events).await;
        let terminal = matches!(event, ProviderEvent::Terminal { .. });
        seen.push(event);
        if terminal {
            return seen;
        }
    }
}

fn assistant_texts(events: &[ProviderEvent]) -> Vec<(String, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                item_kind: bytebite_code_contracts::ItemKind::AssistantMessage,
                text,
                completed,
                ..
            } => Some((text.clone(), *completed)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn hosted_tool_snapshots_show_each_call_and_its_own_result() {
    let f = Fixture::new("result-only");
    std::fs::write(f.root.join("hosted-tool"), "").unwrap();
    std::fs::write(f.root.join("hosted-tool-variants"), "").unwrap();
    let (_controls, mut events, task) = f.start();
    task.await.unwrap().unwrap();
    let seen = until_terminal(&mut events).await;
    assert!(
        matches!(
            seen.last(),
            Some(ProviderEvent::Terminal {
                outcome: Outcome::Completed
            })
        ),
        "{seen:?}"
    );
    assert_eq!(
        assistant_texts(&seen),
        [("Checked.".into(), true)],
        "replayed starts cannot make the final answer appear again"
    );
    assert!(
        !seen
            .iter()
            .any(|event| matches!(event, ProviderEvent::Subagent { .. }))
    );
    let calls: Vec<_> = seen
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                reference,
                text,
                work: Some(work),
                completed,
                ..
            } => Some((reference.as_str(), text.as_str(), work, *completed)),
            _ => None,
        })
        .collect();
    assert_eq!(
        calls.len(),
        14,
        "one start and one result per call: {calls:?}"
    );
    let (starts, results) = calls.split_at(7);
    for (start, end) in starts.iter().zip(results) {
        assert_eq!(start.0, end.0, "a result updates the same Item");
        assert_eq!(start.1, end.1, "the result preserves tool input");
        assert_eq!(start.2.status, WorkStatus::Running);
        assert!(!start.3);
        assert!(end.3);
    }
    let search = results[1].2;
    assert_eq!(search.action.as_ref().unwrap().kind, ToolActionKind::Web);
    assert_eq!(search.action.as_ref().unwrap().target, "Capital of France");
    for shell in [starts[5], results[5]] {
        let action = shell.2.action.as_ref().expect("typed shell command");
        assert_eq!(action.kind, ToolActionKind::Command);
        assert_eq!(action.target, "echo \"Running check\"");
        assert_eq!(shell.2.title, "  echo \"Running check\"\nexit 7\n");
        assert_eq!(shell.1, "", "no second command or service metadata");
    }
    assert_eq!(results[5].2.action.as_ref().unwrap().exit_code, Some(7));
    assert_ne!(
        results[0].0, results[3].0,
        "a hosted id cannot alias a client tool id"
    );
    let outcomes = results
        .iter()
        .map(|(_, _, work, _)| (work.title.as_str(), work.status, work.output.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        outcomes,
        [
            ("advisor", WorkStatus::Succeeded, "Looks right."),
            (
                "web_search",
                WorkStatus::Succeeded,
                "Paris\nhttps://example.com/paris"
            ),
            ("advisor", WorkStatus::Failed, "overloaded"),
            ("Read", WorkStatus::Succeeded, "12"),
            ("tool_search_tool_bm25", WorkStatus::Succeeded, "Lookup"),
            (
                "  echo \"Running check\"\nexit 7\n",
                WorkStatus::Failed,
                "Exit code: 7\nRunning check\nCheck failed"
            ),
            ("text_editor_code_execution", WorkStatus::Succeeded, "Notes")
        ]
    );
}

#[tokio::test]
async fn a_reply_carried_only_by_the_result_is_shown_once() {
    let f = Fixture::new("result-only");
    let (_controls, mut events, task) = f.start();
    let seen = until_terminal(&mut events).await;
    assert!(matches!(
        seen.last(),
        Some(ProviderEvent::Terminal {
            outcome: Outcome::Completed
        })
    ));
    assert_eq!(
        assistant_texts(&seen),
        [("A reply carried only by result.".to_string(), true)]
    );
    task.await.unwrap().unwrap();
    // The prompt carried a provider-compatible uuid for Claude Code to echo.
    let prompt = std::fs::read_to_string(f.root.join("prompt-uuid")).unwrap();
    assert!(uuid::Uuid::parse_str(&prompt).is_ok(), "{prompt}");
}

#[tokio::test]
async fn a_wrapped_bytebite_delegate_result_preserves_its_full_json() {
    use serde_json::Value;

    let f = Fixture::new("result-only");
    std::fs::write(f.root.join("delegate-result-block"), "").unwrap();
    let (_controls, mut events, task) = f.start();
    let seen = until_terminal(&mut events).await;
    task.await.unwrap().unwrap();
    assert!(matches!(
        seen.last(),
        Some(ProviderEvent::Terminal {
            outcome: Outcome::Completed
        })
    ));
    let results: Vec<_> = seen
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                completed: true,
                work: Some(work),
                ..
            } => Some(work),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 4);
    let delegate = results[0];
    assert_eq!(delegate.title, "mcp__bytebite-code__delegate");
    assert_eq!(delegate.status, WorkStatus::Succeeded);
    let receipt: Value = serde_json::from_str(&delegate.output).unwrap();
    assert_eq!(receipt["task_id"], "a1b2c3d4-0000-4000-8000-000000000001");
    assert_eq!(receipt["task"]["result"], "child report ".repeat(128));
    // Other tools' text blocks are saved as their text, not as JSON around it.
    assert_eq!(results[1].output, "unchanged");
    assert_eq!(results[2].output, "first\nsecond");
    assert_eq!(results[3].status, WorkStatus::Failed);
    assert_eq!(results[3].output, "denied");
}

#[tokio::test]
async fn a_result_only_answer_survives_an_intervening_root_tool() {
    let f = Fixture::new("result-only");
    std::fs::write(f.root.join("result-after-tool"), "").unwrap();
    let (_controls, mut events, task) = f.start();
    let seen = until_terminal(&mut events).await;
    assert_eq!(
        assistant_texts(&seen),
        [
            ("I'll check".into(), true),
            ("There are 12 records.".into(), true)
        ]
    );
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn results_of_other_prompts_neither_settle_nor_add_text() {
    let f = Fixture::new("foreign-results");
    let (_controls, mut events, task) = f.start();
    let seen = until_terminal(&mut events).await;
    assert!(matches!(
        seen.last(),
        Some(ProviderEvent::Terminal {
            outcome: Outcome::Completed
        })
    ));
    let streamed: String = seen
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemDelta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    // The Turn waited past the foreign results for its own stream and result.
    assert_eq!(streamed, "Hello, world.");
    assert_eq!(assistant_texts(&seen), [("Hello, world.".into(), true)]);
    let streamed_reference = seen
        .iter()
        .find_map(|event| match event {
            ProviderEvent::ItemDelta { reference, .. } => Some(reference),
            _ => None,
        })
        .unwrap();
    assert!(
        seen.iter()
            .any(|event| matches!(event, ProviderEvent::ItemUpdated {
        item_kind: bytebite_code_contracts::ItemKind::AssistantMessage,
        reference, completed: true, ..
    } if reference == streamed_reference)),
        "the result completes the original streaming item"
    );
    assert_eq!(
        seen.iter()
            .filter(|event| matches!(event, ProviderEvent::Terminal { .. }))
            .count(),
        1
    );
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn an_empty_success_is_visible_and_an_abort_is_not_success() {
    for (gate, interrupted) in [("empty-result", false), ("aborted-result", true)] {
        let f = Fixture::new("result-only");
        std::fs::write(f.root.join(gate), "").unwrap();
        let (_controls, mut events, task) = f.start();
        let seen = until_terminal(&mut events).await;
        if interrupted {
            assert!(matches!(
                seen.last(),
                Some(ProviderEvent::Terminal {
                    outcome: Outcome::Interrupted
                })
            ));
        } else {
            assert!(
                seen.iter()
                    .any(|event| matches!(event, ProviderEvent::ItemUpdated {
                item_kind: bytebite_code_contracts::ItemKind::Notice, text, completed: true, ..
            } if text == "Claude completed without a reply."))
            );
            assert!(matches!(
                seen.last(),
                Some(ProviderEvent::Terminal {
                    outcome: Outcome::Completed
                })
            ));
        }
        assert!(assistant_texts(&seen).is_empty(), "{seen:?}");
        task.await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn a_model_error_retains_the_provider_diagnostic() {
    let f = Fixture::new("result-only");
    std::fs::write(f.root.join("model-error"), "").unwrap();
    let (_controls, mut events, task) = f.start();
    let seen = until_terminal(&mut events).await;
    assert!(
        matches!(seen.last(), Some(ProviderEvent::Terminal {
        outcome: Outcome::Failed { message, .. }
    }) if message == "The selected model could not read this attachment."),
        "{seen:?}"
    );
    assert!(assistant_texts(&seen).is_empty());
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_result_for_another_conversation_fails_the_turn() {
    let f = Fixture::new("foreign-session");
    let (_controls, mut events, task) = f.start();
    let result = timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap();
    let mut seen = vec![];
    while let Ok(event) = events.try_recv() {
        seen.push(event);
    }
    let failure = match result {
        Err(error) => error,
        Ok(()) => match seen.last() {
            Some(ProviderEvent::Terminal {
                outcome: Outcome::Failed { message, .. },
            }) => message.clone(),
            other => panic!("expected a failed Turn, got {other:?}"),
        },
    };
    assert!(failure.contains("another conversation"), "{failure}");
    assert!(assistant_texts(&seen).is_empty(), "{seen:?}");
}

#[tokio::test]
async fn a_confirmed_completion_racing_stop_remains_completed() {
    for (omit_reason, expected_completed) in [(false, true), (true, false)] {
        let f = Fixture::new("stop-success");
        if omit_reason {
            std::fs::write(f.root.join("omit-terminal-reason"), "").unwrap();
        }
        let (controls, mut events, task) = f.start();
        loop {
            if matches!(next(&mut events).await, ProviderEvent::ItemDelta { .. }) {
                break;
            }
        }
        controls.send(ProviderControl::Interrupt).unwrap();
        let seen = until_terminal(&mut events).await;
        let outcome = match seen.last() {
            Some(ProviderEvent::Terminal { outcome }) => outcome,
            other => panic!("{other:?}"),
        };
        if expected_completed {
            assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
            assert_eq!(
                assistant_texts(&seen),
                [("Finished before Stop.".into(), true)]
            );
        } else {
            // Without a completed terminal reason the result does not prove completion.
            assert!(matches!(outcome, Outcome::Interrupted), "{outcome:?}");
            assert!(assistant_texts(&seen).is_empty(), "{seen:?}");
        }
        task.await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn drains_frames_outside_a_turn_and_reports_idle_exit() {
    use bytebite_code_provider::{
        AttachmentStatus, RuntimeGeneration, RuntimeLaunch, TurnRequest, execution::end_runtime,
        protocol::Outcome,
    };
    for oversized in [false, true] {
        let f = Fixture::new("text");
        let root = f.root.as_path();
        let provider = f.provider.as_ref();
        std::fs::write(root.join("idle-output"), "").unwrap();
        if oversized {
            std::fs::write(root.join("idle-oversized"), "").unwrap();
        }
        let (events, mut received) = mpsc::unbounded_channel();
        let (_controls, mut controls) = mpsc::unbounded_channel();
        let model_selection = ModelSelection {
            provider: "claude".into(),
            model: "scripted-model".into(),
            effort: Some("medium".into()),
            modes: vec![],
        };
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "claude".into(),
            generation: RuntimeGeneration::next(),
            workspace: root.join("workspace"),
            runtime_registry: None,
            conversation_reference: None,
            model_selection: model_selection.clone(),
            work_modes: None,
            agent_endpoint: None,
        };
        let mut runtime = provider.open_runtime(launch, &events).await.unwrap();
        assert!(matches!(
            runtime.attach(&mut controls, &events).await.unwrap(),
            AttachmentStatus::Ready
        ));
        timeout(Duration::from_secs(5), async {
            while !root.join("idle-before-prompt").exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let turn = runtime
            .send_turn(
                TurnRequest {
                    skills: Vec::new(),
                    model_selection,
                    work_modes: None,
                    attachments: vec![],
                    text: "Hello".into(),
                    compaction: false,
                },
                &mut controls,
                &events,
            )
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(turn.outcome, Outcome::Completed));
        // The peer flushes more than the pipe can hold while no caller is reading.
        timeout(Duration::from_secs(5), async {
            while !root.join("idle-after-result").exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let (loss, cleanup) = timeout(
            Duration::from_secs(5),
            end_runtime(runtime, std::future::pending()),
        )
        .await
        .unwrap();
        assert_eq!(cleanup, Ok(()));
        assert_eq!(
            loss.as_deref(),
            Some(if oversized {
                "Claude protocol frame exceeds 8 MiB"
            } else {
                "Claude runtime exited"
            })
        );
        while let Ok(event) = received.try_recv() {
            assert!(!format!("{event:?}").contains("outside a Turn"));
            assert!(!matches!(event, ProviderEvent::Terminal { .. }));
        }
    }
}

fn settings_turn(model: &str, effort: &str, runtime_mode: &str) -> TurnRequest {
    TurnRequest {
        skills: Vec::new(),
        model_selection: ModelSelection {
            provider: "claude".into(),
            model: model.into(),
            effort: Some(effort.into()),
            modes: vec![],
        },
        work_modes: Some(WorkModes {
            runtime_mode: runtime_mode.into(),
            interaction_mode: InteractionMode::Default,
        }),
        attachments: vec![],
        text: "Hello".into(),
        compaction: false,
    }
}

async fn first_settings_turn<'a>(
    fixture: &'a Fixture,
    controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Box<dyn ProviderRuntime + 'a> {
    let request = settings_turn("scripted-model", "medium", "manual");
    let launch = RuntimeLaunch {
        fork: None,
        reviewed_transcript: None,
        provider_instance: "claude".into(),
        generation: RuntimeGeneration::next(),
        workspace: fixture.root.join("workspace"),
        runtime_registry: None,
        conversation_reference: None,
        model_selection: request.model_selection.clone(),
        work_modes: request.work_modes.clone(),
        agent_endpoint: None,
    };
    let mut runtime = fixture.provider.open_runtime(launch, events).await.unwrap();
    assert!(matches!(
        runtime.attach(controls, events).await.unwrap(),
        AttachmentStatus::Ready
    ));
    let terminal = runtime
        .send_turn(request, controls, events)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(terminal.outcome, Outcome::Completed));
    runtime
}

fn turn_wire(root: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(root.join("turn-wire.jsonl"))
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

#[tokio::test]
async fn live_settings_wait_for_each_matching_acknowledgement_before_the_prompt() {
    let fixture = Fixture::new("text");
    let (events, _received) = mpsc::unbounded_channel();
    let (_commands, mut controls) = mpsc::unbounded_channel();
    let mut runtime = first_settings_turn(&fixture, &mut controls, &events).await;
    std::fs::write(fixture.root.join("hold-settings-acks"), "").unwrap();

    let send = async {
        for _ in 0..2 {
            let request = settings_turn("haiku", "high", "auto");
            assert!(matches!(
                runtime
                    .apply_followup_settings(&request, &mut controls, &events)
                    .await
                    .unwrap(),
                FollowupSettings::Ready
            ));
            let terminal = runtime
                .send_turn(request, &mut controls, &events)
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(terminal.outcome, Outcome::Completed));
        }
    };
    let release =
        async {
            for (index, expected) in [
            serde_json::json!({"subtype":"set_model","model":"claude-haiku-5-5"}),
            serde_json::json!({"subtype":"apply_flag_settings","settings":{"effortLevel":"high"}}),
            serde_json::json!({"subtype":"set_permission_mode","mode":"auto"}),
        ].iter().enumerate() {
            let waiting = 2 + index * 2;
            timeout(Duration::from_secs(5), async {
                loop {
                    let wire = turn_wire(&fixture.root);
                    if wire.len() >= waiting {
                        assert_eq!(wire.len(), waiting, "{wire:?}");
                        assert_eq!(wire[waiting - 1]["request"], *expected);
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }).await.unwrap();
            let kind = expected["subtype"].as_str().unwrap();
            std::fs::write(fixture.root.join(format!("release-{kind}")), "").unwrap();
        }
        };
    tokio::join!(send, release);
    runtime.close().await.unwrap();

    let wire = turn_wire(&fixture.root);
    assert_eq!(wire.len(), 9, "{wire:?}");
    assert!(wire.iter().all(|event| event["pid"] == wire[0]["pid"]));
    for pair in wire[1..7].as_chunks::<2>().0 {
        assert_eq!(pair[0]["event"], "settings-request");
        assert_eq!(pair[1]["event"], "settings-ack");
        assert_eq!(pair[0]["id"], pair[1]["id"]);
    }
    for index in [0, 7, 8] {
        assert_eq!(wire[index]["event"], "prompt");
    }
}

/// D-106: Ultracode follows each Turn's own choice at its effort, and a Claude
/// that took the setting without it holding never receives the prompt.
#[tokio::test]
async fn ultracode_switches_with_the_turn_and_must_hold_before_the_prompt() {
    let fixture = Fixture::new("text");
    let (events, _received) = mpsc::unbounded_channel();
    let (_commands, mut controls) = mpsc::unbounded_channel();
    let mut runtime = first_settings_turn(&fixture, &mut controls, &events).await;
    let request = |on: bool| {
        let mut request = settings_turn("scripted-model", "medium", "manual");
        if on {
            request.model_selection.modes = vec![ModelMode::Ultracode];
        }
        request
    };
    let refused = runtime
        .apply_followup_settings(&request(true), &mut controls, &events)
        .await
        .unwrap();
    assert!(
        matches!(refused, FollowupSettings::Rejected(message) if message.contains("Ultracode"))
    );
    std::fs::write(fixture.root.join("ultracode-available"), "").unwrap();
    let stuck = fixture.root.join("ultracode-stuck");
    for (on, held) in [(true, false), (false, true), (false, false)] {
        if held {
            std::fs::write(&stuck, "").unwrap();
            let kept = runtime
                .apply_followup_settings(&request(on), &mut controls, &events)
                .await
                .unwrap();
            assert!(matches!(kept, FollowupSettings::Rejected(_)));
            std::fs::remove_file(&stuck).unwrap();
            continue;
        }
        let ready = runtime
            .apply_followup_settings(&request(on), &mut controls, &events)
            .await
            .unwrap();
        assert!(matches!(ready, FollowupSettings::Ready));
    }
    runtime.close().await.unwrap();
    let sent: Vec<_> = turn_wire(&fixture.root)
        .into_iter()
        .filter(|entry| entry["event"] == "settings-request")
        .map(|entry| entry["request"]["settings"].clone())
        .collect();
    let setting = |on: bool| serde_json::json!({"ultracode": on});
    assert_eq!(sent, [true, true, false, false].map(setting));

    let available = fixture
        .provider
        .inspect(fixture.root.join("workspace"), None)
        .await
        .unwrap();
    assert_eq!(available.models[0].modes, [ModelMode::Ultracode]);
}

#[tokio::test]
async fn refused_and_unacknowledged_settings_never_make_the_next_prompt_ready() {
    async fn check(behavior: &str, reason: &str) {
        let fixture = Fixture::new("text");
        let (events, _received) = mpsc::unbounded_channel();
        let (_commands, mut controls) = mpsc::unbounded_channel();
        let mut runtime = first_settings_turn(&fixture, &mut controls, &events).await;
        std::fs::write(fixture.root.join("settings-response"), behavior).unwrap();
        let request = settings_turn("scripted-model", "high", "manual");
        let result = timeout(
            Duration::from_secs(20),
            runtime.apply_followup_settings(&request, &mut controls, &events),
        )
        .await
        .unwrap()
        .unwrap();
        let FollowupSettings::Rejected(message) = result else {
            panic!("live change was not rejected")
        };
        assert!(message.contains(reason), "{message}");
        let wire = turn_wire(&fixture.root);
        assert_eq!(wire[1]["request"]["subtype"], "apply_flag_settings");
        assert_eq!(
            wire.iter()
                .filter(|entry| entry["event"] == "prompt")
                .count(),
            1
        );
        runtime.close().await.unwrap();
    }
    tokio::join!(check("refuse", "refused"), check("timeout", "timed out"));
}

/// Make the scripted Claude of `phase` go on after its stdin closes, as a CLI
/// still saving a renewed login does (GEN-298): `setup` runs first, then the
/// peer, which ends when its input closes, then `then`.
#[cfg(unix)]
fn after_input_closes(f: &Fixture, phase: &str, setup: &str, then: &str) {
    let executable = f.root.join("claude");
    let script = std::fs::read_to_string(&executable).unwrap();
    let wrapper = format!(
        "run() {{\n  if [ \"$phase\" = {phase} ]; then\n    {setup}\n    \"$@\"\n    {then}\n    exit 0\n  fi\n  exec \"$@\"\n}}\nrun "
    );
    std::fs::write(&executable, script.replacen("exec ", &wrapper, 1)).unwrap();
}

#[cfg(unix)]
fn process_running(pid: &str) -> bool {
    process_exists(pid.parse().unwrap())
}

// The scripted Claude goes on after its input closes inside a shell script
// that runs it as a child; the Windows provider is the peer itself.
#[cfg(unix)]
#[tokio::test]
async fn claude_finishes_saving_before_its_turn_or_check_process_is_cleaned_up() {
    // 1.5 s outlasts the 700 ms the app waited before it killed a Turn's
    // process, and a check's process was killed at once.
    for phase in ["--session-id", "--safe-mode"] {
        let f = Fixture::new("text");
        let saved = f.root.join("saved");
        after_input_closes(
            &f,
            phase,
            ":",
            &format!("/bin/sleep 1.5; : > '{}'", saved.display()),
        );
        if phase == "--session-id" {
            let (_controls, _events, task) = f.start();
            timeout(Duration::from_secs(20), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        } else {
            f.provider
                .inspect(f.root.join("workspace"), None)
                .await
                .unwrap();
        }
        assert!(saved.exists(), "{phase} was ended before it saved");
    }
}

// SIGTERM, which the script traps, and the bound that counts its stage have
// no Windows counterpart: Windows ends the provider's Job Object.
#[cfg(unix)]
#[tokio::test]
async fn claude_ignoring_input_close_and_sigterm_is_still_killed_within_the_bound() {
    let f = Fixture::new("text");
    let pids = f.root.join("pids");
    after_input_closes(
        &f,
        "--session-id",
        "trap '' TERM",
        &format!("/bin/sleep 60 & echo $$ $! > '{}'; wait", pids.display()),
    );
    let started = std::time::Instant::now();
    let (_controls, _events, task) = f.start();
    timeout(Duration::from_secs(20), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let elapsed = started.elapsed();
    // 3 s after its input closed and 2 s after SIGTERM, then the kill sweep.
    assert!(
        elapsed >= Duration::from_secs(5) && elapsed < Duration::from_secs(10),
        "{elapsed:?}"
    );
    let pids = std::fs::read_to_string(pids).unwrap();
    for pid in pids.split_whitespace() {
        assert!(!process_running(pid), "{pid} survived its cleanup");
    }
}

// The script traps SIGTERM and holds a background `sleep` after Claude exits;
// Windows has no SIGTERM and its provider is no script.
#[cfg(unix)]
#[tokio::test]
async fn an_unanswered_stop_ends_a_working_claude_as_promptly_as_before() {
    // Claude ignores the interrupt, its input closing and SIGTERM. The Turn
    // settles at the 3 s Stop deadline and the process is killed 700 ms
    // later, not after the idle exit grace, so a follow-up waits no longer.
    let f = Fixture::new("interrupt-no-terminal");
    let pids = f.root.join("pids");
    // The wrapper's pid is written before Claude starts: under a loaded
    // suite the kill can come before the wrapper resumes after Claude
    // exits, and then there is no `sleep` to look for.
    after_input_closes(
        &f,
        "--session-id",
        &format!("trap '' TERM; echo $$ > '{}'", pids.display()),
        &format!("/bin/sleep 60 & echo $! >> '{}'; wait", pids.display()),
    );
    let (controls, mut events, task) = f.start();
    loop {
        if matches!(next(&mut events).await, ProviderEvent::ItemDelta { .. }) {
            break;
        }
    }
    let stopped = std::time::Instant::now();
    controls.send(ProviderControl::Interrupt).unwrap();
    timeout(Duration::from_secs(20), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let elapsed = stopped.elapsed();
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    loop {
        if let ProviderEvent::Terminal { outcome } = next(&mut events).await {
            assert!(matches!(outcome, Outcome::Interrupted));
            break;
        }
    }
    let pids = std::fs::read_to_string(pids).unwrap();
    for pid in pids.split_whitespace() {
        assert!(!process_running(pid), "{pid} survived its cleanup");
    }
}

/// The compaction's own events and how its Turn ends, with any reply it showed.
async fn compaction_events(
    events: &mut mpsc::UnboundedReceiver<ProviderEvent>,
) -> (Option<(Option<u32>, Option<u32>)>, Outcome, usize) {
    let (mut compacted, mut replies) = (None, 0);
    loop {
        match next(events).await {
            ProviderEvent::Compacted {
                tokens_before,
                tokens_after,
            } => compacted = Some((tokens_before, tokens_after)),
            ProviderEvent::ItemUpdated { .. } | ProviderEvent::ItemDelta { .. } => replies += 1,
            ProviderEvent::Terminal { outcome } => return (compacted, outcome, replies),
            _ => {}
        }
    }
}

async fn wait_for_compaction(f: &Fixture) {
    timeout(Duration::from_secs(10), async {
        while !f.root.join("compaction-started").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn compaction_can_outlast_the_normal_init_deadline() {
    let f = Fixture::new("compact");
    std::fs::write(f.root.join("hold-compaction"), "").unwrap();
    let (_controls, mut events, task) = f.start_compaction();
    wait_for_compaction(&f).await;
    tokio::time::sleep(Duration::from_secs(16)).await;
    std::fs::write(f.root.join("release-compaction"), "").unwrap();
    timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let (compacted, outcome, _) = compaction_events(&mut events).await;
    assert_eq!(compacted, Some((Some(29_516), Some(9_196))));
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
}

/// Claude can compact on its own before a Turn's `init`, for longer than an
/// idle start may take. The Turn waits, shows it once and answers.
#[tokio::test]
async fn a_turn_outlasts_the_compaction_claude_starts_it_with() {
    let f = Fixture::new("inline-compact");
    std::fs::write(f.root.join("hold-compaction"), "").unwrap();
    let (_controls, mut events, task) = f.start();
    wait_for_compaction(&f).await;
    tokio::time::sleep(Duration::from_secs(16)).await;
    std::fs::write(f.root.join("release-compaction"), "").unwrap();
    let (mut reported, mut replied) = (Vec::new(), false);
    let outcome = loop {
        match next(&mut events).await {
            ProviderEvent::InlineCompaction { reference, state } => {
                assert!(!replied, "the compaction came before the reply");
                reported.push((reference, state));
            }
            ProviderEvent::ItemUpdated {
                item_kind: ItemKind::AssistantMessage,
                ..
            } => replied = true,
            ProviderEvent::Compacted { .. } => panic!("this is no compaction Turn"),
            ProviderEvent::Terminal { outcome } => break outcome,
            _ => {}
        }
    };
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
    assert!(replied);
    assert_eq!(
        reported.iter().map(|(_, state)| *state).collect::<Vec<_>>(),
        [CompactionState::Running, CompactionState::Completed]
    );
    assert_eq!(reported[0].0, reported[1].0, "one compaction, one row");
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn compaction_progress_does_not_replace_model_verification() {
    let f = Fixture::new("compact");
    std::fs::write(f.root.join("report-model-mismatch"), "").unwrap();
    let (_controls, mut events, task) = f.start_compaction();
    let result = timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap();
    // A diagnostic from the interrupted peer can turn the adapter error
    // into a terminal failure with additional detail.
    let mut failure = result.err();
    while let Ok(event) = events.try_recv() {
        match event {
            ProviderEvent::Terminal {
                outcome: Outcome::Failed { message, .. },
            } => failure = Some(message),
            ProviderEvent::Compacted { .. } | ProviderEvent::Terminal { .. } => {
                panic!("unexpected event after model mismatch: {event:?}")
            }
            _ => {}
        }
    }
    let error = failure.expect("model mismatch must fail the turn");
    assert!(error.contains("Claude model mismatch"), "{error}");
}

#[tokio::test]
async fn stop_interrupts_compaction_before_init() {
    let f = Fixture::new("compact");
    std::fs::write(f.root.join("hold-compaction"), "").unwrap();
    std::fs::write(f.root.join("terminal"), "").unwrap();
    let (controls, mut events, task) = f.start_compaction();
    wait_for_compaction(&f).await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (compacted, outcome, _) = compaction_events(&mut events).await;
    assert_eq!(compacted, None);
    assert!(matches!(outcome, Outcome::Interrupted), "{outcome:?}");
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_compaction_reports_its_tokens_and_ends_without_a_reply() {
    let f = Fixture::new("compact");
    let (_controls, mut events, task) = f.start_compaction();
    let (compacted, outcome, replies) = compaction_events(&mut events).await;
    assert_eq!(compacted, Some((Some(29_516), Some(9_196))));
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
    assert_eq!(replies, 0, "the compaction showed a reply");
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_compaction_claude_reports_failed_fails_with_its_reason() {
    let f = Fixture::new("compact-failed");
    let (_controls, mut events, task) = f.start_compaction();
    let (compacted, outcome, _) = compaction_events(&mut events).await;
    assert_eq!(compacted, None);
    let Outcome::Failed { message, .. } = outcome else {
        panic!("expected a failure, got {outcome:?}");
    };
    assert_eq!(message, "Not enough messages to compact.");
    task.await.unwrap().unwrap();
}
