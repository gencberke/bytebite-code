use crate::{background_task::TaskFrames, subagent::Subagents};
use bytebite_code_provider::diagnostics::{Agent, Event};
use bytebite_code_provider::{
    AGENT_SERVER, ProviderControl, RuntimeRegistry,
    background_task::BackgroundChannel,
    execution::{PromptReadiness, RuntimeActivity},
};
use bytebite_code_runtime::communication::Communication;
use bytebite_code_runtime::{
    Input, Job, JsonlReadFailure, JsonlWriteFailure, PendingLines, RootExit, RuntimeOutput,
    encode_jsonl_line,
};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{sync::mpsc, time::timeout};
use uuid::Uuid;

const CONTROL_TIMEOUT: Duration = Duration::from_secs(15);

pub enum SettingResponse {
    Ready,
    Interrupted,
    Rejected(String),
    Wake,
}

pub struct Runtime {
    communication: Communication,
    pub job: Job,
    input: Option<Input>,
    /// What a dropped write left unwritten, sent before anything else, so
    /// a write dropped part way, as the idle wait's refusal is whenever the
    /// engine takes an event, never tears a frame (GEN-298, sixth outside
    /// review).
    unsent: PendingLines,
    /// Told when the process exits, for a descendant that keeps its output open.
    pub root_exit: RootExit,
    output: RuntimeOutput,
    transport_failed: bool,
    stdout_closed: bool,
    pub tasks: TaskFrames,
    pub subagents: Subagents,
    /// The runtime's folder, for naming a background child's tool calls between Turns.
    workspace: std::path::PathBuf,
    pub task_origin_active: bool,
    pub playing_wake: bool,
    wake: Option<(String, Value, std::time::Instant)>,
}
impl Runtime {
    pub async fn spawn(
        executable: &Path,
        workspace: &Path,
        args: &[&str],
        registry: Option<Arc<dyn RuntimeRegistry>>,
        home_environment: Option<(&str, &Path)>,
    ) -> Result<Self, String> {
        let mut communication = Communication::new(registry.as_deref(), Agent::Claude);
        let (job, input, output) = Job::spawn_with_policy(
            executable,
            workspace,
            args,
            registry,
            home_environment,
            crate::process_policy::POLICY,
        )
        .await
        .inspect_err(|_| communication.record(Event::LaunchFailed))?;
        communication.record(Event::Opened);
        Ok(Self {
            communication,
            root_exit: job.root_exit(),
            job,
            input: Some(input),
            unsent: PendingLines::default(),
            output: RuntimeOutput::new(output),
            transport_failed: false,
            stdout_closed: false,
            tasks: TaskFrames::default(),
            subagents: Subagents::default(),
            workspace: workspace.to_path_buf(),
            task_origin_active: false,
            playing_wake: false,
            wake: None,
        })
    }
    pub async fn write(&mut self, value: &Value) -> Result<(), String> {
        self.write_guarded(value, None, || Ok(())).await.map(|_| ())
    }

    pub async fn write_guarded(
        &mut self,
        value: &Value,
        guard: Option<&bytebite_code_provider::execution::PromptGuard>,
        before_queue: impl FnOnce() -> Result<(), String>,
    ) -> Result<PromptReadiness, String> {
        let line = encode_jsonl_line(value)
            .inspect_err(|failure| self.communication.write_failure(failure))
            .map_err(|failure| match failure {
                JsonlWriteFailure::Encode(error) => error,
                _ => "Claude request exceeds 8 MiB".into(),
            })?;
        if self.input.is_none() {
            return Err("Claude stdin closed".into());
        }
        if let Some(readiness) = guard.map(|guard| guard())
            && readiness != PromptReadiness::Ready
        {
            return Ok(readiness);
        }
        // Queued before the first await: once this write starts, its line
        // reaches Claude whole even if the caller is dropped.
        before_queue()?;
        self.unsent.push(&line);
        self.communication.frame(value, Event::Queued);
        self.flush().await.map(|()| PromptReadiness::Ready)
    }

