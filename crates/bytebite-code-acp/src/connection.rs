use bytebite_code_provider::diagnostics::{Agent, Event};
use bytebite_code_provider::{
    RootProcess, RuntimeRegistry,
    execution::{PromptGuard, PromptReadiness},
    redact_agent_credential_bytes,
};
use bytebite_code_runtime::communication::Communication;
use bytebite_code_runtime::{
    Input, Job, JsonlReadFailure, JsonlWriteFailure, PendingLines, RuntimeOutput, encode_jsonl_line,
};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::time::{self, Interval, MissedTickBehavior};

const IDLE_EXIT_POLL: Duration = Duration::from_secs(2);
/// JSON-RPC "method not found", the reply to an agent request nothing here serves.
const METHOD_NOT_FOUND: i64 = -32601;

/// The error object of a JSON-RPC reply.
#[derive(Clone, Debug, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Value,
}

/// One frame from the agent.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// The reply to a request this client sent.
    Response {
        id: u64,
        result: Result<Value, RpcError>,
    },
    Notification {
        method: String,
        params: Value,
    },
    /// A request from the agent. Its `id` is a string or a number and goes back
    /// unchanged in the response.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
}

/// Why a request got no usable reply.
#[derive(Debug, PartialEq)]
pub enum CallFailure {
    /// The agent answered with an error. The connection is still usable.
    Refused(String),
    /// The connection or the protocol failed. The runtime is unusable.
    Broken(String),
}
impl CallFailure {
    pub fn into_message(self) -> String {
        match self {
            Self::Refused(message) | Self::Broken(message) => message,
        }
    }
}

/// The app's end of one agent process. `agent` is the product name used in
/// messages, such as "Antigravity".
pub struct Connection {
    agent: String,
    communication: Communication,
    job: Job,
    input: Option<Input>,
    /// What a dropped write left unwritten, sent before anything else.
    unsent: PendingLines,
    output: RuntimeOutput,
    next_request: u64,
    transport_failed: bool,
    stdout_closed: bool,
    /// Checks the process every 2 s while no prompt runs. One timer serves
    /// every idle wait, so a wait dropped and started again, as the engine
    /// does whenever it takes an event, never puts the check off (GEN-302,
    /// fifth and sixth outside reviews).
    idle_monitor: Interval,
}

fn communication(agent: &str, registry: Option<&dyn RuntimeRegistry>) -> Communication {
    Communication::new(
        registry,
        match agent {
            "Antigravity" => Agent::Antigravity,
            "OpenCode" => Agent::OpenCode,
            _ => Agent::OtherAcp,
        },
    )
}

impl Connection {
    pub async fn spawn(
        agent: &str,
        executable: &Path,
        workspace: &Path,
        arguments: &[&str],
        registry: Option<Arc<dyn RuntimeRegistry>>,
        home_environment: Option<(&str, &Path)>,
    ) -> Result<Self, String> {
        let mut communication = communication(agent, registry.as_deref());
        let (job, input, output) =
            Job::spawn(executable, workspace, arguments, registry, home_environment)
                .await
                .inspect_err(|_| communication.record(Event::LaunchFailed))?;
        communication.record(Event::Opened);
        Ok(Self::attached(agent, job, input, output, communication))
    }

    /// Like `spawn`, and also set each of `values` in the agent's environment,
    /// replacing an inherited value of the same name. OpenCode takes its launch
    /// configuration this way (GEN-302).
    pub async fn spawn_with_environment(
        agent: &str,
        executable: &Path,
        workspace: &Path,
        arguments: &[&str],
        registry: Option<Arc<dyn RuntimeRegistry>>,
        values: &[(&str, &str)],
    ) -> Result<Self, String> {
        let mut communication = communication(agent, registry.as_deref());
        let (job, input, output) =
            Job::spawn_with_environment(executable, workspace, arguments, registry, None, values)
                .await
                .inspect_err(|_| communication.record(Event::LaunchFailed))?;
        communication.record(Event::Opened);
        Ok(Self::attached(agent, job, input, output, communication))
    }

