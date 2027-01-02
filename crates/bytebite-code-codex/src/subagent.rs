//! Codex's own subagents (GEN-68, docs/specs/provider-subagents.md): `spawnAgent` and
//! `subAgentActivity` link a child thread to the parent's Turn, `agentsStates` and the child's
//! own `turn/completed` report its state, and the child thread's Items are its activity.

use bytebite_code_contracts::{ItemKind, SubagentState, WorkItem, WorkStatus};
use bytebite_code_provider::protocol::{ProviderEvent, SUBAGENT_WAIT_TITLE, SubagentEvent};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
struct Child {
    /// The child's own Turn, once one of its messages named it, for Stop.
    turn: Option<String>,
    /// Previous Turns of this child in the current parent Turn. Even a
    /// replayed start must not redirect Stop to one of them.
    retired: HashSet<String>,
    terminal: bool,
    // Creation activity can precede the spawn's completion. Its resolved settings take
    // precedence over any requested values on the spawn.
    resolved_model: bool,
    resolved_effort: bool,
}

/// Children linked to one parent Turn, keyed by their thread id. Bounded by the children the
/// Turn launched; a new Turn starts empty.
#[derive(Default)]
pub(crate) struct Subagents {
    children: HashMap<String, Child>,
}

/// The last segment of an `agentPath` in title case: `/root/say_hello` is "Say Hello".
fn title(path: &str) -> Option<String> {
    let name = path.rsplit('/').find(|segment| !segment.is_empty())?;
    let words: Vec<String> = name
        .split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect())
                .unwrap_or_default()
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn agent_state(status: &str) -> Option<SubagentState> {
    Some(match status {
        "pendingInit" | "running" => SubagentState::Running,
        "completed" => SubagentState::Completed,
        "errored" | "notFound" => SubagentState::Failed,
        "interrupted" | "shutdown" => SubagentState::Stopped,
        _ => return None,
    })
}

impl Subagents {
    pub fn owns(&self, thread: &str) -> bool {
        self.children.contains_key(thread)
    }

    pub fn accepts_turn(&self, thread: &str, turn: Option<&str>, started: bool) -> bool {
        let (Some(child), Some(turn)) = (self.children.get(thread), turn) else {
            return true;
        };
        !child.retired.contains(turn)
            && (started || child.turn.as_deref().is_none_or(|current| current == turn))
    }

    /// Remembers the child's own Turn; returns it when it is new while the parent is stopping,
    /// so a child Turn that starts after Stop is interrupted too.
    pub fn note_turn(&mut self, thread: &str, turn: Option<&str>) -> Option<String> {
        let child = self.children.get_mut(thread)?;
        let turn = turn?;
        if child.turn.as_deref() == Some(turn) {
            return None;
        }
        if let Some(previous) = child.turn.replace(turn.into()) {
            child.retired.insert(previous);
        }
        (!child.terminal).then(|| turn.into())
    }

    /// Running children with a known Turn, for the parent's Stop.
    pub fn running_turns(&self) -> Vec<(String, String)> {
        self.children
            .iter()
            .filter(|(_, child)| !child.terminal)
            .filter_map(|(thread, child)| Some((thread.clone(), child.turn.clone()?)))
            .collect()
    }

    fn report(
        &mut self,
        thread: &str,
        change: impl FnOnce(&mut SubagentEvent, &mut Child),
    ) -> ProviderEvent {
        let child = self.children.entry(thread.into()).or_default();
        let mut event = SubagentEvent {
            reference: thread.into(),
            ..SubagentEvent::default()
        };
        change(&mut event, child);
        if let Some(state) = event.state {
            if child.terminal && !state.is_terminal() {
                event.reopen = true;
                // Parent activity can announce the next job before we know its Turn id.
                if let Some(previous) = child.turn.take() {
                    child.retired.insert(previous);
                }
            }
            child.terminal = state.is_terminal();
        }
        ProviderEvent::Subagent { event }
    }

    /// Preview only a tool's title at start or a complete public message. Streaming
    /// output and reasoning stay in the child's own activity.
    pub fn progress(&self, thread: &str, item: &ProviderEvent) -> Option<ProviderEvent> {
        if self.children.get(thread)?.terminal {
            return None;
        }
        let preview = match item {
            ProviderEvent::ItemUpdated {
                completed: false,
                work: Some(work),
                ..
            } => &work.title,
            ProviderEvent::ItemUpdated {
                completed: true,
                item_kind: ItemKind::AssistantMessage,
                text,
                ..
            } => text,
            _ => return None,
        }
        .trim();
        (!preview.is_empty()).then(|| ProviderEvent::Subagent {
            event: SubagentEvent {
                reference: thread.into(),
                progress: Some(preview.chars().take(300).collect()),
                ..SubagentEvent::default()
            },
        })
    }

