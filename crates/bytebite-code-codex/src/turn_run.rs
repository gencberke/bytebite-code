//! Attach a Codex conversation and drive one Turn on it.

use crate::{
    ModePolicy, RunState, attached_input,
    shared_host::WritePermit,
    steering, str_field,
    turn_connection::{TurnConnection, root_exited, task_item_frame},
    turn_progress,
};
use bytebite_code_contracts::{InteractionMode, ModelMode, ModelSelection, TokenCounts, WorkModes};
use bytebite_code_provider::{
    ProviderControl, RuntimeLaunch, TurnEnd, TurnRequest,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_runtime::RootExit;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::PathBuf,
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{self, Instant},
};

const USAGE_PREDECESSOR_REQUEST: &str = "bytebite-code:latest-turn";
/// The agent endpoint's entry in a thread's configuration.
const AGENT_SERVER_KEY: &str = "mcp_servers.bytebite-code";
/// How long Codex lets one call of the app's tools run. The engine ends a
/// waiting call before it (`CodexProvider::agent_call_seconds`).
pub(crate) const AGENT_TOOL_TIMEOUT_SECONDS: u32 = 300;
pub(crate) const SETTINGS_READ_PREFIX: &str = "bytebite-code:thread-settings:";

/// What Codex confirmed while the Turn started.
struct Startup {
    thread_id: String,
    turn_id: String,
    turn_live: bool,
    confirmed_sandbox: Option<Value>,
    requested_settings: Value,
    predecessor: Option<String>,
}

struct ConfirmedSettings {
    request: Value,
    sandbox: Value,
}

pub(crate) struct Conversation {
    id: String,
    resumed: bool,
    predecessor: Option<String>,
    settings: Value,
    confirmed_turn_settings: Option<ConfirmedSettings>,
    settings_reads: u64,
    workspace: PathBuf,
    sent: bool,
    usage_baseline: Option<TokenCounts>,
}

/// What woke the control loop when no early message was waiting.
enum Wake {
    Message(Value),
    Again,
    Shutdown,
    StopTimedOut(String),
}

