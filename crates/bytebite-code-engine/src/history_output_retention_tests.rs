use super::*;
use crate::{
    history_paging_tests::{item, populated},
    history_store::HistoryStore,
};
use bytebite_code_contracts::{EntityUpdate, ItemKind, WorkItem, WorkStatus};
use std::{path::PathBuf, sync::Arc};

#[test]
fn preview_counts_only_eligible_bytes_without_changing_history() {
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
