use super::*;
use bytebite_code_contracts::{
    ContentField, EngineEvent, EngineUpdate, HistoryTextValue, RequestStatus, TurnStatus,
};
use serde_json::json;

fn value(text: &str, revision: &str) -> HistoryTextValue {
    let mut end = text.len().min(512);
    while !text.is_char_boundary(end) {
        end -= 1
    }
    HistoryTextValue {
        preview: text[..end].to_owned(),
        complete: end == text.len(),
        byte_length: text.len().to_string(),
        text_ref: HistoryTextRef {
            id: "field".into(),
            revision: revision.into(),
        },
    }
}

fn turn(position: u32) -> TurnOverview {
    let text = value("test", "1");
    serde_json::from_value(json!({
        "id":format!("turn-{position}"),"sessionId":"s","position":position,
        "origin":"user","status":"working","startedAtMs":1,
        "modelProvider":text,"modelId":text,"runtimeMode":text,
        "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
        "hasUnfinishedContent":true,"hasUnfinishedMessageContent":true
    }))
    .unwrap()
}

fn page<T>(parent: Option<String>, entries: Vec<T>, sequence: u32) -> HistoryPage<T> {
    HistoryPage {
        epoch: "engine".into(),
        sequence,
        session_id: "s".into(),
        parent_id: parent,
        collection_revision: None,
        entries,
        before_cursor: None,
        after_cursor: None,
        has_older: false,
        has_newer: false,
    }
}

fn view() -> History {
    let turn = turn(1);
    let control:SessionControl = serde_json::from_value(json!({
        "epoch":"engine","sequence":15,"sessionId":"s",
        "summary":{
            "id":"s","title":"Current","workspace":"/test","provider":"test","providerInstance":"test",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
        },
        "latestTurn": turn, "runtimePresent":true, "pendingRequests":[]
    })).unwrap();
    let item: HistoryItem = serde_json::from_value(json!({
        "id":"reply","sessionId":"s","turnId":"turn-1","position":1,
        "kind":"assistantMessage","completed":false,"createdAtMs":1,
        "text":value(&"a".repeat(512),"1")
    }))
    .unwrap();
    let mut turns = page(None, vec![turn], 10);
    turns.before_cursor = Some("edge".into());
    turns.has_older = true;
    History::from_page(
        control,
        TurnPage {
            launches: Default::default(),
            size: Default::default(),
            cursor: None,
            turns,
            children: vec![(
                page(Some("turn-1".into()), vec![item], 12),
                page(Some("turn-1".into()), vec![], 14),
            )],
        },
    )
}

fn delegated(id: &str, position: u32, turn: &str, session: &str, status: &str) -> HistoryItem {
    serde_json::from_value(json!({
        "id":id, "sessionId":"s", "turnId":turn, "position":position,
        "kind":"subagent", "completed":status != "running", "createdAtMs":1,
        "text":value("", "1"), "subagent":{"state":status, "origin":"delegated",
            "childSessionId":session, "taskId":id, "title":id, "startedAtMs":1}
    }))
    .unwrap()
}

#[test]
fn a_folded_launch_survives_paging_back_beyond_the_session_list() {
    let mut h = view();
    let mut old = turn(0);
    old.launch_count = Some(2);
    let first = delegated("first", 0, &old.id, "worker", "completed");
    let other = delegated("other", 1, &old.id, "retired", "completed");
    let last = delegated("later", 2, "turn-1", "worker", "running");
    h.apply(&EngineEvent {
        sequence: 16,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(last),
        },
    });
    let older = TurnPage {
        launches: Default::default(),
        size: Default::default(),
        cursor: Some(Boundary::Cursor("edge".into())),
        turns: page(None, vec![old], 17),
        children: vec![(
            page(Some("turn-0".into()), vec![first, other], 17),
            page(Some("turn-0".into()), vec![], 17),
        )],
    };
    assert_eq!(h.prepend(older), 1);
    assert_eq!(h.launches("turn-0"), ["first", "other"]);
    assert_eq!(h.inspection_target("first").unwrap().0, "later");
    assert_eq!(h.inspection_target("other").unwrap().0, "other");
    assert_eq!(h.latest_child("retired"), None);
    assert!(!h.current_child("other"));
    assert_eq!(h.child_line("first").unwrap().title, "first");
    assert!(h.carries_child("first"));
    assert_eq!(h.child_for_task("first"), Some("first"));
    assert_eq!(h.latest_child("worker"), Some("later"));
    assert_eq!(h.children_at_work(), ["later"]);
}

#[test]
fn launch_pages_stop_at_an_epoch_change_and_do_not_regress_a_live_result() {
    let mut h = view();
    let turn = turn(1);
    let row = |id, position, status| delegated(id, position, &turn.id, "worker", status);
    let current = row("new", 3, "completed");
    h.apply(&EngineEvent {
        sequence: 25,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(current),
        },
    });
    let items = page(Some(turn.id.clone()), vec![], 12);
    let mut launches = children::Launches::default();
    let mut pages = 0;
    launches.walk(&turn, &items, |window| {
        pages += 1;
        let mut result = match window {
            HistoryWindow::Latest => {
                page(Some(turn.id.clone()), vec![row("new", 3, "running")], 18)
            }
            HistoryWindow::Before { cursor } if cursor == "3" => page(
                Some(turn.id.clone()),
                vec![row("first", 2, "completed")],
                19,
            ),
            HistoryWindow::Before { cursor } if cursor == "2" => {
                let mut foreign = page(
                    Some(turn.id.clone()),
                    vec![row("foreign", 1, "completed")],
                    20,
                );
                foreign.epoch = "different".into();
                foreign
            }
            _ => panic!("unexpected launch cursor"),
        };
        result.before_cursor = Some(result.entries[0].position.to_string());
        result.has_older = true;
        Some(result)
    });
    h.children.include(launches);
    assert_eq!(pages, 3);
    assert_eq!(h.launches(&turn.id), ["first", "new"]);
    assert!(h.children_at_work().is_empty());
    assert!(h.child_line("new").unwrap().state.is_terminal());
    assert!(!h.carries_child("foreign"));
    h.children.forget(&turn.id);
    assert!(!h.carries_child("first"));
    assert!(h.carries_child("new"));
}

#[test]
fn offline_jump_can_reach_a_turn_read_after_the_transcript() {
    let mut history = view();
    // The transcript saw turn 1 at sequence 10, the control saw turn 2 at 15.
    history.control.latest_turn = Some(turn(2));
    assert!(!history.needs_latest_read(true));
    assert!(history.needs_latest_read(false));

    // A late event can still fill the gap even if it predates the control.
    history.apply(&EngineEvent {
        sequence: 14,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(2)),
        },
    });
    assert_eq!(history.turns.last().unwrap().id, "turn-2");
    assert!(!history.needs_latest_read(false));
}

