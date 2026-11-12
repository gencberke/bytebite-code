use sphyrna_contracts::{Command, ItemKind, Snapshot, TurnStatus};
use sphyrna_engine::Engine;
use sphyrna_provider::ProcessProvider;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tempfile::TempDir;
use tokio::time::timeout;

struct Harness {
    engine: Engine,
    folder: TempDir,
}
impl Harness {
    fn new(scenario: &str, modify: impl FnOnce(&mut ProcessProvider)) -> Self {
        let folder = TempDir::new().unwrap();
        let executable = std::env::var_os("SPHYRNA_FAKE_PROVIDER")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/debug/sphyrna-fake-provider")
            });
        assert!(
            executable.is_file(),
            "build the fake provider first: pnpm test:engine"
        );
        let mut provider = ProcessProvider::new(executable);
        provider.scenario = scenario.into();
        provider.control_dir = Some(folder.path().into());
        modify(&mut provider);
        Self {
            engine: Engine::new(folder.path().into(), Arc::new(provider)),
            folder,
        }
    }
    fn submit(&self, id: &str) -> sphyrna_contracts::CommandReceipt {
        self.engine.dispatch(Command::SubmitFirstMessage {
            command_id: id.into(),
            text: "First real child-process message".into(),
        })
    }
    fn release(&self, gate: &str) {
        std::fs::write(self.folder.path().join(gate), "release").unwrap();
    }
    async fn wait(&self, predicate: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut subscription = self.engine.subscribe();
        if predicate(&subscription.snapshot) {
            return subscription.snapshot;
        }
        timeout(Duration::from_secs(5), async {
            loop {
                let event = subscription.events.recv().await.unwrap();
                let snapshot = Snapshot {
                    sequence: event.sequence,
                    sessions: event.session.into_iter().collect(),
                    setup: event.setup,
                };
                if predicate(&snapshot) {
                    return snapshot;
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("engine state deadline: {:?}", self.engine.snapshot()))
    }
    async fn partial(&self) -> Snapshot {
        self.wait(|s| s.sessions.first().is_some_and(|s| s.items.len() == 2))
            .await
    }
    async fn terminal(&self) -> Snapshot {
        self.wait(|s| {
            s.sessions
                .first()
                .is_some_and(|s| !s.turns[0].status.is_active())
        })
        .await
    }
}

#[tokio::test]
async fn duplicate_delivery_and_snapshot_handoff_keep_one_ordered_history() {
    let h = Harness::new("success", |_| {});
    let receipt = h.submit("same-command");
    assert!(receipt.accepted);
    assert_eq!(h.submit("same-command"), receipt);
    assert!(!h.submit("second-command").accepted);
    let partial = h.partial().await;
    let item_id = partial.sessions[0].items[1].id.clone();
    let mut handoff = h.engine.subscribe();
    // Do not read the receiver until all remaining provider updates have happened.
    // This deliberately races the snapshot/stream boundary without losing a frame.
    h.release("continue");
    let completed = h.terminal().await;
    let mut reconstructed = handoff.snapshot;
    while reconstructed.sequence < completed.sequence {
        let event = timeout(Duration::from_secs(2), handoff.events.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(event.sequence, reconstructed.sequence + 1);
        reconstructed = Snapshot {
            sequence: event.sequence,
            sessions: event.session.into_iter().collect(),
            setup: event.setup,
        };
    }
    assert_eq!(reconstructed, completed);
    let session = &completed.sessions[0];
    assert_eq!(session.turns.len(), 1);
    assert_eq!(session.items.len(), 2);
    assert_eq!(session.items[1].id, item_id);
    assert_eq!(session.items[1].kind, ItemKind::AssistantMessage);
    assert_eq!(
        session.items[1].text,
        "The fake provider is streaming. Completed through the real engine."
    );
    h.engine.shutdown().await;
    let journal = std::fs::read_to_string(h.folder.path().join("peer.jsonl")).unwrap();
    let starts = journal
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|entry| entry["stage"] == "started")
        .count();
    assert_eq!(starts, 1);
}

#[tokio::test]
async fn completion_racing_stop_wins_once_and_late_output_cannot_reopen_turn() {
    let h = Harness::new("complete-on-stop", |_| {});
    let receipt = h.submit("first");
    h.partial().await;
    let stop = Command::Interrupt {
        command_id: "stop".into(),
        session_id: receipt.session_id.clone().unwrap(),
        turn_id: receipt.turn_id.clone().unwrap(),
    };
    let stopping = h.engine.dispatch(stop.clone());
    assert!(stopping.accepted);
    assert_eq!(h.engine.dispatch(stop), stopping);
    assert_eq!(
        h.engine.snapshot().sessions[0].turns[0].status,
        TurnStatus::Stopping
    );
    h.release("terminal");
    let final_state = h.terminal().await;
    assert_eq!(
        final_state.sessions[0].turns[0].status,
        TurnStatus::Completed
    );
    assert_eq!(
        final_state.sessions[0].items[1].text,
        "The fake provider is streaming."
    );
    assert!(
        h.engine
            .dispatch(Command::Interrupt {
                command_id: "late-stop".into(),
                session_id: receipt.session_id.unwrap(),
                turn_id: receipt.turn_id.unwrap()
            })
            .accepted
    );
    h.engine.shutdown().await;
    assert_eq!(h.engine.snapshot(), final_state);
}

#[tokio::test]
async fn transport_failures_settle_and_preserve_previously_accepted_output() {
    // These faults are hard to select in ordinary UI. Visible reported/exit failures are
    // covered natively; this integration scenario protects adapter normalization.
    for fault in ["spawn", "malformed", "silent", "silent-stop"] {
        let h = Harness::new(fault, |provider| {
            if fault == "silent-stop" {
                provider.scenario = "silent".into();
            }
            if fault == "spawn" {
                provider.executable = provider.executable.with_file_name("missing-provider");
            }
            if fault == "silent" {
                provider.idle_timeout = Duration::from_secs(2);
            }
            provider.interrupt_timeout = Duration::from_millis(200);
        });
        let receipt = h.submit("first");
        assert!(receipt.accepted);
        if fault != "spawn" {
            h.partial().await;
            h.release("continue");
            if fault == "silent-stop" {
                h.engine.dispatch(Command::Interrupt {
                    command_id: "stop".into(),
                    session_id: receipt.session_id.unwrap(),
                    turn_id: receipt.turn_id.unwrap(),
                });
            }
        }
        let failed = h.terminal().await;
        let session = &failed.sessions[0];
        assert_eq!(session.turns[0].status, TurnStatus::Failed, "{fault}");
        let expected = match fault {
            "spawn" => "Could not launch",
            "malformed" => "invalid JSON",
            "silent-stop" => "of Stop",
            _ => "timed out",
        };
        assert!(
            session.turns[0].error.as_ref().unwrap().contains(expected),
            "{fault}"
        );
        if fault != "spawn" {
            assert_eq!(session.items[1].text, "The fake provider is streaming.");
        }
        h.engine.shutdown().await;
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn closed_input_preserves_pending_completion_and_bounds_failure_and_shutdown() {
    for case in ["completion", "exit", "stall", "malformed", "shutdown"] {
        let scenario = format!(
            "closed-input-{}",
            if case == "shutdown" { "stall" } else { case }
        );
        let h = Harness::new(&scenario, |provider| {
            provider.interrupt_timeout = if case == "shutdown" {
                Duration::from_secs(30)
            } else {
                Duration::from_millis(300)
            };
        });
        let receipt = h.submit("first");
        let partial = h.partial().await;
        assert_eq!(
            partial.sessions[0].items[1].text,
            "The fake provider is streaming."
        );
        h.release("continue");

        // Deliberately hold the sole runtime thread. The real peer can write its
        // remaining stdout and close stdin, but the adapter cannot consume it yet.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let journal = loop {
            let journal = std::fs::read_to_string(h.folder.path().join("peer.jsonl")).unwrap();
            let closed = journal
                .lines()
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                .any(|entry| entry["stage"] == "input-closed");
            if closed {
                break journal;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "peer did not close stdin"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(
            h.engine.snapshot(),
            partial,
            "adapter must still be paused at the partial snapshot"
        );
        assert!(
            h.engine
                .dispatch(Command::Interrupt {
                    command_id: "stop".into(),
                    session_id: receipt.session_id.unwrap(),
                    turn_id: receipt.turn_id.unwrap()
                })
                .accepted
        );
        assert_eq!(
            h.engine.snapshot().sessions[0].turns[0].status,
            TurnStatus::Stopping
        );
        if matches!(case, "completion" | "exit" | "malformed") {
            h.release("exit");
        }

        let final_state = if case == "shutdown" {
            h.wait(|s| {
                s.sessions[0].items[1]
                    .text
                    .ends_with(" Completed through the real engine.")
            })
            .await
        } else {
            h.terminal().await
        };
        // Reap before checking the expected outcome, including the pre-fix red run.
        timeout(Duration::from_secs(2), h.engine.shutdown())
            .await
            .expect("shutdown must not wait for the Stop deadline");
        let pid = journal
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .find(|entry| entry["stage"] == "input-closed")
            .unwrap()["pid"]
            .as_u64()
            .unwrap();
        let process = std::process::Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "pid="])
            .output()
            .unwrap();
        assert!(
            matches!(process.status.code(), Some(0 | 1)),
            "ps failed: {:?}",
            process
        );
        assert!(
            process.stdout.is_empty(),
            "provider {pid} survived shutdown"
        );
        println!(
            "closed-input regression: {}",
            serde_json::json!({"case":case,"pid":pid,"childReaped":true,"snapshot":final_state,"peerJournal":journal})
        );
        let turn = &final_state.sessions[0].turns[0];
        match case {
            "completion" => {
                assert_eq!(turn.status, TurnStatus::Completed);
                assert_eq!(turn.error, None);
            }
            "shutdown" => assert_eq!(turn.status, TurnStatus::Stopping),
            _ => {
                assert_eq!(turn.status, TurnStatus::Failed);
                let expected = match case {
                    "exit" => "without a terminal event",
                    "malformed" => "invalid JSON",
                    _ => "of Stop",
                };
                let error = turn.error.as_ref().unwrap();
                assert!(
                    error.contains(expected) && error.contains("Provider interrupt"),
                    "{case}: {error}"
                );
            }
        }
        assert_eq!(
            final_state.sessions[0].items[1].id,
            partial.sessions[0].items[1].id
        );
        assert_eq!(
            final_state.sessions[0].items[1].text,
            "The fake provider is streaming. Completed through the real engine."
        );
    }
}
