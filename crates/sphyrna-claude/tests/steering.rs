#![cfg(target_os = "macos")]
//! Guidance written into a working Claude Turn (GEN-69, D-79), through the
//! real adapter against the scripted Claude: a `next` user frame acknowledged
//! by its `command_lifecycle`, the app's own text marked as not the user's,
//! and a steer the Turn never read withdrawn so it never runs on its own.
use serde_json::Value;
use sphyrna_claude::ClaudeProvider;
use sphyrna_contracts::{ItemKind, ModelSelection, WorkStatus};
use sphyrna_provider::{
    AttachmentStatus, Provider, ProviderControl, ProviderRuntime, RuntimeGeneration, RuntimeLaunch,
    SteerPermit, TurnRequest,
    execution::RuntimeActivity,
    protocol::{Outcome, ProviderEvent, SteerResult},
};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};
use tokio::{sync::mpsc, time::timeout};

struct Fixture {
    root: PathBuf,
    provider: ClaudeProvider,
}

impl Fixture {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("sphyrna-claude-steer-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("workspace")).unwrap();
        let peer = std::env::var("SPHYRNA_TEST_CLAUDE").unwrap_or_else(|_| {
            let executable = std::env::current_exe().unwrap();
            let parent = executable.parent().unwrap();
            [
                parent.join("sphyrna-scripted-claude"),
                parent.join("../sphyrna-scripted-claude"),
            ]
            .into_iter()
            .find(|p| p.is_file())
            .expect("build scripted Claude peer first")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned()
        });
        let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
        let executable = root.join("claude");
        std::fs::write(
            &executable,
            format!(
                "#!/bin/sh\nexport SPHYRNA_CLAUDE_SCENARIO=steer\nexport SPHYRNA_CLAUDE_CONTROL_DIR={}\nexec {} \"$@\"\n",
                quote(root.to_str().unwrap()),
                quote(&peer)
            ),
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            root,
            provider: ClaudeProvider::new(executable),
        }
    }

    fn mode(&self, mode: &str) {
        std::fs::write(self.root.join("steer-mode"), mode).unwrap();
    }

