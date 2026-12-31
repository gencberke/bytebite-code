//! Session archive, restore and the inactivity sweep against a real store (GEN-45).
use super::*;
use async_trait::async_trait;
use tokio::time::{Duration, sleep, timeout};

const DAY: f64 = 86_400_000.0;
const WORKING: &str =
    "This session has a working turn. Stop it or wait for it to finish, then archive.";

/// Completes each Turn at once, except one whose message starts with "hold":
/// that one works until it is stopped, and one that starts with "limit": that
/// one ends at a usage limit that resets in three days.
#[derive(Clone)]
struct Peer;
#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Archive test provider".into(),
            requires_setup: false,
            runtime_mode: "scripted".into(),
            capabilities: ProviderCapabilities {
                attachments: true,
                continuation: true,
                interrupt: true,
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
                    if request.text.starts_with("hold") {
                        let _ = controls.recv().await;
                    } else if request.text.starts_with("limit") {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: "limited conversation".into(),
                        });
                        let _ = events.send(ProviderEvent::Terminal {
                            outcome: Outcome::Failed {
                                message: "You've hit your usage limit.".into(),
                                detail: None,
                                limit: Some(TurnLimit {
                                    resets_at_ms: Some(now() + 3.0 * DAY),
                                }),
                            },
                        });
                    } else {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: format!("conversation-{}", request.text),
                        });
                        let _ = events.send(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        });
                    }
                    Ok(())
                },
            ),
        )
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    workspace: PathBuf,
    store: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        std::fs::create_dir(&workspace).unwrap();
        let workspace = workspace.canonicalize().unwrap();
        let store = dir.path().join("store");
        Self {
            _dir: dir,
            workspace,
            store,
        }
    }
    fn open(&self) -> Engine {
        Engine::open(self.workspace.clone(), Arc::new(Peer), self.store.clone())
    }
}

async fn wait_for(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("condition within the deadline");
}

/// Startup recovery has settled, as after the host starts provider checks.
async fn ready(engine: &Engine) {
    engine.start_provider_checks();
    wait_for(|| engine.0.state.lock().unwrap().restart_ready).await;
}

fn age(engine: &Engine, offset_ms: f64) {
    engine.0.state.lock().unwrap().archive_clock_offset_ms = offset_ms;
}

