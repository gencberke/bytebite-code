//! Claude Code's own subagents (GEN-68, docs/specs/provider-subagents.md): the launching
//! `Agent` call names a child, `task_*` frames report its progress and end, and frames whose
//! `parent_tool_use_id` names a launching call are its activity.

use crate::hosted_tool::HostedTools;
use bytebite_code_contracts::{ItemKind, SubagentState, ToolAction, WorkItem, WorkStatus};
use bytebite_code_provider::protocol::{ProviderEvent, SubagentEvent};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Tool calls a background child has open between Turns, bounded so a child that never
/// returns its results cannot grow the map without end.
const CHILD_TOOLS: usize = 256;

type Tool = (String, String, Option<ToolAction>);

/// Launching tool names: `Agent`, and `Task` in older releases.
fn launches_child(name: &str) -> bool {
    matches!(name, "Agent" | "Task")
}

/// Children known to one runtime. Entries live as long as the runtime, bounded by the
/// launches the model made in it.
#[derive(Default)]
pub(crate) struct Subagents {
    /// Launching call id to whether it was backgrounded.
    launches: HashMap<String, bool>,
    /// `task_id` to launching call id.
    tasks: HashMap<String, String>,
    terminal: HashSet<String>,
    /// A background child's open tool calls between Turns: input, title and action for the
    /// result, which carries none of them.
    tools: HashMap<(String, String), Tool>,
    // A task update can report the child ended before its last hosted result arrives.
    hosted_tools: HostedTools,
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn subagent(reference: &str, change: impl FnOnce(&mut SubagentEvent)) -> ProviderEvent {
    let mut event = SubagentEvent {
        reference: reference.into(),
        ..SubagentEvent::default()
    };
    change(&mut event);
    ProviderEvent::Subagent { event }
}

fn non_empty(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

impl Subagents {
    // Both the Turn reader and the idle reader can receive either half.
    // Never borrow metadata from a root tool or a different child.
    pub(super) fn remember_tool(&mut self, child: &str, id: &str, tool: Tool) {
        if self.tools.len() < CHILD_TOOLS {
            self.tools.entry((child.into(), id.into())).or_insert(tool);
        }
    }

    pub(super) fn finish_tool(&mut self, child: &str, id: &str) -> Option<Tool> {
        self.tools.remove(&(child.into(), id.into()))
    }

    /// Hosted calls can finish between Turns, under the same child that started them.
    pub(super) fn hosted_tool(&mut self, child: &str, block: &Value) -> Option<ProviderEvent> {
        self.hosted_tools.observe(Some(child), block, CHILD_TOOLS)
    }

    /// The launching call a child frame belongs to, when it names a known launch.
    pub fn child_of(&self, frame: &Value) -> Option<String> {
        frame["parent_tool_use_id"]
            .as_str()
            .filter(|parent| self.launches.contains_key(*parent))
            .map(str::to_owned)
    }

    /// A launching `Agent` call records a child instead of a tool row. `parent` is the child
    /// whose frame carried the call, for a child launched from inside a child.
    pub fn launch(
        &mut self,
        tool_id: &str,
        name: &str,
        input: &Value,
        parent: Option<String>,
    ) -> Option<ProviderEvent> {
        if !launches_child(name) {
            return None;
        }
        let background = input["run_in_background"] == true;
        self.launches.insert(tool_id.into(), background);
        Some(subagent(tool_id, |event| {
            event.parent = parent;
            event.title = non_empty(&input["description"]);
            event.role = non_empty(&input["subagent_type"]);
            event.brief = non_empty(&input["prompt"]);
            event.model = non_empty(&input["model"]);
            // A backgrounded child outlives its Turn; any other one ends with it.
            event.background = background.then_some(true);
            event.state = Some(SubagentState::Running);
        }))
    }

    /// The launching call's result settles a foreground child; a backgrounded launch returns
    /// at once and its result says nothing about the child. `None` when `tool_id` is no launch.
    pub fn launch_result(
        &mut self,
        tool_id: &str,
        failed: bool,
        content: &Value,
    ) -> Option<Option<ProviderEvent>> {
        let background = *self.launches.get(tool_id)?;
        if background || self.terminal.contains(tool_id) {
            return Some(None);
        }
        self.terminal.insert(tool_id.into());
        let text = non_empty(&Value::String(text_of(content)));
        Some(Some(subagent(tool_id, |event| {
            if failed {
                event.state = Some(SubagentState::Failed);
                event.failure = text;
            } else {
                event.state = Some(SubagentState::Completed);
                event.result = text;
            }
        })))
    }

    /// The child a `can_use_tool` request belongs to, by its `agent_id` (the child's task).
    pub fn request_owner(&self, request: &Value) -> Option<String> {
        request["agent_id"]
            .as_str()
            .and_then(|task| self.tasks.get(task))
            .cloned()
    }

    /// `task_started`, `task_progress`, `task_updated` and `task_notification` for a known
    /// launch. Shell tasks and unknown launches yield nothing.
    pub fn observe_task(&mut self, frame: &Value) -> Option<ProviderEvent> {
        if frame["type"] != "system" {
            return None;
        }
        let subtype = frame["subtype"].as_str()?;
        if subtype == "task_started" {
            let tool_id = frame["tool_use_id"].as_str()?;
            let background = self.launches.get_mut(tool_id)?;
            *background |= frame["is_backgrounded"] == true;
            let background = *background;
            let task = frame["task_id"].as_str()?;
            let reopen = self.tasks.contains_key(task) && self.terminal.remove(tool_id);
            self.tasks.insert(task.into(), tool_id.into());
            return Some(subagent(tool_id, |event| {
                event.title = non_empty(&frame["description"]);
                event.background = background.then_some(true);
                event.reopen = reopen;
                event.state = Some(SubagentState::Running);
            }));
        }
        let task = frame["task_id"].as_str()?;
        let tool_id = self.tasks.get(task)?.clone();
        match subtype {
            "task_progress" => Some(subagent(&tool_id, |event| {
                event.progress = non_empty(&frame["description"]).or_else(|| {
                    non_empty(&frame["last_tool_name"]).map(|tool| format!("Last used {tool}"))
                });
                event.total_tokens = frame["usage"]["total_tokens"].as_u64();
            })),
            "task_updated" | "task_notification" => {
                let details = if subtype == "task_updated" {
                    &frame["patch"]
                } else {
                    frame
                };
                let state = match details["status"].as_str()? {
                    "completed" => SubagentState::Completed,
                    "failed" => SubagentState::Failed,
                    "stopped" | "killed" => SubagentState::Stopped,
                    _ => return None,
                };
                self.terminal.insert(tool_id.clone());
                let summary = non_empty(&details["summary"]);
                Some(subagent(&tool_id, |event| {
                    event.state = Some(state);
                    if state == SubagentState::Failed {
                        event.failure = summary.or_else(|| non_empty(&details["error"]));
                    } else {
                        event.result = summary;
                    }
                    event.total_tokens = details["usage"]["total_tokens"].as_u64();
                }))
            }
            _ => None,
        }
    }

    /// A background child's frame between Turns, as child activity: its text, its tool calls
    /// and results, and the children it launches. The Turn's reader handles child frames while a
    /// Turn is active.
    pub fn idle_frame(&mut self, frame: &Value, workspace: &Path) -> Vec<ProviderEvent> {
        let Some(child) = self.child_of(frame) else {
            return vec![];
        };
        let mut launches = vec![];
        let mut events = vec![];
        let content = frame["message"]["content"].as_array();
        match frame["type"].as_str() {
            Some("assistant") => {
                let id = frame["message"]["id"].as_str().unwrap_or("idle");
                for (position, block) in content.into_iter().flatten().enumerate() {
                    match block["type"].as_str() {
                        Some("text") => events.push(ProviderEvent::ItemUpdated {
                            completed: true,
                            reference: format!("{id}:{position}"),
                            item_kind: ItemKind::AssistantMessage,
                            text: block["text"].as_str().unwrap_or("").into(),
                            work: None,
                        }),
                        Some("thinking") => {
                            let text = block["thinking"].as_str().unwrap_or("");
                            if !text.is_empty() {
                                events.push(ProviderEvent::ItemUpdated {
                                    completed: true,
                                    reference: format!("{id}:{position}"),
                                    item_kind: ItemKind::Reasoning,
                                    text: text.into(),
                                    work: None,
                                });
                            }
                        }
                        Some("tool_use") => {
                            let Some(tool_id) = block["id"].as_str() else {
                                continue;
                            };
                            let name = block["name"].as_str().unwrap_or("Tool");
                            let input = &block["input"];
                            if let Some(launch) =
                                self.launch(tool_id, name, input, Some(child.clone()))
                            {
                                launches.push(launch);
                                continue;
                            }
                            let (title, action) =
                                super::tool_action::describe(name, input, workspace);
                            let text = input.to_string();
                            self.remember_tool(
                                &child,
                                tool_id,
                                (title.clone(), text.clone(), action.clone()),
                            );
                            events.push(tool_event(
                                tool_id,
                                text,
                                (title, action),
                                WorkStatus::Running,
                                "",
                            ));
                        }
                        _ => events.extend(self.hosted_tool(&child, block)),
                    }
                }
            }
            Some("user") => {
                for block in content.into_iter().flatten() {
                    if block["type"] != "tool_result" {
                        continue;
                    }
                    let Some(tool_id) = block["tool_use_id"].as_str() else {
                        continue;
                    };
                    let failed = block["is_error"] == true;
                    if let Some(settled) = self.launch_result(tool_id, failed, &block["content"]) {
                        launches.extend(settled);
                        continue;
                    }
                    let status = if failed {
                        WorkStatus::Failed
                    } else {
                        WorkStatus::Succeeded
                    };
                    let (title, text, action) = self
                        .finish_tool(&child, tool_id)
                        .unwrap_or_else(|| ("Tool".into(), String::new(), None));
                    let output = bytebite_code_provider::tool_output::readable(&block["content"]);
                    events.push(tool_event(tool_id, text, (title, action), status, &output));
                }
            }
            _ => {}
        }
        launches
            .into_iter()
            .chain(events.into_iter().map(|event| ProviderEvent::Child {
                child: child.clone(),
                event: Box::new(event),
            }))
            .collect()
    }
}

fn tool_event(
    tool_id: &str,
    text: String,
    (title, action): (String, Option<ToolAction>),
    status: WorkStatus,
    output: &str,
) -> ProviderEvent {
    ProviderEvent::ItemUpdated {
        completed: status != WorkStatus::Running,
        reference: tool_id.into(),
        item_kind: ItemKind::Tool,
        text,
        work: Some(WorkItem {
            title,
            status,
            output: output.into(),
            output_dropped_bytes: 0,
            action,
            changes: vec![],
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Gemini round 1 #14: a background child's tool between Turns keeps its input when its
    /// result arrives, and its thinking is its activity, as during a Turn.
    #[test]
    fn a_background_childs_work_between_turns_keeps_its_input_and_thinking() {
        let mut subagents = Subagents::default();
        subagents.launch(
            "agent-b",
            "Agent",
            &json!({"description":"Pong","run_in_background":true}),
            None,
        );
        let workspace = Path::new("/workspace");
        let mut events = subagents.idle_frame(
            &json!({"type":"assistant","parent_tool_use_id":"agent-b","message":{"id":"m","content":[
                {"type":"thinking","thinking":"Check the flaky ones."},
                {"type":"tool_use","id":"grep-1","name":"Grep","input":{"pattern":"flaky"}}]}}),
            workspace,
        );
        events.extend(subagents.idle_frame(
            &json!({"type":"user","parent_tool_use_id":"agent-b","message":{"content":[
                {"type":"tool_result","tool_use_id":"grep-1","content":"pause.rs:12"}]}}),
            workspace,
        ));
        let updates: Vec<(ItemKind, String, bool)> = events
            .into_iter()
            .filter_map(|event| match event {
                ProviderEvent::Child { event, .. } => match *event {
                    ProviderEvent::ItemUpdated {
                        item_kind,
                        text,
                        completed,
                        ..
                    } => Some((item_kind, text, completed)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let input = json!({"pattern":"flaky"}).to_string();
        assert_eq!(
            updates,
            [
                (ItemKind::Reasoning, "Check the flaky ones.".into(), true),
                (ItemKind::Tool, input.clone(), false),
                (ItemKind::Tool, input, true),
            ]
        );
    }

    #[test]
    fn a_childs_hosted_tool_accepts_its_late_result_once() {
        let mut subagents = Subagents::default();
        let child = "agent-b";
        let workspace = Path::new("/workspace");
        subagents.launch(child, "Agent", &json!({"run_in_background":true}), None);
        subagents.observe_task(&json!({"type":"system","subtype":"task_started","task_id":"task-b","tool_use_id":child}));
        let start = json!({"type":"server_tool_use","id":"advisor-1","name":"advisor","input":{"prompt":"Review"}});
        let Some(ProviderEvent::ItemUpdated {
            reference,
            text,
            completed: false,
            ..
        }) = subagents.hosted_tool(child, &start)
        else {
            panic!("the child did not start a hosted call");
        };
        subagents.observe_task(&json!({"type":"system","subtype":"task_updated","task_id":"task-b","patch":{"status":"completed"}}));
        let snapshot = |content: Value| json!({"type":"assistant","parent_tool_use_id":child,"message":{"id":"m","content":content}});
        let result = |text| json!({"type":"advisor_tool_result","tool_use_id":"advisor-1","content":{"type":"advisor_result","text":text}});
        let late = subagents.idle_frame(&snapshot(json!([result("Late answer")])), workspace);
        let [
            ProviderEvent::Child {
                child: owner,
                event,
            },
        ] = late.as_slice()
        else {
            panic!("expected one update for the child's already-started call: {late:?}");
        };
        assert_eq!(owner, child);
        assert!(matches!(event.as_ref(), ProviderEvent::ItemUpdated {
            reference: actual, text: input, completed: true, work: Some(work), ..
        } if *actual == reference && *input == text && work.output == "Late answer"));
        subagents.observe_task(&json!({"type":"system","subtype":"task_notification","task_id":"task-b","status":"completed"}));
        let replay = subagents.idle_frame(&snapshot(json!([start, result("Replay")])), workspace);
        assert!(
            replay.is_empty(),
            "a delayed replay cannot reopen or replace the result: {replay:?}"
        );
    }
}