    fn attached(
        agent: &str,
        job: Job,
        input: Input,
        output: bytebite_code_runtime::Output,
        communication: Communication,
    ) -> Self {
        Self {
            agent: agent.into(),
            communication,
            job,
            input: Some(input),
            unsent: PendingLines::default(),
            output: RuntimeOutput::new(output),
            next_request: 1,
            transport_failed: false,
            stdout_closed: false,
            idle_monitor: {
                let mut monitor =
                    time::interval_at(time::Instant::now() + IDLE_EXIT_POLL, IDLE_EXIT_POLL);
                monitor.set_missed_tick_behavior(MissedTickBehavior::Delay);
                monitor
            },
        }
    }

    pub fn agent(&self) -> &str {
        &self.agent
    }

    /// Send a request without waiting. Its reply arrives through `read` as a
    /// `Response` with the returned id.
    pub async fn request(&mut self, method: &str, params: Value) -> Result<u64, String> {
        self.request_guarded(method, params, None)
            .await
            .map(|(id, _)| id)
    }

    /// Like `request`, but ask `guard` at the point of writing. A guard that is
    /// not ready leaves the request unwritten.
    pub async fn request_guarded(
        &mut self,
        method: &str,
        params: Value,
        guard: Option<&PromptGuard>,
    ) -> Result<(u64, PromptReadiness), String> {
        let id = self.next_request;
        let message = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        let readiness = self.queue(&message, guard)?;
        if readiness == PromptReadiness::Ready {
            // The id is spent once its line is queued: the line reaches the
            // agent even when this caller is dropped before the flush ends,
            // so the next request may never reuse it (GEN-302, sixth outside
            // review).
            self.next_request += 1;
            self.flush().await?;
        }
        Ok((id, readiness))
    }

