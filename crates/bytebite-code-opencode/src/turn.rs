use crate::{
    AGENT, AttachedRuntime,
    request::{self, Normalized, Pending},
    steering::{self, PendingSteer},
    subagent::{self, Children, Launch},
};
use bytebite_code_acp::{
    Connection, Incoming, PromptWrite, SessionUpdate, Streams, ToolCalls, elicitation_cancelled,
    elicitation_declined, form_elicitation, permission_cancelled, permission_request,
    permission_selected, prompt_blocks, session_update, tool_item, withdrawn_request,
};
use bytebite_code_contracts::{
    CompactionState, ItemKind, TaskStatus, TokenCounts, TurnContextUsage, TurnTask, TurnTasks,
    TurnUsage, TurnUsageCoverage, TurnUsageScope, TurnUsageSource, WorkStatus,
};
use bytebite_code_provider::{
    ProviderControl, TurnEnd, TurnRequest,
    execution::PromptReadiness,
    protocol::{Outcome, ProviderEvent},
};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::Path,
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{self, Instant},
};

/// How long a stopped prompt may take to report `cancelled`.
const STOP_LIMIT: Duration = Duration::from_secs(10);
/// Frames already written still drain for this long after the process exits.
const EXIT_DRAIN: Duration = Duration::from_secs(1);
/// The tool OpenCode asks its questions with (observed with 2.4.2).
const QUESTION_TOOL: &str = "question";
/// OpenCode ends the prompt `cancelled` after a denial although no Stop was
/// asked (observed); the Turn says why it ended.
const DENIAL_NOTICE: &str = "OpenCode ended this turn because you denied a step.";

