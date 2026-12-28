//! Exercise the committed event boundary without a notification service.
use super::*;
use bytebite_code_contracts::{SessionSummary, Setting};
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
    host.0
        .observer
        .replace(Some(observe::Observer::snapshot(&[summary(
            "s", "working",
        )])));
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