#[test]
fn buffered_fragment_uses_item_fence_and_keeps_a_matching_final_answer() {
    let mut view = view();
    let full = format!("{}🦈", "a".repeat(512));
    let mut event = EngineEvent {
        sequence: 12,
        update: EngineUpdate::ContentAppended {
            session_id: "s".into(),
            item_id: "reply".into(),
            field: ContentField::Text,
            previous_revision: "1".into(),
            value: value(&full, "2"),
            fragment: "🦈".into(),
            trim_start_bytes: 0,
            output_dropped_bytes: None,
        },
    };
    view.apply(&event);
    assert_eq!(view.items["turn-1"][0].text.preview.len(), 512);
    event.sequence = 13;
    view.apply(&event);
    view.apply(&event);
    assert_eq!(view.items["turn-1"][0].text.preview, full);
    let mut answer = view.items["turn-1"][0].clone();
    answer.completed = true;
    answer.text = value(&full, "2");
    view.apply(&EngineEvent {
        sequence: 16,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(answer.clone()),
        },
    });
    let mut settled = turn(1);
    settled.status = TurnStatus::Completed;
    settled.final_assistant_message = Some(answer);
    view.apply(&EngineEvent {
        sequence: 17,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(settled),
        },
    });
    assert_eq!(
        view.turns[0]
            .final_assistant_message
            .as_ref()
            .unwrap()
            .text
            .preview,
        full
    );
    assert_eq!(
        view.control.latest_turn.unwrap().status,
        TurnStatus::Completed
    );
}

#[test]
fn reply_pages_survive_only_contiguous_appends() {
    let mut h = view();
    let base = 512 * 1024;
    let mut reply = h.items["turn-1"][0].clone();
    reply.text = value(&"a".repeat(base + 1), "1");
    h.apply(&EngineEvent {
        sequence: 15,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(reply),
        },
    });
    let initial = h.item_sequence("turn-1", "reply");
    let unchanged = h.items["turn-1"][0].text.clone();
    h.apply(&EngineEvent {
        sequence: 16,
        update: EngineUpdate::ContentAppended {
            session_id: "s".into(),
            item_id: "reply".into(),
            field: ContentField::Text,
            previous_revision: unchanged.text_ref.revision.clone(),
            value: unchanged,
            fragment: String::new(),
            trim_start_bytes: 0,
            output_dropped_bytes: None,
        },
    });
    assert_eq!(h.item_sequence("turn-1", "reply"), initial);
    let mut append = |sequence, previous: &str, revision: &str, bytes: usize| {
        let mut next = value(&"a".repeat(513), revision);
        next.byte_length = bytes.to_string();
        h.apply(&EngineEvent {
            sequence,
            update: EngineUpdate::ContentAppended {
                session_id: "s".into(),
                item_id: "reply".into(),
                field: ContentField::Text,
                previous_revision: previous.into(),
                value: next,
                fragment: "🦈".into(),
                trim_start_bytes: 0,
                output_dropped_bytes: None,
            },
        });
        h.item_sequence("turn-1", "reply")
    };
    assert_eq!(append(17, "1", "2", base + 5), initial);
    assert_eq!(append(18, "2", "3", base + 9), initial);
    assert_eq!(append(19, "3", "4", base + 5), Some(19));
    assert_eq!(append(20, "2", "5", base + 9), Some(20));
    assert_eq!(append(21, "5", "5", base + 13), Some(21));
    assert_eq!(append(22, "5", "6", base + 17), Some(21));
}

#[test]
fn an_empty_reply_growing_past_512_kib_stays_paged_after_settlement() {
    let mut h = view();
    let mut sequence = 20;
    let mut answer = h.items["turn-1"][0].clone();
    answer.text = value("", &sequence.to_string());
    h.apply(&EngineEvent {
        sequence,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(answer.clone()),
        },
    });
    h.recount();

    let mut text = String::new();
    let mut append = |h: &mut History, fragment: &str| {
        let previous_revision = sequence.to_string();
        sequence += 1;
        text.push_str(fragment);
        h.apply(&EngineEvent {
            sequence,
            update: EngineUpdate::ContentAppended {
                session_id: "s".into(),
                item_id: "reply".into(),
                field: ContentField::Text,
                previous_revision,
                value: value(&text, &sequence.to_string()),
                fragment: fragment.into(),
                trim_start_bytes: 0,
                output_dropped_bytes: None,
            },
        });
    };
    let page = "a".repeat(16 * 1024);
    for _ in 0..32 {
        append(&mut h, &page);
    }
    let at_limit = &h.items["turn-1"][0].text;
    assert!(at_limit.complete);
    assert_eq!(at_limit.preview.len(), 512 * 1024);

    append(&mut h, "🦈");
    let expected = value(&text, &sequence.to_string());
    let live = &h.items["turn-1"][0].text;
    assert!(!live.complete);
    assert_eq!(live, &expected);
    assert_eq!(History::text_pages(live), Some(33));
    let charged = h.bytes;
    h.recount();
    assert_eq!(charged, h.bytes);

    // Settlement repeats the same revision in both the item and turn header.
    answer.completed = true;
    answer.text = expected.clone();
    h.apply(&EngineEvent {
        sequence: sequence + 1,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(answer.clone()),
        },
    });
    let mut settled = turn(1);
    settled.status = TurnStatus::Completed;
    settled.final_assistant_message = Some(answer);
    h.apply(&EngineEvent {
        sequence: sequence + 2,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(settled),
        },
    });
    assert_eq!(h.items["turn-1"][0].text, expected);
    let final_reply = h.turns[0].final_assistant_message.as_ref().unwrap();
    assert_eq!(final_reply.text, expected);
    assert!(History::needs_message_pages(&final_reply.text));
}

#[test]
fn older_page_cannot_demote_control_or_restore_a_closed_request() {
    let mut view = view();
    let request = serde_json::from_value(json!({
        "id":"request","turnId":"turn-1","providerReference":"provider",
        "title":"Approve","subject":"operation","isCommand":false,"reason":"","scope":"",
        "details":"","options":[],"status":"pending","responseSubmitted":false,"uncertain":false
    }))
    .unwrap();
    let mut history:HistoryRequest = serde_json::from_value(json!({
        "id":"request","turnId":"turn-1","position":0,"status":"pending",
        "isQuestion":false,"hasSelectedOption":false,"responseSubmitted":false,"uncertain":false,
        "title":value("approve","1"),"subject":value("operation","1"),"questionCount":0,"hasAnswers":false
    })).unwrap();
    let pending = EngineEvent {
        sequence: 16,
        update: EngineUpdate::RequestChanged {
            session_id: "s".into(),
            history: Box::new(history.clone()),
            request: Some(Box::new(request)),
        },
    };
    let receipts = view.request_sequence("turn-1").unwrap();
    view.apply(&pending);
    assert_eq!(view.control.pending_requests.len(), 1);
    assert_eq!(view.request_sequence("turn-1"), Some(receipts));
    assert_eq!(view.request_count(&view.turns[0]), 1);
    history.status = RequestStatus::Resolved;
    view.apply(&EngineEvent {
        sequence: 17,
        update: EngineUpdate::RequestChanged {
            session_id: "s".into(),
            history: Box::new(history),
            request: None,
        },
    });
    view.apply(&pending);
    let settled = view.request_sequence("turn-1").unwrap();
    assert!(settled > receipts);
    let mut wrong = view.requests["turn-1"][0].clone();
    wrong.id = "different-at-the-same-position".into();
    view.apply(&EngineEvent {
        sequence: 18,
        update: EngineUpdate::RequestChanged {
            session_id: "s".into(),
            history: Box::new(wrong),
            request: None,
        },
    });
    assert_eq!(view.request_sequence("turn-1"), Some(settled));
    assert_eq!(view.requests["turn-1"][0].id, "request");
    let older = || TurnPage {
        launches: Default::default(),
        size: Default::default(),
        cursor: Some(Boundary::Cursor("edge".into())),
        turns: page(None, vec![turn(0)], 15),
        children: vec![(
            page(Some("turn-0".into()), vec![], 15),
            page(Some("turn-0".into()), vec![], 15),
        )],
    };
    let mut expired = older();
    expired.turns.epoch = "previous".into();
    assert_eq!(view.prepend(expired), 0);
    assert_eq!(view.prepend(older()), 1);
    assert_eq!(view.prepend(older()), 0);
    assert!(view.control.pending_requests.is_empty());
    assert_eq!(view.requests["turn-1"][0].status, RequestStatus::Resolved);
    assert_eq!(view.control.latest_turn.unwrap().position, 1);
    assert_eq!(view.turns[0].position, 0);
}

