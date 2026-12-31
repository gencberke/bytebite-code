use bytebite_code_contracts::ItemKind;
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};
use tokio::sync::mpsc;

#[derive(Default)]
pub struct Streams {
    messages: HashMap<Option<String>, Message>,
    finished: HashMap<(Option<String>, String), Message>,
    root_hosted_starts: HashSet<String>,
    root_text_delta: Option<String>,
    final_root_reply_delivered: bool,
}
struct Message {
    id: String,
    blocks: HashMap<u64, String>,
    seen_blocks: HashSet<u64>,
    kinds: HashMap<u64, String>,
    snapshots: HashMap<u64, Fingerprint>,
}

/// A completed block, to recognise it when Claude sends it again. A Turn keeps
/// one per block to its end, so never the block: a file it wrote or its
/// thinking can be large. 128 bits over every field, in any key order.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Fingerprint([u64; 2]);

impl Fingerprint {
    fn of(block: &Value) -> Self {
        Self([0u8, 1].map(|half| {
            let mut hasher = DefaultHasher::new();
            half.hash(&mut hasher);
            block.hash(&mut hasher);
            hasher.finish()
        }))
    }
}
impl Streams {
    pub fn unfinished_root_text(&self) -> Option<&str> {
        self.root_text_delta.as_deref()
    }

    pub fn final_root_reply_delivered(&self) -> bool {
        self.final_root_reply_delivered
    }

    fn root_tool_started(&mut self) {
        self.final_root_reply_delivered = false;
        self.root_text_delta = None;
    }

