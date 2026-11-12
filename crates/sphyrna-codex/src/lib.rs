mod approval;
mod executable;
pub use executable::ExecutableSearch;
mod runtime;
mod runtime_job;
use async_trait::async_trait;
use runtime::Runtime;
pub use runtime_job::launcher as launch_runtime_job;
use serde_json::{Value, json};
use sphyrna_contracts::{
    FileChange, ItemKind, ModelInfo, ProviderAvailability, WorkItem, WorkStatus,
};
use sphyrna_provider::{
    Provider, ProviderControl, ProviderDescriptor, StartRequest,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    process::Command,
    sync::mpsc,
    time::{self, Instant},
};

#[derive(Clone)]
pub struct CodexProvider {
    executable: Arc<Mutex<ExecutableSelection>>,
    search: Option<ExecutableSearch>,
    pub trace_dir: Option<PathBuf>,
}
#[derive(Clone, Default)]
struct ExecutableSelection {
    generation: u64,
    path: Option<PathBuf>,
}
impl CodexProvider {
    pub fn installed(search: ExecutableSearch) -> Self {
        Self {
            executable: Arc::new(Mutex::new(ExecutableSelection::default())),
            search: Some(search),
            trace_dir: None,
        }
    }
    pub fn new(executable: PathBuf) -> Self {
        Self {
            executable: Arc::new(Mutex::new(ExecutableSelection {
                generation: 0,
                path: Some(executable),
            })),
            search: None,
            trace_dir: None,
        }
    }
}

async fn version(executable: &Path) -> Result<String, String> {
    let output = time::timeout(
        Duration::from_secs(10),
        Command::new(executable)
            .arg("--version")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "Codex version check timed out".to_string())?
    .map_err(|e| format!("Codex is not available: {e}. Install Codex and retry setup."))?;
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || value != "codex-cli 0.167.0" {
        return Err(format!(
            "Unsupported Codex protocol: {value}. This build supports 0.167.0; retry with that installed version."
        ));
    }
    Ok(value)
}
fn policy(config: &Value) -> Result<(), String> {
    let c = &config["config"];
    if c["approval_policy"] != "on-request"
        || c["approvals_reviewer"] != "user"
        || c["sandbox_mode"] != "workspace-write"
    {
        return Err("Codex policy conflict: workspace-write, on-request and user-directed approvals are required. Managed constraints were not changed.".into());
    }
    Ok(())
}
fn str_field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Codex protocol: missing {key}"))
}

