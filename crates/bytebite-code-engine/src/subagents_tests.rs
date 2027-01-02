use super::super::history_paging_tests::{live_engine_fixture, start_live_turn};
use super::super::{Engine, TurnStatus};
use bytebite_code_contracts::SubagentState;
use bytebite_code_contracts::{
    HistoryItemCollection, HistoryWindow, ItemKind, Question, SubagentFact, WorkItem, WorkStatus,
};
use bytebite_code_provider::protocol::{Outcome, ProviderEvent, SubagentEvent};
use rusqlite::Connection;
use serde_json::Value;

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
            ProviderEvent::ItemDelta {
                reference: "msg-1".into(),
                item_kind: ItemKind::AssistantMessage,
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
            ProviderEvent::ItemUpdated {
                completed: true,
                reference: "msg-1".into(),
                item_kind: ItemKind::AssistantMessage,
                text: "Child reply".into(),
                work: None,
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
        update("a", |event| {
            event.state = Some(SubagentState::Failed);
            event.result = Some("old result".into());
        }),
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
    assert!(reopened.0["subagent"]["result"].is_null());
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
    assert_eq!(request.child_title.as_deref(), Some("Ping"));
    assert_eq!(request.turn_id, turn);
}

#[test]
fn a_child_that_outlives_its_turn_keeps_reporting_to_that_turn() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn,
        update("bg", |event| {
            event.title = Some("Explore".into());
            event.background = Some(true);
        }),
    );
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
        std::sync::Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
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

fn tool(reference: &str, text: &str) -> ProviderEvent {
    ProviderEvent::ItemUpdated {
        completed: true,
        reference: reference.into(),
        item_kind: ItemKind::Tool,
        text: text.into(),
        work: None,
    }
}

fn command(reference: &str, status: WorkStatus) -> ProviderEvent {
    ProviderEvent::ItemUpdated {
        completed: status != WorkStatus::Running,
        reference: reference.into(),
        item_kind: ItemKind::CommandExecution,
        text: String::new(),
        work: Some(WorkItem {
            title: "cargo test".into(),
            status,
            output: String::new(),
            output_dropped_bytes: 0,
            changes: vec![],
            action: None,
        }),
    }
}

fn session_preview(engine: &Engine) -> Option<String> {
    engine
        .subscribe()
        .snapshot
        .sessions
        .remove(0)
        .latest_turn_preview
}

#[test]
fn a_background_child_keeps_reporting_to_its_turn_after_the_next_turn_starts() {
    let (dir, engine, session, first) = live_engine_fixture();
    engine.ingest(
        &session,
        &first,
        update("bg", |event| {
            event.title = Some("Explore".into());
            event.background = Some(true);
        }),
    );
    engine.ingest(
        &session,
        &first,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    start_live_turn(&engine, &session, "turn-next");
    engine.ingest_subagent(
        &session,
        Some("turn-next"),
        None,
        child("bg", tool("read-1", "Read reader.ts")),
    );
    engine.ingest_subagent(
        &session,
        Some("turn-next"),
        None,
        update("bg", |event| {
            event.state = Some(SubagentState::Completed);
            event.result = Some("Found it.".into());
        }),
    );
    let entry = &subagents(&dir, &first)[0];
    assert_eq!(entry.0["subagent"]["state"], "completed");
    assert!(
        saved_items(&dir, &first)
            .iter()
            .any(|(header, _)| header["kind"] == "tool" && header["childItemId"] == entry.0["id"]),
        "the child's work after the next Turn started is saved under its own Turn"
    );
    assert!(
        !saved_items(&dir, "turn-next")
            .iter()
            .any(|(header, _)| header["kind"] == "tool"),
        "and never under the active Turn"
    );
}

#[test]
fn a_confirmed_stop_interrupts_open_tool_calls_but_not_a_command() {
    let (dir, engine, session, turn) = live_engine_fixture();
    for (reference, item_kind) in [
        ("tool", ItemKind::Tool),
        ("command", ItemKind::CommandExecution),
    ] {
        engine.ingest(
            &session,
            &turn,
            ProviderEvent::ItemUpdated {
                completed: false,
                reference: reference.into(),
                item_kind,
                text: String::new(),
                work: Some(bytebite_code_contracts::WorkItem {
                    title: reference.into(),
                    status: bytebite_code_contracts::WorkStatus::Running,
                    output: String::new(),
                    output_dropped_bytes: 0,
                    changes: vec![],
                    action: None,
                }),
            },
        );
    }
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Terminal {
            outcome: Outcome::Interrupted,
        },
    );
    let items = saved_items(&dir, &turn);
    let status = |kind: &str| {
        let (header, completed) = items
            .iter()
            .find(|(header, _)| header["kind"] == kind)
            .unwrap();
        (header["work"]["status"].clone(), *completed)
    };
    assert_eq!(status("tool"), ("interrupted".into(), true));
    assert_eq!(status("commandExecution"), ("running".into(), false));
}

