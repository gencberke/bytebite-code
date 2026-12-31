//! OpenCode's own subagents (GEN-68, docs/specs/provider-subagents.md; spec
//! `opencode.md`, Subagents). A child is an OpenCode session whose parent is
//! the conversation or another child. Once the client opts in at
//! `initialize`, every child reports through `opencode/session/child_update`:
//! its status, and its own session updates with tool call ids prefixed
//! `<child>:`. Its permission requests and question forms come through the
//! ordinary methods on the root conversation, naming the child.
//!
//! Children run in the background: the `subagent` tool returns at once, the
//! prompt ends while a child still works, and `session/cancel` does not end a
//! child (observed with 2.4.5). Their state therefore lives with the runtime,
//! not with one Turn, and their reports between Turns go through the
//! runtime's background channel. A child that outlives its Turn is carried by
//! a background task of kind `agent`, which keeps the runtime open while it
//! works; Stop ends every child by closing the process (D-76).

use crate::turn::with_diff;
use bytebite_code_acp::{SessionUpdate, Streams, ToolCalls, tool_item, update_content};
use bytebite_code_contracts::{BackgroundTaskKind, ItemKind, SubagentState, WorkStatus};
use bytebite_code_provider::{
    background_task::{BackgroundEvent, DescribedTask},
    protocol::{ProviderEvent, SubagentEvent},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
};
use tokio::sync::mpsc;

/// The `initialize` client capability that opts in to child updates.
pub(crate) const OPT_IN: &str = "opencode/child-session-updates";
/// The notification each child reports through once the client opted in.
pub(crate) const CHILD_UPDATE: &str = "opencode/session/child_update";
/// The `_meta` entry naming the child an update or request belongs to.
const CHILD_META: &str = "opencode/child-session";
/// The tool OpenCode delegates with, input `{agent, description, prompt,
/// model?, sessionID?}` (observed with 2.4.5).
const LAUNCH_TOOL: &str = "subagent";
const QUESTION_TOOL: &str = "question";
/// Ended children the runtime remembers, as the engine's live index does;
/// past it the oldest are forgotten (GEN-302, fifth outside review).
const SETTLED_CHILDREN: usize = 256;