/// Runs the Turn until it reaches a terminal outcome, the engine shuts it
/// down (`Ok(None)`), or it fails.
pub(crate) async fn drive(
    runtime: &mut TurnConnection,
    thread: &mut Conversation,
    request: &TurnRequest,
    startup_control: &mut StartupControl,
    controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<Option<TurnEnd>, String> {
    let modes = request
        .work_modes
        .clone()
        .unwrap_or_else(crate::default_modes);
    let policy = ModePolicy::for_id(&modes.runtime_mode)?;
    let prepare = start_turn(runtime, thread, request, &modes, policy);
    let startup = match startup_control.wait(prepare, controls, events).await {
        Ok(Some(Some(startup))) => startup,
        Ok(Some(None)) => return Ok(Some(Outcome::Interrupted.into())),
        Ok(None) => return Ok(None),
        Err(message)
            if startup_control.stop_deadline.is_some()
                && runtime.tasks.has_tasks()
                && runtime.tasks.retire() =>
        {
            return Ok(Some(
                Outcome::Failed {
                    message,
                    detail: None,
                    limit: None,
                }
                .into(),
            ));
        }
        Err(message) => return Err(message),
    };
    let stopping = startup_control.stop_deadline.is_some();
    runtime.tasks.active_turn = Some(startup.turn_id.clone());
    let state = RunState {
        workspace: thread.workspace.clone(),
        usage: turn_progress::Usage::new(!thread.resumed && !thread.sent, startup.predecessor)
            .with_baseline(thread.usage_baseline),
        confirmed_sandbox: startup.confirmed_sandbox,
        thread_id: startup.thread_id,
        turn_id: startup.turn_id,
        turn_live: startup.turn_live,
        selected_policy: policy,
        interaction_mode: modes.interaction_mode,
        requested_settings: startup.requested_settings,
        approvals: HashMap::new(),
        questions: HashMap::new(),
        async_questions: Default::default(),
        seen_question_ids: HashSet::new(),
        seen_approval_ids: HashSet::new(),
        items: HashMap::new(),
        control_error: None,
        stop_deadline: None,
        limit_message: None,
        subagents: Default::default(),
        child_approvals: HashSet::new(),
        child_faults: 0,
        compaction: request.compaction,
    };
    let root_exit = runtime.root_exit();
    let mut run = TurnLoop {
        runtime,
        controls,
        events,
        state,
        root_exit,
        stopping,
        stop_queued: stopping,
        pending_steer: None,
        late_note: None,
        steering_ready: false,
        granted_for_turn: false,
    };
    let end = run.run().await;
    // Also cover transport failure and Stop timeout, which have no terminal frame.
    run.state.async_questions.flush_unfinished(events);
    thread.sent = true;
    if matches!(&end, Ok(Some(end)) if end.retain_runtime) {
        thread.confirmed_turn_settings =
            run.state
                .confirmed_sandbox
                .map(|sandbox| ConfirmedSettings {
                    request: run.state.requested_settings,
                    sandbox,
                });
    }
    thread.predecessor = Some(run.state.turn_id);
    thread.usage_baseline = run.state.usage.last_total();
    end
}

// The command sandbox cannot contain external servers or hooks. Override
// them on this thread only, then inject the engine-scoped endpoint below.
fn restrict_tools(config: &mut Value, result: &Value) -> Result<(), String> {
    for feature in [
        "hooks",
        "plugins",
        "apps",
        "browser_use",
        "browser_use_external",
        "in_app_browser",
        "computer_use",
        "image_generation",
        "skill_mcp_dependency_install",
    ] {
        config[format!("features.{feature}")] = json!(false);
    }
    let unknown = "Cannot safely isolate Codex tools in Read only";
    let layers = result["layers"].as_array().ok_or(unknown)?;
    for source in
        std::iter::once(&result["config"]).chain(layers.iter().map(|layer| &layer["config"]))
    {
        let Some(servers) = source.as_object().ok_or(unknown)?.get("mcp_servers") else {
            continue;
        };
        for name in servers.as_object().ok_or(unknown)?.keys() {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            {
                return Err(unknown.into());
            }
            config[format!("mcp_servers.{name}.enabled")] = json!(false);
        }
    }
    Ok(())
}

/// Initialize the connection and open or resume the Session's conversation.
pub(crate) async fn attach(
    runtime: &mut TurnConnection,
    request: &RuntimeLaunch,
    policy: ModePolicy,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<Conversation, String> {
    if !runtime.shared() {
        runtime
            .initialize()
            .await
            .inspect_err(|_| crate::CODEX_EXECUTABLE.forget_versions())?;
        let account = runtime
            .rpc(
                "bytebite-code:account",
                "account/read",
                json!({"refreshToken": false}),
            )
            .await?;
        if account.get("account").is_none_or(Value::is_null) {
            return Err("Codex is not signed in. Sign in with the Codex CLI, then retry.".into());
        }
    }
    let mut config = json!({
        "model_reasoning_effort": request.model_selection.effort,
        "sandbox_workspace_write": {"writable_roots": [], "network_access": false},
        "features.default_mode_request_user_input": true,
        "tools.update_plan.enabled": true,
    });
    if !runtime.shared() || policy.read_only() {
        let result = runtime
            .rpc(
                "bytebite-code:config",
                "config/read",
                json!({"includeLayers": policy.read_only(), "cwd": request.workspace}),
            )
            .await?;
        if !runtime.shared() {
            policy.verify_config(&result)?;
        }
        if policy.read_only() {
            restrict_tools(&mut config, &result)?;
        }
    }
    let mut params = json!({
        "cwd": request.workspace,
        "model": request.model_selection.model,
        "serviceTier": service_tier(&request.model_selection),
        "sandbox": policy.sandbox,
        "approvalPolicy": policy.approval,
        "approvalsReviewer": policy.reviewer,
        "config": config,
    });
    if runtime.shared() {
        params["config"]["thread_unload_delay_secs"] = json!(0);
    }
    if let Some(grant) = &request.agent_endpoint {
        // The thread keeps this server, and so this credential, while it is
        // loaded. The endpoint enforces the caller's ceiling, so its tools run
        // without asking in every mode (GEN-300).
        params["config"][AGENT_SERVER_KEY] = json!({
            "url": grant.url,
            "http_headers": {"Authorization": grant.authorization},
            "default_tools_approval_mode": "approve",
            // A waiting call (`task_wait`, a waiting `delegate`) is held up
            // to `agent_call_seconds`; Codex's own default is not relied on.
            "tool_timeout_sec": AGENT_TOOL_TIMEOUT_SECONDS,
        });
    }
    let method = if let Some(fork) = &request.fork {
        params["threadId"] = json!(fork.source);
        params["excludeTurns"] = json!(true);
        if let Some(boundary) = &fork.boundary {
            params["lastTurnId"] = json!(boundary);
        }
        "thread/fork"
    } else if let Some(reference) = &request.conversation_reference {
        params["threadId"] = json!(reference);
        // The Turn needs no earlier history; a long conversation's turns can exceed a frame.
        params["excludeTurns"] = json!(true);
        "thread/resume"
    } else {
        params["ephemeral"] = json!(false);
        "thread/start"
    };
    let mut reply = runtime
        .rpc_or_refusal("bytebite-code:thread", method, params.clone())
        .await?;
    if reply.is_err()
        && let Some(grant) = &request.agent_endpoint
    {
        // The app's tools are optional: when Codex refuses the request that
        // carries their server, open the conversation once more without it,
        // and the credential it carried is never accepted (GEN-300).
        grant.origin.withdraw();
        if let Some(config) = params["config"].as_object_mut() {
            config.remove(AGENT_SERVER_KEY);
        }
        reply = runtime
            .rpc_or_refusal("bytebite-code:thread", method, params)
            .await?;
    }
    let thread = reply.map_err(|error| {
        if method == "thread/resume" && error.contains("no rollout found for thread id") {
            "Provider conversation is no longer available. No replacement conversation was started."
                .to_string()
        } else {
            error
        }
    })?;
    policy.verify_thread(&thread, request)?;
    let thread_id = str_field(&thread["thread"], "id")?.to_string();
    if let Some(reference) = &request.conversation_reference {
        if reference != &thread_id {
            return Err("Codex resumed a different conversation".into());
        }
        if let Some(expected) = request.reviewed_transcript.as_deref()
            && (!thread["thread"]["path"].as_str().is_some_and(|path| {
                bytebite_code_contracts::path_spelling::same_path(
                    std::path::Path::new(path),
                    expected,
                )
            }) || thread["thread"]["ephemeral"] != false
                || thread["thread"]["status"]["type"] != "idle")
        {
            return Err("Codex could not confirm the reviewed, idle conversation.".into());
        }
        if thread["thread"]["status"]["type"] == "active" {
            return Err("This Codex conversation is already active. Close the other client before continuing.".into());
        }
    } else if thread["thread"]["ephemeral"] != false {
        return Err("Codex did not confirm a durable conversation".into());
    }
    if let Some(fork) = &request.fork {
        if thread["thread"]["forkedFromId"] != fork.source {
            return Err("Codex did not confirm the fork source".into());
        }
        (fork.bind)(&thread_id)?;
    } else {
        events
            .send(ProviderEvent::ConversationConfirmed {
                reference: thread_id.clone(),
            })
            .map_err(|_| "Engine is unavailable".to_string())?;
    }
    runtime.tasks.thread = Some(thread_id.clone());
    let resumed = method != "thread/start";
    let predecessor = if resumed {
        latest_turn(runtime, &thread_id).await
    } else {
        None
    };
    Ok(Conversation {
        id: thread_id,
        resumed,
        predecessor,
        settings: thread,
        confirmed_turn_settings: None,
        settings_reads: 0,
        workspace: request.workspace.clone(),
        sent: false,
        usage_baseline: None,
    })
}

async fn start_turn(
    runtime: &mut TurnConnection,
    thread: &mut Conversation,
    request: &TurnRequest,
    modes: &WorkModes,
    policy: ModePolicy,
) -> Result<Option<Startup>, String> {
    let thread_id = &thread.id;
    // A matching resume response proves the mode already effective on this
    // exact thread; stale pre-turn notifications do not acknowledge this Turn.
    let interaction = match modes.interaction_mode {
        InteractionMode::Default => "default",
        InteractionMode::Plan => "plan",
    };
    let predecessor = thread.predecessor.clone();
    // Preserve earlier usage only as a baseline. Other pre-prompt frames
    // belong to the runtime and cannot satisfy this Turn's protocol.
    runtime.retain_early(|message| {
        message["method"] == "thread/tokenUsage/updated"
            && message["params"]["threadId"].as_str() == Some(thread_id)
            && predecessor
                .as_deref()
                .is_some_and(|turn| message["params"]["turnId"].as_str() == Some(turn))
    });
    let sandbox = &thread.settings["sandbox"];
    let sandbox = if policy.verify_sandbox(sandbox) {
        sandbox.clone()
    } else {
        policy.turn_sandbox()
    };
    let requested_settings = json!({
        "threadId": thread_id,
        "cwd": thread.workspace,
        "model": request.model_selection.model,
        "effort": request.model_selection.effort,
        "serviceTier": service_tier(&request.model_selection),
        "approvalPolicy": policy.approval,
        "approvalsReviewer": policy.reviewer,
        "sandboxPolicy": sandbox,
        "collaborationMode": {
            "mode": interaction,
            "settings": {
                "model": request.model_selection.model,
                "reasoning_effort": request.model_selection.effort,
            },
        },
    });
    let mut confirmed_sandbox = (thread.resumed
        && !thread.sent
        && confirms_settings(
            policy,
            &requested_settings,
            &thread.settings,
            "reasoningEffort",
            "sandbox",
        ))
    .then(|| thread.settings["sandbox"].clone());
    if let Some(previous) = thread
        .confirmed_turn_settings
        .take()
        .filter(|previous| previous.request == requested_settings)
    {
        // Idle output is drained, so the previous confirmation alone cannot
        // prove that these settings are still effective. Rejoin the loaded
        // thread for its current snapshot, without overrides or history.
        thread.settings_reads += 1;
        runtime.drain_before_prompt().await?;
        let preceding_frames = runtime.early_len();
        let snapshot = runtime
            .rpc_with_response_timeout(
                &format!("{SETTINGS_READ_PREFIX}{}", thread.settings_reads),
                "thread/resume",
                json!({"threadId": thread_id, "excludeTurns": true}),
                Duration::from_secs(1),
            )
            .await;
        runtime.truncate_early(preceding_frames);
        confirmed_sandbox = snapshot
            .ok()
            .filter(|snapshot| {
                snapshot["thread"]["id"] == thread_id.as_str()
                    && snapshot["sandbox"] == previous.sandbox
                    && confirms_settings(
                        policy,
                        &requested_settings,
                        snapshot,
                        "reasoningEffort",
                        "sandbox",
                    )
            })
            .map(|mut snapshot| snapshot["sandbox"].take());
    }
    runtime.drain_before_prompt().await?;
    if runtime.shared() && confirmed_sandbox.is_none() {
        confirmed_sandbox = Some(
            runtime
                .confirm_settings_before_prompt(policy, &requested_settings)
                .await?,
        );
    }
    let started = if request.compaction {
        // `/compact` is Codex's own operation, not model input (GEN-73).
        runtime.start_compaction(thread_id).await?
    } else {
        let mut params = requested_settings.clone();
        let mut input = crate::command_catalog::skill_items(&request.skills);
        input.extend(attached_input::codex_content(
            &request.text,
            &request.attachments,
        ));
        params["input"] = Value::Array(input);
        runtime.start_prompt(params).await?
    };
    let Some(turn) = started else {
        return Ok(None);
    };
    if runtime.shared() && turn["turn"]["status"] != "inProgress" {
        return Err("Codex did not confirm a live turn".into());
    }
    Ok(Some(Startup {
        thread_id: thread_id.clone(),
        turn_id: str_field(&turn["turn"], "id")?.to_string(),
        turn_live: turn["turn"]["status"] == "inProgress",
        confirmed_sandbox,
        requested_settings,
        predecessor,
    }))
}

/// Codex's id of the tier it names Fast.
pub(crate) const FAST_TIER: &str = "priority";
/// Its name for standard speed. Leaving the tier out means the model's own
/// default or the user's Codex setting, either of which can be Fast.
const STANDARD_TIER: &str = "default";

fn service_tier(selection: &ModelSelection) -> &'static str {
    if selection.modes.contains(&ModelMode::Fast) {
        FAST_TIER
    } else {
        STANDARD_TIER
    }
}

/// Fast needs its tier reported. Standard only refuses another tier, as a
/// Codex that reports none has none in effect.
fn confirms_tier(requested: &Value, effective: &Value) -> bool {
    requested == effective || requested != FAST_TIER && effective.is_null()
}

pub(crate) fn confirms_settings(
    policy: ModePolicy,
    requested: &Value,
    effective: &Value,
    effort_field: &str,
    sandbox_field: &str,
) -> bool {
    let mode = &effective["collaborationMode"];
    let expected_mode = &requested["collaborationMode"];
    ["model", "cwd", "approvalPolicy", "approvalsReviewer"]
        .into_iter()
        .all(|field| effective.get(field) == Some(&requested[field]))
        && effective.get(effort_field) == Some(&requested["effort"])
        && mode["mode"] == expected_mode["mode"]
        && mode["settings"]["model"] == expected_mode["settings"]["model"]
        && mode["settings"].get("reasoning_effort")
            == Some(&expected_mode["settings"]["reasoning_effort"])
        && confirms_tier(&requested["serviceTier"], &effective["serviceTier"])
        && policy.verify_sandbox(&effective[sandbox_field])
}

/// The resumed conversation's latest Turn, whose usage totals are this Turn's
/// baseline. Read as one bounded page; this optional usage lookup must not
/// hold up a follow-up if the provider does not answer.
async fn latest_turn(runtime: &mut TurnConnection, thread_id: &str) -> Option<String> {
    let page = runtime
        .rpc_with_response_timeout(
            USAGE_PREDECESSOR_REQUEST,
            "thread/turns/list",
            json!({"threadId": thread_id, "limit": 1, "sortDirection": "desc", "itemsView": "notLoaded"}),
            Duration::from_millis(200),
        )
        .await
        .ok()?;
    page["data"].as_array()?.first()?["id"]
        .as_str()
        .map(str::to_owned)
}

/// The Stop deadline spans attachment and Turn startup.
#[derive(Default)]
pub(crate) struct StartupControl {
    stop_deadline: Option<Instant>,
}

impl StartupControl {
    pub(crate) async fn wait<T>(
        &mut self,
        prepare: impl Future<Output = Result<T, String>>,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<T>, String> {
        tokio::pin!(prepare);
        loop {
            tokio::select! {
                biased;
                _ = time::sleep_until(idle_until(self.stop_deadline)), if self.stop_deadline.is_some() => {
                    return Err("Codex startup did not settle within the Stop deadline".into());
                }
                control = controls.recv() => match control {
                    Some(ProviderControl::Shutdown) | None => return Ok(None),
                    Some(ProviderControl::Interrupt) => {
                        self.stop_deadline.get_or_insert(Instant::now() + Duration::from_secs(5));
                    }
                    Some(ProviderControl::Steer { command_id, .. }) => {
                        steering::reject(events, command_id, "Codex has no steerable turn yet")
                    }
                    Some(ProviderControl::Answer { .. }) => {
                        return Err("Codex approval response before a live Turn".into());
                    }
                    Some(ProviderControl::AnswerQuestion { .. }) => {
                        return Err("Codex question response before a live Turn".into());
                    }
                },
                result = &mut prepare => return result.map(Some),
            }
        }
    }
}

/// A disabled `select!` timer still needs an instant; it is never polled.
fn idle_until(deadline: Option<Instant>) -> Instant {
    deadline.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600))
}

