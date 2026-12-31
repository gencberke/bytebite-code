use crate::{OpenRequests, Patches};
use bytebite_code_contracts::{ItemKind, WorkItem, WorkStatus};
use bytebite_code_provider::{
    TurnEnd,
    protocol::{Outcome, ProviderEvent},
};
use serde_json::{Map, Value};
use std::collections::HashMap;

/// One `session/update` notification, reduced to what a transcript needs.
#[derive(Debug, PartialEq)]
pub enum SessionUpdate<'a> {
    /// A piece of the agent's reply. Chunks of one message share `message_id`
    /// when the agent sends one.
    MessageChunk {
        text: &'a str,
        message_id: Option<&'a str>,
    },
    /// A piece of the agent's reasoning.
    ThoughtChunk {
        text: &'a str,
        message_id: Option<&'a str>,
    },
    /// A tool call was announced or changed. A change carries only the fields
    /// that changed; `ToolCalls` keeps the whole call.
    ToolCall {
        id: &'a str,
        fields: &'a Value,
    },
    Plan(Vec<PlanEntry<'a>>),
    /// Tokens in the context window and the window's size.
    Usage {
        used: u64,
        size: u64,
    },
    /// The agent's slash commands, the whole list each time.
    AvailableCommands(Vec<AvailableCommand<'a>>),
    /// An update this client gives no meaning to, by its `sessionUpdate` name.
    Other(&'a str),
}

/// One entry of `available_commands_update`.
#[derive(Debug, PartialEq)]
pub struct AvailableCommand<'a> {
    pub name: &'a str,
    pub description: &'a str,
    /// The hint for the text after the name, when the command takes input.
    pub hint: Option<&'a str>,
}

#[derive(Debug, PartialEq)]
pub struct PlanEntry<'a> {
    pub content: &'a str,
    /// `pending`, `in_progress` or `completed`.
    pub status: &'a str,
}

