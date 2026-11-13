use super::*;
use rusqlite::Connection;
use std::time::Instant;

#[test]
fn proportional_cost_with_real_store_and_large_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!(
        "../../../tests/fixtures/session-foundation/completed-v1.sql"
    ))
    .unwrap();
    let raw: String = db
        .query_row("SELECT payload FROM projection", [], |r| r.get(0))
        .unwrap();
    let mut saved: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let session = &mut saved["sessions"][0];
    let session_id = session["id"].as_str().unwrap().to_string();
    let turn_id = session["turns"][0]["id"].as_str().unwrap().to_string();
    let template = session["items"][0].clone();
    let items = session["items"].as_array_mut().unwrap();
    for n in 0..1000 {
        let mut item = template.clone();
        item["id"] = format!("history-{n}").into();
        item["text"] = "h".repeat(2048).into();
        item["kind"] = "assistantMessage".into();
        item["providerReference"] = format!("saved-{n}").into();
        items.push(item);
    }
    let mut target = template;
    target["id"] = "measured-item".into();
    target["text"] = "".into();
    target["completed"] = false.into();
    target["kind"] = "assistantMessage".into();
    target["providerReference"] = "measured".into();
    items.push(target);
    let payload = serde_json::to_string(&saved).unwrap();
    db.execute("UPDATE projection SET payload=?1", [&payload])
        .unwrap();
    db.execute(
        "UPDATE events SET payload=?1 WHERE sequence=(SELECT max(sequence) FROM events)",
        [&payload],
    )
    .unwrap();
    drop(db);
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(sphyrna_provider::ProcessProvider::new(PathBuf::from(
            "/missing/unused",
        ))),
        dir.path().into(),
    );
    assert!(engine.snapshot().storage.unwrap().error.is_none());
    engine
        .0
        .state
        .lock()
        .unwrap()
        .sessions
        .get_mut(&session_id)
        .unwrap()
        .detail
        .turns[0]
        .status = TurnStatus::Working;
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE audit (entity TEXT, operation TEXT, id TEXT, bytes INTEGER);")
        .unwrap();
    for (table, id, value) in [
        ("sessions", "id", "payload"),
        ("turns", "id", "payload"),
        ("items", "id", "payload"),
        ("requests", "id", "payload"),
        ("projects", "id", "payload"),
        ("receipts", "command_id", "payload"),
        ("owned_runtimes", "id", "token"),
        ("metadata", "id", "sequence"),
    ] {
        for (operation, row) in [("INSERT", "NEW"), ("UPDATE", "NEW"), ("DELETE", "OLD")] {
            db.execute_batch(&format!(
                "CREATE TRIGGER audit_{table}_{operation} AFTER {operation} ON {table} \
                 BEGIN INSERT INTO audit VALUES ('{table}','{operation}',{row}.{id},length({row}.{value})); END;"
            ))
            .unwrap();
        }
    }
    let mut subscription = engine.subscribe();
    let started = Instant::now();
    let mut max_update = 0;
    let mut update_bytes = 0;
    for _ in 0..300 {
        engine.ingest(
            &session_id,
            &turn_id,
            ProviderEvent::ItemDelta {
                reference: "measured".into(),
                item_kind: ItemKind::AssistantMessage,
                text: "d".repeat(32),
            },
        );
        while let Ok(event) = subscription.events.try_recv() {
            let bytes = serde_json::to_vec(&event).unwrap().len();
            max_update = max_update.max(bytes);
            update_bytes += bytes;
        }
    }
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let delta_writes: i64 = db
        .query_row("SELECT count(*) FROM audit", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        delta_writes, 0,
        "prepared Item deltas must not write to SQLite"
    );
    engine.ingest(
        &session_id,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: true,
            reference: "measured".into(),
            item_kind: ItemKind::AssistantMessage,
            text: "d".repeat(300 * 32),
            work: None,
        },
    );
    let rows: Vec<(String, String, String, i64)> = db
        .prepare("SELECT entity,operation,id,bytes FROM audit")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let written_bytes: i64 = rows.iter().map(|r| r.3).sum();
    println!(
        "N6 {}",
        serde_json::json!({"historyItems":1000,"historyTextBytes":2048000,"deltas":300,"fragmentBytes":32,"elapsedMs":elapsed_ms,"maxUpdateBytes":max_update,"totalUpdateBytes":update_bytes,"writtenBytes":written_bytes,"writtenRows":rows.iter().map(|r| (&r.0,&r.1,&r.2)).collect::<Vec<_>>() })
    );
    assert!(
        elapsed_ms < 1000.0,
        "fragment processing exceeded 1 second: {elapsed_ms}"
    );
    assert!(
        max_update < 512,
        "delta update included accumulated content/history"
    );
    let mut writes: Vec<_> = rows
        .iter()
        .map(|r| (r.0.as_str(), r.1.as_str(), r.2.as_str()))
        .collect();
    writes.sort_unstable();
    assert_eq!(
        writes,
        vec![
            ("items", "UPDATE", "measured-item"),
            ("metadata", "UPDATE", "1"),
            ("sessions", "UPDATE", session_id.as_str()),
        ],
        "unexpected completion writes"
    );
    assert!(written_bytes < 12000);

    // Once command output hits its bound, further fragments must still avoid
    // SQLite writes and carry only the fragment, even while dropping a prefix.
    engine.ingest(
        &session_id,
        &turn_id,
        ProviderEvent::OutputDelta {
            reference: "bounded-output".into(),
            text: "é".repeat(32),
            trim_start_bytes: 0,
        },
    );
    let before: i64 = db
        .query_row("SELECT count(*) FROM audit", [], |r| r.get(0))
        .unwrap();
    while subscription.events.try_recv().is_ok() {}
    for _ in 0..300 {
        engine.ingest(
            &session_id,
            &turn_id,
            ProviderEvent::OutputDelta {
                reference: "bounded-output".into(),
                text: "é".repeat(16),
                trim_start_bytes: 32,
            },
        );
        let event = subscription.events.try_recv().unwrap();
        assert!(serde_json::to_vec(&event).unwrap().len() < 512);
    }
    let after: i64 = db
        .query_row("SELECT count(*) FROM audit", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        before, after,
        "bounded fragments must not write accumulated output"
    );
    let detail = engine.detail(&session_id).unwrap();
    let work = detail
        .session
        .items
        .iter()
        .find(|item| item.provider_reference.as_deref() == Some("bounded-output"))
        .unwrap()
        .work
        .as_ref()
        .unwrap();
    assert_eq!(work.output, "é".repeat(32));
    assert_eq!(work.output_dropped_bytes, 300 * 32);
    let saved: String = db
        .query_row(
            "SELECT payload FROM items WHERE id=?1",
            [&detail.session.items.last().unwrap().id],
            |r| r.get(0),
        )
        .unwrap();
    let saved: Item = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved.work.as_ref().unwrap().output_dropped_bytes, 0);
    assert!(saved.work.as_ref().unwrap().output.is_empty());
}