async fn start(engine: &Engine, command_id: &str, text: &str) -> (String, String) {
    let started = engine.dispatch(Command::StartSession {
        command_id: command_id.into(),
        text: text.into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    if !text.starts_with("hold") {
        settled(engine, &session).await;
    }
    (session, started.turn_id.unwrap())
}

async fn settled(engine: &Engine, session: &str) {
    wait_for(|| {
        let state = engine.0.state.lock().unwrap();
        !state.has_runtime(session)
            && state
                .sessions
                .get(session)
                .is_some_and(|session| !session.summary.latest_turn_status.is_active())
    })
    .await;
}

fn archive(command_id: &str, session: &str) -> Command {
    Command::ArchiveSession {
        command_id: command_id.into(),
        session_id: session.into(),
    }
}

fn restore(command_id: &str, session: &str) -> Command {
    Command::RestoreSession {
        command_id: command_id.into(),
        session_id: session.into(),
    }
}

fn inactivity(command_id: &str, days: Option<u32>) -> Command {
    Command::SetInactivityArchive {
        command_id: command_id.into(),
        days,
    }
}

fn send(command_id: &str, session: &str, text: &str) -> Command {
    Command::SendMessage {
        command_id: command_id.into(),
        session_id: session.into(),
        text: text.into(),
    }
}

fn active(engine: &Engine) -> Vec<String> {
    engine
        .subscribe()
        .snapshot
        .sessions
        .into_iter()
        .map(|session| session.id)
        .collect()
}

fn archived(engine: &Engine) -> Vec<(String, ArchiveReason)> {
    engine
        .read_archived_sessions(ArchivedSessionQuery {
            cursor: None,
            limit: None,
        })
        .unwrap()
        .sessions
        .into_iter()
        .map(|row| (row.session_id, row.reason))
        .collect()
}

fn displayed_archive(engine: &Engine) -> LocalTarget {
    let page = engine
        .read_local_archived_sessions(ArchivedSessionQuery {
            cursor: None,
            limit: Some(1),
        })
        .unwrap();
    page.sessions[0].restore_target()
}

fn saved_reason(engine: &Engine, session: &str) -> Option<String> {
    let state = engine.0.state.lock().unwrap();
    state
        .store
        .as_ref()
        .unwrap()
        .connection
        .query_row(
            "SELECT json_extract(payload,'$.archive.reason') FROM sessions WHERE id=?1",
            [session],
            |row| row.get(0),
        )
        .unwrap()
}

fn drain(events: &mut broadcast::Receiver<EngineEvent>) -> Vec<EngineUpdate> {
    let mut updates = Vec::new();
    while let Ok(event) = events.try_recv() {
        updates.push(event.update);
    }
    updates
}

fn archive_sequence(events: &mut broadcast::Receiver<EngineEvent>, session: &str) -> u32 {
    let event = events.try_recv().unwrap();
    assert!(matches!(
        event.update,
        EngineUpdate::SessionArchived { session_id } if session_id == session
    ));
    event.sequence
}

#[tokio::test]
async fn local_archive_and_undo_are_bound_to_the_session_and_epoch() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let (first, _) = start(&engine, "start-first", "first").await;
    let (second, _) = start(&engine, "start-second", "second").await;
    let Subscription {
        snapshot,
        mut events,
    } = engine.subscribe();
    let epoch = &snapshot.epoch;
    let target = LocalTarget::archive(epoch, &first, snapshot.sequence);
    let stale = LocalTarget::archive("old-epoch", &first, snapshot.sequence);
    let refused = engine.dispatch_current(archive("old", &first), &stale);
    assert!(!refused.accepted, "{refused:?}");
    let refused = engine.dispatch_current(archive("wrong", &second), &target);
    assert!(!refused.accepted, "{refused:?}");

    let receipt = engine.dispatch_current(archive("first", &first), &target);
    assert!(receipt.accepted, "{receipt:?}");
    let sequence = archive_sequence(&mut events, &first);
    let undo = LocalTarget::undo_archive(epoch, &first, sequence);
    let stale = LocalTarget::undo_archive("old-epoch", &first, sequence);
    let refused = engine.dispatch_current(restore("old-undo", &first), &stale);
    assert!(!refused.accepted, "{refused:?}");

    // A different Session's archive neither consumes nor inherits this Undo.
    assert!(engine.dispatch(archive("second", &second)).accepted);
    let refused = engine.dispatch_current(restore("wrong-undo", &second), &undo);
    assert!(!refused.accepted, "{refused:?}");
    let receipt = engine.dispatch_current(restore("undo", &first), &undo);
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(active(&engine), vec![first]);
    assert_eq!(archived(&engine), vec![(second, ArchiveReason::Manual)]);
    engine.shutdown().await;
}

#[tokio::test]
async fn stale_local_actions_cannot_claim_or_undo_another_archive() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let (id, _) = start(&engine, "start", "first").await;
    let Subscription {
        snapshot,
        mut events,
    } = engine.subscribe();
    let epoch = &snapshot.epoch;
    let pending = LocalTarget::archive(epoch, &id, snapshot.sequence);
    assert!(engine.dispatch(archive("other", &id)).accepted);
    let first = archive_sequence(&mut events, &id);
    let undo = LocalTarget::undo_archive(epoch, &id, first);
    let displayed = displayed_archive(&engine);
    let first_at = engine.0.state.lock().unwrap().sessions[&id]
        .summary
        .archive
        .unwrap()
        .archived_at_ms;
    let late = engine.dispatch_current(archive("late", &id), &pending);
    assert!(!late.accepted, "{late:?}");

    assert!(engine.dispatch(restore("restore", &id)).accepted);
    let restored = events.try_recv().unwrap();
    assert!(matches!(
        restored.update,
        EngineUpdate::SessionChanged { .. }
    ));
    let retry = engine.dispatch_current(archive("retry", &id), &pending);
    assert!(!retry.accepted, "{retry:?}");
    let fresh = LocalTarget::archive(epoch, &id, restored.sequence);
    let receipt = engine.dispatch_current(archive("again", &id), &fresh);
    assert!(receipt.accepted, "{receipt:?}");
    let second = archive_sequence(&mut events, &id);
    // Model two archives in the same millisecond without relying on test speed.
    {
        let mut state = engine.0.state.lock().unwrap();
        let row = &mut state.sessions.get_mut(&id).unwrap().summary;
        row.archive.as_mut().unwrap().archived_at_ms = first_at;
    }
    let late = engine.dispatch_current(restore("late-restore", &id), &displayed);
    assert!(!late.accepted, "{late:?}");
    let late = engine.dispatch_current(restore("late-undo", &id), &undo);
    assert!(!late.accepted, "{late:?}");
    assert_eq!(saved_reason(&engine, &id).as_deref(), Some("manual"));
    assert!(drain(&mut events).is_empty());
    let fresh = LocalTarget::undo_archive(epoch, &id, second);
    let receipt = engine.dispatch_current(restore("undo", &id), &fresh);
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(active(&engine), vec![id]);
    engine.shutdown().await;
}

