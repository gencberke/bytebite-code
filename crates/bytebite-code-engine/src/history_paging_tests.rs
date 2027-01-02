use super::*;
use bytebite_code_contracts::CompactionState;
use rusqlite::{Connection, params};

pub(crate) fn turn(session: &str, position: u32) -> Turn {
    Turn {
        native_boundary: None,
        changes: None,
        background_task_id: None,
        origin: bytebite_code_contracts::TurnOrigin::User,
        compaction: None,
        automatic_restart_chain: None,
        delegated_task_ids: None,
        work_modes: None,
        id: format!("turn-{position}"),
        session_id: session.into(),
        position,
        model_selection: ModelSelection {
            provider: "provider".into(),
            model: "model".into(),
            effort: None,
            modes: vec![],
        },
        resolved_model: None,
        progress: None,
        runtime_mode: "mode".into(),
        status: TurnStatus::Completed,
        error: None,
        failure_detail: None,
        limit: None,
        limit_continuation: None,
        started_at_ms: f64::from(position),
        settled_at_ms: Some(f64::from(position) + 1.0),
    }
}
pub(crate) fn item(
    session: &str,
    turn_id: &str,
    position: u32,
    kind: ItemKind,
    text: String,
) -> Item {
    Item {
        delegated_task_ids: None,
        child_request: None,
        skills: None,
        attachments: None,
        id: format!("item-{position}"),
        session_id: session.into(),
        turn_id: turn_id.into(),
        position,
        completed: true,
        kind,
        text,
        created_at_ms: f64::from(position),
        provider_reference: None,
        work: None,
        subagent: None,
        child_item_id: None,
        sender_session_id: None,
        compaction: None,
        inline_compaction: None,
    }
}
pub(crate) fn populated(store: &mut HistoryStore) -> (String, Item, String) {
    let session_id = "session-1".to_string();
    let turns: Vec<_> = (0..5).map(|n| turn(&session_id, n)).collect();
    let mut items: Vec<Item> = turns
        .iter()
        .enumerate()
        .map(|(n, t)| {
            item(
                &session_id,
                &t.id,
                n as u32,
                ItemKind::UserMessage,
                format!("user {n}"),
            )
        })
        .collect();
    let large = "🙂a\n\t".repeat(40000);
    let answer = item(
        &session_id,
        "turn-4",
        5,
        ItemKind::AssistantMessage,
        large.clone(),
    );
    items.push(answer.clone());
    for n in 6..126 {
        items.push(item(
            &session_id,
            "turn-4",
            n,
            if n % 10 == 0 {
                ItemKind::Notice
            } else {
                ItemKind::Tool
            },
            format!("work {n}"),
        ));
    }
    let session = Session {
        provider_config_home: None,
        next_model_selection: None,
        next_work_modes: None,
        id: session_id.clone(),
        title: "Test".into(),
        workspace: "/test".into(),
        provider: "provider".into(),
        provider_instance: "default".into(),
        provider_conversation_reference: Some("native".into()),
        created_at_ms: 0.0,
        last_activity_at_ms: 1.0,
        queue: MessageQueue::default(),
        project_id: None,
        pinned: false,
        unread: false,
        turns: turns.clone(),
        items: items.clone(),
        requests: vec![],
    };
    let mut updates = vec![EntityUpdate::SessionChanged {
        session: session.summary(),
    }];
    updates.extend(turns.into_iter().map(|turn| EntityUpdate::TurnChanged {
        session_id: session_id.clone(),
        turn,
    }));
    updates.extend(items.into_iter().map(|item| EntityUpdate::ItemChanged {
        session_id: session_id.clone(),
        item,
    }));
    store.commit(1, &updates, None).unwrap();
    (session_id, answer, large)
}

#[test]
fn indexed_pages_and_unicode_chunks_reach_history_without_writes() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, answer, large) = populated(&mut store);
    let changes_before = store.connection.total_changes();
    let latest = store
        .read_turns(&session, 1, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(
        latest
            .entries
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["turn-2", "turn-3", "turn-4"]
    );
    assert!(latest.has_older && !latest.has_newer);
    let preview = store
        .read_turns(&session, 1, HistoryWindow::AtTurn { position: 1 })
        .unwrap();
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].id, "turn-1");
    assert!(preview.has_older && preview.has_newer);
    assert!(
        store
            .read_turns(&session, 1, HistoryWindow::AtTurn { position: 5 })
            .unwrap()
            .entries
            .is_empty()
    );
    assert_eq!(
        latest.entries[2]
            .final_assistant_message
            .as_ref()
            .unwrap()
            .id,
        answer.id
    );
    assert_eq!(latest.entries[2].item_count, 122);
    assert_eq!(latest.entries[2].notice_count, 12);
    let older = store
        .read_turns(
            &session,
            1,
            HistoryWindow::Before {
                cursor: latest.before_cursor.clone().unwrap(),
            },
        )
        .unwrap();
    assert_eq!(
        older
            .entries
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["turn-1"]
    );
    let newer = store
        .read_turns(
            &session,
            1,
            HistoryWindow::After {
                cursor: older.after_cursor.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(newer.entries[0].id, "turn-2");
    let page = store
        .read_items(
            &session,
            "turn-4",
            1,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap();
    assert_eq!(page.entries.len(), 100);
    assert!(page.has_newer);
    let second = store
        .read_items(
            &session,
            "turn-4",
            1,
            HistoryItemCollection::All,
            HistoryWindow::After {
                cursor: page.after_cursor.clone().unwrap(),
            },
        )
        .unwrap();
    assert_eq!(second.entries.len(), 22);
    let notices = store
        .read_items(
            &session,
            "turn-4",
            1,
            HistoryItemCollection::Notices,
            HistoryWindow::First,
        )
        .unwrap();
    assert_eq!(notices.entries.len(), 12);
    assert!(
        notices
            .entries
            .iter()
            .all(|item| item.kind == ItemKind::Notice)
    );
    assert_eq!(
        store
            .read_turns(
                &session,
                1,
                HistoryWindow::Before {
                    cursor: page.before_cursor.unwrap()
                }
            )
            .unwrap_err()
            .code,
        HistoryReadErrorCode::InvalidCursor
    );
    let text_ref = latest.entries[2]
        .final_assistant_message
        .as_ref()
        .unwrap()
        .text
        .text_ref
        .clone();
    let mut window = HistoryTextWindow::Head;
    let mut reconstructed = String::new();
    loop {
        let chunk = store
            .read_text(&session, 1, text_ref.clone(), window)
            .unwrap();
        assert!(chunk.text.len() <= 64 * 1024);
        assert!(serde_json::to_vec(&chunk).unwrap().len() <= 512 * 1024);
        assert_eq!(
            chunk.start_byte.parse::<usize>().unwrap(),
            reconstructed.len()
        );
        reconstructed.push_str(&chunk.text);
        if !chunk.has_later {
            break;
        }
        window = HistoryTextWindow::After {
            cursor: chunk.after_cursor.unwrap(),
        };
    }
    assert_eq!(reconstructed, large);
    let inside = store
        .read_text(
            &session,
            1,
            text_ref.clone(),
            HistoryTextWindow::Around {
                byte_offset: "1".into(),
            },
        )
        .unwrap();
    assert_eq!(inside.start_byte, "4");
    assert_eq!(
        store.connection.total_changes(),
        changes_before,
        "history reads must not write"
    );
    let plan:String=store.connection.query_row("EXPLAIN QUERY PLAN SELECT position,header FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND position<?3 ORDER BY position DESC LIMIT 100",params![session,"turn-4",120],|r| r.get(3)).unwrap();
    assert!(plan.contains("paging_items_turn"), "{plan}");
    let mut changed = answer;
    changed.text = "replacement".into();
    store
        .commit(
            2,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: changed,
            }],
            None,
        )
        .unwrap();
    assert_eq!(
        store
            .read_text(&session, 2, text_ref, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
}

#[test]
fn submitted_question_receipts_are_bounded_and_keep_exact_answers() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let request = ApprovalRequest {
        id: "request".into(),
        turn_id: "turn-4".into(),
        provider_reference: "reference".into(),
        item_id: None,
        title: "Title".into(),
        subject: String::new(),
        is_command: false,
        reason: String::new(),
        scope: String::new(),
        details: String::new(),
        options: vec![],
        status: RequestStatus::Expired,
        selected_option: None,
        response_submitted: true,
        uncertain: true,
        question: Some(QuestionRequest {
            questions: vec![Question {
                id: "provider-question".into(),
                header: Some("Header".into()),
                prompt: "Prompt".into(),
                options: vec![QuestionOption {
                    id: "option".into(),
                    label: "Selected 🙂".into(),
                    description: None,
                }],
                multi_select: true,
                allow_free_text: true,
                optional: false,
            }],
            answers: Some(vec![QuestionAnswer {
                question_id: "provider-question".into(),
                option_ids: vec!["option".into()],
                text: "free\ntext".into(),
            }]),
        }),
        child_item_id: None,
        child_title: None,
    };
    store
        .commit(
            2,
            &[EntityUpdate::RequestChanged {
                session_id: session.clone(),
                request: request.clone(),
            }],
            None,
        )
        .unwrap();
    let requests = store
        .read_requests(&session, "turn-4", 2, HistoryWindow::First)
        .unwrap();
    assert_eq!(requests.entries.len(), 1);
    assert!(
        requests.entries[0].is_question
            && requests.entries[0].has_answers
            && requests.entries[0].uncertain
    );
    assert_eq!(requests.entries[0].question_count, 1);
    let questions = store
        .read_questions(&session, &request.id, 2, HistoryWindow::First)
        .unwrap();
    assert_eq!(
        questions.entries[0].header.as_ref().unwrap().preview,
        "Header"
    );
    assert_eq!(questions.entries[0].prompt.preview, "Prompt");
    assert_eq!(
        questions.entries[0].free_text.as_ref().unwrap().preview,
        "free\ntext"
    );
    assert!(!questions.entries[0].skipped);
    let selections = store
        .read_selections(&session, &questions.entries[0].id, 2, HistoryWindow::First)
        .unwrap();
    assert_eq!(selections.entries[0].label.preview, "Selected 🙂");
    let original: String = store
        .connection
        .query_row(
            "SELECT payload FROM requests WHERE id=?1",
            [&request.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<ApprovalRequest>(&original).unwrap(),
        request
    );
    let mut unanswered = request;
    unanswered.id = "unanswered".into();
    unanswered.provider_reference = "other".into();
    unanswered.question.as_mut().unwrap().answers = None;
    unanswered.response_submitted = false;
    unanswered.uncertain = false;
    store
        .commit(
            3,
            &[EntityUpdate::RequestChanged {
                session_id: session.clone(),
                request: unanswered,
            }],
            None,
        )
        .unwrap();
    let requests = store
        .read_requests(&session, "turn-4", 3, HistoryWindow::First)
        .unwrap();
    assert!(!requests.entries[1].has_answers);
}

#[test]
fn saved_completed_item_reuses_the_original_body() {
    let completed = item(
        "session",
        "turn",
        1,
        ItemKind::AssistantMessage,
        "answer".into(),
    );
    let saved = super::history_store::saved_item(&completed);
    assert_eq!(
        saved.text.as_ptr(),
        completed.text.as_ptr(),
        "saving should not copy the body"
    );
}

#[test]
fn unfinished_bodies_never_reach_the_new_chunk_tables() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let mut unfinished = item(
        &session,
        "turn-4",
        126,
        ItemKind::CommandExecution,
        "unsaved-message-secret".into(),
    );
    unfinished.completed = false;
    unfinished.work = Some(WorkItem {
        title: "Running".into(),
        status: WorkStatus::Running,
        output: "unsaved-output-secret".into(),
        output_dropped_bytes: 4,
        action: None,
        changes: vec![FileChange {
            path: "file".into(),
            change: "edit".into(),
            diff: "unsaved-diff-secret".into(),
        }],
    });
    store
        .commit(
            2,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: unfinished.clone(),
            }],
            None,
        )
        .unwrap();
    assert_eq!(
        &super::history_canonical::item(&store.connection, &unfinished.id).unwrap(),
        super::history_store::saved_item(&unfinished).as_ref()
    );
    let parts: i64 = store
        .connection
        .query_row(
            "SELECT count(*) FROM paging_text_parts WHERE instr(content,'unsaved-')>0",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(parts, 0);
    let page = store
        .read_items(
            &session,
            "turn-4",
            2,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let saved = page.entries.last().unwrap();
    assert_eq!(saved.id, unfinished.id);
    assert_eq!(saved.text.preview, "");
    assert_eq!(saved.work.as_ref().unwrap().output.preview, "");
    assert_eq!(saved.work.as_ref().unwrap().output_dropped_bytes, 0);
    assert_eq!(
        store
            .read_files(&session, &unfinished.id, 2, HistoryWindow::First)
            .unwrap()
            .entries[0]
            .diff
            .preview,
        ""
    );
}

#[test]
fn long_delegation_results_keep_their_task_identity_in_the_bounded_header() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let task = uuid::Uuid::new_v4().to_string();
    let output = serde_json::json!({
        "task": {"result": "long answer ".repeat(300)},
        "task_id": task
    })
    .to_string();
    let changes = [
        ("bytebite-code.delegate", WorkStatus::Succeeded),
        ("other.delegate", WorkStatus::Succeeded),
        ("bytebite-code.delegate", WorkStatus::Failed),
    ]
    .into_iter()
    .enumerate()
    .map(|(offset, (title, status))| {
        let mut call = item(
            &session,
            "turn-4",
            126 + offset as u32,
            ItemKind::McpToolCall,
            String::new(),
        );
        call.work = Some(WorkItem {
            title: title.into(),
            status,
            output: output.clone(),
            output_dropped_bytes: 0,
            changes: vec![],
            action: None,
        });
        EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: call,
        }
    })
    .collect::<Vec<_>>();
    store.commit(2, &changes, None).unwrap();
    let page = store
        .read_items(
            &session,
            "turn-4",
            2,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let calls = page
        .entries
        .iter()
        .filter(|item| item.position >= 126)
        .map(|item| serde_json::to_value(item.work.as_ref().unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0]["output"]["complete"], false);
    assert_eq!(calls[0]["delegatedTaskId"], task);
    assert!(calls[1].get("delegatedTaskId").is_none());
    assert!(calls[2].get("delegatedTaskId").is_none());
}

#[test]
fn changed_file_list_invalidates_old_cursors_and_removed_text() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let mut changed = item(&session, "turn-4", 126, ItemKind::FileChange, String::new());
    changed.work = Some(WorkItem {
        title: "Files".into(),
        status: WorkStatus::Succeeded,
        output: String::new(),
        output_dropped_bytes: 0,
        action: None,
        changes: vec![
            FileChange {
                path: "a".into(),
                change: "edit".into(),
                diff: "first".into(),
            },
            FileChange {
                path: "b".into(),
                change: "add".into(),
                diff: "second".into(),
            },
        ],
    });
    store
        .commit(
            2,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: changed.clone(),
            }],
            None,
        )
        .unwrap();
    let before = store
        .read_files(&session, &changed.id, 2, HistoryWindow::First)
        .unwrap();
    let cursor = before.after_cursor.unwrap();
    let removed = before.entries[1].diff.text_ref.clone();
    changed.work.as_mut().unwrap().changes.pop();
    store
        .commit(
            3,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: changed.clone(),
            }],
            None,
        )
        .unwrap();
    assert_eq!(
        store
            .read_files(&session, &changed.id, 3, HistoryWindow::Before { cursor })
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
    assert_eq!(
        store
            .read_text(&session, 3, removed, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
    assert_eq!(
        store
            .read_files(&session, &changed.id, 3, HistoryWindow::First)
            .unwrap()
            .entries
            .len(),
        1
    );
}

#[test]
fn escaping_heavy_entries_page_within_the_encoded_response_budget() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let updates: Vec<_> = (126..226)
        .map(|n| EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: item(&session, "turn-4", n, ItemKind::Tool, "\u{1}".repeat(1024)),
        })
        .collect();
    store.commit(2, &updates, None).unwrap();
    let mut window = HistoryWindow::First;
    let mut ids = std::collections::HashSet::new();
    loop {
        let page = store
            .read_items(&session, "turn-4", 2, HistoryItemCollection::All, window)
            .unwrap();
        assert!(!page.entries.is_empty());
        assert!(page.entries.len() <= 100);
        assert!(serde_json::to_vec(&page).unwrap().len() <= 256 * 1024);
        for entry in &page.entries {
            assert!(ids.insert(entry.id.clone()));
        }
        if !page.has_newer {
            break;
        }
        window = HistoryWindow::After {
            cursor: page.after_cursor.unwrap(),
        };
    }
    assert_eq!(ids.len(), 222);
}

#[test]
fn subagent_list_keeps_running_children_without_scanning_older_settled_work() {
    let mut steps = Vec::new();
    for count in [520, 2420] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let (session, _, _) = populated(&mut store);
        let children: Vec<_> = (126..126 + count)
            .map(|position| {
                let mut child = item(
                    &session,
                    "turn-4",
                    position,
                    ItemKind::Subagent,
                    String::new(),
                );
                child.completed = position != 126;
                child.subagent = Some(
                    serde_json::from_value(serde_json::json!({
                        "state": if child.completed { "completed" } else { "running" },
                        "title": child.id, "startedAtMs": 1, "background": true
                    }))
                    .unwrap(),
                );
                EntityUpdate::ItemChanged {
                    session_id: session.clone(),
                    item: child,
                }
            })
            .collect();
        store.commit(2, &children, None).unwrap();
        let read = |window, list| store.read_subagents_with(&session, 2, window, list, Ok);
        super::history_read::take_read_work();
        let mut window = HistoryWindow::Latest;
        let mut positions = Vec::new();
        for index in 0..5 {
            let page = read(window, true).unwrap();
            assert_eq!(page.entries.len(), 100);
            assert_eq!(page.has_older, index < 4);
            assert_eq!(page.has_newer, index > 0);
            positions.extend(page.entries.iter().rev().map(|child| child.position));
            window = HistoryWindow::Before {
                cursor: page.before_cursor.unwrap(),
            };
        }
        let work = super::history_read::take_read_work();
        assert_eq!(work.page_rows, 500);
        steps.push(work.page_steps);
        assert_eq!(
            positions.last(),
            Some(&126),
            "an older child still working is present on first visit"
        );
        assert_eq!(
            positions[..499],
            (126 + count - 499..126 + count).rev().collect::<Vec<_>>()
        );
        assert_eq!(
            read(window, false).unwrap_err().code,
            HistoryReadErrorCode::InvalidCursor
        );
        let detail = read(
            HistoryWindow::Around {
                anchor_id: "item-127".into(),
            },
            false,
        )
        .unwrap();
        assert!(detail.entries.iter().any(|entry| entry.position == 127));
    }
    println!("GEN-312 cold list SQLite steps (520, 2420 children): {steps:?}");
    assert!(
        steps[0] > 0 && steps[1] <= steps[0] * 3 / 2,
        "cold list query work: {steps:?}"
    );
}

#[test]
fn fixed_size_keyset_reads_stay_bounded_as_saved_history_grows() {
    let mut steps = Vec::new();
    for extra in [100_u32, 2100] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let (session, _, _) = populated(&mut store);
        let updates: Vec<_> = (126..126 + extra)
            .map(|n| EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: item(&session, "turn-4", n, ItemKind::Tool, "data".repeat(512)),
            })
            .collect();
        store.commit(2, &updates, None).unwrap();
        drop(store);
        let size = std::fs::metadata(dir.path().join("history.sqlite3"))
            .unwrap()
            .len();
        let store = HistoryStore::open(dir.path()).unwrap();
        super::history_read::take_read_work();
        let started = std::time::Instant::now();
        let changes_before = store.connection.total_changes();
        let page = store
            .read_items(
                &session,
                "turn-4",
                2,
                HistoryItemCollection::All,
                HistoryWindow::Latest,
            )
            .unwrap();
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        let work = super::history_read::take_read_work();
        assert_eq!(work.page_rows, 100);
        assert!(work.header_bytes <= 100 * 256 * 1024);
        let bytes = serde_json::to_vec(&page).unwrap().len();
        println!(
            "PH9 {}",
            serde_json::json!({"savedItems":126+extra,"fileBytes":size,"pageItems":page.entries.len(),"decodedRows":work.page_rows,"decodedHeaderBytes":work.header_bytes,"encodedBytes":bytes,"reopenedReadMs":elapsed})
        );
        assert_eq!(page.entries.len(), 100);
        assert!(bytes <= 256 * 1024);
        assert_eq!(store.connection.total_changes(), changes_before);
        steps.push(work.page_steps);
    }
    // Twenty times more saved items must not mean more query work: a scan or an
    // offset read would visit every earlier row, and its step count would grow with them.
    assert!(steps[0] > 0);
    assert!(
        steps[1] <= steps[0] * 3 / 2,
        "page query work grew with saved history: {steps:?}"
    );
}

#[test]
fn a_cold_corrupt_part_is_a_storage_error_and_cursors_expire_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, _, _) = populated(&mut store);
    let page = store
        .read_turns(&session, 1, HistoryWindow::Latest)
        .unwrap();
    let cursor = page.before_cursor.unwrap();
    let text_ref = page
        .entries
        .last()
        .unwrap()
        .final_assistant_message
        .as_ref()
        .unwrap()
        .text
        .text_ref
        .clone();
    store
        .connection
        .execute(
            "UPDATE paging_text_parts SET content=?2 WHERE text_id=?1 AND position=0",
            params![text_ref.id, "x".repeat(128 * 1024)],
        )
        .unwrap();
    assert_eq!(
        store
            .read_text(&session, 1, text_ref, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StorageUnavailable
    );
    store
        .connection
        .execute(
            "UPDATE paging_items SET header=?1 WHERE id='item-5'",
            ["x".repeat(512 * 1024)],
        )
        .unwrap();
    assert_eq!(
        store
            .read_items(
                &session,
                "turn-4",
                1,
                HistoryItemCollection::All,
                HistoryWindow::First
            )
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StorageUnavailable
    );
    drop(store);
    let reopened = HistoryStore::open(dir.path()).unwrap();
    assert_eq!(
        reopened
            .read_turns(&session, 1, HistoryWindow::Before { cursor })
            .unwrap_err()
            .code,
        HistoryReadErrorCode::ExpiredCursor
    );
}

#[test]
fn receipt_lookup_and_deletion_keep_the_deletion_receipt() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let first = CommandReceipt {
        provider_profile_id: None,
        command_id: "prior".into(),
        accepted: true,
        session_id: Some(session.clone()),
        turn_id: None,
        error: None,
        project_id: None,
        archive_blocker: None,
        refusal: None,
    };
    store.commit(2, &[], Some(&first)).unwrap();
    assert_eq!(store.receipt("prior").unwrap(), Some(first));
    assert_eq!(store.receipt("missing").unwrap(), None);
    let deleted = CommandReceipt {
        provider_profile_id: None,
        command_id: "delete".into(),
        accepted: true,
        session_id: Some(session.clone()),
        turn_id: None,
        error: None,
        project_id: None,
        archive_blocker: None,
        refusal: None,
    };
    store
        .commit(
            3,
            &[EntityUpdate::SessionRemoved {
                session_id: session,
            }],
            Some(&deleted),
        )
        .unwrap();
    assert_eq!(store.receipt("prior").unwrap(), None);
    assert_eq!(store.receipt("delete").unwrap(), Some(deleted));
    store
        .connection
        .execute(
            "UPDATE receipts SET payload='invalid' WHERE command_id='delete'",
            [],
        )
        .unwrap();
    assert!(
        store.receipt("delete").is_err(),
        "corrupt receipt is not a miss"
    );
}

#[test]
fn current_v6_fixture_migrates_atomically_and_preserves_original_records() {
    const V3: &str = include_str!("../../../tests/fixtures/projects-and-sessions/mixed-v3.sql");
    for fail in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        db.execute_batch(V3).unwrap();
        // These are the accepted v3->v4->v5->v6 migration statements, in order.
        db.execute_batch("CREATE TABLE projects (id TEXT PRIMARY KEY, root TEXT NOT NULL UNIQUE, position INTEGER NOT NULL, payload TEXT NOT NULL); PRAGMA user_version=4;").unwrap();
        db.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL); PRAGMA user_version=5;").unwrap();
        db.execute_batch("ALTER TABLE owned_runtimes ADD COLUMN provider_instance TEXT NOT NULL DEFAULT 'default'; PRAGMA user_version=6;").unwrap();
        db.execute(
            "INSERT INTO settings VALUES ('preference','{\"enabled\":true}')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO owned_runtimes VALUES ('owned','token','provider-b')",
            [],
        )
        .unwrap();
        let session = "cc1bf4c3-717d-41c8-b310-7192bc413076";
        let turn_id = "732bdafd-005f-4ed3-ac16-c5abbb6e215b";
        let mut unfinished = item(
            session,
            turn_id,
            3,
            ItemKind::CommandExecution,
            String::new(),
        );
        unfinished.completed = false;
        unfinished.work = Some(WorkItem {
            title: "Running".into(),
            status: WorkStatus::Running,
            output: String::new(),
            output_dropped_bytes: 0,
            action: None,
            changes: vec![FileChange {
                path: "pending".into(),
                change: "edit".into(),
                diff: String::new(),
            }],
        });
        db.execute(
            "INSERT INTO items VALUES (?1,?2,?3,?4,?5)",
            params![
                unfinished.id,
                session,
                turn_id,
                unfinished.position,
                serde_json::to_string(&unfinished).unwrap()
            ],
        )
        .unwrap();
        let pending = ApprovalRequest {
            id: "submitted-question".into(),
            turn_id: turn_id.into(),
            provider_reference: "pending-ref".into(),
            item_id: None,
            title: "Question".into(),
            subject: String::new(),
            is_command: false,
            reason: String::new(),
            scope: String::new(),
            details: String::new(),
            options: vec![],
            status: RequestStatus::Pending,
            selected_option: None,
            response_submitted: true,
            uncertain: false,
            question: Some(QuestionRequest {
                questions: vec![Question {
                    id: "native-question".into(),
                    header: None,
                    prompt: "Choose".into(),
                    options: vec![QuestionOption {
                        id: "native-choice".into(),
                        label: "Yes".into(),
                        description: None,
                    }],
                    multi_select: false,
                    allow_free_text: false,
                    optional: false,
                }],
                answers: Some(vec![QuestionAnswer {
                    question_id: "native-question".into(),
                    option_ids: vec!["native-choice".into()],
                    text: String::new(),
                }]),
            }),
            child_item_id: None,
            child_title: None,
        };
        db.execute(
            "INSERT INTO requests VALUES (?1,?2,?3,?4)",
            params![
                pending.id,
                session,
                turn_id,
                serde_json::to_string(&pending).unwrap()
            ],
        )
        .unwrap();
        let payloads: Vec<(String, String)> = db
            .prepare("SELECT id,payload FROM items ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let receipts: Vec<(String, String)> = db
            .prepare("SELECT command_id,payload FROM receipts ORDER BY command_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        if fail {
            db.execute_batch("CREATE TABLE paging_items(fault TEXT)")
                .unwrap();
        }
        drop(db);
        let bytes = std::fs::read(&path).unwrap();
        if fail {
            assert!(HistoryStore::open(dir.path()).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        } else {
            let store = HistoryStore::open(dir.path()).unwrap();
            let version: u32 = store
                .connection
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(version, 17);
            for (id, payload) in payloads {
                let original: Item = serde_json::from_str(&payload).unwrap();
                assert_eq!(
                    super::history_canonical::item(&store.connection, &id).unwrap(),
                    original
                );
            }
            for (id, payload) in receipts {
                assert_eq!(
                    store.receipt(&id).unwrap().unwrap(),
                    serde_json::from_str::<CommandReceipt>(&payload).unwrap()
                );
            }
            assert_eq!(
                store.settings().unwrap()[0].value,
                serde_json::json!({"enabled":true})
            );
            assert_eq!(
                store.owned_runtimes().unwrap(),
                vec![("owned".into(), "token".into(), "provider-b".into())]
            );
            let page = store
                .read_turns(session, 35, HistoryWindow::Latest)
                .unwrap();
            assert_eq!(page.entries.len(), 1);
            assert_eq!(page.entries[0].item_count, 4);
            assert!(page.entries[0].has_unfinished_content);
            assert_eq!(page.entries[0].request_count, 2);
            let requests = store
                .read_requests(session, turn_id, 35, HistoryWindow::First)
                .unwrap();
            assert_eq!(
                requests
                    .entries
                    .iter()
                    .map(|request| request.position)
                    .collect::<Vec<_>>(),
                vec![0, 1]
            );
            assert_eq!(requests.entries[1].id, pending.id);
            assert!(requests.entries[1].has_answers && requests.entries[1].response_submitted);
        }
    }
}

