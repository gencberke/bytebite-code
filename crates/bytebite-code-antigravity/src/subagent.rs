//! Antigravity's own subagents (GEN-68, docs/specs/provider-subagents.md): an
//! `invoke_subagent` call launches children, calls whose `toolCallId` carries a child's prefix
//! before `:` are its activity, and the children end with the parent's Turn because agy reports
//! no individual end of its own. A successful kill_all stops the current children.

use bytebite_code_contracts::{SubagentFact, SubagentState};
use bytebite_code_provider::protocol::{ProviderEvent, SubagentEvent};
use serde_json::Value;
use std::collections::HashMap;

pub(crate) const LAUNCH_TOOL: &str = "invoke_subagent";

/// One Turn's children. Bounded by that Turn's launches and prefixes.
#[derive(Default)]
pub(crate) struct Subagents {
    /// Launching call id to the children it launched.
    launches: HashMap<String, Vec<String>>,
    /// Children in launch order, and whether each has ended.
    children: Vec<(String, bool)>,
    /// A call-id prefix to its child.
    prefixes: HashMap<String, String>,
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn report(reference: &str, change: impl FnOnce(&mut SubagentEvent)) -> ProviderEvent {
    let mut event = SubagentEvent {
        reference: reference.into(),
        ..SubagentEvent::default()
    };
    change(&mut event);
    ProviderEvent::Subagent { event }
}

/// The call's output, as the reason a failed launch gives.
fn output(fields: &Value) -> Option<String> {
    fields["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["content"]["text"].as_str())
        .map(str::trim)
        .find(|text| !text.is_empty())
        .map(str::to_owned)
        .or_else(|| text(&fields["rawOutput"]["error"]))
}

// agy wraps the launch JSON in prose. Read only the returned id, never the prompt.
fn conversation_id(fields: &Value) -> Option<String> {
    let raw = &fields["rawOutput"];
    text(&raw["conversationId"]).or_else(|| {
        raw.as_str()
            .into_iter()
            .chain(
                fields["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|entry| entry["content"]["text"].as_str()),
            )
            .find_map(|body| {
                let (_, tail) = body.split_once("\"conversationId\"")?;
                let value = tail.trim_start().strip_prefix(':')?.trim_start();
                serde_json::Deserializer::from_str(value)
                    .into_iter::<String>()
                    .next()?
                    .ok()
                    .filter(|id| !id.is_empty() && !id.contains(':'))
            })
    })
}

impl Subagents {
    /// Whether `id` is a launch this Turn already recorded.
    pub fn launched(&self, id: &str) -> bool {
        self.launches.contains_key(id)
    }

    /// An `invoke_subagent` call records its children instead of a tool row; `None` for any
    /// other call. Its completion is not the children's: they work after it returns. `parent`
    /// is the child whose prefix the launching call carries.
    pub fn launch(
        &mut self,
        id: &str,
        fields: &Value,
        parent: Option<String>,
    ) -> Option<Vec<ProviderEvent>> {
        let known = self.launches.contains_key(id);
        if !known && fields["name"] != LAUNCH_TOOL {
            return None;
        }
        let mut events = vec![];
        if !known {
            let input = &fields["rawInput"];
            // One launch may name several children (`Subagents`), or be one child.
            let specs: Vec<&Value> = match input["Subagents"].as_array() {
                Some(list) if !list.is_empty() => list.iter().collect(),
                _ => vec![input],
            };
            let several = specs.len() > 1;
            let mut references = vec![];
            for (index, spec) in specs.into_iter().enumerate() {
                let reference = if several {
                    format!("{id}/{index}")
                } else {
                    id.to_owned()
                };
                events.push(report(&reference, |event| {
                    event.parent.clone_from(&parent);
                    event.title = text(&spec["Role"]).or_else(|| text(&spec["TypeName"]));
                    event.brief = text(&spec["Prompt"]);
                    event.state = Some(SubagentState::Running);
                    event.unreported = vec![SubagentFact::Messages, SubagentFact::Outcome];
                }));
                self.children.push((reference.clone(), false));
                references.push(reference);
            }
            self.launches.insert(id.into(), references);
        }
        if fields["status"] == "failed" {
            let failure = output(fields);
            for reference in self.launches[id].clone() {
                self.end(&reference);
                events.push(report(&reference, |event| {
                    event.state = Some(SubagentState::Failed);
                    event.failure = failure.clone();
                }));
            }
        }
        if fields["status"] != "failed"
            && let [child] = self.launches[id].as_slice()
            && let Some(prefix) = conversation_id(fields)
        {
            self.prefixes.entry(prefix).or_insert_with(|| child.clone());
        }
        Some(events)
    }

    pub fn stop_all(&mut self) -> Vec<ProviderEvent> {
        self.settle(SubagentState::Stopped)
    }

    fn end(&mut self, reference: &str) {
        if let Some(child) = self
            .children
            .iter_mut()
            .find(|(known, _)| known == reference)
        {
            child.1 = true;
        }
    }

    /// The child a prefixed call belongs to, with any event that first records it: the
    /// launch whose call id is the prefix, else the only launched child no prefix claimed yet,
    /// else a child of its own. Calls are no child's while the Turn launched none.
    pub fn owner(&mut self, tool_call_id: &str) -> Option<(String, Option<ProviderEvent>)> {
        if self.launches.is_empty() {
            return None;
        }
        let (prefix, _) = tool_call_id.split_once(':')?;
        if prefix.is_empty() || self.launches.contains_key(tool_call_id) {
            return None;
        }
        if let Some(child) = self.prefixes.get(prefix) {
            return Some((child.clone(), None));
        }
        if let Some([child]) = self.launches.get(prefix).map(Vec::as_slice) {
            let child = child.clone();
            self.prefixes.insert(prefix.into(), child.clone());
            return Some((child, None));
        }
        // A launch that already failed or ended does no more work.
        let unclaimed: Vec<&String> = self
            .children
            .iter()
            .filter(|(_, ended)| !*ended)
            .map(|(child, _)| child)
            .filter(|child| !self.prefixes.values().any(|claimed| claimed == *child))
            .collect();
        if let [child] = unclaimed.as_slice() {
            let child = (*child).clone();
            self.prefixes.insert(prefix.into(), child.clone());
            return Some((child, None));
        }
        self.children.push((prefix.into(), false));
        self.prefixes.insert(prefix.into(), prefix.into());
        let event = report(prefix, |event| {
            event.state = Some(SubagentState::Running);
            event.unreported = vec![
                SubagentFact::Brief,
                SubagentFact::Messages,
                SubagentFact::Outcome,
            ];
        });
        Some((prefix.into(), Some(event)))
    }

    /// The parent's Turn settled: a child that never reported an end has ended, its outcome
    /// not reported; when the Turn settled without a reply its end is unknown.
    pub fn finish(&mut self, completed: bool) -> Vec<ProviderEvent> {
        let state = if completed {
            SubagentState::Ended
        } else {
            SubagentState::Unknown
        };
        self.settle(state)
    }

    fn settle(&mut self, state: SubagentState) -> Vec<ProviderEvent> {
        self.children
            .iter_mut()
            .filter(|(_, ended)| !*ended)
            .map(|(reference, ended)| {
                *ended = true;
                report(reference, |event| event.state = Some(state))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn launch(name: &str) -> Value {
        json!({"name": LAUNCH_TOOL, "rawInput": {"Role": name, "Prompt": "Look."}})
    }

    #[test]
    fn a_failed_launch_claims_no_prefix() {
        let mut subagents = Subagents::default();
        subagents.launch("launch-1", &launch("First"), None);
        let mut failed = launch("First");
        failed["status"] = json!("failed");
        subagents.launch("launch-1", &failed, None);
        subagents.launch("launch-2", &launch("Second"), None);
        let (child, recorded) = subagents.owner("worker:call-1").unwrap();
        assert_eq!(
            child, "launch-2",
            "the only launch still working owns the prefix"
        );
        assert!(recorded.is_none(), "no spurious child is recorded");
    }

    #[test]
    fn a_launch_names_the_child_that_made_it() {
        let mut subagents = Subagents::default();
        let events = subagents
            .launch("nested", &launch("Inner"), Some("outer".into()))
            .unwrap();
        let ProviderEvent::Subagent { event } = &events[0] else {
            panic!("a launch reports its child");
        };
        assert_eq!(event.parent.as_deref(), Some("outer"));
    }
}
