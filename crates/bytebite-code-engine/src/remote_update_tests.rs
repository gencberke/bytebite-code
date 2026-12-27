//! Exercise the reader's wire contract against real provider events and history.
use super::*;

async fn changes(
    engine: &Engine,
    session: &str,
    checkpoint: Option<&SessionControl>,
) -> (Box<SessionControl>, Option<Vec<EngineEvent>>) {
    let call = Call::SessionChanges {
        session_id: session.into(),
        epoch: checkpoint.map(|c| c.epoch.clone()).unwrap_or_default(),
        after: checkpoint.map(|c| c.sequence),
    };
    let Reply::SessionView {
        control, updates, ..
    } = engine.remote_call(PHONE, "account", call).await.unwrap()
    else {
        panic!("expected a session view")
    };
    assert_eq!(control.session_id, session);
    (control, updates)
}

#[tokio::test]
async fn session_changes_replay_live_text_tool_and_request_only_for_the_open_session() {
    let f = fixture();
    let session = f.start("first");
    f.settled(&session, 0).await;
    let (other, _) = f.session("hold:other").await;
    changes(&f.engine, &other, None).await;
    let (before, initial) = changes(&f.engine, &session, None).await;
    assert!(initial.is_none());
    assert!(!before.epoch.is_empty());

    f.follow(&session, "hold:asking replay");
    until(|| {
        !f.engine
            .read_session_control(&session)
            .unwrap()
            .pending_requests
            .is_empty()
    })
    .await;
    let turn = f.working_turn(&session);
    f.engine.ingest(
        &other,
        &f.working_turn(&other),
        ProviderEvent::Text {
            text: "different conversation".into(),
        },
    );
    f.engine.ingest(
        &session,
        &turn,
        ProviderEvent::OutputDelta {
            reference: "read".into(),
            text: "source line".into(),
            trim_start_bytes: 0,
        },
    );
    f.engine.ingest(
        &session,
        &turn,
        ProviderEvent::Text {
            text: "Reading İstanbul".into(),
        },
    );
    let (current, updates) = changes(&f.engine, &session, Some(&before)).await;
    assert_eq!(current.epoch, before.epoch);
    assert_eq!(current.pending_requests.len(), 1);
    let batch = updates.expect("live work should not need a fresh timeline");
    let mut sequence = before.sequence;
    for event in &batch {
        assert!(sequence < event.sequence && event.sequence <= current.sequence);
        sequence = event.sequence;
        let owner = match &event.update {
            EngineUpdate::TurnChanged { session_id, .. }
            | EngineUpdate::ItemChanged { session_id, .. }
            | EngineUpdate::ContentAppended { session_id, .. }
            | EngineUpdate::RequestChanged {
                session_id,
                request: None,
                ..
            } => session_id,
            _ => panic!("unexpected remote history event"),
        };
        assert_eq!(owner, &session);
    }
    assert!(batch.iter().any(|event| matches!(&event.update,
        EngineUpdate::RequestChanged { history, .. } if history.id == current.pending_requests[0].id
    )));
    let tool = batch
        .iter()
        .find_map(|event| match &event.update {
            EngineUpdate::ItemChanged { item, .. }
                if item
                    .work
                    .as_ref()
                    .is_some_and(|work| work.title.preview == "Read src/lib.rs") =>
            {
                Some(&item.id)
            }
            _ => None,
        })
        .expect("running tool");
    assert!(batch.iter().any(|event| matches!(&event.update,
        EngineUpdate::ContentAppended { item_id, field: ContentField::Output, fragment, .. }
            if item_id == tool && fragment == "source line"
    )));
    assert!(batch.iter().any(|event| matches!(&event.update,
        EngineUpdate::ContentAppended { field: ContentField::Text, fragment, .. }
            if fragment == "Reading İstanbul"
    )));
    let (_, caught_up) = changes(&f.engine, &session, Some(&current)).await;
    assert_eq!(caught_up, Some(vec![]));
    f.script.release("hold:asking replay");
    f.script.release("hold:other");
}

#[tokio::test]
async fn session_changes_require_a_new_anchor_after_restart_or_an_oversized_batch() {
    let workspace = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let f = fixture_in(workspace.path(), Some(store.path()));
    f.checked().await;
    let session = f.start("before restart");
    f.settled(&session, 0).await;
    let (old, _) = changes(&f.engine, &session, None).await;
    f.engine.shutdown().await;
    drop(f);

    let f = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    f.checked().await;
    let (fresh, missed) = changes(&f.engine, &session, Some(&old)).await;
    assert_ne!(fresh.epoch, old.epoch);
    assert!(missed.is_none());
    f.follow(&session, "hold:large replay");
    f.received_all(&["hold:large replay"]).await;
    let turn = f.working_turn(&session);
    f.engine.ingest(
        &session,
        &turn,
        ProviderEvent::Text {
            text: "x".repeat(512 * 1024),
        },
    );
    let (anchor, missed) = changes(&f.engine, &session, Some(&fresh)).await;
    assert!(
        missed.is_none(),
        "never replay just the tail of a large batch"
    );
    f.engine.ingest(
        &session,
        &turn,
        ProviderEvent::Text {
            text: "next fragment".into(),
        },
    );
    let (_, resumed) = changes(&f.engine, &session, Some(&anchor)).await;
    assert!(resumed.unwrap().iter().any(|event| matches!(&event.update,
        EngineUpdate::ContentAppended { fragment, .. } if fragment == "next fragment"
    )));
    f.script.release("hold:large replay");
}

#[tokio::test]
async fn session_changes_never_expose_a_delegate_receipt_task_id() {
    use super::super::agent_delegate_tests::delegate_call;

    let (f, _store) = checked_fixture().await;
    let (parent, token) = f.session("hold:parent").await;
    let task = f
        .delegate(&token, delegate_call("hold:child"))
        .await
        .unwrap();
    f.received_all(&["hold:child"]).await;
    let turn = f.working_turn(&parent);
    f.engine.ingest(
        &parent,
        &turn,
        ProviderEvent::ItemUpdated {
            reference: "delegate".into(),
            completed: false,
            item_kind: ItemKind::McpToolCall,
            text: String::new(),
            work: Some(WorkItem {
                title: "bytebite-code.delegate".into(),
                status: WorkStatus::Running,
                output: String::new(),
                output_dropped_bytes: 0,
                changes: vec![],
                action: None,
            }),
        },
    );
    // The reader joins after the tool header, before its streamed receipt.
    let (before, _) = changes(&f.engine, &parent, None).await;
    f.engine.ingest(
        &parent,
        &turn,
        ProviderEvent::OutputDelta {
            reference: "delegate".into(),
            text: serde_json::json!({ "task_id": task.task_id }).to_string(),
            trim_start_bytes: 0,
        },
    );
    let local = f
        .engine
        .read_turn_items(
            &parent,
            &turn,
            HistoryItemCollection::All,
            HistoryWindow::Latest,
        )
        .unwrap();
    assert!(
        local
            .entries
            .iter()
            .filter_map(|i| i.work.as_ref())
            .any(|work| work.output.preview.contains(&task.task_id))
    );
    let (control, updates) = changes(&f.engine, &parent, Some(&before)).await;
    assert!(control.sequence > before.sequence);
    assert!(
        !serde_json::to_string(&(control, updates))
            .unwrap()
            .contains(&task.task_id)
    );
    f.script.release("hold:child");
    f.script.release("hold:parent");
}
