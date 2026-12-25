//! Tool calls Claude executes on the service, reported in assistant snapshots.

use bytebite_code_contracts::{ItemKind, ToolAction, ToolActionKind, WorkItem, WorkStatus};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet, hash_map::Entry};

type CallId = (Option<String>, String);

#[derive(Default)]
pub(super) struct HostedTools {
    // The child's calls can start during its parent's Turn and finish between Turns.
    pending: HashMap<CallId, Call>,
    // Retain only the identity after settlement, since a replay can arrive after the child ends.
    settled: HashSet<CallId>,
}

struct Call {
    name: String,
    input: String,
    action: Option<ToolAction>,
}

impl Call {
    fn event(&self, id: &str, status: WorkStatus, output: String) -> ProviderEvent {
        // Shell disclosures read their literal command from the title. Keep the
        // original family for result matching without duplicating the command.
        let (title, text) = if self.name == "bash_code_execution" && self.action.is_some() {
            (self.input.clone(), String::new())
        } else {
            (self.name.clone(), self.input.clone())
        };
        let action = crate::tool_action::with_exit(self.action.clone(), &output, status);
        ProviderEvent::ItemUpdated {
            completed: status != WorkStatus::Running,
            // Keep the service call id distinct from the client tool id.
            reference: format!("claude-hosted:{id}"),
            item_kind: ItemKind::Tool,
            text,
            work: Some(WorkItem {
                title,
                status,
                output,
                output_dropped_bytes: 0,
                action,
                changes: vec![],
            }),
        }
    }
}

impl HostedTools {
    pub(super) fn observe(
        &mut self,
        child: Option<&str>,
        block: &Value,
        pending_limit: usize,
    ) -> Option<ProviderEvent> {
        let kind = block["type"].as_str()?;
        if kind == "server_tool_use" {
            let id = block["id"].as_str().filter(|id| !id.is_empty())?;
            let name = block["name"].as_str()?;
            let family = tool_family(name)?;
            let key = (child.map(str::to_owned), id.to_owned());
            if self.pending.len() >= pending_limit || self.settled.contains(&key) {
                return None;
            }
            let Entry::Vacant(entry) = self.pending.entry(key) else {
                return None;
            };
            let input = &block["input"];
            let action = match family {
                "web_search" => input["query"]
                    .as_str()
                    .map(|query| ToolAction::new(ToolActionKind::Web, query, None)),
                "web_fetch" => input["url"]
                    .as_str()
                    .map(|url| ToolAction::new(ToolActionKind::Read, url, None)),
                "bash_code_execution" => input["command"]
                    .as_str()
                    .filter(|command| !command.trim().is_empty())
                    .map(|command| ToolAction::new(ToolActionKind::Command, command, None)),
                _ => None,
            };
            let call = Call {
                name: name.into(),
                input: visible_input(family, input),
                action,
            };
            let event = call.event(id, WorkStatus::Running, String::new());
            entry.insert(call);
            return Some(event);
        }

        let name = kind.strip_suffix("_tool_result")?;
        let id = block["tool_use_id"].as_str()?;
        let key = (child.map(str::to_owned), id.to_owned());
        let call = self.pending.get(&key)?;
        // A different hosted tool's result cannot settle the call even if it names its id.
        if tool_family(&call.name)? != name {
            return None;
        }
        let content = &block["content"];
        let failed = content["type"]
            .as_str()
            .and_then(|kind| kind.strip_suffix("_tool_result_error"))
            == Some(name);
        let (status, output) = if failed {
            let output = lines(content, &["error_code", "message"]);
            if output.trim().is_empty() {
                return None;
            }
            (WorkStatus::Failed, output)
        } else {
            visible_result(name, content)?
        };
        let event = call.event(id, status, output);
        self.pending.remove(&key);
        self.settled.insert(key);
        Some(event)
    }
}

fn tool_family(name: &str) -> Option<&str> {
    match name {
        "advisor"
        | "web_search"
        | "web_fetch"
        | "bash_code_execution"
        | "code_execution"
        | "text_editor_code_execution"
        | "tool_search" => Some(name),
        "tool_search_tool_bm25" | "tool_search_tool_regex" => Some("tool_search"),
        _ => None,
    }
}

// Present arguments and results people can read, never server metadata or encoded payloads.
fn visible_input(name: &str, input: &Value) -> String {
    let fields: &[&str] = match name {
        "advisor" => &["question", "prompt"],
        "web_search" | "tool_search" => &["query"],
        "web_fetch" => &["url"],
        "code_execution" => &["code"],
        "bash_code_execution" => return input["command"].as_str().unwrap_or_default().into(),
        "text_editor_code_execution" => &["command", "path", "file_text", "old_str", "new_str"],
        _ => &[],
    };
    let selected: Map<String, Value> = fields
        .iter()
        .filter_map(|&field| {
            let value = input[field].as_str()?;
            Some((field.into(), Value::String(value.into())))
        })
        .collect();
    if selected.is_empty() {
        String::new()
    } else {
        Value::Object(selected).to_string()
    }
}

fn visible_result(name: &str, content: &Value) -> Option<(WorkStatus, String)> {
    let kind = content["type"].as_str();
    let output = match (name, kind) {
        ("advisor", Some("advisor_result")) => content["text"].as_str()?.into(),
        ("web_search", None) => content
            .as_array()?
            .iter()
            .map(|result| {
                (result["type"] == "web_search_result").then_some(())?;
                Some(format!(
                    "{}\n{}",
                    result["title"].as_str()?,
                    result["url"].as_str()?
                ))
            })
            .collect::<Option<Vec<_>>>()?
            .join("\n\n"),
        ("web_fetch", Some("web_fetch_result")) => content["url"].as_str()?.into(),
        ("tool_search", Some("tool_search_tool_search_result")) => content["tool_references"]
            .as_array()?
            .iter()
            .map(|result| {
                (result["type"] == "tool_reference").then_some(())?;
                result["tool_name"].as_str()
            })
            .collect::<Option<Vec<_>>>()?
            .join("\n"),
        ("code_execution", Some("code_execution_result" | "encrypted_code_execution_result"))
        | ("bash_code_execution", Some("bash_code_execution_result")) => {
            let code = content["return_code"].as_i64()?;
            let status = if code == 0 {
                WorkStatus::Succeeded
            } else {
                WorkStatus::Failed
            };
            let mut output = format!("Exit code: {code}");
            let text = lines(content, &["stdout", "stderr"]);
            if !text.is_empty() {
                output.push('\n');
                output.push_str(&text);
            }
            return Some((status, output));
        }
        ("text_editor_code_execution", Some("text_editor_code_execution_view_result")) => {
            content["file_content"].as_str()?.into()
        }
        (
            "text_editor_code_execution",
            Some(
                "text_editor_code_execution_create_result"
                | "text_editor_code_execution_str_replace_result",
            ),
        ) => lines(content, &["file_content"]),
        _ => return None,
    };
    Some((WorkStatus::Succeeded, output))
}

fn lines(content: &Value, fields: &[&str]) -> String {
    fields
        .iter()
        .filter_map(|&field| content[field].as_str())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
