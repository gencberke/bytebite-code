use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::ModelSelection;
use bytebite_code_provider::{ProviderControl, protocol::ProviderEvent};
use bytebite_code_provider_test_support::execution::StartRequest;
use bytebite_code_provider_test_support::liveness::{
    Bystander, kill_process, process_alive as alive, process_birth, process_state,
};
use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::TempDir;
use tokio::{sync::mpsc, time::timeout};

struct Escaped {
    pid: u32,
    birth: String,
}
impl Drop for Escaped {
    fn drop(&mut self) {
        if process_birth(self.pid) == self.birth {
            kill_process(self.pid);
        }
    }
}
fn peer(dir: &Path, scenario: &str) -> PathBuf {
    let binary = scripted_peer("bytebite-code-scripted-codex");
    StagedProvider::new(binary)
        .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
        .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", dir)
        .stage(dir, "codex")
}

#[tokio::test(flavor = "current_thread")]
async fn detached_work_is_owned_across_reparenting_for_terminal_stop_and_quit() {
    let mut results = vec![];
    for ending in ["terminal", "stop", "quit"] {
        let dir = TempDir::new().unwrap();
        let sentinel = Bystander::start(&scripted_peer("bytebite-code-scripted-codex"), 120);
        let mut provider = CodexProvider::new(peer(dir.path(), &format!("detached-{ending}")));
        provider.trace_dir = Some(dir.path().join("trace"));
        let (controls, rx) = mpsc::unbounded_channel();
        let (events, mut received) = mpsc::unbounded_channel();
        let request = StartRequest {
            skills: Vec::new(),
            attachments: vec![],
            work_modes: None,
            workspace: dir.path().into(),
            text: "ownership fixture".into(),
            conversation_reference: None,

            runtime_registry: None,
            model_selection: ModelSelection {
                provider: "Codex".into(),
                model: "scripted-model".into(),
                effort: Some("low".into()),
                modes: vec![],
            },
        };
        let task = tokio::spawn(async move { request.run(&provider, rx, events).await });
        let running = timeout(Duration::from_secs(10), async {
            while let Some(e) = received.recv().await {
                if matches!(e,ProviderEvent::ItemUpdated{reference,..} if reference=="work") {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap();
        if !running {
            panic!("runtime failed before work: {:?}", task.await);
        }
        std::fs::write(dir.path().join("detach-now"), "release").unwrap();
        // Freeze this sole runtime thread until the real child has daemonized. The
        // adapter cannot observe the intermediate fork, regardless of poll frequency.
        let deadline = Instant::now() + Duration::from_secs(5);
        let pid = loop {
            if let Ok(text) = std::fs::read_to_string(dir.path().join("detached.pid"))
                && let Ok(pid) = text.parse::<u32>()
                && pid > 1
            {
                break pid;
            }
            assert!(
                Instant::now() < deadline,
                "detached process missing: {:?}; journal {:?}",
                std::fs::read_to_string(dir.path().join("detached-error.txt")),
                std::fs::read_to_string(dir.path().join("peer.jsonl"))
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        let birth = process_birth(pid);
        let escaped = Escaped { pid, birth };
        assert!(alive(pid));
        let started = Instant::now();
        match ending {
            "terminal" => std::fs::write(dir.path().join("continue"), "release").unwrap(),
            "stop" => {
                controls.send(ProviderControl::Interrupt).unwrap();
                std::fs::write(dir.path().join("interrupt-terminal"), "release").unwrap();
            }
            _ => controls.send(ProviderControl::Shutdown).unwrap(),
        }
        let result = timeout(Duration::from_secs(8), task)
            .await
            .unwrap()
            .unwrap();
        let elapsed = started.elapsed();
        std::fs::write(dir.path().join("after-cleanup"), "release").unwrap();
        let deadline = Instant::now() + Duration::from_millis(750);
        while alive(pid)
            && !dir.path().join("after-cleanup.txt").exists()
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        let entry = serde_json::json!({"ending":ending,"pid":pid,"providerResult":result,"cleanupMs":elapsed.as_millis(),"ownedAlive":alive(pid),"ownedState":process_state(pid),"delayedEffect":dir.path().join("after-cleanup.txt").exists(),"sentinelAlive":alive(sentinel.id())});
        println!("{entry}");
        let passed = result.is_ok()
            && !alive(pid)
            && !dir.path().join("after-cleanup.txt").exists()
            && alive(sentinel.id());
        results.push((ending, passed));
        drop(escaped);
    }
    assert!(
        results.iter().all(|(_, passed)| *passed),
        "detached cleanup failures: {results:?}"
    );
}

// A failed durable identity update must not let the launcher execute the peer.
// macOS records a runtime twice, without its root before the spawn and with
// it after, and this test reads that shape. Windows records each job once,
// naming its still suspended root; its failed store is tested in
// bytebite-code-runtime's windows_owned_processes.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "current_thread")]
async fn failed_runtime_identity_commit_blocks_provider_execution() {
    use bytebite_code_provider::RuntimeRegistry;
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct Registry {
        attempts: Mutex<Vec<serde_json::Value>>,
        removed: Mutex<Vec<String>>,
    }
    impl RuntimeRegistry for Registry {
        fn store(&self, _id: &str, token: &str) -> Result<(), String> {
            let mut attempts = self.attempts.lock().unwrap();
            attempts.push(serde_json::from_str(token).unwrap());
            if attempts.len() == 2 {
                Err("simulated durable write failure".into())
            } else {
                Ok(())
            }
        }
        fn remove(&self, id: &str) -> Result<(), String> {
            self.removed.lock().unwrap().push(id.into());
            Ok(())
        }
    }
    let dir = TempDir::new().unwrap();
    let provider = CodexProvider::new(peer(dir.path(), "ordinary"));
    let registry = Arc::new(Registry::default());
    let (_controls, rx) = mpsc::unbounded_channel();
    let (events, _received) = mpsc::unbounded_channel();
    let result = StartRequest {
        skills: Vec::new(),
        attachments: vec![],
        work_modes: None,
        workspace: dir.path().into(),
        text: "must not run".into(),
        model_selection: ModelSelection {
            provider: "Codex".into(),
            model: "scripted-model".into(),
            effort: Some("low".into()),
            modes: vec![],
        },
        conversation_reference: None,

        runtime_registry: Some(registry.clone()),
    }
    .run(&provider, rx, events)
    .await;
    assert!(result.is_err_and(|error| error.contains("simulated durable write failure")));
    let attempts = registry.attempts.lock().unwrap();
    assert_eq!(attempts.len(), 2);
    assert!(attempts[0]["root"].is_null());
    assert!(
        attempts[1]["root"]["coalition"]
            .as_u64()
            .is_some_and(|n| n > 0)
    );
    assert_eq!(registry.removed.lock().unwrap().len(), 1);
    assert!(
        !dir.path().join("peer.jsonl").exists(),
        "provider executed before durable ownership"
    );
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
#[tokio::test(flavor = "current_thread")]
async fn a_cleanup_failure_joins_the_first_turn_error() {
    use bytebite_code_contracts::{InteractionMode, WorkModes};
    let dir = TempDir::new().unwrap();
    let provider = CodexProvider::new(peer(dir.path(), "modes-thread-conflict"));
    let (_controls, rx) = mpsc::unbounded_channel();
    let (events, _received) = mpsc::unbounded_channel();
    let error = timeout(
        Duration::from_secs(20),
        StartRequest {
            skills: Vec::new(),
            attachments: vec![],
            work_modes: Some(WorkModes {
                runtime_mode: "read-only".into(),
                interaction_mode: InteractionMode::Plan,
            }),
            workspace: dir.path().canonicalize().unwrap(),
            text: "fixture".into(),
            model_selection: ModelSelection {
                provider: "Codex".into(),
                model: "scripted-model".into(),
                effort: Some("low".into()),
                modes: vec![],
            },
            conversation_reference: None,
            runtime_registry: Some(std::sync::Arc::new(TurnCleanupFails::default())),
        }
        .run(&provider, rx, events),
    )
    .await
    .expect("provider deadline")
    .unwrap_err();
    assert!(error.contains("did not enforce"), "{error}");
    assert!(
        error.contains("simulated record removal failure"),
        "{error}"
    );
}

#[tokio::test]
async fn drains_frames_outside_a_turn_and_reports_idle_exit() {
    use bytebite_code_provider::Provider;
    use bytebite_code_provider::{
        AttachmentStatus, RuntimeGeneration, RuntimeLaunch, TurnRequest, execution::end_runtime,
        protocol::Outcome,
    };
    for oversized in [false, true] {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        let provider = CodexProvider::new(peer(root, "ordinary"));
        std::fs::write(root.join("continue"), "").unwrap();
        std::fs::write(root.join("idle-output"), "").unwrap();
        if oversized {
            std::fs::write(root.join("idle-oversized"), "").unwrap();
        }
        let (events, mut received) = mpsc::unbounded_channel();
        let (_controls, mut controls) = mpsc::unbounded_channel();
        let model_selection = ModelSelection {
            provider: "codex".into(),
            model: "scripted-model".into(),
            effort: Some("low".into()),
            modes: vec![],
        };
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "codex".into(),
            generation: RuntimeGeneration::next(),
            workspace: root.into(),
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
        .unwrap_or_else(|_| panic!("idle Codex failed to end (oversized: {oversized})"));
        assert_eq!(cleanup, Ok(()));
        assert_eq!(
            loss.as_deref(),
            Some(if oversized {
                "Codex protocol frame exceeds 8 MiB"
            } else {
                "Codex runtime exited"
            })
        );
        while let Ok(event) = received.try_recv() {
            if let ProviderEvent::ItemDelta { reference, .. }
            | ProviderEvent::ItemUpdated { reference, .. } = &event
            {
                assert_ne!(reference, "idle");
            }
            assert!(!matches!(event, ProviderEvent::Terminal { .. }));
        }
    }
}
