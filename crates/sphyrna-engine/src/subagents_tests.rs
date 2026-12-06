use super::super::history_paging_tests::live_engine_fixture;
use super::super::{Engine, TurnStatus};
use rusqlite::Connection;
use serde_json::Value;
use sphyrna_contracts::SubagentState;
use sphyrna_contracts::{ItemKind, SubagentFact};
use sphyrna_provider::protocol::{Outcome, ProviderEvent, SubagentEvent};

fn observed(reference: &str, title: &str) -> ProviderEvent {
    ProviderEvent::Subagent {
        event: SubagentEvent {
            reference: reference.into(),
            title: Some(title.into()),
            ..SubagentEvent::default()
        },
    }
}

fn update(reference: &str, change: impl FnOnce(&mut SubagentEvent)) -> ProviderEvent {
    let mut event = SubagentEvent {
        reference: reference.into(),
        ..SubagentEvent::default()
    };
    change(&mut event);
    ProviderEvent::Subagent { event }
}

fn child(reference: &str, event: ProviderEvent) -> ProviderEvent {
    ProviderEvent::Child {
        child: reference.into(),
        event: Box::new(event),
    }
}

/// Saved Items of a Turn, in position order, as (header, completed, provider reference).
fn saved_items(dir: &tempfile::TempDir, turn: &str) -> Vec<(Value, bool)> {
    let db = Connection::open(dir.path().join("history.sqlite3")).unwrap();
    let mut statement = db
        .prepare("SELECT header,completed FROM paging_items WHERE turn_id=?1 ORDER BY position")
        .unwrap();
    statement
        .query_map([turn], |row| {
            let header: String = row.get(0)?;
            Ok((serde_json::from_str(&header).unwrap(), row.get(1)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn subagents(dir: &tempfile::TempDir, turn: &str) -> Vec<(Value, bool)> {
    saved_items(dir, turn)
        .into_iter()
        .filter(|(header, _)| header["kind"] == "subagent")
        .collect()
}

fn turn_status(engine: &Engine, session: &str, turn: &str) -> TurnStatus {
    let state = engine.0.state.lock().unwrap();
    let session = &state.sessions[session];
    session.detail.turns[session.turns[turn]].status
}

#[test]
fn two_children_are_two_entries_and_a_later_report_updates_the_same_one() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("thread-a", "Ping"));
    engine.ingest(&session, &turn, observed("thread-b", "Pong"));
    engine.ingest(
        &session,
        &turn,
        update("thread-a", |event| {
            event.state = Some(SubagentState::Completed);
            event.result = Some("Two tests fail.".into());
        }),
    );
    // A duplicate final report changes nothing.
    engine.ingest(
        &session,
        &turn,
        update("thread-a", |event| {
            event.state = Some(SubagentState::Completed);
            event.result = Some("Two tests fail.".into());
        }),
    );
    let children = subagents(&dir, &turn);
    assert_eq!(
        children.len(),
        2,
        "one entry per child, in first-seen order"
    );
    assert_eq!(children[0].0["subagent"]["title"], "Ping");
    assert_eq!(children[0].0["subagent"]["state"], "completed");
    assert_eq!(children[0].0["subagent"]["result"], "Two tests fail.");
    assert!(children[0].1, "a settled child is complete history");
    assert_eq!(children[1].0["subagent"]["title"], "Pong");
    assert_eq!(children[1].0["subagent"]["state"], "running");
    assert_eq!(
        turn_status(&engine, &session, &turn),
        TurnStatus::Working,
        "a child's end never settles the parent's Turn"
    );
}

#[test]
fn child_work_is_attributed_and_never_joins_the_parent_reply() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "First"));
    engine.ingest(&session, &turn, observed("b", "Second"));
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Text {
            text: "Parent".into(),
        },
    );
    engine.ingest(
        &session,
        &turn,
        child(
            "a",
            ProviderEvent::Text {
                text: "Child text".into(),
            },
        ),
    );
    // Siblings may reuse their own Item references; each keeps its own Item.
    for sibling in ["a", "b"] {
        engine.ingest(
            &session,
            &turn,
            child(
                sibling,
                ProviderEvent::ItemUpdated {
                    completed: true,
                    reference: "call-1".into(),
                    item_kind: ItemKind::Tool,
                    text: format!("{sibling} tool"),
                    work: None,
                },
            ),
        );
    }
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::TextCompleted {
            text: "Parent reply".into(),
        },
    );
    engine.ingest(
        &session,
        &turn,
        child(
            "a",
            ProviderEvent::TextCompleted {
                text: "Child reply".into(),
            },
        ),
    );
    let items = saved_items(&dir, &turn);
    let entry = |title: &str| {
        items
            .iter()
            .find(|(header, _)| header["subagent"]["title"] == title)
            .map(|(header, _)| header["id"].as_str().unwrap().to_string())
            .unwrap()
    };
    let (first, second) = (entry("First"), entry("Second"));
    let tools: Vec<_> = items
        .iter()
        .filter(|(header, _)| header["kind"] == "tool")
        .map(|(header, _)| header["childItemId"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(tools, [first.clone(), second]);
    let replies: Vec<_> = items
        .iter()
        .filter(|(header, _)| header["kind"] == "assistantMessage")
        .map(|(header, _)| {
            (
                header["childItemId"].as_str().map(str::to_string),
                header["text"]["preview"].clone(),
            )
        })
        .collect();
    assert_eq!(
        replies.len(),
        2,
        "the child's text is its own Item: {replies:?}"
    );
    assert!(replies.contains(&(None, Value::from("Parent reply"))));
    assert!(replies.contains(&(Some(first), Value::from("Child reply"))));
    // The Turn's final reply is the parent's, though the child's text completed later.
    let db = Connection::open(dir.path().join("history.sqlite3")).unwrap();
    let final_text: String = db
        .query_row(
            "SELECT json_extract(i.header,'$.text.preview') FROM paging_turns t JOIN paging_items i ON i.id=t.final_item_id WHERE t.id=?1",
            [&turn],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(final_text, "Parent reply");
}

#[test]
fn late_reports_cannot_reopen_a_settled_child_but_new_work_does() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(
        &session,
        &turn,
        update("a", |event| event.state = Some(SubagentState::Failed)),
    );
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.state = Some(SubagentState::Running);
            event.progress = Some("late".into());
        }),
    );
    assert_eq!(subagents(&dir, &turn)[0].0["subagent"]["state"], "failed");
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.reopen = true;
            event.progress = Some("Running cargo test".into());
        }),
    );
    let reopened = &subagents(&dir, &turn)[0];
    assert_eq!(reopened.0["subagent"]["state"], "running");
    assert!(!reopened.1);
    assert_eq!(
        subagents(&dir, &turn).len(),
        1,
        "new work stays on the same entry"
    );
}