#[test]
fn newer_requests_remain_reachable_when_the_turn_overview_lags_one_page() {
    let mut view = view();
    let mut older = turn(0);
    older.request_count = 100;
    let entries = (0..100)
        .map(|i| {
            serde_json::from_value::<HistoryRequest>(json!({
                "id":format!("request-{i}"),"turnId":"turn-0","position":i,"status":"resolved",
                "isQuestion":false,"hasSelectedOption":false,"responseSubmitted":false,
                "uncertain":false,"title":value("approve","1"),"subject":value("operation","1"),
                "questionCount":0,"hasAnswers":false
            }))
            .unwrap()
        })
        .collect();
    // Another request arrived after reading the overview but before the
    // first request page. The event is already covered by the page sequence.
    let mut requests = page(Some(older.id.clone()), entries, 17);
    requests.has_newer = true;
    requests.after_cursor = Some("next".into());
    let mut later = requests.entries.last().unwrap().clone();
    later.id = "request-100".into();
    later.position = 100;
    assert_eq!(
        view.prepend(TurnPage {
            launches: Default::default(),
            size: Default::default(),
            cursor: Some(Boundary::Cursor("edge".into())),
            turns: page(None, vec![older], 16),
            children: vec![(page(Some("turn-0".into()), vec![], 16), requests)],
        }),
        1
    );
    view.apply(&EngineEvent {
        sequence: 17,
        update: EngineUpdate::RequestChanged {
            session_id: "s".into(),
            history: Box::new(later),
            request: None,
        },
    });
    assert_eq!(view.requests["turn-0"].len(), 100);
    assert!(view.request_count(&view.turns[0]) > view.requests["turn-0"].len());
}

#[test]
fn a_run_of_appends_ends_with_a_replaced_or_trimmed_reply() {
    fn append(
        h: &mut History,
        previous: &str,
        next: HistoryTextValue,
        fragment: &str,
        trim: u32,
    ) -> Option<u64> {
        h.apply(&EngineEvent {
            sequence: h.through.max(h.control.sequence) + 1,
            update: EngineUpdate::ContentAppended {
                session_id: "s".into(),
                item_id: "reply".into(),
                field: ContentField::Text,
                previous_revision: previous.into(),
                value: next,
                fragment: fragment.into(),
                trim_start_bytes: trim,
                output_dropped_bytes: None,
            },
        });
        h.text_run(h.item("reply").unwrap())
    }
    fn replace(h: &mut History, text: HistoryTextValue) -> Option<u64> {
        let mut item = h.item("reply").unwrap().clone();
        item.text = text;
        h.apply(&EngineEvent {
            sequence: h.through.max(h.control.sequence) + 1,
            update: EngineUpdate::ItemChanged {
                session_id: "s".into(),
                item: Box::new(item),
            },
        });
        h.text_run(h.item("reply").unwrap())
    }

    let mut h = view();
    assert_eq!(replace(&mut h, value("One", "a")), None);
    let first = append(&mut h, "a", value("One two", "b"), " two", 0);
    assert!(first.is_some());
    // Past the preview the text goes on in place.
    let rest = "é".repeat(400);
    let whole = format!("One two{rest}");
    assert_eq!(append(&mut h, "b", value(&whole, "c"), &rest, 0), first);
    let item = h.item("reply").unwrap();
    assert_eq!(item.text.preview, whole);

    // Another text of the same length must be compared again.
    assert_eq!(replace(&mut h, value("Ten six", "d")), None);
    let second = append(&mut h, "d", value("Ten six!", "e"), "!", 0);
    assert!(second.is_some() && second != first);
    // A text that lost its start does not begin with the earlier one.
    assert_eq!(append(&mut h, "e", value("n six!?", "f"), "?", 2), None);
}

#[test]
fn trimmed_utf8_and_mismatched_revisions_never_join_unrelated_content() {
    let tail = "b".repeat(509);
    let mut body = value(&format!("é{tail}"), "1");
    let expected = format!("{tail}🦈");
    text::append(
        &mut body,
        "1",
        &value(&expected, "2"),
        "🦈",
        2,
        ContentField::Text,
    );
    assert_eq!(body.preview, expected);
    assert!(body.complete);
    let replacement = value(&"c".repeat(600), "4");
    text::append(
        &mut body,
        "missing",
        &replacement,
        "tail",
        0,
        ContentField::Text,
    );
    assert_eq!(body, replacement);
    assert!(!body.complete);
}

fn call() -> HistoryItem {
    let mut item: HistoryItem = serde_json::from_value(json!({
        "id":"call","sessionId":"s","turnId":"turn-1","position":0,
        "kind":"tool","completed":true,"createdAtMs":1,
        "text":value(r#"{"path":"src/main.rs"}"#,"input"),
        "work":{
            "title":value("cat src/main.rs\ncat src/lib.rs","command"),
            "status":"succeeded","output":value(&"b".repeat(640),"output"),
            "outputDroppedBytes":42,"changeCount":2,
            "action":{"kind":"command","target":"cat src/main.rs…","intent":"Check source"}
        }
    }))
    .unwrap();
    item.text.text_ref.id = "input".into();
    let work = item.work.as_mut().unwrap();
    work.output.text_ref.id = "output".into();
    work.title.text_ref.id = "title".into();
    item
}

fn older_call() -> History {
    let mut h = view();
    h.item_before
        .insert("turn-1".into(), Boundary::Cursor("older".into()));
    let mut wrong = call();
    wrong.turn_id = "turn-0".into();
    for (item, expected) in [(wrong, 0), (call(), 1)] {
        assert_eq!(
            h.prepend_items(OlderItems {
                cursor: Boundary::Cursor("older".into()),
                page: page(Some("turn-1".into()), vec![item], 19),
            }),
            expected
        );
    }
    h
}

#[test]
fn old_tool_reads_show_original_input_and_cannot_resurrect_deleted_output() {
    use tools::{Loaded, Target};
    let mut h = older_call();
    let item = h.items["turn-1"][0].clone();
    assert_eq!(
        tools::input(&item).unwrap().preview,
        "cat src/main.rs\ncat src/lib.rs"
    );
    let output = tools::output(&item).unwrap();
    let request = h
        .tool_request(&item, Target::Field(output.clone()))
        .unwrap();
    let full = HistoryTextValue {
        preview: "b".repeat(640),
        complete: true,
        ..output.clone()
    };
    h.install_tool(&request, Loaded::Field(full.clone()))
        .unwrap();
    assert_eq!(tools::output(&h.items["turn-1"][0]), Some(&full));
    assert!(!h.current_tool(&request));

    let mut deleted = item;
    let work = deleted.work.as_mut().unwrap();
    work.action = None;
    work.output_deleted_at_ms = Some(110.);
    h.apply(&EngineEvent {
        sequence: 20,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(deleted),
        },
    });
    let row = &h.items["turn-1"][0];
    assert_eq!(tools::input(row), Some(&row.text));
    assert!(tools::output(row).is_none());
    assert!(h.install_tool(&request, Loaded::Field(full)).is_err());
    assert_eq!(
        tools::output_prefix(u32::MAX),
        "[Output truncated: at least 4294967295 bytes dropped]\n"
    );
}