#[tokio::test]
async fn manual_archive_and_restore_are_durable_idempotent_and_refuse_hidden_work() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let (first, _) = start(&engine, "start-first", "first").await;
    let (second, _) = start(&engine, "start-second", "second").await;
    let mut events = engine.subscribe().events;

    let command = archive("archive-first", &first);
    let receipt = engine.dispatch(command.clone());
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(receipt.session_id.as_deref(), Some(first.as_str()));
    assert_eq!(engine.dispatch(command.clone()), receipt);
    // The Session leaves the active lists only as an archive, once it is saved.
    assert_eq!(
        drain(&mut events),
        vec![EngineUpdate::SessionArchived {
            session_id: first.clone()
        }]
    );
    assert_eq!(saved_reason(&engine, &first).as_deref(), Some("manual"));
    assert_eq!(active(&engine), vec![second.clone()]);
    assert_eq!(
        archived(&engine),
        vec![(first.clone(), ArchiveReason::Manual)]
    );
    // History stays readable.
    let history = engine
        .read_session_history(&first, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(history.entries.len(), 1);

    // No hidden work: sending, queueing and changing it are refused.
    let refused = engine.dispatch(send("send-archived", &first, "hidden"));
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some(session_archive::ARCHIVED_SEND)
    );
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue-archived".into(),
        session_id: first.clone(),
        text: "hidden".into(),
        model_selection: engine.detail(&first).unwrap().session.turns[0]
            .model_selection
            .clone(),
    });
    assert_eq!(
        queued.error.as_deref(),
        Some(session_archive::ARCHIVED_SEND)
    );
    let renamed = engine.dispatch(Command::RenameSession {
        command_id: "rename-archived".into(),
        session_id: first.clone(),
        title: "Renamed".into(),
    });
    assert!(!renamed.accepted);
    assert_eq!(engine.detail(&first).unwrap().session.turns.len(), 1);
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open();
    assert_eq!(active(&engine), vec![second.clone()]);
    assert_eq!(
        archived(&engine),
        vec![(first.clone(), ArchiveReason::Manual)]
    );
    assert_eq!(engine.dispatch(command), receipt);
    assert!(engine.dispatch(archive("archive-again", &first)).accepted);
    assert_eq!(archived(&engine).len(), 1);

    let mut events = engine.subscribe().events;
    let command = restore("restore-first", &first);
    let restored = engine.dispatch_current(command.clone(), &displayed_archive(&engine));
    assert!(restored.accepted, "{restored:?}");
    assert_eq!(engine.dispatch(command), restored);
    let updates = drain(&mut events);
    assert!(matches!(
        updates.as_slice(),
        [EngineUpdate::SessionChanged { session }]
            if session.id == first && session.archive.is_none() && session.restored_at_ms.is_some()
    ));
    // The original Session returns in its place, with its pin and history.
    assert_eq!(active(&engine), vec![second.clone(), first.clone()]);
    assert!(archived(&engine).is_empty());
    assert!(engine.dispatch(restore("restore-active", &second)).accepted);
    let sent = engine.dispatch(send("send-restored", &first, "after restore"));
    assert!(sent.accepted, "{sent:?}");
    settled(&engine, &first).await;
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open();
    assert_eq!(active(&engine), vec![second, first.clone()]);
    let saved = engine.detail(&first).unwrap().session;
    assert_eq!(saved.turns.len(), 2);
    engine.shutdown().await;
}

#[tokio::test]
async fn archive_refuses_with_the_blocker_and_never_interrupts_work() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let (session, turn) = start(&engine, "start", "hold on").await;

    let working = engine.dispatch(archive("archive-working", &session));
    assert!(!working.accepted);
    assert_eq!(working.error.as_deref(), Some(WORKING));
    assert_eq!(active(&engine), vec![session.clone()]);
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[0].status,
        TurnStatus::Working
    );

    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Approval {
            reference: "approval".into(),
            item_reference: "item".into(),
            title: "Approval".into(),
            subject: "command".into(),
            is_command: true,
            reason: "reason".into(),
            scope: "once".into(),
            details: String::new(),
            options: vec![],
        },
    );
    let request = engine.dispatch(archive("archive-request", &session));
    assert_eq!(
        request.error.as_deref(),
        Some("This session is waiting for your answer. Answer it, then archive.")
    );

    let selection = engine.detail(&session).unwrap().session.turns[0]
        .model_selection
        .clone();
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue".into(),
        session_id: session.clone(),
        text: "later".into(),
        model_selection: selection,
    });
    assert!(queued.accepted, "{queued:?}");
    let stop = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(stop.accepted, "{stop:?}");
    settled(&engine, &session).await;
    let held = engine.dispatch(archive("archive-queued", &session));
    assert_eq!(
        held.error.as_deref(),
        Some("This session has queued messages. Send or remove them, then archive.")
    );
    // A deletion in progress is checked last, after every kind of pending work.
    let blocker_while_deleting = |engine: &Engine| {
        let mut state = engine.0.state.lock().unwrap();
        state.deleting_sessions.insert(session.clone());
        let blocker = state.archive_blocker(&session);
        state.deleting_sessions.remove(&session);
        blocker
    };
    assert_eq!(
        blocker_while_deleting(&engine).as_deref(),
        Some("This session has queued messages. Send or remove them, then archive.")
    );
    let message_id = engine.detail(&session).unwrap().session.queue.entries[0]
        .id
        .clone();
    assert!(
        engine
            .dispatch(Command::RemoveQueuedMessage {
                command_id: "remove".into(),
                session_id: session.clone(),
                message_id,
            })
            .accepted
    );
    assert_eq!(
        blocker_while_deleting(&engine).as_deref(),
        Some("This session is being deleted.")
    );
    // A refusal saved under its command id stays a refusal; a new attempt archives.
    assert_eq!(
        engine.dispatch(archive("archive-working", &session)),
        working
    );
    assert!(engine.dispatch(archive("archive-quiet", &session)).accepted);
    assert!(active(&engine).is_empty());
    engine.shutdown().await;
}

