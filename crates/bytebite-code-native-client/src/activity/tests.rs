use super::*;
use bytebite_code_contracts::{
    ArchiveReason, ChildRequests, CommandCatalog, CompactionTrigger, DelegatedBy, MessageQueue,
    ModelSelection, PROFILE_RETIRED_REASON, PROVIDER_REMOVED_REASON, Project, ProviderUpdates,
    QueuedMessage, SessionArchive, SessionLimit, SessionSummary, SessionWorktree,
    SessionWorktreeState, Setting, SettingsSnapshot, Snapshot, TurnStatus, WorkspaceCheckout,
    WorktreeProvenance,
};
use chrono::{Local, TimeZone};
use serde_json::{Value, json};

const MINUTE: f64 = 60_000.0;

fn local_ms(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .expect("local time")
        .timestamp_millis()
}

fn model() -> ModelSelection {
    ModelSelection {
        provider: "Codex".into(),
        model: "example-model".into(),
        effort: None,
        modes: vec![],
    }
}

fn queued() -> QueuedMessage {
    QueuedMessage {
        skills: None,
        background_task_id: None,
        sender_session_id: None,
        delegated_task_ids: None,
        child_request_id: None,
        child_request: None,
        delivery_turn_id: None,
        possible_repeat: None,
        attachments: None,
        work_modes: None,
        id: "q1".into(),
        text: "queued".into(),
        model_selection: model(),
        runtime_mode: "default".into(),
    }
}

fn session(id: &str) -> SessionSummary {
    SessionSummary {
        remote_fork: None,
        side_chat_parent_id: None,
        side_chat_expires_at_ms: None,
        fork: None,
        fork_markers: None,
        earlier_fork_point: None,
        external_origin: None,
        provider_config_home: None,
        next_model_selection: None,
        steerable_turn_id: None,
        steering_unavailable: None,
        latest_steer: None,
        next_work_modes: None,
        queue: MessageQueue {
            entries: Vec::new(),
            paused: false,
            pause_reason: None,
        },
        project_id: Some("app".into()),
        pinned: false,
        unread: false,
        id: id.into(),
        title: id.into(),
        workspace: "/workspace".into(),
        provider: "Codex".into(),
        provider_instance: "default".into(),
        provider_conversation_reference: Some("ref".into()),
        created_at_ms: 1.0,
        last_activity_at_ms: 0.0,
        continuation_unavailable_reason: None,
        latest_turn_status: TurnStatus::Completed,
        latest_turn_started_at_ms: None,
        latest_turn_compaction: None,
        latest_turn_preview: None,
        latest_model_selection: model(),
        pending_requests: 0,
        pending_questions: 0,
        archive: None,
        restored_at_ms: None,
        limit: None,
        worktree: None,
        created_by_session_id: None,
        delegated_by: None,
        child_requests: None,
        archive_wait: None,
        prompt_unsent: false,
        running_delegated_tasks: None,
        subagent_wait: None,
    }
}

fn project(id: &str, position: u32, pinned: bool) -> Project {
    Project {
        id: id.into(),
        name: id.into(),
        root: format!("/workspace/{id}"),
        pinned,
        position,
    }
}

fn snapshot(sessions: Vec<SessionSummary>, projects: Vec<Project>) -> Snapshot {
    Snapshot {
        background_task_sessions: None,
        background_agent_sessions: None,
        provider_updates: ProviderUpdates {
            checks_enabled: false,
            check_state: None,
            entries: Vec::new(),
            manual_commands: Vec::new(),
        },
        provider_profiles: Vec::new(),
        removed_providers: Vec::new(),
        restart_continuations: Vec::new(),
        epoch: "epoch".into(),
        provider_checks: Vec::new(),
        usage_limits: Vec::new(),
        command_catalogs: Vec::<CommandCatalog>::new(),
        projects,
        runtime_recovery_error: None,
        runtime_cleaning: false,
        storage: None,
        sequence: 1,
        sessions,
        draft: None,
    }
}

fn settings(value: Option<Value>) -> SettingsSnapshot {
    SettingsSnapshot {
        sequence: 1,
        settings: value
            .map(|value| {
                vec![Setting {
                    key: "general.sidebar".into(),
                    value,
                }]
            })
            .unwrap_or_default(),
    }
}