fn changes(
    position: u32,
    revision: &str,
) -> HistoryPage<bytebite_code_contracts::HistoryFileChange> {
    let mut page = page(
        Some("call".into()),
        vec![bytebite_code_contracts::HistoryFileChange {
            id: format!("file-{position}"),
            position,
            path: value("src/main.rs", "path"),
            change: value("add", "type"),
            diff: value("recorded", "diff"),
        }],
        20,
    );
    page.collection_revision = Some(revision.into());
    page.has_older = position != 0;
    page.has_newer = position == 0;
    page.before_cursor = Some("previous".into());
    page.after_cursor = Some("next".into());
    page
}

#[test]
fn change_navigation_keeps_one_page_and_rejects_swapped_revisions_and_old_results() {
    use tools::{Loaded, Target};
    let mut h = older_call();
    let item = h.items["turn-1"][0].clone();
    let first = h
        .tool_request(&item, Target::Files(HistoryWindow::First))
        .unwrap();
    let mut foreign = changes(0, "a");
    foreign.session_id = "another".into();
    assert!(h.install_tool(&first, Loaded::Files(foreign)).is_err());
    h.install_tool(&first, Loaded::Files(changes(0, "a")))
        .unwrap();
    let size = h.entries();
    let next = h
        .tool_request(
            &item,
            Target::Files(HistoryWindow::After {
                cursor: "next".into(),
            }),
        )
        .unwrap();
    assert!(
        h.install_tool(&next, Loaded::Files(changes(1, "b")))
            .is_err()
    );
    assert_eq!(h.changes("call").unwrap().entries[0].position, 0);
    h.install_tool(&next, Loaded::Files(changes(1, "a")))
        .unwrap();
    assert_eq!(h.entries(), size);
    let back = h
        .tool_request(
            &item,
            Target::Files(HistoryWindow::Before {
                cursor: "previous".into(),
            }),
        )
        .unwrap();
    h.install_tool(&back, Loaded::Files(changes(0, "a")))
        .unwrap();
    assert_eq!(h.changes("call").unwrap().entries[0].position, 0);
    h.apply(&EngineEvent {
        sequence: 21,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(item),
        },
    });
    assert!(h.changes("call").is_none());
    assert!(
        h.install_tool(&next, Loaded::Files(changes(1, "a")))
            .is_err()
    );
    assert!(
        h.install_tool(&first, Loaded::Files(changes(0, "a")))
            .is_err()
    );
}

#[test]
fn streamed_output_supersedes_in_flight_text_without_invalidating_file_pages() {
    use tools::{Loaded, Target};
    let mut h = older_call();
    let item = h.items["turn-1"][0].clone();
    let first = h
        .tool_request(&item, Target::Files(HistoryWindow::First))
        .unwrap();
    h.install_tool(&first, Loaded::Files(changes(0, "a")))
        .unwrap();
    let before = tools::output(&item).unwrap();
    let request = h
        .tool_request(&item, Target::Field(before.clone()))
        .unwrap();
    let mut next = value("replacement", "new");
    next.text_ref.id = before.text_ref.id.clone();
    h.apply(&EngineEvent {
        sequence: 21,
        update: EngineUpdate::ContentAppended {
            session_id: "s".into(),
            item_id: item.id.clone(),
            field: ContentField::Output,
            previous_revision: before.text_ref.revision.clone(),
            value: next.clone(),
            fragment: next.preview.clone(),
            trim_start_bytes: 640,
            output_dropped_bytes: Some(682),
        },
    });
    let call = &h.items["turn-1"][0];
    assert_eq!(tools::output(call), Some(&next));
    assert_eq!(call.work.as_ref().unwrap().output_dropped_bytes, 682);
    assert!(!h.current_tool(&request));
    assert_eq!(
        h.changes("call").unwrap().entries[0].diff.preview,
        "recorded"
    );
}

#[test]
fn a_live_output_switches_to_pages_without_charging_old_bytes() {
    let mut h = older_call();
    let mut item = h.items["turn-1"][0].clone();
    item.completed = false;
    let mut original = value("", "empty");
    original.text_ref.id = "output".into();
    item.work.as_mut().unwrap().output = original;
    h.apply(&EngineEvent {
        sequence: 20,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(item),
        },
    });
    h.recount();
    let mut text = String::new();
    for sequence in 21..=87 {
        let previous_revision = h.items["turn-1"][0]
            .work
            .as_ref()
            .unwrap()
            .output
            .text_ref
            .revision
            .clone();
        let fragment = "a\t🦈\n\"".repeat(128);
        text.push_str(&fragment);
        let mut next = value(&text, &sequence.to_string());
        next.text_ref.id = "output".into();
        h.apply(&EngineEvent {
            sequence,
            update: EngineUpdate::ContentAppended {
                session_id: "s".into(),
                item_id: "call".into(),
                field: ContentField::Output,
                previous_revision,
                value: next,
                fragment,
                trim_start_bytes: 0,
                output_dropped_bytes: Some(42),
            },
        });
        let output = tools::output(&h.items["turn-1"][0]).unwrap();
        if text.len() <= 64 * 1024 {
            assert!(output.complete);
            assert_eq!(output.preview, text);
        } else {
            assert_eq!(History::tool_pages(output), Some(5));
            assert!(output.preview.len() <= 512);
        }
    }
    let charged = h.bytes;
    h.recount();
    assert_eq!(
        charged, h.bytes,
        "discarded text must not consume the live budget"
    );
}

#[test]
fn output_snapshots_survive_appends_but_not_trim_or_replacement() {
    use tools::Target;

    let mut h = older_call();
    let mut item = h.items["turn-1"][0].clone();
    let mut text = "b".repeat(5 * 16 * 1024);
    let mut field = value(&text, "start");
    field.text_ref.id = "output".into();
    item.work.as_mut().unwrap().output = field.clone();
    h.apply(&EngineEvent {
        sequence: 20,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(item.clone()),
        },
    });
    let pending = h.tool_request(&item, Target::Field(field.clone())).unwrap();
    let mut partial = None;
    for sequence in 21..=25 {
        let trim = u32::from(sequence == 25);
        text.drain(..trim as usize);
        text.push_str("bb");
        let previous_revision = field.text_ref.revision;
        field = value(&text, &sequence.to_string());
        field.text_ref.id = "output".into();
        h.apply(&EngineEvent {
            sequence,
            update: EngineUpdate::ContentAppended {
                session_id: "s".into(),
                item_id: item.id.clone(),
                field: ContentField::Output,
                previous_revision,
                value: field.clone(),
                fragment: "bb".into(),
                trim_start_bytes: trim,
                output_dropped_bytes: Some(42 + trim),
            },
        });
        assert!(!h.current_tool(&pending));
        assert_eq!(h.current_output_prefix(&pending), trim == 0);
        if let Some(request) = &partial {
            assert_eq!(h.current_output_prefix(request), trim == 0);
        } else {
            partial = h.tool_request(&h.items["turn-1"][0], Target::Field(field.clone()));
            assert!(partial.is_some());
        }
    }
    let item = h.items["turn-1"][0].clone();
    let pending = h.tool_request(&item, Target::Field(field)).unwrap();
    let mut replacement = item;
    let output = &mut replacement.work.as_mut().unwrap().output;
    output.text_ref.revision = "replacement".into();
    output.byte_length = (text.len() + 1).to_string();
    h.apply(&EngineEvent {
        sequence: 26,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(replacement),
        },
    });
    assert!(!h.current_output_prefix(&pending));
}