#[tokio::test]
async fn inactivity_sweep_skips_pinned_and_busy_sessions_and_restore_resets_the_anchor() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    ready(&engine).await;
    let (idle, _) = start(&engine, "start-idle", "idle").await;
    let (pinned, _) = start(&engine, "start-pinned", "pinned").await;
    assert!(
        engine
            .dispatch(Command::PinSession {
                command_id: "pin".into(),
                session_id: pinned.clone(),
                pinned: true,
            })
            .accepted
    );
    let (busy, busy_turn) = start(&engine, "start-busy", "hold busy").await;
    // Off by default: eight days of inactivity archive nothing.
    age(&engine, 8.0 * DAY);
    assert!(engine.read_settings().unwrap().settings.is_empty());
    assert!(engine.dispatch(inactivity("other", None)).accepted);
    assert_eq!(active(&engine).len(), 3);

    // Turning it on sweeps at once.
    let mut events = engine.subscribe().events;
    assert!(engine.dispatch(inactivity("seven-days", Some(7))).accepted);
    assert_eq!(
        archived(&engine),
        vec![(idle.clone(), ArchiveReason::Inactivity)]
    );
    assert_eq!(active(&engine), vec![busy.clone(), pinned.clone()]);
    assert!(drain(&mut events).contains(&EngineUpdate::SessionArchived {
        session_id: idle.clone()
    }));
    assert_eq!(saved_reason(&engine, &idle).as_deref(), Some("inactivity"));

    // A restore counts as activity: the same old activity does not archive it again.
    assert!(engine.dispatch(restore("restore", &idle)).accepted);
    assert!(engine.dispatch(inactivity("six-days", Some(6))).accepted);
    assert!(active(&engine).contains(&idle));
    age(&engine, 8.0 * DAY + 6.0 * DAY + 60_000.0);
    assert!(
        engine
            .dispatch(inactivity("six-days-again", Some(7)))
            .accepted
    );
    assert!(active(&engine).contains(&idle));
    age(&engine, 8.0 * DAY + 7.0 * DAY + 60_000.0);
    assert!(engine.dispatch(inactivity("seven-again", Some(6))).accepted);
    assert_eq!(
        archived(&engine),
        vec![(idle.clone(), ArchiveReason::Inactivity)]
    );
    assert_eq!(active(&engine), vec![busy.clone(), pinned]);
    assert_eq!(
        engine.detail(&busy).unwrap().session.turns[0].status,
        TurnStatus::Working
    );

    for (id, days) in [("zero", Some(0)), ("too-many", Some(91))] {
        let refused = engine.dispatch(inactivity(id, days));
        assert_eq!(
            refused.error.as_deref(),
            Some("Choose a whole number of days from 1 to 90")
        );
    }
    let text = engine.dispatch(Command::SaveSetting {
        command_id: "text-days".into(),
        setting: Setting {
            key: INACTIVITY_ARCHIVE_SETTING_KEY.into(),
            value: "7".into(),
        },
    });
    assert!(!text.accepted);
    assert!(engine.dispatch(inactivity("off", None)).accepted);
    assert!(
        !engine
            .read_settings()
            .unwrap()
            .settings
            .iter()
            .any(|setting| setting.key == INACTIVITY_ARCHIVE_SETTING_KEY)
    );
    engine.dispatch(Command::Interrupt {
        command_id: "stop-busy".into(),
        session_id: busy.clone(),
        turn_id: busy_turn,
    });
    settled(&engine, &busy).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn a_missed_sweep_catches_up_at_startup_and_a_due_session_archives_on_time() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    ready(&engine).await;
    let (missed, _) = start(&engine, "start-missed", "missed").await;
    assert!(engine.dispatch(inactivity("one-day", Some(1))).accepted);
    assert!(archived(&engine).is_empty());
    engine.shutdown().await;
    drop(engine);

    // The application was closed while the Session came due.
    let engine = fixture.open();
    age(&engine, 2.0 * DAY);
    assert_eq!(active(&engine), vec![missed.clone()]);
    ready(&engine).await;
    assert_eq!(archived(&engine), vec![(missed, ArchiveReason::Inactivity)]);

    // The next Session comes due a moment from now and is archived then.
    age(&engine, 0.0);
    let (due, _) = start(&engine, "start-due", "due").await;
    {
        let mut state = engine.0.state.lock().unwrap();
        let summary = &state.sessions[&due].summary;
        let anchor = summary.last_activity_at_ms.max(summary.created_at_ms);
        state.archive_clock_offset_ms = anchor + DAY - now() - 300.0;
    }
    assert!(engine.dispatch(inactivity("two-days", Some(2))).accepted);
    assert!(
        engine
            .dispatch(inactivity("one-day-again", Some(1)))
            .accepted
    );
    assert!(active(&engine).contains(&due));
    wait_for(|| !active(&engine).contains(&due)).await;
    assert_eq!(saved_reason(&engine, &due).as_deref(), Some("inactivity"));
    engine.shutdown().await;
}