pub(crate) async fn run_turn(
    attached: &mut AttachedRuntime,
    request: &TurnRequest,
    controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<Option<TurnEnd>, String> {
    let settings = attached.settings_for(&request.model_selection, request.work_modes.as_ref())?;
    if attached.applied.as_ref() != Some(&settings) {
        return Err("OpenCode settings were not acknowledged before this turn".into());
    }
    let session = attached
        .session
        .clone()
        .ok_or("OpenCode has no open conversation")?;
    let mut reported = vec![];
    let (children, workspace) = (&mut attached.children, &attached.launch.workspace);
    attached
        .connection
        .leave_idle_observing(|method, params| {
            if method == subagent::CHILD_UPDATE {
                reported.extend(children.notification(&session, params, workspace));
            } else if method == "session/update" {
                crate::command_catalog::report(params, &session, events);
            }
        })
        .await?;
    for event in reported {
        let _ = events.send(event);
    }
    let blocks = prompt_blocks(&request.text, &request.attachments);
    let prompt = match attached
        .connection
        .prompt(&session, blocks, attached.prompt_guard.as_ref())
        .await?
    {
        PromptWrite::Sent(id) => id,
        PromptWrite::Held(PromptReadiness::Stopped) => {
            return Ok(Some(stop_children(
                &mut attached.children,
                &attached.launch.workspace,
                events,
            )));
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
    attached.children.turn_started();
    if !attached.steers || request.compaction {
        let _ = events.send(ProviderEvent::SteeringUnavailable);
    }
    let _ = events.send(ProviderEvent::ModelResolved {
        model: settings.model.clone(),
    });
    if std::mem::take(&mut attached.fresh) {
        let _ = events.send(ProviderEvent::ConversationConfirmed {
            reference: session.clone(),
        });
    }
    let mut turn = Turn {
        permission: crate::permission_mode::selected(request.work_modes.as_ref())?,
        session: &session,
        workspace: &attached.launch.workspace,
        children: &mut attached.children,
        events,
        streams: Streams::default(),
        tools: ToolCalls::default(),
        diffs: HashMap::new(),
        pending: HashMap::new(),
        pending_children: HashMap::new(),
        withheld: HashMap::new(),
        seen: HashSet::new(),
        submitted: HashMap::new(),
        denied: HashSet::new(),
        question_tools: HashSet::new(),
        last_tasks: None,
        produced: false,
        compaction: request.compaction.then_some(Compaction::Unconfirmed),
        inline_compactions: HashSet::new(),
        stopping: false,
        steers: attached.steers && !request.compaction,
        steering_ready: false,
        pending_steer: None,
    };
    let end = turn.read(&mut attached.connection, prompt, controls).await;
    turn.settle_open_tools(&end);
    // Children outlive the prompt, also a stopped one (observed): each still
    // working goes on in the background, before the Turn's end is reported.
    // A Turn that fails or closes its runtime takes them with its process,
    // so none is carried; the Turn's settling ends them unknown (GEN-302,
    // sixth outside review).
    if matches!(&end, Ok(Some(end)) if end.retain_runtime) {
        for event in attached.children.turn_ended() {
            let _ = events.send(event);
        }
    }
    end
}

/// Stop while a child works: every child ends stopped, and the Turn ends
/// interrupted with its runtime closing, which ends the children's process
/// tree (D-76). Without a working child Stop only interrupts the Turn.
pub(crate) fn stop_children(
    children: &mut Children,
    workspace: &Path,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> TurnEnd {
    if !children.any_open() {
        return Outcome::Interrupted.into();
    }
    for event in children.stop_all(workspace) {
        let _ = events.send(event);
    }
    TurnEnd::closing(Outcome::Interrupted)
}

const COMPACTION_FAILED: &str = "OpenCode did not compact the conversation.";

/// An answered request waiting for the agent to act on its call or settle.
struct Submitted {
    tool_call_id: Option<String>,
    child: Option<String>,
}

/// What OpenCode reported of a compaction Turn's compaction (GEN-73).
#[derive(Clone)]
enum Compaction {
    Unconfirmed,
    Completed,
    Failed(String),
}

/// The state of one running prompt.
struct Turn<'a> {
    permission: bytebite_code_contracts::PermissionLevel,
    session: &'a str,
    workspace: &'a Path,
    /// The runtime's subagents, which outlive this Turn.
    children: &'a mut Children,
    events: &'a mpsc::UnboundedSender<ProviderEvent>,
    streams: Streams,
    tools: ToolCalls,
    /// An edit's diff blocks from its permission request, by tool call. The
    /// call's later updates carry none (observed).
    diffs: HashMap<String, Vec<Value>>,
    /// Requests shown to the user and not yet answered, by app reference.
    pending: HashMap<String, Pending>,
    /// Delegated child session id that owns a pending request, by app reference.
    pending_children: HashMap<String, String>,
    /// Requests that arrived after Stop, never shown, with the cancelled
    /// answer each gets unless OpenCode withdraws it, by app reference.
    withheld: HashMap<String, (Value, Value)>,
    seen: HashSet<String>,
    /// Answered requests the agent has not yet acted on, with their owning
    /// tool call (when present) and child session.
    submitted: HashMap<String, Submitted>,
    /// Tool calls the user denied.
    denied: HashSet<String>,
    /// Tool calls that asked a question and must not appear as tool work.
    question_tools: HashSet<String>,
    last_tasks: Option<TurnTasks>,
    /// Whether the agent replied or worked at all.
    produced: bool,
    /// Present on a compaction Turn.
    compaction: Option<Compaction>,
    /// The compactions OpenCode marked inside an ordinary Turn, by message id.
    inline_compactions: HashSet<String>,
    /// Whether Stop was sent. OpenCode still reports the calls it ends after
    /// the cancel, before its result (observed).
    stopping: bool,
    /// Whether the agent advertised `_session/steering`.
    steers: bool,
    /// Whether `SteeringReady` was sent: the prompt was seen running.
    steering_ready: bool,
    /// The one steer written and not yet answered.
    pending_steer: Option<PendingSteer>,
}

enum Event {
    Control(Option<ProviderControl>),
    Frame(Result<Incoming, String>),
    StopDeadline,
    SteerDeadline,
    Monitor,
    ExitDeadline,
}

async fn at(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

fn protocol(problem: &str) -> String {
    format!("{AGENT} protocol: {problem}")
}

impl Turn<'_> {
    async fn read(
        &mut self,
        connection: &mut Connection,
        prompt: u64,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    ) -> Result<Option<TurnEnd>, String> {
        let mut stop_deadline = None;
        // The prompt and steer are separate RPCs. Either response can arrive first.
        let mut prompt_end: Option<TurnEnd> = None;
        // An unresolved steer might have started a prompt the app cannot track.
        let mut steers_resolved = true;
        // A descendant can keep the agent's output open after the agent exits,
        // so end of output alone may never arrive. Watch the process too.
        let mut monitor = time::interval(Duration::from_millis(200));
        let mut exit_deadline = None;
        loop {
            let steer_deadline = self.pending_steer.as_ref().map(PendingSteer::deadline);
            let event = tokio::select! {
                biased;
                // Controls stay read while stopping, so Quit is not held up
                // by the Stop limit.
                control = controls.recv() => Event::Control(control),
                _ = at(stop_deadline), if self.stopping && prompt_end.is_none() => Event::StopDeadline,
                _ = at(steer_deadline), if steer_deadline.is_some() => Event::SteerDeadline,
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
                Event::ExitDeadline | Event::Frame(Err(_)) if prompt_end.is_some() => {
                    return Ok(prompt_end.map(|mut end| {
                        end.retain_runtime = false;
                        end
                    }));
                }
                Event::ExitDeadline if self.stopping => {
                    return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                }
                Event::ExitDeadline => return Err("OpenCode ended without a result".into()),
                // The agent did not confirm the stop; its process tree is ended.
                Event::StopDeadline => return Ok(Some(TurnEnd::closing(Outcome::Interrupted))),
                Event::SteerDeadline => {
                    if let Some(steer) = self.pending_steer.take() {
                        steer.expire(self.events);
                    }
                    steers_resolved = false;
                    if let Some(end) = prompt_end {
                        return Ok(Some(TurnEnd {
                            retain_runtime: false,
                            ..end
                        }));
                    }
                }
                Event::Control(control) => match control {
                    Some(ProviderControl::Shutdown) | None => return Ok(None),
                    // Stop was sent; nothing is answered after it (invariant 3).
                    Some(
                        ProviderControl::Interrupt
                        | ProviderControl::Answer { .. }
                        | ProviderControl::AnswerQuestion { .. },
                    ) if self.stopping => {}
                    // OpenCode's cancel ends no child (observed with 2.4.5),
                    // so with a child working Stop closes the process
                    // instead; the next Turn reopens the conversation.
                    Some(ProviderControl::Interrupt) if self.children.any_open() => {
                        let stopped = stop_children(self.children, self.workspace, self.events);
                        return Ok(Some(prompt_end.map_or(stopped, |end| TurnEnd {
                            retain_runtime: false,
                            ..end
                        })));
                    }
                    Some(ProviderControl::Interrupt) if prompt_end.is_some() => {
                        // The prompt already ended. Stop a late child if one shows up.
                        self.stopping = true;
                    }
                    // OpenCode withdraws its open requests itself after the
                    // cancel (`$/cancel_request`), so none is answered here;
                    // the engine already closed them as cancelled.
                    Some(ProviderControl::Interrupt) => {
                        self.stopping = true;
                        stop_deadline = Some(Instant::now() + STOP_LIMIT);
                        if connection.cancel(self.session).await.is_err() {
                            return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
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
                        if !self.steering_ready || self.stopping || self.pending_steer.is_some() {
                            steering::reject(
                                self.events,
                                command_id,
                                "OpenCode cannot take input into this turn now",
                            );
                        } else if !skills.is_empty() {
                            // This adapter sends no Skills with a prompt either.
                            steering::reject(
                                self.events,
                                command_id,
                                "OpenCode cannot take a Skill into a running turn",
                            );
                        } else {
                            self.pending_steer = steering::send(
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
                Event::Frame(Err(_)) if self.stopping => {
                    return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                }
                Event::Frame(Err(error)) => return Err(error),
                Event::Frame(Ok(Incoming::Response { id, result }))
                    if id == prompt && prompt_end.is_none() =>
                {
                    // A request still open when the prompt ends, neither answered
                    // nor withdrawn, has no one left to answer it: it is
                    // cancelled, never allowed.
                    for (_, request) in self.pending.drain() {
                        let _ = connection
                            .respond(&request.native_id, request.cancelled())
                            .await;
                    }
                    for (_, (id, response)) in self.withheld.drain() {
                        let _ = connection.respond(&id, response).await;
                    }
                    let mut end = self.finish(result)?;
                    end.retain_runtime &= steers_resolved;
                    // A child created after the cancel was sent outlives it
                    // as any child does, so this Stop closes the process
                    // too (D-76; GEN-302, sixth outside review).
                    if self.stopping && self.children.any_open() {
                        let closing = stop_children(self.children, self.workspace, self.events);
                        return Ok(Some(TurnEnd {
                            usage: end.usage,
                            ..closing
                        }));
                    }
                    if self.pending_steer.is_none() {
                        return Ok(Some(end));
                    }
                    self.steering_ready = false;
                    prompt_end = Some(end);
                }
                Event::Frame(Ok(Incoming::Response { id, result }))
                    if self
                        .pending_steer
                        .as_ref()
                        .is_some_and(|steer| steer.answers(id)) =>
                {
                    if let Some(steer) = self.pending_steer.take() {
                        steers_resolved &= steer.settle(result, self.events);
                    }
                    if let Some(mut end) = prompt_end {
                        end.retain_runtime &= steers_resolved;
                        return Ok(Some(end));
                    }
                }
                // A reply to an earlier exchange, or to a steer past its
                // deadline; nothing waits for it.
                Event::Frame(Ok(Incoming::Response { .. })) => {}
                Event::Frame(Ok(Incoming::Notification { method, params })) => {
                    match method.as_str() {
                        "$/cancel_request" if prompt_end.is_none() => self.withdrawn(&params)?,
                        // Updates after a Stop still settle the calls it ended.
                        "session/update" if prompt_end.is_none() => self.update(&params)?,
                        "session/update" => {
                            crate::command_catalog::report(&params, self.session, self.events)
                        }
                        subagent::CHILD_UPDATE => self.child_update(&params),
                        _ => {}
                    }
                    if self.stopping
                        && let Some(end) = prompt_end.take_if(|_| self.children.any_open())
                    {
                        stop_children(self.children, self.workspace, self.events);
                        return Ok(Some(TurnEnd {
                            retain_runtime: false,
                            ..end
                        }));
                    }
                }
                Event::Frame(Ok(Incoming::Request { id, .. })) if prompt_end.is_some() => {
                    let deadline =
                        steer_deadline.expect("a finished prompt only waits for its steer");
                    if !matches!(
                        time::timeout_at(deadline, connection.refuse(&id)).await,
                        Ok(Ok(()))
                    ) {
                        return Ok(prompt_end.map(|end| TurnEnd {
                            retain_runtime: false,
                            ..end
                        }));
                    }
                }
                Event::Frame(Ok(Incoming::Request { id, method, params })) => {
                    let refused = match method.as_str() {
                        // A request already on its way when Stop was sent is
                        // withdrawn by OpenCode like any other, so it is held
                        // unanswered and unshown; one still open at the
                        // prompt's end is cancelled there.
                        "session/request_permission" if self.stopping => {
                            self.withhold(id, permission_cancelled())
                        }
                        "session/request_permission" => {
                            self.permission(connection, &id, &params).await?;
                            Ok(())
                        }
                        "elicitation/create" if self.stopping => {
                            self.withhold(id, elicitation_cancelled())
                        }
                        "elicitation/create" => {
                            self.form(connection, &id, &params).await?;
                            Ok(())
                        }
                        _ => connection.reject_method(&id).await,
                    };
                    match refused {
                        Err(_) if self.stopping => {
                            return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                        }
                        result => result?,
                    }
                }
            }
        }
    }

    fn answered(&mut self, reference: String, denied: bool) {
        if let Some(request) = self.pending.remove(&reference) {
            let child = self.pending_children.remove(&reference);
            if denied {
                self.denied.insert(request.tool_call_id.clone());
                self.children.deny(&request.tool_call_id);
            }
            self.submitted.insert(
                reference.clone(),
                Submitted {
                    tool_call_id: (!request.tool_call_id.is_empty())
                        .then_some(request.tool_call_id),
                    child,
                },
            );
        }
        let _ = self
            .events
            .send(ProviderEvent::ResponseSubmitted { reference });
    }

    /// Hold a request that arrived after Stop, with the answer it gets if
    /// OpenCode never withdraws it.
    fn withhold(&mut self, id: Value, cancelled: Value) -> Result<(), String> {
        let reference = request::reference(&id);
        if !self.seen.insert(reference.clone()) {
            return Err("Duplicate OpenCode request id".into());
        }
        self.withheld.insert(reference, (id, cancelled));
        Ok(())
    }

    /// OpenCode withdrew one of its requests. It gets no response; its
    /// Request closes as cancelled, with or without a Stop.
    fn withdrawn(&mut self, params: &Value) -> Result<(), String> {
        let id = withdrawn_request(params).map_err(protocol)?;
        let reference = request::reference(&id);
        self.withheld.remove(&reference);
        self.pending_children.remove(&reference);
        if self.pending.remove(&reference).is_some() || self.submitted.remove(&reference).is_some()
        {
            let _ = self
                .events
                .send(ProviderEvent::RequestCancelled { reference });
        }
        Ok(())
    }

    fn update(&mut self, params: &Value) -> Result<(), String> {
        let (session, update) = session_update(params).map_err(protocol)?;
        // A child's work never joins the parent's: OpenCode sends it this way
        // only to a client that did not opt in, without the child's status.
        if session != self.session || subagent::child_meta(&params["update"]).is_some() {
            return Ok(());
        }
        if matches!(
            update,
            SessionUpdate::MessageChunk { .. }
                | SessionUpdate::ThoughtChunk { .. }
                | SessionUpdate::ToolCall { .. }
                | SessionUpdate::Plan(_)
        ) {
            self.running();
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
                self.moved_on(None, id);
                // A `subagent` call is shown as the child it starts.
                if self.children.is_launch(id, fields) {
                    match self.children.launch(id, fields, None) {
                        Launch::Child(events) => {
                            self.produced = true;
                            // Only a launch that shows something ends the
                            // reply so far; one that changes nothing leaves
                            // it open, as a repeated tool update does.
                            if !events.is_empty() {
                                self.streams.finish(self.events);
                            }
                            for event in events {
                                let _ = self.events.send(event);
                            }
                        }
                        Launch::Failed(call) => self.tool_call(id, &call),
                    }
                    return Ok(());
                }
                // A question is a Request, not work. Keep its id so later partial
                // updates that omit `name` stay hidden too.
                if fields["name"] == QUESTION_TOOL {
                    self.question_tools.insert(id.into());
                }
                if !self.question_tools.contains(id) {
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
                            "completed" => TaskStatus::Completed,
                            "in_progress" => TaskStatus::InProgress,
                            _ => TaskStatus::Pending,
                        },
                    })
                    .collect();
                let tasks = TurnTasks {
                    explanation: None,
                    steps,
                };
                if tasks.is_valid() && self.last_tasks.as_ref() != Some(&tasks) {
                    self.last_tasks = Some(tasks.clone());
                    let _ = self.events.send(ProviderEvent::TasksUpdated { tasks });
                }
            }
            // The cost OpenCode adds is not shown.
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
            // The slash menu's list, as it changes (GEN-302 slice 6).
            SessionUpdate::AvailableCommands(_) => {
                crate::command_catalog::report(params, self.session, self.events);
            }
            SessionUpdate::Other(_) => self.compaction_marker(&params["update"]),
        }
        Ok(())
    }

    /// OpenCode marks each compaction on `session_info_update` for a client
    /// without ACP's own compaction updates (read from 2.4.2 to 2.6.7).
    fn compaction_marker(&mut self, update: &Value) {
        let marker = &update["_meta"]["opencode/compaction"];
        let Some(compaction) = &mut self.compaction else {
            self.inline_compaction(marker);
            return;
        };
        match marker["status"].as_str() {
            Some("completed") => *compaction = Compaction::Completed,
            Some("failed") => {
                let reason = marker["error"]["message"].as_str().map_or("", str::trim);
                *compaction = Compaction::Failed(match reason {
                    "" => COMPACTION_FAILED.into(),
                    reason => reason.into(),
                });
            }
            _ => {}
        }
    }

    /// A compaction inside an ordinary Turn: OpenCode's own, or the user's
    /// `/compact` with instructions. The Turn goes on around it.
    fn inline_compaction(&mut self, marker: &Value) {
        let Some(id) = marker["messageId"].as_str().filter(|id| !id.is_empty()) else {
            return;
        };
        let state = match marker["status"].as_str() {
            Some("started") => CompactionState::Running,
            Some("completed") => CompactionState::Completed,
            // OpenCode's two words for a compaction it was told to end.
            Some("failed")
                if matches!(
                    marker["error"]["type"].as_str(),
                    Some("aborted" | "compaction.interrupted")
                ) =>
            {
                CompactionState::Stopped
            }
            Some("failed") => CompactionState::Failed,
            _ => return,
        };
        // What the agent writes next belongs below the compaction.
        if self.inline_compactions.insert(id.into()) {
            self.streams.finish(self.events);
        }
        let _ = self.events.send(ProviderEvent::InlineCompaction {
            reference: format!("compaction:{id}"),
            state,
        });
    }

    /// A compaction Turn's end, from what OpenCode marked.
    fn compaction_end(
        &self,
        compaction: Compaction,
        reason: &str,
        usage: Option<TurnUsage>,
    ) -> TurnEnd {
        let message = match compaction {
            Compaction::Completed => {
                let _ = self.events.send(ProviderEvent::Compacted {
                    tokens_before: None,
                    tokens_after: None,
                });
                return TurnEnd {
                    usage,
                    ..Outcome::Completed.into()
                };
            }
            Compaction::Failed(message) => message,
            Compaction::Unconfirmed => COMPACTION_FAILED.into(),
        };
        TurnEnd {
            usage,
            ..Outcome::Failed {
                message,
                detail: Some(format!("stopReason: {reason}")),
                limit: None,
            }
            .into()
        }
    }

    /// The conversation's own work shows the prompt running, so OpenCode
    /// takes a steer into it rather than answering `noRunningTurn`; steering
    /// opens then, when the agent advertised it, and never after Stop.
    fn running(&mut self) {
        if self.steers && !self.steering_ready && !self.stopping {
            self.steering_ready = true;
            let _ = self.events.send(ProviderEvent::SteeringReady);
        }
    }

    /// The agent moving a call on shows it received the answer. Only an
    /// explicit, non-empty tool call id on the matching owner can settle a
    /// submitted Request.
    fn moved_on(&mut self, child: Option<&str>, id: &str) {
        if id.is_empty() {
            return;
        }
        self.submitted.retain(|reference, submitted| {
            if submitted.child.as_deref() != child || submitted.tool_call_id.as_deref() != Some(id)
            {
                return true;
            }
            let _ = self.events.send(ProviderEvent::RequestResolved {
                reference: reference.clone(),
            });
            false
        });
    }

    /// One child's status or work (`opencode/session/child_update`).
    fn child_update(&mut self, params: &Value) {
        // Validate root, child, notification type and tool-call update kind
        // before a child update can settle any submitted Request.
        if params["rootSessionId"].as_str() == Some(self.session)
            && params["type"].as_str() == Some("update")
            && matches!(
                params["update"]["sessionUpdate"].as_str(),
                Some("tool_call" | "tool_call_update")
            )
            && let Some(child) = params["childSessionId"]
                .as_str()
                .map(str::trim)
                .filter(|child| !child.is_empty())
            && let Some(id) = params["update"]["toolCallId"].as_str()
        {
            self.moved_on(Some(child), id);
        }
        for event in self
            .children
            .notification(self.session, params, self.workspace)
        {
            let _ = self.events.send(event);
        }
    }

    fn tool_call(&mut self, id: &str, fields: &Value) {
        self.produced = true;
        // A repeated update changes nothing, so it leaves an open reply open.
        if self.tools.repeats(id, fields) {
            return;
        }
        self.streams.finish(self.events);
        let call = self.tools.merge(id, fields);
        let shown = with_diff(call.fields(), self.diffs.get(id));
        let (item_kind, text, mut work) =
            tool_item::item(&shown, self.workspace, self.denied.contains(id));
        // A call OpenCode fails after Stop ("Command interrupted by the
        // user", observed) was interrupted, as T3 Code shows it.
        if self.stopping && work.status == WorkStatus::Failed {
            work.status = WorkStatus::Interrupted;
        }
        let completed = call.ended();
        let _ = self.events.send(ProviderEvent::ItemUpdated {
            completed,
            reference: id.into(),
            item_kind,
            text,
            work: Some(work),
        });
        if completed {
            self.tools.remove(id);
            self.diffs.remove(id);
        }
    }

    async fn permission(
        &mut self,
        connection: &mut Connection,
        id: &Value,
        params: &Value,
    ) -> Result<(), String> {
        let request = permission_request(params).map_err(protocol)?;
        let reference = request::reference(id);
        if !self.seen.insert(reference.clone()) {
            return Err("Duplicate OpenCode request id".into());
        }
        if request.session != self.session {
            return connection.refuse(id).await;
        }
        // A child asks on the conversation, naming itself (observed).
        let mut recorded = vec![];
        let child = self.children.owner(
            self.session,
            &request.tool_call,
            &request.tool_call_id,
            &mut recorded,
        );
        for event in recorded {
            let _ = self.events.send(event);
        }
        let diffs: Vec<Value> = request.tool_call["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|entry| entry["type"] == "diff")
            .cloned()
            .collect();
        if !diffs.is_empty() {
            match &child {
                Some(_) => self.children.keep_diffs(&request.tool_call_id, diffs),
                None => {
                    self.diffs.insert(request.tool_call_id.clone(), diffs);
                }
            }
        }
        if self.permission == bytebite_code_contracts::PermissionLevel::ReadOnly
            || (child.is_some()
                && self.permission == bytebite_code_contracts::PermissionLevel::ApprovalRequired)
        {
            self.denied.insert(request.tool_call_id.clone());
            self.children.deny(&request.tool_call_id);
            return connection.respond(id, request.decline()).await;
        }
        match request::normalize(
            id,
            &request,
            self.permission == bytebite_code_contracts::PermissionLevel::ApprovalRequired,
        )? {
            Normalized::Allow(option) => connection.respond(id, permission_selected(&option)).await,
            Normalized::Ask(pending, event) => {
                // The approval points at its tool call, so that item comes first.
                let event = match child {
                    Some(child) => {
                        let mut work = vec![];
                        self.children.tool_call(
                            &child,
                            &request.tool_call_id,
                            &request.tool_call,
                            self.workspace,
                            &mut work,
                        );
                        for event in work {
                            let _ = self.events.send(event);
                        }
                        self.pending_children
                            .insert(reference.clone(), child.clone());
                        ProviderEvent::Child { child, event }
                    }
                    None => {
                        self.tool_call(&request.tool_call_id, &request.tool_call);
                        *event
                    }
                };
                self.pending.insert(reference, pending);
                let _ = self.events.send(event);
                Ok(())
            }
        }
    }

    /// A form the agent asks the user to fill: OpenCode's questions.
    async fn form(
        &mut self,
        connection: &mut Connection,
        id: &Value,
        params: &Value,
    ) -> Result<(), String> {
        let reference = request::reference(id);
        if !self.seen.insert(reference.clone()) {
            return Err("Duplicate OpenCode request id".into());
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
                // A child's form names it by its call id's prefix (read from
                // the 2.4.5 bundle).
                let child = form
                    .tool_call_id
                    .as_deref()
                    .and_then(|tool| self.children.prefixed(tool));
                let event = match child {
                    Some(child) => {
                        if let Some(tool) = &form.tool_call_id {
                            self.children.ask_question(tool);
                        }
                        self.pending_children
                            .insert(reference.clone(), child.clone());
                        ProviderEvent::Child {
                            child,
                            event: Box::new(event),
                        }
                    }
                    None => {
                        if let Some(tool) = &form.tool_call_id {
                            self.question_tools.insert(tool.clone());
                        }
                        self.streams.finish(self.events);
                        self.produced = true;
                        event
                    }
                };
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
            // OpenCode fails a prompt whose provider failed with -32603 and the
            // provider's message (read from the 2.4.2 source). No failure is
            // read as a usage limit, so Resume is never offered (decision 9).
            Err(error) => {
                let message = match error.message.trim() {
                    "" => format!("OpenCode failed this turn (code {})", error.code),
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
            .ok_or_else(|| protocol("prompt result has no stop reason"))?;
        if reason == "cancelled" {
            if !self.stopping && !self.denied.is_empty() {
                self.streams.finish(self.events);
                self.notice(DENIAL_NOTICE);
                self.settle_answers();
            }
            // What the stopped Turn used so far; the engine keeps it partial.
            return Ok(TurnEnd {
                usage: prompt_usage(&result["usage"]),
                ..Outcome::Interrupted.into()
            });
        }
        self.streams.finish(self.events);
        if let Some(compaction) = self.compaction.clone() {
            return Ok(self.compaction_end(compaction, reason, prompt_usage(&result["usage"])));
        }
        let notice = match reason {
            "end_turn" if self.produced => None,
            "end_turn" => Some("OpenCode completed without a reply.".to_owned()),
            "max_tokens" => Some("OpenCode stopped at the model's output limit.".to_owned()),
            "max_turn_requests" => {
                Some("OpenCode stopped at its limit of model requests for one turn.".to_owned())
            }
            "refusal" => Some("OpenCode's model refused to continue.".to_owned()),
            other => Some(format!("OpenCode stopped: {other}")),
        };
        if let Some(text) = notice {
            self.notice(&text);
        }
        self.settle_answers();
        Ok(TurnEnd {
            cessation_confirmed: true,
            outcome: Outcome::Completed,
            usage: prompt_usage(&result["usage"]),
            retain_runtime: true,
        })
    }

    fn notice(&self, text: &str) {
        let _ = self.events.send(ProviderEvent::ItemUpdated {
            completed: true,
            reference: "opencode-result".into(),
            item_kind: ItemKind::Notice,
            text: text.into(),
            work: None,
        });
    }

    /// A Turn that ends leaves no call running. One OpenCode never ended is
    /// interrupted when the Turn was, as T3 Code shows it, and otherwise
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
            let shown = with_diff(call.fields(), self.diffs.get(&id));
            let denied = self.denied.contains(&id);
            let (item_kind, text, mut work) = tool_item::item(&shown, self.workspace, denied);
            work.status = if denied { WorkStatus::Declined } else { status };
            let _ = self.events.send(ProviderEvent::ItemUpdated {
                completed: true,
                reference: id,
                item_kind,
                text,
                work: Some(work),
            });
        }
    }

    /// An answer the agent never referred to again is settled by its result.
    fn settle_answers(&mut self) {
        for (reference, _) in self.submitted.drain() {
            let _ = self
                .events
                .send(ProviderEvent::RequestResolved { reference });
        }
    }
}

/// The prompt result's usage, which OpenCode counts for this Turn alone
/// (`usage.turn`, summed over its steps), as Turn usage. Its `inputTokens`
/// leave out cached reads and writes, and its `outputTokens` leave out
/// thinking (read from the 2.4.5 bundle: `nonCachedInputTokens` and the
/// visible output). Turn usage counts all of them inside their totals.
fn prompt_usage(usage: &Value) -> Option<TurnUsage> {
    let count = |name: &str| u32::try_from(usage[name].as_u64()?).ok();
    let optional = |name: &str| {
        if usage[name].is_null() {
            Some(None)
        } else {
            count(name).map(Some)
        }
    };
    let cached = optional("cachedReadTokens")?;
    let written = optional("cachedWriteTokens")?;
    let thought = optional("thoughtTokens")?;
    let input = count("inputTokens")?
        .checked_add(cached.unwrap_or(0))?
        .checked_add(written.unwrap_or(0))?;
    let output = count("outputTokens")?.checked_add(thought.unwrap_or(0))?;
    if optional("totalTokens")?.is_some_and(|total| input.checked_add(output) != Some(total)) {
        return None;
    }
    let usage = TurnUsage {
        counts: TokenCounts {
            input_tokens: Some(input),
            output_tokens: Some(output),
            cached_input_tokens: cached,
            cache_creation_input_tokens: written,
            reasoning_output_tokens: thought,
        },
        source: TurnUsageSource::OpenCodePromptResult,
        coverage: TurnUsageCoverage::Complete,
        scope: TurnUsageScope::MainAgent,
    };
    usage.is_valid().then_some(usage)
}

/// An edit as shown: its diff from the permission request or, when no
/// request was made, from `rawInput {path, content}`, the whole new text
/// (observed with a `write`).
/// Every other call is shown as reported, borrowed rather than copied.
pub(crate) fn with_diff<'a>(fields: &'a Value, requested: Option<&Vec<Value>>) -> Cow<'a, Value> {
    if fields["kind"] != "edit"
        || fields["content"]
            .as_array()
            .is_some_and(|content| content.iter().any(|entry| entry["type"] == "diff"))
    {
        return Cow::Borrowed(fields);
    }
    let input = &fields["rawInput"];
    let diffs = match (requested, input["path"].as_str(), input["content"].as_str()) {
        (Some(requested), _, _) => requested.clone(),
        (None, Some(path), Some(content)) if !path.is_empty() => {
            vec![json!({"type": "diff", "path": path, "oldText": null, "newText": content})]
        }
        _ => return Cow::Borrowed(fields),
    };
    let mut shown = fields.clone();
    let mut content = diffs;
    content.extend(fields["content"].as_array().into_iter().flatten().cloned());
    shown["content"] = Value::Array(content);
    Cow::Owned(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_usage_rejects_corrupt_or_overflowing_counts_but_keeps_zero() {
        for report in [
            json!({"inputTokens": 1, "outputTokens": 2, "cachedReadTokens": -1}),
            json!({"inputTokens": 1, "outputTokens": 2, "thoughtTokens": "3"}),
            json!({"inputTokens": u32::MAX, "cachedWriteTokens": 1, "outputTokens": 0}),
            json!({"inputTokens": 1, "outputTokens": 2, "totalTokens": 300}),
        ] {
            assert!(prompt_usage(&report).is_none(), "{report}");
        }
        assert!(prompt_usage(&json!({"inputTokens":0,"outputTokens":0,"totalTokens":0})).is_some());
    }

    #[test]
    fn prompt_usage_counts_cached_and_thinking_tokens_inside_their_totals() {
        // OpenCode leaves cache writes out of its input too.
        let usage = prompt_usage(&json!({
            "inputTokens": 100, "outputTokens": 20, "cachedReadTokens": 400,
            "cachedWriteTokens": 30, "thoughtTokens": 50, "totalTokens": 600
        }))
        .unwrap();
        assert_eq!(
            usage.counts,
            TokenCounts {
                input_tokens: Some(530),
                output_tokens: Some(70),
                cached_input_tokens: Some(400),
                cache_creation_input_tokens: Some(30),
                reasoning_output_tokens: Some(50),
            }
        );
        assert_eq!(usage.source, TurnUsageSource::OpenCodePromptResult);
        assert_eq!(prompt_usage(&json!(null)), None);
        assert_eq!(prompt_usage(&json!({"outputTokens": 3})), None);
    }
}
