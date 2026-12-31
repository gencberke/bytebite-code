//! The Turn's ordered view of a dedicated or multiplexed Codex connection.
use crate::{
    ModePolicy,
    background_task::{TaskFrames, when},
    runtime::Runtime,
    shared_host::{Endpoint, WritePermit},
    turn_run::confirms_settings,
};
use bytebite_code_provider::{
    background_task::BackgroundChannel,
    execution::{AttachmentClose, PromptGuard},
};
use bytebite_code_runtime::RootExit;
use serde_json::{Value, json};
use std::{collections::VecDeque, time::Duration};
use tokio::time::timeout;

enum Transport {
    Dedicated(Box<Runtime>),
    Shared(Endpoint),
}

pub(crate) struct TurnConnection {
    transport: Transport,
    pub tasks: TaskFrames,
    early: VecDeque<(Value, usize)>,
    early_bytes: usize,
    pub prompt_guard: Option<PromptGuard>,
    /// The latest `codex` usage bucket this runtime reported, for a limit's reset (GEN-72).
    pub rate_limits: crate::usage_limits::RateLimits,
}

impl From<Runtime> for TurnConnection {
    fn from(runtime: Runtime) -> Self {
        Self::new(Transport::Dedicated(Box::new(runtime)))
    }
}

impl From<Endpoint> for TurnConnection {
    fn from(endpoint: Endpoint) -> Self {
        let rate_limits = endpoint.rate_limits();
        let mut connection = Self::new(Transport::Shared(endpoint));
        connection.rate_limits = rate_limits;
        connection
    }
}

impl TurnConnection {
    fn new(transport: Transport) -> Self {
        Self {
            transport,
            tasks: TaskFrames::default(),
            early: VecDeque::new(),
            early_bytes: 0,
            prompt_guard: None,
            rate_limits: Default::default(),
        }
    }

    pub fn shared(&self) -> bool {
        matches!(self.transport, Transport::Shared(_))
    }

    pub async fn initialize(&mut self) -> Result<(), String> {
        match &mut self.transport {
            Transport::Dedicated(runtime) => runtime.initialize(true).await,
            Transport::Shared(_) => Ok(()),
        }
    }

    pub async fn write(&mut self, message: &Value) -> Result<(), String> {
        self.write_guarded(message, None).await.map(|_| ())
    }

    pub async fn write_guarded(
        &mut self,
        message: &Value,
        permit: Option<WritePermit>,
    ) -> Result<bool, String> {
        match &mut self.transport {
            Transport::Dedicated(runtime) => {
                if let Some(permit) = permit
                    && !permit.claim()?
                {
                    return Ok(false);
                }
                runtime.write(message).await.map(|_| true)
            }
            Transport::Shared(endpoint) => endpoint
                .write(message.clone(), false, permit)
                .await
                .map(|id| id.is_some()),
        }
    }

    pub async fn read(&mut self) -> Result<Value, String> {
        self.next_frame(false).await
    }

    pub async fn read_turn(&mut self) -> Result<Value, String> {
        self.next_frame(true).await
    }

    async fn next_frame(&mut self, defer_items: bool) -> Result<Value, String> {
        loop {
            let (message, _) = self.read_frame(defer_items).await?;
            if !synchronous_reply(&message) {
                return Ok(message);
            }
        }
    }

    async fn read_frame(&mut self, defer_items: bool) -> Result<(Value, usize), String> {
        loop {
            if let Some(request) = self.tasks.pop_outbound() {
                let _ = self.write(&request).await;
            }
            let poll_at = self.tasks.poll_at();
            tokio::select! {
                biased;
                control = BackgroundChannel::recv(&mut self.tasks.channel) => {
                    if let Some(request) = self.tasks.stop(control) {
                        let _ = self.write(&request).await;
                    }
                }
                _ = when(poll_at) => {
                    if let Some(request) = self.tasks.poll() {
                        let _ = self.write(&request).await;
                    }
                }
                result = async {
                    match &mut self.transport {
                        Transport::Dedicated(runtime) => runtime.read_routed_wire().await,
                        Transport::Shared(endpoint) => endpoint.read().await.map(|(value, bytes)| (value, bytes, false)),
                    }
                } => {
                    let (message, bytes, old) = result?;
                    // Defer task frames until the native Turn ID is known, keeping
                    // starts, output and settlement in their original order.
                    if (old || !defer_items || !task_item_frame(&message))
                        && self.tasks.observe(&message)
                    {
                        continue;
                    }
                    if !old {
                        return Ok((message, bytes));
                    }
                }
            }
        }
    }