fn review_question(
    id: &str,
    status: RequestStatus,
    answers: Option<Vec<QuestionAnswer>>,
) -> ApprovalRequest {
    ApprovalRequest {
        id: id.into(),
        turn_id: "turn-4".into(),
        provider_reference: format!("ref-{id}"),
        item_id: None,
        title: format!("Title {id}"),
        subject: String::new(),
        is_command: false,
        reason: String::new(),
        scope: String::new(),
        details: String::new(),
        options: vec![],
        status,
        selected_option: None,
        response_submitted: answers.is_some(),
        uncertain: false,
        question: Some(QuestionRequest {
            questions: vec![
                Question {
                    id: "q0".into(),
                    header: Some("First".into()),
                    prompt: "Choose".into(),
                    options: vec![
                        QuestionOption {
                            id: "a".into(),
                            label: "Alpha".into(),
                            description: None,
                        },
                        QuestionOption {
                            id: "b".into(),
                            label: "Beta".into(),
                            description: None,
                        },
                    ],
                    multi_select: true,
                    allow_free_text: true,
                    optional: true,
                },
                Question {
                    id: "q1".into(),
                    header: Some("Second".into()),
                    prompt: "Continue".into(),
                    options: vec![QuestionOption {
                        id: "c".into(),
                        label: "Gamma".into(),
                        description: None,
                    }],
                    multi_select: false,
                    allow_free_text: false,
                    optional: true,
                },
            ],
            answers,
        }),
        child_item_id: None,
        child_title: None,
    }
}

fn review_fixture() -> HistoryStore {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let mut file = item(&session, "turn-4", 126, ItemKind::FileChange, String::new());
    file.work = Some(WorkItem {
        title: "Files".into(),
        status: WorkStatus::Succeeded,
        output: String::new(),
        output_dropped_bytes: 0,
        action: None,
        changes: vec![
            FileChange {
                path: "first".into(),
                change: "edit".into(),
                diff: "first diff".into(),
            },
            FileChange {
                path: "second".into(),
                change: "add".into(),
                diff: "second diff".into(),
            },
        ],
    });
    let answers = Some(vec![QuestionAnswer {
        question_id: "q0".into(),
        option_ids: vec!["a".into(), "b".into()],
        text: "free".into(),
    }]);
    let first = review_question("r-a", RequestStatus::Resolved, answers.clone());
    let second = review_question("r-b", RequestStatus::Resolved, answers);
    store
        .commit(
            2,
            &[
                EntityUpdate::ItemChanged {
                    session_id: session.clone(),
                    item: file,
                },
                EntityUpdate::RequestChanged {
                    session_id: session.clone(),
                    request: first,
                },
                EntityUpdate::RequestChanged {
                    session_id: session,
                    request: second,
                },
            ],
            None,
        )
        .unwrap();
    store
}

#[test]
fn r5_j06_r1_valid_json_with_wrong_identity_or_owner_is_storage_failure() {
    let mut failures = Vec::new();
    for case in [
        "item",
        "item-session",
        "item-kind",
        "turn",
        "turn-status",
        "user-reference",
        "final-reference",
        "descriptor",
        "descriptor-preview",
        "work-omitted",
        "request",
        "request-item",
        "file",
        "question",
        "selection",
    ] {
        let store = review_fixture();
        let session = "session-1";
        let result = match case {
            "item" => {
                store.connection.execute("UPDATE paging_items SET header=(SELECT header FROM paging_items WHERE id='item-2') WHERE id='item-5'",[]).unwrap();
                store
                    .read_items(
                        session,
                        "turn-4",
                        2,
                        HistoryItemCollection::All,
                        HistoryWindow::First,
                    )
                    .map(|_| ())
            }
            "item-session" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.sessionId','other-session') WHERE id='item-5'",[]).unwrap();
                store
                    .read_items(
                        session,
                        "turn-4",
                        2,
                        HistoryItemCollection::All,
                        HistoryWindow::First,
                    )
                    .map(|_| ())
            }
            "item-kind" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.kind','notice') WHERE id='item-5'",[]).unwrap();
                store
                    .read_items(
                        session,
                        "turn-4",
                        2,
                        HistoryItemCollection::All,
                        HistoryWindow::First,
                    )
                    .map(|_| ())
            }
            "turn" => {
                store.connection.execute("UPDATE paging_turns SET header=(SELECT header FROM paging_turns WHERE id='turn-3') WHERE id='turn-4'",[]).unwrap();
                store
                    .read_turns(session, 2, HistoryWindow::Latest)
                    .map(|_| ())
            }
            "turn-status" => {
                store.connection.execute("UPDATE paging_turns SET header=json_set(header,'$.status','working') WHERE id='turn-4'",[]).unwrap();
                store
                    .read_turns(session, 2, HistoryWindow::Latest)
                    .map(|_| ())
            }
            "user-reference" => {
                store
                    .connection
                    .execute(
                        "UPDATE paging_turns SET user_item_id='item-3' WHERE id='turn-4'",
                        [],
                    )
                    .unwrap();
                store
                    .read_turns(session, 2, HistoryWindow::Latest)
                    .map(|_| ())
            }
            "final-reference" => {
                store
                    .connection
                    .execute(
                        "UPDATE paging_turns SET final_item_id='item-6' WHERE id='turn-4'",
                        [],
                    )
                    .unwrap();
                store
                    .read_turns(session, 2, HistoryWindow::Latest)
                    .map(|_| ())
            }
            "descriptor" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.text',json((SELECT json_extract(header,'$.text') FROM paging_items WHERE id='item-6'))) WHERE id='item-5'",[]).unwrap();
                store
                    .read_items(
                        session,
                        "turn-4",
                        2,
                        HistoryItemCollection::All,
                        HistoryWindow::First,
                    )
                    .map(|_| ())
            }
            "descriptor-preview" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.text.preview','not the text') WHERE id='item-5'",[]).unwrap();
                store
                    .read_items(
                        session,
                        "turn-4",
                        2,
                        HistoryItemCollection::All,
                        HistoryWindow::First,
                    )
                    .map(|_| ())
            }
            "work-omitted" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.work',NULL) WHERE id='item-126'",[]).unwrap();
                store
                    .read_items(
                        session,
                        "turn-4",
                        2,
                        HistoryItemCollection::All,
                        HistoryWindow::Latest,
                    )
                    .map(|_| ())
            }
            "request" => {
                store.connection.execute("UPDATE paging_requests SET header=(SELECT header FROM paging_requests WHERE id='r-b') WHERE id='r-a'",[]).unwrap();
                store
                    .read_requests(session, "turn-4", 2, HistoryWindow::First)
                    .map(|_| ())
            }
            "request-item" => {
                store.connection.execute("UPDATE paging_requests SET header=json_set(header,'$.itemId','item-2') WHERE id='r-a'",[]).unwrap();
                store
                    .read_requests(session, "turn-4", 2, HistoryWindow::First)
                    .map(|_| ())
            }
            "file" => {
                store.connection.execute("UPDATE paging_files SET header=(SELECT header FROM paging_files WHERE item_id='item-126' AND position=1) WHERE item_id='item-126' AND position=0",[]).unwrap();
                store
                    .read_files(session, "item-126", 2, HistoryWindow::First)
                    .map(|_| ())
            }
            "question" => {
                store.connection.execute("UPDATE paging_questions SET header=(SELECT header FROM paging_questions WHERE request_id='r-a' AND position=1) WHERE request_id='r-a' AND position=0",[]).unwrap();
                store
                    .read_questions(session, "r-a", 2, HistoryWindow::First)
                    .map(|_| ())
            }
            "selection" => {
                let question: String = store
                    .connection
                    .query_row(
                        "SELECT id FROM paging_questions WHERE request_id='r-a' AND position=0",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                store.connection.execute("UPDATE paging_selections SET header=(SELECT header FROM paging_selections WHERE question_id=?1 AND position=1) WHERE question_id=?1 AND position=0",[&question]).unwrap();
                store
                    .read_selections(session, &question, 2, HistoryWindow::First)
                    .map(|_| ())
            }
            _ => unreachable!(),
        };
        if !matches!(
            result,
            Err(HistoryReadError {
                code: HistoryReadErrorCode::StorageUnavailable,
                ..
            })
        ) {
            failures.push(case);
        }
    }
    assert!(
        failures.is_empty(),
        "valid but foreign headers or references were accepted: {failures:?}"
    );
}

#[test]
fn r5_j06_r2_question_receipt_rows_follow_actual_answers_or_resolution() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let answer = QuestionAnswer {
        question_id: "q0".into(),
        option_ids: vec!["a".into()],
        text: String::new(),
    };
    let cases = [
        ("pending-none", RequestStatus::Pending, None, 0, false),
        ("cancelled-none", RequestStatus::Cancelled, None, 0, false),
        (
            "expired-empty",
            RequestStatus::Expired,
            Some(vec![]),
            0,
            false,
        ),
        (
            "resolved-empty",
            RequestStatus::Resolved,
            Some(vec![]),
            2,
            false,
        ),
        (
            "expired-answer",
            RequestStatus::Expired,
            Some(vec![answer.clone()]),
            2,
            true,
        ),
        (
            "pending-answer",
            RequestStatus::Pending,
            Some(vec![answer]),
            2,
            true,
        ),
    ];
    let updates: Vec<_> = cases
        .iter()
        .map(|(id, status, answers, _, _)| EntityUpdate::RequestChanged {
            session_id: session.clone(),
            request: review_question(id, *status, answers.clone()),
        })
        .collect();
    store.commit(2, &updates, None).unwrap();
    let requests = store
        .read_requests(&session, "turn-4", 2, HistoryWindow::First)
        .unwrap();
    let mut failures = Vec::new();
    for (id, _, _, expected, has_answers) in cases {
        let request = requests
            .entries
            .iter()
            .find(|request| request.id == id)
            .unwrap();
        let questions = store
            .read_questions(&session, id, 2, HistoryWindow::First)
            .unwrap();
        if request.question_count != 2
            || request.has_answers != has_answers
            || questions.entries.len() != expected
        {
            failures.push(format!(
                "{id}: count={}, hasAnswers={}, rows={}",
                request.question_count,
                request.has_answers,
                questions.entries.len()
            ));
        }
        if id == "resolved-empty" && !questions.entries.iter().all(|question| question.skipped) {
            failures.push("resolved-empty did not retain skipped questions".into());
        }
    }
    assert!(
        failures.is_empty(),
        "incorrect receipt projection: {failures:?}"
    );
}

#[test]
fn genuine_runtime_v6_fixtures_preserve_records_and_question_receipts() {
    const SUBMITTED: &str = include_str!("../../../tests/fixtures/paged-history/submitted-v6.sql");
    const SETTLED: &str = include_str!("../../../tests/fixtures/paged-history/settled-v6.sql");
    fn rows(db: &Connection, sql: &str) -> Vec<Vec<rusqlite::types::Value>> {
        let mut statement = db.prepare(sql).unwrap();
        let columns = statement.column_count();
        let mut result = Vec::new();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            result.push((0..columns).map(|index| row.get(index).unwrap()).collect());
        }
        result
    }
    const QUERIES: &[&str] = &[
        "SELECT id,sequence FROM metadata ORDER BY id",
        "SELECT id,payload FROM sessions ORDER BY id",
        "SELECT id,session_id,position,payload FROM turns ORDER BY id",
        "SELECT id,session_id,turn_id,position,payload FROM items ORDER BY id",
        "SELECT id,session_id,turn_id,payload FROM requests ORDER BY rowid",
        "SELECT command_id,payload FROM receipts ORDER BY command_id",
        "SELECT id,token,provider_instance FROM owned_runtimes ORDER BY id",
        "SELECT id,root,position,payload FROM projects ORDER BY id",
        "SELECT key,value FROM settings ORDER BY key",
    ];
    for (fixture, submitted) in [(SUBMITTED, true), (SETTLED, false)] {
        for fail in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("history.sqlite3");
            let db = Connection::open(&path).unwrap();
            db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
            db.execute_batch(fixture).unwrap();
            let version: u32 = db
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, 6);
            let original: Vec<_> = QUERIES.iter().map(|sql| rows(&db, sql)).collect();
            let summary: SessionSummary = serde_json::from_str(
                &db.query_row::<String, _, _>("SELECT payload FROM sessions LIMIT 1", [], |row| {
                    row.get(0)
                })
                .unwrap(),
            )
            .unwrap();
            let turn: Turn = serde_json::from_str(
                &db.query_row::<String, _, _>("SELECT payload FROM turns LIMIT 1", [], |row| {
                    row.get(0)
                })
                .unwrap(),
            )
            .unwrap();
            let request: ApprovalRequest = serde_json::from_str(
                &db.query_row::<String, _, _>("SELECT payload FROM requests LIMIT 1", [], |row| {
                    row.get(0)
                })
                .unwrap(),
            )
            .unwrap();
            let unfinished:i64=db.query_row("SELECT count(*) FROM items WHERE json_extract(payload,'$.completed')=0 AND json_extract(payload,'$.text')=''",[],|row|row.get(0)).unwrap();
            assert!(summary.provider_conversation_reference.is_some());
            assert_eq!(
                request
                    .question
                    .as_ref()
                    .unwrap()
                    .answers
                    .as_ref()
                    .unwrap()
                    .len(),
                2
            );
            if submitted {
                assert!(turn.status.is_active());
                assert_eq!(unfinished, 2);
                assert_eq!(request.status, RequestStatus::Pending);
                assert!(request.response_submitted);
                assert_eq!(original[5].len(), 7);
                assert_eq!(original[6].len(), 1);
            } else {
                assert_eq!(turn.status, TurnStatus::Completed);
                assert_eq!(request.status, RequestStatus::Expired);
                assert!(request.uncertain);
            }
            if fail {
                db.execute_batch("CREATE TABLE paging_items (fault TEXT)")
                    .unwrap();
            }
            drop(db);
            let original_bytes = std::fs::read(&path).unwrap();
            if fail {
                assert!(HistoryStore::open(dir.path()).is_err());
                assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
                continue;
            }
            // Open only the store: the historical runtime token is never executed.
            let store = HistoryStore::open(dir.path()).unwrap();
            for (index, (sql, before)) in QUERIES.iter().zip(original.iter()).enumerate() {
                if index == 2 {
                    let expected: Vec<Turn> = before
                        .iter()
                        .map(|row| match &row[3] {
                            rusqlite::types::Value::Text(payload) => {
                                serde_json::from_str(payload).unwrap()
                            }
                            _ => panic!("invalid Turn fixture"),
                        })
                        .collect();
                    let actual: Vec<Turn> = store
                        .connection
                        .prepare("SELECT id FROM paging_turns ORDER BY id")
                        .unwrap()
                        .query_map([], |row| row.get::<_, String>(0))
                        .unwrap()
                        .map(|id| {
                            super::history_canonical::turn(&store.connection, &id.unwrap()).unwrap()
                        })
                        .collect();
                    assert_eq!(actual, expected, "Turn records changed");
                } else if index == 3 {
                    let expected: Vec<Item> = before
                        .iter()
                        .map(|row| match &row[4] {
                            rusqlite::types::Value::Text(payload) => {
                                serde_json::from_str(payload).unwrap()
                            }
                            _ => panic!("invalid Item fixture"),
                        })
                        .collect();
                    let actual: Vec<Item> = store
                        .connection
                        .prepare("SELECT id FROM paging_items ORDER BY id")
                        .unwrap()
                        .query_map([], |row| row.get::<_, String>(0))
                        .unwrap()
                        .map(|id| {
                            super::history_canonical::item(&store.connection, &id.unwrap()).unwrap()
                        })
                        .collect();
                    assert_eq!(actual, expected, "Item records changed");
                } else {
                    assert_eq!(&rows(&store.connection, sql), before, "changed rows: {sql}");
                }
            }
            let actual_version: u32 = store
                .connection
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(actual_version, 17);
            let stored_summary: SessionSummary = serde_json::from_str(
                &store
                    .connection
                    .query_row::<String, _, _>("SELECT payload FROM sessions LIMIT 1", [], |row| {
                        row.get(0)
                    })
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(stored_summary, summary);
            for row in &original[5] {
                let (rusqlite::types::Value::Text(id), rusqlite::types::Value::Text(payload)) =
                    (&row[0], &row[1])
                else {
                    panic!("invalid receipt fixture")
                };
                assert_eq!(
                    store.receipt(id).unwrap().unwrap(),
                    serde_json::from_str::<CommandReceipt>(payload).unwrap()
                );
            }
            let sequence: u32 = store
                .connection
                .query_row("SELECT sequence FROM metadata", [], |row| row.get(0))
                .unwrap();
            let turns = store
                .read_turns(&summary.id, sequence, HistoryWindow::Latest)
                .unwrap();
            assert_eq!(turns.entries.len(), 1);
            assert_eq!(turns.entries[0].id, turn.id);
            assert_eq!(turns.entries[0].has_unfinished_content, unfinished > 0);
            let requests = store
                .read_requests(&summary.id, &turn.id, sequence, HistoryWindow::First)
                .unwrap();
            assert_eq!(requests.entries.len(), 1);
            assert_eq!(requests.entries[0].id, request.id);
            assert_eq!(requests.entries[0].status, request.status);
            assert_eq!(requests.entries[0].uncertain, request.uncertain);
            assert_eq!(requests.entries[0].question_count, 2);
            assert!(requests.entries[0].has_answers);
            let questions = store
                .read_questions(&summary.id, &request.id, sequence, HistoryWindow::First)
                .unwrap();
            assert_eq!(questions.entries.len(), 2);
            assert_eq!(questions.entries[0].prompt.preview, "Which color?");
            assert_eq!(
                questions.entries[1].free_text.as_ref().unwrap().preview,
                "violet-lantern"
            );
            let selections = store
                .read_selections(
                    &summary.id,
                    &questions.entries[0].id,
                    sequence,
                    HistoryWindow::First,
                )
                .unwrap();
            assert_eq!(selections.entries[0].label.preview, "Amber");
        }
    }
}

// Test-only reconstruction independently traverses the bounded public projections.
// Production reads must never use it to hydrate an entire Item or Session.
fn complete_text(store: &HistoryStore, session: &str, value: &HistoryTextValue) -> String {
    let mut output = String::new();
    let mut window = HistoryTextWindow::Head;
    loop {
        let chunk = store
            .read_text(session, 0, value.text_ref.clone(), window)
            .unwrap();
        assert_eq!(chunk.start_byte.parse::<usize>().unwrap(), output.len());
        output.push_str(&chunk.text);
        if !chunk.has_later {
            break;
        }
        window = HistoryTextWindow::After {
            cursor: chunk.after_cursor.unwrap(),
        };
    }
    assert_eq!(output.len().to_string(), value.byte_length);
    output
}

fn normalized_turn(store: &HistoryStore, session: &str, id: &str) -> Turn {
    let page = store
        .read_turns(
            session,
            0,
            HistoryWindow::Around {
                anchor_id: id.into(),
            },
        )
        .unwrap();
    let value = page.entries.into_iter().find(|turn| turn.id == id).unwrap();
    Turn {
        native_boundary: None,
        changes: None,
        background_task_id: None,
        origin: bytebite_code_contracts::TurnOrigin::User,
        compaction: None,
        automatic_restart_chain: None,
        delegated_task_ids: None,
        work_modes: None,
        id: value.id,
        session_id: value.session_id,
        position: value.position,
        status: value.status,
        started_at_ms: value.started_at_ms,
        settled_at_ms: value.settled_at_ms,
        model_selection: ModelSelection {
            provider: complete_text(store, session, &value.model_provider),
            model: complete_text(store, session, &value.model_id),
            effort: value
                .model_effort
                .as_ref()
                .map(|text| complete_text(store, session, text)),
            modes: vec![],
        },
        resolved_model: value.resolved_model,
        progress: value.progress,
        runtime_mode: complete_text(store, session, &value.runtime_mode),
        failure_detail: value.failure_detail,
        limit: value.limit,
        limit_continuation: value.limit_continuation,
        error: value
            .error
            .as_ref()
            .map(|text| complete_text(store, session, text)),
    }
}

fn normalized_item(store: &HistoryStore, session: &str, turn: &str, id: &str) -> Item {
    let page = store
        .read_items(
            session,
            turn,
            0,
            HistoryItemCollection::All,
            HistoryWindow::Around {
                anchor_id: id.into(),
            },
        )
        .unwrap();
    let value = page.entries.into_iter().find(|item| item.id == id).unwrap();
    let provider_reference:Option<String>=store.connection.query_row("SELECT provider_reference FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND id=?3",params![session,turn,id],|row|row.get(0)).unwrap();
    let work = value.work.as_ref().map(|work| {
        let mut changes = Vec::new();
        let mut window = HistoryWindow::First;
        loop {
            let files = store.read_files(session, id, 0, window).unwrap();
            for file in files.entries {
                changes.push(FileChange {
                    path: complete_text(store, session, &file.path),
                    change: complete_text(store, session, &file.change),
                    diff: complete_text(store, session, &file.diff),
                });
            }
            if !files.has_newer {
                break;
            }
            window = HistoryWindow::After {
                cursor: files.after_cursor.unwrap(),
            };
        }
        assert_eq!(changes.len(), work.change_count as usize);
        WorkItem {
            title: complete_text(store, session, &work.title),
            status: work.status,
            output: complete_text(store, session, &work.output),
            output_dropped_bytes: work.output_dropped_bytes,
            action: work.action.clone(),
            changes,
        }
    });
    Item {
        delegated_task_ids: None,
        child_request: None,
        skills: None,
        attachments: None,
        id: value.id,
        session_id: value.session_id,
        turn_id: value.turn_id,
        position: value.position,
        completed: value.completed,
        kind: value.kind,
        created_at_ms: value.created_at_ms,
        text: complete_text(store, session, &value.text),
        provider_reference,
        work,
        subagent: None,
        child_item_id: None,
        sender_session_id: None,
        compaction: None,
        inline_compaction: None,
    }
}

#[test]
fn normalized_records_roundtrip_every_field_and_completed_replacements() {
    use bytebite_code_contracts::{ToolAction, ToolActionKind};

    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let mut turn = turn(&session, 0);
    turn.model_selection = ModelSelection {
        provider: "codex 🦈".into(),
        model: String::new(),
        effort: Some(String::new()),
        modes: vec![],
    };
    turn.runtime_mode = "mode é🙂\n".repeat(11000);
    turn.error = Some(String::new());
    turn.status = TurnStatus::Failed;
    turn.started_at_ms = 123.25;
    turn.settled_at_ms = Some(234.5);
    let mut record = item(
        &session,
        "turn-4",
        126,
        ItemKind::FileChange,
        "text 🐋\n".repeat(11000),
    );
    record.created_at_ms = 987.125;
    record.provider_reference = Some(String::new());
    let mut action = ToolAction::new(ToolActionKind::Edit, "α/🐟.rs", Some("Update the parser"));
    action.path = Some("α/🐟.rs".into());
    record.work = Some(WorkItem {
        title: String::new(),
        status: WorkStatus::Failed,
        output: "out\0é".repeat(14000),
        output_dropped_bytes: u32::MAX,
        action: Some(action),
        changes: vec![
            FileChange {
                path: "α/🐟.rs".into(),
                change: "edit".into(),
                diff: "+é🙂\n".repeat(11000),
            },
            FileChange {
                path: String::new(),
                change: "delete".into(),
                diff: String::new(),
            },
            FileChange {
                path: "last".into(),
                change: String::new(),
                diff: "end".into(),
            },
        ],
    });
    let without_answers = review_question("none", RequestStatus::Cancelled, None);
    let empty_answers = review_question("empty", RequestStatus::Resolved, Some(vec![]));
    let filled_answers = review_question(
        "filled",
        RequestStatus::Expired,
        Some(vec![QuestionAnswer {
            question_id: "q0".into(),
            option_ids: vec!["b".into()],
            text: "🦈".into(),
        }]),
    );
    let requests = vec![without_answers, empty_answers, filled_answers];
    let mut updates = vec![
        EntityUpdate::TurnChanged {
            session_id: session.clone(),
            turn: turn.clone(),
        },
        EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: record.clone(),
        },
    ];
    updates.extend(
        requests
            .iter()
            .cloned()
            .map(|request| EntityUpdate::RequestChanged {
                session_id: session.clone(),
                request,
            }),
    );
    store.commit(2, &updates, None).unwrap();
    assert_eq!(normalized_turn(&store, &session, &turn.id), turn);
    assert_eq!(
        normalized_item(&store, &session, &record.turn_id, &record.id),
        record
    );
    for request in &requests {
        let raw: String = store
            .connection
            .query_row(
                "SELECT payload FROM requests WHERE id=?1",
                [&request.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<ApprovalRequest>(&raw).unwrap(),
            *request
        );
    }
    // The old model allows a completed Item to be replaced by another completed value.
    record.text = "replacement 🌊".into();
    record.provider_reference = Some("native-ref".into());
    let work = record.work.as_mut().unwrap();
    work.title = "renamed".into();
    work.status = WorkStatus::Succeeded;
    work.output = String::new();
    work.output_dropped_bytes = 0;
    work.changes.reverse();
    let mut action = ToolAction::new(ToolActionKind::Create, "last", Some("Write the final file"));
    action.path = Some("last".into());
    work.action = Some(action);
    store
        .commit(
            3,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: record.clone(),
            }],
            None,
        )
        .unwrap();
    assert_eq!(
        normalized_item(&store, &session, &record.turn_id, &record.id),
        record
    );
    turn.model_selection.effort = None;
    turn.error = None;
    store
        .commit(
            4,
            &[EntityUpdate::TurnChanged {
                session_id: session.clone(),
                turn: turn.clone(),
            }],
            None,
        )
        .unwrap();
    assert_eq!(normalized_turn(&store, &session, &turn.id), turn);
}