fn stream_item(history: &mut History, position: u32) {
    let mut item = history.items["turn-1"][0].clone();
    item.id = format!("item-{position}");
    item.position = position;
    history.apply(&EngineEvent {
        sequence: position + 20,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(item),
        },
    });
}

#[test]
fn long_live_turn_can_page_back_without_rejoining_across_a_gap() {
    let mut h = view();
    for position in 2..=1_000 {
        stream_item(&mut h, position);
    }
    let expired = h.item_before["turn-1"].clone();
    for position in 1_001..=1_115 {
        stream_item(&mut h, position);
    }
    let first = h.items["turn-1"][0].clone();
    let boundary = h.item_before["turn-1"].clone();
    assert_eq!(
        boundary,
        Boundary::Anchor {
            id: first.id.clone(),
            position: first.position
        }
    );
    assert!(!h.has_newer);
    let older = |cursor, sequence| {
        let mut page = page(
            Some("turn-1".into()),
            (first.position - 100..first.position)
                .map(|position| {
                    let mut item = first.clone();
                    item.id = format!("item-{position}");
                    item.position = position;
                    item
                })
                .collect(),
            sequence,
        );
        page.has_older = true;
        page.before_cursor = Some("previous-page".into());
        OlderItems { cursor, page }
    };
    assert_eq!(h.prepend_items(older(expired, 1_135)), 0);
    assert_eq!(h.prepend_items(older(boundary.clone(), 17)), 0);
    let mut stale = older(boundary.clone(), 1_135);
    stale.page.epoch = "expired".into();
    assert_eq!(h.prepend_items(stale), 0);
    assert_eq!(h.prepend_items(older(boundary.clone(), 1_135)), 100);
    assert_eq!(h.prepend_items(older(boundary, 1_135)), 0);
    assert!(h.has_newer);
    assert_eq!(h.items["turn-1"][100].id, first.id);
    stream_item(&mut h, 1_116);
    assert!(
        h.items["turn-1"]
            .windows(2)
            .all(|rows| rows[0].position + 1 == rows[1].position)
    );
    assert!(h.entries() <= ENTRY_LIMIT && h.bytes <= BYTE_LIMIT);
    h.apply(&EngineEvent {
        sequence: 1_137,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(2)),
        },
    });
    assert_eq!(h.turns.len(), 1);
    assert_eq!(h.control.latest_turn.as_ref().unwrap().position, 2);
    assert!(h.control.runtime_present);
}

#[test]
fn evicted_turn_boundary_can_move_back_without_demoting_live_control() {
    let mut h = view();
    for position in 2..=999 {
        stream_item(&mut h, position);
    }
    h.apply(&EngineEvent {
        sequence: 1_020,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(2)),
        },
    });
    let boundary = h.before.clone();
    assert_eq!(
        boundary,
        Some(Boundary::Anchor {
            id: "turn-2".into(),
            position: 2
        })
    );
    let older = |cursor| TurnPage {
        launches: Default::default(),
        size: Default::default(),
        cursor,
        turns: page(None, vec![turn(1)], 1_020),
        children: vec![(
            page(Some("turn-1".into()), vec![], 1_020),
            page(Some("turn-1".into()), vec![], 1_020),
        )],
    };
    assert_eq!(h.prepend(older(Some(Boundary::Cursor("edge".into())))), 0);
    assert_eq!(h.prepend(older(boundary)), 1);
    assert_eq!(h.turns[0].position, 1);
    assert_eq!(h.control.latest_turn.as_ref().unwrap().position, 2);
    assert!(!h.has_newer);
}

fn outside_fragment(item_id: &str, sequence: u32) -> EngineEvent {
    EngineEvent {
        sequence,
        update: EngineUpdate::ContentAppended {
            session_id: "s".into(),
            item_id: item_id.into(),
            field: ContentField::Text,
            previous_revision: "1".into(),
            value: value("updated", "2"),
            fragment: "d".into(),
            trim_start_bytes: 0,
            output_dropped_bytes: None,
        },
    }
}

#[test]
fn unloaded_fragments_fence_only_the_affected_history_rows() {
    let mut h = view();
    h.has_newer = true;
    let cursor = Boundary::Cursor("older".into());
    h.item_before.insert("turn-1".into(), cursor.clone());
    let activity = || OlderItems {
        cursor: cursor.clone(),
        page: page(Some("turn-1".into()), vec![call()], 20),
    };
    let previous = |id: &str| {
        let mut item = call();
        item.id = id.into();
        item.turn_id = "turn-0".into();
        TurnPage {
            launches: Default::default(),
            size: Default::default(),
            cursor: Some(Boundary::Cursor("edge".into())),
            turns: page(None, vec![turn(0)], 20),
            children: vec![(
                page(Some("turn-0".into()), vec![item], 20),
                page(Some("turn-0".into()), vec![], 20),
            )],
        }
    };
    for seq in 21..=500 {
        h.apply(&outside_fragment("stream", seq));
    }
    assert_eq!(h.try_prepend(previous("stream"), 0), Err(PageError::Stale));
    assert_eq!(h.try_prepend(previous("archived"), 0), Ok(1));
    assert_eq!(h.try_prepend_items(activity()), Ok(1));

    let mut h = view();
    h.item_before.insert("turn-1".into(), cursor.clone());
    h.apply(&outside_fragment("call", 21));
    assert_eq!(h.try_prepend_items(activity()), Err(PageError::Stale));
    assert_eq!(h.items["turn-1"][0].id, "reply");
}

#[test]
fn reading_keeps_the_first_activity_while_live_control_advances() {
    let mut h = view();
    for position in 2..=999 {
        stream_item(&mut h, position);
    }
    let window = h.window();
    let mut extra = call();
    extra.position = 1_000;
    h.apply_visible(
        &EngineEvent {
            sequence: 1_020,
            update: EngineUpdate::ItemChanged {
                session_id: "s".into(),
                item: Box::new(extra),
            },
        },
        Some(1),
    );
    assert!(h.has_newer);
    assert_eq!(h.items["turn-1"][0].id, "reply");
    assert_eq!(h.items["turn-1"].last().unwrap().position, 999);
    h.apply_visible(
        &EngineEvent {
            sequence: 1_021,
            update: EngineUpdate::TurnChanged {
                session_id: "s".into(),
                turn: Box::new(turn(2)),
            },
        },
        Some(1),
    );
    assert_eq!(h.window(), window);
    assert_eq!(h.control.latest_turn.as_ref().unwrap().position, 2);
    assert!(h.entries() <= ENTRY_LIMIT);
}