    pub async fn confirm_settings_before_prompt(
        &mut self,
        policy: ModePolicy,
        requested: &Value,
    ) -> Result<Value, String> {
        let earlier = self.early_len();
        self.rpc(
            "bytebite-code:apply-settings",
            "thread/settings/update",
            requested.clone(),
        )
        .await?;
        let mut frames = self.early.split_off(earlier);
        self.early_bytes = self.early.iter().map(|(_, bytes)| bytes).sum();
        timeout(Duration::from_secs(2), async {
            loop {
                let frame = match frames.pop_front() {
                    Some((frame, _)) => frame,
                    None => self.read().await?,
                };
                if frame["method"] != "thread/settings/updated"
                    || frame["params"]["threadId"] != requested["threadId"]
                {
                    continue;
                }
                let settings = &frame["params"]["threadSettings"];
                if !confirms_settings(policy, requested, settings, "effort", "sandboxPolicy") {
                    return Err("Codex reported a different effective work mode".into());
                }
                return Ok(settings["sandboxPolicy"].clone());
            }
        })
        .await
        .map_err(|_| "Codex did not confirm the selected work mode before the prompt")?
    }

    pub async fn rpc(&mut self, id: &str, method: &str, params: Value) -> Result<Value, String> {
        self.rpc_with_response_timeout(id, method, params, Duration::from_secs(15))
            .await
    }

    pub async fn rpc_with_response_timeout(
        &mut self,
        id: &str,
        method: &str,
        params: Value,
        response_timeout: Duration,
    ) -> Result<Value, String> {
        self.rpc_if_permitted(id, method, params, response_timeout)
            .await?
            .ok_or_else(|| {
                "The provider changed before this turn could start. Send the message again.".into()
            })
    }

    /// A Stop that wins at the writer withholds the prompt even when settings
    /// or the shared connection took time after the user pressed Stop.
    pub async fn start_prompt(&mut self, params: Value) -> Result<Option<Value>, String> {
        self.rpc_if_permitted(
            "bytebite-code:turn",
            "turn/start",
            params,
            Duration::from_secs(15),
        )
        .await
    }

    /// Start Codex's compaction of the thread and adopt the Turn it starts,
    /// as T3 Code does (GEN-73): `thread/compact/start` answers `{}`, then the
    /// native Turn's `turn/started` names it. `None` when a Stop withheld it.
    pub async fn start_compaction(&mut self, thread_id: &str) -> Result<Option<Value>, String> {
        if self
            .rpc_if_permitted(
                "bytebite-code:compact",
                "thread/compact/start",
                json!({"threadId": thread_id}),
                Duration::from_secs(15),
            )
            .await?
            .is_none()
        {
            return Ok(None);
        }
        let started = |message: &Value| {
            message["method"] == "turn/started"
                && message["params"]["threadId"].as_str() == Some(thread_id)
        };
        // It may come before the answer, among the frames kept for the Turn.
        if let Some(index) = self.early.iter().position(|(message, _)| started(message)) {
            let (message, bytes) = self.early.remove(index).expect("early frame");
            self.early_bytes -= bytes;
            return Ok(Some(json!({"turn": message["params"]["turn"]})));
        }
        timeout(Duration::from_secs(15), async {
            loop {
                let (message, bytes) = self.read_frame(true).await?;
                if started(&message) {
                    return Ok(Some(json!({"turn": message["params"]["turn"]})));
                }
                if self.early.len() >= 1024 || self.early_bytes + bytes > 16 * 1024 * 1024 {
                    return Err("Codex sent excessive notifications before its compaction".into());
                }
                self.early.push_back((message, bytes));
                self.early_bytes += bytes;
            }
        })
        .await
        .map_err(|_| "Codex did not start the compaction in time".to_string())?
    }