/// The child an update or a request's tool call names in its `_meta`.
pub(crate) fn child_meta(value: &Value) -> Option<&Value> {
    value["_meta"]
        .get(CHILD_META)
        .filter(|meta| meta["id"].as_str().is_some_and(|id| !id.is_empty()))
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The runtime's children, known by their OpenCode session id, which is
/// also their reference.
#[derive(Default)]
pub(crate) struct Children {
    known: HashMap<String, Child>,
    /// `subagent` calls by call id, until each names the child it started.
    launches: ToolCalls,
    /// The caller of each launch (`None` for the conversation itself) and
    /// the child it was first linked to.
    launch_links: HashMap<String, (Option<String>, Option<String>)>,
    /// Edit diffs from a child's permission requests, by call id; the
    /// call's later updates carry none.
    diffs: HashMap<String, Vec<Value>>,
    /// Child calls the user denied.
    denied: HashSet<String>,
    /// Child calls that asked a question, which are no work.
    questions: HashSet<String>,
    /// Collects what a child's reply and calls emit, for every report.
    relay: Relay,
    /// Stop ended every child and the process is closing: nothing it still
    /// reports is believed.
    stopped: bool,
    /// Whether the last Turn has ended and no other runs: a child that
    /// starts working now is carried by a background task at once.
    between_turns: bool,
    /// Children in the order they ended, each with the count of its end,
    /// to forget the oldest past `SETTLED_CHILDREN`.
    settled: VecDeque<(u64, String)>,
    ends: u64,
    /// How many runs tasks have carried, for task names no other task of
    /// the runtime has.
    runs: u64,
    /// Whether a child a task carried has been forgotten: a child of that
    /// name seen again cannot know its earlier tasks' names.
    forgot_carried: bool,
}

/// One channel, reused for every report, that gathers what a child's
/// streams and calls emit, so each can be wrapped as that child's.
struct Relay {
    sender: mpsc::UnboundedSender<ProviderEvent>,
    received: mpsc::UnboundedReceiver<ProviderEvent>,
}

impl Default for Relay {
    fn default() -> Self {
        let (sender, received) = mpsc::unbounded_channel();
        Self { sender, received }
    }
}

impl Relay {
    /// Run `change` and add what it emitted to `events` as `child`'s.
    fn collect(
        &mut self,
        child: &str,
        events: &mut Vec<ProviderEvent>,
        change: impl FnOnce(&mpsc::UnboundedSender<ProviderEvent>),
    ) {
        change(&self.sender);
        while let Ok(event) = self.received.try_recv() {
            events.push(ProviderEvent::Child {
                child: child.into(),
                event: Box::new(event),
            });
        }
    }
}

struct Child {
    title: Option<String>,
    /// Whether OpenCode has not yet reported its end.
    open: bool,
    /// The background task carrying this run of the child past its Turn.
    task: Option<String>,
    /// How many tasks have carried it: each run reopened between Turns
    /// takes a task of its own, as an ended task never runs again.
    tasks: u32,
    /// The count of its last end, while it is among the settled.
    ended: u64,
    streams: Streams,
    tools: ToolCalls,
}

/// What became of one update of a `subagent` call.
pub(crate) enum Launch {
    /// It is shown as the child it started, with these reports.
    Child(Vec<ProviderEvent>),
    /// It failed without starting a child; it is shown as the tool call it
    /// is, with everything reported so far.
    Failed(Value),
}

impl Children {
    /// Whether `fields` is an update of a `subagent` call.
    pub fn is_launch(&self, id: &str, fields: &Value) -> bool {
        fields["name"] == LAUNCH_TOOL || self.launch_links.contains_key(id)
    }

    /// One update of a `subagent` call from `caller` (`None` for the
    /// conversation). Its result names the child, which shows the call; a
    /// follow-up to an earlier child names that child in its input.
    pub fn launch(&mut self, id: &str, fields: &Value, caller: Option<&str>) -> Launch {
        self.launch_links
            .entry(id.into())
            .or_insert_with(|| (caller.map(str::to_owned), None));
        let call = self.launches.merge(id, fields).clone();
        if call.status() == "failed" {
            self.launches.remove(id);
            self.launch_links.remove(id);
            return Launch::Failed(call.fields().clone());
        }
        let mut events = vec![];
        let follow_up = text(&call.raw_input()["sessionID"]);
        let started = text(&call.raw_output()["metadata"]["sessionID"]).or(follow_up.clone());
        if let Some(child) = started {
            let link = &mut self.launch_links.get_mut(id).unwrap().1;
            if link.as_deref() != Some(child.as_str()) {
                *link = Some(child.clone());
                self.observe(&child, caller.map(str::to_owned), None, &mut events);
                // A follow-up is new work for the child, not its brief.
                if follow_up.is_none() {
                    events.push(facts(&child, call.raw_input()));
                }
            }
        }
        if call.ended() {
            self.launches.remove(id);
            self.launch_links.remove(id);
        }
        Launch::Child(events)
    }

    /// Record a child seen for the first time, as running. It takes the
    /// brief and role of the one launch from its caller not yet linked.
    fn observe(
        &mut self,
        child: &str,
        parent: Option<String>,
        title: Option<String>,
        events: &mut Vec<ProviderEvent>,
    ) {
        if self.known.contains_key(child) {
            return;
        }
        let pending: Vec<&String> = self
            .launch_links
            .iter()
            .filter(|(_, (caller, linked))| *caller == parent && linked.is_none())
            .map(|(id, _)| id)
            .collect();
        let launch = match pending.as_slice() {
            // A result can name its child before the creation notification.
            // The remaining pending call belongs to a different child.
            [id] if !self
                .launch_links
                .values()
                .any(|(_, linked)| linked.as_deref() == Some(child)) =>
            {
                Some((*id).clone())
            }
            _ => None,
        };
        let mut event = SubagentEvent {
            reference: child.into(),
            parent: parent.clone(),
            title: title.clone(),
            state: Some(SubagentState::Running),
            ..SubagentEvent::default()
        };
        if let Some(id) = launch {
            let input = self
                .launches
                .get(&id)
                .map(|call| call.raw_input().clone())
                .unwrap_or_default();
            fill(&mut event, &input);
            self.launch_links.get_mut(&id).unwrap().1 = Some(child.into());
        }
        self.known.insert(
            child.into(),
            Child {
                title,
                open: true,
                task: None,
                tasks: 0,
                ended: 0,
                streams: Streams::default(),
                tools: ToolCalls::default(),
            },
        );
        events.push(ProviderEvent::Subagent { event });
        // A child first seen between Turns, such as a grandchild a
        // background child started, works in the background from the start.
        if self.between_turns {
            self.carry(child, events);
        }
    }

    /// One `child_update` notification, as events. `root` is this runtime's
    /// conversation; a notification for another is no child of it.
    pub fn notification(
        &mut self,
        root: &str,
        params: &Value,
        workspace: &Path,
    ) -> Vec<ProviderEvent> {
        let mut events = vec![];
        if self.stopped {
            return events;
        }
        let (Some(child), Some(true)) = (
            text(&params["childSessionId"]),
            params["rootSessionId"].as_str().map(|id| id == root),
        ) else {
            return events;
        };
        let parent = text(&params["parentSessionId"]).filter(|parent| parent != root);
        self.observe(&child, parent, text(&params["title"]), &mut events);
        match params["type"].as_str() {
            Some("status") => match params["status"].as_str() {
                Some("running") => {
                    let known = self.known.get_mut(&child).unwrap();
                    if !known.open {
                        // New work on a child that had ended: a follow-up.
                        known.open = true;
                        known.ended = 0;
                        events.push(ProviderEvent::Subagent {
                            event: SubagentEvent {
                                reference: child.clone(),
                                state: Some(SubagentState::Running),
                                reopen: true,
                                ..SubagentEvent::default()
                            },
                        });
                        if self.between_turns {
                            self.carry(&child, &mut events);
                        }
                    }
                }
                Some("completed") => self.end(
                    &child,
                    SubagentState::Completed,
                    None,
                    workspace,
                    &mut events,
                ),
                Some("interrupted") => {
                    self.end(&child, SubagentState::Stopped, None, workspace, &mut events)
                }
                Some("failed") => {
                    let error = &params["error"];
                    let failure = text(&error["message"])
                        .or_else(|| text(error))
                        .or_else(|| text(&error["data"]["message"]));
                    self.end(
                        &child,
                        SubagentState::Failed,
                        failure,
                        workspace,
                        &mut events,
                    );
                }
                _ => {}
            },
            Some("update") => self.update(&child, &params["update"], workspace, &mut events),
            _ => {}
        }
        events
    }

    /// The child a request's tool call belongs to, recording it first if it
    /// is new: the child its `_meta` names, else the known child its id's
    /// prefix names.
    pub fn owner(
        &mut self,
        root: &str,
        tool_call: &Value,
        tool_call_id: &str,
        events: &mut Vec<ProviderEvent>,
    ) -> Option<String> {
        if let Some(meta) = child_meta(tool_call) {
            let child = meta["id"].as_str().unwrap_or_default().to_owned();
            let parent = text(&meta["parentID"]).filter(|parent| parent != root);
            self.observe(&child, parent, text(&meta["title"]), events);
            return Some(child);
        }
        self.prefixed(tool_call_id)
    }

    /// The known child a call id's prefix names.
    pub fn prefixed(&self, tool_call_id: &str) -> Option<String> {
        let (prefix, _) = tool_call_id.split_once(':')?;
        self.known.contains_key(prefix).then(|| prefix.to_owned())
    }

    pub fn keep_diffs(&mut self, tool_call_id: &str, diffs: Vec<Value>) {
        self.diffs.insert(tool_call_id.into(), diffs);
    }

    /// The user denied a call; only a child's is kept here.
    pub fn deny(&mut self, tool_call_id: &str) {
        if self.prefixed(tool_call_id).is_some() {
            self.denied.insert(tool_call_id.into());
        }
    }

    pub fn ask_question(&mut self, tool_call_id: &str) {
        self.questions.insert(tool_call_id.into());
    }

    /// One update of a child's own work, as that child's events.
    fn update(
        &mut self,
        child: &str,
        update: &Value,
        workspace: &Path,
        events: &mut Vec<ProviderEvent>,
    ) {
        let Ok(update) = update_content(update) else {
            return;
        };
        match update {
            SessionUpdate::MessageChunk { text, message_id } => {
                self.work(child, events, |known, sender| {
                    known
                        .streams
                        .chunk(ItemKind::AssistantMessage, message_id, text, sender);
                });
            }
            SessionUpdate::ThoughtChunk { text, message_id } => {
                self.work(child, events, |known, sender| {
                    known
                        .streams
                        .chunk(ItemKind::Reasoning, message_id, text, sender);
                });
            }
            SessionUpdate::ToolCall { id, fields } => {
                if self.is_launch(id, fields) {
                    match self.launch(id, fields, Some(child)) {
                        Launch::Child(launched) => events.extend(launched),
                        Launch::Failed(call) => self.tool_call(child, id, &call, workspace, events),
                    }
                    return;
                }
                if fields["name"] == QUESTION_TOOL {
                    self.questions.insert(id.into());
                }
                if !self.questions.contains(id) {
                    self.tool_call(child, id, fields, workspace, events);
                }
            }
            // A child's plan, usage and commands are not shown.
            _ => {}
        }
    }

    /// A child's tool call as its Item, the child's title prefix removed
    /// from the call's own title.
    pub fn tool_call(
        &mut self,
        child: &str,
        id: &str,
        fields: &Value,
        workspace: &Path,
        events: &mut Vec<ProviderEvent>,
    ) {
        let Some(known) = self.known.get_mut(child) else {
            return;
        };
        if known.tools.repeats(id, fields) {
            return;
        }
        let denied = self.denied.contains(id);
        let diffs = self.diffs.get(id);
        let mut ended = false;
        self.relay.collect(child, events, |sender| {
            known.streams.finish(sender);
            let call = known.tools.merge(id, fields);
            let shown = with_diff(call.fields(), diffs);
            let title = own_title(call.fields(), known.title.as_deref());
            let (item_kind, text, work) =
                tool_item::item_titled(&shown, call.patches(), title, workspace, denied);
            ended = call.ended();
            let _ = sender.send(ProviderEvent::ItemUpdated {
                completed: ended,
                reference: id.into(),
                item_kind,
                text,
                work: Some(work),
            });
            if ended {
                known.tools.remove(id);
            }
        });
        if ended {
            self.diffs.remove(id);
        }
    }

    /// Run `change` on a known child and wrap what it emits as that child's.
    fn work(
        &mut self,
        child: &str,
        events: &mut Vec<ProviderEvent>,
        change: impl FnOnce(&mut Child, &mpsc::UnboundedSender<ProviderEvent>),
    ) {
        let Some(known) = self.known.get_mut(child) else {
            return;
        };
        self.relay
            .collect(child, events, |sender| change(known, sender));
    }

    /// OpenCode reported the child's end. Its open reply closes and a call it
    /// never ended settles with it.
    fn end(
        &mut self,
        child: &str,
        state: SubagentState,
        failure: Option<String>,
        workspace: &Path,
        events: &mut Vec<ProviderEvent>,
    ) {
        let status = if state == SubagentState::Stopped {
            WorkStatus::Interrupted
        } else {
            WorkStatus::Unconfirmed
        };
        self.settle(child, status, workspace, events);
        let Some(known) = self.known.get_mut(child) else {
            return;
        };
        known.open = false;
        let task = known.task.take();
        self.ends += 1;
        known.ended = self.ends;
        self.settled.push_back((self.ends, child.to_owned()));
        // What was kept for the child's calls goes with its end, and so does
        // a launch of its own that never ended. The child itself stays
        // known: a follow-up can reopen it.
        let prefix = format!("{child}:");
        self.diffs.retain(|id, _| !id.starts_with(&prefix));
        self.denied.retain(|id| !id.starts_with(&prefix));
        self.questions.retain(|id| !id.starts_with(&prefix));
        self.forget_launches(Some(child));
        events.push(ProviderEvent::Subagent {
            event: SubagentEvent {
                reference: child.into(),
                state: Some(state),
                failure,
                ..SubagentEvent::default()
            },
        });
        if let Some(id) = task {
            // `stop_all` ends children only for the user's Stop, also of the
            // Turn or of another child's task: the task ends stopped, not
            // exited. It ends after the child, as the runtime may close once
            // its last task ends.
            if state == SubagentState::Stopped && self.stopped {
                events.push(ProviderEvent::BackgroundTask {
                    event: BackgroundEvent::StopConfirmed {
                        id: id.clone(),
                        awaits_output: false,
                    },
                });
            }
            events.push(ProviderEvent::BackgroundTask {
                event: BackgroundEvent::Ended {
                    id,
                    exit_code: None,
                    stopped: state == SubagentState::Stopped,
                    request_continuation: false,
                },
            });
        }
        self.forget_oldest_settled();
    }

    /// Forget the children that ended longest ago past `SETTLED_CHILDREN`.
    /// A child that works again is not among them.
    fn forget_oldest_settled(&mut self) {
        while self.settled.len() > SETTLED_CHILDREN {
            let Some((end, child)) = self.settled.pop_front() else {
                return;
            };
            if self
                .known
                .get(&child)
                .is_some_and(|known| !known.open && known.ended == end)
                && let Some(known) = self.known.remove(&child)
            {
                self.forgot_carried |= known.tasks > 0;
            }
        }
    }

    fn settle(
        &mut self,
        child: &str,
        status: WorkStatus,
        workspace: &Path,
        events: &mut Vec<ProviderEvent>,
    ) {
        let Some(known) = self.known.get_mut(child) else {
            return;
        };
        let (denied, diffs) = (&self.denied, &mut self.diffs);
        self.relay.collect(child, events, |sender| {
            known.streams.finish(sender);
            for (id, call) in known.tools.take_open() {
                let requested = diffs.remove(&id);
                let shown = with_diff(call.fields(), requested.as_ref());
                let title = own_title(call.fields(), known.title.as_deref());
                let declined = denied.contains(&id);
                let (item_kind, text, mut work) =
                    tool_item::item_titled(&shown, call.patches(), title, workspace, declined);
                work.status = if declined {
                    WorkStatus::Declined
                } else {
                    status
                };
                let _ = sender.send(ProviderEvent::ItemUpdated {
                    completed: true,
                    reference: id,
                    item_kind,
                    text,
                    work: Some(work),
                });
            }
        });
    }

    /// Forget the launches `caller` made (`None` for the conversation) that
    /// never ended.
    fn forget_launches(&mut self, caller: Option<&str>) {
        let open: Vec<String> = self
            .launch_links
            .iter()
            .filter(|(_, (from, _))| from.as_deref() == caller)
            .map(|(id, _)| id.clone())
            .collect();
        for id in open {
            self.launch_links.remove(&id);
            self.launches.remove(&id);
        }
    }

    /// The parent's Turn ended while children still work. OpenCode keeps
    /// them running in the background, so each is marked as background work
    /// and goes on reporting between Turns. Its reply so far closes, so the
    /// Turn holds no open stream. A background task of kind `agent` carries
    /// each child until it ends, so neither the quiet-runtime limit nor the
    /// cap closes the runtime under it (D-76).
    ///
    /// A launch of the conversation's that never ended was cut short with
    /// the Turn, by Stop or a failure. It is forgotten: left unlinked, it
    /// would keep the next Turn's launch from giving its child its brief and
    /// role when the child is created.
    pub fn turn_ended(&mut self) -> Vec<ProviderEvent> {
        self.forget_launches(None);
        self.between_turns = true;
        let mut events = vec![];
        let mut open: Vec<String> = self
            .known
            .iter()
            .filter(|(_, known)| known.open)
            .map(|(child, _)| child.clone())
            .collect();
        open.sort();
        for child in open {
            self.work(&child, &mut events, |known, sender| {
                known.streams.finish(sender)
            });
            self.carry(&child, &mut events);
        }
        events
    }

    /// A Turn's prompt was accepted: children started from now on belong to
    /// it until it ends.
    pub fn turn_started(&mut self) {
        self.between_turns = false;
    }

    /// Mark a working child as background work, carried by a background task
    /// of kind `agent` until it ends (D-76). Each run takes its own task: the
    /// first is named after the child, a later one, or any once a carried
    /// child has been forgotten, after the runtime's count of runs, so no two
    /// tasks of the runtime share a name (GEN-302, sixth outside review).
    fn carry(&mut self, child: &str, events: &mut Vec<ProviderEvent>) {
        let forgot_carried = self.forgot_carried;
        let runs = &mut self.runs;
        let Some(known) = self.known.get_mut(child).filter(|known| known.open) else {
            return;
        };
        events.push(ProviderEvent::Subagent {
            event: SubagentEvent {
                reference: child.into(),
                background: Some(true),
                ..SubagentEvent::default()
            },
        });
        if known.task.is_some() {
            return;
        }
        known.tasks += 1;
        *runs += 1;
        let id = if known.tasks == 1 && !forgot_carried {
            child.to_owned()
        } else {
            format!("{child}#{runs}")
        };
        known.task = Some(id.clone());
        events.push(ProviderEvent::BackgroundTask {
            event: BackgroundEvent::Observed(DescribedTask {
                id,
                item_reference: Some(child.into()),
                kind: BackgroundTaskKind::Agent,
                label: known.title.clone().unwrap_or_else(|| "Subagent".into()),
                output_while_running: false,
            }),
        });
    }

    /// Whether a child is still working.
    pub fn any_open(&self) -> bool {
        !self.stopped && self.known.values().any(|known| known.open)
    }

    /// Stop: OpenCode's cancel ends no child (observed with 2.4.5), so the
    /// process that runs them closes. Every child still working ends
    /// stopped, its open calls interrupted and the task carrying it
    /// stopped; nothing reported after this is believed. With no child
    /// working nothing closes, such as for a Stop of a task whose child has
    /// just ended: the runtime stays in use and goes on believing its
    /// children (GEN-302, sixth outside review).
    pub fn stop_all(&mut self, workspace: &Path) -> Vec<ProviderEvent> {
        let mut open: Vec<String> = self
            .known
            .iter()
            .filter(|(_, known)| known.open)
            .map(|(child, _)| child.clone())
            .collect();
        if open.is_empty() {
            return vec![];
        }
        open.sort();
        self.stopped = true;
        let mut events = vec![];
        for child in open {
            self.end(&child, SubagentState::Stopped, None, workspace, &mut events);
        }
        self.forget_launches(None);
        events
    }
}

/// The child's facts its launch reported: what it was asked, as which
/// agent, and with which model when the launch named one.
fn facts(child: &str, input: &Value) -> ProviderEvent {
    let mut event = SubagentEvent {
        reference: child.into(),
        ..SubagentEvent::default()
    };
    fill(&mut event, input);
    ProviderEvent::Subagent { event }
}

fn fill(event: &mut SubagentEvent, input: &Value) {
    event.role = text(&input["agent"]);
    event.brief = text(&input["prompt"]);
    event.model = text(&input["model"]);
    if event.title.is_none() {
        event.title = text(&input["description"]);
    }
}

/// A child's call's own title, without the `<child title>: ` OpenCode adds.
fn own_title<'a>(fields: &'a Value, child_title: Option<&str>) -> &'a str {
    let title = fields["title"].as_str().unwrap_or("");
    child_title
        .and_then(|child| title.strip_prefix(child)?.strip_prefix(": "))
        .filter(|own| !own.is_empty())
        .unwrap_or(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ROOT: &str = "ses_root";

    fn status(child: &str, parent: &str, status: &str) -> Value {
        json!({"rootSessionId": ROOT, "childSessionId": child, "parentSessionId": parent,
               "depth": 1, "title": "Echo probe", "type": "status", "status": status})
    }

    fn launch(input: Value) -> Value {
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "call_1", "name": LAUNCH_TOOL,
               "kind": "think", "status": "in_progress", "rawInput": input})
    }

    fn subagent(events: &[ProviderEvent]) -> Vec<&SubagentEvent> {
        events
            .iter()
            .filter_map(|event| match event {
                ProviderEvent::Subagent { event } => Some(event),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_child_takes_its_launch_facts_and_a_second_launch_names_its_own() {
        let mut children = Children::default();
        let input = json!({"agent": "general", "description": "Echo probe", "prompt": "Run echo."});
        assert!(
            matches!(children.launch("call_1", &launch(input), None), Launch::Child(events) if events.is_empty())
        );
        let created =
            children.notification(ROOT, &status("ses_a", ROOT, "created"), Path::new("/"));
        let [event] = subagent(&created)[..] else {
            panic!("one record: {created:?}");
        };
        assert_eq!(event.parent, None, "a direct child has no parent child");
        assert_eq!(event.role.as_deref(), Some("general"));
        assert_eq!(event.brief.as_deref(), Some("Run echo."));
        // The call's result confirms the same child: nothing more to say.
        let done = json!({"sessionUpdate": "tool_call_update", "toolCallId": "call_1",
                          "status": "completed", "rawOutput": {"metadata": {"sessionID": "ses_a"}}});
        assert!(
            matches!(children.launch("call_1", &done, None), Launch::Child(events) if events.is_empty())
        );
        // Two launches at once: neither is guessed at creation; each result
        // names its child.
        for (id, prompt) in [("call_2", "First."), ("call_3", "Second.")] {
            let mut update = launch(json!({"agent": "explore", "prompt": prompt}));
            update["toolCallId"] = json!(id);
            children.launch(id, &update, None);
        }
        let created =
            children.notification(ROOT, &status("ses_c", ROOT, "created"), Path::new("/"));
        assert_eq!(subagent(&created)[0].brief, None);
        let named =
            json!({"status": "completed", "rawOutput": {"metadata": {"sessionID": "ses_c"}}});
        let Launch::Child(events) = children.launch("call_3", &named, None) else {
            panic!("the launch started a child");
        };
        assert_eq!(subagent(&events)[0].reference, "ses_c");
        assert_eq!(subagent(&events)[0].brief.as_deref(), Some("Second."));
    }

    #[test]
    fn a_result_before_creation_does_not_steal_another_brief() {
        let mut children = Children::default();
        for (id, prompt) in [("a", "First."), ("b", "Second.")] {
            children.launch(id, &launch(json!({"prompt":prompt})), None);
        }
        let named = json!({"status":"completed","rawOutput":{"metadata":{"sessionID":"ses_a"}}});
        let Launch::Child(events) = children.launch("a", &named, None) else {
            panic!("a child")
        };
        assert_eq!(
            subagent(&events)
                .iter()
                .filter_map(|e| e.brief.as_deref())
                .collect::<Vec<_>>(),
            ["First."]
        );
        let created =
            children.notification(ROOT, &status("ses_b", ROOT, "created"), Path::new("/"));
        assert_eq!(subagent(&created)[0].brief.as_deref(), Some("Second."));
    }

    /// A launch cut short with its Turn names no child. The next Turn's
    /// launch still gives the child it creates its brief and role at once
    /// (GEN-302, fourth outside review).
    #[test]
    fn a_launch_cut_short_by_its_turn_does_not_take_the_next_ones_child() {
        let mut children = Children::default();
        children.launch(
            "call_1",
            &launch(json!({"agent": "general", "prompt": "Stopped."})),
            None,
        );
        assert!(children.turn_ended().is_empty(), "no child was working");
        children.turn_started();
        let mut next = launch(json!({"agent": "explore", "prompt": "Look around."}));
        next["toolCallId"] = json!("call_2");
        children.launch("call_2", &next, None);
        let created =
            children.notification(ROOT, &status("ses_b", ROOT, "created"), Path::new("/"));
        let [event] = subagent(&created)[..] else {
            panic!("one record: {created:?}");
        };
        assert_eq!(event.role.as_deref(), Some("explore"));
        assert_eq!(event.brief.as_deref(), Some("Look around."));
    }

    /// A long-lived runtime forgets the children that ended longest ago,
    /// as the engine's live index does, and never one still working
    /// (GEN-302, fifth outside review).
    #[test]
    fn only_the_latest_ended_children_are_remembered() {
        let mut children = Children::default();
        let workspace = Path::new("/");
        children.notification(ROOT, &status("ses_working", ROOT, "running"), workspace);
        children.notification(ROOT, &status("ses_again", ROOT, "completed"), workspace);
        for index in 0..SETTLED_CHILDREN + 40 {
            let child = format!("ses_{index}");
            children.notification(ROOT, &status(&child, ROOT, "running"), workspace);
            children.notification(ROOT, &status(&child, ROOT, "completed"), workspace);
            if index == 100 {
                // Worked again and ended later: remembered from that end.
                children.notification(ROOT, &status("ses_again", ROOT, "running"), workspace);
                children.notification(ROOT, &status("ses_again", ROOT, "completed"), workspace);
            }
        }
        assert_eq!(children.known.len(), SETTLED_CHILDREN + 1);
        assert!(children.known["ses_working"].open);
        assert!(!children.known.contains_key("ses_0"));
        assert!(children.known.contains_key("ses_again"));
        assert!(
            children
                .known
                .contains_key(&format!("ses_{}", SETTLED_CHILDREN + 39))
        );
        assert!(children.prefixed("ses_working:call_1").is_some());
    }

    /// A Stop of a background task that comes after its child ended closes
    /// nothing, so the runtime goes on serving later Turns: their children
    /// are still recorded and a later Stop still ends them (GEN-302, sixth
    /// outside review).
    #[test]
    fn a_stop_after_every_child_ended_leaves_later_children_believed() {
        let mut children = Children::default();
        let workspace = Path::new("/");
        children.notification(ROOT, &status("ses_a", ROOT, "running"), workspace);
        children.turn_ended();
        children.notification(ROOT, &status("ses_a", ROOT, "completed"), workspace);
        assert!(children.stop_all(workspace).is_empty(), "nothing to stop");
        children.turn_started();
        let created = children.notification(ROOT, &status("ses_b", ROOT, "created"), workspace);
        assert_eq!(subagent(&created).len(), 1, "the next child is recorded");
        assert!(children.any_open());
        let stopped = children.stop_all(workspace);
        assert_eq!(
            subagent(&stopped)[0].state,
            Some(SubagentState::Stopped),
            "a later Stop still ends it"
        );
    }

    /// A child forgotten among the oldest that ended and later working again
    /// between Turns is carried by a task no earlier task of the runtime
    /// shares a name with; one that did would be taken for the old, ended
    /// task and hold nothing (GEN-302, sixth outside review).
    #[test]
    fn a_forgotten_child_working_again_takes_a_task_of_its_own() {
        let mut children = Children::default();
        let workspace = Path::new("/");
        let observed = |events: &[ProviderEvent]| -> Vec<String> {
            events
                .iter()
                .filter_map(|event| match event {
                    ProviderEvent::BackgroundTask {
                        event: BackgroundEvent::Observed(task),
                    } => Some(task.id.clone()),
                    _ => None,
                })
                .collect()
        };
        children.notification(ROOT, &status("ses_x", ROOT, "running"), workspace);
        let mut ids = observed(&children.turn_ended());
        children.notification(ROOT, &status("ses_x", ROOT, "completed"), workspace);
        for index in 0..SETTLED_CHILDREN + 1 {
            let child = format!("ses_{index}");
            ids.extend(observed(&children.notification(
                ROOT,
                &status(&child, ROOT, "running"),
                workspace,
            )));
            children.notification(ROOT, &status(&child, ROOT, "completed"), workspace);
        }
        assert!(!children.known.contains_key("ses_x"), "forgotten");
        let again =
            observed(&children.notification(ROOT, &status("ses_x", ROOT, "running"), workspace));
        let [id] = &again[..] else {
            panic!("one task carries the run: {again:?}");
        };
        assert!(!ids.contains(id), "{id} was already a task's name");
    }

    #[test]
    fn a_failed_launch_is_its_tool_call_and_a_childs_end_closes_its_work() {
        let mut children = Children::default();
        children.launch(
            "call_1",
            &launch(json!({"agent": "nope", "prompt": "x"})),
            None,
        );
        let failed = json!({"status": "failed", "content": [{"type": "content",
                            "content": {"type": "text", "text": "Unknown agent: nope"}}]});
        let Launch::Failed(call) = children.launch("call_1", &failed, None) else {
            panic!("a failed launch starts no child");
        };
        assert_eq!(call["name"], LAUNCH_TOOL);

        children.notification(ROOT, &status("ses_a", ROOT, "created"), Path::new("/"));
        let update = |update: Value| {
            json!({"rootSessionId": ROOT, "childSessionId": "ses_a", "parentSessionId": ROOT,
                   "title": "Echo probe", "type": "update", "update": update})
        };
        let events = children.notification(
            ROOT,
            &update(
                json!({"sessionUpdate": "tool_call", "toolCallId": "ses_a:call_9",
                           "title": "Echo probe: read", "kind": "read", "status": "in_progress"}),
            ),
            Path::new("/"),
        );
        let [ProviderEvent::Child { child, event }] = &events[..] else {
            panic!("the call is the child's: {events:?}");
        };
        assert_eq!(child, "ses_a");
        assert!(
            matches!(&**event, ProviderEvent::ItemUpdated { work: Some(work), .. } if work.title == "read")
        );
        let mut failed = status("ses_a", ROOT, "failed");
        failed["error"] = json!({"type": "provider.unknown", "message": "Model unavailable"});
        let events = children.notification(ROOT, &failed, Path::new("/"));
        assert!(matches!(&events[0], ProviderEvent::Child { event, .. }
            if matches!(&**event, ProviderEvent::ItemUpdated { completed: true, work: Some(work), .. }
                if work.status == WorkStatus::Unconfirmed)));
        let ended = subagent(&events);
        assert_eq!(ended[0].state, Some(SubagentState::Failed));
        assert_eq!(ended[0].failure.as_deref(), Some("Model unavailable"));
        assert!(
            children.turn_ended().is_empty(),
            "an ended child is no background work"
        );
        // Another conversation's child is none of this runtime's.
        let mut other = status("ses_b", "ses_other", "created");
        other["rootSessionId"] = json!("ses_other");
        assert!(
            children
                .notification(ROOT, &other, Path::new("/"))
                .is_empty()
        );
    }
}
