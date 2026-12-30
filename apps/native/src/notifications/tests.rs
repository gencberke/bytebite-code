//! Exercise the committed event boundary without a notification service.
use super::*;
use bytebite_code_contracts::Setting;
use serde_json::json;

fn summary(id: &str, status: &str) -> SessionSummary {
    serde_json::from_value(json!({
        "id":id, "title":"Release notes", "workspace":"/workspace", "provider":"local",
        "providerInstance":"local", "createdAtMs":1, "lastActivityAtMs":10,
        "latestTurnStatus":status, "pendingRequests":0,
        "latestModelSelection":{"provider":"local","model":"model"}
    }))
    .unwrap()
}

fn text() -> Value {
    json!({"preview":"private","complete":true,"byteLength":"7","textRef":{"id":"text","revision":"1"}})
}

fn settled(status: &str, at: u32) -> EngineUpdate {
    serde_json::from_value(json!({
        "kind":"turnChanged", "sessionId":"s", "turn":{
            "id":"turn", "sessionId":"s", "position":1, "origin":"provider",
            "status":status,"startedAtMs":1,"settledAtMs":at,
            "modelProvider":text(),"modelId":text(),"runtimeMode":text(),
            "itemCount":0,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false
        }
    }))
    .unwrap()
}

fn request(id: &str) -> EngineUpdate {
    serde_json::from_value(json!({
        "kind":"requestChanged","sessionId":"s",
        "request":{"id":id,"turnId":"turn","providerReference":"provider","title":"private",
            "subject":"private","isCommand":false,"reason":"private","scope":"private","details":"private",
            "options":[],"status":"pending","responseSubmitted":false,"uncertain":false},
        "history":{"id":id,"turnId":"turn","position":1,"status":"pending","isQuestion":false,
            "hasSelectedOption":false,"responseSubmitted":false,"uncertain":false,"title":text(),
            "subject":text(),"questionCount":0,"hasAnswers":false}
    })).unwrap()
}

#[test]
fn snapshot_suppresses_old_settlements_but_a_resumed_turn_can_finish_again() {
    let mut observer = observe::Observer::snapshot(&[summary("s", "completed")]);
    assert!(observer.event(&settled("completed", 10)).is_none());
    let note = observer.event(&settled("completed", 11)).unwrap();
    assert_eq!(note.title, "Session completed");
    assert_eq!(note.body, "Release notes");
    assert!(observer.event(&settled("completed", 11)).is_none());
    assert!(observer.event(&settled("completed", 12)).is_some());
    assert!(observer.event(&settled("completed", 11)).is_none());
}

#[test]
fn stopping_at_reconnect_and_automatic_compaction_are_silent_but_failure_is_not() {
    for status in ["stopping", "working"] {
        let mut observer = observe::Observer::snapshot(&[summary("s", status)]);
        let mut event = settled("completed", 11);
        if status == "working"
            && let EngineUpdate::TurnChanged { turn, .. } = &mut event
        {
            turn.compaction = Some(bytebite_code_contracts::CompactionTrigger::OnReturn);
        }
        assert!(observer.event(&event).is_none());
        assert!(
            observer
                .event(&EngineUpdate::SessionChanged {
                    session: summary("s", "completed")
                })
                .is_none()
        );
        assert!(observer.event(&settled("failed", 12)).is_none());
        assert_eq!(
            observer
                .event(&EngineUpdate::SessionChanged {
                    session: summary("s", "failed")
                })
                .unwrap()
                .kind,
            Kind::Failure
        );
    }
}

#[test]
fn a_child_request_opens_its_parent_once_without_exposing_the_request() {
    let mut child = summary("s", "working");
    child.delegated_by = Some(bytebite_code_contracts::DelegatedBy {
        parent_session_id: "parent".into(),
        task_id: "task".into(),
    });
    let mut observer = observe::Observer::snapshot(&[child, summary("parent", "working")]);
    let pending = request("new");
    let note = observer.event(&pending).unwrap();
    assert_eq!(note.session_id, "parent");
    assert_eq!(note.body, "Release notes");
    assert_eq!(note.title, "Approval needed");
    assert!(observer.event(&pending).is_none());
    let mut answered = request("answered");
    if let EngineUpdate::RequestChanged {
        request: Some(r), ..
    } = &mut answered
    {
        r.response_submitted = true;
    }
    assert!(observer.event(&answered).is_none());
    assert!(observer.event(&request("second")).is_some());
    observer.event(&EngineUpdate::SessionArchived {
        session_id: "s".into(),
    });
    assert!(observer.event(&request("archived")).is_none());
}