/// Read the params of a `session/update` notification: the session it belongs
/// to and the update.
pub fn session_update(params: &Value) -> Result<(&str, SessionUpdate<'_>), &'static str> {
    let session = params["sessionId"]
        .as_str()
        .ok_or("session update names no session")?;
    Ok((session, update_content(&params["update"])?))
}

/// Read one session update on its own, as another notification carries it
/// (OpenCode's `child_update`), without copying it into a `session/update`.
pub fn update_content(update: &Value) -> Result<SessionUpdate<'_>, &'static str> {
    let kind = update["sessionUpdate"]
        .as_str()
        .ok_or("session update has no kind")?;
    let chunk = || {
        let content = &update["content"];
        (content["type"] == "text")
            .then(|| content["text"].as_str())
            .flatten()
            .map(|text| (text, update["messageId"].as_str()))
    };
    let update = match kind {
        "agent_message_chunk" => match chunk() {
            Some((text, message_id)) => SessionUpdate::MessageChunk { text, message_id },
            None => SessionUpdate::Other(kind),
        },
        "agent_thought_chunk" => match chunk() {
            Some((text, message_id)) => SessionUpdate::ThoughtChunk { text, message_id },
            None => SessionUpdate::Other(kind),
        },
        "tool_call" | "tool_call_update" => SessionUpdate::ToolCall {
            id: update["toolCallId"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("tool call has no id")?,
            fields: update,
        },
        "plan" => SessionUpdate::Plan(
            update["entries"]
                .as_array()
                .ok_or("plan has no entries")?
                .iter()
                .map(|entry| {
                    Ok(PlanEntry {
                        content: entry["content"]
                            .as_str()
                            .ok_or("plan entry has no content")?,
                        status: entry["status"].as_str().ok_or("plan entry has no status")?,
                    })
                })
                .collect::<Result<_, &'static str>>()?,
        ),
        "available_commands_update" => SessionUpdate::AvailableCommands(
            update["availableCommands"]
                .as_array()
                .ok_or("available commands are not a list")?
                .iter()
                .filter_map(|command| {
                    let name = command["name"].as_str()?.trim();
                    (!name.is_empty()).then(|| AvailableCommand {
                        name,
                        description: command["description"].as_str().unwrap_or_default(),
                        hint: command["input"]["hint"]
                            .as_str()
                            .map(str::trim)
                            .filter(|hint| !hint.is_empty()),
                    })
                })
                .collect(),
        ),
        "usage_update" => match (update["used"].as_u64(), update["size"].as_u64()) {
            (Some(used), Some(size)) => SessionUpdate::Usage { used, size },
            _ => SessionUpdate::Other(kind),
        },
        _ => SessionUpdate::Other(kind),
    };
    Ok(update)
}

/// The tool calls of one prompt, each kept whole across its partial changes.
#[derive(Default)]
pub struct ToolCalls(HashMap<String, ToolCall>);

/// Everything the agent has reported about one tool call so far, including
/// fields outside the protocol that an agent adds.
#[derive(Clone, Debug)]
pub struct ToolCall {
    fields: Value,
    patches: Patches,
}

impl Default for ToolCall {
    fn default() -> Self {
        Self {
            fields: Value::Object(Map::new()),
            patches: Patches::default(),
        }
    }
}

impl ToolCalls {
    /// Apply an announcement or a change and return the whole call.
    pub fn merge(&mut self, id: &str, fields: &Value) -> &ToolCall {
        let call = self.0.entry(id.into()).or_default();
        if let (Value::Object(known), Some(fields)) = (&mut call.fields, fields.as_object()) {
            for (name, value) in fields {
                if !value.is_null() {
                    known.insert(name.clone(), value.clone());
                }
            }
        }
        call
    }

    pub fn get(&self, id: &str) -> Option<&ToolCall> {
        self.0.get(id)
    }

    /// Whether `fields` only repeats what the known call already holds. The
    /// update's own kind (`tool_call` or `tool_call_update`) is no change.
    pub fn repeats(&self, id: &str, fields: &Value) -> bool {
        self.0.get(id).is_some_and(|known| {
            fields.as_object().is_some_and(|incoming| {
                incoming
                    .iter()
                    .filter(|(name, value)| !value.is_null() && name.as_str() != "sessionUpdate")
                    .all(|(name, value)| known.field(name) == value)
            })
        })
    }

    /// Forget a call that reached its end.
    pub fn remove(&mut self, id: &str) -> Option<ToolCall> {
        self.0.remove(id)
    }

    /// A Turn that ends leaves no call running. One the agent never ended is
    /// interrupted when the Turn was, as T3 Code shows it, and otherwise
    /// unconfirmed, since nothing reported its result; a denied one stays
    /// declined. A shutdown leaves them to startup recovery. Returns each
    /// call's id and last event, built from the item the adapter shows for it.
    pub fn settle_open(
        &mut self,
        end: &Result<Option<TurnEnd>, String>,
        requests: &OpenRequests,
        shown: impl Fn(&str, &ToolCall, bool) -> (ItemKind, String, WorkItem),
    ) -> Vec<(String, ProviderEvent)> {
        let status = match end {
            Ok(Some(TurnEnd {
                outcome: Outcome::Interrupted,
                ..
            })) => WorkStatus::Interrupted,
            Ok(Some(_)) | Err(_) => WorkStatus::Unconfirmed,
            Ok(None) => return vec![],
        };
        self.take_open()
            .into_iter()
            .map(|(id, call)| {
                let denied = requests.denied(&id);
                let (item_kind, text, mut work) = shown(&id, &call, denied);
                work.status = if denied { WorkStatus::Declined } else { status };
                let event = ProviderEvent::ItemUpdated {
                    completed: true,
                    reference: id.clone(),
                    item_kind,
                    text,
                    work: Some(work),
                };
                (id, event)
            })
            .collect()
    }

    /// Take every call that never reached its end, ordered by id, so the
    /// Turn that ends can settle each one.
    pub fn take_open(&mut self) -> Vec<(String, ToolCall)> {
        let mut open: Vec<_> = self.0.drain().collect();
        open.sort_by(|(left, _), (right, _)| left.cmp(right));
        open
    }
}

impl ToolCall {
    /// The call as one object of the fields reported so far.
    pub fn fields(&self) -> &Value {
        &self.fields
    }
    /// What `tool_item::item` keeps of this call's edits.
    pub fn patches(&self) -> &Patches {
        &self.patches
    }
    pub fn field(&self, name: &str) -> &Value {
        &self.fields[name]
    }
    pub fn title(&self) -> &str {
        self.field("title").as_str().unwrap_or("")
    }
    /// `read`, `edit`, `delete`, `move`, `search`, `execute`, `think`, `fetch`
    /// or `other`; empty until the agent says.
    pub fn kind(&self) -> &str {
        self.field("kind").as_str().unwrap_or("")
    }
    /// `pending`, `in_progress`, `completed` or `failed`; a call announced
    /// without a status is pending.
    pub fn status(&self) -> &str {
        self.field("status").as_str().unwrap_or("pending")
    }
    pub fn ended(&self) -> bool {
        matches!(self.status(), "completed" | "failed")
    }
    pub fn content(&self) -> &[Value] {
        self.field("content")
            .as_array()
            .map_or(&[], |content| content.as_slice())
    }
    pub fn locations(&self) -> &[Value] {
        self.field("locations")
            .as_array()
            .map_or(&[], |locations| locations.as_slice())
    }
    pub fn raw_input(&self) -> &Value {
        self.field("rawInput")
    }
    pub fn raw_output(&self) -> &Value {
        self.field("rawOutput")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tool_call_change_keeps_the_fields_it_does_not_mention() {
        let mut calls = ToolCalls::default();
        calls.merge(
            "t1",
            &json!({"sessionUpdate":"tool_call","toolCallId":"t1","title":"Write a.txt",
                    "kind":"edit","rawInput":{"path":"a.txt"},"name":"write_file"}),
        );
        let call = calls.merge(
            "t1",
            &json!({"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed",
                    "title":null,"content":[{"type":"diff","path":"a.txt","newText":"hi"}]}),
        );
        assert_eq!(call.title(), "Write a.txt");
        assert_eq!(call.kind(), "edit");
        assert_eq!(call.status(), "completed");
        assert!(call.ended());
        assert_eq!(call.raw_input()["path"], "a.txt");
        assert_eq!(call.field("name"), "write_file");
        assert_eq!(call.content().len(), 1);
    }

    #[test]
    fn available_commands_are_read_with_their_input_hint() {
        let params = json!({"sessionId": "s1", "update": {
            "sessionUpdate": "available_commands_update",
            "availableCommands": [
                {"name": "goal", "description": "Set a goal", "input": {"hint": "objective"}},
                {"name": "probe-echo", "description": "Internal probe skill."},
                {"name": " ", "description": "nameless"}
            ]
        }});
        let (_, update) = session_update(&params).unwrap();
        assert_eq!(
            update,
            SessionUpdate::AvailableCommands(vec![
                AvailableCommand {
                    name: "goal",
                    description: "Set a goal",
                    hint: Some("objective")
                },
                AvailableCommand {
                    name: "probe-echo",
                    description: "Internal probe skill.",
                    hint: None
                },
            ])
        );
    }

    #[test]
    fn updates_are_read_by_kind() {
        let read = |update: Value| {
            let params = json!({"sessionId": "s1", "update": update});
            session_update(&params).map(|(session, update)| {
                assert_eq!(session, "s1");
                format!("{update:?}")
            })
        };
        assert_eq!(
            read(
                json!({"sessionUpdate":"agent_message_chunk","messageId":"m1",
                        "content":{"type":"text","text":"Hi"}})
            )
            .unwrap(),
            r#"MessageChunk { text: "Hi", message_id: Some("m1") }"#
        );
        assert_eq!(
            read(json!({"sessionUpdate":"usage_update","used":12,"size":100})).unwrap(),
            "Usage { used: 12, size: 100 }"
        );
        assert_eq!(
            read(json!({"sessionUpdate":"plan","entries":[
                {"content":"One","priority":"high","status":"in_progress"}]}))
            .unwrap(),
            r#"Plan([PlanEntry { content: "One", status: "in_progress" }])"#
        );
        assert_eq!(
            read(json!({"sessionUpdate":"session_info_update","title":"T"})).unwrap(),
            r#"Other("session_info_update")"#
        );
        assert!(read(json!({"sessionUpdate":"tool_call"})).is_err());
        assert!(session_update(&json!({"update":{"sessionUpdate":"plan"}})).is_err());
    }
}
