mod approval;
mod attached_input;
mod executable;
mod mcp_approval;
#[cfg(feature = "measure")]
mod measurement;
mod question;
pub use executable::ExecutableSearch;
mod compatibility;
mod runtime;
mod steering;
mod title;
mod title_configuration;
mod tool_activity;
mod turn_progress;
use async_trait::async_trait;
use runtime::{Runtime, TraceOutput};
use serde_json::{Value, json};
use sphyrna_contracts::{
    FileChange, InteractionMode, ItemKind, ModelInfo, ProviderAvailability, WorkItem,
    WorkModeCatalog, WorkModeInfo, WorkModes, WorkStatus,
};
use sphyrna_provider::{
    Provider, ProviderControl, ProviderDescriptor, ProviderVersion, RuntimeRegistry, StartRequest,
    protocol::{Outcome, ProviderEvent},
};
use sphyrna_runtime as runtime_job;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    sync::mpsc,
    time::{self, Instant},
};

#[derive(Clone)]
pub struct CodexProvider {
    executable: Arc<Mutex<ExecutableSelection>>,
    search: Option<ExecutableSearch>,
    home: Option<PathBuf>,
    prepared_version: Arc<Mutex<Option<Result<String, String>>>>,
    pub trace_dir: Option<PathBuf>,
    trace_append: Arc<Mutex<()>>,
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
            home: None,
            prepared_version: Arc::new(Mutex::new(None)),
            trace_dir: None,
            trace_append: Arc::new(Mutex::new(())),
        }
    }
    pub fn new(executable: PathBuf) -> Self {
        Self {
            executable: Arc::new(Mutex::new(ExecutableSelection {
                generation: 0,
                path: Some(executable),
            })),
            search: None,
            home: None,
            prepared_version: Arc::new(Mutex::new(None)),
            trace_dir: None,
            trace_append: Arc::new(Mutex::new(())),
        }
    }
    /// Select a native Codex config directory for this instance. Pass an absolute, canonical path.
    pub fn with_home(mut self, home: PathBuf) -> Self {
        self.home = Some(home);
        let selection = self.executable.lock().unwrap().clone();
        self.executable = Arc::new(Mutex::new(selection));
        self.prepared_version = Arc::new(Mutex::new(None));
        self
    }

    fn trace_output(&self) -> Option<TraceOutput> {
        self.trace_dir
            .clone()
            .map(|directory| TraceOutput::new(directory, self.trace_append.clone()))
    }

    fn home_environment(&self) -> Option<(&'static str, &Path)> {
        self.home.as_deref().map(|home| ("CODEX_HOME", home))
    }

    async fn resolve_executable(&self) -> Result<PathBuf, String> {
        let selected = self.executable.lock().unwrap().path.clone();
        match selected {
            Some(path) if path.is_file() => Ok(path),
            _ => {
                self.search
                    .as_ref()
                    .ok_or("Codex is not available. Install Codex and retry.")?
                    .resolve()
                    .await
            }
        }
    }
}

fn parse_version(success: bool, stdout: &[u8]) -> Result<String, String> {
    let value = String::from_utf8_lossy(stdout).trim().to_string();
    if !success || value.is_empty() {
        return Err(format!("Could not determine Codex version: {value}"));
    }
    Ok(value)
}

async fn version(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
    home_environment: Option<(&str, &Path)>,
) -> Result<String, String> {
    const MAX_VERSION_BYTES: u64 = 64 * 1024;
    let (mut job, input, output) =
        runtime_job::Job::spawn_version(executable, workspace, registry, home_environment)
            .await
            .map_err(|error| format!("Could not start owned Codex version check: {error}"))?;
    drop(input);
    let result = time::timeout(Duration::from_secs(10), async {
        let mut bytes = Vec::new();
        output
            .take(MAX_VERSION_BYTES + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|error| format!("Could not read Codex version: {error}"))?;
        if bytes.len() as u64 > MAX_VERSION_BYTES {
            return Err("Codex version output exceeds 64 KiB".into());
        }
        let status = job.version_status()?;
        if let Some(error) = status.error {
            return Err(format!(
                "Codex is not available: {error}. Install Codex and retry setup."
            ));
        }
        parse_version(status.success, &bytes)
    })
    .await
    .map_err(|_| "Codex version check timed out".to_string())
    .and_then(|result| result);
    let cleanup = job
        .cleanup()
        .map_err(|error| format!("Could not clean up Codex version check: {error}"));
    let version = result.map_err(|error| runtime_job::with_cleanup_error(error, &cleanup))?;
    cleanup.map(|()| version)
}
#[derive(Clone, Copy)]
struct ModePolicy {
    sandbox: &'static str,
    approval: &'static str,
    wire_type: &'static str,
}
impl ModePolicy {
    fn for_id(id: &str) -> Result<Self, String> {
        match id {
            "read-only" => Ok(Self {
                sandbox: "read-only",
                approval: "on-request",
                wire_type: "readOnly",
            }),
            "workspace-write" => Ok(Self {
                sandbox: "workspace-write",
                approval: "on-request",
                wire_type: "workspaceWrite",
            }),
            "full-access" => Ok(Self {
                sandbox: "danger-full-access",
                approval: "never",
                wire_type: "dangerFullAccess",
            }),
            _ => Err(format!("Unsupported Codex work mode: {id}")),
        }
    }
    fn verify_config(self, result: &Value) -> Result<(), String> {
        let c = &result["config"];
        if c["approval_policy"] != self.approval
            || c["approvals_reviewer"] != "user"
            || c["sandbox_mode"] != self.sandbox
        {
            return Err(format!(
                "Codex policy conflict: {} / {} / user approvals are required. Managed constraints were not changed.",
                self.sandbox, self.approval
            ));
        }
        Ok(())
    }
    fn verify_sandbox(self, sandbox: &Value) -> bool {
        sandbox["type"] == self.wire_type
            && match self.wire_type {
                "readOnly" => sandbox["networkAccess"] == false,
                "workspaceWrite" => {
                    sandbox["networkAccess"] == false
                        && sandbox["writableRoots"]
                            .as_array()
                            .is_some_and(Vec::is_empty)
                }
                "dangerFullAccess" => true,
                _ => false,
            }
    }
    fn verify_thread(self, thread: &Value, request: &StartRequest) -> Result<(), String> {
        if thread["approvalPolicy"] != self.approval
            || thread["approvalsReviewer"] != "user"
            || !self.verify_sandbox(&thread["sandbox"])
            || thread["model"] != request.model_selection.model
            || thread["cwd"].as_str() != request.workspace.to_str()
        {
            return Err(
                "Codex did not enforce the selected model, workspace and permission policy".into(),
            );
        }
        Ok(())
    }
}
fn default_modes() -> WorkModes {
    WorkModes {
        runtime_mode: "workspace-write".into(),
        interaction_mode: InteractionMode::Default,
    }
}
fn str_field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Codex protocol: missing {key}"))
}

