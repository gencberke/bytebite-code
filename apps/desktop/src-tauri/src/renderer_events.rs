use bytebite_code_contracts::{ConnectionEvent, EngineEvent, EngineUpdate};
use std::time::Duration;
use tokio::{
    sync::broadcast::{Receiver, error::RecvError},
    time::{Instant, sleep_until},
};

const APPEND_INTERVAL: Duration = Duration::from_millis(12);
const MAX_BATCH_EVENTS: usize = 12;
// Leave space for the envelope below Tauri's 8 KiB direct JSON threshold.
const MAX_BATCH_BYTES: usize = 7 * 1024;

fn append_charge(event: &EngineEvent) -> Option<usize> {
    let EngineUpdate::ContentAppended {
        session_id,
        item_id,
        previous_revision,
        value,
        fragment,
        ..
    } = &event.update
    else {
        return None;
    };
    // The fixed charge covers field names, separators and the bounded numeric fields.
    // Skip scanning a large fragment that could only be sent on its own.
    if fragment.len() > MAX_BATCH_BYTES {
        return Some(MAX_BATCH_BYTES + 1);
    }
    Some(
        300 + [
            session_id,
            item_id,
            previous_revision,
            &value.preview,
            &value.byte_length,
            &value.text_ref.id,
            &value.text_ref.revision,
            fragment,
        ]
        .into_iter()
        .map(|field| {
            field
                .bytes()
                .map(|byte| match byte {
                    b'"' | b'\\' => 2,
                    0..=31 => 6,
                    _ => 1,
                })
                .sum::<usize>()
        })
        .sum::<usize>(),
    )
}

#[derive(Default)]
struct AppendBatch {
    events: Vec<EngineEvent>,
    bytes: usize,
}

impl AppendBatch {
    fn take(&mut self) -> Option<ConnectionEvent> {
        self.bytes = 0;
        match self.events.len() {
            0 => None,
            1 => self.events.pop().map(Box::new).map(ConnectionEvent::Update),
            _ => Some(ConnectionEvent::AppendBatch(std::mem::take(
                &mut self.events,
            ))),
        }
    }

    fn flush(&mut self, send: &mut impl FnMut(ConnectionEvent) -> bool) -> bool {
        self.take().is_none_or(send)
    }
}