    /// Send what earlier writes left unwritten. Cancel-safe.
    pub async fn flush(&mut self) -> Result<(), String> {
        let input = self.input.as_mut().ok_or("Claude stdin closed")?;
        self.unsent.write_to(input).await.map_err(|failure| {
            self.communication.write_failure(&failure);
            self.transport_failed = true;
            match failure {
                JsonlWriteFailure::Io(e) => format!("Claude pipe write: {e}"),
                _ => "Claude pipe write timed out".into(),
            }
        })
    }
    pub async fn read(&mut self) -> Result<Value, String> {
        loop {
            tokio::select! {
                biased;
                control = BackgroundChannel::recv(&mut self.tasks.channel) => {
                    let request = self.tasks.request(control);
                    let _ = self.write(&request).await;
                }
                result = self.output.read_routed() => {
                    let (bytes, old) = result.map_err(|failure| self.read_error(failure))?;
                    // Claude can echo the agent endpoint credential it was
                    // given (its `mcp_status` reply does); nothing past here
                    // may see it (GEN-300).
                    let bytes = bytebite_code_provider::redact_agent_credential_bytes(&bytes);
                    let frame: Value = serde_json::from_slice(&bytes).inspect_err(|_| self.communication.record(Event::InvalidFrame))
                        .map_err(|e| format!("Claude protocol: invalid JSON: {e}"))?;
                    self.communication.frame(&frame, Event::Received);
                    observe_subagent_task(&mut self.subagents, &self.tasks, &frame);
                    if self.tasks.observe(&frame, self.task_origin_active && (!old || self.playing_wake)) {
                        continue;
                    }
                    if old && self.task_origin_active && !self.playing_wake
                        && !self.tasks.has_wake_candidate()
                    {
                        self.refuse_idle_request(&frame).await?;
                        continue;
                    }
                    return Ok(frame);
                }
            }
        }
    }
    fn read_error(&mut self, failure: JsonlReadFailure) -> String {
        self.communication.read_failure(&failure);
        match failure {
            JsonlReadFailure::Io(e) => {
                self.transport_failed = true;
                format!("Claude output: {e}")
            }
            JsonlReadFailure::Closed => {
                self.transport_failed = true;
                self.stdout_closed = true;
                "Claude ended without a result".into()
            }
            JsonlReadFailure::Oversized => "Claude protocol frame exceeds 8 MiB".into(),
        }
    }
    pub async fn check_for_wake(&mut self) -> Result<bool, String> {
        while self.wake.is_none() {
            let tasks = &mut self.tasks;
            let subagents = &mut self.subagents;
            let workspace = &self.workspace;
            let wake = &mut self.wake;
            let mut idle_request = None;
            let mut invalid = None;
            self.output
                .before_prompt_until(|bytes| {
                    match serde_json::from_slice::<Value>(
                        &bytebite_code_provider::redact_agent_credential_bytes(bytes),
                    ) {
                        Ok(frame) => {
                            self.communication.frame(&frame, Event::Received);
                            observe_subagent_task(subagents, tasks, &frame);
                            if tasks.observe(&frame, false) {
                                return false;
                            }
                            emit_idle_child_frame(subagents, tasks, workspace, &frame);
                            if let Some(task_id) = tasks.take_wake(&frame) {
                                *wake = Some((task_id, frame, std::time::Instant::now()));
                                return true;
                            }
                            if frame["type"] == "control_request" {
                                idle_request = Some(frame);
                                return true;
                            }
                            false
                        }
                        Err(error) => {
                            self.communication.record(Event::InvalidFrame);
                            invalid = Some(error);
                            true
                        }
                    }
                })
                .await
                .map_err(|failure| self.read_error(failure))?;
            if let Some(error) = invalid {
                return Err(format!("Claude protocol: invalid JSON: {error}"));
            }
            if let Some(frame) = idle_request {
                self.refuse_idle_request(&frame).await?;
            } else {
                break;
            }
        }
        Ok(self.wake.is_some())
    }

    pub fn wake_observed_at(&self) -> Option<std::time::Instant> {
        self.wake.as_ref().map(|(_, _, observed_at)| *observed_at)
    }

    pub fn take_wake_frame(&mut self) -> Option<Value> {
        self.wake.take().map(|(_, frame, _)| frame)
    }

