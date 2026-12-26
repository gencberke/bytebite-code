use bytebite_code_provider::{
    external_history::{
        Author, ExternalHistory, History, HistoryError, HistoryHeader, HistoryMessage, MessageText,
        Transcript, read_records,
    },
    usage_history::parse_timestamp_ms,
};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    cwd: Option<String>,
    payload: Option<Payload>,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    session_id: Option<String>,
    source: Option<SessionSource>,
    cwd: Option<String>,
    model: Option<String>,
    role: Option<String>,
    message: Option<String>,
    #[serde(default)]
    content: MessageText,
    history_base: Option<serde::de::IgnoredAny>,
    internal_chat_message_metadata_passthrough: Option<TurnMetadata>,
}

// Different Codex versions use a string for an ordinary source and an
// object for a child. Inspect keys without allocating the nested metadata.
struct SessionSource(bool);
impl<'de> Deserialize<'de> for SessionSource {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct Source;
        impl<'de> serde::de::Visitor<'de> for Source {
            type Value = SessionSource;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a session source")
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(SessionSource(false))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut child = false;
                while let Some(key) = map.next_key::<String>()? {
                    child |= matches!(key.as_str(), "subagent" | "subAgent");
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
                Ok(SessionSource(child))
            }
        }
        decoder.deserialize_any(Source)
    }
}

#[derive(Deserialize)]
struct TurnMetadata {
    turn_id: Option<String>,
}

// An event and a response can describe the same request in either order.
// Keep event occurrences intact. A matched turn's other response fragments
// are setup context, even if their text does not repeat the event.
#[derive(Default)]
struct UserBatch {
    pending: Vec<(HistoryMessage, Origin)>,
    bytes: usize,
}
enum Origin {
    Event,
    Response(Option<String>),
}

impl UserBatch {
    fn push(&mut self, message: HistoryMessage, origin: Origin) -> Result<(), HistoryError> {
        self.bytes += message.text.len();
        if let Origin::Response(Some(turn)) = &origin {
            self.bytes += turn.len();
        }
        self.pending.push((message, origin));
        Ok(())
    }

    fn flush(&mut self, history: &mut History) -> Result<(), HistoryError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let events: HashSet<_> = self
            .pending
            .iter()
            .filter_map(|(m, origin)| matches!(origin, Origin::Event).then_some(m.text.as_str()))
            .collect();
        let matched: HashSet<_> = self
            .pending
            .iter()
            .filter_map(|(m, origin)| match origin {
                Origin::Response(Some(turn)) if events.contains(m.text.as_str()) => {
                    Some(turn.as_str())
                }
                _ => None,
            })
            .collect();
        let keep: Vec<_> = self
            .pending
            .iter()
            .map(|(m, origin)| match origin {
                Origin::Event => true,
                Origin::Response(turn) => {
                    !events.contains(m.text.as_str())
                        && !turn.as_deref().is_some_and(|id| matched.contains(id))
                }
            })
            .collect();
        self.bytes = 0;
        for ((message, _), keep) in self.pending.drain(..).zip(keep) {
            if keep {
                history.push(message)?;
            }
        }
        Ok(())
    }
}

/// Keep the probe independent of message and tool payloads.
pub(super) fn header(line: &[u8], _: &str) -> Result<HistoryHeader, HistoryError> {
    #[derive(Deserialize)]
    struct Header {
        #[serde(rename = "type")]
        kind: String,
        cwd: Option<String>,
        payload: Option<Location>,
    }
    #[derive(Deserialize)]
    struct Location {
        id: Option<String>,
        session_id: Option<String>,
        cwd: Option<String>,
        source: Option<SessionSource>,
    }
    let record: Header = serde_json::from_slice(line).map_err(|_| HistoryError::Malformed)?;
    if !matches!(record.kind.as_str(), "session_meta" | "turn_context") {
        return Ok(HistoryHeader::default());
    }
    let Some(location) = record.payload else {
        return Ok(HistoryHeader::default());
    };
    if location.source.is_some_and(|source| source.0) {
        return Err(HistoryError::Unsupported);
    }
    let conversation_id = if record.kind == "session_meta" {
        location
            .id
            .filter(|id| !id.trim().is_empty())
            .or(location.session_id)
    } else {
        None
    };
    Ok(HistoryHeader {
        workspace: location.cwd.or(record.cwd),
        conversation_id,
    })
}

