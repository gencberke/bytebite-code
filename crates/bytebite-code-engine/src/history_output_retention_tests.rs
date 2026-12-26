use super::*;
use crate::{
    history_paging_tests::{item, populated},
    history_store::HistoryStore,
};
use bytebite_code_contracts::{EntityUpdate, ItemKind, WorkItem, WorkStatus};
use std::{path::PathBuf, sync::Arc};

fn fixture() -> (tempfile::TempDir, Engine, String) {
    let directory = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(directory.path()).unwrap();
    let (id, _, _) = populated(&mut store);
    use ItemKind::*;
    use WorkStatus::*;
    let calls = [
        (CommandExecution, Succeeded, true, 4097),
        (Tool, Succeeded, true, 70000),
        (McpToolCall, Succeeded, true, 6000),
        (WebSearch, Succeeded, true, 5000),
        (Tool, Succeeded, true, 4096),
        (Tool, Failed, true, 8000),
        (CommandExecution, Succeeded, false, 9000),
        (FileChange, Succeeded, true, 10000),
    ];
    let updates = calls
        .into_iter()
        .enumerate()
        .map(|(n, (kind, status, completed, bytes))| {
            let mut call = item(&id, "turn-4", 126 + n as u32, kind, String::new());
            call.completed = completed;
            call.work = Some(WorkItem {
                title: "inspect".into(),
                status,
                output: "ğ".repeat(bytes / 2) + &"x".repeat(bytes % 2),
                output_dropped_bytes: 0,
                changes: vec![],
                action: None,
            });
            if kind == McpToolCall {
                let work = call.work.as_mut().unwrap();
                work.title = "bytebite-code.delegate".into();
                let receipt =
                    serde_json::json!({"task_id": uuid::Uuid::new_v4().to_string()}).to_string();
                work.output = format!("{receipt:bytes$}");
            }
            if kind == FileChange {
                call.work
                    .as_mut()
                    .unwrap()
                    .changes
                    .push(bytebite_code_contracts::FileChange {
                        path: "file".into(),
                        change: "edit".into(),
                        diff: "+ğ🙂".repeat(11000),
                    });
            }
            EntityUpdate::ItemChanged {
                session_id: id.clone(),
                item: call,
            }
        })
        .collect::<Vec<_>>();
    store.commit(2, &updates, None).unwrap();
    drop(store);
    let engine = Engine::open(
        directory.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        directory.path().into(),
    );
    (directory, engine, id)
}

#[test]
fn an_idle_pass_with_no_large_output_skips_the_session_history() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(directory.path()).unwrap();
    let (session, _, _) = populated(&mut store);
    let mut candidates = cleanup_candidates(&store.connection).unwrap();
    assert!(
        candidates
            .query(params![session, ""])
            .unwrap()
            .next()
            .unwrap()
            .is_none()
    );
    let steps = candidates.get_status(rusqlite::StatementStatus::VmStep);
    eprintln!("Idle pass: {steps} SQLite steps");
    assert!(steps < 500, "empty hourly scan took {steps} SQLite steps");
}

#[test]
fn preview_counts_only_eligible_bytes_without_changing_history() {
    let (_directory, engine, id) = fixture();
    let history = || {
        let state = engine.0.lock_state().unwrap();
        serde_json::to_string(&state.store.as_ref().unwrap().load_history().unwrap()).unwrap()
    };
    let before = history();
    let preview = |days| engine.preview_output_deletion(days).unwrap().byte_length;
    assert_eq!(preview(90), "85097");
    for days in [0, 3, 20, 91] {
        assert!(engine.preview_output_deletion(days).is_err());
    }
    assert_eq!(history(), before);
    {
        let mut state = engine.0.lock_state().unwrap();
        let restored = state.archive_now() - 10.0 * DAY_MS;
        state.sessions.get_mut(&id).unwrap().summary.restored_at_ms = Some(restored);
    }
    assert_eq!(preview(14), "0");
    assert_eq!(preview(7), "85097");
    engine
        .0
        .lock_state()
        .unwrap()
        .sessions
        .get_mut(&id)
        .unwrap()
        .summary
        .pinned = true;
    assert_eq!(preview(7), "0");
    {
        let mut state = engine.0.lock_state().unwrap();
        let summary = &mut state.sessions.get_mut(&id).unwrap().summary;
        summary.pinned = false;
        summary.pending_requests = 1;
    }
    assert_eq!(preview(30), "0");
    assert_eq!(preview(7), "0");
}

