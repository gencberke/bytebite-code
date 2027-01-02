use super::*;

fn model() -> Model {
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(
        root.path().to_owned(),
        std::sync::Arc::new(bytebite_code_codex::CodexProvider::new(
            root.path().join("unused"),
        )),
    );
    subscribe(&engine).unwrap().0
}

fn row() -> SessionSummary {
    serde_json::from_value(serde_json::json!({
        "id":"one","title":"Current","workspace":"first","provider":"test","providerInstance":"test",
        "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
        "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
    })).unwrap()
}

fn summary(sequence: u32, session: SessionSummary) -> EngineEvent {
    EngineEvent {
        sequence,
        update: EngineUpdate::SessionChanged { session },
    }
}

#[tokio::test]
async fn settlement_uses_the_preceding_summary_in_the_batch_only_once() {
    let mut model = model();
    let mut batch = Changes::default();
    let first = summary(1, row());
    let change = model.change(&first);
    assert!(change.appeared && !change.settled && !change.moved);
    batch.record(change);
    model.apply(first);
    let mut done = row();
    done.latest_turn_status = TurnStatus::Completed;
    done.workspace = "second".into();
    let second = summary(2, done.clone());
    let change = model.change(&second);
    assert!(change.settled && change.moved && !change.appeared);
    batch.record(change);
    model.apply(second);
    assert!(batch.archive && batch.membership && batch.summaries);
    assert_eq!(batch.workspaces, HashSet::from(["second".to_owned()]));
    let repeated = summary(3, done);
    let change = model.change(&repeated);
    assert!(!change.settled && !change.moved);
    let mut next = Changes::default();
    next.record(change);
    assert!(next.workspaces.is_empty() && !next.membership);
}

#[tokio::test]
async fn restoration_and_removal_preserve_archive_and_membership_facts() {
    let mut model = model();
    let mut archived = row();
    archived.archive = Some(SessionArchive {
        archived_at_ms: 1.,
        reason: ArchiveReason::Manual,
    });
    model.apply(summary(1, archived));
    let restored = summary(2, row());
    let change = model.change(&restored);
    assert!(change.restored && !change.appeared);
    let mut batch = Changes::default();
    batch.record(change);
    assert!(batch.membership && !batch.archive);
    model.apply(restored);
    for (index, update) in [
        EngineUpdate::SessionArchived {
            session_id: "one".into(),
        },
        EngineUpdate::SessionRemoved {
            session_id: "one".into(),
        },
    ]
    .into_iter()
    .enumerate()
    {
        let event = EngineEvent {
            sequence: 3 + index as u32,
            update,
        };
        let change = model.change(&event);
        assert_eq!(change.session, Some("one"));
        assert_eq!((change.archived, change.removed), (index == 0, index == 1));
        let mut changes = Changes::default();
        changes.record(change);
        assert!(changes.archive && changes.membership && changes.summaries);
        model.apply(event);
        assert!(model.session("one").is_none());
    }
}

#[tokio::test]
async fn a_changed_project_reaches_the_pages_that_read_its_files() {
    let model = model();
    let event = EngineEvent {
        sequence: 1,
        update: EngineUpdate::ProjectRemoved {
            project_id: "app".into(),
        },
    };
    let mut batch = Changes::default();
    batch.record(model.change(&event));
    assert!(batch.summaries && batch.configuration);
}

/// What one event would draw again, and whether the lists are grouped again.
fn drawn(model: &mut Model, update: EngineUpdate) -> (Drawn, bool) {
    let event = EngineEvent {
        sequence: model.snapshot.sequence + 1,
        update,
    };
    let mut batch = Changes::default();
    batch.record(model.change(&event));
    model.apply(event);
    (batch.drawn, batch.summaries)
}

fn changed(session: SessionSummary) -> EngineUpdate {
    EngineUpdate::SessionChanged { session }
}