#[test]
fn v8_canonical_migration_preserves_genuine_v6_records_and_request_foreign_key() {
    for fixture in [
        include_str!("../../../tests/fixtures/paged-history/submitted-v6.sql"),
        include_str!("../../../tests/fixtures/paged-history/settled-v6.sql"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        db.execute_batch(fixture).unwrap();
        let version: u32 = db
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 6);
        let turns: Vec<Turn> = db
            .prepare("SELECT payload FROM turns ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|row| serde_json::from_str(&row.unwrap()).unwrap())
            .collect();
        let items: Vec<Item> = db
            .prepare("SELECT payload FROM items ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|row| serde_json::from_str(&row.unwrap()).unwrap())
            .collect();
        let requests: Vec<(String, String)> = db
            .prepare("SELECT id,payload FROM requests ORDER BY rowid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let receipts: Vec<(String, String)> = db
            .prepare("SELECT command_id,payload FROM receipts ORDER BY command_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let runtimes: Vec<(String, String, String)> = db
            .prepare("SELECT id,token,provider_instance FROM owned_runtimes ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        drop(db);
        let store = HistoryStore::open(dir.path()).unwrap();
        let version: u32 = store
            .connection
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 17);
        for table in ["turns", "items"] {
            let exists: bool = store
                .connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(!exists, "legacy {table} still stores duplicate bodies");
        }
        for turn in &turns {
            assert_eq!(normalized_turn(&store, &turn.session_id, &turn.id), *turn);
        }
        for item in &items {
            assert_eq!(
                normalized_item(&store, &item.session_id, &item.turn_id, &item.id),
                *item
            );
        }
        let actual_requests: Vec<(String, String)> = store
            .connection
            .prepare("SELECT id,payload FROM requests ORDER BY rowid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(actual_requests, requests);
        for (id, payload) in receipts {
            assert_eq!(
                store.receipt(&id).unwrap().unwrap(),
                serde_json::from_str::<CommandReceipt>(&payload).unwrap()
            );
        }
        assert_eq!(store.owned_runtimes().unwrap(), runtimes);
        let parent:String=store.connection.query_row("SELECT \"table\" FROM pragma_foreign_key_list('requests') WHERE \"from\"='turn_id'",[],|r|r.get(0)).unwrap();
        assert_eq!(parent, "paging_turns");
        let foreign_key_errors: i64 = store
            .connection
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(foreign_key_errors, 0);
    }
}

#[test]
fn v8_failure_rolls_back_both_v6_and_v7_sources() {
    for start_version in [6_u32, 7] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let mut db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        db.execute_batch(include_str!(
            "../../../tests/fixtures/paged-history/submitted-v6.sql"
        ))
        .unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        if start_version == 7 {
            let tx = db.transaction().unwrap();
            super::history_index::migrate(&tx).unwrap();
            tx.commit().unwrap();
        }
        let actual: u32 = db
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(actual, start_version);
        db.execute_batch("CREATE TABLE requests_v8(fault TEXT)")
            .unwrap();
        drop(db);
        let before = std::fs::read(&path).unwrap();
        assert!(
            HistoryStore::open(dir.path()).is_err(),
            "v{start_version} must reject a failure after v7 indexing"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "v{start_version} must roll back all changes"
        );
    }
}

#[test]
fn v8_refuses_corrupt_v7_projection_without_removing_the_original() {
    for corruption in ["header", "part", "request", "answer"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let mut db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        db.execute_batch(include_str!(
            "../../../tests/fixtures/paged-history/submitted-v6.sql"
        ))
        .unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        let tx = db.transaction().unwrap();
        super::history_index::migrate(&tx).unwrap();
        tx.commit().unwrap();
        match corruption {
            "header" => {
                db.execute("UPDATE paging_items SET header=json_set(header,'$.text.preview','forged') WHERE position=0",[]).unwrap();
            }
            "part" => {
                db.execute("UPDATE paging_text_parts SET content='forged' WHERE text_id=(SELECT json_extract(header,'$.text.textRef.id') FROM paging_items WHERE position=0) AND position=0",[]).unwrap();
            }
            "request" => {
                db.execute("UPDATE paging_requests SET header=json_set(header,'$.hasAnswers',json('false'))",[]).unwrap();
            }
            "answer" => {
                db.execute("UPDATE paging_questions SET header=json_set(header,'$.skipped',json('true')) WHERE position=0",[]).unwrap();
            }
            _ => unreachable!(),
        }
        drop(db);
        let before = std::fs::read(&path).unwrap();
        assert!(
            HistoryStore::open(dir.path()).is_err(),
            "v8 must reject {corruption} corruption"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn unchanged_values_keep_revisions_and_do_not_rewrite_text_or_files() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let mut record = item(
        &session,
        "turn-4",
        126,
        ItemKind::FileChange,
        format!("{}{}", "x".repeat(512), "a".repeat(1024)),
    );
    record.work = Some(WorkItem {
        title: "same title".into(),
        status: WorkStatus::Running,
        output: "same output".into(),
        output_dropped_bytes: 4,
        action: None,
        changes: vec![
            FileChange {
                path: "path1".into(),
                change: "edit".into(),
                diff: "same diff".into(),
            },
            FileChange {
                path: "path2".into(),
                change: "add".into(),
                diff: String::new(),
            },
        ],
    });
    store
        .commit(
            2,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: record.clone(),
            }],
            None,
        )
        .unwrap();
    let before = store
        .read_items(
            &session,
            "turn-4",
            2,
            HistoryItemCollection::All,
            HistoryWindow::Around {
                anchor_id: record.id.clone(),
            },
        )
        .unwrap()
        .entries
        .remove(0);
    let files = store
        .read_files(&session, &record.id, 2, HistoryWindow::First)
        .unwrap();
    let prior_cursor = files.after_cursor.clone().unwrap();
    store.connection.execute_batch("CREATE TABLE unchanged_audit(table_name TEXT); CREATE TRIGGER unchanged_text_update AFTER UPDATE ON paging_texts BEGIN INSERT INTO unchanged_audit VALUES('text'); END; CREATE TRIGGER unchanged_parts_insert AFTER INSERT ON paging_text_parts BEGIN INSERT INTO unchanged_audit VALUES('part'); END; CREATE TRIGGER unchanged_parts_delete AFTER DELETE ON paging_text_parts BEGIN INSERT INTO unchanged_audit VALUES('part'); END; CREATE TRIGGER unchanged_files_update AFTER UPDATE ON paging_files BEGIN INSERT INTO unchanged_audit VALUES('file'); END;").unwrap();
    record.created_at_ms += 1.0;
    record.work.as_mut().unwrap().status = WorkStatus::Succeeded;
    store
        .commit(
            3,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: record.clone(),
            }],
            None,
        )
        .unwrap();
    let writes: i64 = store
        .connection
        .query_row("SELECT count(*) FROM unchanged_audit", [], |r| r.get(0))
        .unwrap();
    let after = store
        .read_items(
            &session,
            "turn-4",
            3,
            HistoryItemCollection::All,
            HistoryWindow::Around {
                anchor_id: record.id.clone(),
            },
        )
        .unwrap()
        .entries
        .remove(0);
    let after_files = store
        .read_files(&session, &record.id, 3, HistoryWindow::First)
        .unwrap();
    assert_eq!(
        writes, 0,
        "metadata-only Item updates must not rewrite unchanged text or file descriptors"
    );
    assert_eq!(before.text.text_ref, after.text.text_ref);
    assert_eq!(
        before.work.unwrap().output.text_ref,
        after.work.unwrap().output.text_ref
    );
    assert_eq!(files.collection_revision, after_files.collection_revision);
    assert!(
        store
            .read_files(
                &session,
                &record.id,
                3,
                HistoryWindow::Before {
                    cursor: prior_cursor
                }
            )
            .is_ok()
    );
    record.text = format!("{}{}", "x".repeat(512), "b".repeat(1024));
    store
        .commit(
            4,
            &[EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: record,
            }],
            None,
        )
        .unwrap();
    assert_eq!(
        store
            .read_text(&session, 4, before.text.text_ref, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
}

#[test]
#[ignore = "manual SQLite storage measurement after migration"]
fn v8_reports_physical_pages_and_freelist_without_vacuum() {
    fn stats(db: &Connection, path: &std::path::Path) -> serde_json::Value {
        let page_size: i64 = db
            .pragma_query_value(None, "page_size", |r| r.get(0))
            .unwrap();
        let page_count: i64 = db
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .unwrap();
        let freelist_count: i64 = db
            .pragma_query_value(None, "freelist_count", |r| r.get(0))
            .unwrap();
        let file_bytes = std::fs::metadata(path).unwrap().len();
        assert_eq!(file_bytes, (page_size * page_count) as u64);
        assert!((0..=page_count).contains(&freelist_count));
        serde_json::json!({"pageSize":page_size,"pageCount":page_count,"freelistCount":freelist_count,"fileBytes":file_bytes})
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let mut db = Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
    db.execute_batch(include_str!(
        "../../../tests/fixtures/paged-history/submitted-v6.sql"
    ))
    .unwrap();
    let raw: String = db
        .query_row("SELECT payload FROM items WHERE position=0", [], |r| {
            r.get(0)
        })
        .unwrap();
    let mut original: Item = serde_json::from_str(&raw).unwrap();
    original.text = "🦈\nabc".repeat(1000000);
    db.execute(
        "UPDATE items SET payload=?1 WHERE id=?2",
        params![serde_json::to_string(&original).unwrap(), original.id],
    )
    .unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
    let tx = db.transaction().unwrap();
    super::history_index::migrate(&tx).unwrap();
    tx.commit().unwrap();
    let before = stats(&db, &path);
    let legacy_body_bytes: i64 = db
        .query_row(
            "SELECT sum(length(CAST(payload AS BLOB))) FROM items",
            [],
            |r| r.get(0),
        )
        .unwrap();
    drop(db);
    let store = HistoryStore::open(dir.path()).unwrap();
    let after = stats(&store.connection, &path);
    assert_eq!(
        normalized_item(
            &store,
            &original.session_id,
            &original.turn_id,
            &original.id
        ),
        original
    );
    let legacy_exists: bool = store
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='items')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!legacy_exists);
    println!(
        "V8_STORAGE {}",
        serde_json::json!({"bodyBytes":original.text.len(),"removedLegacyPayloadBytes":legacy_body_bytes,"before":before,"after":after,"vacuum":false})
    );
}

#[test]
fn cold_receipt_corruption_is_detected_on_lookup_not_startup() {
    let dir = tempfile::tempdir().unwrap();
    let store_dir = dir.path().join("store");
    drop(HistoryStore::open(&store_dir).unwrap());
    let db = Connection::open(store_dir.join("history.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO receipts(command_id,payload,session_id) VALUES ('poison','not-json',NULL)",
        [],
    )
    .unwrap();
    drop(db);
    let provider = Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
        PathBuf::from("/missing-unused"),
    ));
    let engine = Engine::open(dir.path().into(), provider, store_dir.clone());
    assert!(
        engine.snapshot().storage.as_ref().unwrap().error.is_none(),
        "unopened corrupt receipts must not be decoded at launch"
    );
    let accepted = engine.dispatch(Command::SaveSetting {
        command_id: "first".into(),
        setting: Setting {
            key: "key".into(),
            value: serde_json::json!(1),
        },
    });
    assert!(accepted.accepted);
    let corrupted = engine.dispatch(Command::ClearSetting {
        command_id: "poison".into(),
        key: "key".into(),
    });
    assert!(!corrupted.accepted);
    assert!(
        engine.snapshot().storage.as_ref().unwrap().error.is_some(),
        "a failed receipt lookup must trip storage failure"
    );
    let refused = engine.dispatch(Command::ClearSetting {
        command_id: "new".into(),
        key: "key".into(),
    });
    assert!(!refused.accepted);
    assert_eq!(
        engine.read_settings().unwrap().settings[0].value,
        serde_json::json!(1)
    );
}

#[test]
fn indexed_startup_recovery_expires_submitted_questions_without_reading_cold_bodies() {
    for fail in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        db.execute_batch(include_str!(
            "../../../tests/fixtures/paged-history/submitted-v6.sql"
        ))
        .unwrap();
        drop(db);
        // Store-only migration and recovery never execute the captured runtime token.
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let tokens = store.owned_runtimes().unwrap();
        let mut summaries = store.summaries().unwrap();
        let summary = summaries[0].clone();
        let raw: String = store
            .connection
            .query_row("SELECT payload FROM requests LIMIT 1", [], |row| row.get(0))
            .unwrap();
        let original: ApprovalRequest = serde_json::from_str(&raw).unwrap();
        let sequence: u32 = store
            .connection
            .query_row("SELECT sequence FROM metadata", [], |row| row.get(0))
            .unwrap();
        store.connection.execute("UPDATE paging_text_parts SET content='corrupt cold body' WHERE text_id=(SELECT id FROM paging_texts WHERE owner_id=(SELECT user_item_id FROM paging_turns LIMIT 1) AND field='text') AND position=0",[]).unwrap();
        if fail {
            store.connection.execute_batch("CREATE TRIGGER reject_recovery BEFORE UPDATE ON paging_items WHEN OLD.completed=0 BEGIN SELECT RAISE(ABORT,'injected recovery failure'); END;").unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        let outcome =
            super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0);
        if fail {
            assert!(outcome.is_err());
            assert_eq!(std::fs::read(&path).unwrap(), before);
            let raw: String = store
                .connection
                .query_row("SELECT payload FROM requests LIMIT 1", [], |row| row.get(0))
                .unwrap();
            assert_eq!(
                serde_json::from_str::<ApprovalRequest>(&raw).unwrap(),
                original
            );
            assert_eq!(store.summaries().unwrap()[0], summary);
        } else {
            assert_eq!(outcome.unwrap().0, sequence + 4);
            let raw: String = store
                .connection
                .query_row("SELECT payload FROM requests LIMIT 1", [], |row| row.get(0))
                .unwrap();
            let expired: ApprovalRequest = serde_json::from_str(&raw).unwrap();
            assert_eq!(expired.status, RequestStatus::Expired);
            assert!(expired.uncertain);
            assert_eq!(expired.question, original.question);
            assert_eq!(expired.provider_reference, original.provider_reference);
            assert_eq!(summaries[0].latest_turn_status, TurnStatus::Interrupted);
            // Nothing waits in the queue, so recovery leaves it unpaused.
            assert!(!summaries[0].queue.paused && summaries[0].unread);
            let work_status:String=store.connection.query_row("SELECT json_extract(header,'$.work.status') FROM paging_items WHERE completed=0 AND json_type(header,'$.work')='object'",[],|row|row.get(0)).unwrap();
            assert_eq!(work_status, "unconfirmed");
            assert_eq!(store.owned_runtimes().unwrap(), tokens);
        }
    }
}

#[test]
fn startup_resolves_pending_turn_changes_and_keeps_measured_and_legacy_rows() {
    use bytebite_code_contracts::{TurnChanges, TurnChangesUnavailableReason};
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let mut measured = turn(&session, 1);
    measured.changes = Some(TurnChanges::Measured {
        file_count: 0,
        additions: 0,
        deletions: 0,
        kind: None,
        single_path: None,
        files: vec![bytebite_code_contracts::TurnFile {
            path: "out/deck.pptx".into(),
            size: 7,
        }],
    });
    let mut pending = turn(&session, 2);
    pending.changes = Some(TurnChanges::Pending);
    let mut working = turn(&session, 4);
    working.status = TurnStatus::Working;
    working.settled_at_ms = None;
    let mut summary = store.summaries().unwrap().remove(0);
    summary.latest_turn_status = TurnStatus::Working;
    store
        .commit(
            2,
            &[
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: measured.clone(),
                },
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: pending,
                },
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: working,
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
        )
        .unwrap();

    let mut summaries = store.summaries().unwrap();
    super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0).unwrap();
    let first = store.read_turns(&session, 5, HistoryWindow::First).unwrap();
    let latest = store
        .read_turns(&session, 5, HistoryWindow::Latest)
        .unwrap();
    let lost = Some(TurnChanges::Unavailable {
        reason: TurnChangesUnavailableReason::LostBoundary,
    });
    let at = |position| {
        first
            .entries
            .iter()
            .chain(&latest.entries)
            .find(|entry| entry.position == position)
            .unwrap()
    };
    assert_eq!(at(0).changes, None);
    assert_eq!(at(1).changes, measured.changes);
    assert_eq!(at(2).changes, lost);
    assert_eq!(at(4).changes, lost);
    assert_eq!(at(4).status, TurnStatus::Interrupted);
}

#[test]
fn indexed_recovery_pauses_settled_queues_and_preserves_empty_answer_uncertainty() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let mut summary = store.summaries().unwrap().remove(0);
    summary.queue.entries.push(QueuedMessage {
        delivery_turn_id: None,
        possible_repeat: None,
        child_request: None,
        skills: None,
        background_task_id: None,
        sender_session_id: None,
        delegated_task_ids: None,
        child_request_id: None,
        attachments: None,
        work_modes: None,
        id: "queued".into(),
        text: "next".into(),
        model_selection: summary.latest_model_selection.clone(),
        runtime_mode: "mode".into(),
    });
    store
        .commit(
            2,
            &[EntityUpdate::SessionChanged { session: summary }],
            None,
        )
        .unwrap();
    let mut summaries = store.summaries().unwrap();
    super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0).unwrap();
    assert!(summaries[0].queue.paused && summaries[0].unread);
    assert_eq!(summaries[0].latest_turn_status, TurnStatus::Completed);
    assert_eq!(summaries[0].queue.entries[0].text, "next");
    let mut active = turn(&session, 4);
    active.status = TurnStatus::Working;
    active.settled_at_ms = None;
    let request = review_question("empty-pending", RequestStatus::Pending, Some(vec![]));
    let mut summary = summaries.remove(0);
    summary.latest_turn_status = TurnStatus::Working;
    summary.pending_requests = 1;
    summary.pending_questions = 1;
    store
        .commit(
            3,
            &[
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: active,
                },
                EntityUpdate::RequestChanged {
                    session_id: session.clone(),
                    request,
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
        )
        .unwrap();
    let mut summaries = store.summaries().unwrap();
    super::history_recovery::startup(&mut store, &mut summaries, "recovered", 124.0).unwrap();
    let raw: String = store
        .connection
        .query_row(
            "SELECT payload FROM requests WHERE id='empty-pending'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let expired: ApprovalRequest = serde_json::from_str(&raw).unwrap();
    assert_eq!(expired.status, RequestStatus::Expired);
    assert!(
        expired.uncertain,
        "Some(empty) is still an attempted answer whose outcome is unknown"
    );
    assert_eq!(expired.question.unwrap().answers, Some(vec![]));
    let page = store
        .read_requests(&session, "turn-4", 4, HistoryWindow::First)
        .unwrap();
    assert!(!page.entries[0].has_answers);
    assert!(
        store
            .read_questions(&session, "empty-pending", 4, HistoryWindow::First)
            .unwrap()
            .entries
            .is_empty()
    );
}

#[test]
fn indexed_recovery_does_not_publish_summary_on_late_storage_failure() {
    let mut store = HistoryStore::memory().unwrap();
    populated(&mut store);
    let mut summary = store.summaries().unwrap().remove(0);
    summary.queue.entries.push(QueuedMessage {
        delivery_turn_id: None,
        possible_repeat: None,
        child_request: None,
        skills: None,
        background_task_id: None,
        sender_session_id: None,
        delegated_task_ids: None,
        child_request_id: None,
        attachments: None,
        work_modes: None,
        id: "queued".into(),
        text: "next".into(),
        model_selection: summary.latest_model_selection.clone(),
        runtime_mode: "mode".into(),
    });
    store
        .commit(
            2,
            &[EntityUpdate::SessionChanged { session: summary }],
            None,
        )
        .unwrap();
    let mut summaries = store.summaries().unwrap();
    let before = summaries.clone();
    store.connection.execute_batch("CREATE TRIGGER reject_recovery_sequence BEFORE UPDATE ON metadata BEGIN SELECT RAISE(ABORT,'late recovery failure'); END;").unwrap();
    assert!(
        super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0).is_err()
    );
    assert_eq!(
        summaries, before,
        "a failed durable recovery must not expose its summary changes"
    );
    assert_eq!(store.summaries().unwrap(), before);
    let sequence: u32 = store
        .connection
        .query_row("SELECT sequence FROM metadata", [], |row| row.get(0))
        .unwrap();
    assert_eq!(sequence, 2);
}

#[test]
fn r5_j06_r3_existing_v8_recovery_refuses_corrupt_active_headers_atomically() {
    let mut accepted = Vec::new();
    for case in [
        "turn-position",
        "turn-status",
        "turn-text-owner",
        "item-kind",
        "item-work-omitted",
        "item-text-owner",
        "item-output-owner",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        db.execute_batch(include_str!(
            "../../../tests/fixtures/paged-history/submitted-v6.sql"
        ))
        .unwrap();
        drop(db);
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let version: u32 = store
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 17);
        let command: String = store
            .connection
            .query_row(
                "SELECT id FROM paging_items WHERE kind='\"commandExecution\"' AND completed=0",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let assistant: String = store
            .connection
            .query_row(
                "SELECT id FROM paging_items WHERE kind='\"assistantMessage\"' AND completed=0",
                [],
                |row| row.get(0),
            )
            .unwrap();
        match case {
            "turn-position" => {
                store
                    .connection
                    .execute(
                        "UPDATE paging_turns SET header=json_set(header,'$.position',99)",
                        [],
                    )
                    .unwrap();
            }
            "turn-status" => {
                store
                    .connection
                    .execute(
                        "UPDATE paging_turns SET header=json_set(header,'$.status','stopping')",
                        [],
                    )
                    .unwrap();
            }
            "turn-text-owner" => {
                store.connection.execute("UPDATE paging_turns SET header=json_set(header,'$.modelProvider.textRef',json((SELECT json_extract(header,'$.text.textRef') FROM paging_items WHERE id=?1)))",[&assistant]).unwrap();
            }
            "item-kind" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.kind','notice') WHERE id=?1",[&command]).unwrap();
            }
            "item-work-omitted" => {
                store
                    .connection
                    .execute(
                        "UPDATE paging_items SET header=json_set(header,'$.work',NULL) WHERE id=?1",
                        [&command],
                    )
                    .unwrap();
            }
            "item-text-owner" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.text',json((SELECT json_extract(header,'$.text') FROM paging_items WHERE id=?1))) WHERE id=?2",params![assistant,command]).unwrap();
            }
            "item-output-owner" => {
                store.connection.execute("UPDATE paging_items SET header=json_set(header,'$.work.output',json((SELECT json_extract(header,'$.text') FROM paging_items WHERE id=?1))) WHERE id=?2",params![assistant,command]).unwrap();
            }
            _ => unreachable!(),
        }
        let mut summaries = store.summaries().unwrap();
        let original_summaries = summaries.clone();
        let original_bytes = std::fs::read(&path).unwrap();
        match super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0) {
            Err(_) => {
                assert_eq!(
                    std::fs::read(&path).unwrap(),
                    original_bytes,
                    "{case}: failed recovery must roll back"
                );
                assert_eq!(
                    summaries, original_summaries,
                    "{case}: failed recovery must not mutate summaries"
                );
            }
            Ok(_) => accepted.push(case),
        }
    }
    assert!(
        accepted.is_empty(),
        "recovery accepted corrupted headers: {accepted:?}"
    );
}