#[tokio::test]
async fn archived_list_pages_newest_archived_first_with_its_project() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let mut sessions = Vec::new();
    for name in ["one", "two", "three"] {
        sessions.push(start(&engine, name, name).await.0);
    }
    let project = engine.dispatch(Command::PromoteFolder {
        command_id: "promote".into(),
        folder: fixture.workspace.to_string_lossy().into(),
    });
    assert!(project.accepted, "{project:?}");
    // Archived in the order two, three, one.
    for (offset, index) in [(1_000.0, 1), (2_000.0, 2), (3_000.0, 0)] {
        age(&engine, offset);
        assert!(
            engine
                .dispatch(archive(&format!("archive-{index}"), &sessions[index]))
                .accepted
        );
    }
    let first = engine
        .read_archived_sessions(ArchivedSessionQuery {
            cursor: None,
            limit: Some(2),
        })
        .unwrap();
    let ids: Vec<_> = first
        .sessions
        .iter()
        .map(|row| row.session_id.clone())
        .collect();
    assert_eq!(ids, vec![sessions[0].clone(), sessions[2].clone()]);
    assert_eq!(first.sessions[0].title, "one");
    assert_eq!(
        first.sessions[0].provider_conversation_reference.as_deref(),
        Some("conversation-one")
    );
    assert_eq!(first.sessions[0].project_name.as_deref(), Some("workspace"));
    assert_eq!(first.sessions[0].project_id, project.project_id);
    assert!(first.sessions[0].archived_at_ms > first.sessions[1].archived_at_ms);
    let second = engine
        .read_archived_sessions(ArchivedSessionQuery {
            cursor: first.next_cursor.clone(),
            limit: Some(2),
        })
        .unwrap();
    let ids: Vec<_> = second
        .sessions
        .iter()
        .map(|row| row.session_id.clone())
        .collect();
    assert_eq!(ids, vec![sessions[1].clone()]);
    assert_eq!(second.next_cursor, None);
    assert!(
        engine
            .read_archived_sessions(ArchivedSessionQuery {
                cursor: Some("not a cursor".into()),
                limit: None,
            })
            .is_err()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn schema_eleven_stores_migrate_with_every_session_unarchived() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let (session, _) = start(&engine, "start", "saved").await;
    engine.shutdown().await;
    drop(engine);
    let path = fixture.store.join("history.sqlite3");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA user_version=11;").unwrap();
    let payload: String = db
        .query_row("SELECT payload FROM sessions", [], |row| row.get(0))
        .unwrap();
    assert!(!payload.contains("archive"));
    drop(db);

    let engine = fixture.open();
    assert_eq!(active(&engine), vec![session]);
    assert!(archived(&engine).is_empty());
    let version: u32 = engine
        .0
        .state
        .lock()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 17);
    engine.shutdown().await;
}

#[tokio::test]
async fn archiving_an_archived_session_keeps_it_selected_for_reading() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let (session, _) = start(&engine, "start", "read me").await;
    let selected = |engine: &Engine| engine.0.state.lock().unwrap().selected_session.clone();
    let select = Command::SelectSession {
        command_id: "select".into(),
        session_id: Some(session.clone()),
    };
    assert!(engine.dispatch(select).accepted);
    assert!(engine.dispatch(archive("archive", &session)).accepted);
    // The committed archive leaves the selection, as delete does.
    assert_eq!(selected(&engine), None);

    let read = Command::SelectSession {
        command_id: "select-archived".into(),
        session_id: Some(session.clone()),
    };
    assert!(engine.dispatch(read).accepted);
    assert_eq!(selected(&engine).as_deref(), Some(session.as_str()));
    let mut events = engine.subscribe().events;
    let again = engine.dispatch(archive("archive-again", &session));
    assert!(again.accepted, "{again:?}");
    // Accepted without a change: still open for reading, nothing published.
    assert_eq!(selected(&engine).as_deref(), Some(session.as_str()));
    assert!(drain(&mut events).is_empty());
    engine.shutdown().await;
}

/// Keeps a reusable runtime whose first Turn completes and leaves a
/// background task running.
#[derive(Clone)]
struct Tasking;
#[async_trait]
impl Provider for Tasking {
    fn caps_quiet_runtimes(&self) -> bool {
        true
    }
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn runtime_reuse_key(
        &self,
        _: &RuntimeLaunch,
    ) -> Option<bytebite_code_provider::execution::RuntimeReuseKey> {
        Some(bytebite_code_provider::execution::RuntimeReuseKey::default())
    }
    async fn open_runtime(
        &self,
        _: RuntimeLaunch,
        events: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        let _ = events.send(ProviderEvent::ConversationConfirmed {
            reference: "tasking conversation".into(),
        });
        Ok(Box::new(TaskingRuntime))
    }
}