#[async_trait]
impl Provider for CodexProvider {
    fn configuration_directory(&self, workspace: &std::path::Path) -> Option<PathBuf> {
        sphyrna_runtime::configuration_directory(
            self.home.as_deref(),
            "CODEX_HOME",
            ".codex",
            workspace,
        )
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        let mut bound = self.clone();
        bound.executable = Arc::new(Mutex::new(self.executable.lock().unwrap().clone()));
        bound.prepared_version = Arc::new(Mutex::new(None));
        Arc::new(bound)
    }
    async fn installation(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn sphyrna_provider::maintenance::ProviderInstallation>> {
        use sphyrna_runtime::provider_installation::{self, Cli};
        let executable = match &self.search {
            Some(search) => search.resolve().await.ok()?,
            None => self.resolve_executable().await.ok()?,
        };
        provider_installation::resolve(Cli::Codex, &executable, registry).await
    }

    fn classify_update_target(&self, version: &str) -> sphyrna_contracts::ProviderCompatibility {
        compatibility::classify(version)
    }

    fn refresh_installation(&self) {
        if self.search.is_some() {
            let mut selected = self.executable.lock().unwrap();
            selected.generation += 1;
            selected.path = None;
        }
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        let result = match self.resolve_executable().await {
            Ok(executable) => {
                self.executable.lock().unwrap().path = Some(executable.clone());
                version(&executable, &workspace, registry, self.home_environment()).await
            }
            Err(error) => Err(error),
        };
        *self.prepared_version.lock().unwrap() = Some(result.clone());
        result.map(|version| {
            Some(ProviderVersion {
                compatibility: compatibility::classify(&version),
                version,
            })
        })
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "workspace-write · on-request · user approvals".into(),
            capabilities: sphyrna_contracts::ProviderCapabilities {
                title_generation: Some(true),
                attachments: true,
                continuation: true,
                interrupt: true,
                approvals: true,
                questions: true,
                steering: true,
                ..Default::default()
            },
        }
    }
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            default_modes: default_modes(),
            runtime_modes: vec![
                WorkModeInfo {
                    id: "read-only".into(),
                    label: "Read only".into(),
                    description: "Inspect without workspace writes; request approval when needed."
                        .into(),
                    warning: false,
                },
                WorkModeInfo {
                    id: "workspace-write".into(),
                    label: "Accept edits".into(),
                    description: "Work in the workspace and ask when approval is needed.".into(),
                    warning: false,
                },
                WorkModeInfo {
                    id: "full-access".into(),
                    label: "Full access".into(),
                    description: "Work without approval prompts.".into(),
                    warning: true,
                },
            ],
            supports_plan: true,
            plan_runtime_label: None,
        })
    }
    async fn generate_title(
        &self,
        request: sphyrna_provider::title::TitleRequest,
    ) -> Result<String, String> {
        self.title(request).await
    }
    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        let Some(trace) = self.trace_output() else {
            return runtime_job::Job::reap(token);
        };
        runtime_job::Job::reap_with_observer(token, &mut |identity, signal, outcome| {
            let outcome = match outcome {
                runtime_job::SignalOutcome::Sent => "sent",
                runtime_job::SignalOutcome::AlreadyGone => "alreadyGone",
            };
            trace.record(json!({"direction":"recovery-signal","message":{
                "observerPid":std::process::id(), "pid":identity.pid,
                "uniqueId":identity.unique_id, "pidVersion":identity.pid_version,
                "coalition":identity.coalition, "signal":signal, "outcome":outcome
            }}));
        })
    }
    async fn inspect(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let (generation, executable) = {
            let mut selected = self.executable.lock().unwrap();
            selected.generation = selected
                .generation
                .checked_add(1)
                .ok_or("Codex setup generation exhausted")?;
            // Invalidate before discovery: even a missing CLI supersedes older work.
            if self.search.is_some() {
                selected.path = None;
            }
            (selected.generation, selected.path.clone())
        };
        let executable = match &self.search {
            Some(search) => search.resolve().await?,
            None => executable.ok_or("Codex executable is unavailable")?,
        };
        let version = version(
            &executable,
            &workspace,
            registry.clone(),
            self.home_environment(),
        )
        .await?;
        let compatibility = compatibility::classify(&version);
        if compatibility.refusal().is_some() {
            return Ok(ProviderAvailability {
                executable: executable.to_string_lossy().into(),
                title_unavailable_reason: None,
                version,
                compatibility,
                models: Vec::new(),
            });
        }
        let mut runtime = Runtime::spawn(
            &executable,
            &workspace,
            self.trace_output(),
            registry,
            "workspace-write",
            "on-request",
            self.home_environment(),
        )
        .await?;
        let result = async {
            runtime.initialize(false).await?;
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
            let config = runtime
                .rpc(
                    "sphyrna:config",
                    "config/read",
                    json!({"includeLayers":true}),
                )
                .await?;
            ModePolicy::for_id("workspace-write")?.verify_config(&config)?;
            let title_unavailable_reason =
                title_configuration::unavailable_reason(&config).map(str::to_owned);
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
                title_unavailable_reason,
                compatibility,
                version,
                models,
            })
        }
        .await;
        let cleanup = runtime.shutdown().await;
        let availability =
            result.map_err(|error| runtime_job::with_cleanup_error(error, &cleanup))?;
        cleanup?;
        let mut selected = self.executable.lock().unwrap();
        // Cleanup may finish after a newer inspection. Only its own generation
        // can select an executable; an old success cannot undo a newer failure.
        if selected.generation == generation {
            selected.path = Some(executable);
        }
        Ok(availability)
    }
    async fn run(
        &self,
        request: StartRequest,
        mut controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        let prepared = self.prepared_version.lock().unwrap().clone();
        let (executable, detected) = match prepared {
            Some(result) => {
                let detected = result?;
                let executable = self
                    .executable
                    .lock()
                    .unwrap()
                    .path
                    .clone()
                    .ok_or("Prepared Codex executable is unavailable")?;
                (executable, detected)
            }
            None => {
                let executable = self.resolve_executable().await?;
                let detected = version(
                    &executable,
                    &request.workspace,
                    request.runtime_registry.clone(),
                    self.home_environment(),
                )
                .await?;
                (executable, detected)
            }
        };
        events
            .send(ProviderEvent::VersionDetected {
                version: detected.clone(),
            })
            .map_err(|_| "Engine is unavailable".to_string())?;
        if let Some(message) = compatibility::classify(&detected).refusal() {
            return Err(message.into());
        }
        let modes = request.work_modes.clone().unwrap_or_else(default_modes);
        let selected_policy = ModePolicy::for_id(&modes.runtime_mode)?;
        let mut runtime = Runtime::spawn(
            &executable,
            &request.workspace,
            self.trace_output(),
            request.runtime_registry.clone(),
            selected_policy.sandbox,
            selected_policy.approval,
            self.home_environment(),
        )
        .await?;
        #[cfg(feature = "measure")]
        measurement::provider_spawned(runtime.pid(), &request.workspace);
        let mut terminal = None;
        let result=async {
            let ((thread_id,turn_id,turn_live,settings_confirmed,predecessor),mut stopping) = {
            let prepare=async {
                runtime.initialize(true).await?;
                let account=runtime.rpc("sphyrna:account","account/read",json!({"refreshToken":false})).await?;
                if account.get("account").is_none_or(Value::is_null) { return Err("Codex is not signed in. Sign in with the Codex CLI, then retry.".into()); }
                selected_policy.verify_config(&runtime.rpc("sphyrna:config","config/read",json!({"includeLayers":false})).await?)?;
                let mut params=json!({"cwd":request.workspace,"model":request.model_selection.model,"sandbox":selected_policy.sandbox,"approvalPolicy":selected_policy.approval,"approvalsReviewer":"user","config":{"model_reasoning_effort":request.model_selection.effort,"sandbox_workspace_write":{"writable_roots":[],"network_access":false}}});
                let method=if let Some(reference)=&request.conversation_reference {
                    params["threadId"]=json!(reference);
                    "thread/resume"
                } else {
                    params["ephemeral"]=json!(false);
                    "thread/start"
                };
                let thread=runtime.rpc("sphyrna:thread",method,params).await.map_err(|error| {
                    if method=="thread/resume" && error.contains("no rollout found for thread id") { "Provider conversation is no longer available. No replacement conversation was started.".to_string() } else { error }
                })?;
                selected_policy.verify_thread(&thread, &request)?;
                let thread_id=str_field(&thread["thread"],"id")?.to_string();
                if let Some(reference)=&request.conversation_reference {
                    if reference != &thread_id { return Err("Codex resumed a different conversation".into()); }
                } else {
                    if thread["thread"]["ephemeral"] != false { return Err("Codex did not confirm a durable conversation".into()); }
                    events.send(ProviderEvent::ConversationConfirmed { reference: thread_id.clone() }).map_err(|_| "Engine is unavailable".to_string())?;
                }
                // A matching resume response proves the mode already effective on this
                // exact thread; stale pre-turn notifications do not acknowledge this Turn.
                let interaction = match modes.interaction_mode { InteractionMode::Default => "default", InteractionMode::Plan => "plan" };
                let predecessor = request.conversation_reference.as_ref().and_then(|_| {
                    thread["thread"]["turns"].as_array()?.last()?["id"].as_str().map(str::to_owned)
                });
                let resumed_mode = &thread["collaborationMode"];
                let settings_confirmed = method == "thread/resume"
                    && resumed_mode["mode"] == interaction
                    && resumed_mode["settings"]["model"] == request.model_selection.model
                    && resumed_mode["settings"].get("reasoning_effort") == Some(&json!(request.model_selection.effort))
                    && thread.get("reasoningEffort") == Some(&json!(request.model_selection.effort));
                runtime.early.retain(|message| message["method"] != "thread/settings/updated");
                let turn=runtime.rpc("sphyrna:turn","turn/start",json!({"threadId":thread_id,"cwd":request.workspace,"model":request.model_selection.model,"effort":request.model_selection.effort,"approvalPolicy":selected_policy.approval,"approvalsReviewer":"user","sandboxPolicy":thread["sandbox"],"collaborationMode":{"mode":interaction,"settings":{"model":request.model_selection.model,"reasoning_effort":request.model_selection.effort}},"input":attached_input::codex_content(&request.text, &request.attachments)})).await?;
                Ok::<_,String>((thread_id,str_field(&turn["turn"],"id")?.to_string(),turn["turn"]["status"] == "inProgress",settings_confirmed,predecessor))
            };
            tokio::pin!(prepare);
            let mut stopping=false;let mut startup_stop=None;
            let (thread_id,turn_id,turn_live,settings_confirmed,predecessor)=loop {
                tokio::select! {
                    biased;
                    _=time::sleep_until(startup_stop.unwrap_or_else(||Instant::now()+Duration::from_secs(3600))),if startup_stop.is_some()=>return Err("Codex startup did not settle within the Stop deadline".into()),
                    control=controls.recv()=>match control {
                        Some(ProviderControl::Shutdown)|None=>return Ok(()),
                        Some(ProviderControl::Interrupt)=>{stopping=true;startup_stop.get_or_insert(Instant::now()+Duration::from_secs(5));},
                        Some(ProviderControl::Steer{command_id,..})=>steering::reject(&events,command_id,"Codex has no steerable Turn yet"),
                        Some(ProviderControl::Answer{..})=>return Err("Codex approval response before a live Turn".into()),
                        Some(ProviderControl::AnswerQuestion{..})=>return Err("Codex question response before a live Turn".into()),
                    },
                    result=&mut prepare=>break result?,
                }
            };
            ((thread_id,turn_id,turn_live,settings_confirmed,predecessor),stopping)
            };
            let mut state=RunState { usage: turn_progress::Usage::new(request.conversation_reference.is_none(), predecessor), settings_confirmed, thread_id, turn_id, turn_live, selected_policy, modes, selection: request.model_selection.clone(), workspace: request.workspace.clone(), approvals:HashMap::new(), questions:HashMap::new(), seen_question_ids:HashSet::new(), seen_approval_ids:HashSet::new(), items:HashMap::new(),control_error:None,stop_deadline:None };
            let mut monitor=time::interval(Duration::from_millis(200));
            let mut stop_queued=stopping;
            let mut pending_steer: Option<steering::PendingSteer> = None;
            let mut steering_ready = false;
            loop {
                if !steering_ready && !stopping && turn_live
                    && state.modes.interaction_mode == InteractionMode::Default
                    && state.settings_confirmed && runtime.early.is_empty()
                {
                    steering_ready = true;
                    let _ = events.send(ProviderEvent::SteeringReady);
                }
                if stop_queued {
                    stop_queued=false;state.stop_deadline=Some(Instant::now()+Duration::from_secs(5));state.approvals.clear();state.questions.clear();
                    if let Err(error)=runtime.write(&json!({"id":"sphyrna:interrupt","method":"turn/interrupt","params":{"threadId":state.thread_id,"turnId":state.turn_id}})).await {state.control_error=Some(error);}
                }
                let message=if let Some(message)=runtime.early.pop_front(){message}else{
                    tokio::select! {
                        biased;
                        _=time::sleep_until(state.stop_deadline.unwrap_or_else(||Instant::now()+Duration::from_secs(3600))),if state.stop_deadline.is_some()=>return Err(format!("Codex did not settle within the control deadline{}",state.control_error.as_ref().map(|e|format!(": {e}")).unwrap_or_default())),
                        _=time::sleep_until(pending_steer.as_ref().map_or_else(|| Instant::now() + Duration::from_secs(3600), steering::PendingSteer::deadline)),if pending_steer.is_some()=>{
                            pending_steer.take().expect("pending steer timer").expire(&events);
                            continue;
                        },
                        control=controls.recv()=>{
                            match control {
                                Some(ProviderControl::Shutdown)|None=>return Ok(()),
                                Some(ProviderControl::Interrupt)=>{if !stopping {stopping=true;stop_queued=true;}},
                                Some(ProviderControl::Steer{command_id,text,permit}) => {
                                    if !steering_ready || stopping || pending_steer.is_some() {
                                        steering::reject(&events, command_id, "Codex cannot steer this Turn now");
                                    } else {
                                        pending_steer = steering::send(&mut runtime, &events, &state.thread_id, &state.turn_id, command_id, text, permit).await?;
                                    }
                                },
                                Some(ProviderControl::Answer{reference,option_id,permit})=>{
                                    if !stopping && permit.is_live() && let Some(approval)=state.approvals.remove(&reference) {
                                            let response=approval.choices.iter().find(|(id,_)|id==&option_id).ok_or("Invalid Codex approval choice")?.1.clone();
                                            runtime.write(&json!({"id":approval.id,"result":response})).await?;
                                            let _=events.send(ProviderEvent::ResponseSubmitted{reference:reference.clone()});
                                            // Keep correlation until serverRequest/resolved, never re-send.
                                            state.approvals.insert(reference,approval::Approval{id:approval.id,choices:vec![]});
                                    }
                                }
                                Some(ProviderControl::AnswerQuestion{reference,answers,permit})=>{
                                    if !stopping && permit.is_live() && let Some(question)=state.questions.get_mut(&reference) && !question.submitted {
                                        let response=question.answer(&answers)?;
                                        // The permit may be revoked while the control is queued. Once
                                        // writing starts it cannot be recalled; failure is uncertain.
                                        if permit.is_live() {
                                            runtime.write(&json!({"id":question.id,"result":response})).await?;
                                            question.submitted=true;
                                            let _=events.send(ProviderEvent::ResponseSubmitted{reference});
                                        }
                                    }
                                },
                            }
                            continue;
                        },
                        message=runtime.read()=>match message {Ok(message)=>message,Err(error)=>return Err(match &state.control_error {Some(context)=>format!("{error}; {context}"),None=>error})},
                        _=monitor.tick()=>{if runtime.root_exited() {state.stop_deadline.get_or_insert(Instant::now()+Duration::from_secs(1));} continue;},
                    }
                };
                if steering::handle_response(&message, &state.turn_id, &mut pending_steer, &events) {
                    continue;
                }
                if let Some(outcome)=state.handle(&mut runtime, &events, message, stopping).await? {
                    let usage = matches!(outcome, Outcome::Completed).then(|| state.usage.final_usage()).flatten();
                    terminal=Some((outcome, usage));
                    return Ok(());
                }
            }
        }.await;
        let result = match result {
            Err(message) => match runtime.failure_detail().await {
                Some(detail) => {
                    terminal = Some((
                        Outcome::Failed {
                            message,
                            detail: Some(detail),
                        },
                        None,
                    ));
                    Ok(())
                }
                None => Err(message),
            },
            ok => ok,
        };
        let cleanup = runtime.shutdown().await;
        result.map_err(|error| runtime_job::with_cleanup_error(error, &cleanup))?;
        match (&mut terminal, cleanup) {
            // A reported failure keeps its message and detail; the cleanup failure joins it.
            (Some((Outcome::Failed { message, .. }, _)), cleanup @ Err(_)) => {
                *message = runtime_job::with_cleanup_error(std::mem::take(message), &cleanup);
            }
            (_, cleanup) => cleanup?,
        }
        if let Some((outcome, usage)) = terminal {
            if let Some(usage) = usage {
                let _ = events.send(ProviderEvent::UsageFinalized { usage });
            }
            let _ = events.send(ProviderEvent::Terminal { outcome });
        }
        Ok(())
    }
}