#[test]
fn recovery_rejects_active_turn_older_than_the_latest_terminal_turn() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
    db.execute_batch(include_str!(
        "../../../tests/fixtures/paged-history/submitted-v6.sql"
    ))
    .unwrap();
    drop(db);
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let mut summary = store.summaries().unwrap().remove(0);
    let mut latest = turn(&summary.id, 1);
    latest.id = "newer-terminal".into();
    let mut user = item(
        &summary.id,
        &latest.id,
        3,
        ItemKind::UserMessage,
        "later".into(),
    );
    user.id = "newer-user".into();
    summary.latest_turn_status = TurnStatus::Completed;
    summary.latest_model_selection = latest.model_selection.clone();
    store
        .commit(
            500,
            &[
                EntityUpdate::TurnChanged {
                    session_id: summary.id.clone(),
                    turn: latest,
                },
                EntityUpdate::ItemChanged {
                    session_id: summary.id.clone(),
                    item: user,
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
        )
        .unwrap();
    let mut summaries = store.summaries().unwrap();
    let original = summaries.clone();
    let before = std::fs::read(&path).unwrap();
    assert!(
        super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0).is_err(),
        "an older active Turn violates the single-current-Turn invariant"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(summaries, original);
    assert_eq!(summaries[0].latest_turn_status, TurnStatus::Completed);
}

#[test]
fn r5_j06_r4_pending_request_projection_mismatch_rolls_back_recovery() {
    let mut accepted = Vec::new();
    for case in [
        "valid-large-unicode",
        "title",
        "subject",
        "selected-option-label",
        "question-header",
        "question-prompt",
        "free-text-after-first-chunk",
        "question-selected-label",
        "skipped-answer",
        "projected-text-after-first-chunk",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let (session, _, _) = populated(&mut store);
        let mut active = turn(&session, 4);
        active.status = TurnStatus::Working;
        active.settled_at_ms = None;
        let mut summary = store.summaries().unwrap().remove(0);
        summary.latest_turn_status = TurnStatus::Working;
        summary.pending_requests = 1;
        summary.pending_questions = 1;
        let mut request = review_question(
            "r4-pending",
            RequestStatus::Pending,
            Some(vec![QuestionAnswer {
                question_id: "q0".into(),
                option_ids: vec!["a".into()],
                text: format!("{}🦀{}", "x".repeat(65_535), "y".repeat(4_500)),
            }]),
        );
        request.subject = "Subject".into();
        request.selected_option = Some("approve".into());
        request.options.push(ApprovalOption {
            id: "approve".into(),
            label: "Approved".into(),
            detail: String::new(),
            kind: None,
        });
        store
            .commit(
                2,
                &[
                    EntityUpdate::TurnChanged {
                        session_id: session.clone(),
                        turn: active,
                    },
                    EntityUpdate::RequestChanged {
                        session_id: session,
                        request: request.clone(),
                    },
                    EntityUpdate::SessionChanged { session: summary },
                ],
                None,
            )
            .unwrap();
        if case == "projected-text-after-first-chunk" {
            store.connection.execute("UPDATE paging_text_parts SET content=substr(content,1,length(content)-1)||'z' WHERE text_id=(SELECT id FROM paging_texts WHERE owner_id=(SELECT id FROM paging_questions WHERE request_id='r4-pending' AND position=0) AND field='freeText') AND position=1", []).unwrap();
        } else if case != "valid-large-unicode" {
            match case {
                "title" => request.title = "Tampered".into(),
                "subject" => request.subject = "Tampered".into(),
                "selected-option-label" => request.options[0].label = "Tampered".into(),
                "question-header" => {
                    request.question.as_mut().unwrap().questions[0].header = Some("Tampered".into())
                }
                "question-prompt" => {
                    request.question.as_mut().unwrap().questions[0].prompt = "Tampered".into()
                }
                "free-text-after-first-chunk" => {
                    let text =
                        &mut request.question.as_mut().unwrap().answers.as_mut().unwrap()[0].text;
                    text.replace_range(text.len() - 1.., "z");
                }
                "question-selected-label" => {
                    request.question.as_mut().unwrap().questions[0].options[0].label =
                        "Tampered".into()
                }
                "skipped-answer" => {
                    let answer =
                        &mut request.question.as_mut().unwrap().answers.as_mut().unwrap()[0];
                    answer.option_ids.clear();
                    answer.text.clear();
                }
                _ => unreachable!(),
            }
            store
                .connection
                .execute(
                    "UPDATE requests SET payload=?1 WHERE id='r4-pending'",
                    [serde_json::to_string(&request).unwrap()],
                )
                .unwrap();
        }
        let mut summaries = store.summaries().unwrap();
        let before_summaries = summaries.clone();
        let before_bytes = std::fs::read(&path).unwrap();
        match super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0) {
            Ok(_) if case == "valid-large-unicode" => {
                let raw: String = store
                    .connection
                    .query_row(
                        "SELECT payload FROM requests WHERE id='r4-pending'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let expired: ApprovalRequest = serde_json::from_str(&raw).unwrap();
                assert_eq!(expired.status, RequestStatus::Expired);
                assert!(expired.uncertain);
                assert_eq!(expired.question, request.question);
                super::history_canonical::verify_request(
                    &store.connection,
                    "session-1",
                    0,
                    &expired,
                )
                .unwrap();
                let questions = store
                    .read_questions("session-1", "r4-pending", 2, HistoryWindow::First)
                    .unwrap();
                assert_eq!(questions.entries.len(), 2);
                assert!(!questions.entries[0].skipped && questions.entries[1].skipped);
            }
            Err(_) => {
                assert_ne!(case, "valid-large-unicode", "valid Request rejected");
                assert_eq!(
                    std::fs::read(&path).unwrap(),
                    before_bytes,
                    "{case}: database changed"
                );
                assert_eq!(summaries, before_summaries, "{case}: summaries changed");
            }
            Ok(_) => accepted.push(case),
        }
    }
    assert!(
        accepted.is_empty(),
        "recovery accepted mismatched Request projections: {accepted:?}"
    );
}

// No provider is started: these tests drive normalized engine input under the real store.
pub(crate) fn live_engine_fixture() -> (tempfile::TempDir, Engine, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, _, _) = populated(&mut store);
    drop(store);
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let turn_id = "turn-live".to_string();
    start_live_turn(&engine, &session, &turn_id);
    (dir, engine, session, turn_id)
}

/// Start a new Working Turn with its prompt, as acceptance would; the Session's latest Turn.
pub(crate) fn start_live_turn(engine: &Engine, session: &str, turn_id: &str) {
    let session = session.to_string();
    let turn_id = turn_id.to_string();
    {
        let mut state = engine.0.state.lock().unwrap();
        let current = &state.sessions[&session];
        let mut next = turn(&session, u32::try_from(current.next_turn).unwrap());
        next.id = turn_id.clone();
        next.status = TurnStatus::Working;
        next.settled_at_ms = None;
        let mut message = item(
            &session,
            &turn_id,
            u32::try_from(current.next_item).unwrap(),
            ItemKind::UserMessage,
            "next".into(),
        );
        // "turn-live" keeps its prompt "live-user", which other tests address.
        let name = turn_id.strip_prefix("turn-").unwrap_or(&turn_id);
        message.id = format!("{name}-user");
        let mut summary = current.summary.clone();
        summary.latest_turn_status = TurnStatus::Working;
        assert!(engine.transition(
            &mut state,
            vec![
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: next
                },
                EntityUpdate::ItemChanged {
                    session_id: session.clone(),
                    item: message
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
            true
        ));
    }
}

#[test]
fn sidebar_preview_streams_prioritizes_requests_and_reopens_saved_text() {
    let (dir, engine, session, turn_id) = live_engine_fixture();
    let summary = || engine.subscribe().snapshot.sessions.remove(0);
    assert_eq!(summary().latest_turn_preview.as_deref(), Some("next"));
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Text {
            text: "First".into(),
        },
    );
    let mut events = engine.subscribe().events;
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Text {
            text: "\n reply".into(),
        },
    );
    assert!(std::iter::from_fn(|| events.try_recv().ok()).any(|event| {
        matches!(event.update, EngineUpdate::SessionPreviewChanged { preview, .. }
            if preview.as_deref() == Some("First reply"))
    }));

    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Approval {
            reference: "preview-approval".into(),
            item_reference: "preview-command".into(),
            title: "Run this command?".into(),
            subject: "pnpm test".into(),
            is_command: true,
            reason: String::new(),
            scope: String::new(),
            details: String::new(),
            options: vec![],
        },
    );
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(
        control.summary.latest_turn_preview.as_deref(),
        Some("Wants to run pnpm test")
    );
    let db = Connection::open(dir.path().join("history.sqlite3")).unwrap();
    let saved_preview = || {
        db.query_row(
            "SELECT json_extract(payload,'$.latestTurnPreview') FROM sessions WHERE id=?1",
            [&session],
            |row| row.get::<_, String>(0),
        )
        .unwrap()
    };
    assert_eq!(saved_preview(), "next", "partial replies remain live only");
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::RequestExpired {
            reference: "preview-approval".into(),
        },
    );
    assert_eq!(
        summary().latest_turn_preview.as_deref(),
        Some("First reply")
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted {
            text: "Final reply".into(),
        },
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    assert_eq!(
        summary().latest_turn_preview.as_deref(),
        Some("Final reply")
    );
    assert_eq!(saved_preview(), "Final reply");
    drop(engine);

    db.execute(
        "UPDATE sessions SET payload=json_remove(payload,'$.latestTurnPreview') WHERE id=?1",
        [&session],
    )
    .unwrap();
    db.execute("UPDATE paging_text_parts SET content='broken' WHERE text_id=(SELECT id FROM paging_texts WHERE owner_id=(SELECT final_item_id FROM paging_turns WHERE id=?1) AND field='text')", [&turn_id]).unwrap();
    drop(db);
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    assert_eq!(
        engine.subscribe().snapshot.sessions[0]
            .latest_turn_preview
            .as_deref(),
        Some("Final reply")
    );
}

#[test]
fn resolved_model_survives_restart_and_legacy_headers_remain_readable() {
    let (dir, engine, session, turn_id) = live_engine_fixture();
    let mut events = engine.subscribe().events;
    for model in ["  ".to_string(), "x".repeat(257)] {
        engine.ingest(&session, &turn_id, ProviderEvent::ModelResolved { model });
    }
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .unwrap()
            .resolved_model
            .is_none()
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ModelResolved {
            model: "claude-model-2026".into(),
        },
    );
    assert!(std::iter::from_fn(|| events.try_recv().ok()).any(|event| matches!(
        event.update, EngineUpdate::TurnChanged { turn, .. } if turn.resolved_model.as_deref() == Some("claude-model-2026")
    )));
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ModelResolved {
            model: "different-model".into(),
        },
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: bytebite_code_provider::protocol::Outcome::Completed,
        },
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ModelResolved {
            model: "late-model".into(),
        },
    );
    {
        let state = engine.0.state.lock().unwrap();
        state.store.as_ref().unwrap().connection.execute(
            "UPDATE paging_turns SET header=json_remove(header, '$.resolvedModel') WHERE id='turn-0'", []
        ).unwrap();
    }
    drop(engine);
    let reopened = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let page = reopened
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    let saved = page.entries.iter().find(|turn| turn.id == turn_id).unwrap();
    assert_eq!(saved.model_id.preview, "model");
    assert_eq!(saved.resolved_model.as_deref(), Some("claude-model-2026"));
    let legacy_page = reopened
        .read_session_history(&session, HistoryWindow::First)
        .unwrap();
    let legacy = legacy_page
        .entries
        .iter()
        .find(|turn| turn.id == "turn-0")
        .unwrap();
    assert_eq!(legacy.resolved_model, None);
    let state = reopened.0.state.lock().unwrap();
    let action = history_canonical::action_turn(
        &state.store.as_ref().unwrap().connection,
        &state.sessions[&session].summary,
    )
    .unwrap();
    assert_eq!(action.model_selection.model, "model");
    assert_eq!(action.resolved_model.as_deref(), Some("claude-model-2026"));
}

#[test]
fn b2_corrupt_turn_projection_rolls_back_stop_receipt_and_effect() {
    for corrupt in [true, false] {
        let (_dir, engine, session, turn_id) = live_engine_fixture();
        let (controls, mut received) = mpsc::unbounded_channel();
        let (shutdown, mut close) = tokio::sync::oneshot::channel();
        {
            let mut state = engine.0.state.lock().unwrap();
            state.insert_runtime(
                session.clone(),
                Runtime {
                    attachment: None,
                    generation: RuntimeGeneration::next(),
                    shutdown: Some(shutdown),
                    task: None,
                    check_generation: 0,
                    provider_instance: "default".into(),
                    turn: Some(RuntimeTurn {
                        controls,
                        id: turn_id.clone(),
                        started: true,
                        offered_results: Default::default(),
                        deferred_child_messages: Default::default(),
                        native_boundary: None,
                        final_usage: None,
                        confirmed_work: false,
                    }),
                },
            );
            if corrupt {
                // The Turn overview references this Item. Corruption is deliberately
                // cold until Stop has written the candidate Turn and needs its event.
                state.store.as_ref().unwrap().connection.execute(
                    "UPDATE paging_items SET header=json_set(header,'$.text.preview','forged') WHERE id='live-user'",
                    [],
                ).unwrap();
            }
        }
        let mut events = engine.subscribe().events;
        let command = Command::Interrupt {
            command_id: "projection-stop".into(),
            session_id: session.clone(),
            turn_id: turn_id.clone(),
        };
        let receipt = engine.dispatch(command.clone());
        let state = engine.0.state.lock().unwrap();
        let store = state.store.as_ref().unwrap();
        let stored_receipt = store.receipt("projection-stop").unwrap();
        let status: String = store
            .connection
            .query_row(
                "SELECT status FROM paging_turns WHERE id=?1",
                [&turn_id],
                |row| row.get(0),
            )
            .unwrap();
        if corrupt {
            assert!(!receipt.accepted);
            assert!(
                stored_receipt.is_none(),
                "a rejected command was durably accepted"
            );
            assert_eq!(status, "\"working\"");
            assert_eq!(
                state.sessions[&session].summary.latest_turn_status,
                TurnStatus::Working
            );
            assert!(
                matches!(events.try_recv().unwrap().update, EngineUpdate::StorageChanged { storage } if storage.error.as_deref().is_some_and(|error| error.contains("History read failed")))
            );
            assert!(events.try_recv().is_err());
            assert_eq!(close.try_recv(), Ok(()));
            assert!(received.try_recv().is_err());
        } else {
            assert!(receipt.accepted);
            assert_eq!(stored_receipt, Some(receipt.clone()));
            assert_eq!(status, "\"stopping\"");
            assert!(
                matches!(events.try_recv().unwrap().update, EngineUpdate::TurnChanged { turn, .. } if turn.status == TurnStatus::Stopping)
            );
            assert!(matches!(
                events.try_recv().unwrap().update,
                EngineUpdate::SessionChanged { .. }
            ));
            assert!(events.try_recv().is_err());
            assert!(matches!(
                received.try_recv().unwrap(),
                ProviderControl::Interrupt
            ));
            assert!(received.try_recv().is_err());
        }
        drop(state);
        if !corrupt {
            assert_eq!(engine.dispatch(command), receipt);
            assert!(received.try_recv().is_err());
        }
    }
}

#[test]
fn b2_corrupt_later_request_projection_publishes_no_partial_stop() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let questions = review_question("template", RequestStatus::Pending, None)
        .question
        .unwrap()
        .questions;
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Question {
            reference: "stop-question".into(),
            title: "Question".into(),
            questions,
        },
    );
    let (controls, mut received) = mpsc::unbounded_channel();
    let (shutdown, mut close) = tokio::sync::oneshot::channel();
    {
        let mut state = engine.0.state.lock().unwrap();
        assert_eq!(state.sessions[&session].detail.requests.len(), 1);
        state.insert_runtime(
            session.clone(),
            Runtime {
                attachment: None,
                generation: RuntimeGeneration::next(),
                shutdown: Some(shutdown),
                task: None,
                check_generation: 0,
                provider_instance: "default".into(),
                turn: Some(RuntimeTurn {
                    controls,
                    id: turn_id.clone(),
                    started: true,
                    offered_results: Default::default(),
                    deferred_child_messages: Default::default(),
                    native_boundary: None,
                    final_usage: None,
                    confirmed_work: false,
                }),
            },
        );
        // Stop projects its Turn first and the cancelled Request second.
        // Corrupt only the candidate Request header during that write.
        state.store.as_ref().unwrap().connection.execute_batch(
            "CREATE TRIGGER corrupt_cancelled_request AFTER UPDATE OF header ON paging_requests \
             BEGIN UPDATE paging_requests SET header=json_set(NEW.header,'$.title.preview','forged') WHERE id=NEW.id; END;",
        ).unwrap();
    }
    let mut events = engine.subscribe().events;
    let receipt = engine.dispatch(Command::Interrupt {
        command_id: "late-projection-stop".into(),
        session_id: session.clone(),
        turn_id: turn_id.clone(),
    });
    assert!(!receipt.accepted);
    let state = engine.0.state.lock().unwrap();
    let store = state.store.as_ref().unwrap();
    assert!(store.receipt("late-projection-stop").unwrap().is_none());
    let status: String = store
        .connection
        .query_row(
            "SELECT status FROM paging_turns WHERE id=?1",
            [&turn_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "\"working\"");
    let request_status: String = store
        .connection
        .query_row(
            "SELECT status FROM paging_requests WHERE provider_reference='stop-question'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(request_status, "\"pending\"");
    assert_eq!(
        state.sessions[&session].summary.latest_turn_status,
        TurnStatus::Working
    );
    assert_eq!(state.sessions[&session].detail.requests.len(), 1);
    assert!(
        matches!(events.try_recv().unwrap().update, EngineUpdate::StorageChanged { storage } if storage.error.as_deref().is_some_and(|error| error.contains("History read failed")))
    );
    assert!(events.try_recv().is_err());
    assert_eq!(close.try_recv(), Ok(()));
    assert!(received.try_recv().is_err());
}

#[test]
fn b2_measure_retained_partials_across_failed_turns_and_restart() {
    const ATTEMPTS: usize = 8;
    const PARTIAL_BYTES: usize = 32 * 1024;
    let (dir, engine, session, mut turn_id) = live_engine_fixture();
    let first_turn = turn_id.clone();
    let retained = |engine: &Engine| {
        let state = engine.0.state.lock().unwrap();
        let items = &state.sessions[&session].detail.items;
        (
            items.len(),
            items.iter().map(|item| item.text.len()).sum::<usize>(),
        )
    };
    let mut terminal_samples = Vec::new();
    for attempt in 0..ATTEMPTS {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Text {
                text: "p".repeat(PARTIAL_BYTES),
            },
        );
        let outcome = if attempt % 2 == 0 {
            bytebite_code_provider::protocol::Outcome::Failed {
                message: "measured failure".into(),
                detail: None,
                limit: None,
            }
        } else {
            bytebite_code_provider::protocol::Outcome::Interrupted
        };
        engine.ingest(&session, &turn_id, ProviderEvent::Terminal { outcome });
        terminal_samples.push(retained(&engine));

        let mut state = engine.0.state.lock().unwrap();
        let current = &state.sessions[&session];
        let mut next = turn(&session, u32::try_from(current.next_turn).unwrap());
        next.id = format!("measure-turn-{attempt}");
        next.status = TurnStatus::Working;
        next.settled_at_ms = None;
        turn_id = next.id.clone();
        let mut message = item(
            &session,
            &turn_id,
            u32::try_from(current.next_item).unwrap(),
            ItemKind::UserMessage,
            "next".into(),
        );
        message.id = format!("measure-user-{attempt}");
        let mut summary = current.summary.clone();
        summary.latest_turn_status = TurnStatus::Working;
        assert!(engine.transition(
            &mut state,
            vec![
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: next
                },
                EntityUpdate::ItemChanged {
                    session_id: session.clone(),
                    item: message
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
            true,
        ));
        drop(state);
        assert_eq!(retained(&engine), *terminal_samples.last().unwrap());
    }
    // A stopped or failed Turn saves its shown reply (GEN-285), so its partial
    // leaves memory at settlement instead of accumulating across Turns.
    assert_eq!(terminal_samples.last().copied(), Some((0, 0)));
    let page = engine
        .read_turn_items(
            &session,
            &first_turn,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap();
    let first = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .unwrap();
    assert_eq!(
        engine
            .read_history_text(
                &session,
                first.text.text_ref.clone(),
                HistoryTextWindow::Head
            )
            .unwrap()
            .text
            .len(),
        PARTIAL_BYTES
    );
    let after_next = retained(&engine);
    drop(engine);

    let reopened = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let after_restart = retained(&reopened);
    assert_eq!(after_restart, (0, 0));
    let page = reopened
        .read_turn_items(
            &session,
            &first_turn,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap();
    let first = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .unwrap();
    assert!(first.completed);
    assert_eq!(first.text.byte_length, PARTIAL_BYTES.to_string());
    println!(
        "retained_partials {}",
        serde_json::json!({
            "terminalSamples": terminal_samples,
            "afterNextTurn": after_next,
            "afterRestart": after_restart,
            "bytesPerPartial": PARTIAL_BYTES,
            "rss": "unmeasured",
        })
    );
}

#[test]
fn b2_live_output_overlay_splits_fragments_and_preserves_fences() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::OutputDelta {
            reference: "live-command".into(),
            text: "A🙂B".into(),
            trim_start_bytes: 0,
        },
    );
    let before_page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let before = before_page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::CommandExecution)
        .unwrap();
    let item_id = before.id.clone();
    let old_ref = before.work.as_ref().unwrap().output.text_ref.clone();
    let mut events = engine.subscribe().events;
    let before_writes = engine
        .0
        .state
        .lock()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .total_changes();
    let fragment = format!("{}🦀{}", "x".repeat(65_535), "y".repeat(70_000));
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::OutputDelta {
            reference: "live-command".into(),
            text: fragment.clone(),
            trim_start_bytes: 5,
        },
    );
    let after_writes = engine
        .0
        .state
        .lock()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .total_changes();
    assert_eq!(
        after_writes, before_writes,
        "fragments must not write SQLite"
    );
    let mut fragments = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::ContentAppended {
            previous_revision,
            value,
            fragment,
            trim_start_bytes,
            output_dropped_bytes,
            ..
        } = event.update
        {
            fragments.push((
                event.sequence,
                previous_revision,
                value,
                fragment,
                trim_start_bytes,
                output_dropped_bytes,
            ));
        } else {
            panic!("unexpected non-fragment event for an existing live Item");
        }
    }
    assert_eq!(fragments.len(), 3);
    assert_eq!(
        fragments
            .iter()
            .map(|part| part.3.as_str())
            .collect::<String>(),
        fragment
    );
    assert!(fragments.iter().all(|part| part.3.len() <= 64 * 1024));
    assert_eq!(
        fragments.iter().map(|part| part.4).collect::<Vec<_>>(),
        vec![0, 0, 5]
    );
    assert_eq!(fragments.last().unwrap().5, Some(5));
    assert_eq!(fragments[0].1, old_ref.revision);
    for pair in fragments.windows(2) {
        assert_eq!(pair[0].2.text_ref.revision, pair[1].1);
    }
    let page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let output = page
        .entries
        .iter()
        .find(|item| item.id == item_id)
        .unwrap()
        .work
        .as_ref()
        .unwrap();
    assert_eq!(page.sequence, fragments.last().unwrap().0);
    assert_eq!(output.output, fragments.last().unwrap().2);
    assert_eq!(output.output_dropped_bytes, 5);
    assert_eq!(
        engine
            .read_history_text(&session, old_ref, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
    let mut chunk = engine
        .read_history_text(
            &session,
            output.output.text_ref.clone(),
            HistoryTextWindow::Head,
        )
        .unwrap();
    let mut reconstructed = chunk.text.clone();
    while chunk.has_later {
        chunk = engine
            .read_history_text(
                &session,
                output.output.text_ref.clone(),
                HistoryTextWindow::After {
                    cursor: chunk.after_cursor.unwrap(),
                },
            )
            .unwrap();
        reconstructed.push_str(&chunk.text);
    }
    let expected = format!("B{fragment}");
    assert_eq!(reconstructed, expected);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: true,
            reference: "live-command".into(),
            item_kind: ItemKind::CommandExecution,
            text: String::new(),
            work: Some(WorkItem {
                title: "Command".into(),
                status: WorkStatus::Succeeded,
                output: expected.clone(),
                output_dropped_bytes: 5,
                action: None,
                changes: vec![],
            }),
        },
    );
    assert!(
        !engine.0.state.lock().unwrap().sessions[&session]
            .items
            .contains_key(&item_id),
        "completed work must leave live memory"
    );
    let settled = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let work = settled
        .entries
        .iter()
        .find(|item| item.id == item_id)
        .unwrap()
        .work
        .as_ref()
        .unwrap();
    assert_eq!(work.output.byte_length, expected.len().to_string());
    assert_eq!(
        engine
            .read_history_text(
                &session,
                output.output.text_ref.clone(),
                HistoryTextWindow::Head
            )
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
}

#[test]
fn b2_cold_positions_continue_after_restart_without_hydrating_items() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = std::fs::canonicalize(dir.path()).unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, _, _) = populated(&mut store);
    let mut summary = store.summaries().unwrap().remove(0);
    summary.workspace = workspace.to_string_lossy().into();
    store
        .commit(
            2,
            &[EntityUpdate::SessionChanged { session: summary }],
            None,
        )
        .unwrap();
    drop(store);
    let provider = Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
        PathBuf::from("/missing-unused"),
    ));
    for expected in [(5, 126), (6, 127)] {
        let engine = Engine::open(workspace.clone(), provider.clone(), dir.path().into());
        let mut state = engine.0.state.lock().unwrap();
        let session_state = &state.sessions[&session];
        assert!(
            session_state.detail.turns.is_empty()
                && session_state.detail.items.is_empty()
                && session_state.detail.requests.is_empty()
        );
        assert_eq!(
            (session_state.next_turn, session_state.next_item),
            (u64::from(expected.0), u64::from(expected.1))
        );
        let latest = history_canonical::action_turn(
            &state.store.as_ref().unwrap().connection,
            &session_state.summary,
        )
        .unwrap();
        state.sessions.get_mut(&session).unwrap().turn(latest);
        let changes = match engine.send_follow_up(
            &state,
            session.clone(),
            "next".into(),
            None,
            Vec::new(),
            continuation::FollowUp::UserMessage,
        ) {
            Ok(decision) => decision.changes,
            Err(refused) => panic!("{}", refused.error()),
        };
        let found_turn = changes
            .iter()
            .find_map(|change| match change {
                EntityUpdate::TurnChanged { turn, .. } => Some(turn.position),
                _ => None,
            })
            .unwrap();
        let found_item = changes
            .iter()
            .find_map(|change| match change {
                EntityUpdate::ItemChanged { item, .. } => Some(item.position),
                _ => None,
            })
            .unwrap();
        assert_eq!((found_turn, found_item), expected);
        assert!(engine.transition(&mut state, changes, None, true));
        assert!(
            state.sessions[&session].detail.items.is_empty(),
            "completed Items are not retained"
        );
        drop(state);
        drop(engine);
    }
}