#[test]
fn a_reader_inside_the_live_turn_keeps_it_when_new_activity_fills_the_page() {
    let mut h = view();
    for position in 2..=997 {
        stream_item(&mut h, position);
    }
    h.apply(&EngineEvent {
        sequence: 1_020,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(2)),
        },
    });
    let mut item = h.items["turn-1"][0].clone();
    item.turn_id = "turn-2".into();
    for position in 1..=2 {
        item.position = position;
        item.id = format!("live-{position}");
        h.apply_visible(
            &EngineEvent {
                sequence: 1_020 + position,
                update: EngineUpdate::ItemChanged {
                    session_id: "s".into(),
                    item: Box::new(item.clone()),
                },
            },
            Some(2),
        );
    }
    assert_eq!(h.turns[0].id, "turn-2");
    assert_eq!(h.items["turn-2"][0].id, "live-1");
    assert_eq!(h.items["turn-2"][1].id, "live-2");
    assert!(h.before.is_some() && !h.has_newer);
    assert!(h.entries() <= ENTRY_LIMIT);
}

#[test]
fn a_prefetch_cannot_evict_the_last_visible_turn_to_make_room() {
    let mut h = view();
    for position in 2..=999 {
        stream_item(&mut h, position);
    }
    let cursor = h.before.clone();
    let previous = || TurnPage {
        launches: Default::default(),
        size: Default::default(),
        cursor: cursor.clone(),
        turns: page(None, vec![turn(0)], 1_020),
        children: vec![(
            page(Some("turn-0".into()), vec![], 1_020),
            page(Some("turn-0".into()), vec![], 1_020),
        )],
    };
    assert_eq!(h.entries(), ENTRY_LIMIT);
    assert_eq!(h.try_prepend(previous(), 1), Err(PageError::Full));
    assert_eq!(h.before, cursor);
    assert_eq!(h.items["turn-1"][0].id, "reply");
    assert!(!h.has_newer);
    // The same page may replace the Turn after an explicit user request.
    assert_eq!(h.try_prepend(previous(), 0), Ok(1));
    assert!(h.has_newer);
    assert_eq!(h.turns[0].id, "turn-0");
    assert_eq!(h.control.latest_turn.unwrap().id, "turn-1");
}

fn near_full_window() -> (History, String) {
    let mut h = view();
    let rows = h.items.get_mut("turn-1").unwrap();
    let body = "a".repeat(128 * 1024);
    rows[0].text = value(&body, "current");
    for position in 2..=9 {
        let mut item = rows[0].clone();
        item.position = position;
        item.id = format!("item-{position}");
        item.text.text_ref.id.clone_from(&item.id);
        item.text.complete = true;
        item.text.preview = "a".repeat(2 * 1024 * 1024 - 8192);
        item.text.byte_length = item.text.preview.len().to_string();
        rows.push(item);
    }
    h.recount();
    assert!(h.bytes < BYTE_LIMIT);
    (h, body)
}

#[test]
fn settling_a_retained_item_does_not_evict_older_work() {
    let (mut h, _) = near_full_window();
    let mut item = h.items["turn-1"].last().unwrap().clone();
    item.completed = !item.completed;
    let completed = item.completed;
    h.apply_visible(
        &EngineEvent {
            sequence: 20,
            update: EngineUpdate::ItemChanged {
                session_id: "s".into(),
                item: Box::new(item),
            },
        },
        None,
    );
    let rows = &h.items["turn-1"];
    assert_eq!(rows.last().unwrap().completed, completed);
    assert_eq!(rows.first().unwrap().id, "reply");
    assert_eq!(rows.len(), 9);
}

#[test]
fn a_near_full_window_reports_expansion_errors_and_leaves_streaming_room() {
    let (mut h, body) = near_full_window();
    let mut full = HistoryTextValue {
        preview: body,
        complete: true,
        ..h.items["turn-1"][0].text.clone()
    };
    assert!(h.install_text(&full).unwrap_err().contains("size limit"));
    full.text_ref.revision = "stale".into();
    assert!(h.install_text(&full).unwrap_err().contains("changed"));
    assert!(!h.items["turn-1"][0].text.complete);

    // This row holds only a preview. Streaming text that is not retained
    // must leave the other eight readable rows in place.
    h.apply_visible(
        &EngineEvent {
            sequence: 20,
            update: EngineUpdate::ContentAppended {
                session_id: "s".into(),
                item_id: "reply".into(),
                field: ContentField::Text,
                previous_revision: "current".into(),
                value: value(&"a".repeat(144 * 1024), "next"),
                fragment: "a".repeat(16 * 1024),
                trim_start_bytes: 0,
                output_dropped_bytes: None,
            },
        },
        Some(1),
    );
    assert_eq!(h.items["turn-1"].len(), 9);
    assert_eq!(
        h.items["turn-1"][0].text.byte_length,
        (144 * 1024).to_string()
    );
    assert!(!h.has_newer);

    // Keep the message under 512 KiB while the escaped NULs make its
    // encoded body 2024 KiB. Appending another 120 KiB encoded forces eviction.
    let activity = h.items.get_mut("turn-1").unwrap().last_mut().unwrap();
    activity.text.preview = "a".repeat(8 * 1024) + &"\0".repeat(336 * 1024);
    activity.text.byte_length = activity.text.preview.len().to_string();
    let fragment = "\0".repeat(20 * 1024);
    let mut next = activity.text.clone();
    next.preview.truncate(512);
    next.complete = false;
    next.byte_length = (activity.text.preview.len() + fragment.len()).to_string();
    next.text_ref.revision = "next".into();
    let id = activity.id.clone();
    h.recount();
    h.apply_visible(
        &EngineEvent {
            sequence: 21,
            update: EngineUpdate::ContentAppended {
                session_id: "s".into(),
                item_id: id,
                field: ContentField::Text,
                previous_revision: "current".into(),
                value: next,
                fragment,
                trim_start_bytes: 0,
                output_dropped_bytes: None,
            },
        },
        Some(1),
    );
    assert!(h.bytes <= BYTE_LIMIT - 512 * 1024);
    assert_eq!(h.items["turn-1"][0].id, "reply");
    assert!(h.has_newer);
}

#[test]
fn an_item_that_was_not_loaded_takes_text_once_it_is() {
    let mut history = view();
    let append = |sequence: u32, previous: &str, text: &str, fragment: &str| EngineEvent {
        sequence,
        update: EngineUpdate::ContentAppended {
            session_id: "s".into(),
            item_id: "late".into(),
            field: ContentField::Text,
            previous_revision: previous.into(),
            value: value(text, &sequence.to_string()),
            fragment: fragment.into(),
            trim_start_bytes: 0,
            output_dropped_bytes: None,
        },
    };
    // A subagent's text looks the same until its Item is known.
    history.apply(&append(20, "1", "On", "On"));
    assert!(history.item("late").is_none());
    let mut late = history.items["turn-1"][0].clone();
    late.id = "late".into();
    late.position = 2;
    late.text = value("One", "21");
    history.apply(&EngineEvent {
        sequence: 21,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(late),
        },
    });
    history.apply(&append(22, "21", "One two", " two"));
    assert_eq!(history.item("late").unwrap().text.preview, "One two");
}