    /// A collaboration Item: `subAgentActivity` or `collabAgentToolCall`. `None` for any other
    /// Item. `carrier` is the child whose thread carried it, for a child launched by a child.
    pub fn observe(
        &mut self,
        native: &Value,
        completed: bool,
        carrier: Option<&str>,
    ) -> Option<Vec<ProviderEvent>> {
        match native["type"].as_str()? {
            "subAgentActivity" => {
                let thread = native["agentThreadId"].as_str()?.to_owned();
                let known = self.children.get(&thread).map(|child| child.terminal);
                let state = match native["kind"].as_str() {
                    // A started activity names a new child, or new work for a settled one; the
                    // same activity's completion and a running child's repeat only name it.
                    Some("started") if known == Some(true) && !completed => {
                        Some(SubagentState::Running)
                    }
                    Some("started") if known.is_none() => Some(SubagentState::Running),
                    Some("started") => None,
                    Some("completed") => Some(SubagentState::Completed),
                    Some("interrupted") => Some(SubagentState::Stopped),
                    _ => return Some(vec![]),
                };
                Some(vec![self.report(&thread, |event, child| {
                    event.parent = carrier.map(str::to_owned);
                    event.title = native["agentPath"].as_str().and_then(title);
                    if native["kind"] == "started" {
                        event.model = text(&native["model"]);
                        event.effort = text(&native["reasoningEffort"]);
                        child.resolved_model |= event.model.is_some();
                        child.resolved_effort |= event.effort.is_some();
                    }
                    event.state = state;
                })])
            }
            "collabAgentToolCall" => {
                let tool = native["tool"].as_str().unwrap_or("");
                let mut events = vec![];
                if tool == "spawnAgent" {
                    for thread in native["receiverThreadIds"].as_array().into_iter().flatten() {
                        let Some(thread) = thread.as_str() else {
                            continue;
                        };
                        let known = self.owns(thread);
                        events.push(self.report(thread, |event, child| {
                            event.parent = carrier.map(str::to_owned);
                            event.brief = text(&native["prompt"]);
                            if !child.resolved_model {
                                event.model = text(&native["model"]);
                            }
                            if !child.resolved_effort {
                                event.effort = text(&native["reasoningEffort"]);
                            }
                            if !known {
                                event.state = Some(SubagentState::Running);
                            }
                        }));
                    }
                }
                for (thread, reported) in native["agentsStates"].as_object().into_iter().flatten() {
                    if !self.owns(thread) {
                        continue;
                    }
                    let Some(state) = reported["status"].as_str().and_then(agent_state) else {
                        continue;
                    };
                    if state == SubagentState::Running {
                        continue;
                    }
                    let message = text(&reported["message"]);
                    events.push(self.report(thread, |event, _| {
                        event.state = Some(state);
                        if state == SubagentState::Failed {
                            event.failure = message;
                        } else {
                            event.result = message;
                        }
                    }));
                }
                if tool != "spawnAgent"
                    && let Some(id) = native["id"].as_str()
                {
                    // A child's own collaboration call is the child's activity.
                    events.push(match carrier {
                        Some(child) => ProviderEvent::Child {
                            child: child.into(),
                            event: Box::new(collaboration_activity(
                                &format!("{child}:{id}"),
                                tool,
                                native,
                                completed,
                            )),
                        },
                        None => collaboration_activity(id, tool, native, completed),
                    });
                }
                Some(events)
            }
            _ => None,
        }
    }

    /// The child's own new Turn started: new work reopens a settled child (`sendInput`,
    /// `resumeAgent`, `followupTask`). A repeat of the Turn it already had changes nothing.
    pub fn child_turn_started(
        &mut self,
        thread: &str,
        turn: Option<&str>,
    ) -> Option<ProviderEvent> {
        let child = self.children.get(thread)?;
        let turn = turn?;
        if !child.terminal || child.turn.as_deref() == Some(turn) {
            return None;
        }
        Some(self.report(thread, |event, _| {
            event.state = Some(SubagentState::Running)
        }))
    }

    /// The child's own Turn ended. A state `agentsStates` already reported stands.
    pub fn child_turn_completed(&mut self, thread: &str, status: &str) -> Option<ProviderEvent> {
        if self.children.get(thread)?.terminal {
            return None;
        }
        let state = match status {
            "completed" => SubagentState::Completed,
            "interrupted" => SubagentState::Stopped,
            "failed" => SubagentState::Failed,
            _ => return None,
        };
        Some(self.report(thread, |event, _| event.state = Some(state)))
    }
}

/// A `wait`, `sendInput`, `closeAgent` or other collaboration call is an ordinary activity of
/// the parent.
fn collaboration_activity(id: &str, tool: &str, native: &Value, completed: bool) -> ProviderEvent {
    let title = match tool {
        "wait" => SUBAGENT_WAIT_TITLE,
        "sendInput" => "Send input to a subagent",
        "closeAgent" => "Close a subagent",
        "resumeAgent" => "Resume a subagent",
        other => other,
    };
    let status = match native["status"].as_str() {
        Some("completed") => WorkStatus::Succeeded,
        Some("failed") => WorkStatus::Failed,
        _ if completed => WorkStatus::Succeeded,
        _ => WorkStatus::Running,
    };
    ProviderEvent::ItemUpdated {
        completed: status != WorkStatus::Running,
        reference: id.into(),
        item_kind: ItemKind::Tool,
        text: String::new(),
        work: Some(WorkItem {
            title: title.into(),
            status,
            output: String::new(),
            output_dropped_bytes: 0,
            action: None,
            changes: vec![],
        }),
    }
}

/// Item ids are the child thread's own; two children's ids stay apart within the Turn.
pub(crate) fn child_params(thread: &str, params: &Value) -> Value {
    let mut params = params.clone();
    let scoped = |id: &Value| json!(format!("{thread}:{}", id.as_str().unwrap_or("")));
    if params["itemId"].is_string() {
        params["itemId"] = scoped(&params["itemId"]);
    }
    if params["item"]["id"].is_string() {
        params["item"]["id"] = scoped(&params["item"]["id"]);
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_come_from_the_agent_path() {
        assert_eq!(title("/root/ping").as_deref(), Some("Ping"));
        assert_eq!(title("/root/a/say_hello").as_deref(), Some("Say Hello"));
        assert_eq!(title("/"), None);
    }
}