#[test]
fn foreground_and_disabled_categories_consume_events_and_refocus_revokes_delivery() {
    let (host, _) = Notifications::new(true);
    let (worker, jobs) = async_channel::unbounded();
    let mut state = Rc::try_unwrap(host.0).ok().unwrap();
    state.worker = worker;
    let host = Notifications(Rc::new(state));
    host.snapshot("one", &[summary("s", "working")], &enabled());
    let send = |id: &str, value: Value| {
        host.event(
            &EngineEvent {
                sequence: 2,
                update: request(id),
            },
            &SettingsSnapshot {
                sequence: 1,
                settings: vec![Setting {
                    key: KEY.into(),
                    value,
                }],
            },
        )
    };
    send("active", json!({"enabled":true}));
    host.foreground(false);
    send("active", json!({"enabled":true}));
    send("off", json!({"enabled":true,"inputNeeded":false}));
    send("off", json!({"enabled":true}));
    send("malformed", json!({"enabled":"yes"}));
    assert!(jobs.is_empty());
    send("show", json!({"enabled":true}));
    let Work::Show(note, live) = jobs.try_recv().unwrap() else {
        panic!("missing delivery");
    };
    assert_eq!(note.session_id, "s");
    assert!(live.upgrade().is_some());
    host.foreground(true);
    assert!(live.upgrade().is_none());
    assert!(matches!(jobs.try_recv(), Ok(Work::Clear)));
    host.foreground(true);
    assert!(jobs.is_empty());
}

fn enabled() -> SettingsSnapshot {
    SettingsSnapshot {
        sequence: 1,
        settings: vec![Setting {
            key: KEY.into(),
            value: json!({"enabled":true}),
        }],
    }
}

fn send(host: &Notifications, sequence: u32, update: EngineUpdate) {
    host.event(&EngineEvent { sequence, update }, &enabled());
}

// A permission read follows all preceding deliveries on the same worker.
async fn counts(host: &Notifications) -> (usize, usize) {
    host.permission(false).await;
    let record = host.0.recording.record.lock().unwrap();
    assert_eq!(record.shown.len(), record.badge);
    (record.deliveries, record.badge)
}

#[tokio::test]
async fn reconnect_keeps_child_alert_and_click_once_then_drops_the_missing_source() {
    let (host, clicks) = Notifications::new(false);
    let mut child = summary("s", "working");
    child.delegated_by = Some(bytebite_code_contracts::DelegatedBy {
        parent_session_id: "parent".into(),
        task_id: "task".into(),
    });
    let sessions = [child, summary("parent", "working")];
    host.snapshot("one", &sessions, &enabled());
    assert_eq!(host.permission(true).await, Permission::Authorized);
    send(&host, 2, request("pending"));
    assert_eq!(counts(&host).await, (1, 1));
    host.disconnected();
    send(&host, 3, request("ignored"));
    assert_eq!(counts(&host).await, (1, 1));
    host.snapshot("one", &sessions, &enabled());
    send(&host, 4, request("pending"));
    assert_eq!(counts(&host).await, (1, 1));
    assert!(host.0.recording.click("parent"));
    assert_eq!(clicks.try_recv().unwrap(), "parent");

    // The parent now has its own request, but the OS refuses to show
    // the replacement. The visible alert still belongs to the child.
    let mut replacement = request("parent-request");
    if let EngineUpdate::RequestChanged { session_id, .. } = &mut replacement {
        *session_id = "parent".into();
    }
    host.0.recording.record.lock().unwrap().permission = Permission::Denied;
    send(&host, 5, replacement);
    assert_eq!(counts(&host).await, (1, 1));
    host.snapshot("one", &sessions[1..], &enabled());
    assert_eq!(counts(&host).await, (1, 0));
    assert!(!host.0.recording.click("parent"));
}

#[tokio::test]
async fn snapshots_prune_archived_and_disabled_alerts_without_replaying_denied_input() {
    let (host, _) = Notifications::new(false);
    let sessions = [summary("s", "working")];
    host.snapshot("one", &sessions, &enabled());
    host.0.recording.record.lock().unwrap().permission = Permission::Denied;
    send(&host, 2, request("denied"));
    assert_eq!(counts(&host).await, (0, 0));
    host.0.recording.record.lock().unwrap().permission = Permission::Authorized;
    host.snapshot("one", &sessions, &enabled());
    send(&host, 3, request("denied"));
    assert_eq!(counts(&host).await, (0, 0));

    let mut archived = sessions.clone();
    archived[0].archive = Some(bytebite_code_contracts::SessionArchive {
        archived_at_ms: 11.,
        reason: bytebite_code_contracts::ArchiveReason::Manual,
    });
    let mut disabled = enabled();
    disabled.settings[0].value = json!({"enabled":true,"inputNeeded":false});
    let mut off = enabled();
    off.settings.clear();
    for (index, (rows, settings)) in [
        (&archived, enabled()),
        (&sessions, disabled),
        (&sessions, off),
    ]
    .into_iter()
    .enumerate()
    {
        host.snapshot("one", &sessions, &enabled());
        send(&host, 4 + index as u32, request(&format!("new-{index}")));
        assert_eq!(counts(&host).await, (index + 1, 1));
        host.snapshot("one", rows, &settings);
        assert_eq!(counts(&host).await, (index + 1, 0));
    }
}