#[test]
fn a_turn_that_settles_without_word_of_its_foreground_children_leaves_them_unknown() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("fg", "Foreground"));
    engine.ingest(
        &session,
        &turn,
        update("bg", |event| {
            event.title = Some("Background".into());
            event.background = Some(true);
        }),
    );
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Terminal {
            outcome: Outcome::Interrupted,
        },
    );
    let children = subagents(&dir, &turn);
    let foreground = &children[0];
    assert_eq!(foreground.0["subagent"]["state"], "unknown");
    assert_eq!(foreground.0["subagent"]["lostAt"], "turn");
    assert_eq!(foreground.0["subagent"]["background"], false);
    assert!(foreground.1, "an unknown child is settled history");
    let background = &children[1];
    assert_eq!(background.0["subagent"]["state"], "running");
    assert!(!background.1);
}

#[test]
fn a_late_report_of_the_same_end_fills_what_the_end_left_out() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(
        &session,
        &turn,
        update("a", |event| event.state = Some(SubagentState::Completed)),
    );
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.state = Some(SubagentState::Completed);
            event.result = Some("Two tests fail.".into());
            event.total_tokens = Some(1200);
        }),
    );
    // A report of a different end cannot rewrite the outcome.
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.state = Some(SubagentState::Failed);
            event.failure = Some("late".into());
        }),
    );
    let entry = &subagents(&dir, &turn)[0].0["subagent"];
    assert_eq!(entry["state"], "completed");
    assert_eq!(entry["result"], "Two tests fail.");
    assert_eq!(entry["totalTokens"], 1200);
    assert!(entry.get("failure").is_none());
}

#[test]
fn an_unknown_child_cannot_be_reopened() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(
        &session,
        &turn,
        update("a", |event| event.state = Some(SubagentState::Unknown)),
    );
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.reopen = true;
            event.progress = Some("again".into());
        }),
    );
    assert_eq!(subagents(&dir, &turn)[0].0["subagent"]["state"], "unknown");
}

#[test]
fn an_invalid_child_question_never_fails_the_parent_turn() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(
        &session,
        &turn,
        child(
            "a",
            ProviderEvent::Question {
                reference: "q-1".into(),
                title: "Pick".into(),
                questions: Vec::<Question>::new(),
            },
        ),
    );
    assert_eq!(turn_status(&engine, &session, &turn), TurnStatus::Working);
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .pending_requests
            .is_empty()
    );
}

#[test]
fn child_text_never_becomes_the_sessions_preview_or_the_kept_reply() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Text {
            text: "Parent streaming".into(),
        },
    );
    engine.ingest(
        &session,
        &turn,
        child(
            "a",
            ProviderEvent::ItemDelta {
                reference: "m1".into(),
                item_kind: ItemKind::AssistantMessage,
                text: "Child streaming".into(),
            },
        ),
    );
    assert_eq!(
        session_preview(&engine).as_deref(),
        Some("Parent streaming")
    );
    // A child's finished message does not hide the parent's streaming one.
    engine.ingest(
        &session,
        &turn,
        child(
            "a",
            ProviderEvent::ItemUpdated {
                completed: true,
                reference: "m2".into(),
                item_kind: ItemKind::AssistantMessage,
                text: "Child done".into(),
                work: None,
            },
        ),
    );
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Text {
            text: " more".into(),
        },
    );
    assert_eq!(
        session_preview(&engine).as_deref(),
        Some("Parent streaming more")
    );
    engine.ingest(
        &session,
        &turn,
        update("a", |event| event.background = Some(true)),
    );
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Terminal {
            outcome: Outcome::Interrupted,
        },
    );
    let streaming: Vec<_> = saved_items(&dir, &turn)
        .into_iter()
        .filter(|(header, _)| {
            header["kind"] == "assistantMessage" && !header["childItemId"].is_null()
        })
        .filter(|(header, _)| header["text"]["preview"] == "Child streaming")
        .collect();
    assert!(
        streaming.iter().all(|(_, completed)| !completed),
        "a still-running child's message is not settled by its parent's Stop: {streaming:?}"
    );
}

