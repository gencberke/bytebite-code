//! A generated measurement store opens through the engine like one the app
//! wrote: its Sessions are listed and their history reads back.

use bytebite_code_contracts::{HistoryItemCollection, HistoryWindow, ItemKind, TurnStatus};
use bytebite_code_engine::{
    Engine,
    measurement::{StoreSpec, generate_store},
};
use std::sync::Arc;

#[test]
fn generated_store_opens_and_reads_through_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    let spec = StoreSpec {
        sessions: 3,
        turns_per_session: 4,
        items_per_turn: 5,
        text_bytes: 300,
        seed: 42,
        workspace: dir.path().join("workspace"),
    };
    let summary = generate_store(&store, &spec).unwrap();
    assert_eq!(
        (summary.sessions, summary.turns, summary.items),
        (3, 12, 60)
    );
    assert_eq!(summary.schema, 17);
    assert!(summary.file_bytes > 60 * 300);
    // The same seed writes the same content; an existing store is refused.
    let again = generate_store(&dir.path().join("again"), &spec).unwrap();
    assert_eq!(again.items, summary.items);
    assert!(generate_store(&store, &spec).is_err());

    let engine = Engine::open(
        dir.path().join("workspace"),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            "/missing/unused".into(),
        )),
        store,
    );
    let snapshot = engine.subscribe().snapshot;
    assert!(snapshot.storage.as_ref().is_some_and(|s| s.error.is_none()));
    assert_eq!(snapshot.sessions.len(), 3);
    let session = &snapshot.sessions[0];
    assert_eq!(session.provider_instance, "default");
    assert_eq!(session.latest_turn_status, TurnStatus::Completed);

    // History arrives in pages; walk them all.
    let mut turns = vec![];
    let mut window = HistoryWindow::First;
    loop {
        let page = engine.read_session_history(&session.id, window).unwrap();
        turns.extend(page.entries);
        match page.after_cursor.filter(|_| page.has_newer) {
            Some(cursor) => window = HistoryWindow::After { cursor },
            None => break,
        }
    }
    assert_eq!(turns.len(), 4);
    assert!(
        turns
            .iter()
            .all(|turn| turn.status == TurnStatus::Completed)
    );
    let items = engine
        .read_turn_items(
            &session.id,
            &turns[0].id,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap();
    assert_eq!(items.entries.len(), 5);
    assert_eq!(items.entries[0].kind, ItemKind::UserMessage);
    assert_eq!(items.entries[4].kind, ItemKind::AssistantMessage);
}