    /// As [`rpc`](Self::rpc), with Codex's refusal kept apart from a failed
    /// request: `Ok(Err(refusal))` when Codex answered with an error, `Err`
    /// when it did not answer in time, the connection failed or a Stop won.
    pub async fn rpc_or_refusal(
        &mut self,
        id: &str,
        method: &str,
        params: Value,
    ) -> Result<Result<Value, String>, String> {
        self.reply_if_permitted(id, method, params, Duration::from_secs(15))
            .await?
            .ok_or_else(|| {
                "The provider changed before this turn could start. Send the message again.".into()
            })
    }

    async fn rpc_if_permitted(
        &mut self,
        id: &str,
        method: &str,
        params: Value,
        response_timeout: Duration,
    ) -> Result<Option<Value>, String> {
        self.reply_if_permitted(id, method, params, response_timeout)
            .await?
            .transpose()
    }

    /// The result, or Codex's refusal as the inner error; `None` when a Stop
    /// withheld the request.
    async fn reply_if_permitted(
        &mut self,
        id: &str,
        method: &str,
        params: Value,
        response_timeout: Duration,
    ) -> Result<Option<Result<Value, String>>, String> {
        let preparing = matches!(
            method,
            "thread/start" | "thread/fork" | "thread/settings/update"
        ) || (method == "thread/resume" && params.get("cwd").is_some());
        let request = json!({"id": id, "method": method, "params": params});
        let permit = if matches!(method, "turn/start" | "thread/compact/start") {
            self.prompt_guard.clone().map(WritePermit::Prompt)
        } else if preparing {
            self.prompt_guard.clone().map(WritePermit::Prepare)
        } else {
            None
        };
        let wire_id = match &self.transport {
            Transport::Shared(endpoint) => endpoint.write(request, true, permit).await?,
            Transport::Dedicated(_) => self
                .write_guarded(&request, permit)
                .await?
                .then(|| id.into()),
        };
        let Some(wire_id) = wire_id else {
            return Ok(None);
        };
        timeout(response_timeout, async {
            loop {
                let (mut message, bytes) = self.read_frame(method == "turn/start").await?;
                if message.get("method").is_none() {
                    if message["id"] == wire_id.as_str() {
                        if let Some(error) = message.get("error") {
                            return Ok(Some(Err(format!("Codex {method}: {error}"))));
                        }
                        return message
                            .get_mut("result")
                            .map(|result| Some(Ok(result.take())))
                            .ok_or_else(|| format!("Codex {method}: response has no result"));
                    }
                    if synchronous_reply(&message) {
                        continue;
                    }
                }
                if self.early.len() >= 1024 || self.early_bytes + bytes > 16 * 1024 * 1024 {
                    return Err("Codex sent excessive notifications before its RPC response".into());
                }
                self.early.push_back((message, bytes));
                self.early_bytes += bytes;
            }
        })
        .await
        .map_err(|_| format!("Codex {method} timed out"))?
    }

    pub fn retain_early(&mut self, keep: impl FnMut(&Value) -> bool) {
        let mut keep = keep;
        let rate_limits = &self.rate_limits;
        self.early.retain(|(message, _)| {
            // A usage update dropped before the Turn still counts for its reset.
            if message["method"] == crate::usage_limits::UPDATED_METHOD {
                crate::usage_limits::record_snapshot(rate_limits, &message["params"]);
            }
            keep(message)
        });
        self.early_bytes = self.early.iter().map(|(_, bytes)| bytes).sum();
    }