#[test]
fn b2_control_keeps_live_questions_and_cleanup_separate_from_history_pages() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let old_page = engine
        .read_session_history(&session, HistoryWindow::First)
        .unwrap();
    assert_ne!(old_page.entries.last().unwrap().id, turn_id);
    let questions = review_question("template", RequestStatus::Pending, None)
        .question
        .unwrap()
        .questions;
    let mut events = engine.subscribe().events;
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Question {
            reference: "question-ref".into(),
            title: "Question".into(),
            questions,
        },
    );
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(control.latest_turn.as_ref().unwrap().id, turn_id);
    assert_eq!(control.pending_requests.len(), 1);
    let request_id = control.pending_requests[0].id.clone();
    assert!(
        engine
            .read_request_questions(&session, &request_id, HistoryWindow::First)
            .unwrap()
            .entries
            .is_empty()
    );
    let mut request = control.pending_requests[0].clone();
    request.question.as_mut().unwrap().answers = Some(vec![QuestionAnswer {
        question_id: "q0".into(),
        option_ids: vec!["a".into()],
        text: "answer".into(),
    }]);
    request.response_submitted = true;
    {
        let mut state = engine.0.state.lock().unwrap();
        assert!(engine.transition(
            &mut state,
            vec![EntityUpdate::RequestChanged {
                session_id: session.clone(),
                request
            }],
            None,
            true
        ));
    }
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::RequestResolved {
            reference: "question-ref".into(),
        },
    );
    let latest = engine.read_session_control(&session).unwrap();
    assert!(latest.pending_requests.is_empty());
    assert_eq!(latest.latest_turn.as_ref().unwrap().request_count, 1);
    let history = engine
        .read_turn_requests(&session, &turn_id, HistoryWindow::First)
        .unwrap();
    assert!(history.entries[0].has_answers && history.entries[0].status == RequestStatus::Resolved);
    let answers = engine
        .read_request_questions(&session, &request_id, HistoryWindow::First)
        .unwrap();
    assert_eq!(answers.entries.len(), 2);
    assert!(!answers.entries[0].skipped && answers.entries[1].skipped);
    let mut removed = false;
    while let Ok(event) = events.try_recv() {
        removed |= matches!(
            event.update,
            EngineUpdate::RequestChanged { request: None, .. }
        );
    }
    assert!(removed);
    {
        let mut state = engine.0.state.lock().unwrap();
        state.insert_runtime(
            session.clone(),
            Runtime {
                attachment: None,
                generation: RuntimeGeneration::next(),
                shutdown: None,
                task: None,
                check_generation: 0,
                provider_instance: "default".into(),
                turn: None,
            },
        );
    }
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    );
    {
        let mut state = engine.0.state.lock().unwrap();
        state.take_runtime(&session);
    }
    assert!(
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    );
    assert_ne!(
        old_page.entries.last().unwrap().id,
        latest.latest_turn.unwrap().id
    );
}

#[test]
fn b2_live_file_diffs_are_revision_fenced_without_durable_fragments() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let make_work = |diff: String| WorkItem {
        title: "Edit".into(),
        status: WorkStatus::Running,
        output: String::new(),
        output_dropped_bytes: 0,
        action: None,
        changes: vec![FileChange {
            path: "src/main.rs".into(),
            change: "edit".into(),
            diff,
        }],
    };
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: false,
            reference: "file-ref".into(),
            item_kind: ItemKind::FileChange,
            text: String::new(),
            work: Some(make_work("old 🦀 diff".into())),
        },
    );
    let items = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let item = items
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::FileChange)
        .unwrap();
    let first = engine
        .read_item_changes(&session, &item.id, HistoryWindow::First)
        .unwrap();
    let old = first.entries[0].diff.text_ref.clone();
    assert_eq!(
        engine
            .read_history_text(&session, old.clone(), HistoryTextWindow::Head)
            .unwrap()
            .text,
        "old 🦀 diff"
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: false,
            reference: "file-ref".into(),
            item_kind: ItemKind::FileChange,
            text: String::new(),
            work: Some(make_work("new 🐙 diff".into())),
        },
    );
    assert_eq!(
        engine
            .read_history_text(&session, old, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
    let second = engine
        .read_item_changes(&session, &item.id, HistoryWindow::First)
        .unwrap();
    assert_eq!(
        engine
            .read_history_text(
                &session,
                second.entries[0].diff.text_ref.clone(),
                HistoryTextWindow::Head
            )
            .unwrap()
            .text,
        "new 🐙 diff"
    );
    let state = engine.0.state.lock().unwrap();
    let stored: i64 = state
        .store
        .as_ref()
        .unwrap()
        .connection
        .query_row(
            "SELECT byte_length FROM paging_texts WHERE id=?1",
            [&second.entries[0].diff.text_ref.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, 0, "unfinished diffs must not be durable");
}

/// GEN-97: a live diff replacement keeps the saved paths, kinds and count, so
/// the stored file list alone cannot fence it. Retained pages and their cursors
/// must still be refused, while a metadata-only update keeps them usable.
#[test]
fn live_diff_only_replacement_fences_the_file_list_revision() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let make_work = |status: WorkStatus, second: &str| WorkItem {
        title: "Edit".into(),
        status,
        output: String::new(),
        output_dropped_bytes: 0,
        action: None,
        changes: vec![
            FileChange {
                path: "src/a.rs".into(),
                change: "edit".into(),
                diff: "a diff".into(),
            },
            FileChange {
                path: "src/b.rs".into(),
                change: "edit".into(),
                diff: second.into(),
            },
        ],
    };
    let update = |work: WorkItem| {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::ItemUpdated {
                completed: false,
                reference: "file-ref".into(),
                item_kind: ItemKind::FileChange,
                text: String::new(),
                work: Some(work),
            },
        )
    };
    update(make_work(WorkStatus::Running, "old b diff"));
    let item_id = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap()
        .entries
        .into_iter()
        .find(|item| item.kind == ItemKind::FileChange)
        .unwrap()
        .id;
    let first = engine
        .read_item_changes(&session, &item_id, HistoryWindow::First)
        .unwrap();
    let cursor = first.after_cursor.clone().unwrap();

    // Only the second diff changes; paths, kinds and the count stay the same.
    update(make_work(WorkStatus::Running, "new b diff"));
    let replaced = engine
        .read_item_changes(&session, &item_id, HistoryWindow::First)
        .unwrap();
    let parts = |page: &HistoryPage<HistoryFileChange>| {
        page.entries
            .iter()
            .map(|file| (file.id.clone(), file.path.text_ref.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        parts(&replaced),
        parts(&first),
        "the stored file list is unchanged"
    );
    assert_ne!(
        replaced.collection_revision, first.collection_revision,
        "a live diff-only replacement must change the file-list revision"
    );
    assert_eq!(
        engine
            .read_item_changes(&session, &item_id, HistoryWindow::Before { cursor })
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent,
        "a cursor of the superseded file list must be refused"
    );
    assert_eq!(
        engine
            .read_history_text(
                &session,
                replaced.entries[1].diff.text_ref.clone(),
                HistoryTextWindow::Head
            )
            .unwrap()
            .text,
        "new b diff"
    );

    // A status-only live update leaves every diff, and so the list, as it was.
    let cursor = replaced.after_cursor.clone().unwrap();
    update(make_work(WorkStatus::Succeeded, "new b diff"));
    let unchanged = engine
        .read_item_changes(&session, &item_id, HistoryWindow::First)
        .unwrap();
    assert_eq!(unchanged.collection_revision, replaced.collection_revision);
    assert_eq!(
        unchanged.entries[1].diff.text_ref,
        replaced.entries[1].diff.text_ref
    );
    assert!(
        engine
            .read_item_changes(&session, &item_id, HistoryWindow::Before { cursor })
            .is_ok()
    );
}

#[test]
fn b2_live_page_budget_counts_escaped_overlay_previews() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    for position in 0..100 {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::ItemUpdated {
                completed: false,
                reference: format!("large-preview-{position}"),
                item_kind: ItemKind::Tool,
                text: "\u{1}".repeat(512),
                work: None,
            },
        );
    }
    let mut page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap();
    let mut ids = Vec::new();
    loop {
        assert!(serde_json::to_vec(&page).unwrap().len() <= 256 * 1024);
        ids.extend(page.entries.iter().map(|item| item.id.clone()));
        if !page.has_newer {
            break;
        }
        page = engine
            .read_turn_items(
                &session,
                &turn_id,
                HistoryItemCollection::All,
                HistoryWindow::After {
                    cursor: page.after_cursor.unwrap(),
                },
            )
            .unwrap();
    }
    assert_eq!(ids.len(), 101);
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len());
}

#[test]
fn transient_history_read_lock_retries_without_poisoning_storage() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, answer, _) = populated(&mut store);
    drop(store);
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let page = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    let text_ref = page
        .entries
        .last()
        .unwrap()
        .final_assistant_message
        .as_ref()
        .unwrap()
        .text
        .text_ref
        .clone();
    // Force real read contention on this disposable store. In WAL even an
    // exclusive writer leaves the prior snapshot readable.
    engine
        .0
        .state
        .lock()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .pragma_update(None, "journal_mode", "DELETE")
        .unwrap();
    let db = Connection::open(dir.path().join("history.sqlite3")).unwrap();
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    for _ in 0..2 {
        let errors = [
            engine
                .read_session_history(&session, HistoryWindow::Latest)
                .unwrap_err(),
            engine
                .read_history_text(&session, text_ref.clone(), HistoryTextWindow::Head)
                .unwrap_err(),
            engine.read_session_control(&session).unwrap_err(),
        ];
        for error in errors {
            assert_eq!(error.code, HistoryReadErrorCode::ReadUnavailable);
            assert_eq!(error.session_id, session);
        }
        assert!(engine.subscribe().snapshot.storage.unwrap().error.is_none());
    }
    db.execute_batch("ROLLBACK").unwrap();
    let recovered = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(recovered, page);
    let chunk = engine
        .read_history_text(&session, text_ref, HistoryTextWindow::Head)
        .unwrap();
    assert!(answer.text.starts_with(&chunk.text));
    assert!(engine.read_session_control(&session).is_ok());
    assert!(engine.subscribe().snapshot.storage.unwrap().error.is_none());
}

#[test]
fn b2_cold_corruption_fails_on_text_access_without_breaking_startup_or_pages() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, answer, _) = populated(&mut store);
    store.connection.execute("UPDATE paging_text_parts SET content='broken' WHERE text_id=(SELECT id FROM paging_texts WHERE owner_id=?1 AND field='text') AND position=0",[&answer.id]).unwrap();
    drop(store);
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let snapshot = engine.subscribe().snapshot;
    assert!(snapshot.storage.unwrap().error.is_none());
    assert_eq!(snapshot.sessions.len(), 1);
    assert_eq!(snapshot.sessions[0].id, session);
    let page = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    let final_item = page
        .entries
        .last()
        .unwrap()
        .final_assistant_message
        .as_ref()
        .unwrap();
    assert_eq!(final_item.id, answer.id);
    let error = engine
        .read_history_text(
            &session,
            final_item.text.text_ref.clone(),
            HistoryTextWindow::Head,
        )
        .unwrap_err();
    assert_eq!(error.code, HistoryReadErrorCode::StorageUnavailable);
    assert!(engine.subscribe().snapshot.storage.unwrap().error.is_some());
}

#[test]
fn b2_terminal_overview_uses_last_completed_assistant_not_last_item() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    for (reference, completed, text) in [
        ("first", true, "first reply"),
        ("last", true, "last reply"),
        ("unfinished", false, "pending reply"),
    ] {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::ItemUpdated {
                completed,
                reference: reference.into(),
                item_kind: ItemKind::AssistantMessage,
                text: text.into(),
                work: None,
            },
        );
    }
    let active = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert!(active.final_assistant_message.is_none());
    assert!(active.has_unfinished_content);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: bytebite_code_provider::protocol::Outcome::Completed,
        },
    );
    let terminal = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    let reply = terminal.final_assistant_message.unwrap();
    assert_eq!(reply.text.preview, "last reply");
    assert_eq!(terminal.item_count, 4);
    assert!(terminal.has_unfinished_content);
    let state = engine.0.state.lock().unwrap();
    assert_eq!(
        state.sessions[&session].detail.items.len(),
        1,
        "only unfinished content remains resident"
    );
}

#[test]
fn b2_exhausted_sequence_fails_closed_without_panic_or_writes() {
    let (_dir, engine, session, _) = live_engine_fixture();
    let mut state = engine.0.state.lock().unwrap();
    let original = state.sessions[&session].summary.clone();
    let mut renamed = original.clone();
    renamed.title = "must not save".into();
    let before = state.store.as_ref().unwrap().connection.total_changes();
    state.sequence = u32::MAX;
    assert!(!engine.transition(
        &mut state,
        vec![EntityUpdate::SessionChanged { session: renamed }],
        None,
        true
    ));
    assert_eq!(
        state.store.as_ref().unwrap().connection.total_changes(),
        before
    );
    assert_eq!(state.sessions[&session].summary, original);
    assert!(state.storage.as_ref().unwrap().error.is_some());
}

#[test]
fn b2_corrupt_position_counters_fail_before_startup_recovery_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, _, _) = populated(&mut store);
    let mut latest = turn(&session, 4);
    latest.status = TurnStatus::Working;
    latest.settled_at_ms = None;
    let mut summary = store.summaries().unwrap().remove(0);
    summary.latest_turn_status = TurnStatus::Working;
    store
        .commit(
            2,
            &[
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: latest,
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
        )
        .unwrap();
    store
        .connection
        .execute(
            "UPDATE paging_positions SET next_item=next_item+1 WHERE session_id=?1",
            [&session],
        )
        .unwrap();
    drop(store);
    let before = std::fs::read(&path).unwrap();
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    assert!(engine.subscribe().snapshot.storage.unwrap().error.is_some());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// The provider's own compactions inside a Turn: each Item's words, state and
/// whether it is finished, in order.
fn inline_compactions(
    engine: &Engine,
    session: &str,
    turn: &str,
) -> Vec<(String, CompactionState, bool)> {
    let detail = engine.detail(session).unwrap();
    detail
        .session
        .items
        .iter()
        .filter(|item| item.turn_id == turn)
        .filter_map(|item| Some((item.id.clone(), item.inline_compaction?, item.completed)))
        .collect()
}

#[test]
fn a_compaction_inside_a_turn_settles_its_own_row_and_nothing_else() {
    use CompactionState::{Completed, Failed, Running, Stopped};
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let report = |reference: &str, state| {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::InlineCompaction {
                reference: reference.into(),
                state,
            },
        )
    };
    let states = || {
        inline_compactions(&engine, &session, &turn_id)
            .into_iter()
            .map(|(_, state, completed)| (state, completed))
            .collect::<Vec<_>>()
    };
    report("first", Running);
    report("first", Running);
    assert_eq!(states(), [(Running, false)]);
    let turn = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert!(turn.has_unfinished_content && !turn.has_unfinished_message_content);
    assert!(turn.compaction.is_none(), "the Turn is an ordinary one");
    let id = inline_compactions(&engine, &session, &turn_id)[0].0.clone();

    report("first", Completed);
    // Late and repeated reports change nothing.
    report("first", Failed);
    report("first", Running);
    assert_eq!(states(), [(Completed, true)]);
    assert_eq!(inline_compactions(&engine, &session, &turn_id)[0].0, id);

    // A prepared one only reports its end; one never shown has none to report.
    report("prepared", Completed);
    report("unseen", Failed);
    report("unseen", Stopped);
    report("failed", Running);
    report("failed", Failed);
    report("open", Running);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: bytebite_code_provider::protocol::Outcome::Completed,
        },
    );
    assert_eq!(
        states(),
        [
            (Completed, true),
            (Completed, true),
            (Failed, true),
            (Stopped, true)
        ]
    );
    let turn = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    assert!(!turn.has_unfinished_content);
    assert_eq!(turn.notice_count, 4);
}

#[test]
fn a_restart_stops_the_compaction_a_turn_was_running() {
    let (dir, engine, session, turn_id) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::InlineCompaction {
            reference: "open".into(),
            state: CompactionState::Running,
        },
    );
    drop(engine);
    let reopened = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let compactions = inline_compactions(&reopened, &session, &turn_id);
    assert!(
        matches!(compactions[..], [(_, CompactionState::Stopped, true)]),
        "{compactions:?}"
    );
    let turn = reopened
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert!(!turn.has_unfinished_content);
}

#[test]
fn b2_unfinished_message_flag_excludes_unfinished_tools() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let mut events = engine.subscribe().events;
    let initial = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert!(!initial.has_unfinished_content && !initial.has_unfinished_message_content);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: false,
            reference: "tool".into(),
            item_kind: ItemKind::Tool,
            text: "working".into(),
            work: None,
        },
    );
    let tool = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert!(tool.has_unfinished_content && !tool.has_unfinished_message_content);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: false,
            reference: "reasoning".into(),
            item_kind: ItemKind::Reasoning,
            text: "thinking".into(),
            work: None,
        },
    );
    let reasoning = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert!(reasoning.has_unfinished_content && reasoning.has_unfinished_message_content);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: true,
            reference: "reasoning".into(),
            item_kind: ItemKind::Reasoning,
            text: "thought".into(),
            work: None,
        },
    );
    let done_reasoning = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert!(
        done_reasoning.has_unfinished_content && !done_reasoning.has_unfinished_message_content
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: false,
            reference: "assistant".into(),
            item_kind: ItemKind::AssistantMessage,
            text: "typing".into(),
            work: None,
        },
    );
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .unwrap()
            .has_unfinished_message_content
    );
    let mut flags = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::TurnChanged { turn, .. } = event.update {
            flags.push((
                turn.has_unfinished_content,
                turn.has_unfinished_message_content,
            ));
        }
    }
    assert!(flags.contains(&(true, false)) && flags.contains(&(true, true)));
    let state = engine.0.state.lock().unwrap();
    let plan:String=state.store.as_ref().unwrap().connection.query_row("EXPLAIN QUERY PLAN SELECT 1 FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind IN ('\"assistantMessage\"','\"reasoning\"') AND completed=0 LIMIT 1",params![session,turn_id],|row|row.get(3)).unwrap();
    assert!(plan.contains("paging_items_kind"), "{plan}");
}

#[test]
fn b2_replacement_preserves_completed_assistant_work_then_releases_it() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let work = WorkItem {
        title: "Large work".into(),
        status: WorkStatus::Succeeded,
        output: "🦀o".repeat(20_000),
        output_dropped_bytes: 3,
        action: None,
        changes: vec![FileChange {
            path: "a.rs".into(),
            change: "edit".into(),
            diff: "+large\n".repeat(10_000),
        }],
    };
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: true,
            reference: String::new(),
            item_kind: ItemKind::AssistantMessage,
            text: "old".into(),
            work: Some(work.clone()),
        },
    );
    let before = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let item = before
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .unwrap();
    let item_id = item.id.clone();
    let output_ref = item.work.as_ref().unwrap().output.text_ref.clone();
    assert!(
        engine.0.state.lock().unwrap().sessions[&session]
            .items
            .contains_key(&item_id)
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted {
            text: "replacement".into(),
        },
    );
    let after = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let item = after
        .entries
        .iter()
        .find(|item| item.id == item_id)
        .unwrap();
    assert_eq!(item.text.preview, "replacement");
    assert_eq!(item.work.as_ref().unwrap().output.text_ref, output_ref);
    assert_eq!(
        engine
            .detail(&session)
            .unwrap()
            .session
            .items
            .into_iter()
            .find(|item| item.id == item_id)
            .unwrap()
            .work,
        Some(work)
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: bytebite_code_provider::protocol::Outcome::Completed,
        },
    );
    assert!(
        !engine.0.state.lock().unwrap().sessions[&session]
            .items
            .contains_key(&item_id)
    );
}

#[test]
fn b2_provider_references_find_evicted_headers_and_do_not_replay_settled_requests() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: true,
            reference: "command-ref".into(),
            item_kind: ItemKind::CommandExecution,
            text: String::new(),
            work: Some(WorkItem {
                title: "Command".into(),
                status: WorkStatus::Succeeded,
                output: "x".repeat(70_000),
                output_dropped_bytes: 0,
                action: None,
                changes: vec![],
            }),
        },
    );
    let page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let command = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::CommandExecution)
        .unwrap();
    let command_id = command.id.clone();
    let output_ref = command.work.as_ref().unwrap().output.text_ref.clone();
    {
        let state = engine.0.state.lock().unwrap();
        assert!(!state.sessions[&session].items.contains_key(&command_id));
        state
            .store
            .as_ref()
            .unwrap()
            .connection
            .execute(
                "UPDATE paging_text_parts SET content='corrupt' WHERE text_id=?1 AND position=1",
                [&output_ref.id],
            )
            .unwrap();
    }
    let approval = || ProviderEvent::Approval {
        reference: "approval-ref".into(),
        item_reference: "command-ref".into(),
        title: "Approve".into(),
        subject: "command".into(),
        is_command: true,
        reason: String::new(),
        scope: String::new(),
        details: String::new(),
        options: vec![],
    };
    engine.ingest(&session, &turn_id, approval());
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(control.pending_requests.len(), 1);
    assert_eq!(
        control.pending_requests[0].item_id.as_deref(),
        Some(command_id.as_str())
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::RequestResolved {
            reference: "approval-ref".into(),
        },
    );
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .pending_requests
            .is_empty()
    );
    engine.ingest(&session, &turn_id, approval());
    let history = engine
        .read_turn_requests(&session, &turn_id, HistoryWindow::First)
        .unwrap();
    assert_eq!(
        history.entries.len(),
        1,
        "settled reference must not create another Request"
    );
    assert_eq!(history.entries[0].status, RequestStatus::Expired);
    assert_eq!(
        engine
            .read_history_text(&session, output_ref, HistoryTextWindow::Tail)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StorageUnavailable
    );
}