#[test]
fn child_references_cannot_reach_another_childs_entry_and_bare_text_is_refused() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("foo", "Foo"));
    engine.ingest(&session, &turn, observed("subagent", "Sub"));
    engine.ingest(&session, &turn, child("subagent", tool("foo", "Sub tool")));
    engine.ingest(
        &session,
        &turn,
        child(
            "subagent",
            ProviderEvent::Text {
                text: "bare".into(),
            },
        ),
    );
    let items = saved_items(&dir, &turn);
    let foo: Vec<_> = items
        .iter()
        .filter(|(header, _)| header["subagent"]["title"] == "Foo")
        .collect();
    assert_eq!(foo.len(), 1);
    assert_eq!(foo[0].0["kind"], "subagent");
    assert!(
        items
            .iter()
            .any(|(header, _)| header["kind"] == "tool" && header["text"]["preview"] == "Sub tool")
    );
    assert!(
        !items
            .iter()
            .any(|(header, _)| header["text"]["preview"] == "bare"),
        "a child's text has its own Item reference"
    );
}

#[test]
fn child_names_are_one_plain_line() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.title = Some("\u{202e}Fix\nthe\u{0007} tests\u{2066}".into());
            event.role = Some("re\u{200f}viewer\r".into());
            event.model = Some("\u{1b}[31mhaiku".into());
            event.brief = Some("line one\nline \u{202e}two".into());
        }),
    );
    let entry = &subagents(&dir, &turn)[0].0["subagent"];
    assert_eq!(entry["title"], "Fix the tests");
    assert_eq!(entry["role"], "reviewer");
    assert_eq!(entry["model"], "[31mhaiku");
    assert_eq!(entry["brief"], "line one\nline two");
}

#[test]
fn progress_is_live_only_and_never_written_per_tick() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    // Another connection sees `data_version` change only when a write commits.
    let watcher = Connection::open(dir.path().join("history.sqlite3")).unwrap();
    let version = || -> i64 {
        watcher
            .pragma_query_value(None, "data_version", |row| row.get(0))
            .unwrap()
    };
    let before = version();
    for (progress, tokens) in [("Reading reader.rs", 400), ("Running cargo test", 900)] {
        engine.ingest(
            &session,
            &turn,
            update("a", |event| {
                event.progress = Some(progress.into());
                event.total_tokens = Some(tokens);
            }),
        );
    }
    assert_eq!(version(), before, "a progress or usage tick wrote history");
    assert!(
        subagents(&dir, &turn)[0].0["subagent"]
            .get("progress")
            .is_none(),
        "progress is not saved"
    );
    let page = engine
        .read_turn_items(
            &session,
            &turn,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap();
    let entry = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::Subagent)
        .unwrap();
    assert_eq!(
        entry.subagent.as_ref().unwrap().progress.as_deref(),
        Some("Running cargo test"),
        "the running child shows its latest progress"
    );
}

#[test]
fn a_settled_child_of_an_ended_turn_reopens_in_place() {
    let (dir, engine, session, first) = live_engine_fixture();
    engine.ingest(&session, &first, observed("a", "Ping"));
    engine.ingest(
        &session,
        &first,
        update("a", |event| event.state = Some(SubagentState::Completed)),
    );
    engine.ingest(
        &session,
        &first,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    start_live_turn(&engine, &session, "turn-next");
    // Another child's report in the next Turn must not make the index forget the first.
    engine.ingest(&session, "turn-next", observed("b", "Other"));
    engine.ingest(
        &session,
        "turn-next",
        update("a", |event| {
            event.reopen = true;
            event.state = Some(SubagentState::Running);
        }),
    );
    let entries = subagents(&dir, &first);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0["subagent"]["state"], "running");
    let next = subagents(&dir, "turn-next");
    assert_eq!(next.len(), 1, "only the other child is the next Turn's");
    assert_eq!(next[0].0["subagent"]["title"], "Other");
}

