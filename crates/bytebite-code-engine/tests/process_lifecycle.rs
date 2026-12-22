use bytebite_code_contracts::{Command, ItemKind, TurnStatus};
use bytebite_code_engine::{Engine, HistorySnapshot as Snapshot};
use bytebite_code_provider_test_support::ProcessProvider;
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
        let executable = std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/debug/bytebite-code-fake-provider")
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
            engine: Engine::open(
                folder.path().into(),
                Arc::new(provider),
                folder.path().join("store"),
            ),
            folder,
        }
    }
    fn submit(&self, id: &str) -> bytebite_code_contracts::CommandReceipt {
        self.engine.dispatch(Command::StartSession {
            command_id: id.into(),
            text: "First real child-process message".into(),
            expected_draft_revision: None,
        })
    }
    fn release(&self, gate: &str) {
        std::fs::write(self.folder.path().join(gate), "release").unwrap();
    }
    async fn wait(&self, predicate: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut subscription = self.engine.subscribe();
        let initial = self.engine.snapshot();
        if predicate(&initial) {
            return initial;
        }
        timeout(Duration::from_secs(5), async {
            loop {
                subscription.events.recv().await.unwrap();
                let snapshot = self.engine.snapshot();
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
    let partial = h.partial().await;
    assert_eq!(partial.sessions.len(), 1);
    let item_id = partial.sessions[0].items[1].id.clone();
    let mut handoff = h.engine.subscribe();
    // Do not read the receiver until all remaining provider updates have happened.
    // This deliberately races the snapshot/stream boundary without losing a frame.
    h.release("continue");
    let completed = h.terminal().await;
    let mut sequence = handoff.snapshot.sequence;
    let detail = h
        .engine
        .detail(receipt.session_id.as_ref().unwrap())
        .unwrap();
    while sequence < completed.sequence {
        let event = timeout(Duration::from_secs(2), handoff.events.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(event.sequence, sequence + 1);
        assert!(event.sequence <= detail.sequence);
        sequence = event.sequence;
    }
    assert_eq!(detail.session, completed.sessions[0]);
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
    // The peer writes its late text after the terminal frame. Shutdown drops
    // every later frame, so checking only after it would pass whether or not
    // late output is ignored. Wait instead until the run has ended: the engine
    // frees the runtime only after ingesting every frame the adapter passed on.
    let session_id = receipt.session_id.clone().unwrap();
    let settled = h
        .wait(|_| {
            !h.engine
                .read_session_control(&session_id)
                .unwrap()
                .runtime_present
        })
        .await;
    let journal = std::fs::read_to_string(h.folder.path().join("peer.jsonl")).unwrap();
    assert!(
        journal.contains("\"stage\":\"finished\""),
        "the peer wrote its late text before the run ended: {journal}"
    );
    let texts: Vec<_> = settled.sessions[0]
        .items
        .iter()
        .map(|item| item.text.as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "First real child-process message",
            "The fake provider is streaming."
        ]
    );
    assert_eq!(settled.sessions, final_state.sessions);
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
    assert_eq!(h.engine.snapshot().sessions, final_state.sessions);
    assert_eq!(
        h.engine.snapshot().sequence,
        settled.sequence,
        "receipt-only commands publish no entity change"
    );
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

#[tokio::test]
async fn sqlite_failure_rolls_back_message_receipt_event_and_start_intent() {
    let h = Harness::new("success", |_| {});
    let db = rusqlite::Connection::open(h.folder.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_effect BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT, 'injected real SQLite failure'); END;").unwrap();
    let receipt = h.submit("failed-write");
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("write failed"));
    assert!(h.engine.snapshot().sessions.is_empty());
    assert!(h.engine.snapshot().storage.unwrap().error.is_some());
    for table in [
        "sessions",
        "paging_positions",
        "paging_turns",
        "paging_items",
        "requests",
        "paging_requests",
        "paging_files",
        "paging_questions",
        "paging_selections",
        "paging_texts",
        "paging_text_tombstones",
        "paging_text_parts",
        "receipts",
    ] {
        let count: u32 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table} escaped the failed transaction");
    }
    assert!(!h.folder.path().join("peer.jsonl").exists());
    h.engine.shutdown().await;
}

fn hold_history_read(h: &Harness) -> rusqlite::Connection {
    let db = rusqlite::Connection::open_with_flags(
        h.folder.path().join("store/history.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    db.execute_batch("BEGIN; SELECT sequence FROM metadata")
        .unwrap();
    db
}

#[tokio::test]
async fn persistent_history_writer_refuses_the_command_without_starting_work() {
    let h = Harness::new("success", |_| {});
    let writer = rusqlite::Connection::open(h.folder.path().join("store/history.sqlite3")).unwrap();
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    let start = std::time::Instant::now();
    let receipt = h.submit("blocked-by-writer");
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(!receipt.accepted);
    writer.execute_batch("ROLLBACK").unwrap();
    let error = h.engine.snapshot().storage.unwrap().error.unwrap();
    assert!(error.contains("database is locked"), "{error}");
    let rows: (u32, u32) = writer
        .query_row(
            "SELECT (SELECT count(*) FROM sessions), (SELECT count(*) FROM receipts WHERE command_id='blocked-by-writer')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(rows, (0, 0));
    h.engine.shutdown().await;
    assert!(!h.folder.path().join("peer.jsonl").exists());
}

#[tokio::test]
async fn recorded_duplicate_receipt_survives_restart_without_starting_again() {
    let h = Harness::new("success", |_| {});
    let receipt = h.submit("durable-duplicate");
    assert!(receipt.accepted);
    h.partial().await;
    // Keep the diagnostic snapshot open through the commit, even past the write timeout.
    let reader = hold_history_read(&h);
    let sequence = || {
        reader
            .query_row("SELECT sequence FROM metadata", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
    };
    let before = sequence();
    h.release("continue");
    let completed = h
        .wait(|s| {
            s.storage.as_ref().unwrap().error.is_some()
                || !s.sessions[0].turns[0].status.is_active()
        })
        .await;
    assert_eq!(completed.storage.as_ref().unwrap().error, None);
    assert_eq!(completed.sessions[0].turns[0].status, TurnStatus::Completed);
    h.engine.shutdown().await;
    let Harness { engine, folder } = h;
    drop(engine);
    let provider = Arc::new(ProcessProvider::new(PathBuf::from("/missing/provider")));
    let restored = Engine::open(
        folder.path().join("missing-workspace"),
        provider,
        folder.path().join("store"),
    );
    // A lingering reader can keep committed pages in the WAL across relaunch.
    assert_eq!(restored.snapshot().storage.unwrap().error, None);
    assert_eq!(sequence(), before);
    reader.execute_batch("ROLLBACK").unwrap();
    assert!(sequence() > before);
    drop(reader);
    assert_eq!(restored.snapshot().sessions, completed.sessions);
    assert_eq!(
        restored.dispatch(Command::StartSession {
            command_id: "durable-duplicate".into(),
            text: "different retry payload".into(),
            expected_draft_revision: None,
        }),
        receipt
    );
    let journal = std::fs::read_to_string(folder.path().join("peer.jsonl")).unwrap();
    assert_eq!(
        journal
            .lines()
            .filter(|line| line.contains("\"stage\":\"started\""))
            .count(),
        1
    );
    restored.shutdown().await;
}

#[tokio::test]
async fn sqlite_completed_item_failure_withholds_saved_success_and_recovers_last_commit() {
    let h = Harness::new("success", |_| {});
    assert!(h.submit("provider-write-fault").accepted);
    h.partial().await;
    let db = rusqlite::Connection::open(h.folder.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_completion BEFORE UPDATE ON paging_items WHEN NEW.completed=1 BEGIN SELECT RAISE(ABORT, 'completed Item transaction failure'); END;").unwrap();
    let mut subscription = h.engine.subscribe();
    h.release("continue");
    timeout(Duration::from_secs(5), async {
        loop {
            let event = subscription.events.recv().await.unwrap();
            assert!(
                !matches!(&event.update, bytebite_code_contracts::EngineUpdate::ItemChanged { item, .. } if item.completed),
                "unsaved completion was published"
            );
            if matches!(event.update, bytebite_code_contracts::EngineUpdate::StorageChanged { storage } if storage.error.is_some()) {
                break;
            }
        }
    })
    .await
    .unwrap();
    let payload: String = db
        .query_row(
            r#"SELECT header FROM paging_items WHERE kind='"assistantMessage"'"#,
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!payload.contains("Completed through"));
    let saved: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(
        h.engine.snapshot().sessions[0].turns[0].status,
        TurnStatus::Working
    );
    assert_eq!(saved["text"]["preview"], "");
    assert_eq!(saved["text"]["byteLength"], "0");
    h.engine.shutdown().await;
    db.execute_batch("DROP TRIGGER reject_completion").unwrap();
    drop(db);
    let Harness { engine, folder } = h;
    drop(engine);
    let restored = Engine::open(
        folder.path().into(),
        Arc::new(ProcessProvider::new(PathBuf::from("/missing/provider"))),
        folder.path().join("store"),
    );
    assert_eq!(
        restored.snapshot().sessions[0].turns[0].status,
        TurnStatus::Interrupted
    );
    assert!(restored.snapshot().sessions[0].items[1].text.is_empty());
    restored.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn persisted_session_rejects_redirected_workspace() {
    use bytebite_code_contracts::WorkspaceChangesData;
    use std::{fs, os::unix::fs::symlink, process::Command as ProcessCommand};

    let h = Harness::new("success", |_| {});
    let receipt = h.submit("workspace-binding");
    assert!(receipt.accepted);
    h.partial().await;
    h.release("continue");
    h.terminal().await;
    h.engine.shutdown().await;
    let Harness { engine, folder } = h;
    let saved = bytebite_code_contracts::path_spelling::canonical(folder.path()).unwrap();
    drop(engine);
    let parent = tempfile::tempdir().unwrap();
    let moved = parent.path().join("saved");
    fs::rename(&saved, &moved).unwrap();
    let other = parent.path().join("other");
    fs::create_dir(&other).unwrap();
    assert!(
        ProcessCommand::new("git")
            .args(["init", "-q"])
            .current_dir(&other)
            .status()
            .unwrap()
            .success()
    );
    fs::write(other.join("other.txt"), "other repository\n").unwrap();
    symlink(&other, &saved).unwrap();
    let restored = Engine::open(
        moved.clone(),
        Arc::new(ProcessProvider::new(PathBuf::from("/missing/provider"))),
        moved.join("store"),
    );
    let session_id = receipt.session_id.as_deref().unwrap();
    assert!(
        restored
            .snapshot()
            .sessions
            .iter()
            .any(|session| session.summary().id == session_id)
    );
    let result = restored.read_workspace_changes(session_id).unwrap();
    assert!(matches!(
        result.data,
        WorkspaceChangesData::Unavailable { .. }
    ));
    restored.shutdown().await;
    fs::remove_file(&saved).unwrap();
}

/// Panics after its accepted output unless the message says otherwise; with
/// "stop first" it panics only once Stop reaches it.
struct PanickingProvider;

#[async_trait::async_trait]
impl bytebite_code_provider::Provider for PanickingProvider {
    fn for_turn(&self) -> Arc<dyn bytebite_code_provider::Provider> {
        Arc::new(Self)
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Panicking provider".into(),
            requires_setup: false,
            runtime_mode: "test".into(),
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                interrupt: true,
                continuation: true,
                ..Default::default()
            },
        }
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, mut controls, events| async move {
                    use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
                    if request.conversation_reference.is_none() {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: "conversation".into(),
                        });
                    }
                    let _ = events.send(ProviderEvent::ItemUpdated {
                        completed: true,
                        reference: format!("reply:{}", request.text),
                        item_kind: ItemKind::AssistantMessage,
                        text: "Accepted before the failure.".into(),
                        work: None,
                    });
                    match request.text.as_str() {
                        "complete" => {
                            let _ = events.send(ProviderEvent::Terminal {
                                outcome: Outcome::Completed,
                            });
                            Ok(())
                        }
                        "stop first" => {
                            while !matches!(
                                controls.recv().await,
                                Some(bytebite_code_provider::ProviderControl::Interrupt) | None
                            ) {}
                            panic!("controlled provider panic after Stop");
                        }
                        _ => {
                            panic!("controlled provider panic");
                        }
                    }
                },
            ),
        )
    }
}

#[tokio::test]
async fn a_panicking_provider_task_settles_once_and_releases_the_session() {
    let folder = TempDir::new().unwrap();
    let engine = Engine::open(
        folder.path().into(),
        Arc::new(PanickingProvider),
        folder.path().join("store"),
    );
    let settled = |session: &str| {
        let control = engine.read_session_control(session).unwrap();
        !control.runtime_present && !control.latest_turn.unwrap().status.is_active()
    };
    let wait = |session: String| {
        let settled = &settled;
        async move {
            timeout(Duration::from_secs(5), async {
                while !settled(&session) {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("the Turn settled and released its runtime")
        }
    };

    let first = engine.dispatch(Command::StartSession {
        command_id: "panic".into(),
        text: "panic".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{first:?}");
    let session = first.session_id.unwrap();
    wait(session.clone()).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns[0].status, TurnStatus::Failed);
    assert!(
        detail.turns[0]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("stopped unexpectedly")),
        "{:?}",
        detail.turns[0].error
    );
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(
        detail.provider_conversation_reference.as_deref(),
        Some("conversation")
    );
    // Output accepted before the panic stays.
    assert!(
        detail
            .items
            .iter()
            .any(|item| item.text == "Accepted before the failure.")
    );
    // An empty queue is not left paused by the failure.
    assert!(!detail.queue.paused, "{:?}", detail.queue);

    // Stop reaching a provider that then panics still ends Stopping.
    let second = engine.dispatch(Command::SendMessage {
        command_id: "stop-first".into(),
        session_id: session.clone(),
        text: "stop first".into(),
    });
    assert!(second.accepted, "{second:?}");
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: session.clone(),
                turn_id: second.turn_id.unwrap(),
            })
            .accepted
    );
    wait(session.clone()).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns[1].status, TurnStatus::Failed);

    // The workspace and Session are free for the next message.
    let third = engine.dispatch(Command::SendMessage {
        command_id: "complete".into(),
        session_id: session.clone(),
        text: "complete".into(),
    });
    assert!(third.accepted, "{third:?}");
    wait(session.clone()).await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns[2].status, TurnStatus::Completed);
    assert_eq!(
        detail
            .turns
            .iter()
            .filter(|turn| turn.settled_at_ms.is_some())
            .count(),
        3
    );
    engine.shutdown().await;
    drop(engine);
    let reopened = Engine::open(
        folder.path().into(),
        Arc::new(PanickingProvider),
        folder.path().join("store"),
    );
    let saved = reopened.detail(&session).unwrap().session;
    assert!(
        saved
            .items
            .iter()
            .any(|item| item.turn_id == saved.turns[0].id
                && item.completed
                && item.text == "Accepted before the failure.")
    );
    reopened.shutdown().await;
}