    fn journal(&self, name: &str) -> Vec<Value> {
        std::fs::read_to_string(self.root.join(name))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn selection() -> ModelSelection {
        ModelSelection {
            provider: "claude".into(),
            model: "scripted-model".into(),
            effort: Some("medium".into()),
        }
    }

    /// Run one Turn on a live runtime, steering it once its long command
    /// runs. Returns the Turn's end, the steer's result, every event and
    /// the runtime, still open.
    async fn steered_turn(
        &self,
        app_composed: bool,
    ) -> (
        Outcome,
        SteerResult,
        Vec<ProviderEvent>,
        Box<dyn ProviderRuntime + '_>,
    ) {
        let (events, mut received) = mpsc::unbounded_channel();
        let (commands, mut controls) = mpsc::unbounded_channel();
        let launch = RuntimeLaunch {
            provider_instance: "claude".into(),
            generation: RuntimeGeneration::next(),
            workspace: self.root.join("workspace"),
            runtime_registry: None,
            conversation_reference: None,
            model_selection: Self::selection(),
            work_modes: None,
            agent_endpoint: None,
        };
        let mut runtime = self.provider.open_runtime(launch, &events).await.unwrap();
        assert!(matches!(
            runtime.attach(&mut controls, &events).await.unwrap(),
            AttachmentStatus::Ready
        ));
        let request = TurnRequest {
            skills: Vec::new(),
            model_selection: Self::selection(),
            work_modes: None,
            attachments: vec![],
            text: "Run the long command".into(),
            compaction: false,
        };
        let driver = async {
            let mut seen = Vec::new();
            let mut ready = false;
            let mut steered = false;
            loop {
                let event = received.recv().await.expect("the Turn ended first");
                match &event {
                    ProviderEvent::SteeringReady => ready = true,
                    ProviderEvent::ItemUpdated {
                        item_kind: ItemKind::Tool,
                        work: Some(work),
                        ..
                    } if work.status == WorkStatus::Running && !steered => {
                        assert!(ready, "steering opens once the Turn is verified");
                        steered = true;
                        commands
                            .send(ProviderControl::Steer {
                                command_id: "steer-1".into(),
                                text: "Also check the tests.".into(),
                                skills: vec![],
                                permit: SteerPermit::default(),
                                app_composed,
                            })
                            .unwrap();
                    }
                    ProviderEvent::SteerResult { command_id, result } => {
                        assert_eq!(command_id, "steer-1");
                        let result = result.clone();
                        seen.push(event);
                        return (result, seen);
                    }
                    _ => {}
                }
                seen.push(event);
            }
        };
        let (end, (result, mut seen)) = timeout(Duration::from_secs(15), async {
            tokio::join!(runtime.send_turn(request, &mut controls, &events), driver)
        })
        .await
        .expect("the steered Turn settles");
        let end = end.unwrap().expect("a Turn end");
        assert!(end.retain_runtime, "the runtime stays usable");
        while let Ok(event) = received.try_recv() {
            seen.push(event);
        }
        (end.outcome, result, seen, runtime)
    }

    /// The runtime, idle, starts nothing for a second and a half: a steer
    /// left in Claude's queue would have begun a Turn of its own by then.
    async fn stays_idle(&self, runtime: &mut Box<dyn ProviderRuntime + '_>) {
        match timeout(Duration::from_millis(1500), runtime.wait_for_activity()).await {
            Err(_) => {}
            Ok(RuntimeActivity::Continuation { .. }) => panic!("a Turn began on its own"),
            Ok(RuntimeActivity::Exited(detail)) => panic!("Claude exited: {detail}"),
        }
        assert!(!self.root.join("stray-turn-ran").exists());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The user's guidance reaches the running Turn as a `next` user frame, not
/// marked as anything but the user's own; Claude's `started` applies it and
/// the Turn completes as before.
#[tokio::test]
async fn a_users_steer_is_written_as_next_and_applied_when_claude_takes_it_in() {
    let f = Fixture::new();
    let (outcome, result, seen, _runtime) = f.steered_turn(false).await;
    assert!(matches!(result, SteerResult::Applied), "{result:?}");
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
    assert!(
        seen.iter().any(|event| matches!(event, ProviderEvent::ItemUpdated { item_kind: ItemKind::AssistantMessage, text, .. } if text == "Hello, world.")),
        "{seen:?}"
    );
    let steers = f.journal("steers.jsonl");
    assert_eq!(steers.len(), 1);
    let steer = &steers[0];
    assert_eq!(steer["priority"], "next");
    assert_eq!(steer["message"]["content"], "Also check the tests.");
    assert!(steer["uuid"].as_str().is_some_and(|uuid| uuid.len() == 36));
    assert!(steer.get("isSynthetic").is_none() && steer.get("client_composed").is_none());
}

/// The app's own pushed text is marked as not the user's.
#[tokio::test]
async fn an_app_composed_steer_is_marked_synthetic_and_client_composed() {
    let f = Fixture::new();
    let (_, result, _, _runtime) = f.steered_turn(true).await;
    assert!(matches!(result, SteerResult::Applied), "{result:?}");
    let steer = &f.journal("steers.jsonl")[0];
    assert_eq!(
        (&steer["isSynthetic"], &steer["client_composed"]),
        (&Value::Bool(true), &Value::Bool(true))
    );
}

/// Claude's own receive policy refuses the steer: it is rejected and the
/// Turn goes on to complete.
#[tokio::test]
async fn a_refused_steer_is_rejected_and_the_turn_completes() {
    let f = Fixture::new();
    f.mode("refuse");
    let (outcome, result, _, _runtime) = f.steered_turn(false).await;
    assert!(
        matches!(&result, SteerResult::Rejected { reason } if reason.contains("refused")),
        "{result:?}"
    );
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
}

/// The Turn ends while the steer still waits: it is withdrawn, reported
/// rejected, the Turn completes, and no Turn of its own ever runs.
#[tokio::test]
async fn a_steer_the_turn_never_read_is_withdrawn_and_never_runs_on_its_own() {
    let f = Fixture::new();
    f.mode("late");
    let (outcome, result, _, mut runtime) = f.steered_turn(false).await;
    assert!(matches!(result, SteerResult::Rejected { .. }), "{result:?}");
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
    let steer = f.journal("steers.jsonl")[0]["uuid"].clone();
    assert_eq!(
        f.journal("withdrawals.jsonl"),
        [serde_json::json!({"uuid": steer})]
    );
    f.stays_idle(&mut runtime).await;
}

/// Claude begins the leftover steer as its own Turn before the withdrawal
/// reaches it: that Turn is stopped, the steer's delivery is uncertain, and
/// nothing of it surfaces later.
#[tokio::test]
async fn a_leftover_steer_claude_already_began_is_stopped_and_uncertain() {
    let f = Fixture::new();
    f.mode("late");
    std::fs::write(f.root.join("steer-runs-at-once"), "").unwrap();
    let (outcome, result, _, mut runtime) = f.steered_turn(false).await;
    assert!(
        matches!(result, SteerResult::Uncertain { .. }),
        "{result:?}"
    );
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
    assert!(f.root.join("stray-interrupted").exists());
    f.stays_idle(&mut runtime).await;
}