fn reopen(dir: &tempfile::TempDir) -> Engine {
    Engine::open(
        dir.path().into(),
        std::sync::Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            std::path::PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    )
}

#[test]
fn schema_thirteen_stores_migrate_and_are_fenced_from_older_readers() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(&session, &turn, child("a", tool("call-1", "Read")));
    drop(engine);
    let path = dir.path().join("history.sqlite3");
    // A schema 13 store has no child column; its activity names the child in the header.
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "DROP INDEX paging_items_child; DROP INDEX paging_items_subagents; DROP INDEX paging_items_own;
             DROP INDEX paging_items_messages;
             ALTER TABLE paging_items DROP COLUMN child_item_id; PRAGMA user_version=13;",
        )
        .unwrap();
    let engine = reopen(&dir);
    let db = Connection::open(&path).unwrap();
    let version: u32 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 17);
    let linked: Vec<(String, String)> = db
        .prepare("SELECT kind,child_item_id FROM paging_items WHERE child_item_id IS NOT NULL")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let entry = subagents(&dir, &turn)[0].0["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(linked, [("\"tool\"".to_string(), entry)]);
    let own_index = |db: &Connection| -> bool {
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='paging_items_own')",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert!(own_index(&db));
    drop(engine);
    // A schema 14 store written before the index existed gets it on open (Gemini round 3, 1.4).
    db.execute_batch("DROP INDEX paging_items_own").unwrap();
    drop(db);
    drop(reopen(&dir));
    assert!(own_index(&Connection::open(&path).unwrap()));
}