#[test]
fn b2_real_store_cold_start_bounded_reads_and_live_lock_measurement() {
    use std::{sync::Barrier, time::Instant};
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, _, _) = populated(&mut store);
    let template = store.summaries().unwrap().remove(0);
    let mut changes = Vec::new();
    for index in 0..2_000_u32 {
        let mut value = item(
            &session,
            "turn-4",
            126 + index,
            ItemKind::Tool,
            format!("historic {index}"),
        );
        value.id = format!("historic-{index}");
        changes.push(EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: value,
        });
    }
    for index in 0..40_u32 {
        let id = format!("small-{index}");
        let mut summary = template.clone();
        summary.id = id.clone();
        summary.title = id.clone();
        let mut current = turn(&id, 0);
        current.id = format!("{id}-turn");
        let mut user = item(&id, &current.id, 0, ItemKind::UserMessage, "small".into());
        user.id = format!("{id}-user");
        changes.extend([
            EntityUpdate::SessionChanged { session: summary },
            EntityUpdate::TurnChanged {
                session_id: id.clone(),
                turn: current,
            },
            EntityUpdate::ItemChanged {
                session_id: id,
                item: user,
            },
        ]);
    }
    changes.push(EntityUpdate::RequestChanged {
        session_id: session.clone(),
        request: ApprovalRequest {
            id: "measurement-receipt".into(),
            turn_id: "turn-4".into(),
            provider_reference: "measurement-receipt-provider".into(),
            item_id: None,
            title: "Measurement approval".into(),
            subject: "Historic receipt".into(),
            is_command: false,
            reason: String::new(),
            scope: String::new(),
            details: String::new(),
            options: vec![],
            status: RequestStatus::Resolved,
            selected_option: None,
            response_submitted: true,
            uncertain: false,
            question: None,
            child_item_id: None,
            child_title: None,
        },
    });
    // The browse snapshot excludes only the oversized measurement body and is
    // copied after closing the same genuine store used for this fixture.
    let browse_export = std::env::var_os("BYTEBITE_CODE_PH9_EXPORT_BROWSE_STORE");
    let sequence = if let Some(destination) = browse_export {
        store.commit(2, &changes, None).unwrap();
        changes.clear();
        drop(store);
        let destination = PathBuf::from(destination);
        std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
        std::fs::copy(dir.path().join("history.sqlite3"), destination).unwrap();
        store = HistoryStore::open(dir.path()).unwrap();
        3
    } else {
        2
    };
    let mut huge = item(
        &session,
        "turn-4",
        2_126,
        ItemKind::AssistantMessage,
        "🙂éx".repeat(2_500_000),
    );
    huge.id = "measurement-huge".into();
    let huge_bytes = huge.text.len();
    assert!(huge_bytes > 16 * 1024 * 1024);
    changes.push(EntityUpdate::ItemChanged {
        session_id: session.clone(),
        item: huge,
    });
    store.commit(sequence, &changes, None).unwrap();
    drop(changes);
    drop(store);
    // Export only after the production store has closed and before any live work starts.
    if let Some(destination) = std::env::var_os("BYTEBITE_CODE_PH9_EXPORT_STORE") {
        let destination = PathBuf::from(destination);
        std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
        std::fs::copy(dir.path().join("history.sqlite3"), destination).unwrap();
    }
    let started = Instant::now();
    let engine = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let startup_ms = started.elapsed().as_secs_f64() * 1_000.0;
    {
        let state = engine.0.state.lock().unwrap();
        assert_eq!(state.sessions.len(), 41);
        assert!(
            state
                .sessions
                .values()
                .all(|session| session.detail.turns.is_empty()
                    && session.detail.items.is_empty()
                    && session.detail.requests.is_empty())
        );
    }
    let read_changes_before = engine
        .0
        .state
        .lock()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .total_changes();
    let start = Instant::now();
    super::history_read::take_read_work();
    let page = engine
        .read_turn_items(
            &session,
            "turn-4",
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let cold_ms = start.elapsed().as_secs_f64() * 1_000.0;
    let cold_work = super::history_read::take_read_work();
    assert_eq!(cold_work.page_rows, 100);
    assert_eq!(page.entries.len(), 100);
    let text_ref = page
        .entries
        .iter()
        .find(|entry| entry.id == "measurement-huge")
        .unwrap()
        .text
        .text_ref
        .clone();
    let mut window = HistoryTextWindow::Head;
    let mut total = 0_usize;
    let mut chunks = 0_usize;
    let mut max_text_rows = 0_usize;
    let mut max_text_bytes = 0_usize;
    let text_started = Instant::now();
    loop {
        super::history_read::take_read_work();
        let chunk = engine
            .read_history_text(&session, text_ref.clone(), window)
            .unwrap();
        let work = super::history_read::take_read_work();
        max_text_rows = max_text_rows.max(work.text_rows);
        max_text_bytes = max_text_bytes.max(work.text_bytes);
        assert!(work.text_rows <= 3 && work.text_bytes <= 3 * 65_536);
        assert_eq!(chunk.start_byte.parse::<usize>().unwrap(), total);
        assert!(chunk.text.len() <= 65_536);
        for (offset, byte) in chunk.text.bytes().enumerate() {
            assert_eq!(byte, "🙂éx".as_bytes()[(total + offset) % 7]);
        }
        total += chunk.text.len();
        chunks += 1;
        if !chunk.has_later {
            break;
        }
        window = HistoryTextWindow::After {
            cursor: chunk.after_cursor.unwrap(),
        };
    }
    let text_ms = text_started.elapsed().as_secs_f64() * 1_000.0;
    assert_eq!(total, huge_bytes);
    {
        let state = engine.0.state.lock().unwrap();
        let connection = &state.store.as_ref().unwrap().connection;
        assert_eq!(connection.total_changes(), read_changes_before);
        let plan: String = connection.query_row("EXPLAIN QUERY PLAN SELECT position,start_byte FROM paging_text_parts WHERE text_id=?1 AND start_byte<=?2 ORDER BY start_byte DESC LIMIT 1", params![text_ref.id, 65536], |row| row.get(3)).unwrap();
        assert!(plan.contains("INDEX"), "{plan}");
    }
    {
        let state = engine.0.state.lock().unwrap();
        assert!(
            state
                .sessions
                .values()
                .all(|session| session.detail.turns.is_empty()
                    && session.detail.items.is_empty()
                    && session.detail.requests.is_empty())
        );
    }
    let encoded = serde_json::to_vec(&page).unwrap().len();
    assert!(encoded <= 256 * 1024);
    let start = Instant::now();
    engine
        .read_turn_items(
            &session,
            "turn-4",
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let warm_ms = start.elapsed().as_secs_f64() * 1_000.0;
    {
        let mut state = engine.0.state.lock().unwrap();
        let current = &state.sessions[&session];
        let mut active = turn(&session, u32::try_from(current.next_turn).unwrap());
        active.id = "measurement-turn".into();
        active.status = TurnStatus::Working;
        active.settled_at_ms = None;
        let mut user = item(
            &session,
            &active.id,
            u32::try_from(current.next_item).unwrap(),
            ItemKind::UserMessage,
            "live".into(),
        );
        user.id = "measurement-user".into();
        let mut summary = current.summary.clone();
        summary.latest_turn_status = TurnStatus::Working;
        assert!(engine.transition(
            &mut state,
            vec![
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn: active
                },
                EntityUpdate::ItemChanged {
                    session_id: session.clone(),
                    item: user
                },
                EntityUpdate::SessionChanged { session: summary }
            ],
            None,
            true
        ));
    }
    engine.ingest(
        &session,
        "measurement-turn",
        ProviderEvent::OutputDelta {
            reference: "measurement-output".into(),
            text: "start".into(),
            trim_start_bytes: 0,
        },
    );
    let before = engine
        .0
        .state
        .lock()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .total_changes();
    let barrier = Arc::new(Barrier::new(2));
    let reader_engine = engine.clone();
    let reader_session = session.clone();
    let reader_barrier = barrier.clone();
    let reader = std::thread::spawn(move || {
        reader_barrier.wait();
        for _ in 0..30 {
            let page = reader_engine
                .read_turn_items(
                    &reader_session,
                    "turn-4",
                    HistoryItemCollection::All,
                    HistoryWindow::Latest,
                )
                .unwrap();
            assert_eq!(page.entries.len(), 100);
        }
    });
    barrier.wait();
    let mut max_lock_ms = 0_f64;
    let mut max_ingest_ms = 0_f64;
    for _ in 0..100 {
        let start = Instant::now();
        let guard = engine.0.state.lock().unwrap();
        max_lock_ms = max_lock_ms.max(start.elapsed().as_secs_f64() * 1_000.0);
        drop(guard);
        let start = Instant::now();
        engine.ingest(
            &session,
            "measurement-turn",
            ProviderEvent::OutputDelta {
                reference: "measurement-output".into(),
                text: "x".into(),
                trim_start_bytes: 0,
            },
        );
        max_ingest_ms = max_ingest_ms.max(start.elapsed().as_secs_f64() * 1_000.0);
    }
    reader.join().unwrap();
    let after = engine
        .0
        .state
        .lock()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .total_changes();
    assert_eq!(
        before, after,
        "read and fragment paths must not write SQLite"
    );
    // Peak memory is read with `getrusage`, which only Unix has; elsewhere the
    // report says null until that platform's process usage seam answers it.
    #[cfg(unix)]
    let max_rss = {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) }, 0);
        Some(usage.ru_maxrss)
    };
    #[cfg(not(unix))]
    let max_rss: Option<i64> = None;
    println!(
        "PH9_ENGINE {}",
        serde_json::json!({"smallSessions":40,"largeSessionItems":2127,"hugeTextBytes":huge_bytes,"textChunks":chunks,"maxTextRowsDecoded":max_text_rows,"maxTextBytesDecoded":max_text_bytes,"fullTextTraversalMs":text_ms,"coldPageRowsDecoded":cold_work.page_rows,"coldPageHeaderBytesDecoded":cold_work.header_bytes,"encodedPageBytes":encoded,"startupMs":startup_ms,"coldPageMs":cold_ms,"warmPageMs":warm_ms,"maxLockWaitMs":max_lock_ms,"maxIngestMsUnderReads":max_ingest_ms,"maxRssNativeUnits":max_rss,"os":std::env::consts::OS})
    );
}

#[test]
fn b2_summary_counts_questions_separately_and_updates_atomically() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let mut events = engine.subscribe().events;
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Approval {
            reference: "approval".into(),
            item_reference: "no-item".into(),
            title: "Approval".into(),
            subject: String::new(),
            is_command: false,
            reason: String::new(),
            scope: String::new(),
            details: String::new(),
            options: vec![],
        },
    );
    let questions = review_question("template", RequestStatus::Pending, None)
        .question
        .unwrap()
        .questions;
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Question {
            reference: "question".into(),
            title: "Question".into(),
            questions,
        },
    );
    let summary = engine
        .subscribe()
        .snapshot
        .sessions
        .into_iter()
        .find(|summary| summary.id == session)
        .unwrap();
    assert_eq!(
        (summary.pending_requests, summary.pending_questions),
        (2, 1)
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::RequestResolved {
            reference: "approval".into(),
        },
    );
    let summary = engine
        .subscribe()
        .snapshot
        .sessions
        .into_iter()
        .find(|summary| summary.id == session)
        .unwrap();
    assert_eq!(
        (summary.pending_requests, summary.pending_questions),
        (1, 1)
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::RequestResolved {
            reference: "question".into(),
        },
    );
    let summary = engine
        .subscribe()
        .snapshot
        .sessions
        .into_iter()
        .find(|summary| summary.id == session)
        .unwrap();
    assert_eq!(
        (summary.pending_requests, summary.pending_questions),
        (0, 0)
    );
    let mut published = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::SessionChanged { session } = event.update {
            published.push((session.pending_requests, session.pending_questions));
        }
    }
    assert!(
        published
            .windows(4)
            .any(|window| window == [(1, 0), (2, 1), (1, 1), (0, 0)])
    );
    let state = engine.0.state.lock().unwrap();
    let persisted = state
        .store
        .as_ref()
        .unwrap()
        .summaries()
        .unwrap()
        .into_iter()
        .find(|summary| summary.id == session)
        .unwrap();
    assert_eq!(
        (persisted.pending_requests, persisted.pending_questions),
        (0, 0)
    );
}

#[test]
fn terminal_expires_remaining_requests_in_arrival_order() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let references = [
        "golf", "echo", "hotel", "bravo", "alpha", "juliet", "delta", "foxtrot", "charlie", "india",
    ];
    for reference in references {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Approval {
                reference: reference.into(),
                item_reference: "no-item".into(),
                title: reference.into(),
                subject: String::new(),
                is_command: false,
                reason: String::new(),
                scope: String::new(),
                details: String::new(),
                options: vec![],
            },
        );
    }
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::RequestExpired {
            reference: "bravo".into(),
        },
    );

    let mut events = engine.subscribe().events;
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    let mut expired = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::RequestChanged { history, .. } = event.update {
            assert_eq!(history.status, RequestStatus::Expired);
            expired.push(history.title.preview);
        }
    }
    let remaining = references.into_iter().filter(|id| *id != "bravo");
    assert!(
        expired.iter().map(String::as_str).eq(remaining),
        "{expired:?}"
    );
}

#[test]
fn b2_legacy_question_count_defaults_and_recovery_preserves_uncertainty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
    db.execute_batch(include_str!(
        "../../../tests/fixtures/paged-history/submitted-v6.sql"
    ))
    .unwrap();
    let original: String = db
        .query_row("SELECT payload FROM sessions LIMIT 1", [], |row| row.get(0))
        .unwrap();
    assert!(
        serde_json::from_str::<serde_json::Value>(&original)
            .unwrap()
            .get("pendingQuestions")
            .is_none()
    );
    drop(db);
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let migrated: String = store
        .connection
        .query_row("SELECT payload FROM sessions LIMIT 1", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        migrated, original,
        "migration must preserve the original legacy summary payload"
    );
    let plan: String = store
        .connection
        .query_row(
            "EXPLAIN QUERY PLAN SELECT count(*) FROM paging_requests WHERE status='\"pending\"'",
            [],
            |row| row.get(3),
        )
        .unwrap();
    assert!(plan.contains("paging_requests_pending"), "{plan}");
    let mut summaries = store.summaries().unwrap();
    assert_eq!(
        summaries[0].pending_questions, 0,
        "legacy absence uses the serde default"
    );
    super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0).unwrap();
    assert_eq!(
        (
            summaries[0].pending_requests,
            summaries[0].pending_questions
        ),
        (0, 0)
    );
    let payload:String=store.connection.query_row("SELECT payload FROM requests WHERE json_extract(payload,'$.question') IS NOT NULL LIMIT 1",[],|row|row.get(0)).unwrap();
    let request: ApprovalRequest = serde_json::from_str(&payload).unwrap();
    assert_eq!(request.status, RequestStatus::Expired);
    assert!(request.uncertain && request.question.unwrap().answers.is_some());
}

#[test]
fn b2_question_count_rolls_back_with_request_and_clears_on_stop() {
    {
        let (_dir, engine, session, turn_id) = live_engine_fixture();
        let before = engine
            .subscribe()
            .snapshot
            .sessions
            .into_iter()
            .find(|summary| summary.id == session)
            .unwrap();
        engine.0.state.lock().unwrap().store.as_ref().unwrap().connection.execute_batch("CREATE TRIGGER reject_question_summary BEFORE UPDATE ON sessions BEGIN SELECT RAISE(ABORT,'injected summary failure'); END;").unwrap();
        let questions = review_question("template", RequestStatus::Pending, None)
            .question
            .unwrap()
            .questions;
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Question {
                reference: "failed-question".into(),
                title: "Question".into(),
                questions,
            },
        );
        let state = engine.0.state.lock().unwrap();
        assert_eq!(state.sessions[&session].summary, before);
        let count: u32 = state
            .store
            .as_ref()
            .unwrap()
            .connection
            .query_row(
                "SELECT count(*) FROM paging_requests WHERE provider_reference='failed-question'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        assert!(state.storage.as_ref().unwrap().error.is_some());
    }
    {
        let (_dir, engine, session, turn_id) = live_engine_fixture();
        let questions = review_question("template", RequestStatus::Pending, None)
            .question
            .unwrap()
            .questions;
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Question {
                reference: "stop-question".into(),
                title: "Question".into(),
                questions,
            },
        );
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Approval {
                reference: "stop-approval".into(),
                item_reference: "missing".into(),
                title: "Approval".into(),
                subject: String::new(),
                is_command: false,
                reason: String::new(),
                scope: String::new(),
                details: String::new(),
                options: vec![],
            },
        );
        let receipt = engine.dispatch(Command::Interrupt {
            command_id: "stop".into(),
            session_id: session.clone(),
            turn_id: turn_id.clone(),
        });
        assert!(receipt.accepted, "{receipt:?}");
        let control = engine.read_session_control(&session).unwrap();
        assert_eq!(
            (
                control.summary.pending_requests,
                control.summary.pending_questions
            ),
            (0, 0)
        );
        assert!(control.pending_requests.is_empty());
        let requests = engine
            .read_turn_requests(&session, &turn_id, HistoryWindow::First)
            .unwrap();
        assert!(
            requests
                .entries
                .iter()
                .all(|request| request.status == RequestStatus::Cancelled)
        );
    }
}

#[test]
fn b2_pending_count_corruption_is_rejected_before_recovery_writes() {
    for terminal in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let (session, _, _) = populated(&mut store);
        let mut current = turn(&session, 4);
        if !terminal {
            current.status = TurnStatus::Working;
            current.settled_at_ms = None;
        }
        let request = review_question("corrupt-count", RequestStatus::Pending, None);
        let mut summary = store.summaries().unwrap().remove(0);
        summary.latest_turn_status = current.status;
        summary.pending_requests = 1;
        summary.pending_questions = if terminal { 1 } else { 0 };
        store
            .commit(
                2,
                &[
                    EntityUpdate::TurnChanged {
                        session_id: session.clone(),
                        turn: current,
                    },
                    EntityUpdate::RequestChanged {
                        session_id: session.clone(),
                        request,
                    },
                    EntityUpdate::SessionChanged { session: summary },
                ],
                None,
            )
            .unwrap();
        let mut summaries = store.summaries().unwrap();
        let original = summaries.clone();
        let before = std::fs::read(&path).unwrap();
        assert!(
            super::history_recovery::startup(&mut store, &mut summaries, "recovered", 123.0)
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(summaries, original);
    }
}

#[test]
fn b2_assistant_text_fragments_are_bounded_and_complete_with_new_revision() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let mut events = engine.subscribe().events;
    let text = format!("{}🦀{}", "x".repeat(65_535), "y".repeat(4_000));
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Text { text: text.clone() },
    );
    let page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let item = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .unwrap();
    assert!(!item.completed);
    let live_ref = item.text.text_ref.clone();
    let mut fragment_count = 0;
    let mut actual = String::new();
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::ContentAppended {
            fragment, field, ..
        } = event.update
        {
            assert_eq!(field, ContentField::Text);
            assert!(fragment.len() <= 64 * 1024);
            fragment_count += 1;
            actual.push_str(&fragment);
        }
    }
    assert_eq!(fragment_count, 2);
    assert_eq!(actual, text);
    let mut chunk = engine
        .read_history_text(&session, live_ref.clone(), HistoryTextWindow::Head)
        .unwrap();
    let mut reconstructed = chunk.text.clone();
    while chunk.has_later {
        chunk = engine
            .read_history_text(
                &session,
                live_ref.clone(),
                HistoryTextWindow::After {
                    cursor: chunk.after_cursor.unwrap(),
                },
            )
            .unwrap();
        reconstructed.push_str(&chunk.text);
    }
    assert_eq!(reconstructed, text);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted { text: text.clone() },
    );
    assert_eq!(
        engine
            .read_history_text(&session, live_ref, HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
    let page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let completed = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .unwrap();
    assert!(completed.completed);
    assert_eq!(completed.text.byte_length, text.len().to_string());
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: bytebite_code_provider::protocol::Outcome::Completed,
        },
    );
    assert_eq!(
        engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .unwrap()
            .final_assistant_message
            .unwrap()
            .id,
        completed.id
    );
}

#[test]
fn live_output_prefix_survives_only_uninterrupted_appends() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    let reference = "live-command";
    let append = |text: &str, trim_start_bytes| {
        engine.ingest(
            &session,
            &turn,
            ProviderEvent::OutputDelta {
                reference: reference.into(),
                text: text.into(),
                trim_start_bytes,
            },
        );
    };
    let output = || {
        engine
            .read_turn_items(
                &session,
                &turn,
                HistoryItemCollection::All,
                HistoryWindow::Latest,
            )
            .unwrap()
            .entries
            .into_iter()
            .find(|item| item.kind == ItemKind::CommandExecution)
            .unwrap()
            .work
            .unwrap()
            .output
    };
    let window = |offset: usize| HistoryTextWindow::LivePrefix {
        byte_offset: offset.to_string(),
    };
    let body = "α😀Z".repeat(23_000);
    append(&body, 0);
    let old = output().text_ref;
    let mut reconstructed = String::new();
    for _ in 0..3 {
        // New output commits before the engine even sees the older page request.
        append(" more 🙂", 0);
        let page = engine
            .read_history_text(&session, old.clone(), window(reconstructed.len()))
            .unwrap();
        assert_eq!(page.text_ref, old);
        assert_eq!(page.total_bytes, body.len().to_string());
        assert_eq!(page.start_byte, reconstructed.len().to_string());
        assert!(!page.text.is_empty() && page.text.len() <= 64 * 1024);
        reconstructed.push_str(&page.text);
    }
    assert_eq!(reconstructed, body);
    let stale = |reference, window| {
        assert_eq!(
            engine
                .read_history_text(&session, reference, window)
                .unwrap_err()
                .code,
            HistoryReadErrorCode::StaleContent
        );
    };
    stale(old.clone(), HistoryTextWindow::Head);
    let mut altered = old.clone();
    let (epoch, signature) = old.revision.split_once(':').unwrap();
    let (_, check) = signature.split_once(':').unwrap();
    altered.revision = format!("{epoch}:0:{check}");
    stale(altered, window(0));
    let recent = output().text_ref;
    append("ZZ", 2);
    stale(old, window(0));
    stale(recent, window(0));
    let trimmed = output();
    append("next", 0);
    let prefix = engine
        .read_history_text(&session, trimmed.text_ref.clone(), window(0))
        .unwrap();
    assert!(prefix.text.starts_with("😀Z"));
    assert_eq!(prefix.total_bytes, trimmed.byte_length);
    let replacement = |completed, output: &str| ProviderEvent::ItemUpdated {
        completed,
        reference: reference.into(),
        item_kind: ItemKind::CommandExecution,
        text: String::new(),
        work: Some(WorkItem {
            title: "shell".into(),
            status: if completed {
                WorkStatus::Succeeded
            } else {
                WorkStatus::Running
            },
            output: output.into(),
            output_dropped_bytes: 0,
            changes: vec![],
            action: None,
        }),
    };
    engine.ingest(&session, &turn, replacement(false, &body));
    stale(trimmed.text_ref, window(0));
    let same_length = output().text_ref;
    engine.ingest(&session, &turn, replacement(false, &body.replace('Z', "Y")));
    stale(same_length, window(0));
    let live = output().text_ref;
    engine.ingest(&session, &turn, replacement(true, &body));
    stale(live, window(0));
    assert_eq!(
        engine
            .read_history_text(&session, output().text_ref, window(0))
            .unwrap()
            .total_bytes,
        body.len().to_string()
    );
}

#[test]
fn live_assistant_prefix_reads_remain_exact_until_replacement() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let reference = "live-reply";
    let text = "α😀Z".repeat(23_000);
    let update = |text: String, completed| ProviderEvent::ItemUpdated {
        completed,
        reference: reference.into(),
        item_kind: ItemKind::AssistantMessage,
        text,
        work: None,
    };
    let value = || {
        engine
            .read_turn_items(
                &session,
                &turn_id,
                HistoryItemCollection::All,
                HistoryWindow::Latest,
            )
            .unwrap()
            .entries
            .into_iter()
            .find(|item| item.kind == ItemKind::AssistantMessage)
            .unwrap()
            .text
    };
    engine.ingest(&session, &turn_id, update(text.clone(), false));
    let old = value().text_ref;
    let window = |offset: usize| HistoryTextWindow::LivePrefix {
        byte_offset: offset.to_string(),
    };
    let mut reconstructed = String::new();
    let mut reads = 0;
    while reconstructed.len() < text.len() {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::ItemDelta {
                reference: reference.into(),
                item_kind: ItemKind::AssistantMessage,
                text: " additional 😀".into(),
            },
        );
        let chunk = engine
            .read_history_text(&session, old.clone(), window(reconstructed.len()))
            .unwrap();
        assert_eq!(chunk.text_ref, old);
        assert_eq!(chunk.total_bytes, text.len().to_string());
        assert_eq!(chunk.start_byte, reconstructed.len().to_string());
        assert!(!chunk.text.is_empty() && chunk.text.len() <= 64 * 1024);
        reconstructed.push_str(&chunk.text);
        assert_eq!(chunk.end_byte, reconstructed.len().to_string());
        reads += 1;
    }
    assert_eq!(reads, 3);
    assert_eq!(reconstructed, text);
    assert_eq!(
        engine
            .read_history_text(&session, old.clone(), HistoryTextWindow::Head)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );

    let current = value();
    let (epoch, token) = old.revision.split_once(':').unwrap();
    let (_, check) = token.split_once(':').unwrap();
    let mut altered = old.clone();
    altered.revision = format!("{epoch}:0:{check}");
    assert_eq!(
        engine
            .read_history_text(&session, altered, window(0))
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );

    let replacement = "r".repeat(current.byte_length.parse().unwrap());
    engine.ingest(&session, &turn_id, update(replacement, false));
    assert_eq!(
        engine
            .read_history_text(&session, old, window(0))
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );
    assert_eq!(
        engine
            .read_history_text(&session, current.text_ref, window(0))
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StaleContent
    );

    engine.ingest(&session, &turn_id, update("saved α😀".into(), true));
    let saved = value().text_ref;
    assert_eq!(
        engine
            .read_history_text(&session, saved, window(0))
            .unwrap()
            .text,
        "saved α😀"
    );
}

/// Completing with exactly the streamed text links the completed revision to the live one, so
/// a client holding the live body keeps it (GEN-178); different text stays a replacement.
#[test]
fn completion_with_the_streamed_text_continues_the_live_body() {
    for (completed_text, continues) in [("streamed reply", true), ("corrected reply", false)] {
        let (_dir, engine, session, turn_id) = live_engine_fixture();
        let mut events = engine.subscribe().events;
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Text {
                text: "streamed reply".into(),
            },
        );
        let mut live_revision = None;
        while let Ok(event) = events.try_recv() {
            if let EngineUpdate::ContentAppended { value, .. } = event.update {
                live_revision = Some(value.text_ref.revision);
            }
        }
        let live_revision = live_revision.expect("the streamed text is a live append");
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::TextCompleted {
                text: completed_text.into(),
            },
        );
        let published: Vec<_> = std::iter::from_fn(|| events.try_recv().ok()).collect();
        let changed = published
            .iter()
            .position(|event| {
                matches!(&event.update, EngineUpdate::ItemChanged { item, .. }
                    if item.kind == ItemKind::AssistantMessage && item.completed)
            })
            .expect("completion publishes the completed Item");
        let EngineUpdate::ItemChanged { item, .. } = &published[changed].update else {
            unreachable!()
        };
        let links: Vec<_> = published
            .iter()
            .enumerate()
            .filter_map(|(index, event)| match &event.update {
                EngineUpdate::ContentAppended {
                    previous_revision,
                    value,
                    fragment,
                    trim_start_bytes,
                    ..
                } => Some((index, previous_revision, value, fragment, *trim_start_bytes)),
                _ => None,
            })
            .collect();
        if continues {
            let [(index, previous_revision, value, fragment, trim)] = links[..] else {
                panic!("expected one link before the completed Item: {links:?}")
            };
            assert_eq!(
                index + 1,
                changed,
                "the link comes right before the completed Item"
            );
            assert_eq!(previous_revision, &live_revision);
            assert_eq!(value, &item.text, "the link names the completed revision");
            assert_ne!(value.text_ref.revision, live_revision);
            assert_eq!((fragment.as_str(), trim), ("", 0));
        } else {
            assert!(
                links.is_empty(),
                "changed text stays a replacement: {links:?}"
            );
        }
        // Every published event has its own sequence, and reads are fenced at the last one.
        let sequences: Vec<_> = published.iter().map(|event| event.sequence).collect();
        assert!(
            sequences.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{sequences:?}"
        );
        let page = engine
            .read_turn_items(
                &session,
                &turn_id,
                HistoryItemCollection::All,
                HistoryWindow::Latest,
            )
            .unwrap();
        assert_eq!(page.sequence, *sequences.last().unwrap());
    }
}

#[test]
fn completion_continues_live_output_only_when_body_and_drop_notice_match() {
    let live_output = "🦀 output\n".repeat(100);
    for (output, dropped, continues) in [
        (live_output.as_str(), 9, true),
        ("replacement output", 9, false),
        (live_output.as_str(), 10, false),
    ] {
        let (_dir, engine, session, turn_id) = live_engine_fixture();
        let update = |completed, output: &str, output_dropped_bytes| ProviderEvent::ItemUpdated {
            completed,
            reference: "output-command".into(),
            item_kind: ItemKind::CommandExecution,
            text: "command description".into(),
            work: Some(WorkItem {
                title: "Command".into(),
                status: if completed {
                    WorkStatus::Succeeded
                } else {
                    WorkStatus::Running
                },
                output: output.into(),
                output_dropped_bytes,
                action: None,
                changes: vec![],
            }),
        };
        engine.ingest(&session, &turn_id, update(false, &live_output, 9));
        let read_items = || {
            engine
                .read_turn_items(
                    &session,
                    &turn_id,
                    HistoryItemCollection::All,
                    HistoryWindow::Latest,
                )
                .unwrap()
        };
        let before = read_items();
        let item = before
            .entries
            .iter()
            .find(|item| item.work.is_some())
            .unwrap();
        let live_ref = &item.work.as_ref().unwrap().output.text_ref;
        let read_output = |text_ref: &HistoryTextRef| {
            engine.read_history_text(&session, text_ref.clone(), HistoryTextWindow::Head)
        };
        assert_eq!(read_output(live_ref).unwrap().text, live_output);

        let mut events = engine.subscribe().events;
        engine.ingest(&session, &turn_id, update(true, output, dropped));
        let updates: Vec<_> = std::iter::from_fn(|| events.try_recv().ok()).collect();
        assert!(updates.iter().enumerate().all(|(index, event)| {
            event.sequence == before.sequence + u32::try_from(index).unwrap() + 1
        }));
        let saved = read_items();
        let completed = saved
            .entries
            .iter()
            .find(|saved| saved.id == item.id)
            .unwrap();
        assert!(completed.completed);
        let work = completed.work.as_ref().unwrap();
        assert_eq!(work.output_dropped_bytes, dropped);
        assert_eq!(read_output(&work.output.text_ref).unwrap().text, output);
        assert_eq!(
            read_output(live_ref).unwrap_err().code,
            HistoryReadErrorCode::StaleContent
        );

        let mut expected = vec![(ContentField::Text, &item.text, &completed.text, None)];
        if continues {
            expected.push((
                ContentField::Output,
                &item.work.as_ref().unwrap().output,
                &work.output,
                Some(dropped),
            ));
        }
        let links: Vec<_> = updates
            .iter()
            .enumerate()
            .filter_map(|(index, event)| match &event.update {
                EngineUpdate::ContentAppended {
                    item_id,
                    field,
                    previous_revision,
                    value,
                    fragment,
                    trim_start_bytes,
                    output_dropped_bytes,
                    ..
                } => {
                    assert_eq!(item_id, &item.id);
                    assert!(fragment.is_empty());
                    assert_eq!(*trim_start_bytes, 0);
                    Some((
                        index,
                        *field,
                        previous_revision,
                        value,
                        *output_dropped_bytes,
                    ))
                }
                _ => None,
            })
            .collect();
        assert_eq!(links.len(), expected.len(), "unexpected links: {links:?}");
        let committed_index = updates
            .iter()
            .position(|event| {
                matches!(&event.update, EngineUpdate::ItemChanged { item, .. } if item.id == completed.id)
            })
            .unwrap();
        let first_link = committed_index - links.len();
        for (offset, (actual, expected)) in links.iter().zip(expected).enumerate() {
            let (field, old, new, dropped) = expected;
            assert_eq!(
                *actual,
                (
                    first_link + offset,
                    field,
                    &old.text_ref.revision,
                    new,
                    dropped
                )
            );
        }
        assert_eq!(saved.sequence, updates.last().unwrap().sequence);
        let stored_sequence: u32 = engine
            .0
            .state
            .lock()
            .unwrap()
            .store
            .as_ref()
            .unwrap()
            .connection
            .query_row("SELECT sequence FROM metadata", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stored_sequence, saved.sequence);
    }
}

