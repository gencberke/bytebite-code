//! Provider events that waited while the previous batch was saved. Neighbours
//! that say one thing become one event, so they cost one commit or one repaint.
//! Nothing waits for a merge, and no event ever passes another.
use super::live_fragments::PIECE_BYTES;
use super::provider_ingest::{UsageReport, accepted_context, accepted_usage, completes_credential};
use bytebite_code_provider::background_task::BackgroundEvent;
use bytebite_code_provider::protocol::ProviderEvent;
use std::iter::Peekable;

pub(super) fn merged(events: Vec<ProviderEvent>) -> Vec<ProviderEvent> {
    let mut merged: Vec<ProviderEvent> = Vec::with_capacity(events.len());
    for event in events {
        let rest = match merged.last_mut() {
            Some(last) => join(last, event),
            None => Some(event),
        };
        merged.extend(rest);
    }
    merged
}

/// `event` with the usage reported right beside it: a provider describes a
/// finished block and what it cost in one frame, in either order.
pub(super) fn with_usage(
    event: ProviderEvent,
    rest: &mut Peekable<impl Iterator<Item = ProviderEvent>>,
) -> (ProviderEvent, Option<UsageReport>) {
    let block = |event: &ProviderEvent| {
        matches!(
            event,
            ProviderEvent::ItemUpdated { .. } | ProviderEvent::TextCompleted { .. }
        )
    };
    match event {
        ProviderEvent::UsageUpdated { usage, context } => match rest.next_if(block) {
            Some(event) => (event, Some(UsageReport { usage, context })),
            None => (ProviderEvent::UsageUpdated { usage, context }, None),
        },
        event if block(&event) => {
            let usage = rest
                .next_if(|next| matches!(next, ProviderEvent::UsageUpdated { .. }))
                .and_then(|next| match next {
                    ProviderEvent::UsageUpdated { usage, context } => {
                        Some(UsageReport { usage, context })
                    }
                    _ => None,
                });
            (event, usage)
        }
        event => (event, None),
    }
}

/// Add `next` to `last`, or give it back when it stays an event of its own.
fn join(last: &mut ProviderEvent, next: ProviderEvent) -> Option<ProviderEvent> {
    match (last, next) {
        (ProviderEvent::Text { text }, ProviderEvent::Text { text: more }) => {
            joined(text, more).map(|text| ProviderEvent::Text { text })
        }
        (
            ProviderEvent::ItemDelta {
                reference,
                item_kind,
                text,
            },
            ProviderEvent::ItemDelta {
                reference: other,
                item_kind: kind,
                text: more,
            },
        ) if *reference == other && *item_kind == kind => {
            joined(text, more).map(|text| ProviderEvent::ItemDelta {
                reference: other,
                item_kind: kind,
                text,
            })
        }
        (
            ProviderEvent::OutputDelta {
                reference,
                text,
                trim_start_bytes,
            },
            ProviderEvent::OutputDelta {
                reference: other,
                text: more,
                trim_start_bytes: trim,
            },
        ) if *reference == other && trim_start_bytes.checked_add(trim).is_some() => {
            let rest = joined(text, more);
            if rest.is_none() {
                // Each trim cuts the front of what is retained after its own
                // text, so together they cut the same bytes.
                *trim_start_bytes += trim;
            }
            rest.map(|text| ProviderEvent::OutputDelta {
                reference: other,
                text,
                trim_start_bytes: trim,
            })
        }
        (
            ProviderEvent::Child { child, event },
            ProviderEvent::Child {
                child: other,
                event: next,
            },
        ) if *child == other => join(event, *next).map(|event| ProviderEvent::Child {
            child: other,
            event: Box::new(event),
        }),
        (
            ProviderEvent::UsageUpdated { usage, context },
            ProviderEvent::UsageUpdated {
                usage: newer_usage,
                context: newer_context,
            },
        ) => {
            // A Turn keeps the last value of each kind it accepts.
            *usage = accepted_usage(newer_usage).or(*usage);
            *context = accepted_context(newer_context).or(*context);
            None
        }
        (
            ProviderEvent::BackgroundTask {
                event: BackgroundEvent::Output { id, text, .. },
            },
            ProviderEvent::BackgroundTask {
                event:
                    BackgroundEvent::Output {
                        id: other,
                        text: more,
                        replace: false,
                        provider_dropped: 0,
                    },
            },
        ) if *id == other
            && text.len() + more.len() <= PIECE_BYTES
            && !completes_credential(text, &more) =>
        {
            // A plain addition continues the text before it, however that
            // text itself arrived.
            text.push_str(&more);
            None
        }
        (_, next) => Some(next),
    }
}

