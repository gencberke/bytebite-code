use super::*;
use crate::{
    Command,
    history_paging_tests::{item, turn},
};
use bytebite_code_contracts::{EntityUpdate, ItemKind, MessageQueue, Session};

/// Save one Session whose messages take about `megabytes` on disk.
fn save_session(store: &mut HistoryStore, sequence: u32, id: &str, megabytes: u32) {
    let mut only = turn(id, 0);
    only.id = format!("{id}-turn");
    let items: Vec<_> = (0..megabytes * 4)
        .map(|n| {
            let line = format!("{id} {n} ğ🙂\n");
            let text = line.repeat(256 * 1024 / line.len());
            let mut item = item(id, &only.id, n, ItemKind::UserMessage, text);
            item.id = format!("{id}-{n}");
            item
        })
        .collect();
    let session = Session {
        provider_config_home: None,
        next_model_selection: None,
        next_work_modes: None,
        id: id.into(),
        title: id.into(),
        workspace: "/test".into(),
        provider: "provider".into(),
        provider_instance: "default".into(),
        provider_conversation_reference: None,
        created_at_ms: 0.0,
        last_activity_at_ms: 1.0,
        queue: MessageQueue::default(),
        project_id: None,
        pinned: false,
        unread: false,
        turns: vec![only.clone()],
        items: items.clone(),
        requests: vec![],
    };
    let mut updates = vec![
        EntityUpdate::SessionChanged {
            session: session.summary(),
        },
        EntityUpdate::TurnChanged {
            session_id: id.into(),
            turn: only,
        },
    ];
    updates.extend(items.into_iter().map(|item| EntityUpdate::ItemChanged {
        session_id: id.into(),
        item,
    }));
    store.commit(sequence, &updates, None).unwrap();
}

fn remove_session(store: &mut HistoryStore, sequence: u32, id: &str) {
    let session_id = id.into();
    store
        .commit(
            sequence,
            &[EntityUpdate::SessionRemoved { session_id }],
            None,
        )
        .unwrap();
}

/// A store as earlier versions wrote it: freed pages are not tracked.
fn untracked(directory: &Path, removed: bool) -> PathBuf {
    let mut store = HistoryStore::open(directory).unwrap();
    store
        .connection
        .execute_batch("PRAGMA auto_vacuum=NONE; VACUUM;")
        .unwrap();
    assert_eq!(pragma(&store.connection, "auto_vacuum").unwrap(), 0);
    save_session(&mut store, 1, "kept", 2);
    save_session(&mut store, 2, "gone", 6);
    if removed {
        remove_session(&mut store, 3, "gone");
    }
    store.path.clone()
}

fn history(store: &HistoryStore) -> String {
    serde_json::to_string(&store.load_history().unwrap()).unwrap()
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).unwrap().len()
}

fn open_engine(directory: &Path) -> Engine {
    Engine::open(
        directory.into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        directory.into(),
    )
}

/// Wait for the worker to report that it is done, then check there is no work left.
fn wait_until_returned(engine: &Engine) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let state = engine.0.state.lock().unwrap();
        if !state.returning_space {
            let store = state.store.as_ref().unwrap();
            assert_eq!(store.returnable_pages().unwrap(), 0);
            return;
        }
        drop(state);
        assert!(Instant::now() < deadline, "freed space was not returned");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn deleting_a_session_shrinks_the_history_file() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(directory.path()).unwrap();
    save_session(&mut store, 1, "kept", 2);
    save_session(&mut store, 2, "gone", 8);
    let path = store.path.clone();
    drop(store);
    let before = size(&path);
    let engine = open_engine(directory.path());
    let receipt = engine.dispatch(Command::DeleteSession {
        command_id: crate::id(),
        session_id: "gone".into(),
        remove_worktree: false,
    });
    assert!(receipt.accepted, "{:?}", receipt.error);
    wait_until_returned(&engine);
    let after = size(&path);
    assert!(after < before / 3, "{before} bytes became {after}");
    let state = engine.0.state.lock().unwrap();
    let store = state.store.as_ref().unwrap();
    assert_eq!(store.load_history().unwrap().sessions.len(), 1);
}

#[test]
fn space_a_quit_left_behind_is_returned_at_the_next_launch() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(directory.path()).unwrap();
    save_session(&mut store, 1, "kept", 1);
    save_session(&mut store, 2, "gone", 6);
    remove_session(&mut store, 3, "gone");
    let path = store.path.clone();
    drop(store);
    let before = size(&path);
    let engine = open_engine(directory.path());
    wait_until_returned(&engine);
    assert!(size(&path) < before / 3);
}