#[test]
fn a_sessions_children_read_across_turns_after_restart_with_their_requests() {
    let (dir, engine, session, first) = live_engine_fixture();
    engine.ingest(&session, &first, observed("a", "Ping"));
    engine.ingest(
        &session,
        &first,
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
    engine.ingest(
        &session,
        &first,
        update("a", |event| event.state = Some(SubagentState::Completed)),
    );
    engine.ingest(
        &session,
        &first,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    start_live_turn(&engine, &session, "turn-next");
    engine.ingest(&session, "turn-next", observed("b", "Pong"));
    engine.ingest(
        &session,
        "turn-next",
        child("b", tool("call-1", "Pong tool")),
    );
    drop(engine);
    let engine = reopen(&dir);
    let page = engine
        .read_session_subagents(&session, HistoryWindow::Latest)
        .unwrap();
    let children: Vec<_> = page
        .entries
        .iter()
        .map(|item| {
            let child = item.subagent.as_ref().unwrap();
            (item.turn_id.clone(), child.title.clone(), child.state)
        })
        .collect();
    assert_eq!(
        children,
        [
            (first.clone(), "Ping".to_string(), SubagentState::Completed),
            (
                "turn-next".to_string(),
                "Pong".to_string(),
                SubagentState::Unknown
            ),
        ]
    );
    let requests = engine
        .read_turn_requests(&session, &first, HistoryWindow::First)
        .unwrap();
    let request = &requests.entries[0];
    assert_eq!(
        request.child_item_id.as_deref(),
        Some(page.entries[0].id.as_str())
    );
    assert_eq!(request.child_title.as_deref(), Some("Ping"));
    let activity = engine
        .read_subagent_activity(&session, &page.entries[1].id, HistoryWindow::First)
        .unwrap();
    let texts: Vec<_> = activity
        .entries
        .iter()
        .map(|item| item.text.preview.clone())
        .collect();
    assert_eq!(
        texts,
        ["Pong tool"],
        "a child's own work reads by the child"
    );
    let parent = engine
        .read_turn_items(
            &session,
            "turn-next",
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap();
    assert!(
        parent
            .entries
            .iter()
            .all(|item| item.child_item_id.is_none()),
        "the parent's pages hold none of its children's work"
    );
    drop(engine);
}

#[test]
fn a_reused_reference_in_a_later_turn_is_a_new_child_there() {
    let (dir, engine, session, first) = live_engine_fixture();
    engine.ingest(&session, &first, observed("p", "First"));
    engine.ingest(
        &session,
        &first,
        update("p", |event| event.state = Some(SubagentState::Ended)),
    );
    engine.ingest(
        &session,
        &first,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    start_live_turn(&engine, &session, "turn-next");
    engine.ingest(
        &session,
        "turn-next",
        update("p", |event| {
            event.title = Some("Second".into());
            event.state = Some(SubagentState::Running);
        }),
    );
    engine.ingest(
        &session,
        "turn-next",
        child("p", tool("call-1", "Second tool")),
    );
    let earlier = subagents(&dir, &first);
    assert_eq!(earlier.len(), 1);
    assert_eq!(earlier[0].0["subagent"]["title"], "First");
    assert_eq!(earlier[0].0["subagent"]["state"], "ended");
    let next = subagents(&dir, "turn-next");
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].0["subagent"]["title"], "Second");
    assert!(
        saved_items(&dir, "turn-next")
            .iter()
            .any(|(header, _)| header["kind"] == "tool" && header["childItemId"] == next[0].0["id"])
    );
}

/// Gemini round 2, 2.1: a background child that launches its own child between Turns, or
/// after the next Turn started, records it under the Turn that launched the background child.
#[test]
fn a_background_childs_own_child_joins_its_parents_turn_between_and_after_turns() {
    let (dir, engine, session, first) = live_engine_fixture();
    engine.ingest(
        &session,
        &first,
        update("bg", |event| {
            event.title = Some("Explore".into());
            event.background = Some(true);
        }),
    );
    engine.ingest(
        &session,
        &first,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    engine.ingest_subagent(
        &session,
        None,
        None,
        update("between", |event| {
            event.parent = Some("bg".into());
            event.title = Some("Between".into());
        }),
    );
    start_live_turn(&engine, &session, "turn-next");
    engine.ingest_subagent(
        &session,
        Some("turn-next"),
        None,
        update("during", |event| {
            event.parent = Some("bg".into());
            event.title = Some("During".into());
        }),
    );
    engine.ingest_subagent(
        &session,
        Some("turn-next"),
        None,
        child("during", tool("read-1", "Read reader.ts")),
    );
    let children = subagents(&dir, &first);
    let parent = children
        .iter()
        .find(|(header, _)| header["subagent"]["title"] == "Explore")
        .map(|(header, _)| header["id"].clone())
        .unwrap();
    for title in ["Between", "During"] {
        assert!(
            children
                .iter()
                .any(|(header, _)| header["subagent"]["title"] == title
                    && header["childItemId"] == parent),
            "{title} is a child of the background child, under its Turn: {children:?}"
        );
    }
    assert!(
        saved_items(&dir, &first)
            .iter()
            .any(|(header, _)| header["kind"] == "tool"
                && header["text"]["preview"] == "Read reader.ts"),
        "the grandchild's work follows it"
    );
    assert!(
        subagents(&dir, "turn-next").is_empty(),
        "and nothing lands under the active Turn"
    );
}

/// Gemini round 2, 2.2: a background child streaming after the next Turn started reaches its
/// own Turn without rebuilding that Turn from history on every delta. Once the child's message
/// exists, the Turn's saved record (here its runtime mode text, gone) is never read again
/// for the stream, nor when the child's message is saved, so it cannot fault the engine.
#[test]
fn a_background_childs_stream_never_rebuilds_its_settled_turn() {
    let (dir, engine, session, first) = live_engine_fixture();
    engine.ingest(
        &session,
        &first,
        update("bg", |event| {
            event.title = Some("Explore".into());
            event.background = Some(true);
        }),
    );
    engine.ingest(
        &session,
        &first,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    start_live_turn(&engine, &session, "turn-next");
    let delta = |text: &str| {
        child(
            "bg",
            ProviderEvent::ItemDelta {
                reference: "say-1".into(),
                item_kind: ItemKind::AssistantMessage,
                text: text.into(),
            },
        )
    };
    engine.ingest_subagent(&session, Some("turn-next"), None, delta("Reading"));
    Connection::open(dir.path().join("history.sqlite3"))
        .unwrap()
        .execute(
            "DELETE FROM paging_texts WHERE owner_id=?1 AND field='runtimeMode'",
            [&first],
        )
        .unwrap();
    for text in [" the", " reader"] {
        engine.ingest_subagent(&session, Some("turn-next"), None, delta(text));
    }
    let storage = engine.subscribe().snapshot.storage.unwrap();
    assert!(
        storage.error.is_none(),
        "the stream faulted the engine: {storage:?}"
    );
    let state = engine.0.state.lock().unwrap();
    assert!(
        state.sessions[&session]
            .detail
            .items
            .iter()
            .any(|item| item.turn_id == first && item.text == "Reading the reader"),
        "the child's stream reached its own Turn"
    );
    drop(state);
    // A saved child Item is in none of the settled Turn's overview fields either
    // (Gemini round 3, 5.1).
    engine.ingest_subagent(
        &session,
        Some("turn-next"),
        None,
        child(
            "bg",
            ProviderEvent::ItemUpdated {
                completed: true,
                reference: "say-1".into(),
                item_kind: ItemKind::AssistantMessage,
                text: "Reading the reader".into(),
                work: None,
            },
        ),
    );
    let storage = engine.subscribe().snapshot.storage.unwrap();
    assert!(
        storage.error.is_none(),
        "the saved child Item faulted the engine: {storage:?}"
    );
    let saved: bool = Connection::open(dir.path().join("history.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM paging_items WHERE turn_id=?1 AND child_item_id IS NOT NULL AND completed=1)",
            [&first],
            |row| row.get(0),
        )
        .unwrap();
    assert!(saved, "the child's message is saved under its own Turn");
}

/// Gemini round 2, 2.6: usage reported after a child settled is its final count and is saved,
/// though usage while it runs stays live only.
#[test]
fn a_settled_childs_late_usage_is_saved() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Explore"));
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.state = Some(SubagentState::Completed);
            event.result = Some("Found it.".into());
        }),
    );
    engine.ingest(
        &session,
        &turn,
        update("a", |event| event.total_tokens = Some(1500)),
    );
    let entry = &subagents(&dir, &turn)[0].0;
    assert_eq!(entry["subagent"]["totalTokens"], 1500, "{entry}");
}

/// Gemini round 2, 2.7: a Turn's counts describe the Turn's own collections, which hold no
/// child's work. A background child's notice, plan and still-streaming reply never make the
/// completed parent Turn read as holding notices, plans or unsaved content.
#[test]
fn a_childs_work_never_counts_as_its_parent_turns_own() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn,
        update("bg", |event| {
            event.title = Some("Explore".into());
            event.background = Some(true);
        }),
    );
    for (reference, item_kind, text) in [
        ("note-1", ItemKind::Notice, "Child notice"),
        ("plan-1", ItemKind::Plan, "Child plan"),
    ] {
        engine.ingest(
            &session,
            &turn,
            child(
                "bg",
                ProviderEvent::ItemUpdated {
                    completed: true,
                    reference: reference.into(),
                    item_kind,
                    text: text.into(),
                    work: None,
                },
            ),
        );
    }
    engine.ingest(
        &session,
        &turn,
        child(
            "bg",
            ProviderEvent::ItemDelta {
                reference: "say-1".into(),
                item_kind: ItemKind::AssistantMessage,
                text: "Still reading".into(),
            },
        ),
    );
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    let page = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    let overview = page.entries.iter().find(|entry| entry.id == turn).unwrap();
    let own = engine
        .read_turn_items(
            &session,
            &turn,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap()
        .entries;
    assert_eq!(overview.item_count as usize, own.len(), "{own:?}");
    assert_eq!(overview.notice_count, 0);
    assert_eq!(overview.plan_count, 0);
    assert!(!overview.has_unfinished_message_content);
}