    pub async fn idle_without_task_owner(&mut self) {
        if self.tasks.channel.is_none() {
            self.output.start_unobserved_idle().await;
        }
    }

    /// Cancel-safe: the engine drops this wait whenever it takes an event.
    pub async fn wait_for_activity(&mut self) -> RuntimeActivity {
        loop {
            if let Some((task_id, _, observed_at)) = &self.wake {
                return RuntimeActivity::Continuation {
                    task_id: task_id.clone(),
                    observed_at: *observed_at,
                };
            }
            if let Err(error) = self.flush().await {
                return RuntimeActivity::Exited(error);
            }
            let root_exit = self.root_exit.clone();
            tokio::select! {
                biased;
                frame = self.read() => match frame {
                    Err(_) if self.stdout_closed => return RuntimeActivity::Exited("Claude runtime exited".into()),
                    Err(error) => return RuntimeActivity::Exited(error),
                    Ok(frame) => {
                        if let Some(task_id) = self.tasks.take_wake(&frame) {
                            self.wake = Some((task_id, frame, std::time::Instant::now()));
                        } else {
                            emit_idle_child_frame(
                                &mut self.subagents,
                                &self.tasks,
                                &self.workspace,
                                &frame,
                            );
                            if let Err(error) = self.refuse_idle_request(&frame).await {
                                return RuntimeActivity::Exited(error);
                            }
                        }
                    }
                },
                _ = root_exit.wait_drained() => return RuntimeActivity::Exited("Claude runtime exited".into()),
            }
        }
    }

    /// A frame no Turn reads, met while the adapter waits on Claude: a
    /// background wake it begins is kept for its owner, as during a live
    /// settings acknowledgement; a child's frame is reported; a request is
    /// refused. True when it began a wake.
    pub async fn idle_frame(&mut self, frame: Value) -> Result<bool, String> {
        if let Some(task_id) = self.tasks.take_wake(&frame) {
            self.wake = Some((task_id, frame, std::time::Instant::now()));
            return Ok(true);
        }
        emit_idle_child_frame(&mut self.subagents, &self.tasks, &self.workspace, &frame);
        self.refuse_idle_request(&frame).await?;
        Ok(false)
    }