    pub async fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.write(
            &json!({"jsonrpc":"2.0","method":method,"params":params}),
            None,
        )
        .await
        .map(|_| ())
    }

    /// Answer an agent request, echoing its id unchanged.
    pub async fn respond(&mut self, id: &Value, result: Value) -> Result<(), String> {
        self.write(&json!({"jsonrpc":"2.0","id":id,"result":result}), None)
            .await
            .map(|_| ())
    }

    pub async fn respond_error(
        &mut self,
        id: &Value,
        code: i64,
        message: &str,
    ) -> Result<(), String> {
        self.write(
            &json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}),
            None,
        )
        .await
        .map(|_| ())
    }

    /// Refuse an agent request that no running prompt can serve.
    pub async fn refuse(&mut self, id: &Value) -> Result<(), String> {
        self.respond_error(id, METHOD_NOT_FOUND, "No prompt is running")
            .await
    }

    /// Refuse an agent request for a method this client does not serve.
    pub async fn reject_method(&mut self, id: &Value) -> Result<(), String> {
        self.respond_error(id, METHOD_NOT_FOUND, "Method not found")
            .await
    }

    /// The next frame. A malformed frame is a protocol failure.
    pub async fn read(&mut self) -> Result<Incoming, String> {
        loop {
            let bytes = match self.output.read_frame().await {
                Ok(bytes) => bytes,
                Err(failure) => return Err(self.read_error(failure)),
            };
            if let Some(incoming) = decode(&self.agent, &bytes, &mut self.communication)? {
                return Ok(incoming);
            }
        }
    }

    /// Send a request and wait for its reply. Until it arrives, notifications
    /// are dropped and agent requests are refused: no prompt is running.
    pub async fn call(
        &mut self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, CallFailure> {
        self.call_observing(method, params, limit, |_, _| {}).await
    }

    /// `call`, handing each notification that arrives before the reply to
    /// `notified` with its method and params, as `leave_idle_observing` does
    /// between exchanges.
    pub async fn call_observing(
        &mut self,
        method: &str,
        params: Value,
        limit: Duration,
        mut notified: impl FnMut(&str, &Value),
    ) -> Result<Value, CallFailure> {
        let id = self
            .request(method, params)
            .await
            .map_err(CallFailure::Broken)?;
        let reply = time::timeout(limit, async {
            loop {
                match self.read().await? {
                    Incoming::Response {
                        id: answered,
                        result,
                    } if answered == id => return Ok::<_, String>(result),
                    Incoming::Response { .. } => {}
                    Incoming::Notification { method, params } => notified(&method, &params),
                    Incoming::Request { id, .. } => self.refuse(&id).await?,
                }
            }
        })
        .await;
        match reply {
            Err(_) => Err(CallFailure::Broken(format!(
                "{} did not answer {method} in time",
                self.agent
            ))),
            Ok(Err(error)) => Err(CallFailure::Broken(error)),
            Ok(Ok(Err(error))) => Err(CallFailure::Refused(self.refusal(method, error))),
            Ok(Ok(Ok(result))) => Ok(result),
        }
    }

    fn refusal(&self, method: &str, error: RpcError) -> String {
        let detail = error.data.as_str().map(str::trim).unwrap_or("");
        match (error.message.trim(), detail) {
            ("", "") => format!("{} refused {method} (code {})", self.agent, error.code),
            ("", detail) => detail.into(),
            (message, "") => message.into(),
            (message, detail) => format!("{message}: {detail}"),
        }
    }

    /// Stop consuming output while no prompt runs, so the agent never blocks on
    /// a full pipe. Frames that arrive meanwhile are dropped.
    pub async fn enter_idle(&mut self) {
        self.output.start_unobserved_idle().await;
    }

    /// Resume consuming output before the next exchange. Frames the agent sent
    /// while idle are settled here and never reach that exchange.
    pub async fn leave_idle(&mut self) -> Result<(), String> {
        self.leave_idle_observing(|_, _| {}).await
    }

    /// `leave_idle`, handing each notification sent while idle to `notified`
    /// with its method and params.
    pub async fn leave_idle_observing(
        &mut self,
        mut notified: impl FnMut(&str, &Value),
    ) -> Result<(), String> {
        let mut requests = vec![];
        let mut invalid = None;
        let agent = &self.agent;
        let fenced = self
            .output
            .before_prompt(
                |bytes| match decode(agent, bytes, &mut self.communication) {
                    Ok(Some(Incoming::Request { id, .. })) => requests.push(id),
                    Ok(Some(Incoming::Notification { method, params })) => {
                        notified(&method, &params)
                    }
                    Ok(_) => {}
                    Err(error) => {
                        invalid.get_or_insert(error);
                    }
                },
            )
            .await;
        if let Err(failure) = fenced {
            return Err(self.read_error(failure));
        }
        if let Some(error) = invalid {
            return Err(error);
        }
        for id in requests {
            self.refuse(&id).await?;
        }
        Ok(())
    }

    /// Watch an idle connection until the agent is gone, refusing its
    /// requests: no prompt is running. Cancel-safe: a refusal a dropped wait
    /// left unwritten goes first in the next (GEN-302, sixth outside review).
    pub async fn wait_for_exit(&mut self) -> String {
        loop {
            if let Err(error) = self.flush().await {
                return error;
            }
            match self.read_idle().await {
                Err(detail) => return detail,
                Ok(Incoming::Request { id, .. }) => {
                    if let Err(error) = self.refuse(&id).await {
                        return error;
                    }
                }
                Ok(_) => {}
            }
        }
    }

    /// The next frame while no prompt runs, or how the agent ended: its
    /// output closed or, as the idle monitor checks every 2 s, its process
    /// gone. Cancel-safe.
    pub async fn read_idle(&mut self) -> Result<Incoming, String> {
        loop {
            let frame = tokio::select! {
                biased;
                frame = self.output.read_frame() => frame,
                _ = self.idle_monitor.tick() => {
                    if self.job.root_exited() {
                        return Err(self.exited());
                    }
                    continue;
                }
            };
            let bytes = match frame {
                Ok(bytes) => bytes,
                Err(failure) => {
                    let error = self.read_error(failure);
                    return Err(if self.stdout_closed {
                        self.exited()
                    } else {
                        error
                    });
                }
            };
            if let Some(incoming) = decode(&self.agent, &bytes, &mut self.communication)? {
                return Ok(incoming);
            }
        }
    }

    fn exited(&self) -> String {
        format!("{} runtime exited", self.agent)
    }

    /// The agent's root process, which an agent endpoint grant names as the
    /// one process allowed to present its credential (GEN-300).
    pub fn root_process(&self) -> RootProcess {
        self.job.root.root_process()
    }

    pub fn root_exited(&self) -> bool {
        self.job.root_exited()
    }

    /// The agent's last stderr line once the connection has failed.
    pub async fn failure_detail(&mut self) -> Option<String> {
        if self.transport_failed || self.job.root_exited() {
            self.communication.record(Event::TransportFailed);
            self.job.failure_detail().await
        } else {
            None
        }
    }

    /// Close the agent's stdin, which asks it to finish.
    pub fn close(&mut self) {
        self.input.take();
    }

    pub async fn drain(&mut self) {
        let _ = self.output.discard_until_eof().await;
    }

    /// End the owned process tree and confirm its ownership record is gone.
    pub async fn cleanup(&mut self) -> Result<(), String> {
        self.close();
        let cleanup = self.job.cleanup_async();
        tokio::pin!(cleanup);
        tokio::select! {
            result = &mut cleanup => result,
            _ = self.output.discard_until_eof() => cleanup.await,
        }
    }

    async fn write(
        &mut self,
        message: &Value,
        guard: Option<&PromptGuard>,
    ) -> Result<PromptReadiness, String> {
        let readiness = self.queue(message, guard)?;
        if readiness == PromptReadiness::Ready {
            self.flush().await?;
        }
        Ok(readiness)
    }

    /// Queue `message` for the next flush unless `guard` holds it back.
    fn queue(
        &mut self,
        message: &Value,
        guard: Option<&PromptGuard>,
    ) -> Result<PromptReadiness, String> {
        let agent = &self.agent;
        let line = encode_jsonl_line(message)
            .inspect_err(|failure| self.communication.write_failure(failure))
            .map_err(|failure| match failure {
                JsonlWriteFailure::Encode(error) => error,
                _ => format!("{agent} request exceeds 8 MiB"),
            })?;
        if self.input.is_none() {
            return Err(format!("{agent} stdin closed"));
        }
        if let Some(readiness) = guard.map(|guard| guard())
            && readiness != PromptReadiness::Ready
        {
            return Ok(readiness);
        }
        // Queued before the first await: once this write starts, its line
        // reaches the agent whole even if the caller is dropped.
        self.unsent.push(&line);
        self.communication.frame(message, Event::Queued);
        Ok(PromptReadiness::Ready)
    }

    /// Send what earlier writes left unwritten, such as a refusal whose
    /// caller was dropped. Cancel-safe.
    pub async fn flush(&mut self) -> Result<(), String> {
        let agent = &self.agent;
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| format!("{agent} stdin closed"))?;
        match self
            .unsent
            .write_to(input)
            .await
            .inspect_err(|failure| self.communication.write_failure(failure))
        {
            Ok(()) => Ok(()),
            Err(JsonlWriteFailure::Io(error)) => {
                self.transport_failed = true;
                Err(format!("{agent} pipe write: {error}"))
            }
            // An agent that takes no input for a second has failed as surely
            // as a broken pipe, and its last stderr line may say why.
            Err(_) => {
                self.transport_failed = true;
                Err(format!("{agent} pipe write timed out"))
            }
        }
    }

    fn read_error(&mut self, failure: JsonlReadFailure) -> String {
        self.communication.read_failure(&failure);
        let agent = &self.agent;
        match failure {
            JsonlReadFailure::Io(error) => {
                self.transport_failed = true;
                format!("{agent} output: {error}")
            }
            JsonlReadFailure::Closed => {
                self.transport_failed = true;
                self.stdout_closed = true;
                format!("{agent} ended without a result")
            }
            JsonlReadFailure::Oversized => format!("{agent} protocol frame exceeds 8 MiB"),
        }
    }
}