#[test]
fn queued_work_defers_completion_and_a_removed_side_chat_parent_is_never_a_target() {
    let mut session = summary("s", "completed");
    session.queue.entries.push(
        serde_json::from_value(json!({
            "id":"queued","text":"private","runtimeMode":"default",
            "modelSelection":{"provider":"local","model":"model"}
        }))
        .unwrap(),
    );
    let mut observer = observe::Observer::snapshot(&[session.clone()]);
    assert!(observer.event(&settled("completed", 11)).is_none());
    session.queue.paused = true;
    assert_eq!(
        observer
            .event(&EngineUpdate::SessionChanged {
                session: session.clone()
            })
            .unwrap()
            .kind,
        Kind::Completion
    );
    session.side_chat_parent_id = Some("absent".into());
    observer.event(&EngineUpdate::SessionChanged { session });
    assert!(observer.event(&request("new")).is_none());
}

#[tokio::test]
async fn disabled_notifications_stay_quiet_between_receipt_and_observation() {
    let (host, _) = Notifications::new(false);
    let sessions = [summary("s", "working")];
    host.snapshot("one", &sessions, &enabled());
    assert_eq!(host.permission(true).await, Permission::Authorized);
    send(&host, 2, request("before"));
    assert_eq!(counts(&host).await, (1, 1));

    let mut off = Options::read(&enabled());
    off.input_needed = false;
    host.submitted("category".into(), off);
    send(&host, 3, request("posted"));
    // Both commands entered the lane before the first receipt arrived.
    host.submitted(
        "master".into(),
        Options {
            enabled: false,
            ..off
        },
    );
    assert!(host.receipt("category", Some(true), Some(6)));
    assert!(host.save_feedback().is_none());
    assert!(host.receipt("master", Some(false), None));
    assert!(host.save_feedback().is_some());
    assert_eq!(host.pending_options(), Some(off));
    send(&host, 4, request("accepted"));
    assert_eq!(counts(&host).await, (1, 0));

    host.submitted(
        "again".into(),
        Options {
            enabled: false,
            ..off
        },
    );
    assert!(host.save_feedback().is_none());
    host.receipt("again", Some(true), Some(7));
    send(&host, 5, request("before-stream"));
    assert_eq!(counts(&host).await, (1, 0));
    // A subscription snapshot can include a later external re-enable.
    let mut fresh = enabled();
    fresh.sequence = 8;
    host.snapshot("one", &sessions, &fresh);
    assert_eq!(host.pending_options(), None);
    host.event(
        &EngineEvent {
            sequence: 9,
            update: request("after"),
        },
        &fresh,
    );
    assert_eq!(counts(&host).await, (2, 1));

    host.submitted("old".into(), off);
    host.snapshot("two", &sessions, &enabled());
    host.receipt("old", Some(true), Some(10));
    send(&host, 2, request("new-epoch"));
    assert_eq!(counts(&host).await, (3, 1));
}

#[tokio::test]
async fn an_unconfirmed_opt_out_stays_quiet_until_the_saved_choice_is_known() {
    let (host, _) = Notifications::new(false);
    let sessions = [summary("s", "working")];
    host.snapshot("one", &sessions, &enabled());
    assert_eq!(host.permission(true).await, Permission::Authorized);
    let mut off = Options::read(&enabled());
    off.input_needed = false;
    host.submitted("unknown".into(), off);
    assert!(host.receipt("unknown", None, None));
    assert_eq!(host.save_feedback(), Some(UNCONFIRMED));
    host.dismiss_save_feedback();
    assert!(host.save_feedback().is_none());
    assert!(host.unconfirmed());
    host.submitted("retry".into(), off);
    assert!(host.receipt("retry", Some(false), None));
    assert_eq!(host.save_feedback(), Some(UNCONFIRMED));
    send(&host, 2, request("uncertain"));
    assert_eq!(counts(&host).await, (0, 0));
    let mut fresh = enabled();
    fresh.sequence = 3;
    host.snapshot("one", &sessions, &fresh);
    assert!(host.save_feedback().is_none());
    host.event(
        &EngineEvent {
            sequence: 4,
            update: request("confirmed"),
        },
        &fresh,
    );
    assert_eq!(counts(&host).await, (1, 1));

    // Only crossing the receipt boundary changes the view, including when
    // the event that gets us there has nothing to do with Settings.
    host.submitted("quiet".into(), off);
    assert!(host.receipt("quiet", Some(true), Some(6)));
    for sequence in 5..=7 {
        let event = EngineEvent {
            sequence,
            update: request("later"),
        };
        assert_eq!(host.event(&event, &fresh), sequence == 6);
    }
    assert!(host.pending_options().is_none());
}
