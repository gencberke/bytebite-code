use crate::background_task::{TaskFrames, when};
use crate::runtime_job::{
    Input, Job, JsonlReadFailure, JsonlWriteFailure, RuntimeOutput, encode_jsonl_line,
    write_jsonl_line,
};
use serde_json::{Value, json};
use sphyrna_provider::{RuntimeRegistry, background_task::BackgroundChannel};
use std::sync::Arc;
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tokio::time::timeout;

pub(crate) struct Runtime {
    job: Job,
    root_pid: u32,
    trace_output: Option<TraceOutput>,
    input: Input,
    output: RuntimeOutput,
    transport_failed: bool,
    stdout_closed: bool,
    pub tasks: TaskFrames,
    pub early: std::collections::VecDeque<Value>,
    descendants: HashMap<u32, String>,
}

impl Runtime {
    pub async fn spawn(
        executable: &Path,
        workspace: &Path,
        trace_output: Option<TraceOutput>,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        sandbox: &str,
        approval: &str,
        home_environment: Option<(&str, &Path)>,
    ) -> Result<Self, String> {
        let sandbox_config = format!("sandbox_mode=\"{sandbox}\"");
        let approval_config = format!("approval_policy=\"{approval}\"");
        let (job, input, output) = Job::spawn(
            executable,
            workspace,
            &[
                "app-server",
                "--stdio",
                "-c",
                &sandbox_config,
                "-c",
                &approval_config,
                "-c",
                "approvals_reviewer=\"user\"",
            ],
            registry,
            home_environment,
        )
        .await?;
        let root_pid = job.root.pid;
        let runtime = Self {
            root_pid,
            trace_output,
            input,
            output: RuntimeOutput::new(output),
            job,
            transport_failed: false,
            stdout_closed: false,
            tasks: TaskFrames::default(),
            early: Default::default(),
            descendants: HashMap::new(),
        };
        runtime.trace("spawn", &json!({"pid":root_pid,"executable":executable,"uniqueId":runtime.job.root.unique_id,"pidVersion":runtime.job.root.pid_version,"coalition":runtime.job.root.coalition}));
        Ok(runtime)
    }
    #[cfg(feature = "measure")]
    pub(crate) fn pid(&self) -> u32 {
        self.root_pid
    }
    pub async fn write(&mut self, message: &Value) -> Result<(), String> {
        let result = match encode_jsonl_line(message) {
            Ok(line) => write_jsonl_line(&mut self.input, &line).await,
            Err(failure) => Err(failure),
        };
        result.map_err(|failure| match failure {
            JsonlWriteFailure::Encode(error) => error,
            JsonlWriteFailure::Oversized => "Codex request exceeds 8 MiB".into(),
            JsonlWriteFailure::TimedOut => "Codex pipe write timed out".into(),
            JsonlWriteFailure::Io(e) => {
                self.transport_failed = true;
                format!("Codex pipe write: {e}")
            }
        })?;
        self.trace("out", message);
        Ok(())
    }
    pub async fn read(&mut self) -> Result<Value, String> {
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
                result = self.output.read_routed() => {
                    let (bytes, old) = result.map_err(|failure| self.read_error(failure))?;
                    let message: Value = serde_json::from_slice(&bytes)
                        .map_err(|e| format!("Codex protocol: invalid JSON: {e}"))?;
                    self.trace("in", &message);
                    if self.tasks.observe(&message) || old {
                        continue;
                    }
                    return Ok(message);
                }
            }
        }
    }
    fn read_error(&mut self, failure: JsonlReadFailure) -> String {
        match failure {
            JsonlReadFailure::Io(e) => {
                self.transport_failed = true;
                format!("Codex output: {e}")
            }
            JsonlReadFailure::Closed => {
                self.transport_failed = true;
                self.stdout_closed = true;
                "Codex exited before the turn finished.".into()
            }
            JsonlReadFailure::Oversized => "Codex protocol frame exceeds 8 MiB".into(),
        }
    }
    pub async fn drain_before_prompt(&mut self) -> Result<(), String> {
        let tasks = &mut self.tasks;
        self.output
            .before_prompt(|bytes| {
                if let Ok(frame) = serde_json::from_slice(bytes) {
                    tasks.observe(&frame);
                }
            })
            .await
            .map_err(|failure| self.read_error(failure))
    }

    pub async fn idle_without_task_owner(&mut self) {
        if self.tasks.channel.is_none() {
            self.output.start_unobserved_idle().await;
        }
    }

    pub async fn wait_for_exit(&mut self) -> String {
        let poll = Duration::from_millis(200);
        let mut monitor = tokio::time::interval_at(tokio::time::Instant::now() + poll, poll);
        loop {
            tokio::select! {
                biased;
                _ = monitor.tick() => {
                    if self.job.root_exited() { return "Codex runtime exited".into() }
                }
                frame = self.read() => match frame {
                    Err(_) if self.stdout_closed => return "Codex runtime exited".into(),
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
    pub async fn rpc(&mut self, id: &str, method: &str, params: Value) -> Result<Value, String> {
        self.rpc_with_response_timeout(id, method, params, Duration::from_secs(15))
            .await
    }

    pub(crate) async fn rpc_with_response_timeout(
        &mut self,
        id: &str,
        method: &str,
        params: Value,
        response_timeout: Duration,
    ) -> Result<Value, String> {
        self.write(&json!({"id":id,"method":method,"params":params}))
            .await?;
        timeout(response_timeout, async {
            loop {
                let message = self.read().await?;
                if message.get("id").and_then(Value::as_str) == Some(id)
                    && message.get("method").is_none()
                {
                    if let Some(error) = message.get("error") {
                        return Err(format!("Codex {method}: {error}"));
                    }
                    return message
                        .get("result")
                        .cloned()
                        .ok_or_else(|| format!("Codex {method}: response has no result"));
                }
                if self.early.len() >= 1024 {
                    return Err("Codex sent excessive notifications before its RPC response".into());
                }
                self.early.push_back(message);
            }
        })
        .await
        .map_err(|_| format!("Codex {method} timed out"))?
    }
    pub async fn initialize(&mut self, experimental: bool) -> Result<(), String> {
        self.rpc("sphyrna:init", "initialize", json!({"clientInfo":{"name":"bytebite-code","title":"ByteBite Code","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":experimental}})).await?;
        self.write(&json!({"method":"initialized"})).await
    }
    pub fn root_exited(&self) -> bool {
        self.job.root_exited()
    }
    pub fn observe_children(&mut self) -> bool {
        if let Ok(members) = self.job.members() {
            for process in members {
                if process.pid != self.root_pid
                    && self
                        .descendants
                        .insert(process.pid, process.unique_id.to_string())
                        .is_none()
                {
                    self.trace("owned-child",&json!({"pid":process.pid,"birth":process.unique_id,"pidVersion":process.pid_version,"coalition":process.coalition}));
                }
            }
        }
        self.job.root_exited()
    }
    pub async fn failure_detail(&mut self) -> Option<String> {
        if self.transport_failed || self.job.root_exited() {
            self.job.failure_detail().await
        } else {
            None
        }
    }
    pub async fn shutdown(&mut self) -> Result<(), String> {
        self.observe_children();
        {
            let cleanup = self.job.cleanup_async();
            tokio::pin!(cleanup);
            tokio::select! {
                result = &mut cleanup => result,
                _ = self.output.discard_until_eof() => cleanup.await,
            }?;
        }
        self.trace(
            "reaped",
            &json!({"pid":self.root_pid,"descendants":self.descendants.keys().collect::<Vec<_>>()}),
        );
        Ok(())
    }
    fn trace(&self, direction: &str, message: &Value) {
        let Some(trace) = &self.trace_output else {
            return;
        };
        let mut message = message.clone();
        if direction == "in"
            && let Some(method) = message.get("method").and_then(Value::as_str)
        {
            let method = method.to_owned();
            if method == "item/tool/requestUserInput"
                && message["params"]["questions"]
                    .as_array()
                    .is_none_or(|questions| {
                        questions.is_empty() || !questions.iter().all(crate::question::is_nonsecret)
                    })
            {
                // Refused secret or unverifiable input must not be copied into diagnostics.
                message = json!({"id":message["id"],"method":method,"params":{
                    "threadId":message["params"]["threadId"],"turnId":message["params"]["turnId"],
                    "itemId":message["params"]["itemId"],"details":"Secret or unverifiable question omitted"
                }});
            }
            if method == "thread/settings/updated" {
                let settings = &message["params"]["threadSettings"];
                message = json!({"method":method,"params":{
                    "threadId":message["params"]["threadId"],
                    "threadSettings": {"collaborationMode":{"mode":settings["collaborationMode"]["mode"],"settings":{"model":settings["collaborationMode"]["settings"]["model"],"reasoning_effort":settings["collaborationMode"]["settings"]["reasoning_effort"]}},"model":settings["model"],"effort":settings["effort"],"cwd":settings["cwd"],"approvalPolicy":settings["approvalPolicy"],"approvalsReviewer":settings["approvalsReviewer"],"sandboxPolicy":settings["sandboxPolicy"]}
                }});
            } else if !method.starts_with("item/")
                && !method.starts_with("turn/")
                && method != "serverRequest/resolved"
                && method != "error"
            {
                if message["params"]["turnId"].is_null() && message["params"]["threadId"].is_null()
                {
                    return;
                }
                message = json!({"method":method,"params":{"threadId":message["params"]["threadId"],"turnId":message["params"]["turnId"]}});
            }
            if let Some(item) = message.pointer_mut("/params/item")
                && !matches!(
                    item["type"].as_str(),
                    Some(
                        "agentMessage"
                            | "plan"
                            | "commandExecution"
                            | "fileChange"
                            | "reasoning"
                            | "userMessage"
                    )
                )
            {
                *item = json!({"id":item["id"],"type":item["type"],"details":"Outside slice; diagnostic payload omitted"});
            }
        }
        let id = message
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if direction == "in"
            && (id == "sphyrna:config" || id.starts_with(crate::turn_run::SETTINGS_READ_PREFIX))
            && message.get("error").is_some()
        {
            message["error"] = json!({
                "code": message["error"]["code"],
                "message": if id == "sphyrna:config" {
                    "Provider configuration could not be read"
                } else {
                    "Provider settings could not be read"
                }
            });
        }
        if direction == "in" && message.get("result").is_some() {
            if id == "sphyrna:account" {
                message["result"] = json!({"signedIn":!message["result"]["account"].is_null()});
            } else if id == "sphyrna:config" {
                let c = &message["result"]["config"];
                message["result"] = json!({"approvalPolicy":c["approval_policy"],"reviewer":c["approvals_reviewer"],"sandbox":c["sandbox_mode"]});
            } else if id == "sphyrna:init" {
                message["result"] = json!({"userAgent":message["result"]["userAgent"]});
            } else if id == "sphyrna:thread"
                || id.starts_with(crate::turn_run::SETTINGS_READ_PREFIX)
            {
                let r = &message["result"];
                let mut result = json!({"threadId":r["thread"]["id"],"cwd":r["cwd"],"model":r["model"],"approvalPolicy":r["approvalPolicy"],"approvalsReviewer":r["approvalsReviewer"],"sandbox":r["sandbox"]});
                if let Some(effort) = r.get("reasoningEffort") {
                    result["reasoningEffort"] = effort.clone();
                }
                if let Some(mode) = r.get("collaborationMode") {
                    result["collaborationMode"] = if mode.is_null() {
                        Value::Null
                    } else {
                        let mut settings = json!({"model":mode["settings"]["model"]});
                        if let Some(effort) = mode["settings"].get("reasoning_effort") {
                            settings["reasoning_effort"] = effort.clone();
                        }
                        json!({"mode":mode["mode"], "settings":settings})
                    };
                }
                message["result"] = result;
            }
        }
        trace.record(json!({"pid":self.root_pid,"direction":direction,"message":message}));
    }
}

/// Runtime and recovery writers share one optional JSONL sink per adapter.
#[derive(Clone)]
pub(crate) struct TraceOutput {
    directory: PathBuf,
    append: Arc<Mutex<()>>,
}

impl TraceOutput {
    pub(crate) fn new(directory: PathBuf, append: Arc<Mutex<()>>) -> Self {
        Self { directory, append }
    }

    pub(crate) fn record(&self, record: Value) {
        let line = format!("{record}\n");
        let _guard = self
            .append
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let _ = std::fs::create_dir_all(&self.directory);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.directory.join("codex.jsonl"))
        {
            // Keep the complete JSON record and newline together across writers.
            let _ = file.write_all(line.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn concurrent_trace_writers_keep_every_record_intact() {
        let directory = tempfile::tempdir().unwrap();
        let output = TraceOutput::new(directory.path().into(), Arc::new(Mutex::new(())));
        let start = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            for writer in 0..4 {
                let start = &start;
                let output = output.clone();
                scope.spawn(move || {
                    start.wait();
                    for index in 0..32 {
                        output.record(json!({"writer": writer, "index": index, "message": "trace".repeat(2000)}));
                    }
                });
            }
        });
        let trace = std::fs::read_to_string(directory.path().join("codex.jsonl")).unwrap();
        assert!(trace.ends_with('\n'));
        let mut records = HashSet::new();
        for line in trace.lines() {
            let record: Value = serde_json::from_str(line).unwrap();
            assert_eq!(record["message"].as_str().unwrap().len(), 10_000);
            assert!(records.insert((
                record["writer"].as_u64().unwrap(),
                record["index"].as_u64().unwrap(),
            )));
        }
        assert_eq!(records.len(), 4 * 32);
    }
}
