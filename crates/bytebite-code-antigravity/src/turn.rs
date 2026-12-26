use crate::{
    AttachedRuntime,
    request::{self, Normalized, Pending},
    steering::{self, PushedPrompt},
    subagent::{self, Subagents},
};
use bytebite_code_acp::{
    Connection, Incoming, PromptWrite, SessionUpdate, Streams, ToolCalls, elicitation_cancelled,
    elicitation_declined, form_elicitation, permission_cancelled, permission_request,
    permission_selected, prompt_blocks, session_update, tool_item,
};
use bytebite_code_contracts::{
    ItemKind, TaskStatus, TokenCounts, TurnContextUsage, TurnTask, TurnTasks, TurnUsage,
    TurnUsageCoverage, TurnUsageScope, TurnUsageSource, WorkItem, WorkStatus,
};
use bytebite_code_provider::{
    AGENT_SERVER, ProviderControl, TurnEnd, TurnRequest,
    execution::PromptReadiness,
    protocol::{Outcome, ProviderEvent},
    turn_usage,
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{self, Instant},
};

/// Antigravity names endpoint tools independently of their display title.
/// Preserve that identity through partial updates so the engine can tell
/// a reciprocal send from independent work and the UI can group delegates.
fn transcript_tool(
    fields: &Value,
    workspace: &Path,
    denied: bool,
    agent_tools: bool,
) -> (ItemKind, String, WorkItem) {
    if agent_tools && let Some((operation, input)) = request::endpoint_call(fields) {
        return tool_item::mcp_item(
            fields,
            &format!("{AGENT_SERVER}.{operation}"),
            input,
            workspace,
            denied,
        );
    }
    tool_item::item(fields, workspace, denied)
}

/// How long a stopped prompt may take to report `cancelled`. The probes saw
/// up to 3 seconds.
const STOP_LIMIT: Duration = Duration::from_secs(10);
/// Frames already written still drain for this long after the process exits.
const EXIT_DRAIN: Duration = Duration::from_secs(1);
const QUESTION_PREFIX: &str = "interaction_";
/// The tool Antigravity asks its questions with (observed with 1.5.20).
const QUESTION_TOOL: &str = "ask_question";
/// The tool Antigravity updates its step checklist with (observed with 1.5.25).
const STEPS_TOOL: &str = "update_steps";

pub(crate) async fn run_turn(
    attached: &mut AttachedRuntime,
    request: &TurnRequest,
    controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<Option<TurnEnd>, String> {
    let settings = attached.settings_for(&request.model_selection, request.work_modes.as_ref())?;
    if attached.applied.as_ref() != Some(&settings) {
        return Err("Antigravity settings were not acknowledged before this turn".into());
    }
    let session = attached
        .session
        .clone()
        .ok_or("Antigravity has no open conversation")?;
    attached.connection.leave_idle().await?;
    let text = crate::command_catalog::prompt_text(&request.text, &request.skills);
    let blocks = prompt_blocks(&text, &request.attachments);
    let prompt = match attached
        .connection
        .prompt(&session, blocks, attached.prompt_guard.as_ref())
        .await?
    {
        PromptWrite::Sent(id) => id,
        PromptWrite::Held(PromptReadiness::Stopped) => {
            return Ok(Some(Outcome::Interrupted.into()));
        }
        // A stale attachment can still own pinned work. The engine closes it
        // when quiet and excludes it from admission for future prompts.
        PromptWrite::Held(_) => {
            return Ok(Some(
                Outcome::Failed {
                    message:
                        "The provider changed before this turn could start. Send the message again."
                            .into(),
                    detail: None,
                    limit: None,
                }
                .into(),
            ));
        }
    };
    let _ = events.send(ProviderEvent::ModelResolved {
        model: settings.model.clone(),
    });
    if std::mem::take(&mut attached.fresh) {
        let _ = events.send(ProviderEvent::ConversationConfirmed {
            reference: session.clone(),
        });
    }
    let mut turn = Turn {
        session: &session,
        workspace: &attached.launch.workspace,
        mode: settings.mode,
        agent_tools: attached.launch.agent_endpoint.is_some(),
        events,
        streams: Streams::default(),
        tools: ToolCalls::default(),
        pending: HashMap::new(),
        seen: HashSet::new(),
        submitted: HashMap::new(),
        denied: HashSet::new(),
        question_tools: HashSet::new(),
        steps_tools: HashSet::new(),
        last_tasks: None,
        produced: false,
        reported_lists: Default::default(),
        subagents: Subagents::default(),
        stopping: false,
        compaction: request.compaction,
        steering_allowed: !request.compaction && settings.mode != crate::Mode::Plan,
        steering_ready: false,
        pushed: None,
        draining: None,
        counted_usage: None,
        invalid_usage: false,
    };
    let end = turn.read(&mut attached.connection, prompt, controls).await;
    turn.settle_open_tools(&end);
    // Successful completion consumed the total. A Stop, RPC failure or
    // broken connection still owes the usage of earlier prompts, even
    // when there is no TurnEnd to carry it.
    if let Some(mut usage) = turn.counted_usage.take() {
        usage.coverage = TurnUsageCoverage::Partial;
        let _ = events.send(ProviderEvent::UsageFinalized { usage });
    }
    // agy reports no child's end: each ends with this Turn, before its terminal (GEN-68).
    let completed = matches!(&end, Ok(Some(end)) if matches!(end.outcome, Outcome::Completed));
    for event in turn.subagents.finish(completed) {
        let _ = events.send(event);
    }
    end
}

/// The state of one running prompt.
struct Turn<'a> {
    session: &'a str,
    workspace: &'a Path,
    mode: crate::Mode,
    /// Whether this runtime's conversation has the app's agent endpoint,
    /// whose own tools never ask (GEN-300).
    agent_tools: bool,
    events: &'a mpsc::UnboundedSender<ProviderEvent>,
    streams: Streams,
    tools: ToolCalls,
    /// Requests shown to the user and not yet answered, by app reference.
    pending: HashMap<String, Pending>,
    seen: HashSet<String>,
    /// Answered requests the agent has not yet acted on, with their tool call.
    submitted: HashMap<String, String>,
    /// Tool calls the user denied.
    denied: HashSet<String>,
    /// Tool calls that asked a question and must not appear as tool work.
    question_tools: HashSet<String>,
    /// Tool calls that updated the model's step checklist and map to Turn tasks.
    steps_tools: HashSet<String>,
    /// Most recent task list published for this Turn, to avoid duplicate updates.
    last_tasks: Option<TurnTasks>,
    /// Whether the agent replied or worked at all.
    produced: bool,
    /// The provider's list as the Turn reports it, latest first.
    reported_lists: bytebite_code_provider::catalog_reports::CatalogReports,
    /// The children this Turn launched (GEN-68).
    subagents: Subagents,
    /// Whether Stop was sent. Antigravity still reports the calls it ends
    /// after the cancel, before its result (observed).
    stopping: bool,
    /// A compaction Turn (GEN-73): agy reports nothing of its own for
    /// `/compact`, so a prompt that ends without a reply compacted.
    compaction: bool,
    steering_allowed: bool,
    /// Whether `SteeringReady` was sent: the prompt was seen running.
    steering_ready: bool,
    /// A prompt written into this Turn that the agent has not yet taken or
    /// refused (D-79).
    pushed: Option<PushedPrompt>,
    /// The Turn's end, kept while a pushed prompt the agent did not take is
    /// cancelled and drained: the agent may run it as work of its own.
    draining: Option<TurnEnd>,
    /// The usage of the prompts this Turn has run under so far; each
    /// prompt's result counts only its own part (observed).
    counted_usage: Option<TurnUsage>,
    invalid_usage: bool,
}