#[tokio::test]
async fn a_session_at_work_that_only_says_more_moves_its_line() {
    let mut model = model();
    let now = chrono::Utc::now().timestamp_millis() as f64;
    let mut session = row();
    session.last_activity_at_ms = now - 600_000.;
    assert!(drawn(&mut model, changed(session.clone())).0.window);

    // Only the first activity of a day can pass a date filter.
    let days_ago = now - 3. * 86_400_000.;
    model.snapshot.sessions[0].last_activity_at_ms = days_ago;
    assert!(drawn(&mut model, changed(session.clone())).0.days);

    session.last_activity_at_ms = now;
    let (moved, grouped) = drawn(&mut model, changed(session.clone()));
    assert!(!moved.window && !grouped && moved.lines && moved.ages && moved.previews.is_empty());
    session.last_activity_at_ms = now + 1.;
    session.latest_turn_preview = Some("One".into());
    let (moved, grouped) = drawn(&mut model, changed(session.clone()));
    assert!(!moved.window && !grouped && moved.previews.contains("one") && !moved.ages);
    let (moved, grouped) = drawn(
        &mut model,
        EngineUpdate::SessionPreviewChanged {
            session_id: "one".into(),
            preview: Some("One more".into()),
            last_activity_at_ms: None,
        },
    );
    assert!(
        !moved.window && !grouped && moved.previews.contains("one") && !moved.ages && !moved.days
    );
    // Live work says it goes on without repeating the summary.
    model.snapshot.sessions[0].last_activity_at_ms = now - 600_000.;
    let progress = |at| EngineUpdate::SessionPreviewChanged {
        session_id: "one".into(),
        preview: Some("One more".into()),
        last_activity_at_ms: Some(at),
    };
    let (moved, grouped) = drawn(&mut model, progress(now + 1.));
    assert!(!moved.window && !grouped && moved.ages && moved.places && moved.previews.is_empty());
    assert_eq!(model.session("one").unwrap().last_activity_at_ms, now + 1.);

    // Each of these moves a mark, a row or a control somewhere.
    session.latest_turn_preview = Some("One more".into());
    session.pending_requests = 1;
    assert!(drawn(&mut model, changed(session.clone())).0.window);
    session.title = "Renamed".into();
    assert!(drawn(&mut model, changed(session.clone())).1);
    session.latest_turn_status = TurnStatus::Completed;
    session.pending_requests = 0;
    assert!(drawn(&mut model, changed(session.clone())).0.window);
    // The activity of a settled Session decides when its mark fades.
    session.last_activity_at_ms = now + 2.;
    assert!(drawn(&mut model, changed(session)).0.window);
    let (moved, grouped) = drawn(&mut model, progress(now + 3.));
    assert!(moved.window && grouped);
}

#[tokio::test]
async fn a_finished_reply_survives_a_command_until_read_but_an_agent_stays_working() {
    let mut model = model();
    let mut session = row();
    let tasks = |agents| EngineUpdate::SessionControlChanged {
        session_id: "one".into(),
        runtime_present: true,
        has_background_agents: Some(agents),
        has_background_tasks: Some(true),
        waiting_for_background_tasks: None,
    };
    let mark = |m: &Model| session_state(m.session("one").unwrap(), m.background_work("one"));
    drawn(&mut model, changed(session.clone()));
    assert!(drawn(&mut model, tasks(false)).1);
    assert_eq!(mark(&model), SessionState::Working);
    session.latest_turn_status = TurnStatus::Completed;
    session.unread = true;
    drawn(&mut model, changed(session.clone()));
    assert_eq!(mark(&model), SessionState::Done);
    assert!(drawn(&mut model, tasks(true)).1);
    assert_eq!(mark(&model), SessionState::Working);
    assert!(drawn(&mut model, tasks(false)).1);
    assert_eq!(mark(&model), SessionState::Done);
    session.unread = false;
    assert!(drawn(&mut model, changed(session)).1);
    assert_eq!(mark(&model), SessionState::Background);
    assert!(!drawn(&mut model, tasks(false)).1);
}