    pub fn early_len(&self) -> usize {
        self.early.len()
    }

    pub fn truncate_early(&mut self, length: usize) {
        self.early.truncate(length);
        self.early_bytes = self.early.iter().map(|(_, bytes)| bytes).sum();
    }

    pub fn pop_early(&mut self) -> Option<Value> {
        let (message, bytes) = self.early.pop_front()?;
        self.early_bytes -= bytes;
        Some(message)
    }

    pub async fn drain_before_prompt(&mut self) -> Result<(), String> {
        let tasks = &mut self.tasks;
        let rate_limits = &self.rate_limits;
        match &mut self.transport {
            Transport::Dedicated(runtime) => {
                runtime
                    .drain_before_prompt(|frame| {
                        if frame["method"] == crate::usage_limits::UPDATED_METHOD {
                            crate::usage_limits::record_snapshot(rate_limits, &frame["params"]);
                        }
                        tasks.observe(frame);
                    })
                    .await
            }
            Transport::Shared(endpoint) => {
                while let Some((frame, _)) = endpoint.try_read() {
                    if frame["method"] != "item/started" {
                        tasks.observe(&frame);
                    }
                }
                Ok(())
            }
        }
    }

    pub async fn start_unobserved_idle(&mut self) {
        if self.tasks.channel.is_none()
            && let Transport::Dedicated(runtime) = &mut self.transport
        {
            runtime.start_unobserved_idle().await;
        }
    }

    pub async fn wait_for_exit(&mut self) -> String {
        let root_exit = self.root_exit();
        loop {
            tokio::select! {
                biased;
                _ = async {
                    match &root_exit {
                        Some(root_exit) => root_exit.wait_drained().await,
                        None => std::future::pending().await,
                    }
                } => return "Codex runtime exited".into(),
                frame = self.read() => match frame {
                    Err(_) if matches!(&self.transport, Transport::Dedicated(runtime) if runtime.stdout_closed()) => {
                        return "Codex runtime exited".into();
                    }
                    Err(error) => return error,
                    Ok(frame) => {
                        if let (Some(id), Some(_)) = (frame.get("id"), frame.get("method"))
                            && let Err(error) = self.write(&json!({"id":id,"error":{
                                "code":-32600,"message":"No active user Turn for this request"
                            }})).await
                        {
                            return error;
                        }
                    }
                }
            }
        }
    }

    /// The exit of a dedicated process. A shared one is its host's to watch:
    /// the attachment learns of its loss through its own route.
    pub fn root_exit(&self) -> Option<RootExit> {
        match &self.transport {
            Transport::Dedicated(runtime) => Some(runtime.root_exit()),
            Transport::Shared(_) => None,
        }
    }

    pub async fn failure_detail(&mut self) -> Option<String> {
        match &mut self.transport {
            Transport::Dedicated(runtime) => runtime.failure_detail().await,
            Transport::Shared(endpoint) => endpoint.failure_detail().await,
        }
    }

    pub async fn close(self) -> Result<AttachmentClose, String> {
        match self.transport {
            Transport::Dedicated(mut runtime) => {
                runtime.shutdown().await.map(|()| AttachmentClose::Released)
            }
            Transport::Shared(endpoint) => endpoint.release(self.tasks.has_tasks()).await,
        }
    }
}

pub(crate) async fn root_exited(root_exit: &Option<RootExit>) {
    match root_exit {
        Some(root_exit) => root_exit.wait().await,
        None => std::future::pending().await,
    }
}

pub(crate) fn task_item_frame(message: &Value) -> bool {
    matches!(
        message["method"].as_str(),
        Some(
            "item/started"
                | "item/completed"
                | "item/commandExecution/outputDelta"
                | "turn/completed"
        )
    )
}

fn synchronous_reply(message: &Value) -> bool {
    message.get("method").is_none()
        && message["id"]
            .as_str()
            .is_some_and(|id| id.starts_with("bytebite-code:") && id.contains('@'))
}