/// Archive applies only to a Session that is not working (owner, 2026-12-07): a
/// child still running in the background refuses it, and the runtime it runs in
/// is not ended.
#[test]
fn a_background_child_still_running_refuses_archive_until_it_ends() {
    let (dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn,
        update("bg", |event| {
            event.title = Some("Explore".into());
            event.background = Some(true);
        }),
    );
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    let archive = |command_id: &str| {
        engine.dispatch(bytebite_code_contracts::Command::ArchiveSession {
            command_id: command_id.into(),
            session_id: session.clone(),
        })
    };
    let refused = archive("archive-while-running");
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some("This session has a subagent running. Wait for it to finish, then archive.")
    );
    assert_eq!(subagents(&dir, &turn)[0].0["subagent"]["state"], "running");

    engine.ingest_subagent(
        &session,
        None,
        None,
        update("bg", |event| event.state = Some(SubagentState::Completed)),
    );
    let archived = archive("archive-after-it-ended");
    assert!(archived.accepted, "{archived:?}");
}

#[test]
fn child_preview_keeps_only_the_current_runs_completed_public_message() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, observed("a", "Review"));
    let preview = || {
        engine
            .read_session_subagents(&session, HistoryWindow::Latest)
            .unwrap()
            .entries
            .remove(0)
            .subagent
            .unwrap()
            .last_message
    };
    let say = |reference: &str, item_kind, text: &str, completed| {
        engine.ingest(
            &session,
            &turn,
            child(
                "a",
                ProviderEvent::ItemUpdated {
                    reference: reference.into(),
                    item_kind,
                    text: text.into(),
                    completed,
                    work: None,
                },
            ),
        );
    };
    say("one", ItemKind::AssistantMessage, "Checking", false);
    assert_eq!(preview(), None);
    say(
        "one",
        ItemKind::AssistantMessage,
        "Checking\nthe queue.",
        true,
    );
    engine.ingest(
        &session,
        &turn,
        update("a", |event| {
            event.progress = Some("Running /bin/zsh".into())
        }),
    );
    say("thought", ItemKind::Reasoning, "private", true);
    say("blank", ItemKind::AssistantMessage, "  ", true);
    assert_eq!(preview().as_deref(), Some("Checking the queue."));
    say("two", ItemKind::AssistantMessage, "Found the cause.", true);
    assert_eq!(preview().as_deref(), Some("Found the cause."));
    engine.ingest(
        &session,
        &turn,
        update("a", |event| event.state = Some(SubagentState::Completed)),
    );
    assert_eq!(preview().as_deref(), Some("Found the cause."));
    engine.ingest(&session, &turn, update("a", |event| event.reopen = true));
    assert_eq!(preview(), None);
}