enum Event {
    Control(Option<ProviderControl>),
    Frame(Result<Incoming, String>),
    StopDeadline,
    PushDeadline,
    Monitor,
    ExitDeadline,
}

async fn at(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

impl Turn<'_> {
    async fn read(
        &mut self,
        connection: &mut Connection,
        prompt: u64,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    ) -> Result<Option<TurnEnd>, String> {
        let mut end = self.read_events(connection, prompt, controls).await;
        // A pushed prompt still unsettled may run in the agent outside this
        // Turn and its Stop: the runtime is never kept for another prompt.
        if let Some(pushed) = self.pushed.take() {
            pushed.abandon(self.events);
            if let Ok(Some(end)) = &mut end {
                end.retain_runtime = false;
                end.cessation_confirmed = false;
            }
        }
        end
    }

    /// Whether Stop was sent or a pushed prompt is being drained: open
    /// requests are cancelled and nothing more is answered.
    fn quiet(&self) -> bool {
        self.stopping || self.draining.is_some()
    }

    /// The kept end once its pushed prompt settled, Interrupted after a Stop.
    fn drained(&mut self) -> Option<TurnEnd> {
        let end = self.draining.take()?;
        Some(if self.stopping {
            TurnEnd {
                outcome: Outcome::Interrupted,
                ..end
            }
        } else {
            end
        })
    }

    /// The end when the agent did not confirm it stopped: its process tree
    /// is ended. A drained Turn keeps its own outcome and usage.
    fn closing(&mut self) -> TurnEnd {
        match self.drained() {
            Some(end) => TurnEnd {
                cessation_confirmed: false,
                retain_runtime: false,
                ..end
            },
            None => TurnEnd::closing(Outcome::Interrupted),
        }
    }

    async fn read_events(
        &mut self,
        connection: &mut Connection,
        // The prompt the Turn runs under: its response ends the Turn. A
        // pushed prompt the agent takes replaces it.
        mut prompt: u64,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    ) -> Result<Option<TurnEnd>, String> {
        let mut stop_deadline = None;
        // A descendant can keep the agent's output open after the agent exits,
        // so end of output alone may never arrive. Watch the process too.
        let mut monitor = time::interval(Duration::from_millis(200));
        let mut exit_deadline = None;
        loop {
            let push_deadline = self.pushed.as_ref().and_then(PushedPrompt::deadline);
            let event = tokio::select! {
                biased;
                // Controls stay read while stopping, so Quit is not held up
                // by the Stop limit.
                control = controls.recv() => Event::Control(control),
                _ = at(stop_deadline), if stop_deadline.is_some() => Event::StopDeadline,
                _ = at(push_deadline), if push_deadline.is_some() => Event::PushDeadline,
                frame = connection.read() => Event::Frame(frame),
                _ = monitor.tick(), if exit_deadline.is_none() => Event::Monitor,
                _ = at(exit_deadline), if exit_deadline.is_some() => Event::ExitDeadline,
            };
            match event {
                Event::Monitor => {
                    if connection.root_exited() {
                        exit_deadline = Some(Instant::now() + EXIT_DRAIN);
                    }
                }
                Event::ExitDeadline if self.quiet() => return Ok(Some(self.closing())),
                Event::ExitDeadline => return Err("Antigravity ended without a result".into()),
                // The agent did not confirm the stop; its process tree is ended.
                Event::StopDeadline => return Ok(Some(self.closing())),
                Event::PushDeadline => {
                    if let Some(pushed) = &mut self.pushed {
                        pushed.expire(self.events);
                    }
                }
                Event::Control(control) => match control {
                    Some(ProviderControl::Shutdown) | None => return Ok(None),
                    // Stop was sent and answered every open request; nothing
                    // is answered after it.
                    Some(
                        ProviderControl::Interrupt
                        | ProviderControl::Answer { .. }
                        | ProviderControl::AnswerQuestion { .. },
                    ) if self.stopping => {}
                    // The cancel already went out with the drain; the Turn
                    // now ends as stopped.
                    Some(ProviderControl::Interrupt) if self.draining.is_some() => {
                        self.stopping = true;
                    }
                    Some(ProviderControl::Interrupt) => {
                        self.stopping = true;
                        stop_deadline = Some(Instant::now() + STOP_LIMIT);
                        if connection.cancel(self.session).await.is_err() {
                            return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                        }
                        // A cancelled prompt answers its open requests as cancelled, never allowed.
                        for (_, request) in self.pending.drain() {
                            if connection
                                .respond(&request.native_id, request.cancelled())
                                .await
                                .is_err()
                            {
                                return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                            }
                        }
                    }
                    Some(ProviderControl::Steer {
                        command_id,
                        text,
                        skills,
                        attachments,
                        permit,
                        ..
                    }) => {
                        if !self.steering_ready || self.quiet() || self.pushed.is_some() {
                            steering::reject(
                                self.events,
                                command_id,
                                "Antigravity cannot take input into this turn now",
                            );
                        } else {
                            let text = crate::command_catalog::prompt_text(&text, &skills);
                            self.pushed = steering::send(
                                connection,
                                self.events,
                                self.session,
                                command_id,
                                prompt_blocks(&text, &attachments),
                                permit,
                            )
                            .await?;
                        }
                    }
                    Some(ProviderControl::Answer {
                        reference,
                        option_id,
                        permit,
                    }) => {
                        if permit.is_live()
                            && let Some(request) = self.pending.get(&reference)
                        {
                            let option = request.approval(&option_id)?.to_owned();
                            // Claim where the write begins; a Stop recorded first
                            // keeps the request pending and nothing is written.
                            if permit.try_submit() {
                                connection
                                    .respond(&request.native_id, permission_selected(&option))
                                    .await?;
                                self.answered(reference, option_id == "deny");
                            }
                        }
                    }
                    Some(ProviderControl::AnswerQuestion {
                        reference,
                        answers,
                        permit,
                    }) => {
                        if permit.is_live()
                            && let Some(request) = self.pending.get(&reference)
                        {
                            let response = request.answer(&answers)?;
                            if permit.try_submit() {
                                connection.respond(&request.native_id, response).await?;
                                self.answered(reference, false);
                            }
                        }
                    }
                },
                Event::Frame(Err(_)) if self.quiet() => return Ok(Some(self.closing())),
                Event::Frame(Err(error)) => return Err(error),
                Event::Frame(Ok(Incoming::Response {
                    id,
                    result: Ok(result),
                })) if id == prompt
                    && !self.stopping
                    && self.draining.is_none()
                    && result["stopReason"] == "end_turn"
                    && let Some(pushed) = self.pushed.take() =>
                {
                    // agy hands off immediately. The new prompt can run for
                    // minutes or itself hand off before the Turn ends.
                    self.count_usage(&result["usage"]);
                    prompt = pushed.request();
                    pushed.confirm(self.events);
                }
                // The pushed prompt being drained settled: no work of it is left.
                Event::Frame(Ok(Incoming::Response { id, .. }))
                    if self.draining.is_some()
                        && self
                            .pushed
                            .as_ref()
                            .is_some_and(|pushed| pushed.request() == id) =>
                {
                    if let Some(pushed) = self.pushed.take() {
                        pushed.abandon(self.events);
                    }
                    return Ok(self.drained());
                }
                Event::Frame(Ok(Incoming::Response { id, result }))
                    if id == prompt && self.draining.is_none() =>
                {
                    // A child's request still open when the prompt ends has no one left to
                    // answer it; it is cancelled, as Stop cancels them (Gemini round 2, 2.3).
                    for (_, request) in self.pending.drain() {
                        let _ = connection
                            .respond(&request.native_id, request.cancelled())
                            .await;
                    }
                    if self.pushed.is_none() {
                        return self.finish(result).map(Some);
                    }
                    // The prompt ended without handing over: the agent may run
                    // the pushed prompt as a Turn of its own. Keep this end and
                    // cancel it, within the Stop limit (a Stop's own cancel and
                    // deadline already cover it).
                    let end = if self.stopping {
                        Outcome::Interrupted.into()
                    } else {
                        self.finish(result)?
                    };
                    self.draining = Some(end);
                    if !self.stopping {
                        stop_deadline = Some(Instant::now() + STOP_LIMIT);
                        if connection.cancel(self.session).await.is_err() {
                            return Ok(Some(self.closing()));
                        }
                    }
                }
                // The pushed prompt answered while the Turn's own still
                // runs: the agent refused it, and the Turn goes on as it was.
                Event::Frame(Ok(Incoming::Response { id, result }))
                    if self
                        .pushed
                        .as_ref()
                        .is_some_and(|pushed| pushed.request() == id) =>
                {
                    if let Some(pushed) = self.pushed.take() {
                        pushed.unconfirmed(&result, self.events);
                    }
                }
                // A reply to an earlier exchange; nothing waits for it.
                Event::Frame(Ok(Incoming::Response { .. })) => {}
                Event::Frame(Ok(Incoming::Notification { method, params })) => {
                    // Updates after a Stop still settle the calls it ended.
                    if method == "session/update" {
                        self.update(&params)?;
                    }
                }
                Event::Frame(Ok(Incoming::Request { id, method, params })) => {
                    match method.as_str() {
                        "session/request_permission" if self.quiet() => {
                            if connection
                                .respond(&id, permission_cancelled())
                                .await
                                .is_err()
                            {
                                return Ok(Some(self.closing()));
                            }
                        }
                        "session/request_permission" => {
                            self.permission(connection, &id, &params).await?;
                        }
                        "elicitation/create" if self.quiet() => {
                            if connection
                                .respond(&id, elicitation_cancelled())
                                .await
                                .is_err()
                            {
                                return Ok(Some(self.closing()));
                            }
                        }
                        "elicitation/create" => self.form(connection, &id, &params).await?,
                        _ if self.quiet() => {
                            if connection.reject_method(&id).await.is_err() {
                                return Ok(Some(self.closing()));
                            }
                        }
                        _ => connection.reject_method(&id).await?,
                    }
                }
            }
        }
    }

    fn answered(&mut self, reference: String, denied: bool) {
        if let Some(request) = self.pending.remove(&reference) {
            if denied {
                self.denied.insert(request.tool_call_id.clone());
            }
            self.submitted
                .insert(reference.clone(), request.tool_call_id);
        }
        let _ = self
            .events
            .send(ProviderEvent::ResponseSubmitted { reference });
    }

    fn update(&mut self, params: &Value) -> Result<(), String> {
        let (session, update) =
            session_update(params).map_err(|problem| format!("Antigravity protocol: {problem}"))?;
        if session != self.session {
            return Ok(());
        }
        // Settings and catalog notifications can still be arriving from setup.
        if matches!(
            update,
            SessionUpdate::MessageChunk { .. }
                | SessionUpdate::ThoughtChunk { .. }
                | SessionUpdate::ToolCall { .. }
                | SessionUpdate::Plan(_)
        ) {
            self.ready_to_steer();
        }
        match update {
            SessionUpdate::MessageChunk { text, message_id } => {
                self.produced |= !text.is_empty();
                self.streams
                    .chunk(ItemKind::AssistantMessage, message_id, text, self.events);
            }
            SessionUpdate::ThoughtChunk { text, message_id } => {
                self.streams
                    .chunk(ItemKind::Reasoning, message_id, text, self.events);
            }
            SessionUpdate::ToolCall { id, fields } => {
                // The agent moving a call on shows it received the answer.
                self.submitted.retain(|reference, tool_call_id| {
                    if tool_call_id.as_str() != id {
                        return true;
                    }
                    let _ = self.events.send(ProviderEvent::RequestResolved {
                        reference: reference.clone(),
                    });
                    false
                });
                // A question is a Request, not work. Keep its id so later partial
                // updates that omit `name` stay hidden too.
                if fields["name"] == QUESTION_TOOL {
                    self.question_tools.insert(id.into());
                }
                // `update_steps` carries the model's step checklist as a tool call
                // rather than an ACP `plan` update; map it to Turn tasks and keep it
                // out of the work timeline.
                if fields["name"] == STEPS_TOOL {
                    self.steps_tools.insert(id.into());
                }
                // A launch carrying a child's prefix is that child's own child.
                let new_launch =
                    fields["name"] == subagent::LAUNCH_TOOL && !self.subagents.launched(id);
                let parent = new_launch.then(|| self.subagents.owner(id)).flatten().map(
                    |(child, recorded)| {
                        if let Some(event) = recorded {
                            let _ = self.events.send(event);
                        }
                        child
                    },
                );
                if self.steps_tools.contains(id) {
                    if let Some(tasks) = tasks_from_steps_tool(fields) {
                        self.emit_tasks(tasks);
                    }
                } else if let Some(launched) = self.subagents.launch(id, fields, parent.clone()) {
                    // A child's own launch, like any call of a child, leaves the parent's
                    // streaming reply open (Gemini round 2, partial #15).
                    if new_launch && parent.is_none() {
                        self.streams.finish(self.events);
                    }
                    self.produced = true;
                    for event in launched {
                        let _ = self.events.send(event);
                    }
                } else if !id.starts_with(QUESTION_PREFIX) && !self.question_tools.contains(id) {
                    self.tool_call(id, fields);
                }
            }
            SessionUpdate::Plan(entries) => {
                let steps = entries
                    .iter()
                    .filter(|entry| !entry.content.trim().is_empty())
                    .take(TurnTasks::MAX_STEPS)
                    .enumerate()
                    .map(|(index, entry)| TurnTask {
                        id: format!("step-{index}"),
                        text: entry.content[..entry.content.floor_char_boundary(512)].into(),
                        status: match entry.status {
                            "completed" | "done" => TaskStatus::Completed,
                            "in_progress" => TaskStatus::InProgress,
                            _ => TaskStatus::Pending,
                        },
                    })
                    .collect();
                self.emit_tasks(TurnTasks {
                    explanation: None,
                    steps,
                });
            }
            SessionUpdate::Usage { used, size } => {
                let tokens = |count: u64| count.min(u32::MAX as u64) as u32;
                let _ = self.events.send(ProviderEvent::UsageUpdated {
                    usage: None,
                    context: Some(TurnContextUsage {
                        used_tokens: tokens(used),
                        max_tokens: Some(tokens(size)),
                        prompt_cache_minutes: None,
                    }),
                });
            }
            SessionUpdate::AvailableCommands(_) => {
                crate::command_catalog::report(
                    params,
                    self.workspace,
                    self.events,
                    &self.reported_lists,
                );
            }
            SessionUpdate::Other(_) => {}
        }
        Ok(())
    }

    fn emit_tasks(&mut self, tasks: TurnTasks) {
        if !tasks.is_valid() || self.last_tasks.as_ref() == Some(&tasks) {
            return;
        }
        self.last_tasks = Some(tasks.clone());
        let _ = self.events.send(ProviderEvent::TasksUpdated { tasks });
    }

    /// The child a call belongs to, sending the child's record first if it
    /// is new here.
    fn call_owner(&mut self, id: &str) -> Option<String> {
        self.subagents.owner(id).map(|(child, recorded)| {
            if let Some(event) = recorded {
                let _ = self.events.send(event);
            }
            child
        })
    }

    fn send_for(&self, child: Option<String>, event: ProviderEvent) {
        let _ = self.events.send(match child {
            Some(child) => ProviderEvent::Child {
                child,
                event: Box::new(event),
            },
            None => event,
        });
    }

    fn tool_call(&mut self, id: &str, fields: &Value) {
        let child = self.call_owner(id);
        self.produced = true;
        // A repeated update changes nothing, so it leaves an open reply open.
        if self.tools.repeats(id, fields) {
            return;
        }
        // A child's call does not end the parent's streaming message or thought.
        if child.is_none() {
            self.streams.finish(self.events);
        }
        let call = self.tools.merge(id, fields);
        let (item_kind, text, mut work) = transcript_tool(
            call.fields(),
            self.workspace,
            self.denied.contains(id),
            self.agent_tools,
        );
        // A call Antigravity fails after Stop was interrupted, as T3 Code
        // shows it.
        if self.stopping && work.status == WorkStatus::Failed {
            work.status = WorkStatus::Interrupted;
        }
        // Use the merged call: the completion often carries only the status.
        if child.is_none()
            && work.status == WorkStatus::Succeeded
            && call.fields()["name"] == "manage_subagents"
            && call.raw_input()["Action"] == "kill_all"
        {
            for event in self.subagents.stop_all() {
                let _ = self.events.send(event);
            }
        }
        let completed = call.ended();
        let event = ProviderEvent::ItemUpdated {
            completed,
            reference: id.into(),
            item_kind,
            text,
            work: Some(work),
        };
        self.send_for(child, event);
        if completed {
            self.tools.remove(id);
        }
    }

    /// A Turn that ends leaves no call running. One Antigravity never ended
    /// is interrupted when the Turn was, as T3 Code shows it, and otherwise
    /// unconfirmed, since nothing reported its result; a denied one stays
    /// declined. A shutdown leaves them to startup recovery.
    fn settle_open_tools(&mut self, end: &Result<Option<TurnEnd>, String>) {
        let status = match end {
            Ok(Some(TurnEnd {
                outcome: Outcome::Interrupted,
                ..
            })) => WorkStatus::Interrupted,
            Ok(Some(_)) | Err(_) => WorkStatus::Unconfirmed,
            Ok(None) => return,
        };
        for (id, call) in self.tools.take_open() {
            let child = self.call_owner(&id);
            let denied = self.denied.contains(&id);
            let (item_kind, text, mut work) =
                transcript_tool(call.fields(), self.workspace, denied, self.agent_tools);
            work.status = if denied { WorkStatus::Declined } else { status };
            let event = ProviderEvent::ItemUpdated {
                completed: true,
                reference: id,
                item_kind,
                text,
                work: Some(work),
            };
            self.send_for(child, event);
        }
    }

    async fn permission(
        &mut self,
        connection: &mut Connection,
        id: &Value,
        params: &Value,
    ) -> Result<(), String> {
        let request = permission_request(params)
            .map_err(|problem| format!("Antigravity protocol: {problem}"))?;
        let reference = request::reference(id);
        if !self.seen.insert(reference.clone()) {
            return Err("Duplicate Antigravity request id".into());
        }
        if request.session != self.session {
            return connection.refuse(id).await;
        }
        match request::normalize(
            id,
            &request,
            self.mode.answers_approvals(),
            self.agent_tools,
        )? {
            Normalized::Allow(option) => connection.respond(id, permission_selected(&option)).await,
            Normalized::Ask(pending, event) => {
                // The approval points at its tool call, so that item comes first.
                if !pending.is_question() {
                    self.tool_call(&request.tool_call_id, &request.tool_call);
                }
                // A call carrying a child's prefix asks for that child.
                let event = match self.subagents.owner(&request.tool_call_id) {
                    Some((child, recorded)) => {
                        // A question has no tool call before it: the child may be new here.
                        if let Some(recorded) = recorded {
                            let _ = self.events.send(recorded);
                        }
                        if self.mode == crate::Mode::Manual && !pending.is_question() {
                            self.denied.insert(request.tool_call_id.clone());
                            return connection.respond(id, request.decline()).await;
                        }
                        ProviderEvent::Child { child, event }
                    }
                    None => *event,
                };
                self.pending.insert(reference, pending);
                let _ = self.events.send(event);
                Ok(())
            }
        }
    }

    /// A form the agent asks the user to fill: Antigravity's questions.
    async fn form(
        &mut self,
        connection: &mut Connection,
        id: &Value,
        params: &Value,
    ) -> Result<(), String> {
        let reference = request::reference(id);
        if !self.seen.insert(reference.clone()) {
            return Err("Duplicate Antigravity request id".into());
        }
        // A form this app cannot show is declined; the agent asks in the chat.
        let Ok(form) = form_elicitation(params) else {
            return connection.respond(id, elicitation_declined()).await;
        };
        if form.session.as_deref() != Some(self.session) {
            return connection.refuse(id).await;
        }
        match request::form(id, &form) {
            Some((pending, event)) => {
                self.streams.finish(self.events);
                self.produced = true;
                self.pending.insert(reference, pending);
                let _ = self.events.send(event);
                Ok(())
            }
            None => connection.respond(id, elicitation_declined()).await,
        }
    }

    fn finish(
        &mut self,
        result: Result<Value, bytebite_code_acp::RpcError>,
    ) -> Result<TurnEnd, String> {
        let result = match result {
            Ok(result) => result,
            Err(_) if self.stopping => return Ok(Outcome::Interrupted.into()),
            Err(error) => {
                let message = match error.message.trim() {
                    "" => format!("Antigravity failed this turn (code {})", error.code),
                    message => message.to_owned(),
                };
                return Ok(Outcome::Failed {
                    message,
                    detail: None,
                    limit: None,
                }
                .into());
            }
        };
        let reason = result["stopReason"]
            .as_str()
            .ok_or("Antigravity protocol: prompt result has no stop reason")?;
        if reason == "cancelled" {
            return Ok(Outcome::Interrupted.into());
        }
        self.streams.finish(self.events);
        // The agent reports an exhausted quota only as a refusal, as T3 Code
        // reads it. The protocol carries no reset, so Resume stays manual (GEN-72).
        if reason == "refusal" {
            return Ok(Outcome::Failed {
                message: "You have reached your Antigravity quota for this period.".into(),
                detail: None,
                limit: Some(bytebite_code_contracts::TurnLimit::default()),
            }
            .into());
        }
        if self.compaction {
            return Ok(self.compaction_end(reason));
        }
        let notice = match reason {
            "end_turn" if self.produced => None,
            "end_turn" => Some("Antigravity completed without a reply.".to_owned()),
            "max_tokens" => Some("Antigravity stopped at the model's output limit.".to_owned()),
            "max_turn_requests" => {
                Some("Antigravity stopped at its limit of model requests for one turn.".to_owned())
            }
            other => Some(format!("Antigravity stopped: {other}")),
        };
        if let Some(text) = notice {
            let _ = self.events.send(ProviderEvent::ItemUpdated {
                completed: true,
                reference: "antigravity-result".into(),
                item_kind: ItemKind::Notice,
                text,
                work: None,
            });
        }
        // An answer the agent never referred to again is settled by its result.
        for (reference, _) in self.submitted.drain() {
            let _ = self
                .events
                .send(ProviderEvent::RequestResolved { reference });
        }
        self.count_usage(&result["usage"]);
        Ok(TurnEnd {
            cessation_confirmed: true,
            outcome: Outcome::Completed,
            usage: self.counted_usage.take(),
            retain_runtime: true,
        })
    }

    /// Add one prompt's usage to the Turn's. A prompt that ended before any
    /// model request of its own states none, and that part is counted in the
    /// prompt that took over (observed), so a missing one adds nothing.
    fn count_usage(&mut self, report: &Value) {
        let usage = prompt_usage(report);
        self.invalid_usage |= usage.is_none() && !report.is_null();
        self.counted_usage = match (self.counted_usage.take(), usage) {
            (Some(counted), Some(usage)) => turn_usage::summed(Some(counted), Some(usage)),
            (counted, usage) => counted.or(usage),
        };
        if self.invalid_usage
            && let Some(usage) = &mut self.counted_usage
        {
            usage.coverage = TurnUsageCoverage::Partial;
        }
    }

    /// The first update shows the prompt running: from here a second prompt
    /// steers it (D-79). Plan and compaction never take input.
    fn ready_to_steer(&mut self) {
        if self.steering_allowed && !self.steering_ready && !self.quiet() {
            self.steering_ready = true;
            let _ = self.events.send(ProviderEvent::SteeringReady);
        }
    }
}