struct TaskingRuntime;
#[async_trait]
impl bytebite_code_provider::ProviderRuntime for TaskingRuntime {
    async fn send_turn(
        &mut self,
        _: bytebite_code_provider::TurnRequest,
        _: &mut tokio::sync::mpsc::UnboundedReceiver<bytebite_code_provider::ProviderControl>,
        events: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<bytebite_code_provider::TurnEnd>, String> {
        use bytebite_code_provider::background_task::{BackgroundEvent, DescribedTask};
        let _ = events.send(ProviderEvent::BackgroundTask {
            event: BackgroundEvent::Observed(DescribedTask {
                id: "job".into(),
                item_reference: None,
                kind: bytebite_code_contracts::BackgroundTaskKind::Command,
                label: "job".into(),
                output_while_running: true,
            }),
        });
        Ok(Some(Outcome::Completed.into()))
    }
    async fn wait_for_exit(&mut self) -> String {
        std::future::pending().await
    }
    async fn close(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

#[tokio::test]
async fn a_live_background_task_refuses_archive() {
    let fixture = Fixture::new();
    let engine = Engine::open(
        fixture.workspace.clone(),
        Arc::new(Tasking),
        fixture.store.clone(),
    );
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "start a background task".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    wait_for(|| {
        let state = engine.0.state.lock().unwrap();
        state.task_pinned(&session)
            && !state.sessions[&session]
                .summary
                .latest_turn_status
                .is_active()
            && state.runtime_turn(&session).is_none()
    })
    .await;
    let refused = engine.dispatch(archive("archive-task", &session));
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some(
            "This session has background tasks running. Stop them or wait for them to finish, then archive."
        )
    );
    assert_eq!(active(&engine), vec![session]);
    engine.shutdown().await;
}

/// Confirms its conversation and works until stopped, so a crash leaves an
/// interrupted Turn the engine offers to continue.
#[derive(Clone)]
struct Recoverable;
#[async_trait]
impl Provider for Recoverable {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Recoverable peer".into(),
            runtime_mode: "test".into(),
            requires_setup: false,
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                continuation: true,
                interrupt: true,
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
                    if request.conversation_reference.is_none() {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: "recoverable conversation".into(),
                        });
                    }
                    let _ = events.send(ProviderEvent::Text {
                        text: "provider started work".into(),
                    });
                    while let Some(control) = controls.recv().await {
                        if matches!(control, bytebite_code_provider::ProviderControl::Shutdown) {
                            break;
                        }
                    }
                    Ok(())
                },
            ),
        )
    }
}

/// Waits without advancing paused time, so a countdown does not run out.
async fn yield_until(mut ready: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !ready() {
        assert!(
            std::time::Instant::now() < deadline,
            "condition did not become true"
        );
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn an_armed_automatic_continuation_refuses_archive_until_cancelled() {
    let fixture = Fixture::new();
    let open = || {
        Engine::open(
            fixture.workspace.clone(),
            Arc::new(Recoverable),
            fixture.store.clone(),
        )
    };
    let engine = open();
    let automatic = engine.dispatch(Command::SaveSetting {
        command_id: "automatic".into(),
        setting: Setting {
            key: restart_continuation::SETTING.into(),
            value: true.into(),
        },
    });
    assert!(automatic.accepted, "{automatic:?}");
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "interrupted".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    let turn = started.turn_id.unwrap();
    yield_until(|| {
        let detail = engine.detail(&session).unwrap().session;
        detail.provider_conversation_reference.is_some() && detail.items.len() >= 2
    })
    .await;
    // The application ends without its awaited shutdown.
    drop(engine);

    let engine = open();
    engine.start_provider_checks();
    yield_until(|| {
        engine
            .read_session_control(&session)
            .unwrap()
            .restart_continuation
            .is_some_and(|offer| offer.auto_continue_at.is_some())
    })
    .await;
    let refused = engine.dispatch(archive("archive-armed", &session));
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some(
            "This session is about to continue its interrupted turn. Cancel the continuation, then archive."
        )
    );
    let cancelled = engine.dispatch(Command::CancelRestartContinuation {
        command_id: "cancel".into(),
        session_id: session.clone(),
        turn_id: turn,
    });
    assert!(cancelled.accepted, "{cancelled:?}");
    let archived = engine.dispatch(archive("archive-cancelled", &session));
    assert!(archived.accepted, "{archived:?}");
    assert!(active(&engine).is_empty());
    engine.shutdown().await;
}

#[tokio::test]
async fn an_armed_usage_limit_resume_refuses_archive_and_the_sweep_skips_it() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    ready(&engine).await;
    let automatic = engine.dispatch(Command::SaveSetting {
        command_id: "auto-resume".into(),
        setting: Setting {
            key: AUTO_RESUME_LIMITED_SETTING_KEY.into(),
            value: true.into(),
        },
    });
    assert!(automatic.accepted, "{automatic:?}");
    let (session, turn) = start(&engine, "start", "limit reached").await;
    let armed = |engine: &Engine| {
        engine.0.state.lock().unwrap().sessions[&session]
            .summary
            .limit
            .as_ref()
            .and_then(|limit| limit.auto_resume_at_ms)
    };
    assert!(armed(&engine).is_some());

    // The limit resets in three days; a one-day period has long run out.
    age(&engine, 2.5 * DAY);
    assert!(engine.dispatch(inactivity("one-day", Some(1))).accepted);
    assert!(archived(&engine).is_empty());
    assert_eq!(active(&engine), vec![session.clone()]);
    let refused = engine.dispatch(archive("archive-armed", &session));
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some(
            "This session will resume when its usage limit resets. Cancel the resume, then archive."
        )
    );
    assert!(armed(&engine).is_some());

    // After Cancel the Session is quiet, and the next sweep archives it.
    let cancelled = engine.dispatch(Command::SetLimitAutoResume {
        command_id: "cancel".into(),
        session_id: session.clone(),
        turn_id: turn,
        enabled: false,
    });
    assert!(cancelled.accepted, "{cancelled:?}");
    assert!(engine.dispatch(inactivity("two-days", Some(2))).accepted);
    assert_eq!(
        archived(&engine),
        vec![(session, ArchiveReason::Inactivity)]
    );
    engine.shutdown().await;
}