#[tokio::test]
async fn background_work_of_a_settled_session_leaves_the_rows_where_they_are() {
    let mut model = model();
    let now = chrono::Utc::now().timestamp_millis() as f64;
    let mut session = row();
    session.latest_turn_status = TurnStatus::Completed;
    session.latest_turn_started_at_ms = Some(now - 60_000.);
    session.last_activity_at_ms = now;
    drawn(&mut model, changed(session.clone()));
    let tasks = |tasks| EngineUpdate::SessionControlChanged {
        session_id: "one".into(),
        runtime_present: true,
        has_background_agents: None,
        has_background_tasks: Some(tasks),
        waiting_for_background_tasks: None,
    };
    assert!(drawn(&mut model, tasks(true)).1);
    let progress = |at| EngineUpdate::SessionPreviewChanged {
        session_id: "one".into(),
        preview: None,
        last_activity_at_ms: Some(at),
    };
    let still = |(moved, grouped): (Drawn, bool)| {
        moved.lines
            && !(moved.window
                || grouped
                || moved.places
                || moved.ages
                || !moved.previews.is_empty())
    };
    assert!(still(drawn(&mut model, progress(now + 1.))));
    session.last_activity_at_ms = now + 2.;
    assert!(still(drawn(&mut model, changed(session.clone()))));
    // The mark of a delegated task holds just the same.
    session.running_delegated_tasks = Some(1);
    assert!(drawn(&mut model, changed(session.clone())).1);
    assert!(drawn(&mut model, tasks(false)).1);
    assert!(still(drawn(&mut model, progress(now + 3.))));

    // A row that waits is ordered by its activity.
    session.last_activity_at_ms = now + 3.;
    session.pending_requests = 1;
    assert!(drawn(&mut model, changed(session.clone())).1);
    let (moved, grouped) = drawn(&mut model, progress(now + 4.));
    assert!(moved.places && !moved.window && !grouped);
    // With the work gone, the time decides when the mark fades.
    session.last_activity_at_ms = now + 4.;
    session.pending_requests = 0;
    session.running_delegated_tasks = None;
    assert!(drawn(&mut model, changed(session)).1);
    assert!(drawn(&mut model, progress(now + 5.)).1);
}

#[tokio::test]
async fn history_reaches_its_own_session_and_an_unknown_kind_the_window() {
    let mut model = model();
    drawn(&mut model, changed(row()));
    let control = |tasks| EngineUpdate::SessionControlChanged {
        session_id: "one".into(),
        runtime_present: true,
        has_background_agents: None,
        has_background_tasks: tasks,
        waiting_for_background_tasks: None,
    };
    let (own, grouped) = drawn(&mut model, control(None));
    assert!(!own.window && !grouped && own.sessions.contains("one"));
    // The rows and tabs mark a Session with background work.
    assert!(drawn(&mut model, control(Some(true))).0.window);
    let (own, grouped) = drawn(&mut model, control(Some(true)));
    assert!(!own.window && !grouped && own.sessions.contains("one"));
    assert!(drawn(&mut model, control(Some(false))).1);
    assert!(
        drawn(
            &mut model,
            EngineUpdate::RuntimeRecoveryChanged { error: None }
        )
        .0
        .window
    );
}

#[tokio::test]
async fn a_repeated_lookup_finds_its_session_after_the_list_moved() {
    let mut model = model();
    for (sequence, id) in [(1, "one"), (2, "two"), (3, "three")] {
        let mut session = row();
        session.id = id.into();
        model.apply(summary(sequence, session));
    }
    for id in ["three", "three", "two"] {
        assert_eq!(model.session(id).unwrap().id, id);
    }
    model.apply(EngineEvent {
        sequence: 4,
        update: EngineUpdate::SessionRemoved {
            session_id: "one".into(),
        },
    });
    assert_eq!(model.session("two").unwrap().id, "two");
    assert_eq!(model.session("three").unwrap().id, "three");
    assert!(model.session("one").is_none());
}