struct RunState {
    usage: turn_progress::Usage,
    settings_confirmed: bool,
    thread_id: String,
    turn_id: String,
    turn_live: bool,
    selected_policy: ModePolicy,
    modes: WorkModes,
    selection: sphyrna_contracts::ModelSelection,
    workspace: PathBuf,
    approvals: HashMap<String, approval::Approval>,
    questions: HashMap<String, question::Request>,
    seen_question_ids: HashSet<String>,
    seen_approval_ids: HashSet<String>,
    items: HashMap<String, ItemProjection>,
    control_error: Option<String>,
    stop_deadline: Option<Instant>,
}
impl RunState {
    async fn handle_mcp_request(
        &mut self,
        runtime: &mut Runtime,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        id: &Value,
        params: &Value,
        stopping: bool,
    ) -> Result<(), String> {
        if !id.is_string() && id.as_i64().is_none() {
            return if stopping {
                Ok(())
            } else {
                Err("Codex request id must be an integer or string".into())
            };
        }
        let key = serde_json::to_string(id).unwrap();
        if self.seen_question_ids.contains(&key) || !self.seen_approval_ids.insert(key.clone()) {
            return if stopping {
                Ok(())
            } else {
                Err("Codex reused an MCP request id that cannot be safely correlated".into())
            };
        }
        let approval = if stopping {
            Err("The Turn is stopping".into())
        } else if !self.turn_live
            || params["threadId"].as_str() != Some(self.thread_id.as_str())
            || params["turnId"].as_str() != Some(self.turn_id.as_str())
        {
            Err("The request has no matching live Turn".into())
        } else {
            approval::normalize(mcp_approval::METHOD, id.clone(), params)
        };
        match approval {
            Ok((approval, event)) => {
                self.approvals.insert(key, approval);
                let _ = events.send(event);
            }
            Err(reason) => {
                if let Err(error) = runtime
                    .write(&json!({"id":id,"result":{"action":"decline"}}))
                    .await
                {
                    // Stop may have already closed stdin while a terminal frame is still queued.
                    if stopping {
                        self.control_error.get_or_insert(error);
                        return Ok(());
                    }
                    return Err(error);
                }
                let _ = events.send(ProviderEvent::ItemUpdated {
                    completed: true,
                    reference: format!("mcp-declined:{key}"),
                    item_kind: ItemKind::Notice,
                    text: format!("Codex declined an MCP request. {reason}."),
                    work: None,
                });
            }
        }
        Ok(())
    }