#[test]
fn a_found_message_is_ready_only_when_its_whole_text_is() {
    let mut history = view();
    assert!(history.message("turn-1", "missing").is_none());
    assert!(history.message("turn-2", "reply").is_none());
    assert!(History::opened(history.message("turn-1", "reply").unwrap()));

    // A preview can end before the match, so it has to be read.
    let long = value(&"a".repeat(2000), "2");
    history.items.get_mut("turn-1").unwrap()[0].text = long;
    assert!(!History::opened(
        history.message("turn-1", "reply").unwrap()
    ));
    // The row of a huge message pages its text and never holds it whole.
    let huge = value(&"a".repeat(text::OPEN_BUDGET + 1), "3");
    history.items.get_mut("turn-1").unwrap()[0].text = huge;
    assert!(History::opened(history.message("turn-1", "reply").unwrap()));

    // The first message of a long Turn is only in its header.
    let mut first = history.items["turn-1"][0].clone();
    first.id = "question".into();
    history.turns[0].user_message = Some(first);
    assert!(history.message("turn-1", "question").is_some());
}

#[test]
fn an_item_jump_keeps_requests_and_does_not_bridge_a_gap_during_replay() {
    let mut origin = call();
    origin.position = 42;
    let mut items = page(Some("turn-1".into()), vec![origin.clone()], 12);
    items.has_older = true;
    items.before_cursor = Some("earlier".into());
    items.has_newer = true;
    let receipt: HistoryRequest = serde_json::from_value(json!({
        "id":"request","turnId":"turn-1","position":0,"status":"resolved",
        "isQuestion":false,"hasSelectedOption":false,"responseSubmitted":false,
        "uncertain":false,"title":value("approve","1"),"subject":value("operation","1"),
        "questionCount":0,"hasAnswers":false
    }))
    .unwrap();
    let mut requests = page(Some("turn-1".into()), vec![receipt], 14);
    requests.has_newer = true;
    let mut history = History::from_page(
        view().control,
        TurnPage {
            launches: Default::default(),
            size: Default::default(),
            cursor: None,
            turns: page(None, vec![turn(1)], 10),
            children: vec![(items, requests)],
        },
    );
    assert!(history.needs_latest_read(true));
    assert!(history.contains_item("s", "engine", "turn-1", "call"));
    assert!(!history.contains_item("s", "other", "turn-1", "call"));
    assert!(!history.contains_item("other", "engine", "turn-1", "call"));
    assert!(!history.contains_item("s", "engine", "turn-2", "call"));
    assert!(!history.contains_item("s", "engine", "turn-1", "missing"));

    origin.completed = false;
    history.apply(&EngineEvent {
        sequence: 13,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(origin),
        },
    });
    stream_item(&mut history, 200);
    history.apply(&EngineEvent {
        sequence: 221,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(2)),
        },
    });
    assert_eq!(history.control.latest_turn.as_ref().unwrap().id, "turn-2");
    assert_eq!(history.turns.len(), 1);
    assert_eq!(history.items["turn-1"].len(), 1);
    assert!(!history.items["turn-1"][0].completed);
    assert_eq!(history.requests["turn-1"][0].id, "request");
    assert_eq!(history.request_count(&history.turns[0]), 2);
    assert_eq!(
        history.prepend_items(OlderItems {
            cursor: Boundary::Cursor("earlier".into()),
            page: page(
                Some("turn-1".into()),
                view().items.remove("turn-1").unwrap(),
                222
            ),
        }),
        1
    );
    assert!(history.contains_item("s", "engine", "turn-1", "call"));
}

#[test]
fn a_page_out_of_view_releases_old_turns_and_keeps_its_place_and_live_end() {
    let mut h = view();
    h.before = None;
    let changed = |position, sequence| EngineEvent {
        sequence,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(position)),
        },
    };
    for position in 2..=20 {
        h.apply(&changed(position, position + 20));
    }
    let held = h.weight();
    let half = Weight {
        bytes: held.bytes / 2,
        entries: 0,
    };
    let window = h.window();
    let kept = h.turns[15].id.clone();

    // The reader needs everything from index 3 on, whatever the limit asks.
    let left = h.release_older(3, half);
    assert_eq!(h.turns.len(), 17);
    assert!(!left.is_zero());
    assert_eq!(h.window(), window.start + 3..window.end);
    assert!(h.release_older(15, left).is_zero());
    assert!(h.weight().bytes <= held.bytes - half.bytes);
    assert!(h.turns.len() > 5 && h.turns.iter().any(|t| t.id == kept));
    let first = &h.turns[0];
    let anchor = Boundary::Anchor {
        id: first.id.clone(),
        position: first.position,
    };
    assert_eq!(h.before, Some(anchor.clone()));
    assert!(!h.has_newer && !h.limited);

    let older = |sequence| {
        let position = first_position(&anchor) - 1;
        let id = Some(format!("turn-{position}"));
        TurnPage {
            launches: Default::default(),
            size: Default::default(),
            cursor: Some(anchor.clone()),
            turns: page(None, vec![turn(position)], sequence),
            children: vec![(
                page(id.clone(), vec![], sequence),
                page(id, vec![], sequence),
            )],
        }
    };
    let end = h.window().end;
    h.apply(&changed(21, 41));
    assert_eq!(h.window().end, end + 1);
    assert_eq!(h.try_prepend(older(39), 0), Err(PageError::Stale));
    assert_eq!(h.try_prepend(older(41), 0), Ok(1));

    // Even without a place to keep, the last Turn stays.
    h.release_older(usize::MAX, h.weight());
    assert_eq!(h.turns.last().unwrap().id, "turn-21");
    assert_eq!(h.turns.len(), 1);
}

fn first_position(boundary: &Boundary) -> u32 {
    match boundary {
        Boundary::Anchor { position, .. } => *position,
        _ => panic!("expected a retained row"),
    }
}

#[test]
fn replacing_an_item_drops_only_the_bytes_of_its_file_page() {
    let mut h = view();
    let descriptor: HistoryPage<bytebite_code_contracts::HistoryFileChange> =
        page(Some("reply".into()), vec![], 12);
    h.files.insert("reply".into(), descriptor);
    h.recount();
    let mut item = h.items["turn-1"][0].clone();
    item.completed = true;
    h.apply(&EngineEvent {
        sequence: 30,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(item),
        },
    });
    assert!(h.files.is_empty());
    let counted = h.bytes;
    h.recount();
    // The key and its separator stay counted, never the other way around.
    assert!(counted >= h.bytes && counted - h.bytes < 16);
}

#[test]
fn text_reaches_an_item_in_any_resident_turn() {
    let mut h = view();
    h.apply(&EngineEvent {
        sequence: 16,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(2)),
        },
    });
    let mut newer = h.items["turn-1"][0].clone();
    newer.id = "newer".into();
    newer.turn_id = "turn-2".into();
    h.apply(&EngineEvent {
        sequence: 17,
        update: EngineUpdate::ItemChanged {
            session_id: "s".into(),
            item: Box::new(newer),
        },
    });
    for (sequence, turn, id) in [(18, "turn-2", "newer"), (19, "turn-1", "reply")] {
        h.apply(&outside_fragment(id, sequence));
        assert_ne!(h.items[turn][0].text.text_ref.revision, "1", "{id}");
    }
}

