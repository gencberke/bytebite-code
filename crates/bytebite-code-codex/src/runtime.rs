use crate::runtime_job::{
    Input, Job, JsonlReadFailure, JsonlWriteFailure, PendingLines, RootExit, RuntimeOutput,
    encode_jsonl_line,
};
use bytebite_code_provider::RuntimeRegistry;
use bytebite_code_provider::diagnostics::{Agent, Event};
use bytebite_code_runtime::communication::Communication;
use serde_json::{Value, json};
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
    communication: Communication,
    job: Job,
    root_pid: u32,
    trace_output: Option<TraceOutput>,
    input: Input,
    /// What a dropped write left unwritten, sent before anything else.
    unsent: PendingLines,
    output: RuntimeOutput,
    transport_failed: bool,
    stdout_closed: bool,
    descendants: HashMap<u32, String>,
    root_exit: RootExit,
}

impl Runtime {
    pub async fn spawn(
        executable: &Path,
        workspace: &Path,
        trace_output: Option<TraceOutput>,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        mode: crate::ModePolicy,
        home_environment: Option<(&str, &Path)>,
    ) -> Result<Self, String> {
        let crate::ModePolicy {
            sandbox,
            approval,
            reviewer,
            ..
        } = mode;
        let reviewer_config = format!("approvals_reviewer=\"{reviewer}\"");
        let sandbox_config = format!("sandbox_mode=\"{sandbox}\"");
        let approval_config = format!("approval_policy=\"{approval}\"");
        let mut communication = Communication::new(registry.as_deref(), Agent::Codex);
        let (job, input, output) = Job::spawn_with_policy(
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
                &reviewer_config,
            ],
            registry,
            home_environment,
            // A parent Codex desktop session's registered core needs its private
            // provisioning service. This standalone CLI owns its own sandbox.
            crate::runtime_job::ProcessPolicy {
                #[cfg(windows)]
                withheld_environment: Some(|key| key == "CODEX_WINDOWS_REGISTERED_CORE"),
                ..Default::default()
            },
        )
        .await
        .inspect_err(|_| communication.record(Event::LaunchFailed))?;
        communication.record(Event::Opened);
        let root_pid = job.root.pid;
        let runtime = Self {
            root_pid,
            trace_output,
            input,
            unsent: PendingLines::default(),
            output: RuntimeOutput::new(output),
            communication,
            root_exit: job.root_exit(),
            job,
            transport_failed: false,
            stdout_closed: false,
            descendants: HashMap::new(),
        };
        runtime.trace("spawn", &json!({"pid":root_pid,"executable":executable,"uniqueId":runtime.job.root.unique_id,"pidVersion":runtime.job.root.pid_version,"coalition":runtime.job.root.coalition}));
        Ok(runtime)
    }
    #[cfg(feature = "measure")]
    pub(crate) fn pid(&self) -> u32 {
        self.root_pid
    }
    /// The process that opens the agent endpoint's connections (GEN-300).
    pub(crate) fn root_process(&self) -> bytebite_code_provider::RootProcess {
        self.job.root.root_process()
    }
    pub async fn write(&mut self, message: &Value) -> Result<(), String> {
        let line = encode_jsonl_line(message)
            .inspect_err(|failure| self.communication.write_failure(failure))
            .map_err(|failure| match failure {
                JsonlWriteFailure::Encode(error) => error,
                _ => "Codex request exceeds 8 MiB".into(),
            })?;
        // Queued before the first await: once this write starts, its line
        // reaches Codex whole even if the caller is dropped, as a Turn's read
        // is whenever a control arrives.
        self.unsent.push(&line);
        self.communication.frame(message, Event::Queued);
        self.trace("out", message);
        self.flush().await
    }
    /// Send what earlier writes left unwritten. Cancel-safe.
    async fn flush(&mut self) -> Result<(), String> {
        self.unsent
            .write_to(&mut self.input)
            .await
            .map_err(|failure| {
                self.communication.write_failure(&failure);
                self.transport_failed = true;
                match failure {
                    JsonlWriteFailure::Io(e) => format!("Codex pipe write: {e}"),
                    _ => "Codex pipe write timed out".into(),
                }
            })
    }
    pub async fn read(&mut self) -> Result<Value, String> {
        self.read_wire().await.map(|(message, _)| message)
    }

    pub async fn read_wire(&mut self) -> Result<(Value, usize), String> {
        let (message, bytes, _) = self.read_routed_wire().await?;
        Ok((message, bytes))
    }

    pub async fn read_routed_wire(&mut self) -> Result<(Value, usize, bool), String> {
        if !self.unsent.is_empty() && !self.transport_failed {
            self.flush().await?;
        }
        let (bytes, old) = self
            .output
            .read_routed()
            .await
            .map_err(|error| self.read_error(error))?;
        // Codex can echo the agent endpoint credential it was given, for
        // example in an MCP connection error; nothing past here may see it.
        let bytes = bytebite_code_provider::redact_agent_credential_bytes(&bytes);
        let message = serde_json::from_slice(&bytes)
            .inspect_err(|_| self.communication.record(Event::InvalidFrame))
            .map_err(|error| format!("Codex protocol: invalid JSON: {error}"))?;
        self.communication.frame(&message, Event::Received);
        self.trace("in", &message);
        Ok((message, bytes.len(), old))
    }

    pub fn transport_failed(&self) -> bool {
        self.transport_failed
    }

    pub fn stdout_closed(&self) -> bool {
        self.stdout_closed
    }
    fn read_error(&mut self, failure: JsonlReadFailure) -> String {
        // The shared host drains once more after a transport failure. An
        // already disconnected output reports EOF again on that final read.
        if !self.stdout_closed || !matches!(failure, JsonlReadFailure::Closed) {
            self.communication.read_failure(&failure);
        }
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
    pub async fn drain_before_prompt(
        &mut self,
        mut observe: impl FnMut(&Value),
    ) -> Result<(), String> {
        self.output
            .before_prompt(|bytes| {
                match serde_json::from_slice(
                    &bytebite_code_provider::redact_agent_credential_bytes(bytes),
                ) {
                    Ok(frame) => {
                        self.communication.frame(&frame, Event::Received);
                        observe(&frame);
                    }
                    Err(_) => self.communication.record(Event::InvalidFrame),
                }
            })
            .await
            .map_err(|error| self.read_error(error))
    }

    pub async fn start_unobserved_idle(&mut self) {
        self.output.start_unobserved_idle().await;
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
            for _ in 0..1024 {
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
            }
            Err("Codex sent excessive notifications before its RPC response".into())
        })
        .await
        .map_err(|_| format!("Codex {method} timed out"))?
    }
    pub async fn initialize(&mut self, experimental: bool) -> Result<(), String> {
        self.rpc("bytebite-code:init", "initialize", json!({"clientInfo":{"name":"bytebite-code","title":"ByteBite Code","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":experimental}})).await?;
        self.write(&json!({"method":"initialized"})).await
    }
    pub fn root_exited(&self) -> bool {
        self.job.root_exited()
    }
    /// Told when the app-server exits, for a descendant that keeps its
    /// output open.
    pub fn root_exit(&self) -> RootExit {
        self.root_exit.clone()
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
            self.communication.record(Event::TransportFailed);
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
                    "threadSettings": {"collaborationMode":{"mode":settings["collaborationMode"]["mode"],"settings":{"model":settings["collaborationMode"]["settings"]["model"],"reasoning_effort":settings["collaborationMode"]["settings"]["reasoning_effort"]}},"model":settings["model"],"effort":settings["effort"],"serviceTier":settings["serviceTier"],"cwd":settings["cwd"],"approvalPolicy":settings["approvalPolicy"],"approvalsReviewer":settings["approvalsReviewer"],"sandboxPolicy":settings["sandboxPolicy"]}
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
        let wire_id = message
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (id, actual_id) = if wire_id.starts_with("bytebite-code:") {
            wire_id
                .split_once('@')
                .map_or((wire_id, None), |(id, _)| (id, Some(wire_id.to_owned())))
        } else {
            (wire_id, None)
        };
        let id = id.to_owned();
        if actual_id.is_some() {
            message["id"] = json!(id);
        }
        // Both the provider check and the independent limits probe read the
        // account. Keep the RPC outcome without copying account or quota data.
        if direction == "in"
            && matches!(
                id.as_str(),
                "bytebite-code:account" | "bytebite-code:usage-account" | "bytebite-code:usage"
            )
        {
            message = if let Some(error) = message.get("error") {
                json!({"id":id,"error":{"code":error["code"].as_i64(),"message":"Provider account or usage read failed"}})
            } else if id == "bytebite-code:usage" {
                json!({"id":id,"result":{"received":!message["result"].is_null()}})
            } else {
                json!({"id":id,"result":{"signedIn":!message["result"]["account"].is_null()}})
            };
        }
        if direction == "in"
            && (id == "bytebite-code:config"
                || id.starts_with(crate::turn_run::SETTINGS_READ_PREFIX))
            && message.get("error").is_some()
        {
            message["error"] = json!({
                "code": message["error"]["code"],
                "message": if id == "bytebite-code:config" {
                    "Provider configuration could not be read"
                } else {
                    "Provider settings could not be read"
                }
            });
        }
        if direction == "in" && message.get("result").is_some() {
            if id == "bytebite-code:config" {
                let c = &message["result"]["config"];
                message["result"] = json!({"approvalPolicy":c["approval_policy"],"reviewer":c["approvals_reviewer"],"sandbox":c["sandbox_mode"]});
            } else if id == "bytebite-code:init" {
                message["result"] = json!({"userAgent":message["result"]["userAgent"]});
            } else if id == "bytebite-code:thread"
                || id.starts_with(crate::turn_run::SETTINGS_READ_PREFIX)
            {
                let r = &message["result"];
                let mut result = json!({"threadId":r["thread"]["id"],"cwd":r["cwd"],"model":r["model"],"serviceTier":r["serviceTier"],"approvalPolicy":r["approvalPolicy"],"approvalsReviewer":r["approvalsReviewer"],"sandbox":r["sandbox"]});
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
        let mut record = json!({"pid":self.root_pid,"direction":direction,"message":message});
        if let Some(actual) = actual_id {
            record["wireId"] = json!(actual);
        }
        trace.record(record);
    }
}

// Async questions may also be repeated in the item's prose and terminal replay.
fn omit_secret_questions(item: &mut Value) {
    if item["type"] == "agentMessage"
        && item.get("questions").is_some_and(|questions| {
            !questions.is_null()
                && questions
                    .as_array()
                    .is_none_or(|items| !items.iter().all(crate::question::is_nonsecret))
        })
    {
        *item = json!({"type":"agentMessage","id":item["id"],"details":"Secret or unverifiable question omitted"});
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

    pub(crate) fn record(&self, mut record: Value) {
        if record["direction"] == "in" {
            // Deltas do not identify secret questions. Keep their routing data
            // until the final item can be classified, never their raw text.
            let method = &record["message"]["method"];
            let starting = method == "item/started";
            if method == "item/agentMessage/delta"
                && let Some(params) = record
                    .pointer_mut("/message/params")
                    .and_then(Value::as_object_mut)
            {
                params.remove("delta");
            }
            if let Some(item) = record.pointer_mut("/message/params/item") {
                if starting && item["type"] == "agentMessage" && item["delivery"] == "async" {
                    *item = json!({"type":"agentMessage","id":item["id"],"delivery":"async"});
                } else {
                    omit_secret_questions(item);
                }
            }
            if let Some(items) = record
                .pointer_mut("/message/params/turn/items")
                .and_then(Value::as_array_mut)
            {
                for item in items {
                    omit_secret_questions(item);
                }
            }
        }
        // A thread's start carries the agent endpoint credential (GEN-300).
        let line = format!(
            "{}\n",
            bytebite_code_provider::redact_agent_credentials(&record.to_string())
        );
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
    fn trace_omits_secret_questions_from_items_and_terminal_replays() {
        let directory = tempfile::tempdir().unwrap();
        let output = TraceOutput::new(directory.path().into(), Arc::new(Mutex::new(())));
        output.record(json!({"direction":"in","message":{"method":"item/started","params":{"item":{"type":"agentMessage","delivery":"async","text":"SECRET_START","id":"async-item"}}}}));
        output.record(json!({"direction":"in","message":{"method":"item/agentMessage/delta","params":{"itemId":"async-item","delta":"SECRET_DELTA"}}}));
        for flag in [json!(true), json!("unknown")] {
            let item = json!({"id":"async-item","type":"agentMessage","text":"SECRET_TEXT","questions":[{"title":"SECRET_PROMPT","isSecret":flag}]});
            output.record(json!({"direction":"in","message":{"method":"item/completed","params":{"item":item}}}));
            output.record(json!({"direction":"in","message":{"method":"turn/completed","params":{"turn":{"items":[item,{"type":"agentMessage","text":"public"}]}}}}));
        }
        let trace = std::fs::read_to_string(directory.path().join("codex.jsonl")).unwrap();
        assert_eq!(trace.matches("async-item").count(), 6);
        assert!(trace.contains("public"));
        assert!(!trace.contains("SECRET"));
    }

    /// A Turn drops the write it is in whenever a control arrives. The line
    /// already begun must still reach Codex whole, before the next one.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_dropped_write_leaves_no_torn_line() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let codex = directory.path().join("codex");
        std::fs::write(&codex, "#!/bin/sh\nsleep 0.3\nexec /bin/cat\n").unwrap();
        std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mode = crate::ModePolicy::for_id("read-only").unwrap();
        let mut runtime = Runtime::spawn(&codex, directory.path(), None, None, mode, None)
            .await
            .unwrap();
        // More than the pipe takes while the peer does not read yet.
        let long = json!({"id":"long","text":"x".repeat(4 << 20)});
        assert!(
            timeout(Duration::from_millis(50), runtime.write(&long))
                .await
                .is_err()
        );
        let short = json!({"id":"short"});
        runtime.write(&short).await.unwrap();
        assert!(runtime.read().await.unwrap() == long);
        assert!(runtime.read().await.unwrap() == short);
        runtime.shutdown().await.unwrap();
    }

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