fn pairs(result: &[Group]) -> Vec<(&str, Vec<&str>)> {
    result
        .iter()
        .map(|group| {
            (
                group.title.as_str(),
                group.sessions.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

fn ids(result: &[Group]) -> Vec<String> {
    result
        .iter()
        .flat_map(|group| group.sessions.iter().cloned())
        .collect()
}

#[test]
fn ages_wake_at_the_session_boundary_and_change_units() {
    let start = 12_345.25;
    for (now, before, at, after) in [
        (0, "now", 72_346, "1m"),
        (3_600_000, "59m", 3_612_346, "1h"),
        (3_612_346, "1h", 7_212_346, "2h"),
        (86_400_000, "23h", 86_412_346, "1d"),
        (86_412_346, "1d", 172_812_346, "2d"),
    ] {
        assert_eq!(age_with_deadline(start, now), (before.into(), at));
        assert_eq!(age(start, at - 1), before);
        assert_eq!(age(start, at), after);
    }
}

#[test]
fn age_rounds_down_to_minutes_hours_and_days() {
    let now = 1_000_000_000_i64;
    let cases = [
        (0.0, "now"),
        (-59_999.0, "now"),
        (60_000.0, "now"),
        (-60_000.0, "1m"),
        (-3_599_000.0, "59m"),
        (-3_600_000.0, "1h"),
        (-86_399_000.0, "23h"),
        (-86_400_000.0, "1d"),
        (-5.0 * 86_400_000.0, "5d"),
    ];
    for (offset, expected) in cases {
        assert_eq!(age(now as f64 + offset, now), expected);
    }
}

#[test]
fn activity_orders_attention_working_done_and_recent_and_expires_read_done() {
    let now = 1_000_000_000_i64;
    let mut error = session("err");
    error.latest_turn_status = TurnStatus::Failed;
    error.unread = true;
    error.last_activity_at_ms = now as f64 - 5.0 * MINUTE;
    let mut limited = session("limited");
    limited.latest_turn_status = TurnStatus::Failed;
    limited.limit = Some(Box::new(SessionLimit {
        turn_id: "turn".into(),
        resets_at_ms: None,
        auto_resume_at_ms: None,
        obstacle: None,
    }));
    limited.last_activity_at_ms = now as f64 - 40.0 * MINUTE;
    let mut approve = session("approve");
    approve.pending_requests = 2;
    approve.pending_questions = 1;
    approve.last_activity_at_ms = now as f64 - 2.0 * MINUTE;
    let mut question = session("question");
    question.pending_requests = 1;
    question.pending_questions = 1;
    question.last_activity_at_ms = now as f64 - 3.0 * MINUTE;
    let mut held = session("held");
    held.queue.entries.push(queued());
    held.queue.paused = true;
    held.last_activity_at_ms = now as f64;
    let mut working_second = session("working-second");
    working_second.latest_turn_status = TurnStatus::Working;
    working_second.latest_turn_started_at_ms = Some(now as f64 - 4.0 * MINUTE);
    working_second.last_activity_at_ms = now as f64 - 20.0 * MINUTE;
    let mut working_first = session("working-first");
    working_first.latest_turn_status = TurnStatus::Working;
    working_first.latest_turn_started_at_ms = Some(now as f64 - 9.0 * MINUTE);
    working_first.last_activity_at_ms = now as f64;
    let mut done_unread = session("done-unread");
    done_unread.unread = true;
    done_unread.last_activity_at_ms = now as f64 - 10_000.0;
    let mut done_fresh = session("done-fresh");
    done_fresh.last_activity_at_ms = now as f64 - 10_000.0;
    let mut done_gone = session("done-gone");
    done_gone.last_activity_at_ms = now as f64 - 40_000.0;
    let mut tie_a = session("tie-a");
    tie_a.last_activity_at_ms = now as f64 - 2.0 * 60.0 * MINUTE;
    let mut tie_b = session("tie-b");
    tie_b.last_activity_at_ms = tie_a.last_activity_at_ms;
    let mut older = session("older");
    older.last_activity_at_ms = now as f64 - 24.0 * 60.0 * MINUTE;

    let rows = vec![
        held,
        question,
        approve,
        limited,
        error,
        working_first,
        working_second,
        done_unread,
        done_fresh,
        done_gone,
        tie_b,
        tie_a,
        older,
    ];
    let recent_grouping = settings(Some(json!({
        "activityGrouping": {"attention": true, "lastActivity": false}
    })));
    let result = groups(
        &snapshot(rows.clone(), Vec::new()),
        &recent_grouping,
        true,
        now,
    );
    assert_eq!(
        pairs(&result),
        vec![
            (
                "Needs you",
                vec!["err", "limited", "approve", "question", "held"]
            ),
            ("Working", vec!["working-second", "working-first"]),
            ("Done", vec!["done-fresh", "done-unread"]),
            ("Recent", vec!["done-gone", "tie-a", "tie-b", "older"]),
        ]
    );

    // A read Done mark fades 30 seconds after completion; an unread one stays.
    let later = now + 20_000;
    let result = groups(&snapshot(rows, Vec::new()), &recent_grouping, true, later);
    assert_eq!(
        pairs(&result),
        vec![
            (
                "Needs you",
                vec!["err", "limited", "approve", "question", "held"]
            ),
            ("Working", vec!["working-second", "working-first"]),
            ("Done", vec!["done-unread"]),
            (
                "Recent",
                vec!["done-fresh", "done-gone", "tie-a", "tie-b", "older"]
            ),
        ]
    );
}

#[test]
fn activity_lists_child_requests_compactions_background_and_errors_correctly() {
    let now = 1_000_000_000_i64;
    let mut child_request = session("child-request");
    child_request.child_requests = Some(vec![ChildRequests {
        session_id: "child".into(),
        item_id: "item".into(),
        requests: 1,
        questions: 1,
    }]);
    child_request.last_activity_at_ms = now as f64 - MINUTE;
    let mut automatic = session("automatic");
    automatic.latest_turn_status = TurnStatus::Working;
    automatic.latest_turn_compaction = Some(CompactionTrigger::OnReturn);
    automatic.unread = true;
    automatic.last_activity_at_ms = now as f64 - 2.0 * MINUTE;
    let mut manual = session("manual");
    manual.latest_turn_status = TurnStatus::Working;
    manual.latest_turn_compaction = Some(CompactionTrigger::Manual);
    manual.last_activity_at_ms = now as f64 - 3.0 * MINUTE;
    let mut background = session("background");
    background.last_activity_at_ms = now as f64 - 4.0 * MINUTE;
    let mut delegated = session("delegated");
    delegated.running_delegated_tasks = Some(1);
    delegated.last_activity_at_ms = now as f64 - 5.0 * MINUTE;
    let mut broken = session("broken");
    broken.continuation_unavailable_reason = Some("provider gone".into());
    broken.last_activity_at_ms = now as f64 - 6.0 * MINUTE;
    let mut removed = session("removed");
    removed.latest_turn_status = TurnStatus::Failed;
    removed.continuation_unavailable_reason = Some(PROVIDER_REMOVED_REASON.into());
    removed.last_activity_at_ms = now as f64 - 7.0 * MINUTE;
    let mut retired = session("retired");
    retired.continuation_unavailable_reason = Some(PROFILE_RETIRED_REASON.into());
    retired.last_activity_at_ms = now as f64 - 8.0 * MINUTE;
    let mut resumed = session("resumed");
    resumed.queue.entries.push(queued());
    resumed.last_activity_at_ms = now as f64 - 9.0 * MINUTE;

    let mut snap = snapshot(
        vec![
            child_request,
            automatic,
            manual,
            background,
            delegated,
            broken,
            removed,
            retired,
            resumed,
        ],
        Vec::new(),
    );
    snap.background_task_sessions = Some(vec!["background".into()]);
    let grouping = settings(Some(json!({
        "activityGrouping": {"attention": true, "lastActivity": false}
    })));
    let result = groups(&snap, &grouping, true, now);
    assert_eq!(
        pairs(&result),
        vec![
            ("Needs you", vec!["broken", "child-request"]),
            ("Working", vec!["manual", "background", "delegated"]),
            ("Done", vec!["automatic"]),
            ("Recent", vec!["removed", "retired", "resumed"]),
        ]
    );
}

#[test]
fn last_activity_groups_by_local_calendar_day_and_labels() {
    let now = local_ms(2026, 11, 29, 10, 0);
    let rows = [
        ("today", local_ms(2026, 11, 29, 9, 0)),
        ("future", now + 3_600_000),
        ("yesterday", local_ms(2026, 11, 28, 15, 0)),
        ("friday", local_ms(2026, 11, 27, 12, 0)),
        ("old", local_ms(2025, 12, 31, 18, 0)),
    ]
    .into_iter()
    .map(|(id, at)| {
        let mut row = session(id);
        row.latest_turn_status = TurnStatus::Interrupted;
        row.last_activity_at_ms = at as f64;
        row
    })
    .collect();
    let result = groups(&snapshot(rows, Vec::new()), &settings(None), true, now);
    let expected: Vec<(String, String, Vec<String>)> = [
        (
            local_ms(2026, 11, 29, 0, 0),
            "Today",
            vec!["future", "today"],
        ),
        (local_ms(2026, 11, 28, 0, 0), "Yesterday", vec!["yesterday"]),
        (local_ms(2026, 11, 27, 0, 0), "Friday", vec!["friday"]),
        (
            local_ms(2025, 12, 31, 0, 0),
            "December 31, 2025",
            vec!["old"],
        ),
    ]
    .into_iter()
    .map(|(start, title, sessions)| {
        (
            format!("day-{start}"),
            title.to_string(),
            sessions.into_iter().map(String::from).collect(),
        )
    })
    .collect();
    let actual: Vec<(String, String, Vec<String>)> = result
        .iter()
        .map(|group| {
            (
                group.id.clone(),
                group.title.clone(),
                group.sessions.clone(),
            )
        })
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn activity_grouping_reads_general_sidebar_and_legacy_order() {
    assert_eq!(
        sidebar_grouping(&settings(None)),
        ActivityGrouping {
            attention: true,
            last_activity: true
        }
    );
    assert_eq!(
        sidebar_grouping(&settings(Some(json!({"activityOrder": "attention"})))),
        ActivityGrouping {
            attention: true,
            last_activity: false
        }
    );
    assert_eq!(
        sidebar_grouping(&settings(Some(json!({"activityOrder": "last-activity"})))),
        ActivityGrouping {
            attention: false,
            last_activity: true
        }
    );
    assert_eq!(
        sidebar_grouping(&settings(Some(json!({
            "activityOrder": "attention",
            "activityGrouping": {"attention": false}
        })))),
        ActivityGrouping {
            attention: false,
            last_activity: true
        }
    );
    assert_eq!(
        sidebar_grouping(&settings(Some(json!("nonsense")))),
        ActivityGrouping {
            attention: true,
            last_activity: true
        }
    );

    let mut approval = session("approval");
    approval.pending_requests = 1;
    let mut recent = session("recent");
    recent.last_activity_at_ms = MINUTE;
    let legacy = settings(Some(json!({"activityOrder": "attention"})));
    let result = groups(
        &snapshot(vec![approval, recent], Vec::new()),
        &legacy,
        true,
        2 * MINUTE as i64,
    );
    assert_eq!(
        pairs(&result),
        vec![("Needs you", vec!["approval"]), ("Recent", vec!["recent"])]
    );
}

#[test]
fn projects_view_groups_and_listed_session_filtering() {
    let mut archived = session("archived");
    archived.archive = Some(SessionArchive {
        archived_at_ms: 1.0,
        reason: ArchiveReason::Manual,
    });
    let mut side_chat = session("side-chat");
    side_chat.side_chat_parent_id = Some("parent".into());
    let mut child = session("child");
    child.delegated_by = Some(DelegatedBy {
        parent_session_id: "parent".into(),
        task_id: "task".into(),
    });
    let mut parent = session("parent");
    parent.project_id = None;
    parent.created_at_ms = 20.0;
    let mut orphan = session("orphan");
    orphan.project_id = None;
    orphan.created_at_ms = 15.0;
    orphan.delegated_by = Some(DelegatedBy {
        parent_session_id: "archived".into(),
        task_id: "task".into(),
    });
    let mut top = session("top");
    top.pinned = true;
    top.project_id = Some("Folded".into());
    top.created_at_ms = 10.0;
    let mut b = session("b");
    b.project_id = Some("Folded".into());
    b.created_at_ms = 100.0;
    let mut a = session("a");
    a.project_id = Some("Folded".into());
    a.created_at_ms = 100.0;
    let mut open = session("open");
    open.project_id = Some("Open".into());
    open.created_at_ms = 110.0;
    let mut folder_new = session("folder-new");
    folder_new.project_id = None;
    folder_new.created_at_ms = 500.0;
    let mut folder_old = session("folder-old");
    folder_old.project_id = None;
    folder_old.created_at_ms = 5.0;
    let rows = vec![
        archived, side_chat, child, parent, orphan, top, b, a, open, folder_new, folder_old,
    ];

    let result = groups(
        &snapshot(
            rows.clone(),
            vec![
                project("Open", 0, false),
                project("Folded", 1, true),
                project("Empty", 2, false),
            ],
        ),
        &settings(None),
        false,
        1_000_000,
    );
    let actual: Vec<(&str, &str, Option<&str>, Vec<&str>)> = result
        .iter()
        .map(|group| {
            (
                group.id.as_str(),
                group.title.as_str(),
                group.project_id.as_deref(),
                group.sessions.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        actual,
        vec![
            ("pinned", "Pinned", None, vec!["top"]),
            ("Folded", "Folded", Some("Folded"), vec!["a", "b"]),
            ("Open", "Open", Some("Open"), vec!["open"]),
            ("Empty", "Empty", Some("Empty"), vec![]),
            (
                "recents",
                "Recents",
                None,
                vec!["folder-new", "parent", "orphan", "folder-old"]
            ),
        ]
    );

    // Activity lists the same visible Sessions, pinned and projectless included,
    // but not archived ones, side chats or children of an active parent.
    let grouping = settings(Some(json!({
        "activityGrouping": {"attention": false, "lastActivity": false}
    })));
    let result = groups(&snapshot(rows, Vec::new()), &grouping, true, 1_000_000);
    assert_eq!(
        ids(&result),
        vec![
            "a",
            "b",
            "folder-new",
            "folder-old",
            "open",
            "orphan",
            "parent",
            "top"
        ]
    );

    let empty = groups(
        &snapshot(Vec::new(), vec![project("Open", 0, false)]),
        &settings(None),
        false,
        1_000_000,
    );
    assert_eq!(pairs(&empty), vec![("Open", vec![]), ("Recents", vec![])]);
}

#[test]
fn project_rows_keep_snapshot_indices_when_another_project_is_added() {
    fn rows(snap: &Snapshot) -> Vec<Vec<(usize, &str)>> {
        project_rows(snap)
            .into_iter()
            .map(|group| {
                group
                    .sessions
                    .into_iter()
                    .map(|row| (row.index, row.session.id.as_str()))
                    .collect()
            })
            .collect()
    }

    let mut child = session("child");
    child.delegated_by = Some(DelegatedBy {
        parent_session_id: "parent".into(),
        task_id: "task".into(),
    });
    let mut other = session("other");
    other.project_id = Some("tools".into());
    let mut snap = snapshot(
        vec![child, session("parent"), other, session("first")],
        vec![project("app", 0, false)],
    );

    // The child is hidden and equal creation times put "first" before "parent".
    let app = vec![(3, "first"), (1, "parent")];
    assert_eq!(rows(&snap), vec![app.clone(), vec![]]);

    snap.projects.push(project("tools", 1, true));
    assert_eq!(rows(&snap), vec![vec![(2, "other")], app, vec![]]);
}

fn linked_worktree() -> Box<SessionWorktree> {
    Box::new(SessionWorktree {
        path: "/work/tree".into(),
        name: "tree".into(),
        common_dir: "/work/.git".into(),
        subfolder: String::new(),
        checkout_folder: "/work".into(),
        provenance: WorktreeProvenance::Reused,
        state: SessionWorktreeState::Ready,
    })
}

#[test]
fn filters_apply_to_membership_and_periods_start_at_local_midnight() {
    let now = local_ms(2026, 11, 29, 10, 0);
    let today_start = local_ms(2026, 11, 29, 0, 0);
    let mut attention = session("attention");
    attention.pending_requests = 1;
    attention.last_activity_at_ms = now as f64;
    let mut working = session("working");
    working.latest_turn_status = TurnStatus::Working;
    working.provider = "Claude".into();
    working.last_activity_at_ms = now as f64;
    let mut done_unread = session("done-unread");
    done_unread.unread = true;
    done_unread.project_id = None;
    done_unread.last_activity_at_ms = now as f64;
    let mut read_done_old = session("read-done-old");
    read_done_old.last_activity_at_ms = (now - 40_000) as f64;
    let mut read_done_fresh = session("read-done-fresh");
    read_done_fresh.last_activity_at_ms = (now - 10_000) as f64;
    let mut worked = session("worked");
    worked.project_id = Some("other".into());
    worked.worktree = Some(linked_worktree());
    worked.last_activity_at_ms = local_ms(2026, 11, 20, 12, 0) as f64;

    let snap = snapshot(
        vec![
            attention,
            working,
            done_unread,
            read_done_old,
            read_done_fresh,
            worked,
        ],
        vec![project("app", 0, false)],
    );
    let grouping = settings(Some(json!({
        "activityGrouping": {"attention": false, "lastActivity": false}
    })));
    let filtered = |filters: ActivityFilters| groups_with_filters(&snap, &grouping, now, &filters);
    let members = |filters: ActivityFilters| ids(&filtered(filters));

    let date_week = ActivityFilters {
        date: vec!["week".into()],
        ..Default::default()
    };
    let date_today = ActivityFilters {
        date: vec!["today".into()],
        ..Default::default()
    };
    let date_month = ActivityFilters {
        date: vec!["month".into()],
        ..Default::default()
    };
    let today_ids = vec![
        "working",
        "done-unread",
        "read-done-fresh",
        "attention",
        "read-done-old",
    ];

    let f = ActivityFilters {
        status: vec!["attention".into()],
        ..Default::default()
    };
    assert_eq!(members(f), vec!["attention"]);
    let f = ActivityFilters {
        status: vec!["working".into()],
        ..Default::default()
    };
    assert_eq!(members(f), vec!["working"]);
    let f = ActivityFilters {
        status: vec!["done".into()],
        ..Default::default()
    };
    assert_eq!(
        pairs(&filtered(f)),
        vec![("Done", vec!["done-unread", "read-done-fresh"])],
        "a read Done mark past its 30 seconds is Idle, not Done"
    );
    let f = ActivityFilters {
        status: vec!["idle".into()],
        ..Default::default()
    };
    assert_eq!(members(f), vec!["read-done-old", "worked"]);
    let f = ActivityFilters {
        project: vec!["none".into()],
        ..Default::default()
    };
    assert_eq!(members(f), vec!["done-unread"]);
    let mut f = ActivityFilters {
        project: vec!["app".into()],
        ..Default::default()
    };
    let app_ids = vec!["working", "read-done-fresh", "attention", "read-done-old"];
    assert_eq!(members(f.clone()), app_ids);
    f.project = vec![r#"["local","app"]"#.into()];
    assert_eq!(members(f), app_ids);
    let f = ActivityFilters {
        provider: vec!["Claude".into()],
        ..Default::default()
    };
    assert_eq!(members(f), vec!["working"]);
    let f = ActivityFilters {
        read: vec!["unread".into()],
        ..Default::default()
    };
    assert_eq!(members(f), vec!["done-unread"]);
    let f = ActivityFilters {
        worktree: vec!["linked".into()],
        ..Default::default()
    };
    assert_eq!(members(f), vec!["worked"]);
    let f = ActivityFilters {
        worktree: vec!["plain".into()],
        ..Default::default()
    };
    assert_eq!(members(f), today_ids);
    assert_eq!(
        members(date_week),
        today_ids,
        "worked is older than six days"
    );
    assert_eq!(members(date_today), today_ids);
    let mut month_ids = today_ids.clone();
    month_ids.push("worked");
    assert_eq!(members(date_month), month_ids);
    let combined = ActivityFilters {
        provider: vec!["Codex".into()],
        read: vec!["unread".into()],
        project: vec!["none".into()],
        ..Default::default()
    };
    assert_eq!(members(combined), vec!["done-unread"]);
    let none = ActivityFilters {
        provider: vec!["Antigravity".into()],
        ..Default::default()
    };
    assert!(filtered(none).is_empty());

    assert_eq!(
        ActivityFilters {
            date: vec!["week".into()],
            ..ActivityFilters::default()
        }
        .period_start_ms(today_start),
        local_ms(2026, 11, 23, 0, 0) as f64
    );
    assert_eq!(
        ActivityFilters {
            date: vec!["month".into()],
            ..ActivityFilters::default()
        }
        .period_start_ms(today_start),
        local_ms(2026, 10, 31, 0, 0) as f64
    );
    assert_eq!(
        ActivityFilters::default().period_start_ms(today_start),
        f64::NEG_INFINITY
    );

    assert!(ActivityFilters::from_storage_json("{").is_empty());
    let restored = ActivityFilters::from_storage_json(
        r#"{"filters":{"status":["working","done"],"provider":["Claude",""],"date":["bogus"],"read":[],"project":["none"]}}"#,
    );
    assert_eq!(restored.status, vec!["working", "done"]);
    assert!(restored.provider.is_empty());
    assert!(restored.date.is_empty());
    assert!(restored.read.is_empty());
    assert_eq!(restored.project, vec!["none"]);
}

#[test]
fn merged_activity_keeps_duplicate_ids_distinct_and_sorts_across_computers() {
    let mut local = session("same");
    local.pending_requests = 1;
    local.last_activity_at_ms = 10.;
    let mut remote = local.clone();
    remote.last_activity_at_ms = 20.;
    let local = snapshot(vec![local], vec![]);
    let mut remote = snapshot(vec![remote], vec![]);
    remote.epoch = "second".into();
    let reads = state::ReadTimes::default();
    let inputs = [("local", &local, &reads), ("grant", &remote, &reads)];
    let project = json!(["grant", "app"]).to_string();
    let cases = [
        (ActivityFilters::default(), vec![1, 0], 0),
        (
            ActivityFilters {
                environment: vec!["grant".into()],
                ..Default::default()
            },
            vec![1],
            1,
        ),
        (
            ActivityFilters {
                environment: vec!["grant".into(), "local".into()],
                project: vec![project],
                ..Default::default()
            },
            vec![1],
            1,
        ),
        (
            ActivityFilters {
                project: vec!["app".into()],
                ..Default::default()
            },
            vec![0],
            1,
        ),
        (
            ActivityFilters {
                environment: vec!["gone".into()],
                ..Default::default()
            },
            vec![],
            2,
        ),
    ];
    for (filters, expected, attention) in cases {
        let (groups, hidden, _) = merged(inputs, ActivityGrouping::default(), 100, &filters, None);
        let rows: Vec<_> = groups
            .iter()
            .flat_map(|g| &g.sessions)
            .map(|r| r.source)
            .collect();
        assert_eq!(rows, expected);
        assert_eq!(hidden, attention);
    }
    let unread = ActivityFilters {
        read: vec!["unread".into()],
        ..Default::default()
    };
    let (groups, hidden, _) = merged(
        inputs,
        ActivityGrouping::default(),
        100,
        &unread,
        Some(("local", "same")),
    );
    assert_eq!(hidden, 1);
    assert_eq!(groups[0].sessions.len(), 1);
    assert_eq!(groups[0].sessions[0].source, 0);
}

#[test]
fn local_checkout_overrides_session_worktrees_without_affecting_a_peer_at_the_same_path() {
    let mut request = session("request");
    request.pending_requests = 1;
    let mut former = session("former");
    former.pending_requests = 1;
    former.workspace = "/work/tree".into();
    former.worktree = Some(linked_worktree());
    let shared = snapshot(vec![request, former, session("finished")], vec![]);
    let reads = state::ReadTimes::default();
    let inputs = [("mobile", &shared, &reads), ("local", &shared, &reads)];
    let grouping = ActivityGrouping {
        attention: true,
        last_activity: false,
    };
    let filters = ActivityFilters {
        worktree: vec!["linked".into()],
        status: vec!["attention".into(), "idle".into()],
        ..Default::default()
    };
    let checkout = |is_worktree| WorkspaceCheckout {
        label: "main".into(),
        is_worktree,
        detached: false,
    };
    let local = std::collections::HashMap::from([
        ("/workspace".into(), checkout(true)),
        ("/work/tree".into(), checkout(false)),
    ]);
    let (groups, hidden, at) =
        merged_with_checkouts(inputs, grouping, 29_999, &filters, None, &local);
    let visible: Vec<_> = groups
        .iter()
        .flat_map(|group| &group.sessions)
        .map(|row| (row.source, row.session.id.as_str()))
        .collect();
    assert_eq!(visible, [(0, "former"), (1, "request")]);
    assert_eq!((hidden, at), (2, 30_000));
    let (groups, _, at) = merged_with_checkouts(inputs, grouping, 30_000, &filters, None, &local);
    assert_eq!(groups[1].sessions.len(), 1);
    assert_eq!(groups[1].sessions[0].source, 1);
    assert_eq!(groups[1].sessions[0].session.id, "finished");
    assert_eq!(at, i64::MAX);
}

#[test]
fn late_reads_keep_marks_and_schedule_filtered_idle_rows_per_computer() {
    let grouping = ActivityGrouping {
        attention: true,
        last_activity: false,
    };
    let idle = ActivityFilters {
        status: vec!["idle".into()],
        ..Default::default()
    };
    for (turn, label) in [
        (TurnStatus::Completed, "done"),
        (TurnStatus::Failed, "failed"),
    ] {
        let mut row = session("same");
        row.latest_turn_status = turn;
        let mut unread = row.clone();
        unread.unread = true;
        let mut local = state::ReadTimes::default();
        local.changed(&unread, &row, 90_000);
        local.changed(&row, &row, 100_000);
        let before = snapshot(vec![unread], vec![]);
        let after = snapshot(vec![row], vec![]);
        let mut other = state::ReadTimes::default();
        other.reconcile(&before, &after, 95_000);
        let inputs = [("local", &after, &local), ("grant", &after, &other)];
        let status = ActivityFilters {
            status: vec![label.into()],
            ..Default::default()
        };
        let (groups, hidden, at) = merged(inputs, grouping, 119_999, &status, None);
        assert_eq!(groups[0].sessions.len(), 2);
        assert_eq!(
            groups[0].id,
            if label == "done" { "done" } else { "recent" }
        );
        assert_eq!((hidden, at), (0, 120_000));
        let (groups, _, at) = merged(inputs, grouping, 119_999, &idle, None);
        assert!(groups.is_empty());
        assert_eq!(at, 120_000);
        let (groups, _, at) = merged(inputs, grouping, 120_000, &idle, None);
        assert_eq!(groups[0].sessions.len(), 1);
        assert_eq!(groups[0].sessions[0].source, 0);
        assert_eq!(at, 125_000);
        let (groups, _, at) = merged(inputs, grouping, 125_000, &idle, None);
        assert_eq!(groups[0].sessions.len(), 2);
        assert_eq!(at, i64::MAX);

        let mut replacement = after.clone();
        replacement.epoch = "other".into();
        other.reconcile(&after, &replacement, 110_000);
        let (groups, _, at) = merged(
            [("grant", &replacement, &other)],
            grouping,
            110_000,
            &idle,
            None,
        );
        assert_eq!(groups[0].sessions.len(), 1);
        assert_eq!(at, i64::MAX);
    }
}

#[test]
fn project_sort_tracks_turn_boundaries_and_is_scoped_to_the_computer() {
    let mut work = session("work");
    work.created_at_ms = 30.;
    work.latest_turn_started_at_ms = Some(5.);
    work.latest_turn_status = TurnStatus::Working;
    work.last_activity_at_ms = 99.;
    work.title = "Task 10".into();
    let mut done = session("done");
    done.created_at_ms = 10.;
    done.last_activity_at_ms = 20.;
    done.title = "task 2".into();
    let mut tie = session("tie");
    tie.created_at_ms = 20.;
    tie.last_activity_at_ms = 20.;
    tie.title = "Tásk 02".into();
    let mut snap = snapshot(vec![work, done, tie], vec![project("app", 0, false)]);
    let mut sidebar =
        json!({"view":"projects","cards":{"layout":"reply"},"projectSort":{"app":"unknown"}});
    let remote = project_sort_key("app", Some("laptop"));
    ProjectSort::Activity.set(&mut sidebar, &remote);
    assert_eq!(sidebar["projectSort"], json!({"laptop/app":"activity"}));
    let order = |snap: &Snapshot, sidebar: &Value, peer: Option<&str>| {
        sorted_project_rows(snap, Some(sidebar), peer)[0]
            .sessions
            .iter()
            .map(|r| r.index)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&snap, &sidebar, None), [0, 2, 1]);
    assert_eq!(order(&snap, &sidebar, Some("laptop")), [2, 1, 0]);
    snap.sessions[0].latest_turn_status = TurnStatus::Stopping;
    snap.sessions[0].last_activity_at_ms = 1000.;
    assert_eq!(order(&snap, &sidebar, Some("laptop")), [2, 1, 0]);
    snap.sessions[0].latest_turn_status = TurnStatus::Completed;
    assert_eq!(order(&snap, &sidebar, Some("laptop")), [0, 2, 1]);
    ProjectSort::Name.set(&mut sidebar, "app");
    assert_eq!(order(&snap, &sidebar, None), [2, 1, 0]);
    assert_eq!(order(&snap, &sidebar, Some("laptop")), [0, 2, 1]);
    ProjectSort::Created.set(&mut sidebar, "app");
    assert_eq!(sidebar["projectSort"], json!({"laptop/app":"activity"}));
    ProjectSort::Created.set(&mut sidebar, &remote);
    assert_eq!(
        sidebar,
        json!({"view":"projects","cards":{"layout":"reply"}})
    );
}

#[test]
fn project_orders_leave_pinned_recents_and_other_projects_in_creation_order() {
    let mut sessions = Vec::new();
    for (suffix, created) in [("a", 1.), ("z", 2.)] {
        for prefix in ["app", "other", "pinned", "recent"] {
            let mut row = session(&format!("{prefix}-{suffix}"));
            row.created_at_ms = created;
            row.pinned = prefix == "pinned";
            match prefix {
                "other" => row.project_id = Some("other".into()),
                "recent" => row.project_id = None,
                _ => {}
            }
            sessions.push(row);
        }
    }
    let snap = snapshot(
        sessions,
        vec![project("app", 0, false), project("other", 1, false)],
    );
    let prefs = settings(Some(
        json!({"projectSort":{"app":"name","other":"invalid","recents":"name","pinned":"name"}}),
    ));
    let result = groups(&snap, &prefs, false, 0);
    assert_eq!(result[0].sessions, ["pinned-z", "pinned-a"]);
    assert_eq!(result[1].sessions, ["app-a", "app-z"]);
    assert_eq!(result[2].sessions, ["other-z", "other-a"]);
    assert_eq!(result[3].sessions, ["recent-z", "recent-a"]);
}