fn retention(command_id: &str, days: u32) -> Command {
    Command::SaveSetting {
        command_id: command_id.into(),
        setting: Setting {
            key: ARCHIVE_RETENTION_SETTING_KEY.into(),
            value: days.into(),
        },
    }
}

#[tokio::test]
async fn expired_archive_is_rechecked_after_its_closed_side_chat_expires() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    ready(&engine).await;
    let (parent, _) = start(&engine, "parent", "question").await;
    let opened = engine.dispatch(Command::StartSideChat {
        command_id: "ask".into(),
        session_id: parent.clone(),
        text: "details".into(),
    });
    assert!(opened.accepted, "{opened:?}");
    let child = opened.session_id.unwrap();
    settled(&engine, &child).await;
    assert!(
        engine
            .dispatch(Command::SetSideChatClosed {
                command_id: "close".into(),
                session_id: child.clone(),
                closed: true,
            })
            .accepted
    );
    assert!(engine.dispatch(archive("archive", &parent)).accepted);
    assert!(engine.dispatch(retention("three", 3)).accepted);
    // Simulate a restart after both deadlines, without waiting for the
    // ten-second undo timer or touching the persistent wall clock.
    engine.shutdown().await;
    drop(engine);
    let engine = fixture.open();
    age(&engine, 4.0 * DAY);
    engine
        .0
        .state
        .lock()
        .unwrap()
        .sessions
        .get_mut(&child)
        .unwrap()
        .summary
        .side_chat_expires_at_ms = Some(1.0);
    ready(&engine).await;
    wait_for(|| engine.detail(&child).is_err()).await;
    wait_for(|| engine.detail(&parent).is_err()).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn retention_counts_from_archive_not_activity_and_restore_cancels_expiry() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    ready(&engine).await;
    let (idle, _) = start(&engine, "idle", "idle").await;
    let (manual, _) = start(&engine, "manual", "manual").await;
    let (restored, _) = start(&engine, "restored", "restored").await;
    assert!(engine.dispatch(archive("manual-now", &manual)).accepted);
    assert!(
        engine
            .dispatch(archive("restore-later", &restored))
            .accepted
    );
    assert!(engine.dispatch(retention("seven", 7)).accepted);
    age(&engine, 3.0 * DAY + 1000.0);
    assert!(engine.dispatch(inactivity("three", Some(3))).accepted);
    assert_eq!(archived(&engine).len(), 3);
    assert!(engine.dispatch(inactivity("off", None)).accepted);
    age(&engine, 6.0 * DAY);
    assert!(engine.dispatch(restore("restore", &restored)).accepted);
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.open();
    age(&engine, 10.0 * DAY - 60_000.0);
    ready(&engine).await;
    assert!(engine.detail(&manual).is_err());
    assert_eq!(active(&engine), vec![restored.clone()]);
    assert_eq!(
        archived(&engine),
        vec![(idle.clone(), ArchiveReason::Inactivity)]
    );
    let mut events = engine.subscribe().events;
    {
        let mut state = engine.0.state.lock().unwrap();
        let at = state.sessions[&idle]
            .summary
            .archive
            .unwrap()
            .archived_at_ms;
        state.archive_clock_offset_ms = at + 7.0 * DAY - now() - 300.0;
    }
    assert!(engine.dispatch(retention("longer", 14)).accepted);
    assert!(engine.dispatch(retention("seven-again", 7)).accepted);
    wait_for(|| archived(&engine).is_empty()).await;
    assert!(drain(&mut events).contains(&EngineUpdate::SessionRemoved {
        session_id: idle.clone()
    }));
    engine.shutdown().await;
    drop(engine);
    let engine = fixture.open();
    assert!(engine.detail(&idle).is_err() && engine.detail(&manual).is_err());
    assert!(engine.detail(&restored).is_ok());
    assert!(fixture.workspace.is_dir());
    engine.shutdown().await;
}

