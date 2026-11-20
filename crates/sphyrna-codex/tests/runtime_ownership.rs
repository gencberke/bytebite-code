#![cfg(target_os = "macos")]
use sphyrna_codex::CodexProvider;
use sphyrna_contracts::ModelSelection;
use sphyrna_provider::{Provider, ProviderControl, StartRequest, protocol::ProviderEvent};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};
use tempfile::TempDir;
use tokio::{sync::mpsc, time::timeout};

fn state(pid: u32) -> String {
    String::from_utf8_lossy(
        &Command::new("/bin/ps")
            .args(["-p", &pid.to_string(), "-o", "stat="])
            .output()
            .unwrap()
            .stdout,
    )
    .trim()
    .into()
}
fn alive(pid: u32) -> bool {
    let state = state(pid);
    !state.is_empty() && !state.starts_with('Z')
}
struct Sentinel(Child);
impl Drop for Sentinel {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Escaped {
    pid: u32,
    birth: String,
}
impl Drop for Escaped {
    fn drop(&mut self) {
        let birth = String::from_utf8_lossy(
            &Command::new("/bin/ps")
                .args(["-p", &self.pid.to_string(), "-o", "lstart="])
                .output()
                .unwrap()
                .stdout,
        )
        .into_owned();
        if birth == self.birth {
            unsafe {
                libc::kill(self.pid as i32, libc::SIGKILL);
            }
        }
    }
}
fn peer(dir: &Path, scenario: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("codex");
    let current = std::env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let binary = [
        parent.join("sphyrna-scripted-codex"),
        parent.join("../sphyrna-scripted-codex"),
    ]
    .into_iter()
    .find(|path| path.is_file())
    .expect("scripted peer beside test build")
    .canonicalize()
    .unwrap();
    let quote = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
    std::fs::write(&path,format!("#!/bin/sh\nexport SPHYRNA_CODEX_SCENARIO='{scenario}'\nexport SPHYRNA_CODEX_CONTROL_DIR={}\nexec {} \"$@\"\n",quote(dir),quote(&binary))).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[tokio::test(flavor = "current_thread")]
async fn detached_work_is_owned_across_reparenting_for_terminal_stop_and_quit() {
    let mut results = vec![];
    for ending in ["terminal", "stop", "quit"] {
        let dir = TempDir::new().unwrap();
        let sentinel = Sentinel(Command::new("/bin/sleep").arg("120").spawn().unwrap());
        let mut provider = CodexProvider::new(peer(dir.path(), &format!("detached-{ending}")));
        provider.trace_dir = Some(dir.path().join("trace"));
        let (controls, rx) = mpsc::unbounded_channel();
        let (events, mut received) = mpsc::unbounded_channel();
        let request = StartRequest {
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
            },
        };
        let task = tokio::spawn(async move { provider.run(request, rx, events).await });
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
        let birth = String::from_utf8_lossy(
            &Command::new("/bin/ps")
                .args(["-p", &pid.to_string(), "-o", "lstart="])
                .output()
                .unwrap()
                .stdout,
        )
        .into_owned();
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
        let entry = serde_json::json!({"ending":ending,"pid":pid,"providerResult":result,"cleanupMs":elapsed.as_millis(),"ownedAlive":alive(pid),"delayedEffect":dir.path().join("after-cleanup.txt").exists(),"sentinelAlive":alive(sentinel.0.id())});
        println!("{entry}");
        let passed = result.is_ok()
            && !alive(pid)
            && !dir.path().join("after-cleanup.txt").exists()
            && alive(sentinel.0.id());
        results.push((ending, passed));
        drop(escaped);
    }
    assert!(
        results.iter().all(|(_, passed)| *passed),
        "detached cleanup failures: {results:?}"
    );
}

// A failed durable identity update must not let the launcher execute the peer.
#[tokio::test(flavor = "current_thread")]
async fn failed_runtime_identity_commit_blocks_provider_execution() {
    use sphyrna_provider::RuntimeRegistry;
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
    let result = provider
        .run(
            StartRequest {
                attachments: vec![],
                work_modes: None,
                workspace: dir.path().into(),
                text: "must not run".into(),
                model_selection: ModelSelection {
                    provider: "Codex".into(),
                    model: "scripted-model".into(),
                    effort: Some("low".into()),
                },
                conversation_reference: None,

                runtime_registry: Some(registry.clone()),
            },
            rx,
            events,
        )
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
impl sphyrna_provider::RuntimeRegistry for TurnCleanupFails {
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
    use sphyrna_contracts::{InteractionMode, WorkModes};
    let dir = TempDir::new().unwrap();
    let provider = CodexProvider::new(peer(dir.path(), "modes-thread-conflict"));
    let (_controls, rx) = mpsc::unbounded_channel();
    let (events, _received) = mpsc::unbounded_channel();
    let error = timeout(
        Duration::from_secs(20),
        provider.run(
            StartRequest {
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
                },
                conversation_reference: None,
                runtime_registry: Some(std::sync::Arc::new(TurnCleanupFails::default())),
            },
            rx,
            events,
        ),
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
