//! The reply and the reasoning as transcript items. ACP agents send them as
//! chunks with no closing frame.
use bytebite_code_contracts::ItemKind;
use bytebite_code_provider::protocol::ProviderEvent;
use tokio::sync::mpsc;

/// A run of chunks is one item; it closes when other work begins or the
/// prompt ends.
#[derive(Default)]
pub struct Streams {
    count: u32,
    open: Option<Stream>,
}

struct Stream {
    reference: String,
    kind: ItemKind,
    message_id: Option<String>,
    text: String,
}

impl Streams {
    pub fn chunk(
        &mut self,
        kind: ItemKind,
        message_id: Option<&str>,
        text: &str,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) {
        if text.is_empty() {
            return;
        }
        let other_item = self.open.as_ref().is_some_and(|open| {
            open.kind != kind || (message_id.is_some() && open.message_id.as_deref() != message_id)
        });
        if other_item {
            self.finish(events);
        }
        let count = &mut self.count;
        let open = self.open.get_or_insert_with(|| {
            *count += 1;
            let label = if kind == ItemKind::Reasoning {
                "thought"
            } else {
                "message"
            };
            Stream {
                reference: format!("{label}:{count}"),
                kind,
                message_id: message_id.map(str::to_owned),
                text: String::new(),
            }
        });
        open.text.push_str(text);
        let _ = events.send(ProviderEvent::ItemDelta {
            reference: open.reference.clone(),
            item_kind: kind,
            text: text.into(),
        });
    }

    pub fn finish(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        if let Some(open) = self.open.take() {
            let _ = events.send(ProviderEvent::ItemUpdated {
                completed: true,
                reference: open.reference,
                item_kind: open.kind,
                text: open.text,
                work: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_of_one_reply_form_one_item_until_other_work_begins() {
        let (events, mut received) = mpsc::unbounded_channel();
        let mut streams = Streams::default();
        streams.chunk(ItemKind::Reasoning, None, "Thinking", &events);
        streams.chunk(ItemKind::AssistantMessage, Some("m1"), "Hel", &events);
        streams.chunk(ItemKind::AssistantMessage, Some("m1"), "lo", &events);
        streams.chunk(ItemKind::AssistantMessage, Some("m2"), "Next", &events);
        streams.finish(&events);
        drop(events);
        let mut log = vec![];
        while let Some(event) = received.blocking_recv() {
            log.push(match event {
                ProviderEvent::ItemDelta {
                    reference, text, ..
                } => format!("delta {reference} {text}"),
                ProviderEvent::ItemUpdated {
                    reference,
                    text,
                    completed: true,
                    ..
                } => format!("done {reference} {text}"),
                other => panic!("unexpected {other:?}"),
            });
        }
        assert_eq!(
            log,
            [
                "delta thought:1 Thinking",
                "done thought:1 Thinking",
                "delta message:2 Hel",
                "delta message:2 lo",
                "done message:2 Hello",
                "delta message:3 Next",
                "done message:3 Next",
            ]
        );
    }
}