    pub async fn refuse_idle_request(&mut self, frame: &Value) -> Result<(), String> {
        if frame["type"] == "control_request"
            && let Some(id) = frame["request_id"].as_str()
        {
            self.write(&json!({"type":"control_response","response":{
                "subtype":"error","request_id":id,"error":"No active Turn for this request"
            }}))
            .await?;
        }
        Ok(())
    }
    pub async fn initialize(&mut self) -> Result<Value, String> {
        self.write(&json!({"type":"control_request","request_id":"bytebite-code:init","request":{"subtype":"initialize"}})).await?;
        timeout(CONTROL_TIMEOUT, async {
            for _ in 0..1024 {
                let frame = self.read().await?;
                if frame["type"] == "result" {
                    return Err(format!("Claude initialization failed: {}", frame["errors"]));
                }
                if frame["type"] == "control_response"
                    && frame["response"]["request_id"] == "bytebite-code:init"
                {
                    if frame["response"]["subtype"] != "success" {
                        return Err(format!(
                            "Claude initialization failed: {}",
                            frame["response"]
                        ));
                    }
                    return frame["response"]
                        .get("response")
                        .filter(|v| v.is_object())
                        .cloned()
                        .ok_or("Claude initialization returned an invalid response".into());
                }
                if frame["type"] == "control_request" {
                    return Err(
                        "Claude sent an unsupported blocking request during initialization".into(),
                    );
                }
            }
            Err("Claude sent excessive frames during initialization".into())
        })
        .await
        .map_err(|_| "Claude initialization timed out".to_string())?
    }
    /// What holds for the next message, as Claude itself resolves it. The
    /// whole reply is dropped here: it repeats the user's settings files.
    pub async fn applied_settings(&mut self) -> Result<Value, String> {
        let id = "bytebite-code:settings";
        self.write(
            &json!({"type":"control_request","request_id":id,"request":{"subtype":"get_settings"}}),
        )
        .await?;
        timeout(CONTROL_TIMEOUT, async {
            for _ in 0..1024 {
                let mut frame = self.read().await?;
                if frame["type"] == "result" {
                    return Err("Claude ended while reporting its settings".into());
                }
                if frame["type"] == "control_response" && frame["response"]["request_id"] == id {
                    return Ok(frame["response"]["response"]["applied"].take());
                }
                self.refuse_idle_request(&frame).await?;
            }
            Err("Claude sent excessive frames while reporting its settings".into())
        })
        .await
        .map_err(|_| "Claude did not report its settings in time".to_string())?
    }
    /// Hand Claude the app's agent endpoint with `mcp_set_servers`, before
    /// the first prompt, and wait for its reply (GEN-300). Claude connects to
    /// the server as it applies the request. A refusal leaves the attachment
    /// working without the app's tools, so it does not fail the attachment:
    /// `Ok(false)`, after which the caller withdraws the credential. The
    /// reply is never kept: Claude's server replies can echo the header.
    pub async fn set_agent_server(
        &mut self,
        url: &str,
        authorization: &str,
    ) -> Result<bool, String> {
        let id = "bytebite-code:agent-server";
        self.write(&json!({"type":"control_request","request_id":id,"request":{
            "subtype":"mcp_set_servers",
            "servers":{(AGENT_SERVER):{"type":"http","url":url,"headers":{"Authorization":authorization}}}
        }}))
        .await?;
        timeout(CONTROL_TIMEOUT, async {
            for _ in 0..1024 {
                let frame = self.read().await?;
                if frame["type"] == "result" {
                    return Err("Claude ended while receiving the app's agent tools".into());
                }
                if frame["type"] == "control_response" && frame["response"]["request_id"] == id {
                    return Ok(frame["response"]["subtype"] == "success");
                }
                self.refuse_idle_request(&frame).await?;
            }
            Err("Claude sent excessive frames while receiving the app's agent tools".into())
        })
        .await
        .map_err(|_| "Claude did not answer the app's agent tools in time".to_string())?
    }
    pub async fn acknowledge_setting(
        &mut self,
        setting: &str,
        requested: &str,
        request: Value,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        confirms: impl Fn(&Value) -> bool,
    ) -> Result<SettingResponse, String> {
        let id = Uuid::new_v4().to_string();
        self.write(&json!({"type":"control_request","request_id":id,"request":request}))
            .await?;
        let response = timeout(CONTROL_TIMEOUT, async {
            loop {
                let frame = tokio::select! {
                    biased;
                    control = controls.recv() => {
                        match control {
                            Some(ProviderControl::Interrupt | ProviderControl::Shutdown) | None => {
                                return Ok(SettingResponse::Interrupted);
                            }
                            _ => continue,
                        }
                    }
                    result = self.read() => result?,
                };
                if let Some(task_id) = self.tasks.take_wake(&frame) {
                    self.wake = Some((task_id, frame, std::time::Instant::now()));
                    return Ok(SettingResponse::Wake);
                }
                emit_idle_child_frame(&mut self.subagents, &self.tasks, &self.workspace, &frame);
                self.refuse_idle_request(&frame).await?;
                let response = &frame["response"];
                if frame["type"] == "control_response" && response["request_id"] == id {
                    return Ok(if response["subtype"] == "success" && confirms(&response["response"])
                    {
                        SettingResponse::Ready
                    } else {
                        SettingResponse::Rejected(format!(
                            "Claude {setting} mismatch: requested {requested}, the live change was refused"
                        ))
                    });
                }
            }
        })
        .await;
        response.unwrap_or_else(|_| {
            Ok(SettingResponse::Rejected(format!(
                "Claude {setting} mismatch: requested {requested}, the live change timed out"
            )))
        })
    }
    pub async fn failure_detail(&mut self) -> Option<String> {
        if self.transport_failed || self.job.root_exited() {
            self.communication.record(Event::TransportFailed);
            self.job.failure_detail().await
        } else {
            None
        }
    }
    pub fn close(&mut self) {
        self.input.take();
    }
    /// Whether the last Turn left the process working, which decides how
    /// long its cleanup lets it end by itself (GEN-298).
    pub fn set_busy(&mut self, busy: bool) {
        self.job
            .set_exit_grace(Some(crate::process_policy::exit_grace(busy)));
    }
    /// Close stdin, let the process end by itself within its exit grace while
    /// its output is drained, then end what is left.
    pub async fn cleanup(&mut self) -> Result<(), String> {
        self.close();
        let cleanup = self.job.cleanup_async();
        tokio::pin!(cleanup);
        tokio::select! {
            result = &mut cleanup => result,
            _ = self.output.discard_until_eof() => cleanup.await,
        }
    }
}