impl Turn<'_> {
    /// A compaction's end, inferred as T3 Code cannot: `end_turn` without a
    /// reply compacted (verified live with agy 1.5.24); a reply means the
    /// agent read `/compact` as ordinary input, as older agy did.
    fn compaction_end(&self, reason: &str) -> TurnEnd {
        let message = match reason {
            "end_turn" if !self.produced => {
                let _ = self.events.send(ProviderEvent::Compacted {
                    tokens_before: None,
                    tokens_after: None,
                });
                return Outcome::Completed.into();
            }
            "end_turn" => "Antigravity did not compact the conversation.".to_owned(),
            other => format!("Antigravity stopped: {other}"),
        };
        Outcome::Failed {
            message,
            detail: Some(format!("stopReason: {reason}")),
            limit: None,
        }
        .into()
    }
}

/// agy excludes cache reads from input but includes thoughts in output.
/// Check the independently reported total before merging prompt reports.
fn prompt_usage(usage: &Value) -> Option<TurnUsage> {
    let count = |key: &str| u32::try_from(usage[key].as_u64()?).ok();
    let optional = |key: &str| {
        if usage[key].is_null() {
            Some(None)
        } else {
            count(key).map(Some)
        }
    };
    let cached = optional("cachedReadTokens")?;
    let written = optional("cachedWriteTokens")?;
    let input = count("inputTokens")?.checked_add(cached.unwrap_or(0))?;
    let output = count("outputTokens")?;
    if written.unwrap_or(0) > input - cached.unwrap_or(0)
        || optional("totalTokens")?.is_some_and(|total| input.checked_add(output) != Some(total))
    {
        return None;
    }
    let usage = TurnUsage {
        counts: TokenCounts {
            input_tokens: Some(input),
            output_tokens: Some(output),
            cached_input_tokens: cached,
            cache_creation_input_tokens: written,
            reasoning_output_tokens: optional("thoughtTokens")?,
        },
        source: TurnUsageSource::AntigravityPromptResult,
        coverage: TurnUsageCoverage::Complete,
        scope: TurnUsageScope::MainAgent,
    };
    usage.is_valid().then_some(usage)
}

