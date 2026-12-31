use super::*;
use std::sync::Arc;

fn engine() -> (tempfile::TempDir, Engine) {
    let root = tempfile::tempdir().unwrap();
    let provider = bytebite_code_provider_test_support::ProcessProvider::new(
        root.path().join("missing-provider"),
    );
    let engine = Engine::new(root.path().to_owned(), Arc::new(provider));
    (root, engine)
}

fn fragment(sequence: u32) -> EngineEvent {
    let value = |revision: u32| HistoryTextValue {
        preview: String::new(),
        complete: false,
        byte_length: "0".into(),
        text_ref: HistoryTextRef {
            id: "text".into(),
            revision: revision.to_string(),
        },
    };
    EngineEvent {
        sequence,
        update: EngineUpdate::ContentAppended {
            session_id: "session".into(),
            item_id: "item".into(),
            field: ContentField::Text,
            previous_revision: (sequence - 1).to_string(),
            value: value(sequence),
            fragment: "text ".into(),
            trim_start_bytes: 0,
            output_dropped_bytes: None,
        },
    }
}

fn sequences(delivery: Delivery) -> Vec<u32> {
    match delivery {
        Delivery::Events(events) => events.iter().map(|event| event.sequence).collect(),
        Delivery::Reconnected(_) => panic!("a full snapshot replaced the events"),
        Delivery::Offline => panic!("a busy window was reported as a lost connection"),
    }
}

#[tokio::test]
async fn a_window_that_stops_reading_still_gets_every_event_in_order() {
    let (_root, engine) = engine();
    let (events, live) = tokio::sync::broadcast::channel(256);
    let (tx, window) = async_channel::bounded(8);
    #[cfg(feature = "driver")]
    let (_gaps, inject) = async_channel::bounded(1);
    let forwarder = tokio::spawn(forward(
        engine,
        live,
        0,
        tx,
        #[cfg(feature = "driver")]
        inject,
    ));
    for sequence in 1..=2000 {
        assert!(events.send(fragment(sequence)).is_ok());
        if sequence % 100 == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
    let mut seen = vec![];
    while seen.len() < 2000 {
        let batch = sequences(window.recv().await.unwrap());
        assert!(batch.len() <= BATCH_EVENTS, "one update stays short");
        seen.extend(batch);
    }
    assert_eq!(seen, (1..=2000).collect::<Vec<_>>());
    forwarder.abort();
}

#[tokio::test]
async fn one_commit_reaches_the_window_as_one_delivery() {
    let (_root, engine) = engine();
    let (_connection, model, window) = Connection::start(engine.clone()).unwrap();
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "hello".into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let Delivery::Events(first) = window.recv().await.unwrap() else {
        panic!("the first change arrives as events");
    };
    assert_eq!(first[0].sequence, model.snapshot.sequence + 1);
    let has = |wanted: fn(&EngineUpdate) -> bool| first.iter().any(|event| wanted(&event.update));
    assert!(
        has(|update| matches!(update, EngineUpdate::SessionChanged { .. }))
            && has(|update| matches!(update, EngineUpdate::TurnChanged { .. }))
            && has(|update| matches!(update, EngineUpdate::ItemChanged { .. })),
        "{first:?}"
    );
    engine.shutdown().await;
}