/// Classify one line. A blank line carries nothing. An agent endpoint
/// credential the agent echoes is scrubbed first, so none reaches history,
/// failure detail or a log (GEN-300).
fn decode(
    agent: &str,
    bytes: &[u8],
    communication: &mut Communication,
) -> Result<Option<Incoming>, String> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let bytes = &*redact_agent_credential_bytes(bytes);
    let frame: Value = serde_json::from_slice(bytes).map_err(|error| {
        communication.record(Event::InvalidFrame);
        format!("{agent} protocol: invalid JSON: {error}")
    })?;
    let class = communication.classify(&frame);
    let mut protocol = |problem: &str| {
        communication.record(Event::InvalidFrame);
        format!("{agent} protocol: {problem}")
    };
    let Value::Object(mut frame) = frame else {
        return Err(protocol("frame is not an object"));
    };
    let id = frame.remove("id").filter(|id| !id.is_null());
    let params = frame.remove("params").unwrap_or(Value::Null);
    let incoming = match (frame.remove("method"), id) {
        (Some(Value::String(method)), Some(id)) => {
            if !(id.is_string() || id.is_number()) {
                return Err(protocol("request id is neither a string nor a number"));
            }
            Incoming::Request { id, method, params }
        }
        (Some(Value::String(method)), None) => Incoming::Notification { method, params },
        (Some(_), _) => return Err(protocol("method is not a string")),
        (None, Some(id)) => {
            let id = id
                .as_u64()
                .ok_or_else(|| protocol("reply to a request this client did not send"))?;
            let error = frame.remove("error").filter(|error| !error.is_null());
            let result = match (error, frame.remove("result")) {
                (Some(Value::Object(mut error)), _) => Err(RpcError {
                    code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                    message: error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .into(),
                    data: error.remove("data").unwrap_or(Value::Null),
                }),
                (Some(_), _) => return Err(protocol("reply error is not an object")),
                (None, Some(result)) => Ok(result),
                (None, None) => return Err(protocol("reply has neither a result nor an error")),
            };
            Incoming::Response { id, result }
        }
        (None, None) => {
            return Err(protocol(
                "frame is neither a request, a notification nor a reply",
            ));
        }
    };
    if let Some(class) = class {
        communication.record(Event::Received(class));
    }
    Ok(Some(incoming))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(text: &str) -> Result<Option<Incoming>, String> {
        decode(
            "Agent",
            text.as_bytes(),
            &mut Communication::new(None, Agent::OtherAcp),
        )
    }

    #[test]
    fn an_agent_request_keeps_its_id_as_sent() {
        for id in [json!("7"), json!(7), json!("permission-a")] {
            let line =
                json!({"jsonrpc":"2.0","id":id,"method":"session/request_permission","params":{}});
            assert_eq!(
                frame(&line.to_string()),
                Ok(Some(Incoming::Request {
                    id,
                    method: "session/request_permission".into(),
                    params: json!({}),
                }))
            );
        }
    }

    #[test]
    fn replies_notifications_and_blank_lines_are_told_apart() {
        assert_eq!(
            frame(r#"{"jsonrpc":"2.0","id":3,"result":null}"#),
            Ok(Some(Incoming::Response {
                id: 3,
                result: Ok(Value::Null),
            }))
        );
        assert_eq!(
            frame(
                r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32002,"message":"Not found","data":"s1"}}"#
            ),
            Ok(Some(Incoming::Response {
                id: 4,
                result: Err(RpcError {
                    code: -32002,
                    message: "Not found".into(),
                    data: json!("s1"),
                }),
            }))
        );
        assert_eq!(
            frame(r#"{"jsonrpc":"2.0","method":"session/update","params":{"a":1}}"#),
            Ok(Some(Incoming::Notification {
                method: "session/update".into(),
                params: json!({"a":1}),
            }))
        );
        assert_eq!(frame("\n"), Ok(None));
    }

    #[test]
    fn frames_outside_the_protocol_are_failures() {
        for line in [
            "not json",
            r#"{"id":1,"error":"bad"}"#,
            r#"{"id":1,"error":[]}"#,
            r#"{"id":1,"error":42}"#,
            "[1]",
            r#"{"jsonrpc":"2.0"}"#,
            r#"{"jsonrpc":"2.0","id":1}"#,
            r#"{"jsonrpc":"2.0","id":"1","result":{}}"#,
            r#"{"jsonrpc":"2.0","id":{},"method":"x"}"#,
            r#"{"jsonrpc":"2.0","method":5}"#,
        ] {
            let error = frame(line).expect_err(line);
            assert!(error.starts_with("Agent protocol: "), "{error}");
        }
    }
}