    async fn handle(
        &mut self,
        runtime: &mut Runtime,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        message: Value,
        stopping: bool,
    ) -> Result<Option<Outcome>, String> {
        let method = message.get("method").and_then(Value::as_str);
        let p = &message["params"];
        if let (Some(mcp_approval::METHOD), Some(id)) = (method, message.get("id")) {
            self.handle_mcp_request(runtime, events, id, p, stopping)
                .await?;
            return Ok(None);
        }
        let Self {
            usage,
            settings_confirmed,
            thread_id,
            turn_id,
            turn_live,
            selected_policy,
            modes,
            selection,
            workspace,
            approvals,
            questions,
            seen_question_ids,
            seen_approval_ids,
            items,
            control_error,
            stop_deadline,
        } = self;
        if let Some(method) = method {
            if message.get("id").is_none()
                && matches!(method, "thread/tokenUsage/updated" | "turn/plan/updated")
            {
                if p["threadId"].as_str() == Some(thread_id.as_str())
                    && let Some(reported_turn) = p["turnId"].as_str()
                {
                    match method {
                        "thread/tokenUsage/updated" if reported_turn == turn_id => {
                            let _ = events.send(usage.current(&p["tokenUsage"]));
                        }
                        "thread/tokenUsage/updated" => {
                            usage.preceding(reported_turn, &p["tokenUsage"])
                        }
                        _ if reported_turn == turn_id => {
                            if let Some(tasks) = turn_progress::tasks(p) {
                                let _ = events.send(ProviderEvent::TasksUpdated { tasks });
                            }
                        }
                        _ => (),
                    }
                }
                return Ok(None);
            }
            // Resume may emit telemetry for the conversation's previous Turn.
            // Only messages that can affect this Turn need Turn correlation;
            // every blocking request still goes through the checks below.
            if message.get("id").is_none()
                && !matches!(
                    method,
                    "thread/settings/updated"
                        | "serverRequest/resolved"
                        | "item/plan/delta"
                        | "item/agentMessage/delta"
                        | "item/reasoning/summaryTextDelta"
                        | "item/reasoning/textDelta"
                        | "item/commandExecution/outputDelta"
                        | "item/started"
                        | "item/completed"
                        | "turn/completed"
                        | "error"
                )
            {
                return Ok(None);
            }
            // Another thread, such as one of Codex's own subagents, does not
            // belong to this Turn. As in T3 Code, its notifications are ignored
            // and its blocking requests are refused, and the Turn goes on.
            if let Some(thread) = p.get("threadId").and_then(Value::as_str)
                && thread != thread_id
            {
                if let Some(id) = message.get("id") {
                    let error = "The request belongs to another Codex thread";
                    runtime
                        .write(&json!({"id":id,"error":{"code":-32600,"message":error}}))
                        .await?;
                }
                return Ok(None);
            }
            if let Some(turn) = p.get("turnId").and_then(Value::as_str)
                && turn != turn_id
            {
                return Err("Codex event belongs to another Turn".into());
            }
            if let Some(id) = message.get("id") {
                if !id.is_string() && id.as_i64().is_none() {
                    return Err("Codex request id must be an integer or string".into());
                }
                let key = serde_json::to_string(id).unwrap();
                if method == "item/tool/requestUserInput" {
                    if stopping {
                        return Ok(None);
                    }
                    if !*turn_live {
                        let error = "Codex question arrived without a confirmed live Turn";
                        let _ = runtime
                            .write(&json!({"id":id,"error":{"code":-32600,"message":error}}))
                            .await;
                        return Err(error.into());
                    }
                    if p.get("isBlocking") == Some(&Value::Bool(false))
                        && p.get("threadId").and_then(Value::as_str) == Some(thread_id.as_str())
                        && p.get("turnId").and_then(Value::as_str) == Some(turn_id.as_str())
                        && let Some(item_id) = p
                            .get("itemId")
                            .and_then(Value::as_str)
                            .filter(|id| !id.trim().is_empty())
                    {
                        if seen_question_ids.contains(&key)
                            || seen_approval_ids.contains(&key)
                            || approvals.contains_key(&key)
                        {
                            return Err(
                                "Codex reused a request id that cannot be safely correlated".into(),
                            );
                        }
                        seen_question_ids.insert(key);
                        runtime.write(&json!({"id":id,"error":{"code":-32600,"message":"Unsupported Codex nonblocking question"}})).await?;
                        let _ = events.send(ProviderEvent::ItemUpdated {
                            completed: true,
                            reference: item_id.into(),
                            item_kind: ItemKind::Notice,
                            text: "Codex requested nonblocking input, which is not supported."
                                .into(),
                            work: None,
                        });
                        return Ok(None);
                    }
                    let result = if seen_question_ids.contains(&key)
                        || seen_approval_ids.contains(&key)
                        || approvals.contains_key(&key)
                    {
                        Err("Codex reused a request id that cannot be safely correlated".into())
                    } else {
                        question::normalize(id.clone(), p, thread_id, turn_id)
                    };
                    match result {
                        Ok((reference, question, event)) => {
                            seen_question_ids.insert(key);
                            questions.insert(reference, question);
                            let _ = events.send(event);
                        }
                        Err(error) => {
                            let _ = runtime
                                .write(&json!({"id":id,"error":{"code":-32600,"message":error}}))
                                .await;
                            return Err(error);
                        }
                    }
                    return Ok(None);
                }
                match approval::normalize(method, id.clone(), p) {
                    Ok((approval, mut event)) => {
                        if stopping {
                            return Ok(None);
                        }
                        if seen_question_ids.contains(&key)
                            || !seen_approval_ids.insert(key.clone())
                        {
                            return Err("Codex reused an approval request id".into());
                        }
                        // A file-change approval names the files its Item already reported.
                        if method == "item/fileChange/requestApproval"
                            && let ProviderEvent::Approval {
                                subject,
                                item_reference,
                                ..
                            } = &mut event
                            && let Some(paths) = items
                                .get(item_reference.as_str())
                                .and_then(|item| item.2.as_ref())
                                .map(|work| {
                                    work.changes
                                        .iter()
                                        .map(|c| c.path.clone())
                                        .collect::<Vec<_>>()
                                        .join("\n")
                                })
                                .filter(|paths| !paths.is_empty())
                        {
                            *subject = paths;
                        }
                        approvals.insert(key, approval);
                        let _ = events.send(event);
                    }
                    Err(error) => {
                        let _ = runtime
                            .write(&json!({"id":id,"error":{"code":-32601,"message":error}}))
                            .await;
                        return Err(error);
                    }
                }
                return Ok(None);
            }
            match method {
                "thread/settings/updated" => {
                    if p["threadId"].as_str() != Some(thread_id.as_str()) {
                        return Err("Codex settings update has no matching thread".into());
                    }
                    let settings = &p["threadSettings"];
                    let interaction = match modes.interaction_mode {
                        InteractionMode::Default => "default",
                        InteractionMode::Plan => "plan",
                    };
                    if settings["collaborationMode"]["mode"] != interaction
                        || settings["collaborationMode"]["settings"]["model"] != selection.model
                        || settings["collaborationMode"]["settings"]["reasoning_effort"]
                            != json!(selection.effort)
                        || settings["model"] != selection.model
                        || settings["effort"] != json!(selection.effort)
                        || settings["approvalPolicy"] != selected_policy.approval
                        || settings["approvalsReviewer"] != "user"
                        || !selected_policy.verify_sandbox(&settings["sandboxPolicy"])
                        || settings["cwd"].as_str() != workspace.to_str()
                    {
                        return Err(
                            "Codex reported a different effective work mode, model or workspace"
                                .into(),
                        );
                    }
                    *settings_confirmed = true;
                }
                "serverRequest/resolved" => {
                    let native_id = &p["requestId"];
                    let key = serde_json::to_string(native_id).unwrap();
                    if approvals.remove(&key).is_some() {
                        let _ = events.send(ProviderEvent::RequestResolved { reference: key });
                    } else if p.get("threadId").and_then(Value::as_str) == Some(thread_id.as_str())
                    {
                        let reference = questions
                            .iter()
                            .find(|(_, request)| {
                                request.id == *native_id
                                    && request.thread_id == *thread_id
                                    && request.turn_id == *turn_id
                                    && !request.item_id.is_empty()
                            })
                            .map(|(reference, _)| reference.clone());
                        if let Some(reference) = reference {
                            questions.remove(&reference);
                            // This notification retires the path, but has no answer outcome,
                            // even if it arrived after a successful response write.
                            let _ = events.send(ProviderEvent::RequestExpired { reference });
                        }
                    }
                }
                "item/plan/delta"
                | "item/agentMessage/delta"
                | "item/reasoning/summaryTextDelta"
                | "item/reasoning/textDelta" => {
                    if method == "item/plan/delta"
                        && (p["threadId"].as_str() != Some(thread_id.as_str())
                            || p["turnId"].as_str() != Some(turn_id.as_str()))
                    {
                        return Err("Codex plan delta has no matching thread and Turn".into());
                    }
                    let reference = str_field(p, "itemId")?.to_string();
                    let text = str_field(p, "delta")?.to_string();
                    let kind = if method == "item/plan/delta" {
                        ItemKind::Plan
                    } else if method == "item/agentMessage/delta" {
                        ItemKind::AssistantMessage
                    } else {
                        ItemKind::Reasoning
                    };
                    let item =
                        items
                            .entry(reference.clone())
                            .or_insert((kind, String::new(), None));
                    item.1.push_str(&text);
                    let _ = events.send(ProviderEvent::ItemDelta {
                        reference,
                        item_kind: kind,
                        text,
                    });
                }
                "item/commandExecution/outputDelta" => {
                    let reference = str_field(p, "itemId")?.to_string();
                    let delta = str_field(p, "delta")?;
                    let item = items.entry(reference.clone()).or_insert((
                        ItemKind::CommandExecution,
                        String::new(),
                        Some(WorkItem {
                            title: "Command".into(),
                            status: WorkStatus::Running,
                            output: String::new(),
                            output_dropped_bytes: 0,
                            changes: vec![],
                        }),
                    ));
                    if let Some(work) = &mut item.2 {
                        work.output.push_str(delta);
                        let trim_start_bytes = cap_output(&mut work.output);
                        work.output_dropped_bytes =
                            work.output_dropped_bytes.saturating_add(trim_start_bytes);
                        let _ = events.send(ProviderEvent::OutputDelta {
                            reference,
                            text: delta.to_string(),
                            trim_start_bytes,
                        });
                    }
                }
                "item/started" | "item/completed" => {
                    let native = &p["item"];
                    let reference = str_field(native, "id")?.to_string();
                    if let Some((kind, text, mut work)) =
                        normalize_item(native, items.get(&reference), method == "item/completed")?
                    {
                        bounded_work(&reference, native, &mut work, items);
                        items.insert(reference.clone(), (kind, text.clone(), work.clone()));
                        let _ = events.send(ProviderEvent::ItemUpdated {
                            // A notice records observed unsupported activity, not its work outcome.
                            completed: if matches!(
                                kind,
                                ItemKind::McpToolCall | ItemKind::WebSearch
                            ) {
                                activity_completed(work.as_ref())
                            } else {
                                kind == ItemKind::Notice || method == "item/completed"
                            },
                            reference,
                            item_kind: kind,
                            text,
                            work,
                        });
                    }
                }
                "turn/completed" => {
                    let turn = &p["turn"];
                    if str_field(turn, "id")? != turn_id {
                        return Err("Codex terminal belongs to another Turn".into());
                    }
                    if let Some(final_items) = turn["items"].as_array() {
                        for item in final_items {
                            let reference = str_field(item, "id")?.to_string();
                            if let Some((kind, text, mut work)) =
                                normalize_item(item, items.get(&reference), false)?
                            {
                                bounded_work(&reference, item, &mut work, items);
                                let _ = events.send(ProviderEvent::ItemUpdated {
                                    completed: if matches!(
                                        kind,
                                        ItemKind::McpToolCall | ItemKind::WebSearch
                                    ) {
                                        activity_completed(work.as_ref())
                                    } else {
                                        terminal_item_completed(item)
                                    },
                                    reference,
                                    item_kind: kind,
                                    text,
                                    work,
                                });
                            }
                        }
                    }
                    if turn["status"] == "completed" && !*settings_confirmed {
                        return Err("Codex did not confirm the selected work mode".into());
                    }
                    let outcome = match str_field(turn, "status")? {
                        "completed" => Outcome::Completed,
                        "interrupted" => Outcome::Interrupted,
                        "failed" => Outcome::Failed {
                            detail: None,
                            message: turn["error"]["message"]
                                .as_str()
                                .unwrap_or("Codex Turn failed")
                                .into(),
                        },
                        other => {
                            return Err(format!("Codex terminal has nonterminal status {other}"));
                        }
                    };
                    return Ok(Some(outcome));
                }
                "error" if p["willRetry"] == false => {
                    *control_error = Some(
                        p["error"]["message"]
                            .as_str()
                            .unwrap_or("Codex reported a fatal error")
                            .into(),
                    );
                    stop_deadline.get_or_insert(Instant::now() + Duration::from_secs(5));
                }
                _ => {}
            }
        } else if message.get("id").is_some() && message.get("error").is_some() {
            *control_error = Some(format!("Codex control response: {}", message["error"]));
            stop_deadline.get_or_insert(Instant::now() + Duration::from_secs(5));
        }
        Ok(None)
    }
}