#[async_trait]
impl Provider for CodexProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        let mut bound = self.clone();
        bound.executable = Arc::new(Mutex::new(self.executable.lock().unwrap().clone()));
        Arc::new(bound)
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "workspace-write · on-request · user approvals".into(),
        }
    }
    async fn inspect(&self, workspace: PathBuf) -> Result<ProviderAvailability, String> {
        let (generation, executable) = {
            let mut selected = self.executable.lock().unwrap();
            selected.generation = selected
                .generation
                .checked_add(1)
                .ok_or("Codex setup generation exhausted")?;
            let executable = if let Some(search) = &self.search {
                // Invalidate before discovery: even a missing CLI supersedes older work.
                selected.path = None;
                search.resolve()?
            } else {
                selected
                    .path
                    .clone()
                    .ok_or("Codex executable is unavailable")?
            };
            (selected.generation, executable)
        };
        let version = version(&executable).await?;
        let mut runtime = Runtime::spawn(&executable, &workspace, self.trace_dir.clone()).await?;
        let result = async {
            runtime.initialize().await?;
            let account = runtime
                .rpc(
                    "sphyrna:account",
                    "account/read",
                    json!({"refreshToken":false}),
                )
                .await?;
            if account.get("account").is_none_or(Value::is_null) {
                return Err(
                    "Codex is not signed in. Sign in with the Codex CLI, then retry setup.".into(),
                );
            }
            policy(
                &runtime
                    .rpc(
                        "sphyrna:config",
                        "config/read",
                        json!({"includeLayers":false}),
                    )
                    .await?,
            )?;
            let mut models = vec![];
            let mut cursor = Value::Null;
            for page in 0..4 {
                let list = runtime
                    .rpc(
                        &format!("sphyrna:models:{page}"),
                        "model/list",
                        json!({"limit":100,"cursor":cursor}),
                    )
                    .await?;
                for m in list["data"]
                    .as_array()
                    .ok_or("Codex model catalog is invalid")?
                {
                    if m["hidden"] == true {
                        continue;
                    }
                    models.push(ModelInfo {
                        id: str_field(m, "model")?.into(),
                        label: str_field(m, "displayName")?.into(),
                        efforts: m["supportedReasoningEfforts"]
                            .as_array()
                            .ok_or("Codex efforts are invalid")?
                            .iter()
                            .map(|e| str_field(e, "reasoningEffort").map(String::from))
                            .collect::<Result<_, _>>()?,
                        default_effort: str_field(m, "defaultReasoningEffort")?.into(),
                        is_default: m["isDefault"] == true,
                    });
                }
                cursor = list["nextCursor"].clone();
                if cursor.is_null() {
                    break;
                }
            }
            if !cursor.is_null() || models.is_empty() {
                return Err("Codex returned an unavailable or oversized model catalog".into());
            }
            Ok(ProviderAvailability {
                executable: executable.to_string_lossy().into(),
                version,
                models,
            })
        }
        .await;
        runtime.shutdown().await?;
        if result.is_ok() {
            let mut selected = self.executable.lock().unwrap();
            // Cleanup may finish after a newer inspection. Only its own generation
            // can select an executable; an old success cannot undo a newer failure.
            if selected.generation == generation {
                selected.path = Some(executable);
            }
        }
        result
    }
    async fn run(
        &self,
        request: StartRequest,
        mut controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        let executable = self
            .executable
            .lock()
            .unwrap()
            .path
            .clone()
            .ok_or("Check Codex setup before starting work")?;
        version(&executable).await?;
        let mut runtime =
            Runtime::spawn(&executable, &request.workspace, self.trace_dir.clone()).await?;
        let mut terminal = None;
        let result=async {
            let ((thread_id,turn_id),mut stopping) = {
            let prepare=async {
                runtime.initialize().await?;
                let thread=runtime.rpc("sphyrna:thread","thread/start",json!({"cwd":request.workspace,"model":request.model_selection.model,"sandbox":"workspace-write","approvalPolicy":"on-request","approvalsReviewer":"user","ephemeral":true,"config":{"model_reasoning_effort":request.model_selection.effort,"sandbox_workspace_write":{"writable_roots":[],"network_access":false}}})).await?;
                if thread["approvalPolicy"]!="on-request" || thread["approvalsReviewer"]!="user" || thread["sandbox"]["type"]!="workspaceWrite" || thread["sandbox"]["networkAccess"]!=false || thread["model"]!=request.model_selection.model || thread["cwd"].as_str()!=request.workspace.to_str() || !thread["sandbox"]["writableRoots"].as_array().is_some_and(Vec::is_empty) {
                    return Err("Codex did not enforce the selected model and workspace-write/on-request/user policy".into());
                }
                let thread_id=str_field(&thread["thread"],"id")?.to_string();
                let turn=runtime.rpc("sphyrna:turn","turn/start",json!({"threadId":thread_id,"cwd":request.workspace,"model":request.model_selection.model,"effort":request.model_selection.effort,"approvalPolicy":"on-request","approvalsReviewer":"user","sandboxPolicy":thread["sandbox"],"input":[{"type":"text","text":request.text,"text_elements":[]}]})).await?;
                Ok::<_,String>((thread_id,str_field(&turn["turn"],"id")?.to_string()))
            };
            tokio::pin!(prepare);
            let mut stopping=false;let mut startup_stop=None;
            let (thread_id,turn_id)=loop {
                tokio::select! {
                    biased;
                    _=time::sleep_until(startup_stop.unwrap_or_else(||Instant::now()+Duration::from_secs(3600))),if startup_stop.is_some()=>return Err("Codex startup did not settle within the Stop deadline".into()),
                    control=controls.recv()=>match control {
                        Some(ProviderControl::Shutdown)|None=>return Ok(()),
                        Some(ProviderControl::Interrupt)=>{stopping=true;startup_stop.get_or_insert(Instant::now()+Duration::from_secs(5));},
                        Some(ProviderControl::Answer{..})=>return Err("Codex approval response before a live Turn".into()),
                    },
                    result=&mut prepare=>break result?,
                }
            };
            ((thread_id,turn_id),stopping)
            };
            let mut approvals:HashMap<String,approval::Approval>=HashMap::new();
            let mut items:HashMap<String,(ItemKind,String,Option<WorkItem>)>=HashMap::new();
            let mut control_error=None;let mut stop_deadline=None;
            let mut monitor=time::interval(Duration::from_millis(200));
            let mut stop_queued=stopping;
            loop {
                if stop_queued {
                    stop_queued=false;stop_deadline=Some(Instant::now()+Duration::from_secs(5));approvals.clear();
                    if let Err(error)=runtime.write(&json!({"id":"sphyrna:interrupt","method":"turn/interrupt","params":{"threadId":thread_id,"turnId":turn_id}})).await {control_error=Some(error);}
                }
                let message=if let Some(message)=runtime.early.pop_front(){message}else{
                    tokio::select! {
                        biased;
                        _=time::sleep_until(stop_deadline.unwrap_or_else(||Instant::now()+Duration::from_secs(3600))),if stop_deadline.is_some()=>return Err(format!("Codex did not settle within the control deadline{}",control_error.as_ref().map(|e|format!(": {e}")).unwrap_or_default())),
                        control=controls.recv()=>{
                            match control {
                                Some(ProviderControl::Shutdown)|None=>return Ok(()),
                                Some(ProviderControl::Interrupt)=>{if !stopping {stopping=true;stop_queued=true;}},
                                Some(ProviderControl::Answer{reference,option_id,permit})=>{
                                    if !stopping && permit.is_live() && let Some(approval)=approvals.remove(&reference) {
                                            let response=approval.choices.iter().find(|(id,_)|id==&option_id).ok_or("Invalid Codex approval choice")?.1.clone();
                                            runtime.write(&json!({"id":approval.id,"result":response})).await?;
                                            let _=events.send(ProviderEvent::ResponseSubmitted{reference:reference.clone()});
                                            // Keep correlation until serverRequest/resolved, never re-send.
                                            approvals.insert(reference,approval::Approval{id:approval.id,choices:vec![]});
                                    }
                                }
                            }
                            continue;
                        },
                        message=runtime.read()=>match message {Ok(message)=>message,Err(error)=>return Err(match &control_error {Some(context)=>format!("{error}; {context}"),None=>error})},
                        _=monitor.tick()=>{if runtime.observe_children() {stop_deadline.get_or_insert(Instant::now()+Duration::from_secs(1));} continue;},
                    }
                };
                runtime.observe_children();
                let method=message.get("method").and_then(Value::as_str);
                let p=&message["params"];
                if let Some(method)=method {
                    if let Some(thread)=p.get("threadId").and_then(Value::as_str) && thread!=thread_id {return Err("Codex event belongs to another thread".into());}
                    if let Some(turn)=p.get("turnId").and_then(Value::as_str) && turn!=turn_id {return Err("Codex event belongs to another Turn".into());}
                    if let Some(id)=message.get("id") {
                        if !id.is_string() && !id.is_number(){return Err("Codex request id must be numeric or string".into());}
                        match approval::normalize(method,id.clone(),p) {
                            Ok((approval,mut event))=>{
                                if stopping {continue;}
                                // A file-change approval names the files its Item already reported.
                                if method=="item/fileChange/requestApproval"
                                    && let ProviderEvent::Approval{subject,item_reference,..}=&mut event
                                    && let Some(paths)=items.get(item_reference.as_str()).and_then(|item|item.2.as_ref()).map(|work|work.changes.iter().map(|c|c.path.clone()).collect::<Vec<_>>().join("\n")).filter(|paths|!paths.is_empty())
                                {*subject=paths;}
                                let key=serde_json::to_string(id).unwrap();
                                if approvals.contains_key(&key){return Err("Codex reused a live request id".into());}
                                approvals.insert(key,approval);let _=events.send(event);
                            },
                            Err(error)=>{let _=runtime.write(&json!({"id":id,"error":{"code":-32601,"message":error}})).await;return Err(error);},
                        }
                        continue;
                    }
                    match method {
                        "serverRequest/resolved"=>{
                            let reference=serde_json::to_string(&p["requestId"]).unwrap();
                            if approvals.remove(&reference).is_some(){let _=events.send(ProviderEvent::RequestResolved{reference});}
                        },
                        "item/agentMessage/delta"|"item/reasoning/summaryTextDelta"|"item/reasoning/textDelta"=>{
                            let reference=str_field(p,"itemId")?.to_string();let text=str_field(p,"delta")?.to_string();
                            let kind=if method=="item/agentMessage/delta"{ItemKind::AssistantMessage}else{ItemKind::Reasoning};
                            let item=items.entry(reference.clone()).or_insert((kind,String::new(),None));item.1.push_str(&text);
                            let _=events.send(ProviderEvent::ItemDelta{reference,item_kind:kind,text});
                        },
                        "item/commandExecution/outputDelta"=>{
                            let reference=str_field(p,"itemId")?.to_string();let delta=str_field(p,"delta")?;
                            let item=items.entry(reference.clone()).or_insert((ItemKind::CommandExecution,String::new(),Some(WorkItem{title:"Command".into(),status:WorkStatus::Running,output:String::new(),changes:vec![]})));
                            if let Some(work)=&mut item.2 {work.output.push_str(delta);if work.output.len()>runtime::FRAME_LIMIT {return Err("Codex command output exceeds 8 MiB".into());}}
                            let _=events.send(ProviderEvent::OutputDelta{reference,text:delta.to_string()});
                        },
                        "item/started"|"item/completed"=>{
                            let native=&p["item"];let reference=str_field(native,"id")?.to_string();
                            if let Some((kind,text,work))=normalize_item(native,items.get(&reference))? {
                                items.insert(reference.clone(),(kind,text.clone(),work.clone()));let _=events.send(ProviderEvent::ItemUpdated{completed:method=="item/completed",reference,item_kind:kind,text,work});
                            }
                        },
                        "turn/completed"=>{
                            let turn=&p["turn"];if str_field(turn,"id")?!=turn_id{return Err("Codex terminal belongs to another Turn".into());}
                            if let Some(final_items)=turn["items"].as_array(){for item in final_items {let reference=str_field(item,"id")?.to_string();if let Some((kind,text,work))=normalize_item(item,items.get(&reference))?{let _=events.send(ProviderEvent::ItemUpdated{completed:terminal_item_completed(item),reference,item_kind:kind,text,work});}}}
                            let outcome=match str_field(turn,"status")?{"completed"=>Outcome::Completed,"interrupted"=>Outcome::Interrupted,"failed"=>Outcome::Failed{message:turn["error"]["message"].as_str().unwrap_or("Codex Turn failed").into()},other=>return Err(format!("Codex terminal has nonterminal status {other}"))};
                            terminal=Some(outcome);return Ok(());
                        },
                        "error" if p["willRetry"]==false=>{control_error=Some(p["error"]["message"].as_str().unwrap_or("Codex reported a fatal error").into());stop_deadline.get_or_insert(Instant::now()+Duration::from_secs(5));},
                        _=>{},
                    }
                } else if message.get("id").is_some() && message.get("error").is_some() {
                    control_error=Some(format!("Codex control response: {}",message["error"]));stop_deadline.get_or_insert(Instant::now()+Duration::from_secs(5));
                }
            }
        }.await;
        runtime.shutdown().await?;
        result?;
        if let Some(outcome) = terminal {
            let _ = events.send(ProviderEvent::Terminal { outcome });
        }
        Ok(())
    }
}

