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