/// The live Turn: the runtime, the engine's controls and the Turn's state.
struct TurnLoop<'a> {
    runtime: &'a mut TurnConnection,
    controls: &'a mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &'a mpsc::UnboundedSender<ProviderEvent>,
    state: RunState,
    /// Until the exit of a dedicated process is seen.
    root_exit: Option<RootExit>,
    stopping: bool,
    stop_queued: bool,
    pending_steer: Option<steering::PendingSteer>,
    late_note: Option<steering::PendingSteer>,
    steering_ready: bool,
    granted_for_turn: bool,
}

impl TurnLoop<'_> {
    async fn run(&mut self) -> Result<Option<TurnEnd>, String> {
        loop {
            self.announce_steering();
            if self.stop_queued {
                self.interrupt().await;
            }
            let message = match self.runtime.pop_early() {
                Some(message) => message,
                None => match self.next_message().await? {
                    Wake::Message(message) => message,
                    Wake::Again => continue,
                    Wake::Shutdown => return Ok(None),
                    Wake::StopTimedOut(message) => {
                        return Ok(Some(TurnEnd {
                            retain_runtime: true,
                            ..TurnEnd::closing(Outcome::Failed {
                                message,
                                detail: None,
                                limit: None,
                            })
                        }));
                    }
                },
            };
            // Late replies to the bounded reads cannot confirm anything.
            if message.get("method").is_none()
                && message["id"].as_str().is_some_and(|id| {
                    id == USAGE_PREDECESSOR_REQUEST || id.starts_with(SETTINGS_READ_PREFIX)
                })
            {
                continue;
            }
            if self.runtime.shared()
                && message.get("method").is_some()
                && message.get("id").is_some()
                && message["params"]["turnId"] != self.state.turn_id
                && !message["params"]["threadId"]
                    .as_str()
                    .is_some_and(|thread| self.state.subagents.owns(thread))
            {
                // The shared reader refused this request when the native
                // start response identified the Turn.
                continue;
            }
            if self.state.async_questions.handle_response(
                &message,
                &self.state.turn_id,
                self.events,
            ) {
                continue;
            }
            if steering::handle_response(
                &message,
                &self.state.turn_id,
                &mut self.pending_steer,
                self.events,
            ) {
                continue;
            }
            steering::observe_input(
                &message,
                &self.state.thread_id,
                &self.state.turn_id,
                if self.pending_steer.is_some() {
                    &mut self.pending_steer
                } else {
                    &mut self.late_note
                },
                self.events,
            );
            if task_item_frame(&message) {
                self.runtime.tasks.observe(&message);
            }
            let origin = self
                .runtime
                .tasks
                .link_origin(&message, &self.state.turn_id);
            let outcome = self
                .state
                .handle(self.runtime, self.events, message, self.stopping)
                .await?;
            self.runtime.tasks.publish_origin(origin);
            if let Some(outcome) = outcome {
                self.state.refuse_child_approvals(self.runtime).await;
                if matches!(outcome, Outcome::Completed) {
                    let _ = self.events.send(ProviderEvent::NativeBoundary {
                        reference: self.state.turn_id.clone(),
                    });
                }
                let usage = matches!(outcome, Outcome::Completed)
                    .then(|| self.state.usage.final_usage())
                    .flatten();
                return Ok(Some(TurnEnd {
                    cessation_confirmed: true,
                    outcome,
                    usage,
                    retain_runtime: !self.granted_for_turn || self.runtime.tasks.retire(),
                }));
            }
        }
    }

    /// Steering opens once a live default-mode Turn has confirmed its settings
    /// and no early message is still waiting.
    fn announce_steering(&mut self) {
        if !self.steering_ready
            && !self.stopping
            && self.state.turn_live
            && self.state.interaction_mode == InteractionMode::Default
            && self.state.confirmed_sandbox.is_some()
            && self.runtime.early_len() == 0
        {
            self.steering_ready = true;
            let _ = self.events.send(ProviderEvent::SteeringReady);
        }
    }

    /// Sends the queued Stop once and bounds how long the Turn may take to settle.
    async fn interrupt(&mut self) {
        self.stop_queued = false;
        self.state.stop_deadline = Some(Instant::now() + Duration::from_secs(5));
        // A child's open approval is refused before Stop forgets it (Gemini round 2, 2.3).
        self.state.refuse_child_approvals(self.runtime).await;
        self.state.approvals.clear();
        self.state.questions.clear();
        let interrupt = json!({
            "id": "bytebite-code:interrupt",
            "method": "turn/interrupt",
            "params": {"threadId": self.state.thread_id, "turnId": self.state.turn_id},
        });
        if let Err(error) = self.runtime.write(&interrupt).await {
            self.state.control_error = Some(error);
        }
        for (thread, turn) in self.state.subagents.running_turns() {
            crate::subagent_interrupt::send(self.runtime, &thread, &turn).await;
        }
    }

    async fn next_message(&mut self) -> Result<Wake, String> {
        let stop_deadline = self.state.stop_deadline;
        let answer_deadline = self.state.async_questions.deadline();
        let steer_deadline = self
            .pending_steer
            .as_ref()
            .map(steering::PendingSteer::deadline);
        tokio::select! {
            biased;
            _ = time::sleep_until(idle_until(stop_deadline)), if stop_deadline.is_some() => {
                let context = self
                    .state
                    .control_error
                    .as_ref()
                    .map(|e| format!(": {e}"))
                    .unwrap_or_default();
                let message = format!("Codex did not settle within the control deadline{context}");
                if self.stopping && self.runtime.tasks.has_tasks() && self.runtime.tasks.retire() {
                    Ok(Wake::StopTimedOut(message))
                } else {
                    Err(message)
                }
            }
            _ = time::sleep_until(idle_until(answer_deadline)), if answer_deadline.is_some() => {
                self.state.async_questions.expire(self.events);
                Ok(Wake::Again)
            }
            _ = time::sleep_until(idle_until(steer_deadline)), if steer_deadline.is_some() => {
                self.late_note = self.pending_steer
                    .take()
                    .expect("pending steer timer")
                    .expire(self.events);
                Ok(Wake::Again)
            }
            control = self.controls.recv() => self.on_control(control).await,
            message = self.runtime.read_turn() => match message {
                Ok(message) => Ok(Wake::Message(message)),
                Err(error) => Err(match &self.state.control_error {
                    Some(context) => format!("{error}; {context}"),
                    None => error,
                }),
            },
            _ = root_exited(&self.root_exit), if self.root_exit.is_some() => {
                // Told once. Frames already written still drain before the deadline.
                self.root_exit = None;
                self.state
                    .stop_deadline
                    .get_or_insert(Instant::now() + Duration::from_secs(1));
                Ok(Wake::Again)
            }
        }
    }

    async fn on_control(&mut self, control: Option<ProviderControl>) -> Result<Wake, String> {
        match control {
            Some(ProviderControl::Shutdown) | None => return Ok(Wake::Shutdown),
            Some(ProviderControl::Interrupt) => {
                if !self.stopping {
                    self.stopping = true;
                    self.stop_queued = true;
                }
            }
            Some(ProviderControl::Steer {
                command_id,
                text,
                skills,
                attachments,
                permit,
                origin,
            }) => {
                self.late_note = None;
                if !self.steering_ready || self.stopping || self.pending_steer.is_some() {
                    steering::reject(self.events, command_id, "Codex cannot steer this turn now");
                } else if origin == bytebite_code_provider::SteerOrigin::App {
                    self.pending_steer = steering::send_note(
                        self.runtime,
                        self.events,
                        &self.state.thread_id,
                        command_id,
                        &text,
                        permit,
                    )
                    .await?;
                } else {
                    self.pending_steer = steering::send(
                        self.runtime,
                        self.events,
                        &self.state.thread_id,
                        &self.state.turn_id,
                        command_id,
                        steering::steer_input(&text, &skills, &attachments),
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
                if !self.stopping
                    && permit.is_live()
                    && let Some(approval) = self.state.approvals.get(&reference)
                {
                    let response = approval
                        .choices
                        .iter()
                        .find(|(id, _)| id == &option_id)
                        .ok_or("Invalid Codex approval choice")?
                        .1
                        .clone();
                    let id = approval.id.clone();
                    // Claim where the write begins: a Stop recorded first leaves
                    // the approval untouched and nothing is written.
                    if self
                        .runtime
                        .write_guarded(
                            &json!({"id": id, "result": response}),
                            Some(WritePermit::Answer(permit)),
                        )
                        .await?
                    {
                        // Codex can retain this native grant on the attachment.
                        // The option promises that it ends with this Turn.
                        self.granted_for_turn |= response["decision"] == "acceptForSession";
                        let _ = self.events.send(ProviderEvent::ResponseSubmitted {
                            reference: reference.clone(),
                        });
                        // Keep correlation until serverRequest/resolved, never re-send.
                        self.state.approvals.insert(
                            reference,
                            crate::approval::Approval {
                                id,
                                choices: vec![],
                            },
                        );
                    }
                }
            }
            Some(ProviderControl::AnswerQuestion {
                reference,
                answers,
                permit,
            }) => {
                if !self.stopping
                    && permit.is_live()
                    && !self.state.questions.contains_key(&reference)
                {
                    self.state
                        .async_questions
                        .answer(
                            self.runtime,
                            self.events,
                            (&self.state.thread_id, &self.state.turn_id),
                            reference,
                            &answers,
                            permit,
                        )
                        .await?;
                } else if !self.stopping
                    && permit.is_live()
                    && let Some(question) = self.state.questions.get_mut(&reference)
                    && !question.submitted
                {
                    let response = question.answer(&answers)?;
                    // The permit may be revoked while the control is queued. The
                    // claim marks where writing starts; after it the write cannot
                    // be recalled and a failure is uncertain.
                    if self
                        .runtime
                        .write_guarded(
                            &json!({"id": question.id, "result": response}),
                            Some(WritePermit::Answer(permit)),
                        )
                        .await?
                    {
                        question.submitted = true;
                        let _ = self
                            .events
                            .send(ProviderEvent::ResponseSubmitted { reference });
                    }
                }
            }
        }
        Ok(Wake::Again)
    }
}