// A terminal Turn includes its current Items, which can still be in progress.
// Messages retain the full terminal-payload fallback; native command/file work
// needs its own terminal status. False also lets the engine reject a stale
// unfinished update to an Item it already completed.
fn terminal_item_completed(native: &Value) -> bool {
    match native["type"].as_str() {
        Some("commandExecution" | "fileChange") => matches!(
            native["status"].as_str(),
            Some("completed" | "failed" | "declined")
        ),
        _ => true,
    }
}

fn normalize_item(
    native: &Value,
    prior: Option<&(ItemKind, String, Option<WorkItem>)>,
) -> Result<Option<(ItemKind, String, Option<WorkItem>)>, String> {
    let kind = str_field(native, "type")?;
    let status = match native["status"].as_str().unwrap_or("inProgress") {
        "completed" if native["exitCode"].as_i64().is_some_and(|code| code != 0) => {
            WorkStatus::Failed
        }
        "completed" => WorkStatus::Succeeded,
        "failed" => WorkStatus::Failed,
        "declined" => WorkStatus::Declined,
        "interrupted" => WorkStatus::Interrupted,
        _ => WorkStatus::Running,
    };
    let text = |key: &str| native[key].as_str().unwrap_or("").to_string();
    Ok(match kind {
        "userMessage" => None,
        "agentMessage" => Some((ItemKind::AssistantMessage, text("text"), None)),
        "reasoning" => Some((
            ItemKind::Reasoning,
            native["summary"]
                .as_array()
                .or_else(|| native["content"].as_array())
                .map(|xs| {
                    xs.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default(),
            None,
        )),
        "commandExecution" => Some((
            ItemKind::CommandExecution,
            String::new(),
            Some(WorkItem {
                title: text("command"),
                status,
                output: native["aggregatedOutput"]
                    .as_str()
                    .map(String::from)
                    .or_else(|| prior.and_then(|p| p.2.as_ref()).map(|w| w.output.clone()))
                    .unwrap_or_default(),
                changes: vec![],
            }),
        )),
        "fileChange" => Some((
            ItemKind::FileChange,
            String::new(),
            Some(WorkItem {
                title: "Provider-reported file changes".into(),
                status,
                output: String::new(),
                changes: native["changes"]
                    .as_array()
                    .ok_or("Codex file changes are invalid")?
                    .iter()
                    .map(|c| {
                        Ok(FileChange {
                            path: str_field(c, "path")?.into(),
                            change: c["kind"]["type"].as_str().unwrap_or("update").into(),
                            diff: c["diff"].as_str().unwrap_or("").into(),
                        })
                    })
                    .collect::<Result<_, String>>()?,
            }),
        )),
        "functionCallOutput" => Some((
            ItemKind::Tool,
            String::new(),
            Some(WorkItem {
                title: text("name"),
                status: WorkStatus::Succeeded,
                output: native["output"].to_string(),
                changes: vec![],
            }),
        )),
        "mcpToolCall" | "dynamicToolCall" | "collabAgentToolCall" | "subAgentActivity" | "plan" => {
            return Err(format!("Unsupported Codex capability: {kind}"));
        }
        _ => Some((ItemKind::Notice, format!("Codex activity: {kind}"), None)),
    })
}