type ItemProjection = (ItemKind, String, Option<WorkItem>);

// Keep the newest UTF-8 boundary-aligned tail, and account for dropped bytes.
const OUTPUT_LIMIT: usize = runtime::FRAME_LIMIT;
fn cap_output(output: &mut String) -> u32 {
    if output.len() <= OUTPUT_LIMIT {
        return 0;
    }
    let mut cut = output.len() - OUTPUT_LIMIT;
    while !output.is_char_boundary(cut) {
        cut += 1;
    }
    output.drain(..cut);
    cut.min(u32::MAX as usize) as u32
}
fn bounded_work(
    reference: &str,
    native: &Value,
    work: &mut Option<WorkItem>,
    items: &HashMap<String, ItemProjection>,
) {
    if native["type"] != "commandExecution" {
        return;
    }
    let Some(work) = work else {
        return;
    };
    let previous = items.get(reference).and_then(|item| item.2.as_ref());
    if let Some(full) = native["aggregatedOutput"].as_str() {
        if full.len() > OUTPUT_LIMIT {
            // This complete authoritative output replaces, rather than adds to, deltas.
            work.output_dropped_bytes = 0;
            work.output = full.into();
        } else if let Some(previous) = previous.filter(|w| w.output_dropped_bytes > 0) {
            // A short or absent provider aggregate must not erase a known truncated tail.
            work.output = previous.output.clone();
            work.output_dropped_bytes = previous.output_dropped_bytes;
        }
    } else if let Some(previous) = previous {
        work.output_dropped_bytes = previous.output_dropped_bytes;
    }
    work.output_dropped_bytes = work
        .output_dropped_bytes
        .saturating_add(cap_output(&mut work.output));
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

fn activity_completed(work: Option<&WorkItem>) -> bool {
    work.is_some_and(|work| work.status != WorkStatus::Running)
}

fn normalize_item(
    native: &Value,
    prior: Option<&ItemProjection>,
    completion_event: bool,
) -> Result<Option<ItemProjection>, String> {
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
        "plan" => Some((ItemKind::Plan, text("text"), None)),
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
                output_dropped_bytes: 0,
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
                output_dropped_bytes: 0,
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
        "mcpToolCall" => Some(tool_activity::mcp(native, prior, completion_event)),
        "webSearch" => Some(tool_activity::web(native, prior, completion_event)),
        "functionCallOutput" => Some((
            ItemKind::Tool,
            String::new(),
            Some(WorkItem {
                title: text("name"),
                status: WorkStatus::Succeeded,
                output: native["output"].to_string(),
                output_dropped_bytes: 0,
                changes: vec![],
            }),
        )),
        _ => Some((ItemKind::Notice, format!("Codex activity: {kind}"), None)),
    })
}