pub(super) fn read(source: Transcript<'_>) -> Result<ExternalHistory, HistoryError> {
    let mut history = History::default();
    let mut users = UserBatch::default();
    let mut settled = false;
    read_records(source.input, |record: Record| {
        let Some(payload) = record.payload else {
            return Ok(());
        };
        let timestamp_ms = record
            .timestamp
            .as_deref()
            .and_then(parse_timestamp_ms)
            .unwrap_or(source.modified_ms);
        if matches!(record.kind.as_str(), "session_meta" | "turn_context") {
            for cwd in [record.cwd.as_deref(), payload.cwd.as_deref()]
                .into_iter()
                .flatten()
            {
                history.locate(cwd)?;
            }
        }
        match (record.kind.as_str(), payload.kind.as_deref()) {
            ("session_meta", _) => {
                if payload.history_base.is_some() || payload.source.is_some_and(|source| source.0) {
                    return Err(HistoryError::Unsupported);
                }
                let mut ids = [payload.id.as_deref(), payload.session_id.as_deref()]
                    .into_iter()
                    .flatten()
                    .filter(|id| !id.trim().is_empty());
                history.identify(ids.next().ok_or(HistoryError::NoConversation)?)?;
                for id in ids {
                    history.identify(id)?;
                }
            }
            ("event_msg", Some("turn_aborted" | "task_started" | "task_complete")) => {
                settled = matches!(
                    payload.kind.as_deref(),
                    Some("task_complete" | "turn_aborted")
                );
                users.flush(&mut history)?;
            }
            ("turn_context", _) => {
                settled = false;
                if let Some(model) = payload.model.filter(|s| !s.trim().is_empty()) {
                    history.model = Some(model);
                }
            }
            ("event_msg", Some("user_message")) => {
                settled = false;
                let text = payload.message.unwrap_or_default();
                if !text.trim().is_empty() {
                    users.push(
                        HistoryMessage {
                            author: Author::User,
                            text: text.trim().to_owned(),
                            timestamp_ms,
                        },
                        Origin::Event,
                    )?;
                }
            }
            ("response_item", Some("message")) => {
                settled = false;
                let text = payload.content.0;
                match payload.role.as_deref() {
                    Some("user") if !text.is_empty() => {
                        let turn = payload
                            .internal_chat_message_metadata_passthrough
                            .and_then(|v| v.turn_id)
                            .filter(|id| !id.trim().is_empty());
                        users.push(
                            HistoryMessage {
                                author: Author::User,
                                text,
                                timestamp_ms,
                            },
                            Origin::Response(turn),
                        )?;
                    }
                    Some("assistant") => {
                        users.flush(&mut history)?;
                        if !text.is_empty() {
                            history.push(HistoryMessage {
                                author: Author::Assistant,
                                text,
                                timestamp_ms,
                            })?;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        history.check_budget(users.bytes)
    })?;
    users.flush(&mut history)?;
    let mut result = history.finish()?;
    result.settled = settled;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_provider::Provider;
    use serde_json::json;

    fn decode(data: &str) -> Result<ExternalHistory, HistoryError> {
        let provider = crate::CodexProvider::new("unused".into());
        let reader = provider.external_history_reader().unwrap();
        (reader.decode)(Transcript {
            input: &mut data.as_bytes(),
            file_stem: "rollout-not-the-id",
            modified_ms: 42,
        })
    }

    fn metadata() -> String {
        json!({"type":"session_meta","payload":{"cwd":std::env::temp_dir(),"id":"native-id"}})
            .to_string()
    }

    #[test]
    fn external_history_keeps_repeated_turns_but_not_duplicate_prompt_encodings() {
        let rows = [
            metadata(),
            json!({"type":"turn_context","payload":{"model":"selected"}}).to_string(),
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":"setup","internal_chat_message_metadata_passthrough":{"turn_id":"t"}}}"#.into(),
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"hello"}],"internal_chat_message_metadata_passthrough":{"turn_id":"t"}}}"#.into(),
            r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:01Z","payload":{"type":"user_message","message":"hello"}}"#.into(),
            r#"{"type":"response_item","payload":{"type":"function_call_output","output":"private"}}"#.into(),
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"one"},{"type":"reasoning","text":"private"},{"type":"output_text","text":"two"}]}}"#.into(),
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"hello"}}"#.into(),
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":"hello"}}"#.into(),
        ];
        let history = decode(&rows.join("\r\n")).unwrap();
        assert_eq!(history.conversation_id, "native-id");
        assert_eq!(history.workspace, std::env::temp_dir());
        assert_eq!(history.model.as_deref(), Some("selected"));
        let visible: Vec<_> = history
            .messages
            .into_iter()
            .map(|m| (m.author, m.text, m.timestamp_ms))
            .collect();
        assert_eq!(
            visible,
            vec![
                (Author::User, "hello".into(), 1000),
                (Author::Assistant, "one\ntwo".into(), 42),
                (Author::User, "hello".into(), 42)
            ]
        );
    }

    #[test]
    fn external_history_refuses_unknown_identity_inheritance_and_torn_records() {
        let request = r#"{"type":"event_msg","payload":{"type":"user_message","message":"hello"}}"#;
        assert!(matches!(decode(request), Err(HistoryError::NoConversation)));
        let data = format!("{}\n{request}\n", metadata());
        for (tail, failure) in [
            (
                r#"{"type":"session_meta","payload":{"id":"other"}}"#,
                HistoryError::Ambiguous,
            ),
            (
                r#"{"type":"session_meta","payload":{"history_base":{"path":"not-opened"}}}"#,
                HistoryError::Unsupported,
            ),
            ("{\"type\":", HistoryError::Malformed),
        ] {
            assert_eq!(decode(&format!("{data}{tail}")).err(), Some(failure));
        }
    }
    #[test]
    fn external_history_rejects_child_and_retargeted_rollouts_without_losing_interrupted_prompts() {
        let cwd = std::env::temp_dir();
        let first = json!({"type":"session_meta","payload":{"cwd":cwd,"session_id":"legacy","source":"cli"}});
        let request = r#"{"type":"event_msg","payload":{"type":"user_message","message":"again"}}"#;
        let interrupted = r#"{"type":"event_msg","payload":{"type":"turn_aborted"}}"#;
        let next = r#"{"type":"response_item","payload":{"type":"message","role":"user","content":"again"}}"#;
        let data = format!("{first}\n{request}\n{interrupted}\n{next}");
        let history = decode(&data).unwrap();
        assert_eq!(history.conversation_id, "legacy");
        assert_eq!(history.messages.len(), 2);
        for key in ["subagent", "subAgent"] {
            let child = json!({"type":"session_meta","payload":{"cwd":cwd,"id":"child","source":{(key):{"thread_spawn":{"parent_thread_id":"other"}}}}});
            assert_eq!(
                decode(&format!("{child}\n{request}")).err(),
                Some(HistoryError::Unsupported)
            );
        }
        let conflict =
            json!({"type":"session_meta","payload":{"cwd":cwd,"id":"legacy","session_id":"other"}});
        let moved = json!({"type":"turn_context","payload":{"cwd":cwd.join("other")}});
        for record in [conflict, moved] {
            assert_eq!(
                decode(&format!("{data}\n{record}")).err(),
                Some(HistoryError::Ambiguous)
            );
        }
    }
}