/// Send the first append after a control event immediately. Each following window carries
/// consecutive appends in one IPC message, with their original sequences and revisions.
/// A control or settlement event flushes the batch before going out immediately.
pub(crate) async fn forward(
    mut events: Receiver<EngineEvent>,
    mut send: impl FnMut(ConnectionEvent) -> bool,
) {
    let mut batch = AppendBatch::default();
    let mut first_append = true;
    let mut deadline = Instant::now();
    loop {
        crate::acceptance::pause_renderer_events().await;
        let received = if batch.events.is_empty() {
            events.recv().await
        } else {
            tokio::select! {
                biased;
                () = sleep_until(deadline) => {
                    if !batch.flush(&mut send) {
                        return;
                    }
                    continue;
                }
                result = events.recv() => result,
            }
        };
        let event = match received {
            Ok(event) => event,
            Err(RecvError::Closed) => {
                batch.flush(&mut send);
                return;
            }
            Err(RecvError::Lagged(dropped)) => {
                // Recovery reads a new snapshot, so discard unsent appends from this subscription.
                crate::acceptance::record_renderer_resync(dropped);
                send(ConnectionEvent::ResyncRequired);
                return;
            }
        };
        let Some(charge) = append_charge(&event) else {
            if !batch.flush(&mut send) || !send(ConnectionEvent::Update(Box::new(event))) {
                return;
            }
            first_append = true;
            continue;
        };
        let immediate = charge > MAX_BATCH_BYTES || first_append;
        if (immediate || batch.bytes + charge > MAX_BATCH_BYTES) && !batch.flush(&mut send) {
            return;
        }
        if immediate {
            if !send(ConnectionEvent::Update(Box::new(event))) {
                return;
            }
            first_append = false;
        } else {
            if batch.events.is_empty() {
                deadline = Instant::now() + APPEND_INTERVAL;
            }
            batch.events.push(event);
            batch.bytes += charge;
            if batch.events.len() == MAX_BATCH_EVENTS && !batch.flush(&mut send) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{ContentField, HistoryTextRef, HistoryTextValue};
    use tokio::sync::{broadcast, mpsc};

    fn append(sequence: u32, fragment: String) -> EngineEvent {
        EngineEvent {
            sequence,
            update: EngineUpdate::ContentAppended {
                session_id: "session".into(),
                item_id: "item".into(),
                field: ContentField::Text,
                previous_revision: (sequence - 1).to_string(),
                value: HistoryTextValue {
                    preview: "stream".into(),
                    complete: false,
                    byte_length: (fragment.len() + 512).to_string(),
                    text_ref: HistoryTextRef {
                        id: "body".into(),
                        revision: sequence.to_string(),
                    },
                },
                fragment,
                trim_start_bytes: 0,
                output_dropped_bytes: None,
            },
        }
    }

    fn control(sequence: u32) -> EngineEvent {
        EngineEvent {
            sequence,
            update: EngineUpdate::SessionControlChanged {
                session_id: "session".into(),
                runtime_present: false,
                has_background_agents: None,
                has_background_tasks: None,
                waiting_for_background_tasks: None,
            },
        }
    }

    #[tokio::test(start_paused = true)]
    async fn batches_only_small_appends_and_keeps_exact_sequence_and_payloads() {
        for (fragment, expected_callbacks) in [("δ".repeat(4), 12), ("δ".repeat(32 * 1024), 85)] {
            let (tx, rx) = broadcast::channel(128);
            let incoming: Vec<_> = (1..=85)
                .map(|sequence| match sequence {
                    41 | 85 => control(sequence),
                    _ => append(sequence, fragment.clone()),
                })
                .collect();
            for event in &incoming {
                tx.send(event.clone()).unwrap();
            }
            drop(tx);
            let mut sent = Vec::new();
            forward(rx, |message| {
                sent.push(message);
                true
            })
            .await;
            assert_eq!(sent.len(), expected_callbacks);
            assert_eq!(
                sent.first(),
                Some(&ConnectionEvent::Update(Box::new(incoming[0].clone())))
            );
            let received: Vec<_> = sent
                .into_iter()
                .flat_map(|message| match message {
                    ConnectionEvent::Update(event) => vec![*event],
                    ConnectionEvent::AppendBatch(events) => {
                        assert!(events.len() <= MAX_BATCH_EVENTS);
                        assert!(
                            events
                                .iter()
                                .map(|event| append_charge(event).unwrap())
                                .sum::<usize>()
                                <= MAX_BATCH_BYTES
                        );
                        events
                    }
                    ConnectionEvent::ResyncRequired => panic!("unexpected stream gap"),
                })
                .collect();
            assert_eq!(received, incoming);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn first_append_is_immediate_and_pending_appends_flush_at_deadline_or_control() {
        let (tx, rx) = broadcast::channel(8);
        let (sent, mut output) = mpsc::unbounded_channel();
        let task = tokio::spawn(forward(rx, move |message| sent.send(message).is_ok()));
        let start = Instant::now();
        tx.send(append(1, "a".into())).unwrap();
        assert!(
            matches!(output.recv().await.unwrap(), ConnectionEvent::Update(event) if event.sequence == 1)
        );
        assert_eq!(Instant::now(), start);

        tx.send(append(2, "b".into())).unwrap();
        tx.send(append(3, "c".into())).unwrap();
        assert!(
            matches!(output.recv().await.unwrap(), ConnectionEvent::AppendBatch(events) if events.len() == 2)
        );
        let timer_fired = Instant::now();
        assert!(timer_fired >= start + APPEND_INTERVAL);

        tx.send(append(4, "d".into())).unwrap();
        tx.send(control(5)).unwrap();
        assert!(
            matches!(output.recv().await.unwrap(), ConnectionEvent::Update(event) if event.sequence == 4)
        );
        assert!(
            matches!(output.recv().await.unwrap(), ConnectionEvent::Update(event) if event.sequence == 5)
        );
        assert_eq!(Instant::now(), timer_fired);
        drop(tx);
        task.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn overflow_requires_resync_and_ends_the_old_subscription() {
        let (tx, rx) = broadcast::channel(2);
        for sequence in 1..=3 {
            tx.send(append(sequence, "a".into())).unwrap();
        }
        let mut sent = Vec::new();
        forward(rx, |message| {
            sent.push(message);
            true
        })
        .await;
        assert_eq!(sent, vec![ConnectionEvent::ResyncRequired]);
    }
}