    pub fn root_tool_block(&mut self, block: &Value) {
        match block["type"].as_str() {
            Some("tool_use") => self.root_tool_started(),
            // The same hosted start can occur in a delta, snapshot and replay.
            // Only the first report separates the reply from work.
            Some("server_tool_use")
                if block["id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .is_none_or(|id| self.root_hosted_starts.insert(id.into())) =>
            {
                self.root_tool_started();
            }
            _ => {}
        }
    }

    /// A waiting message began the Turn's next turn: its reply is still to come.
    pub fn next_turn(&mut self) {
        self.root_tool_started();
    }

    pub fn finish_root_text(&mut self, reference: &str, text: &str) {
        self.final_root_reply_delivered |= !text.trim().is_empty();
        if self.root_text_delta.as_deref() == Some(reference) {
            self.root_text_delta = None;
        }
    }

    pub fn ingest(
        &mut self,
        frame: &Value,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        let parent = match frame.get("parent_tool_use_id") {
            Some(Value::Null) => None,
            Some(Value::String(id)) if !id.is_empty() => Some(id.clone()),
            _ => return Err("Claude stream has invalid parent tool use id".into()),
        };
        let event = &frame["event"];
        // A background child's message may have started in an earlier Turn, whose stream state
        // is gone: its remaining frames are not this Turn's to judge, so they are skipped.
        if parent.is_some()
            && !self.messages.contains_key(&parent)
            && matches!(
                event["type"].as_str(),
                Some(
                    "content_block_start"
                        | "content_block_delta"
                        | "content_block_stop"
                        | "message_delta"
                        | "message_stop"
                )
            )
        {
            return Ok(());
        }
        match event["type"].as_str() {
            Some("message_start") => {
                let id = event["message"]["id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Claude stream missing message id")?;
                if self.messages.contains_key(&parent) {
                    return Err(
                        "Claude stream started a message before the previous message stopped"
                            .into(),
                    );
                }
                self.messages.insert(
                    parent,
                    Message {
                        id: id.into(),
                        blocks: HashMap::new(),
                        seen_blocks: HashSet::new(),
                        kinds: HashMap::new(),
                        snapshots: HashMap::new(),
                    },
                );
            }
            Some("content_block_start") => {
                let message = self
                    .messages
                    .get_mut(&parent)
                    .ok_or("Claude stream block started before message")?;
                let index = event["index"]
                    .as_u64()
                    .ok_or("Claude stream missing block index")?;
                let kind = event["content_block"]["type"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Claude stream block missing type")?;
                if !message.seen_blocks.insert(index) {
                    return Err("Claude stream block started twice".into());
                }
                message.blocks.insert(index, kind.into());
                message.kinds.insert(index, kind.into());
                if parent.is_none() {
                    self.root_tool_block(&event["content_block"]);
                }
            }
            Some("content_block_delta") => {
                let message = self
                    .messages
                    .get(&parent)
                    .ok_or("Claude stream delta arrived before message")?;
                let index = event["index"]
                    .as_u64()
                    .ok_or("Claude stream missing block index")?;
                let kind = message
                    .blocks
                    .get(&index)
                    .ok_or("Claude stream delta arrived before block")?;
                let delta = &event["delta"];
                let (item_kind, field, expected) = match delta["type"].as_str() {
                    Some("text_delta") => (ItemKind::AssistantMessage, "text", "text"),
                    Some("thinking_delta") if kind == "redacted_thinking" => return Ok(()),
                    Some("thinking_delta") => (ItemKind::Reasoning, "thinking", "thinking"),
                    Some("input_json_delta")
                        if !matches!(kind.as_str(), "tool_use" | "server_tool_use") =>
                    {
                        return Err("Claude tool input delta has wrong block type".into());
                    }
                    Some("signature_delta") if kind != "thinking" => {
                        return Err("Claude signature delta has wrong block type".into());
                    }
                    _ => return Ok(()),
                };
                if kind != expected {
                    return Err("Claude stream delta has wrong block type".into());
                }
                let text = delta[field]
                    .as_str()
                    .ok_or("Claude stream delta missing text")?;
                if !text.is_empty() {
                    let reference = format!("{}:{index}", message.id);
                    if parent.is_none() && item_kind == ItemKind::AssistantMessage {
                        self.root_text_delta = Some(reference.clone());
                    }
                    let _ = events.send(ProviderEvent::ItemDelta {
                        reference,
                        item_kind,
                        text: text.into(),
                    });
                }
            }
            Some("content_block_stop") => {
                let message = self
                    .messages
                    .get_mut(&parent)
                    .ok_or("Claude stream block stopped before message")?;
                let index = event["index"]
                    .as_u64()
                    .ok_or("Claude stream missing block index")?;
                if message.blocks.remove(&index).is_none() {
                    return Err("Claude stream block stopped before start".into());
                }
            }
            Some("message_delta") => {
                if !self.messages.contains_key(&parent) {
                    return Err("Claude stream message delta arrived before start".into());
                }
            }
            Some("message_stop") => {
                let message = self
                    .messages
                    .remove(&parent)
                    .ok_or("Claude stream message stopped before start")?;
                if !message.blocks.is_empty() {
                    return Err("Claude stream message stopped with open blocks".into());
                }
                self.finished.insert((parent, message.id.clone()), message);
            }
            _ => {}
        }
        Ok(())
    }

    /// Assistant snapshots can contain one completed block, even when that
    /// block's stream index is not zero. Correlate against that message's
    /// stream, retaining completed messages for snapshots arriving after stop.
    pub fn snapshot_references(&mut self, frame: &Value) -> Result<Vec<String>, String> {
        let parent = match frame.get("parent_tool_use_id") {
            Some(Value::Null) => None,
            Some(Value::String(id)) if !id.is_empty() => Some(id.clone()),
            _ => return Err("Claude assistant has invalid parent tool use id".into()),
        };
        let id = frame["message"]["id"]
            .as_str()
            .ok_or("Claude assistant missing message id")?;
        let content = frame["message"]["content"]
            .as_array()
            .ok_or("Claude assistant missing content")?;
        let message = match self.messages.get_mut(&parent) {
            Some(message) if message.id == id => Some(message),
            _ => self.finished.get_mut(&(parent, id.to_owned())),
        };
        let Some(message) = message else {
            let uuid = frame["uuid"]
                .as_str()
                .filter(|value| !value.is_empty())
                .ok_or("Claude assistant snapshot missing uuid")?;
            return Ok((0..content.len())
                .map(|position| format!("claude-snapshot:{uuid}:{position}"))
                .collect());
        };
        let full_snapshot = content.len() > 1
            && content.iter().enumerate().all(|(i, block)| {
                message.kinds.get(&(i as u64)).map(String::as_str) == block["type"].as_str()
            });
        let mut result = Vec::with_capacity(content.len());
        for (position, block) in content.iter().enumerate() {
            let kind = block["type"]
                .as_str()
                .ok_or("Claude assistant block missing type")?;
            // Hosted snapshots carry their own call ids, even when Claude did not stream that
            // block. They do not need a text/reasoning reference from the stream.
            if kind == "server_tool_use" || kind.ends_with("_tool_result") {
                result.push(String::new());
                continue;
            }
            let fingerprint = Fingerprint::of(block);
            let index = if full_snapshot {
                position as u64
            } else {
                let active: Vec<_> = message
                    .blocks
                    .iter()
                    .filter(|(_, k)| k.as_str() == kind)
                    .map(|(i, _)| *i)
                    .collect();
                if active.len() == 1 {
                    active[0]
                } else {
                    let matching: Vec<_> = message
                        .snapshots
                        .iter()
                        .filter_map(|(i, previous)| (*previous == fingerprint).then_some(*i))
                        .collect();
                    if matching.len() == 1 {
                        result.push(format!("{id}:{}", matching[0]));
                        continue;
                    }
                    if matching.len() > 1 {
                        return Err(
                            "Claude assistant block matches multiple streamed blocks".into()
                        );
                    }
                    let candidates: Vec<_> = message
                        .kinds
                        .iter()
                        .filter(|(i, k)| k.as_str() == kind && !message.snapshots.contains_key(i))
                        .map(|(i, _)| *i)
                        .collect();
                    if candidates.len() != 1 {
                        return Err(
                            "Claude assistant block cannot be correlated to its stream".into()
                        );
                    }
                    candidates[0]
                }
            };
            message.snapshots.insert(index, fingerprint);
            result.push(format!("{id}:{index}"));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Blocks of one kind in one message are told apart by all they carry,
    /// and a repeat is recognised however its keys are ordered.
    #[test]
    fn a_repeated_block_keeps_its_reference_and_a_different_one_does_not() {
        let (events, _received) = mpsc::unbounded_channel();
        let mut streams = Streams::default();
        let mut stream = |event: Value| {
            streams
                .ingest(&json!({"parent_tool_use_id":null,"event":event}), &events)
                .unwrap();
        };
        stream(json!({"type":"message_start","message":{"id":"m"}}));
        for index in 0..3 {
            stream(json!({"type":"content_block_start","index":index,
                "content_block":{"type":"thinking"}}));
            stream(json!({"type":"content_block_stop","index":index}));
        }
        stream(json!({"type":"message_stop"}));
        let mut references = |block: &str| {
            let block: Value = serde_json::from_str(block).unwrap();
            streams
                .snapshot_references(&json!({"parent_tool_use_id":null,
                    "message":{"id":"m","content":[block, {"type":"server_tool_use"}]}}))
                .map(|references| references[0].clone())
        };
        // Three unmatched blocks are ambiguous; name two through a full snapshot.
        assert!(references(r#"{"type":"thinking","thinking":"a"}"#).is_err());
        streams
            .snapshot_references(
                &json!({"parent_tool_use_id":null,"message":{"id":"m","content":[
                {"type":"thinking","thinking":"same","signature":"one"},
                {"type":"thinking","thinking":"same","signature":"two"}]}}),
            )
            .unwrap();
        let mut references = |block: &str| {
            let block: Value = serde_json::from_str(block).unwrap();
            streams
                .snapshot_references(&json!({"parent_tool_use_id":null,
                    "message":{"id":"m","content":[block]}}))
                .unwrap()[0]
                .clone()
        };
        let two = r#"{"signature":"two","type":"thinking","thinking":"same"}"#;
        assert_eq!(references(two), "m:1");
        // Another signature is another block: the one still without a snapshot.
        let three = r#"{"type":"thinking","thinking":"same","signature":"three"}"#;
        assert_eq!(references(three), "m:2");
        assert_eq!(references(three), "m:2");
        assert_eq!(references(two), "m:1");
    }
}