fn tasks_from_steps_tool(fields: &Value) -> Option<TurnTasks> {
    let raw_steps = fields["rawInput"]["steps"]
        .as_array()
        .or_else(|| fields["args"]["steps"].as_array())?;
    let steps: Vec<TurnTask> = raw_steps
        .iter()
        .filter_map(|step| {
            let text = step["title"]
                .as_str()
                .or_else(|| step["content"].as_str())
                .filter(|text| !text.trim().is_empty())?;
            let status = match step["status"].as_str().unwrap_or("pending") {
                "done" | "completed" => TaskStatus::Completed,
                "in_progress" => TaskStatus::InProgress,
                _ => TaskStatus::Pending,
            };
            Some((text, status))
        })
        .take(TurnTasks::MAX_STEPS)
        .enumerate()
        .map(|(index, (text, status))| TurnTask {
            id: format!("step-{index}"),
            text: text[..text.floor_char_boundary(512)].into(),
            status,
        })
        .collect();
    if steps.is_empty() {
        return None;
    }
    Some(TurnTasks {
        explanation: None,
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_wrapped_send_is_recorded_as_the_endpoint_tool_not_a_shell_command() {
        let arguments = json!({"session_id":"parent","text":"ready"});
        let input =
            json!({"ServerName":"bytebite-code","ToolName":"send_message","Arguments":arguments});
        let tool = json!({"name":"call_mcp_tool","kind":"execute","title":"MCP Tool send_message",
            "args":input,"rawInput":input,"rawOutput":{"status":"sent"},"status":"completed"});
        let (kind, text, work) = transcript_tool(&tool, Path::new("/tmp"), false, true);
        assert_eq!(kind, ItemKind::McpToolCall);
        assert_eq!(work.title, "bytebite-code.send_message");
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), arguments);
        assert_eq!(
            serde_json::from_str::<Value>(&work.output).unwrap(),
            json!({"status":"sent"})
        );
        assert_ne!(
            transcript_tool(&tool, Path::new("/tmp"), false, false).0,
            ItemKind::McpToolCall
        );
    }

    #[test]
    fn endpoint_sends_keep_their_identity_even_when_the_final_update_omits_it() {
        let (events, mut received) = mpsc::unbounded_channel();
        let mut turn = test_turn(&events);
        turn.agent_tools = true;
        for (id, name, expected) in [
            (
                "ours",
                "mcp_bytebite-code_send_message",
                ItemKind::McpToolCall,
            ),
            ("other", "mcp_elsewhere_send_message", ItemKind::Tool),
            (
                "extra",
                "mcp_bytebite-code_send_message_extra",
                ItemKind::Tool,
            ),
        ] {
            turn.tool_call(
                id,
                &json!({"name":name, "title":"send_message", "kind":"other","status":"pending"}),
            );
            turn.tool_call(id, &json!({"status":"completed"}));
            for completed in [false, true] {
                let ProviderEvent::ItemUpdated {
                    item_kind,
                    work: Some(work),
                    completed: ended,
                    ..
                } = received.try_recv().unwrap()
                else {
                    panic!("expected a tool update");
                };
                assert_eq!(ended, completed);
                assert_eq!(item_kind, expected);
                if expected == ItemKind::McpToolCall {
                    assert_eq!(work.title, "bytebite-code.send_message");
                }
            }
        }
    }

    #[test]
    fn prompt_usage_matches_the_reported_total_without_readding_thoughts() {
        // Captured agy response. Of the 34 output tokens, 28 were thinking.
        let report = json!({
            "inputTokens": 2334, "outputTokens": 34, "cachedReadTokens": 8920,
            "cachedWriteTokens": 0, "thoughtTokens": 28, "totalTokens": 11288
        });
        let usage = prompt_usage(&report).unwrap();
        assert_eq!(usage.counts.output_tokens, Some(34));
        assert_eq!(usage.counts.reasoning_output_tokens, Some(28));
        assert_eq!(usage.counts.input_tokens, Some(11254));
        let mut wrong = report;
        wrong["totalTokens"] = json!(11289);
        assert!(prompt_usage(&wrong).is_none());

        let (events, _) = mpsc::unbounded_channel();
        let mut turn = test_turn(&events);
        turn.count_usage(&wrong);
        turn.count_usage(&json!({"inputTokens": 3, "outputTokens": 2, "totalTokens": 5}));
        assert_eq!(
            turn.counted_usage.unwrap().coverage,
            TurnUsageCoverage::Partial
        );
    }

    #[test]
    fn prompt_usage_counts_cached_and_thinking_tokens_inside_their_totals() {
        let usage = prompt_usage(&json!({
            "inputTokens": 100, "outputTokens": 70, "cachedReadTokens": 400,
            "cachedWriteTokens": 30, "thoughtTokens": 50, "totalTokens": 570
        }))
        .unwrap();
        assert_eq!(
            usage.counts,
            TokenCounts {
                input_tokens: Some(500),
                output_tokens: Some(70),
                cached_input_tokens: Some(400),
                cache_creation_input_tokens: Some(30),
                reasoning_output_tokens: Some(50),
            }
        );
        assert_eq!(prompt_usage(&json!(null)), None);
    }

    fn test_turn(events: &mpsc::UnboundedSender<ProviderEvent>) -> Turn<'_> {
        let workspace = Path::new("/tmp/workspace");
        Turn {
            session: "sess-1",
            workspace,
            mode: crate::Mode::Manual,
            agent_tools: false,
            events,
            streams: Streams::default(),
            tools: ToolCalls::default(),
            pending: HashMap::new(),
            seen: HashSet::new(),
            submitted: HashMap::new(),
            denied: HashSet::new(),
            question_tools: HashSet::new(),
            steps_tools: HashSet::new(),
            last_tasks: None,
            produced: false,
            reported_lists: Default::default(),
            subagents: Subagents::default(),
            stopping: false,
            compaction: false,
            steering_allowed: true,
            steering_ready: false,
            pushed: None,
            draining: None,
            counted_usage: None,
            invalid_usage: false,
        }
    }

    #[test]
    fn parallel_launches_keep_their_activity_and_stop_only_on_confirmed_kill_all() {
        use bytebite_code_contracts::SubagentState;
        let (events, mut received) = mpsc::unbounded_channel();
        let mut turn = test_turn(&events);
        let mut send = |update: Value| {
            turn.update(&json!({"sessionId":"sess-1", "update":update}))
                .unwrap()
        };
        for i in 0..5 {
            send(
                json!({"sessionUpdate":"tool_call","toolCallId":format!("launch-{i}"),
                "name":"invoke_subagent","status":"pending","rawInput":{"Role":format!("Researcher {i}")}}),
            );
        }
        for i in 0..5 {
            let body = format!(
                "Created the following subagent:\n{{\"conversationId\":  \"worker-{i}\"}}\nDone."
            );
            send(
                json!({"sessionUpdate":"tool_call_update","toolCallId":format!("launch-{i}"),
                "status":"completed","content":[{"type":"content","content":{"type":"text","text":body}}]}),
            );
        }
        for i in (0..5).rev() {
            send(
                json!({"sessionUpdate":"tool_call","toolCallId":format!("worker-{i}:read"),"name":"read","status":"completed"}),
            );
        }
        for status in ["failed", "completed"] {
            send(
                json!({"sessionUpdate":"tool_call","toolCallId":status,"name":"manage_subagents",
                "status":"pending","rawInput":{"Action":"kill_all"}}),
            );
            send(json!({"sessionUpdate":"tool_call_update","toolCallId":status,"status":status}));
        }
        let mut states = vec![];
        let mut activity = vec![];
        let mut refused = false;
        while let Ok(event) = received.try_recv() {
            match event {
                ProviderEvent::Subagent { event } => {
                    if event.state == Some(SubagentState::Stopped) {
                        assert!(refused);
                    }
                    states.push((event.reference, event.state));
                }
                ProviderEvent::Child { child, .. } => activity.push(child),
                ProviderEvent::ItemUpdated {
                    reference,
                    completed: true,
                    ..
                } if reference == "failed" => refused = true,
                _ => {}
            }
        }
        assert_eq!(
            activity,
            (0..5)
                .rev()
                .map(|i| format!("launch-{i}"))
                .collect::<Vec<_>>()
        );
        assert_eq!(states.len(), 10);
        for i in 0..5 {
            assert_eq!(
                states[i],
                (format!("launch-{i}"), Some(SubagentState::Running))
            );
            assert_eq!(
                states[i + 5],
                (format!("launch-{i}"), Some(SubagentState::Stopped))
            );
        }
        assert!(turn.subagents.finish(true).is_empty());
    }

    #[test]
    fn update_steps_tool_calls_emit_tasks_updated_and_stay_out_of_work_items() {
        let (events, mut received) = mpsc::unbounded_channel();
        let mut turn = test_turn(&events);

        // Exact wire shape observed from `agy acp` 1.5.25 for `update_steps`.
        turn.update(&json!({
            "sessionId": "sess-1",
            "update": {
                "sessionUpdate": "tool_call",
                "toolCallId": "call_1",
                "name": "update_steps",
                "status": "in_progress",
                "kind": "other",
                "title": "Run update_steps",
                "rawInput": {
                    "steps": [
                        {"status": "done", "title": "Initialize task setup"},
                        {"status": "in_progress", "title": "Process main step"},
                        {"status": "pending", "title": "Finalize output"}
                    ]
                }
            }
        }))
        .unwrap();
        // Partial completion update omitting `name` must neither duplicate tasks nor emit a tool item.
        turn.update(&json!({
            "sessionId": "sess-1",
            "update": {
                "sessionUpdate": "tool_call_update",
                "toolCallId": "call_1",
                "status": "completed",
                "rawInput": {
                    "steps": [
                        {"status": "done", "title": "Initialize task setup"},
                        {"status": "in_progress", "title": "Process main step"},
                        {"status": "pending", "title": "Finalize output"}
                    ]
                }
            }
        }))
        .unwrap();
        // Subsequent call using `args` fallback advances step 2 to done.
        turn.update(&json!({
            "sessionId": "sess-1",
            "update": {
                "sessionUpdate": "tool_call",
                "toolCallId": "call_2",
                "name": "update_steps",
                "status": "in_progress",
                "args": {
                    "steps": [
                        {"status": "done", "title": "Initialize task setup"},
                        {"status": "done", "title": "Process main step"},
                        {"status": "in_progress", "title": "Finalize output"}
                    ]
                }
            }
        }))
        .unwrap();

        drop(events);
        let mut updates = vec![];
        while let Some(event) = received.blocking_recv() {
            match event {
                ProviderEvent::TasksUpdated { tasks } => updates.push(tasks),
                // The first call also shows that the prompt is running.
                ProviderEvent::SteeringReady => {}
                other => panic!("unexpected event for update_steps: {other:?}"),
            }
        }
        assert_eq!(updates.len(), 2);
        assert_eq!(
            updates[0]
                .steps
                .iter()
                .map(|step| (step.text.as_str(), step.status))
                .collect::<Vec<_>>(),
            [
                ("Initialize task setup", TaskStatus::Completed),
                ("Process main step", TaskStatus::InProgress),
                ("Finalize output", TaskStatus::Pending),
            ]
        );
        assert_eq!(
            updates[1]
                .steps
                .iter()
                .map(|step| (step.text.as_str(), step.status))
                .collect::<Vec<_>>(),
            [
                ("Initialize task setup", TaskStatus::Completed),
                ("Process main step", TaskStatus::Completed),
                ("Finalize output", TaskStatus::InProgress),
            ]
        );
    }
}