#[test]
fn removal_rechecks_activity_and_rolls_back_the_entire_batch() {
    use bytebite_code_contracts::{HistoryReadErrorCode, HistoryTextWindow, Setting};
    let (_directory, engine, id) = fixture();
    let ids: Vec<_> = (126..134).map(|n| format!("item-{n}")).collect();
    assert_eq!(
        engine.preview_output_deletion(7).unwrap().byte_length,
        "85097"
    );
    let mut state = engine.0.lock_state().unwrap();
    let key = "general.deleteOutputAfterDays".to_string();
    assert!(state.delete_output_batch(&id, &ids).unwrap().is_empty());
    for days in [20, 7] {
        state.settings.insert(
            key.clone(),
            Setting {
                key: key.clone(),
                value: days.into(),
            },
        );
        if days == 20 {
            assert!(state.delete_output_batch(&id, &ids).unwrap().is_empty());
        }
    }
    let now = state.archive_now();
    let previous = std::mem::replace(
        &mut state
            .sessions
            .get_mut(&id)
            .unwrap()
            .summary
            .last_activity_at_ms,
        now,
    );
    assert!(state.delete_output_batch(&id, &ids).unwrap().is_empty());
    state
        .sessions
        .get_mut(&id)
        .unwrap()
        .summary
        .last_activity_at_ms = previous;

    let store = state.store.as_ref().unwrap();
    let history = || serde_json::to_string(&store.load_history().unwrap()).unwrap();
    let before = history();
    let tool = || {
        store
            .stored_item(&id, "turn-4", "item-127", ItemKind::Tool, true)
            .unwrap()
            .work
            .unwrap()
    };
    let original = tool();
    let expected = store.load_history().unwrap();
    let task = store
        .stored_item(&id, "turn-4", "item-128", ItemKind::McpToolCall, true)
        .unwrap()
        .work
        .unwrap()
        .delegated_task_id
        .unwrap();
    store
        .connection
        .execute_batch(
            "CREATE TEMP TRIGGER refuse_header BEFORE UPDATE ON paging_items
        WHEN OLD.id='item-127' BEGIN SELECT RAISE(ABORT,'test failure'); END;",
        )
        .unwrap();
    assert!(state.delete_output_batch(&id, &ids).is_err());
    assert_eq!(history(), before);
    assert_eq!(tool(), original);
    store
        .connection
        .execute_batch("DROP TRIGGER refuse_header")
        .unwrap();

    let mut changes = Vec::new();
    let mut expected = expected;
    for batch in ids.chunks(BATCH) {
        let items = state.delete_output_batch(&id, batch).unwrap();
        state.sequence += items.len() as u32;
        changes.extend(items);
    }
    let store = state.store.as_ref().unwrap();
    let history = || serde_json::to_string(&store.load_history().unwrap()).unwrap();
    assert_eq!(
        changes.iter().map(|item| &item.id).collect::<Vec<_>>(),
        ids[..4].iter().collect::<Vec<_>>()
    );
    for change in &changes {
        let work = change.work.as_ref().unwrap();
        assert!(work.output_deleted_at_ms.is_some());
        assert_eq!(work.output.byte_length, "0");
        assert!(work.output.complete && work.output.preview.is_empty());
    }
    assert_eq!(
        changes[2].work.as_ref().unwrap().delegated_task_id.as_ref(),
        Some(&task)
    );
    let saved = store
        .stored_item(&id, "turn-4", "item-127", ItemKind::Tool, true)
        .unwrap()
        .work
        .unwrap();
    assert_eq!(Some(&saved), changes[1].work.as_ref());
    assert_eq!(saved.output.text_ref.id, original.output.text_ref.id);
    assert_ne!(
        saved.output.text_ref.revision,
        original.output.text_ref.revision
    );
    assert_eq!(
        store
            .read_text(&id, 2, original.output.text_ref, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
    assert!(state.delete_output_batch(&id, &ids).unwrap().is_empty());
    expected.sequence = state.sequence;
    for item in &mut expected.sessions[0].items {
        if ids[..4].contains(&item.id) {
            item.work.as_mut().unwrap().output.clear();
        }
    }
    assert_eq!(history(), serde_json::to_string(&expected).unwrap());
    drop(state);
    assert_eq!(engine.preview_output_deletion(7).unwrap().byte_length, "0");
}

#[tokio::test]
async fn startup_and_setting_changes_publish_and_reclaim_old_output() {
    use bytebite_code_contracts::{Command, Setting};
    let directory = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(directory.path()).unwrap();
    let (id, _, _) = populated(&mut store);
    let updates = (126..318)
        .map(|n| {
            let mut call = item(&id, "turn-4", n, ItemKind::CommandExecution, String::new());
            call.work = Some(WorkItem {
                title: "inspect".into(),
                status: WorkStatus::Succeeded,
                output: "x".repeat(48 * 1024),
                output_dropped_bytes: 0,
                changes: vec![],
                action: None,
            });
            EntityUpdate::ItemChanged {
                session_id: id.clone(),
                item: call,
            }
        })
        .collect::<Vec<_>>();
    store.commit(2, &updates, None).unwrap();
    let path = store.path.clone();
    drop(store);
    let size = || std::fs::metadata(&path).unwrap().len();
    let before = size();
    let engine = Engine::open(
        directory.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        directory.path().into(),
    );
    let save = |days: u32| {
        engine.dispatch(Command::SaveSetting {
            command_id: crate::id(),
            setting: Setting {
                key: KEY.into(),
                value: days.into(),
            },
        })
    };
    assert!(!save(3).accepted);
    assert!(save(7).accepted);
    let remaining = || {
        engine
            .preview_output_deletion(7)
            .unwrap()
            .byte_length
            .parse::<usize>()
            .unwrap()
    };
    assert_eq!(remaining(), 192 * 48 * 1024);
    let mut events = engine.subscribe().events;
    engine.start_provider_checks();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let EngineUpdate::ItemChanged { item, .. } = events.recv().await.unwrap().update {
                assert!(item.work.unwrap().output_deleted_at_ms.is_some());
                break;
            }
        }
    })
    .await
    .unwrap();
    assert!(
        engine
            .dispatch(Command::ClearSetting {
                command_id: crate::id(),
                key: KEY.into()
            })
            .accepted
    );
    let paused = remaining();
    assert!(paused > 0 && paused < 192 * 48 * 1024);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(paused, remaining());
    assert!(save(30).accepted);
    let deadline = Instant::now() + Duration::from_secs(20);
    while remaining() != 0 || engine.0.lock_state().unwrap().returning_space {
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(size() < before / 2);
    eprintln!("Old output cleanup: {before} to {} bytes", size());
    engine.shutdown().await;
}