#[tokio::test]
async fn expired_archives_survive_off_and_invalid_retention_until_a_valid_save() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    ready(&engine).await;
    let (id, _) = start(&engine, "start", "history").await;
    assert!(engine.dispatch(archive("archive", &id)).accepted);
    assert!(engine.dispatch(retention("thirty", 30)).accepted);
    assert!(
        engine
            .dispatch(Command::ClearSetting {
                command_id: "off".into(),
                key: ARCHIVE_RETENTION_SETTING_KEY.into(),
            })
            .accepted
    );
    age(&engine, 40.0 * DAY);
    assert!(engine.dispatch(inactivity("three", Some(3))).accepted);
    assert!(!engine.dispatch(retention("invalid", 1)).accepted);
    assert!(engine.detail(&id).is_ok());
    assert!(engine.dispatch(retention("twenty", 20)).accepted);
    assert!(engine.detail(&id).is_err());
    engine.shutdown().await;
}

#[tokio::test]
async fn failed_expiry_keeps_history_and_attachment_until_a_committed_retry() {
    let fixture = Fixture::new();
    let original = fixture.workspace.join("notes.txt");
    std::fs::write(&original, "keep me").unwrap();
    let engine = fixture.open();
    ready(&engine).await;
    let attachment = engine
        .prepare_message_attachment_file(None, "notes.txt", std::fs::File::open(&original).unwrap())
        .unwrap();
    let file = attachments::disk_path(
        &fixture.store.join("attachments"),
        &attachment.id,
        &attachment.name,
    );
    let started = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "with-file".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: "keep my attachment".into(),
        attachment_ids: vec![attachment.id],
        skills: None,
    });
    assert!(started.accepted, "{started:?}");
    let id = started.session_id.unwrap();
    settled(&engine, &id).await;
    assert!(engine.dispatch(archive("manual", &id)).accepted);
    let db = rusqlite::Connection::open(fixture.store.join("history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_expiry BEFORE DELETE ON sessions BEGIN SELECT RAISE(ABORT,'expiry failed'); END;").unwrap();
    age(&engine, 4.0 * DAY);
    let mut events = engine.subscribe().events;
    assert!(engine.dispatch(retention("three", 3)).accepted);
    assert!(
        !drain(&mut events)
            .iter()
            .any(|e| matches!(e, EngineUpdate::SessionRemoved { .. }))
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep me");
    assert_eq!(saved_reason(&engine, &id).as_deref(), Some("manual"));
    engine.shutdown().await;
    drop(engine);
    db.execute_batch("DROP TRIGGER reject_expiry").unwrap();
    drop(db);
    let engine = fixture.open();
    assert!(engine.detail(&id).is_ok());
    age(&engine, 4.0 * DAY);
    ready(&engine).await;
    assert!(engine.detail(&id).is_err());
    assert!(!file.exists());
    assert_eq!(std::fs::read_to_string(original).unwrap(), "keep me");
    engine.shutdown().await;
}

#[tokio::test]
async fn remote_workspace_last_owner_releases_idle_shutdown_and_closing_excludes_new_work() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    let (session, _) = start(&engine, "open", "idle").await;
    assert!(!engine.has_live_work());
    let (path, terminal) = engine.reserve_remote_workspace(&session).unwrap();
    assert_eq!(path, engine.remote_workspace(&session).unwrap());
    let (_, transfer) = engine.reserve_remote_workspace(&session).unwrap();
    assert!(Arc::ptr_eq(&terminal, &transfer));
    let observer = Arc::downgrade(&terminal);
    drop(terminal);
    assert!(engine.has_live_work());
    assert!(!engine.reserve_idle_shutdown());
    drop(transfer);
    assert!(observer.upgrade().is_none());
    assert!(!engine.has_live_work());
    assert!(engine.reserve_idle_shutdown());
    assert!(engine.reserve_remote_workspace(&session).is_err());
    engine.shutdown().await;
}

#[tokio::test]
async fn remote_workspace_blocks_manual_and_automatic_archive_and_delete_only_while_held() {
    let fixture = Fixture::new();
    let engine = fixture.open();
    ready(&engine).await;
    let (session, _) = start(&engine, "open", "idle").await;
    let (other, _) = start(&engine, "another", "other").await;
    let (_, owner) = engine.reserve_remote_workspace(&session).unwrap();
    let refused = engine.dispatch(archive("archive-busy", &session));
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains("remote"));
    let refused = engine
        .dispatch_delete("delete-busy".into(), session.clone(), true)
        .await;
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains("remote"));
    age(&engine, 8.0 * DAY);
    assert!(engine.dispatch(inactivity("seven", Some(7))).accepted);
    assert_eq!(active(&engine), vec![session.clone()]);
    assert_eq!(
        archived(&engine),
        vec![(other.clone(), ArchiveReason::Inactivity)]
    );
    assert!(engine.reserve_remote_workspace(&other).is_err());
    drop(owner);
    assert!(engine.dispatch(inactivity("six", Some(6))).accepted);
    assert!(active(&engine).is_empty());
    assert!(
        engine
            .dispatch_delete("delete-free".into(), session.clone(), false)
            .await
            .accepted
    );
    assert!(engine.reserve_remote_workspace(&session).is_err());
    engine.shutdown().await;
}