#[test]
fn a_childs_request_is_a_request_of_the_parent_naming_the_child() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(
        &session,
        &turn,
        child(
            "a",
            ProviderEvent::Approval {
                reference: "request-7".into(),
                item_reference: "cmd-1".into(),
                title: "Run this command?".into(),
                subject: "cargo test".into(),
                is_command: true,
                reason: String::new(),
                scope: String::new(),
                details: String::new(),
                options: vec![],
            },
        ),
    );
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(control.pending_requests.len(), 1);
    let request = &control.pending_requests[0];
    let state = engine.0.state.lock().unwrap();
    let detail = &state.sessions[&session].detail;
    let entry = detail
        .items
        .iter()
        .find(|item| item.kind == ItemKind::Subagent)
        .unwrap();
    assert_eq!(
        request.provider_reference, "request-7",
        "answered on the provider's own id"
    );
    assert_eq!(request.child_item_id.as_deref(), Some(entry.id.as_str()));
    assert_eq!(request.turn_id, turn);
}

#[test]
fn a_child_that_outlives_its_turn_keeps_reporting_to_that_turn() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("bg", "Explore"));
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    let entry = &subagents(&dir, &turn)[0].0;
    assert_eq!(entry["subagent"]["state"], "running");
    assert_eq!(entry["subagent"]["background"], true);
    assert_eq!(turn_status(&engine, &session, &turn), TurnStatus::Completed);

    engine.ingest_subagent(
        &session,
        None,
        None,
        child(
            "bg",
            ProviderEvent::ItemUpdated {
                completed: true,
                reference: "read-1".into(),
                item_kind: ItemKind::Tool,
                text: "Read reader.ts".into(),
                work: None,
            },
        ),
    );
    engine.ingest_subagent(
        &session,
        None,
        None,
        update("bg", |event| {
            event.state = Some(SubagentState::Completed);
            event.result = Some("reader.ts:88 returns on the first error.".into());
        }),
    );
    let entry = &subagents(&dir, &turn)[0];
    assert_eq!(entry.0["subagent"]["state"], "completed");
    assert!(entry.1);
    assert!(
        saved_items(&dir, &turn)
            .iter()
            .any(|(header, _)| header["kind"] == "tool" && header["childItemId"] == entry.0["id"]),
        "late child work is saved under its own Turn"
    );
    assert_eq!(turn_status(&engine, &session, &turn), TurnStatus::Completed);
}

#[test]
fn reports_without_a_known_child_create_nothing() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn,
        child(
            "nobody",
            ProviderEvent::Text {
                text: "orphan".into(),
            },
        ),
    );
    engine.ingest_subagent(&session, None, None, observed("late", "No Turn"));
    assert!(subagents(&dir, &turn).is_empty());
    assert!(
        !saved_items(&dir, &turn)
            .iter()
            .any(|(header, _)| header["kind"] == "assistantMessage"),
        "an unattributed child's text never becomes the parent's reply"
    );
}

#[test]
fn a_child_running_at_restart_is_saved_as_unknown() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn,
        update("ag", |event| {
            event.title = Some("Researcher".into());
            event.unreported = vec![SubagentFact::Messages, SubagentFact::Outcome];
        }),
    );
    drop(engine);
    let engine = Engine::open(
        dir.path().into(),
        std::sync::Arc::new(sphyrna_provider_test_support::ProcessProvider::new(
            std::path::PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let entry = &subagents(&dir, &turn)[0];
    assert_eq!(entry.0["subagent"]["state"], "unknown");
    assert_eq!(entry.0["subagent"]["lostAt"], "restart");
    assert_eq!(
        entry.0["subagent"]["unreported"],
        serde_json::json!(["messages", "outcome"])
    );
    assert!(entry.1);
    drop(engine);
}