fn many_turns(total: u32) -> History {
    let mut h = view();
    h.before = None;
    for position in 2..=total {
        h.apply(&EngineEvent {
            sequence: position + 20,
            update: EngineUpdate::TurnChanged {
                session_id: "s".into(),
                turn: Box::new(turn(position)),
            },
        });
    }
    h
}

fn later(after: Boundary, position: u32, sequence: u32) -> TurnPage {
    let turn = turn(position);
    let mut turns = page(None, vec![turn.clone()], sequence);
    turns.after_cursor = Some(format!("after-{position}"));
    TurnPage {
        launches: Default::default(),
        size: Default::default(),
        cursor: Some(after),
        turns,
        children: vec![(
            page(Some(turn.id.clone()), vec![], sequence),
            page(Some(turn.id), vec![], sequence),
        )],
    }
}

#[test]
fn reaching_a_live_turn_replays_only_its_missing_fragments() {
    for read in [20, 21] {
        let mut h = view();
        h.has_newer = true;
        h.after = Some("start".into());
        let mut forward = h.forward();
        let mut incoming = later(h.newer_boundary().unwrap(), 2, 20);
        let mut item = h.items["turn-1"][0].clone();
        item.id = "live".into();
        item.turn_id = "turn-2".into();
        item.text = if read == 20 {
            value("update", "1")
        } else {
            value("updated", "2")
        };
        incoming.children[0].0 = page(Some(item.turn_id.clone()), vec![item], read);
        let event = outside_fragment("live", 21);
        forward.record(&event);
        h.apply(&event);
        let settled = EngineEvent {
            sequence: 22,
            update: EngineUpdate::TurnChanged {
                session_id: "s".into(),
                turn: Box::new(TurnOverview {
                    status: TurnStatus::Completed,
                    ..turn(2)
                }),
            },
        };
        forward.record(&settled);
        h.apply(&settled);
        assert_eq!(h.try_append(incoming, 0, Some(forward)), Ok(1));
        assert_eq!(h.turns[1].status, TurnStatus::Completed);
        assert_eq!(h.items["turn-2"][0].text, value("updated", "2"));
        assert_eq!(h.items["turn-1"][0].text, value(&"a".repeat(512), "1"));
        assert!(!h.has_newer);
    }
}

#[test]
fn an_incomplete_forward_replay_keeps_the_original_view() {
    let mut h = view();
    h.has_newer = true;
    h.after = Some("start".into());
    let mut forward = h.forward();
    let incoming = later(h.newer_boundary().unwrap(), 2, 20);
    for sequence in 21..=277 {
        let event = EngineEvent {
            sequence,
            update: EngineUpdate::TurnChanged {
                session_id: "s".into(),
                turn: Box::new(turn(2)),
            },
        };
        forward.record(&event);
        h.apply(&event);
    }
    assert_eq!(
        h.try_append(incoming, 0, Some(forward)),
        Err(PageError::Stale)
    );
    assert!(h.has_newer);
    assert_eq!(h.turns.len(), 1);
    assert_eq!(h.control.sequence, 277);
}

#[test]
fn moving_forward_keeps_the_viewport_and_rejects_a_stale_live_turn() {
    let mut h = many_turns(999);
    let window = h.window();
    // Positions can have gaps. The latest live Turn is outside this page.
    h.has_newer = true;
    h.apply(&EngineEvent {
        sequence: 1_100,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(1_005)),
        },
    });
    let cursor = h.newer_boundary().unwrap();
    let next = |seq| later(cursor.clone(), 1_005, seq);
    assert_eq!(h.try_append(next(1_099), 1, None), Err(PageError::Stale));
    assert_eq!(h.try_append(next(1_100), 0, None), Err(PageError::Full));
    assert_eq!(h.window(), window);
    assert_eq!(h.items["turn-1"][0].id, "reply");
    assert_eq!(h.try_append(next(1_100), 1, None), Ok(1));
    assert_eq!(h.window(), window.start + 1..window.end + 1);
    assert_eq!(h.turns.first().unwrap().position, 2);
    assert_eq!(h.turns.last().unwrap().position, 1_005);
    assert!(h.weight().over(Weight::PAGE).is_zero());
    assert!(!h.has_newer);
    assert!(h.newer_boundary().is_none());
    assert_eq!(h.try_append(next(1_100), 1, None), Err(PageError::Stale));
}

#[test]
fn a_new_turn_during_a_forward_read_stays_reachable_without_a_gap() {
    let mut h = view();
    h.has_newer = true;
    h.after = Some("start".into());
    let page = later(h.newer_boundary().unwrap(), 2, 20);
    h.apply(&EngineEvent {
        sequence: 21,
        update: EngineUpdate::TurnChanged {
            session_id: "s".into(),
            turn: Box::new(turn(3)),
        },
    });
    assert_eq!(h.try_append(page, 0, None), Ok(1));
    assert!(h.has_newer);
    assert_eq!(h.control.latest_turn.as_ref().unwrap().position, 3);
    let next = h.newer_boundary().unwrap();
    assert_eq!(next, Boundary::Cursor("after-2".into()));
    assert_eq!(h.try_append(later(next, 3, 21), 0, None), Ok(1));
    assert!(!h.has_newer);
    assert_eq!(
        h.turns.iter().map(|t| t.position).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(h.items["turn-1"][0].id, "reply");
}

#[test]
fn hidden_tabs_share_one_page_budget() {
    let mut tabs: Vec<History> = (0..5).map(|_| many_turns(300)).collect();
    let held: Weight = tabs.iter().map(History::weight).sum();
    let mut excess = held.over(Weight::PAGE);
    assert!(!excess.is_zero());
    let keep = tabs[0].turns.len() - 25;
    let mut order: Vec<_> = (0..tabs.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(tabs[i].weight().bytes()));
    for i in order {
        excess = tabs[i].release_older(keep, excess);
        if excess.is_zero() {
            break;
        }
    }
    let remaining: Weight = tabs.iter().map(History::weight).sum();
    assert!(remaining.bytes <= Weight::PAGE.bytes);
    assert!(remaining.entries <= Weight::PAGE.entries);
    // Every tab kept its live end.
    assert!(tabs.iter().all(|tab| !tab.turns.is_empty()));
    assert!(
        tabs.iter()
            .all(|tab| tab.turns.last().unwrap().id == "turn-300")
    );
}

#[test]
fn a_released_page_keeps_the_readers_turn_whole_and_reports_what_is_left() {
    let mut h = many_turns(3);
    for position in 2..=11 {
        let mut item = h.items["turn-1"][0].clone();
        item.id = format!("item-{position}");
        item.turn_id = "turn-3".into();
        item.position = position;
        h.apply(&EngineEvent {
            sequence: 100 + position,
            update: EngineUpdate::ItemChanged {
                session_id: "s".into(),
                item: Box::new(item),
            },
        });
    }
    let held = h.weight();
    let rows = h.items["turn-3"].len();
    assert!(rows >= 10);
    let excess = Weight {
        entries: held.entries + 50,
        bytes: 0,
    };
    let left = h.release_older(2, excess);
    assert_eq!(h.turns.len(), 1);
    assert_eq!(h.items["turn-3"].len(), rows);
    // Other tabs give up what this one could not.
    assert_eq!(left, excess.over(held.over(h.weight())));
}