/// `text` with `more` added, or `more` back. A fragment is published whole up
/// to a size. A credential split between two fragments is found by the live
/// Item's own check, which expects each fragment to hold none.
fn joined(text: &mut String, more: String) -> Option<String> {
    if text.len() + more.len() > PIECE_BYTES || completes_credential(text, &more) {
        return Some(more);
    }
    text.push_str(&more);
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::ItemKind;
    use bytebite_code_provider::AGENT_TOKEN_PREFIX;
    use bytebite_code_provider::agent_endpoint::AGENT_TOKEN_BODY_LEN;

    fn delta(reference: &str, text: &str) -> ProviderEvent {
        ProviderEvent::ItemDelta {
            reference: reference.into(),
            item_kind: ItemKind::AssistantMessage,
            text: text.into(),
        }
    }

    fn child(event: ProviderEvent) -> ProviderEvent {
        ProviderEvent::Child {
            child: "a".into(),
            event: Box::new(event),
        }
    }

    fn output(text: &str, trim_start_bytes: u32) -> ProviderEvent {
        ProviderEvent::OutputDelta {
            reference: "run".into(),
            text: text.into(),
            trim_start_bytes,
        }
    }

    #[test]
    fn only_neighbours_of_one_body_merge() {
        let events = merged(vec![
            delta("m", "a"),
            delta("m", "b"),
            delta("other", "c"),
            delta("m", "d"),
            child(delta("m", "e")),
            child(delta("m", "f")),
            ProviderEvent::AwaitingPrompt,
            child(delta("m", "g")),
            output("one", 1),
            output("two", 2),
        ]);
        let expected = vec![
            delta("m", "ab"),
            delta("other", "c"),
            delta("m", "d"),
            child(delta("m", "ef")),
            ProviderEvent::AwaitingPrompt,
            child(delta("m", "g")),
            output("onetwo", 3),
        ];
        // The protocol type has no equality of its own.
        assert_eq!(format!("{events:?}"), format!("{expected:?}"));
    }

    #[test]
    fn a_split_credential_in_background_output_is_not_merged() {
        let secret = format!("{AGENT_TOKEN_PREFIX}{}", "k".repeat(AGENT_TOKEN_BODY_LEN));
        for at in 1..secret.len() {
            let events = vec![
                ProviderEvent::BackgroundTask {
                    event: BackgroundEvent::Output {
                        id: "job".into(),
                        text: format!("before {}", &secret[..at]),
                        replace: false,
                        provider_dropped: 0,
                    },
                },
                ProviderEvent::BackgroundTask {
                    event: BackgroundEvent::Output {
                        id: "job".into(),
                        text: format!("{} after", &secret[at..]),
                        replace: false,
                        provider_dropped: 0,
                    },
                },
            ];
            assert_eq!(merged(events).len(), 2, "split at {at}");
        }
    }

    #[test]
    fn a_split_credential_reaches_the_live_check_in_its_own_fragments() {
        let secret = format!("{AGENT_TOKEN_PREFIX}{}", "k".repeat(AGENT_TOKEN_BODY_LEN));
        for at in 1..secret.len() {
            let events = vec![
                delta("m", &format!("before {}", &secret[..at])),
                delta("m", &format!("{} after", &secret[at..])),
            ];
            assert_eq!(merged(events).len(), 2, "split at {at}");
        }
    }
}