#[test]
fn b2_around_inside_final_scalar_makes_progress_for_live_and_durable_text() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Text {
            text: "🦀".into()
        },
    );
    let page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let live = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .unwrap()
        .text
        .text_ref
        .clone();
    let live_chunk = engine
        .read_history_text(
            &session,
            live,
            HistoryTextWindow::Around {
                byte_offset: "1".into(),
            },
        )
        .unwrap();
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted {
            text: "🦀".into()
        },
    );
    let page = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    let saved = page
        .entries
        .iter()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .unwrap()
        .text
        .text_ref
        .clone();
    let saved_chunk = engine
        .read_history_text(
            &session,
            saved,
            HistoryTextWindow::Around {
                byte_offset: "1".into(),
            },
        )
        .unwrap();
    for chunk in [live_chunk, saved_chunk] {
        assert_eq!(
            (
                chunk.start_byte.as_str(),
                chunk.end_byte.as_str(),
                chunk.text.as_str()
            ),
            ("0", "4", "🦀")
        );
        assert!(chunk.before_cursor.is_some() && chunk.after_cursor.is_some());
    }
}

#[test]
fn plans_have_a_bounded_separate_collection_and_per_turn_count() {
    let mut store = HistoryStore::memory().unwrap();
    let (session, _, _) = populated(&mut store);
    let updates: Vec<_> = (126..231)
        .map(|position| EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: item(
                &session,
                "turn-4",
                position,
                ItemKind::Plan,
                format!("plan {position}"),
            ),
        })
        .collect();
    store.commit(2, &updates, None).unwrap();
    let turns = store
        .read_turns(&session, 2, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(turns.entries[1].plan_count, 0);
    assert_eq!(turns.entries[2].plan_count, 105);
    let first = store
        .read_items(
            &session,
            "turn-4",
            2,
            HistoryItemCollection::Plans,
            HistoryWindow::First,
        )
        .unwrap();
    assert_eq!(first.entries.len(), 100);
    assert!(first.entries.iter().all(|item| item.kind == ItemKind::Plan));
    assert!(first.has_newer);
    let cursor = first.after_cursor.unwrap();
    let second = store
        .read_items(
            &session,
            "turn-4",
            2,
            HistoryItemCollection::Plans,
            HistoryWindow::After {
                cursor: cursor.clone(),
            },
        )
        .unwrap();
    assert_eq!(second.entries.len(), 5);
    assert!(!second.has_newer);
    assert_eq!(
        store
            .read_items(
                &session,
                "turn-4",
                2,
                HistoryItemCollection::All,
                HistoryWindow::After { cursor }
            )
            .unwrap_err()
            .code,
        HistoryReadErrorCode::InvalidCursor
    );
}

#[test]
fn interrupted_plan_discloses_unpersisted_delta_after_restart() {
    let (dir, engine, session, turn_id) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemDelta {
            reference: "plan".into(),
            item_kind: ItemKind::Plan,
            text: "partial plan".into(),
        },
    );
    // Model the Stop transition before the provider's interrupted outcome settles.
    {
        let mut state = engine.0.state.lock().unwrap();
        let current = &state.sessions[&session];
        let mut turn = current.detail.turns.last().unwrap().clone();
        turn.status = TurnStatus::Stopping;
        let mut summary = current.summary.clone();
        summary.latest_turn_status = TurnStatus::Stopping;
        assert!(engine.transition(
            &mut state,
            vec![
                EntityUpdate::TurnChanged {
                    session_id: session.clone(),
                    turn
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
            true
        ));
    }
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: bytebite_code_provider::protocol::Outcome::Interrupted,
        },
    );
    let before = engine
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::Plans,
            HistoryWindow::First,
        )
        .unwrap();
    assert_eq!(before.entries.len(), 1);
    assert!(!before.entries[0].completed);
    assert_eq!(before.entries[0].text.preview, "partial plan");
    drop(engine);
    let reopened = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let turn = reopened
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_eq!(turn.status, TurnStatus::Interrupted);
    assert!(turn.has_unfinished_message_content);
    let plans = reopened
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::Plans,
            HistoryWindow::First,
        )
        .unwrap();
    assert_eq!(plans.entries.len(), 1);
    assert!(!plans.entries[0].completed);
    assert_eq!(
        plans.entries[0].text.byte_length, "0",
        "the unsaved delta is not presented as persisted content"
    );
}

fn mark_stopping(engine: &Engine, session: &str) {
    let mut state = engine.0.state.lock().unwrap();
    let current = &state.sessions[session];
    let mut turn = current.detail.turns.last().unwrap().clone();
    turn.status = TurnStatus::Stopping;
    let mut summary = current.summary.clone();
    summary.latest_turn_status = TurnStatus::Stopping;
    assert!(engine.transition(
        &mut state,
        vec![
            EntityUpdate::TurnChanged {
                session_id: session.into(),
                turn
            },
            EntityUpdate::SessionChanged { session: summary },
        ],
        None,
        true
    ));
}

fn reopen(dir: &tempfile::TempDir) -> Engine {
    Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    )
}

fn final_reply(engine: &Engine, session: &str) -> (TurnStatus, HistoryItem, bool) {
    let turn = engine
        .read_session_control(session)
        .unwrap()
        .latest_turn
        .unwrap();
    let reply = turn
        .final_assistant_message
        .clone()
        .expect("the shown reply is the Turn's final message");
    (turn.status, reply, turn.has_unfinished_message_content)
}

#[test]
fn stopped_reply_keeps_its_shown_text_live_and_after_reopening() {
    let outcomes = [
        bytebite_code_provider::protocol::Outcome::Interrupted,
        bytebite_code_provider::protocol::Outcome::Failed {
            message: "Codex exited before the turn finished.".into(),
            detail: None,
            limit: None,
        },
    ];
    for outcome in outcomes {
        let interrupted = matches!(
            outcome,
            bytebite_code_provider::protocol::Outcome::Interrupted
        );
        let (dir, engine, session, turn_id) = live_engine_fixture();
        for text in ["1. one\n", "2. two\n", "3. thr"] {
            engine.ingest(
                &session,
                &turn_id,
                ProviderEvent::Text { text: text.into() },
            );
        }
        let shown = "1. one\n2. two\n3. thr";
        if interrupted {
            mark_stopping(&engine, &session);
        }
        engine.ingest(&session, &turn_id, ProviderEvent::Terminal { outcome });
        let expected = if interrupted {
            TurnStatus::Interrupted
        } else {
            TurnStatus::Failed
        };
        let (status, reply, unsaved) = final_reply(&engine, &session);
        assert_eq!(status, expected);
        assert!(reply.completed);
        assert_eq!(reply.text.preview, shown, "live reply after {expected:?}");
        assert!(
            !unsaved,
            "no unfinished message remains once the reply is kept"
        );
        drop(engine);
        let reopened = reopen(&dir);
        let (status, reply, unsaved) = final_reply(&reopened, &session);
        assert_eq!(status, expected);
        assert_eq!(reply.text.byte_length, shown.len().to_string());
        assert!(!unsaved);
        let chunk = reopened
            .read_history_text(&session, reply.text.text_ref, HistoryTextWindow::Head)
            .unwrap();
        assert_eq!(chunk.text, shown, "saved text reads back exactly");
        let assistants = reopened
            .read_turn_items(
                &session,
                &turn_id,
                HistoryItemCollection::All,
                HistoryWindow::First,
            )
            .unwrap()
            .entries
            .into_iter()
            .filter(|item| item.kind == ItemKind::AssistantMessage)
            .count();
        assert_eq!(assistants, 1);
    }
}

#[test]
fn completed_reply_racing_stop_is_saved_once() {
    let (dir, engine, session, turn_id) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Text { text: "Hel".into() },
    );
    mark_stopping(&engine, &session);
    // The provider's completed Item wins over the accepted prefix.
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted {
            text: "Hello there".into(),
        },
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: bytebite_code_provider::protocol::Outcome::Interrupted,
        },
    );
    // A completion delivered after the Turn settled changes nothing.
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted {
            text: "Late text".into(),
        },
    );
    drop(engine);
    let reopened = reopen(&dir);
    let (status, reply, _) = final_reply(&reopened, &session);
    assert_eq!(status, TurnStatus::Interrupted);
    assert_eq!(reply.text.preview, "Hello there");
    let assistants: Vec<_> = reopened
        .read_turn_items(
            &session,
            &turn_id,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap()
        .entries
        .into_iter()
        .filter(|item| item.kind == ItemKind::AssistantMessage)
        .collect();
    assert_eq!(assistants.len(), 1);
    assert!(assistants[0].completed);
}

#[test]
fn steering_stop_before_write_and_crash_after_write_preserve_delivery_truth() {
    for stop_before_write in [true, false] {
        let (dir, engine, session, turn) = live_engine_fixture();
        let (controls, mut received) = mpsc::unbounded_channel();
        let instance = {
            let mut state = engine.0.state.lock().unwrap();
            let mut summary = state.sessions[&session].summary.clone();
            let instance = summary.provider_instance.clone();
            summary.queue.entries.push(QueuedMessage {
                delivery_turn_id: None,
                possible_repeat: None,
                child_request: None,
                skills: None,
                background_task_id: None,
                sender_session_id: None,
                delegated_task_ids: None,
                child_request_id: None,
                id: "queued-guidance".into(),
                attachments: None,
                text: "Keep original wording".into(),
                model_selection: summary.latest_model_selection.clone(),
                runtime_mode: "fixture".into(),
                work_modes: None,
            });
            assert!(engine.transition(
                &mut state,
                vec![EntityUpdate::SessionChanged { session: summary }],
                None,
                true,
            ));
            state.insert_runtime(
                session.clone(),
                Runtime {
                    attachment: None,
                    generation: RuntimeGeneration::next(),
                    shutdown: None,
                    task: None,
                    check_generation: 0,
                    provider_instance: instance.clone(),
                    turn: Some(RuntimeTurn {
                        controls,
                        id: turn.clone(),
                        started: true,
                        offered_results: Default::default(),
                        deferred_child_messages: Default::default(),
                        native_boundary: None,
                        final_usage: None,
                        confirmed_work: false,
                    }),
                },
            );
            instance
        };
        engine.ingest(&session, &turn, ProviderEvent::SteeringReady);
        let command = Command::SteerQueuedMessage {
            command_id: "promote".into(),
            session_id: session.clone(),
            expected_turn_id: turn.clone(),
            expected_provider_instance: instance,
            message_id: "queued-guidance".into(),
        };
        let receipt = engine.dispatch(command.clone());
        assert!(receipt.accepted, "{receipt:?}");
        let ProviderControl::Steer { permit, .. } = received.try_recv().unwrap() else {
            panic!("Expected a steer control");
        };
        if stop_before_write {
            assert!(
                engine
                    .dispatch(Command::Interrupt {
                        command_id: "stop".into(),
                        session_id: session.clone(),
                        turn_id: turn,
                    })
                    .accepted
            );
            assert!(!permit.try_submit());
            let stopped = engine.read_session_control(&session).unwrap().summary;
            assert_eq!(stopped.latest_steer.unwrap().status, SteerStatus::Rejected);
            assert!(stopped.queue.paused);
            assert_eq!(stopped.queue.entries[0].id, "queued-guidance");
        } else {
            assert!(permit.try_submit());
            drop(engine);
            let recovered = Engine::open(
                dir.path().into(),
                Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
                    PathBuf::from("/missing-unused"),
                )),
                dir.path().into(),
            );
            let control = recovered.read_session_control(&session).unwrap();
            assert!(control.summary.steerable_turn_id.is_none());
            assert_eq!(control.summary.latest_turn_status, TurnStatus::Interrupted);
            // The promoted entry left the queue, so nothing remains to hold.
            assert!(!control.summary.queue.paused);
            assert!(control.summary.queue.entries.is_empty());
            let steer = control.summary.latest_steer.unwrap();
            assert_eq!(steer.status, SteerStatus::Uncertain);
            assert_eq!(steer.text, "Keep original wording");
            assert!(
                recovered
                    .detail(&session)
                    .unwrap()
                    .session
                    .items
                    .iter()
                    .any(|item| {
                        item.id == steer.item_id && item.text.contains("delivery is uncertain")
                    })
            );
            assert_eq!(recovered.dispatch(command), receipt);
        }
    }
}

#[test]
fn turn_usage_stays_partial_after_recovery_without_terminal_settlement() {
    let (dir, engine, session, turn_id) = live_engine_fixture();
    let mut usage = TurnUsage {
        counts: TokenCounts {
            input_tokens: Some(20),
            output_tokens: Some(3),
            ..Default::default()
        },
        source: TurnUsageSource::CodexThreadCounters,
        coverage: TurnUsageCoverage::Partial,
        scope: TurnUsageScope::MainAgent,
    };
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::UsageUpdated {
            usage: Some(usage),
            context: None,
        },
    );
    let (controls, _receiver) = mpsc::unbounded_channel();
    engine.0.state.lock().unwrap().insert_runtime(
        session.clone(),
        Runtime {
            attachment: None,
            generation: RuntimeGeneration::next(),
            shutdown: None,
            task: None,
            check_generation: 0,
            provider_instance: "default".into(),
            turn: Some(RuntimeTurn {
                controls,
                id: turn_id.clone(),
                started: true,
                offered_results: Default::default(),
                deferred_child_messages: Default::default(),
                native_boundary: None,
                final_usage: None,
                confirmed_work: false,
            }),
        },
    );
    usage.coverage = TurnUsageCoverage::Complete;
    usage.counts.output_tokens = Some(7);
    engine.ingest(&session, &turn_id, ProviderEvent::UsageFinalized { usage });
    assert_eq!(
        engine
            .0
            .state
            .lock()
            .unwrap()
            .runtime_turn(&session)
            .unwrap()
            .final_usage,
        Some(usage),
    );
    drop(engine);

    let reopened = Engine::open(
        dir.path().into(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            PathBuf::from("/missing-unused"),
        )),
        dir.path().into(),
    );
    let turn = reopened
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_eq!(turn.status, TurnStatus::Interrupted);
    let usage = turn.progress.unwrap().usage.unwrap();
    assert_eq!(usage.coverage, TurnUsageCoverage::Partial);
    assert_eq!(usage.counts.output_tokens, Some(3));
}

#[test]
fn late_events_and_end_from_an_old_runtime_leave_its_replacement_live() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let stale = RuntimeGeneration::next();
    let generation = RuntimeGeneration::next();
    assert_ne!(stale, generation);
    let (controls, _received) = mpsc::unbounded_channel();
    engine.0.state.lock().unwrap().insert_runtime(
        session.clone(),
        Runtime {
            attachment: None,
            generation,
            shutdown: None,
            task: None,
            check_generation: 0,
            provider_instance: "default".into(),
            turn: Some(RuntimeTurn {
                controls,
                id: turn_id.clone(),
                started: false,
                offered_results: Default::default(),
                deferred_child_messages: Default::default(),
                native_boundary: None,
                final_usage: None,
                confirmed_work: false,
            }),
        },
    );
    let terminal = || ProviderEvent::Terminal {
        outcome: Outcome::Completed,
    };
    let status = || {
        let turn = engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .unwrap();
        assert_eq!(turn.id, turn_id);
        turn.status
    };
    engine.ingest_for_runtime(&session, &turn_id, Some(stale), terminal());
    Engine::attachment_ended(
        &Arc::downgrade(&engine.0),
        &session,
        stale,
        Ok(Ok(
            bytebite_code_provider::execution::AttachmentClose::Released,
        )),
    );
    assert_eq!(status(), TurnStatus::Working);
    assert_eq!(
        engine
            .0
            .state
            .lock()
            .unwrap()
            .runtime(&session)
            .unwrap()
            .generation,
        generation
    );
    engine.ingest_for_runtime(&session, &turn_id, Some(generation), terminal());
    assert_eq!(status(), TurnStatus::Completed);
}

#[tokio::test]
async fn an_idle_runtime_ends_without_changing_the_settled_turn() {
    struct IdleRuntime {
        registry: StoreRuntimeRegistry,
        exit: tokio::sync::oneshot::Receiver<()>,
    }

    #[async_trait::async_trait]
    impl bytebite_code_provider::ProviderRuntime for IdleRuntime {
        async fn send_turn(
            &mut self,
            _: TurnRequest,
            _: &mut mpsc::UnboundedReceiver<ProviderControl>,
            _: &mpsc::UnboundedSender<ProviderEvent>,
        ) -> Result<Option<bytebite_code_provider::TurnEnd>, String> {
            panic!("the idle runtime received a Turn");
        }

        async fn wait_for_exit(&mut self) -> String {
            (&mut self.exit).await.unwrap();
            "scripted process loss".into()
        }

        async fn close(self: Box<Self>) -> Result<(), String> {
            self.registry.remove("idle")
        }
    }

    for quit in [false, true] {
        let (_dir, engine, session, turn_id) = live_engine_fixture();
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Terminal {
                outcome: Outcome::Completed,
            },
        );
        let (shutdown, close) = tokio::sync::oneshot::channel();
        let (exit, exited) = tokio::sync::oneshot::channel();
        let (ended, end) = tokio::sync::oneshot::channel();
        let generation = RuntimeGeneration::next();
        let inner = Arc::downgrade(&engine.0);
        let registry = StoreRuntimeRegistry::new(inner.clone(), "default".into());
        registry.store("idle", "owned fixture").unwrap();
        let target = session.clone();
        {
            let mut state = engine.0.state.lock().unwrap();
            let task = tokio::spawn(async move {
                let (loss, cleanup) = bytebite_code_provider::execution::end_runtime(
                    Box::new(IdleRuntime {
                        registry,
                        exit: exited,
                    }),
                    async {
                        let _ = close.await;
                    },
                )
                .await;
                Engine::attachment_ended(
                    &inner,
                    &target,
                    generation,
                    Ok(cleanup.clone().map(|()| {
                        if loss.is_some() {
                            bytebite_code_provider::execution::AttachmentClose::RuntimeLost
                        } else {
                            bytebite_code_provider::execution::AttachmentClose::Released
                        }
                    })),
                );
                ended.send((loss, cleanup)).unwrap();
            });
            state.insert_runtime(
                session.clone(),
                Runtime {
                    attachment: None,
                    generation,
                    shutdown: Some(shutdown),
                    task: Some(task),
                    check_generation: 0,
                    provider_instance: "default".into(),
                    turn: None,
                },
            );
            assert_eq!(
                state
                    .store
                    .as_ref()
                    .unwrap()
                    .owned_runtimes()
                    .unwrap()
                    .len(),
                1
            );
        }
        if quit {
            assert!(
                engine
                    .shutdown_within(std::time::Duration::from_secs(2))
                    .await
            );
        } else {
            exit.send(()).unwrap();
        }
        let (loss, cleanup) = tokio::time::timeout(std::time::Duration::from_secs(2), end)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loss.as_deref(), (!quit).then_some("scripted process loss"));
        assert_eq!(cleanup, Ok(()));
        let state = engine.0.state.lock().unwrap();
        assert!(!state.has_runtime(&session));
        assert!(
            state
                .store
                .as_ref()
                .unwrap()
                .owned_runtimes()
                .unwrap()
                .is_empty()
        );
        let saved = &state.sessions[&session];
        assert_eq!(saved.summary.latest_turn_status, TurnStatus::Completed);
        assert_eq!(saved.detail.turns.last().unwrap().id, turn_id);
        assert!(saved.detail.turns.last().unwrap().error.is_none());
    }
}

#[test]
fn v10_history_migrates_with_implicit_user_origin_and_preserves_missing_message_errors() {
    use bytebite_code_contracts::TurnOrigin;

    let dir = tempfile::tempdir().unwrap();
    let (session, original) = {
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let (session, _, _) = populated(&mut store);
        store.connection.execute_batch(
            "UPDATE paging_turns SET header=json_remove(header,'$.origin'); PRAGMA user_version=10;",
        ).unwrap();
        let original: String = store
            .connection
            .query_row(
                "SELECT header FROM paging_turns WHERE id='turn-0'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        (session, original)
    };
    let store = HistoryStore::open(dir.path()).unwrap();
    let version: u32 = store
        .connection
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 17);
    let migrated: String = store
        .connection
        .query_row(
            "SELECT header FROM paging_turns WHERE id='turn-0'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(migrated, original);
    let user = store.read_one_turn(&session, "turn-0").unwrap();
    assert_eq!(user.origin, TurnOrigin::User);
    assert_eq!(user.user_message.unwrap().text.preview, "user 0");
    assert!(user.opening_notice.is_none());

    store.connection.execute_batch(
        "DELETE FROM paging_items WHERE id='item-0'; UPDATE paging_turns SET user_item_id=NULL WHERE id='turn-0';",
    ).unwrap();
    assert!(store.read_one_turn(&session, "turn-0").is_err());
}

#[test]
fn legacy_turns_and_canonical_headers_without_a_background_task_id_decode() {
    let original = turn("session", 0);
    let json = serde_json::to_value(&original).unwrap();
    assert!(json.get("backgroundTaskId").is_none());
    let legacy: Turn = serde_json::from_value(json).unwrap();
    assert_eq!(legacy.background_task_id, None);

    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let page = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    let overview = page.entries.iter().find(|turn| turn.id == turn_id).unwrap();
    assert_eq!(overview.background_task_id, None);
    let header = engine
        .detail(&session)
        .unwrap()
        .session
        .turns
        .pop()
        .unwrap();
    assert_eq!(header.id, turn_id);
    assert_eq!(header.background_task_id, None);
}

#[test]
fn background_task_lookup_reads_an_ended_task_outside_the_roster() {
    use bytebite_code_contracts::{
        BackgroundTask, BackgroundTaskEnd, BackgroundTaskKind, BackgroundTaskOutput,
        BackgroundTaskRecord, BackgroundTaskState,
    };

    let (_dir, engine, session, _) = live_engine_fixture();
    let oldest = {
        let mut state = engine.0.state.lock().unwrap();
        let tx = state
            .store
            .as_mut()
            .unwrap()
            .connection
            .transaction()
            .unwrap();
        let mut oldest = None;
        for index in 0..=20 {
            let task = BackgroundTask {
                short_label: None,
                id: format!("task-{index}"),
                turn_id: None,
                item_id: None,
                kind: BackgroundTaskKind::Command,
                label: "Background command".into(),
                started_at_ms: 0,
                state: BackgroundTaskState::Ended {
                    after_turn: None,
                    reason: BackgroundTaskEnd::Exited,
                    exit_code: Some(0),
                    at_ms: index,
                },
                output_revision: "revision".into(),
                output_while_running: false,
            };
            super::background_task_store::write_task(
                &tx,
                &session,
                &BackgroundTaskRecord {
                    generation: "generation".into(),
                    provider_id: task.id.clone(),
                    task: task.clone(),
                    output: BackgroundTaskOutput {
                        revision: "revision".into(),
                        tail: String::new(),
                        dropped_bytes: "0".into(),
                    },
                },
            )
            .unwrap();
            if index == 0 {
                oldest = Some(task);
            }
        }
        tx.commit().unwrap();
        oldest.unwrap()
    };
    let roster = engine.read_background_tasks(&session).unwrap().tasks;
    assert_eq!(roster.len(), 20);
    assert!(!roster.contains(&oldest));
    assert_eq!(
        engine
            .read_background_tasks_for_task(&session, &oldest.id)
            .unwrap()
            .tasks,
        vec![oldest]
    );
}

fn search(engine: &Engine, query: &str) -> SessionSearchResults {
    engine
        .search_sessions(SessionSearchQuery {
            query: query.into(),
            active_session_id: Some("session-1".into()),
            picked_session_id: None,
        })
        .unwrap()
}

#[test]
fn saved_search_ranks_visible_sessions_and_opens_the_message_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, mut reply, _) = populated(&mut store);
    // A link label spans the first 64 KiB part boundary. Its URL is private
    // markup and the target is far past the Item preview.
    reply.text = format!(
        "{} 🙂 [**Café** build](https://hidden.invalid) {}",
        "a".repeat(65_526),
        "z".repeat(340)
    );
    let mut updates = vec![EntityUpdate::ItemChanged {
        session_id: session.clone(),
        item: reply.clone(),
    }];
    // Push the reply out of the initial Turn window and put the last user
    // message beyond the first index batch.
    for position in 5..135 {
        let next = turn(&session, position);
        let prompt = item(
            &session,
            &next.id,
            position + 121,
            ItemKind::UserMessage,
            format!("Follow-up number{position}"),
        );
        updates.push(EntityUpdate::TurnChanged {
            session_id: session.clone(),
            turn: next,
        });
        updates.push(EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: prompt,
        });
    }
    let template = store.summaries().unwrap().remove(0);
    for (i, (id, title, text)) in [
        ("title", "Café build", "Cafe build"),
        ("loose", "Build the cafe", "Cafe build"),
        ("words", "Discussion", "build release at cafe"),
        ("prefix", "Another", "Cafe building"),
        ("archive", "Cafe build archived", "Cafe build"),
        ("child", "Cafe build child", "Cafe build"),
        ("other", "Unrelated", "東京の本"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut summary = template.clone();
        summary.id = id.into();
        summary.title = title.into();
        if id == "archive" {
            summary.archive = Some(SessionArchive {
                archived_at_ms: 10.,
                reason: ArchiveReason::Manual,
            });
        }
        if id == "child" {
            summary.delegated_by = Some(DelegatedBy {
                parent_session_id: session.clone(),
                task_id: "task".into(),
            });
        }
        let mut first = turn(id, 0);
        first.id = format!("{id}-turn");
        updates.push(EntityUpdate::SessionChanged { session: summary });
        updates.push(EntityUpdate::TurnChanged {
            session_id: id.into(),
            turn: first.clone(),
        });
        for (n, kind) in [ItemKind::UserMessage, ItemKind::AssistantMessage]
            .into_iter()
            .enumerate()
        {
            let mut message = item(id, &first.id, n as u32, kind, text.into());
            message.id = format!("{id}-{n}");
            message.created_at_ms = (i * 10 + n) as f64;
            updates.push(EntityUpdate::ItemChanged {
                session_id: id.into(),
                item: message,
            });
        }
    }
    store.commit(2, &updates, None).unwrap();
    drop(store);
    let engine = reopen(&dir);
    let recent = search(&engine, "   ");
    assert_eq!(recent.sessions.len(), 5);
    assert_eq!(recent.sessions[0].session_id, "other");
    assert!(recent.messages.is_empty());
    let results = search(&engine, "cafe build");
    assert_eq!(
        results
            .sessions
            .iter()
            .map(|r| r.session_id.as_str())
            .collect::<Vec<_>>(),
        ["title", "loose"]
    );
    assert_eq!(
        results
            .messages
            .iter()
            .map(|r| r.session_id.as_str())
            .collect::<Vec<_>>(),
        ["session-1", "words", "prefix"]
    );
    assert_eq!(results.messages[1].author, MessageAuthor::User);
    let hit = &results.messages[0];
    assert_eq!(hit.message_id, reply.id);
    let latest = engine
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    assert!(latest.entries.iter().all(|t| t.id != hit.turn_id));
    let around = engine
        .read_session_history(
            &session,
            HistoryWindow::Around {
                anchor_id: hit.turn_id.clone(),
            },
        )
        .unwrap();
    assert!(around.entries.iter().any(|t| t.id == hit.turn_id));
    assert_eq!(search(&engine, "number134").messages[0].turn_id, "turn-134");
    assert_eq!(hit.find_query, "Café build");
    let selected = engine
        .find_in_session(SessionFindQuery {
            session_id: hit.session_id.clone(),
            query: hit.find_query.clone(),
            start: Some(SessionFindPosition {
                item_id: hit.message_id.clone(),
                occurrence: 0,
            }),
            expected_text: Some(hit.text_ref.clone()),
            offset: 0,
        })
        .unwrap();
    assert_eq!(selected.total_matches, 1);
    let selected = selected.target.unwrap();
    assert_eq!(selected.position.item_id, hit.message_id);
    assert_eq!(selected.text_ref, hit.text_ref);
    assert!(hit.snippet.starts_with('…') && hit.snippet.ends_with('…'));
    assert!(hit.snippet.chars().count() <= 240);
    let utf16: Vec<_> = hit.snippet.encode_utf16().collect();
    assert_eq!(
        hit.snippet_matches
            .iter()
            .map(|m| String::from_utf16(&utf16[m.start as usize..m.end as usize]).unwrap())
            .collect::<Vec<_>>(),
        ["Café", "build"]
    );
    let page = engine
        .read_turn_items(
            &hit.session_id,
            &hit.turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Around {
                anchor_id: hit.message_id.clone(),
            },
        )
        .unwrap();
    let target = page
        .entries
        .iter()
        .find(|row| row.id == hit.message_id)
        .unwrap();
    assert_eq!(hit.text_ref, target.text.text_ref);
    assert!(!target.text.complete);
    assert!(search(&engine, "hidden.invalid").messages.is_empty());
    assert!(search(&engine, "work").messages.is_empty());
    assert!(search(&engine, "bu").messages.is_empty());
    assert_eq!(search(&engine, "東京").messages[0].session_id, "other");
    assert_eq!(search(&engine, "cafe build").sequence, results.sequence);
}