/// A folded Turn reads the subagents it launched apart from its work, each
/// with its live state, and its overview says how many there are.
#[test]
fn a_turns_launches_read_apart_from_its_work() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    let overview = || {
        engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .unwrap()
    };
    assert_eq!(overview().launch_count, None);
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(&session, &turn, command("between", WorkStatus::Succeeded));
    engine.ingest(&session, &turn, observed("b", "Pong"));
    engine.ingest(
        &session,
        &turn,
        child("a", command("nested", WorkStatus::Running)),
    );
    engine.ingest(
        &session,
        &turn,
        update("b", |event| event.progress = Some("Reading a.rs".into())),
    );
    assert_eq!(overview().launch_count, Some(2));
    let page = engine
        .read_turn_items(
            &session,
            &turn,
            HistoryItemCollection::Launches,
            HistoryWindow::Latest,
        )
        .unwrap();
    let launches: Vec<_> = page
        .entries
        .iter()
        .map(|item| item.subagent.as_ref().unwrap())
        .map(|child| (child.title.as_str(), child.progress.as_deref()))
        .collect();
    assert_eq!(launches, [("Ping", None), ("Pong", Some("Reading a.rs"))]);
}

/// Codex waits for its own subagents in a call of the parent's Turn.
#[test]
fn a_providers_own_wait_shows_the_parent_waiting() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    let wait = || {
        engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .subagent_wait
    };
    let call = |status| ProviderEvent::ItemUpdated {
        reference: "wait".into(),
        item_kind: ItemKind::Tool,
        text: String::new(),
        completed: status != WorkStatus::Running,
        work: Some(WorkItem {
            title: bytebite_code_provider::protocol::SUBAGENT_WAIT_TITLE.into(),
            status,
            output: String::new(),
            output_dropped_bytes: 0,
            changes: vec![],
            action: None,
        }),
    };
    engine.ingest(&session, &turn, observed("a", "Ping"));
    engine.ingest(&session, &turn, command("tests", WorkStatus::Running));
    engine.ingest(&session, &turn, call(WorkStatus::Running));
    assert_eq!(wait(), None, "a command still runs beside the wait");
    engine.ingest(&session, &turn, command("tests", WorkStatus::Succeeded));
    assert!(wait().unwrap().resumed_at_ms.is_none());
    engine.ingest(&session, &turn, call(WorkStatus::Succeeded));
    assert!(wait().unwrap().resumed_at_ms.is_some());
}