/// A child's `task_*` frame of this conversation, reported beside the background task it may
/// also be (GEN-68).
fn observe_subagent_task(subagents: &mut Subagents, tasks: &TaskFrames, frame: &Value) {
    if tasks
        .conversation
        .as_deref()
        .is_some_and(|reference| frame["session_id"].as_str() == Some(reference))
        && let Some(event) = subagents.observe_task(frame)
        && let Some(channel) = &tasks.channel
    {
        channel.emit_subagent(event);
    }
}

/// A background child's activity of this conversation between Turns, which no Turn's reader
/// sees.
fn emit_idle_child_frame(
    subagents: &mut Subagents,
    tasks: &TaskFrames,
    workspace: &std::path::Path,
    frame: &Value,
) {
    if tasks
        .conversation
        .as_deref()
        .is_some_and(|reference| frame["session_id"].as_str() == Some(reference))
        && let Some(channel) = &tasks.channel
    {
        for event in subagents.idle_frame(frame, workspace) {
            channel.emit_subagent(event);
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A shell standing in for Claude that reads nothing for 0.6 s, then
    /// runs `then` on its input.
    async fn slow_reader(then: &str) -> Runtime {
        let script = format!("sleep 0.6; {then}");
        Runtime::spawn(
            Path::new("/bin/sh"),
            &std::env::temp_dir(),
            &["-c", &script],
            None,
            None,
        )
        .await
        .expect("launch")
    }

    /// A write dropped part way, as a refusal in the idle wait is whenever
    /// the engine takes an event, still reaches Claude whole and before the
    /// next frame (GEN-298, sixth outside review).
    #[tokio::test]
    async fn a_write_dropped_part_way_reaches_claude_whole_before_the_next() {
        let received = tempfile::NamedTempFile::new().unwrap();
        let mut runtime = slow_reader(&format!("cat > '{}'", received.path().display())).await;
        let pad = "x".repeat(4 << 20);
        let dropped = tokio::time::timeout(
            Duration::from_millis(100),
            runtime.write(&json!({"type": "first", "pad": pad})),
        )
        .await;
        assert!(dropped.is_err(), "Claude took the frame before it read");
        runtime
            .write(&json!({"type": "second"}))
            .await
            .expect("the next frame is written");
        runtime.cleanup().await.expect("cleanup");
        let text = std::fs::read_to_string(received.path()).unwrap();
        let kinds: Vec<String> = text
            .lines()
            .map(|line| {
                let frame: Value = serde_json::from_str(line).expect("a whole frame");
                frame["type"].as_str().unwrap_or_default().to_owned()
            })
            .collect();
        assert_eq!(kinds, ["first", "second"]);
    }

    /// The idle wait sends what a dropped write left before it waits, so
    /// Claude is never left waiting on half a line until the next Turn.
    #[tokio::test]
    async fn the_idle_wait_sends_what_a_dropped_write_left() {
        let mut runtime = slow_reader("head -n 1 > /dev/null").await;
        let pad = "x".repeat(4 << 20);
        let dropped = tokio::time::timeout(
            Duration::from_millis(100),
            runtime.write(&json!({"type": "first", "pad": pad})),
        )
        .await;
        assert!(dropped.is_err(), "Claude took the frame before it read");
        let ended = tokio::time::timeout(Duration::from_secs(5), runtime.wait_for_activity()).await;
        runtime.cleanup().await.expect("cleanup");
        assert!(
            matches!(ended, Ok(RuntimeActivity::Exited(_))),
            "Claude never received the whole line"
        );
    }
}