#[test]
fn an_older_store_is_rewritten_once_with_its_history_intact() {
    let directory = tempfile::tempdir().unwrap();
    let path = untracked(directory.path(), true);
    let before = size(&path);
    let raw = Connection::open(&path).unwrap();
    let texts = |db: &Connection| -> Vec<(String, String)> {
        db.prepare("SELECT text_id||position,content FROM paging_text_parts ORDER BY 1")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let saved = texts(&raw);
    drop(raw);
    let store = HistoryStore::open(directory.path()).unwrap();
    assert!(!store.rewrite_failed);
    assert_eq!(
        pragma(&store.connection, "auto_vacuum").unwrap(),
        INCREMENTAL
    );
    assert_eq!(texts(&store.connection), saved);
    assert!(size(&path) < before / 2, "the freed pages are gone too");
    assert_eq!(
        log_bytes(&store.path),
        0,
        "the log does not keep a second copy"
    );
    // The next launch has nothing to rewrite.
    let changes = pragma(&store.connection, "schema_version").unwrap();
    drop(store);
    let store = HistoryStore::open(directory.path()).unwrap();
    assert_eq!(
        pragma(&store.connection, "schema_version").unwrap(),
        changes
    );
}

#[test]
fn rest_after_waits_three_times_a_slow_step() {
    let started = Instant::now() - Duration::from_millis(100);
    let rest = rest_after(started);
    assert!(rest >= Duration::from_millis(300), "{rest:?}");
}

#[test]
fn a_rewrite_waits_for_a_reader_without_losing_history() {
    let directory = tempfile::tempdir().unwrap();
    let path = untracked(directory.path(), false);
    let reader = Connection::open(&path).unwrap();
    reader
        .execute_batch("BEGIN; SELECT * FROM metadata;")
        .unwrap();
    let store = HistoryStore::open(directory.path()).unwrap();
    let saved = history(&store);
    drop(store);
    reader.execute_batch("ROLLBACK").unwrap();
    let store = HistoryStore::open(directory.path()).unwrap();
    assert_eq!(history(&store), saved);
    assert_eq!(
        pragma(&store.connection, "auto_vacuum").unwrap(),
        INCREMENTAL
    );
}

#[test]
fn a_store_that_does_not_track_freed_pages_starts_no_worker() {
    let directory = tempfile::tempdir().unwrap();
    let engine = open_engine(directory.path());
    let mut state = engine.0.state.lock().unwrap();
    let store = state.store.as_mut().unwrap();
    store
        .connection
        .execute_batch("PRAGMA auto_vacuum=NONE; VACUUM;")
        .unwrap();
    save_session(store, 1, "gone", 6);
    remove_session(store, 2, "gone");
    assert!(pragma(&store.connection, "freelist_count").unwrap() > KEPT_PAGES);
    engine.return_freed_space(&mut state);
    assert!(!state.returning_space);
}

#[test]
fn a_step_returns_the_pages_it_asks_for() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(directory.path()).unwrap();
    save_session(&mut store, 1, "gone", 1);
    remove_session(&mut store, 2, "gone");
    let before = store.returnable_pages().unwrap();
    assert_eq!(store.return_step().unwrap(), before - STEP_PAGES);
}

/// Grow a real WAL by reusing the same pages. One huge deletion would also
/// time hundreds of unrelated vacuum steps and their rests on slow disks.
fn leave_long_log(store: &mut HistoryStore, sequence: u32) {
    store
        .connection
        .pragma_update(None, "wal_autocheckpoint", 0)
        .unwrap();
    for n in 0..4 {
        save_session(store, sequence + 2 * n, "gone", 5);
        remove_session(store, sequence + 2 * n + 1, "gone");
    }
    assert!(log_bytes(&store.path) > LOG_LIMIT);
    assert!(store.returnable_pages().unwrap() > KEPT_PAGES);
}

#[test]
fn a_log_a_reader_holds_ends_the_pass_and_the_next_one_finishes() {
    let directory = tempfile::tempdir().unwrap();
    let engine = open_engine(directory.path());
    let mut state = engine.0.state.lock().unwrap();
    let store = state.store.as_mut().unwrap();
    // A diagnostic reader keeps the log from being reused.
    let reader = Connection::open(&store.path).unwrap();
    reader
        .execute_batch("BEGIN; SELECT * FROM metadata;")
        .unwrap();
    leave_long_log(store, 1);
    let free = store.returnable_pages().unwrap();
    state.returning_space = true;
    drop(state);
    assert!(return_next(&Arc::downgrade(&engine.0)).is_none());
    reader.execute_batch("ROLLBACK").unwrap();
    let mut state = engine.0.state.lock().unwrap();
    assert!(!state.returning_space);
    let store = state.store.as_ref().unwrap();
    assert_eq!(store.returnable_pages().unwrap(), free);
    engine.return_freed_space(&mut state);
    drop(state);
    wait_until_returned(&engine);
}

#[test]
fn a_rewrite_needs_room_for_every_copy_it_makes() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("history.sqlite3");
    std::fs::write(&store, "").unwrap();
    let temporary = directory.path();
    let room = |bytes: u64| has_room(&store, temporary, 1_000, move |_| Some(bytes));
    assert!(!room(2_399), "one volume holds both copies");
    assert!(room(2_400));
    assert!(!has_room(&store, temporary, 1_000, |_| None));
    assert!(available_bytes(directory.path()).is_some_and(|bytes| bytes > 0));
}

/// The files of an app that ended without closing its store, as Quit and a crash do.
fn left_open(store: &HistoryStore) -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    for name in ["history.sqlite3", "history.sqlite3-wal"] {
        let from = store.path.with_file_name(name);
        std::fs::copy(from, directory.path().join(name)).unwrap();
    }
    directory
}

#[test]
fn a_long_log_left_by_the_last_run_does_not_stop_the_return() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(directory.path()).unwrap();
    save_session(&mut store, 1, "kept", 1);
    leave_long_log(&mut store, 2);
    let left = left_open(&store);
    let path = left.path().join("history.sqlite3");
    let log = left.path().join("history.sqlite3-wal");
    assert!(size(&log) > LOG_LIMIT);
    let engine = open_engine(left.path());
    wait_until_returned(&engine);
    assert!(size(&path) < 4_000_000, "{} bytes", size(&path));
    assert!(size(&log) <= LOG_LIMIT, "{} bytes", size(&log));
}