#[test]
fn saved_search_refreshes_changed_messages_and_drops_removed_targets() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, mut reply, _) = populated(&mut store);
    drop(store);
    let engine = reopen(&dir);
    let original = search(&engine, "user");
    assert_eq!(original.messages[0].message_id, "item-4");
    let mut update = |text: &str| {
        reply.text = text.into();
        let mut state = engine.0.state.lock().unwrap();
        assert!(engine.transition(
            &mut state,
            vec![EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: reply.clone()
            }],
            None,
            true
        ));
    };
    update("Replacing the answer in Ankara’s park");
    let old = search(&engine, "Ankara's").messages.remove(0);
    assert_eq!(old.find_query, "Ankara’s");
    update("An updated message");
    assert!(
        engine
            .find_in_session(SessionFindQuery {
                session_id: old.session_id,
                query: old.find_query,
                start: Some(SessionFindPosition {
                    item_id: old.message_id,
                    occurrence: 0
                }),
                expected_text: Some(old.text_ref),
                offset: 0,
            })
            .is_err()
    );
    assert!(search(&engine, "ankara").messages.is_empty());
    assert_eq!(search(&engine, "updated").messages[0].message_id, "item-5");
    let mut state = engine.0.state.lock().unwrap();
    assert!(engine.transition(
        &mut state,
        vec![EntityUpdate::SessionRemoved {
            session_id: session.clone()
        }],
        None,
        true
    ));
    drop(state);
    assert!(search(&engine, "updated").messages.is_empty());
}

#[test]
fn saved_search_bounds_results_and_recovers_from_a_failed_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, _, _) = populated(&mut store);
    let template = store.summaries().unwrap().remove(0);
    let mut updates = Vec::new();
    for n in 0..36 {
        let id = format!("older-{n}");
        let mut s = template.clone();
        s.id = id.clone();
        s.title = if n < 24 {
            format!("İstanbul {n}")
        } else {
            id.clone()
        };
        let mut t = turn(&id, 0);
        t.id = format!("turn-{id}");
        let mut user = item(&id, &t.id, 0, ItemKind::UserMessage, "İstanbul".into());
        user.id = format!("message-{id}");
        user.created_at_ms = f64::from(n);
        updates.extend([
            EntityUpdate::SessionChanged { session: s },
            EntityUpdate::TurnChanged {
                session_id: id.clone(),
                turn: t,
            },
            EntityUpdate::ItemChanged {
                session_id: id,
                item: user,
            },
        ]);
    }
    store.commit(2, &updates, None).unwrap();
    drop(store);
    let engine = reopen(&dir);
    assert_eq!(search(&engine, "").sessions.len(), 12);
    // A missing cold text part must fail the search, not silently leave
    // the first page of a partially constructed index as the only results.
    let change = |position: i64| {
        let state = engine.0.state.lock().unwrap();
        let db = &state.store.as_ref().unwrap().connection;
        assert_eq!(db.execute("UPDATE paging_text_parts SET start_byte=?1 WHERE position=0 AND text_id IN
            (SELECT id FROM paging_texts WHERE session_id=?2 AND owner_id='item-5' AND field='text')",
            params![position,session]).unwrap(),1);
    };
    change(1);
    assert!(
        engine
            .search_sessions(SessionSearchQuery {
                query: "istanbul".into(),
                active_session_id: None,
                picked_session_id: None
            })
            .is_err()
    );
    change(0);
    let results = search(&engine, "istanbul");
    assert_eq!(results.sessions.len(), 20);
    assert_eq!(results.messages.len(), 10);
    assert_eq!(results.sessions[0].title, "İstanbul 23");
    assert_eq!(
        results.sessions[0].title_matches,
        [SearchRange { start: 0, end: 8 }]
    );
    assert_eq!(results.messages[0].session_id, "older-35");
    assert_eq!(results.messages[0].find_query, "İstanbul");
    assert!(search(&engine, "unmatched").messages.is_empty());

    // A replaced query stops at once, answers nothing and leaves the Sessions
    // it finished in the index, so the next query has less left to read.
    let checks = |engine: &Engine, limit: usize| {
        let checks = std::cell::Cell::new(0);
        let results = engine.search_sessions_until_cancelled(
            SessionSearchQuery {
                query: "istanbul".into(),
                active_session_id: Some("session-1".into()),
                picked_session_id: None,
            },
            &|| {
                checks.set(checks.get() + 1);
                checks.get() > limit
            },
        );
        (checks.get(), results)
    };
    drop(engine);
    let engine = reopen(&dir);
    let (cold, complete) = checks(&engine, usize::MAX);
    drop(engine);
    let engine = reopen(&dir);
    let (stopped, replaced) = checks(&engine, 20);
    assert_eq!(stopped, 21);
    assert!(replaced.is_err());
    let (resumed, results) = checks(&engine, usize::MAX);
    assert_eq!(cold - resumed, 18);
    let (complete, results) = (complete.unwrap(), results.unwrap());
    assert_eq!(results.sessions, complete.sessions);
    // Text revisions carry the epoch of the engine that answered.
    let found = |results: &SessionSearchResults| {
        let messages = results.messages.iter();
        messages.map(|m| m.message_id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(found(&results), found(&complete));
}

#[test]
fn find_cycles_from_the_reading_position_and_tracks_streamed_matches() {
    let (_dir, engine, session, turn_id) = live_engine_fixture();
    let find = |query: &str, start: Option<SessionFindPosition>, offset: i32| {
        engine
            .find_in_session(SessionFindQuery {
                session_id: session.clone(),
                query: query.into(),
                start,
                offset,
                expected_text: None,
            })
            .unwrap()
    };
    let page = find(
        "USER",
        Some(SessionFindPosition {
            item_id: "item-3".into(),
            occurrence: 0,
        }),
        0,
    );
    assert_eq!(page.total_matches, 5);
    let selected = page.target.unwrap();
    assert_eq!(selected.index, 3);
    let first = find("user", Some(selected.position), 2).target.unwrap();
    assert_eq!(first.position.item_id, "item-0");
    let last = find("user", Some(first.position), -1).target.unwrap();
    assert_eq!(last.position.item_id, "item-4");
    // A replaced Find reads no message. The next one still counts them all.
    let replaced = SessionFindQuery {
        session_id: session.clone(),
        query: "🙂a".into(),
        start: None,
        offset: 0,
        expected_text: None,
    };
    let reads = std::cell::Cell::new(0);
    assert!(
        engine
            .find_in_session_until_cancelled(replaced, &|| {
                reads.set(reads.get() + 1);
                reads.get() > 2
            })
            .is_err()
    );
    assert_eq!(reads.get(), 3);
    assert_eq!(find("🙂a", None, 0).total_matches, 40_000);
    assert!(find("work", None, 0).target.is_none());
    let prose = "Café **test**. Café test.\n\nDifferent paragraph.";
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Text { text: prose.into() },
    );
    let live = find("café test", None, 1);
    assert_eq!(live.total_matches, 2);
    let selected = live.target.unwrap();
    assert_eq!(selected.position.occurrence, 1);
    assert_eq!(selected.turn_id, turn_id);
    assert_eq!(find("test. different", None, 0).total_matches, 0);
    assert_eq!(find("cafe", None, 0).total_matches, 0);
    assert!(search(&engine, "different").messages.is_empty());
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Text {
            text: " Café test.".into(),
        },
    );
    let refresh = find("café test", Some(selected.position.clone()), 0);
    assert_eq!(refresh.total_matches, 3);
    let refreshed = refresh.target.unwrap();
    assert_eq!(refreshed.position, selected.position);
    assert_ne!(refreshed.text_ref, selected.text_ref);
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted {
            text: "Now replaced.".into(),
        },
    );
    assert_eq!(find("café test", None, 0).total_matches, 0);
    assert_eq!(find("replaced", None, 0).total_matches, 1);
    assert_eq!(search(&engine, "replaced").messages.len(), 1);
}

fn search_history(dir: &tempfile::TempDir, sessions: u32, first_turns: u32) -> Engine {
    let mut store = HistoryStore::open(dir.path()).unwrap();
    populated(&mut store);
    let template = store.summaries().unwrap().remove(0);
    for number in 0..sessions {
        let mut summary = template.clone();
        let id = format!("migration-session-{number}");
        summary.id = id.clone();
        summary.title = format!("Migration {number}");
        let mut updates = vec![EntityUpdate::SessionChanged { session: summary }];
        let turns = if number == 0 { first_turns } else { 2 };
        for n in 0..turns {
            let mut next = turn(&id, n);
            next.id = format!("{id}-turn-{n}");
            let mut prompt = item(
                &id,
                &next.id,
                n * 2,
                ItemKind::UserMessage,
                format!("Review migration step {n} for schema {number}."),
            );
            prompt.id = format!("{id}-user-{n}");
            prompt.created_at_ms = f64::from(number * 10000 + n);
            let mut answer = item(
                &id,
                &next.id,
                n * 2 + 1,
                ItemKind::AssistantMessage,
                format!(
                    "The **schema** is ready for step {n}.\n\n- Check the transaction.\n- Verify the row count.\n\n```sql\nSELECT count(*) FROM records_{number};\n```"
                ),
            );
            answer.id = format!("{id}-answer-{n}");
            updates.push(EntityUpdate::TurnChanged {
                session_id: id.clone(),
                turn: next,
            });
            for item in [prompt, answer] {
                updates.push(EntityUpdate::ItemChanged {
                    session_id: id.clone(),
                    item,
                });
            }
        }
        store.commit(number + 2, &updates, None).unwrap();
    }
    drop(store);
    reopen(dir)
}

#[test]
fn saved_search_keeps_message_matches_beyond_the_title_limit() {
    let dir = tempfile::tempdir().unwrap();
    let engine = search_history(&dir, 21, 2);
    let titles = engine
        .search_session_titles(SessionSearchQuery {
            query: "migration".into(),
            active_session_id: Some("session-1".into()),
            picked_session_id: None,
        })
        .unwrap();
    assert!(titles.messages.is_empty());
    let results = search(&engine, "migration");
    assert_eq!(titles.sessions, results.sessions);
    assert_eq!(results.sessions.len(), 20);
    assert_eq!(results.messages.len(), 1);
    assert_eq!(results.messages[0].session_id, "migration-session-0");
    assert!(
        results
            .sessions
            .iter()
            .all(|s| s.session_id != results.messages[0].session_id)
    );
}

#[test]
fn saved_search_and_find_follow_rendered_markdown_and_skip_child_requests() {
    use bytebite_code_contracts::{ChildRequestKind, ChildRequestNotice};
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    let (session, mut reply, _) = populated(&mut store);
    reply.text = "First\n**phrase** before![hiddenalt](./image.png)![hiddenalt](C:/work/a.png)![hiddenalt](C:\\work\\a.png)after\n\n![remotealt](https://example.invalid/a) ![remotealt](C://work/a.png) ![remotealt](C:%2F%2Fwork/a.png) ![remotealt](C:/%2fwork/a.png) ![remotealt](C:%2f/work/a.png) [![linkedalt](./a.png)](https://example.invalid)\n\n- parent\n  - nested\n- [x] shipped\n\nlast\\\nline".into();
    let mut request = item(
        &session,
        "turn-0",
        0,
        ItemKind::UserMessage,
        "privatequestion".into(),
    );
    request.sender_session_id = Some("child".into());
    request.child_request = Some(ChildRequestNotice {
        task_title: "Child".into(),
        kind: ChildRequestKind::Question,
    });
    let mut sent = item(
        &session,
        "turn-1",
        1,
        ItemKind::UserMessage,
        "ordinarysender".into(),
    );
    sent.sender_session_id = Some("parent".into());
    store
        .commit(
            2,
            &[request, sent.clone(), reply].map(|item| EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item,
            }),
            None,
        )
        .unwrap();
    drop(store);
    let engine = reopen(&dir);
    let count = |q: &str| {
        engine
            .find_in_session(SessionFindQuery {
                session_id: session.clone(),
                query: q.into(),
                start: None,
                offset: 0,
                expected_text: None,
            })
            .unwrap()
            .total_matches
    };
    for hidden in ["hiddenalt", "privatequestion", "[x]"] {
        assert!(search(&engine, hidden).messages.is_empty());
        assert_eq!(count(hidden), 0);
    }
    assert_eq!(search(&engine, "remotealt").messages.len(), 1);
    assert_eq!(count("remotealt"), 5);
    for visible in ["linkedalt", "first  \tphrase", "ordinarysender"] {
        assert_eq!(search(&engine, visible).messages.len(), 1);
        assert_eq!(count(visible), 1);
    }
    for split in [
        "beforeafter",
        "before after",
        "parentnested",
        "parent nested",
        "last line",
    ] {
        assert_eq!(count(split), 0);
    }
    // A notice can replace a body without changing its text revision.
    assert_eq!(count("ordinarysender"), 1);
    for hidden in [true, false] {
        sent.child_request = hidden.then(|| ChildRequestNotice {
            task_title: "Child".into(),
            kind: ChildRequestKind::Question,
        });
        let update = EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: sent.clone(),
        };
        assert!(engine.transition(
            &mut engine.0.lock_state().unwrap(),
            vec![update],
            None,
            true
        ));
        assert_eq!(count("ordinarysender"), u32::from(!hidden));
    }
}

#[test]
fn saved_search_requires_word_starts_for_short_titles() {
    let dir = tempfile::tempdir().unwrap();
    let engine = search_history(&dir, 1, 2);
    assert_eq!(search(&engine, "mi").sessions[0].title, "Migration 0");
    assert!(search(&engine, "igr").sessions.is_empty());
    assert_eq!(search(&engine, "gration").sessions[0].title, "Migration 0");
    assert_eq!(
        search(&engine, "\"migration 0\"").sessions[0].title,
        "Migration 0"
    );
    let lone_quote = search(&engine, "\"");
    assert_eq!(lone_quote.query, "\"");
    assert!(lone_quote.sessions.is_empty() && lone_quote.messages.is_empty());
}

#[test]
fn saved_search_refreshes_visibility_and_reused_rows_without_rereading_other_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let engine = search_history(&dir, 2, 2);
    let parent_id = "migration-session-0";
    let child_id = "migration-session-1";
    let (mut parent, mut child) = {
        let state = engine.0.lock_state().unwrap();
        (
            state.sessions[parent_id].summary.clone(),
            state.sessions[child_id].summary.clone(),
        )
    };
    child.delegated_by = Some(DelegatedBy {
        parent_session_id: parent_id.into(),
        task_id: "search-child".into(),
    });
    let change = |updates| {
        let mut state = engine.0.lock_state().unwrap();
        assert!(engine.transition(&mut state, updates, None, true));
    };
    change(vec![EntityUpdate::SessionChanged {
        session: child.clone(),
    }]);
    let session_hits = |query| {
        search(&engine, query)
            .messages
            .into_iter()
            .map(|item| item.session_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(session_hits("records_0"), [parent_id]);
    assert!(session_hits("records_1").is_empty());
    {
        let state = engine.0.lock_state().unwrap();
        // This unread text part must not be touched by a visibility-only
        // refresh. A global rebuild would fail even for an unrelated query.
        state
            .store
            .as_ref()
            .unwrap()
            .connection
            .execute(
                "UPDATE paging_text_parts SET start_byte=1 WHERE position=0 AND text_id IN
             (SELECT id FROM paging_texts WHERE owner_id='item-5' AND field='text')",
                [],
            )
            .unwrap();
    }
    parent.archive = Some(SessionArchive {
        archived_at_ms: 10.,
        reason: ArchiveReason::Manual,
    });
    change(vec![EntityUpdate::SessionChanged {
        session: parent.clone(),
    }]);
    assert_eq!(session_hits("records_1"), [child_id]);
    let old = search(&engine, "records_1").messages.remove(0);
    let message_row = |id: &str| -> i64 {
        let state = engine.0.lock_state().unwrap();
        state
            .store
            .as_ref()
            .unwrap()
            .connection
            .query_row("SELECT rowid FROM paging_items WHERE id=?1", [id], |row| {
                row.get(0)
            })
            .unwrap()
    };
    let first_child_row = message_row("migration-session-1-user-0");
    change(vec![EntityUpdate::SessionRemoved {
        session_id: child_id.into(),
    }]);
    let mut next = turn(child_id, 0);
    next.id = "reused-row-turn".into();
    let mut replacement = item(
        child_id,
        &next.id,
        0,
        ItemKind::UserMessage,
        "replacementword".into(),
    );
    replacement.id = "reused-row-message".into();
    change(vec![
        EntityUpdate::SessionChanged { session: child },
        EntityUpdate::TurnChanged {
            session_id: child_id.into(),
            turn: next,
        },
        EntityUpdate::ItemChanged {
            session_id: child_id.into(),
            item: replacement.clone(),
        },
    ]);
    assert_eq!(message_row(&replacement.id), first_child_row);
    assert!(session_hits("records_1").is_empty());
    assert_eq!(session_hits("replacementword"), [child_id]);
    let missing = engine
        .find_in_session(SessionFindQuery {
            session_id: old.session_id,
            query: old.find_query,
            start: Some(SessionFindPosition {
                item_id: old.message_id,
                occurrence: 0,
            }),
            expected_text: Some(old.text_ref),
            offset: 0,
        })
        .unwrap_err();
    assert_eq!(
        missing,
        "The selected message is no longer available. Search again."
    );

    parent.archive = None;
    change(vec![EntityUpdate::SessionChanged {
        session: parent.clone(),
    }]);
    assert_eq!(session_hits("records_0"), [parent_id]);
    // The child is edited while hidden and becomes visible again between
    // two searches. Its latest posting must be indexed when it reappears.
    replacement.text = "hiddenupdate".into();
    change(vec![EntityUpdate::ItemChanged {
        session_id: child_id.into(),
        item: replacement,
    }]);
    parent.archive = Some(SessionArchive {
        archived_at_ms: 20.,
        reason: ArchiveReason::Manual,
    });
    change(vec![EntityUpdate::SessionChanged { session: parent }]);
    assert!(session_hits("replacementword").is_empty());
    assert_eq!(session_hits("hiddenupdate"), [child_id]);

    let mut child = engine.0.lock_state().unwrap().sessions[child_id]
        .summary
        .clone();
    child.archive = Some(SessionArchive {
        archived_at_ms: 30.,
        reason: ArchiveReason::Manual,
    });
    change(vec![EntityUpdate::SessionChanged {
        session: child.clone(),
    }]);
    let mut replacement = item(
        child_id,
        "reused-row-turn",
        0,
        ItemKind::UserMessage,
        "restoredword".into(),
    );
    replacement.id = "reused-row-message".into();
    change(vec![EntityUpdate::ItemChanged {
        session_id: child_id.into(),
        item: replacement,
    }]);
    child.archive = None;
    change(vec![EntityUpdate::SessionChanged { session: child }]);
    assert!(session_hits("hiddenupdate").is_empty());
    assert_eq!(session_hits("restoredword"), [child_id]);
}

#[test]
#[ignore = "manual Session palette and Find timing on synthetic history"]
fn saved_search_cold_and_warm_measurement() {
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let engine = search_history(&dir, 501, 1000);
    // Blank queries isolate the Session catalog (including cold last-write
    // lookups) from the first full-text index build. OS caches are uncontrolled.
    for query in ["", "records_0"] {
        for pass in ["cold", "warm"] {
            let start = Instant::now();
            let results = search(&engine, query);
            eprintln!("palette {query:?} {pass}: {:?}", start.elapsed());
            if query.is_empty() {
                assert_eq!(results.sessions.len(), 12);
            } else {
                assert_eq!(results.messages.len(), 1);
            }
        }
    }
    let id = "migration-session-500";
    let mut summary = engine.0.lock_state().unwrap().sessions[id].summary.clone();
    for pass in ["after archive", "after restore", "after deletion"] {
        {
            let mut state = engine.0.lock_state().unwrap();
            let update = if pass == "after deletion" {
                EntityUpdate::SessionRemoved {
                    session_id: id.into(),
                }
            } else {
                summary.archive = (pass == "after archive").then_some(SessionArchive {
                    archived_at_ms: 1.,
                    reason: ArchiveReason::Manual,
                });
                EntityUpdate::SessionChanged {
                    session: summary.clone(),
                }
            };
            assert!(engine.transition(&mut state, vec![update], None, true));
        }
        let start = Instant::now();
        let results = search(&engine, "records_0");
        eprintln!("palette {pass}: {:?}", start.elapsed());
        assert_eq!(results.messages.len(), 1);
    }
    for (pass, query) in [
        ("cold", "transaction"),
        ("warm", "transaction"),
        ("edited", "transact"),
    ] {
        let start = Instant::now();
        let result = engine
            .find_in_session(SessionFindQuery {
                session_id: "migration-session-0".into(),
                query: query.into(),
                start: None,
                offset: 0,
                expected_text: None,
            })
            .unwrap();
        eprintln!("Find {pass}: {:?}", start.elapsed());
        assert_eq!(result.total_matches, 1000);
    }
}

#[test]
fn a_long_history_is_not_scanned_to_remove_a_session_or_to_find_live_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let store = HistoryStore::open(dir.path()).unwrap();
    let plan = |sql: &str, arguments: &[&str]| -> String {
        let mut statement = store
            .connection
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap();
        statement
            .query_map(rusqlite::params_from_iter(arguments), |row| {
                row.get::<_, String>(3)
            })
            .unwrap()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
            .join("; ")
    };
    for sql in super::history_index::REMOVE_OWNED {
        let plan = plan(sql, &["session"]);
        assert!(!plan.contains("SCAN"), "{sql}: {plan}");
    }
    let live = plan(super::background_task_store::ALL_LIVE, &[]);
    assert!(live.contains("background_tasks_live"), "{live}");
}
