mod approval;
mod async_question;
mod attached_input;
mod background_task;
mod command_catalog;
mod command_output_tail;
mod extensions;
mod mcp_approval;
#[cfg(feature = "measure")]
mod measurement;
mod model_name;
mod models_cache;
mod question;
pub use bytebite_code_runtime::ExecutableSearch;
mod command_action;
mod compatibility;
mod external_history;
mod runtime;
mod shared_host;
mod steering;
mod subagent;
mod title;
mod title_configuration;
mod tool_activity;
mod turn_connection;
mod turn_progress;
mod turn_run;
mod usage_history;
mod usage_limits;
use async_trait::async_trait;
use bytebite_code_contracts::{
    CompactionState, FileChange, InteractionMode, ItemKind, ModelInfo, ModelMode, PermissionLevel,
    ProviderAvailability, ToolAction, ToolActionKind, TurnLimit, WorkItem, WorkModeCatalog,
    WorkModes, WorkStatus, automatic_effort,
};
use bytebite_code_provider::InspectionError;
use bytebite_code_provider::{
    AttachmentStatus, Provider, ProviderControl, ProviderDescriptor, ProviderRuntime,
    ProviderVersion, RuntimeLaunch, RuntimeRegistry, TurnEnd, TurnRequest,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_runtime as runtime_job;
use command_output_tail::CommandOutputTail;
use runtime::{Runtime, TraceOutput};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::mpsc, time::Instant};
use turn_connection::TurnConnection;

const CODEX_EXECUTABLE: runtime_job::ProviderExecutable = runtime_job::ProviderExecutable {
    binary: "codex",
    product: "Codex",
    home_folders: &[".local/bin", ".cargo/bin", "bin"],
    names_searched_folders: false,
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

    /// What `--version` prints now, for a check the user or an update asked for.
    async fn check_version(
        &self,
        executable: &Path,
        workspace: &Path,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<String, String> {
        let probe = version(executable, workspace, registry, self.home_environment());
        CODEX_EXECUTABLE
            .check_version(executable, self.home.as_deref(), probe)
            .await
    }

    /// As `check_version`, without a probe while the program is the same file.
    async fn known_version(
        &self,
        executable: &Path,
        workspace: &Path,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<String, String> {
        let probe = version(executable, workspace, registry, self.home_environment());
        CODEX_EXECUTABLE
            .known_version(executable, self.home.as_deref(), probe)
            .await
    }

    async fn resolve_executable(&self) -> Result<PathBuf, String> {
        let selected = self.executable.lock().unwrap().path.clone();
        match selected {
            Some(path) if path.is_file() => Ok(path),
            _ => {
                self.search
                    .as_ref()
                    .ok_or("Codex is not available. Install Codex and retry.")?
                    .resolve(&CODEX_EXECUTABLE)
                    .await
            }
        }
    }
}

impl CodexProvider {
    /// Picks the executable a Turn runs, reports its version and refuses an
    /// incompatible one before anything is spawned.
    async fn prepare_run_executable(
        &self,
        workspace: &Path,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        events: Option<&mpsc::UnboundedSender<ProviderEvent>>,
    ) -> Result<(PathBuf, String), String> {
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
                let detected = self.known_version(&executable, workspace, registry).await?;
                (executable, detected)
            }
        };
        if let Some(events) = events {
            events
                .send(ProviderEvent::VersionDetected {
                    version: detected.clone(),
                })
                .map_err(|_| "Engine is unavailable".to_string())?;
        }
        if let Some(message) = compatibility::classify(&detected).refusal() {
            return Err(message.into());
        }
        Ok((executable, detected))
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
    runtime_job::probe(
        executable,
        workspace,
        &["--version"],
        registry,
        home_environment,
        version_failure,
        |output| parse_version(output.success, &output.bytes),
    )
    .await
}

fn version_failure(failure: runtime_job::ProbeFailure) -> String {
    use runtime_job::ProbeFailure;
    match failure {
        ProbeFailure::Start(error) => format!("Could not start owned Codex version check: {error}"),
        ProbeFailure::Read(error) => format!("Could not read Codex version: {error}"),
        ProbeFailure::Oversized => "Codex version output exceeds 64 KiB".into(),
        ProbeFailure::Launch(error) => {
            format!("Codex is not available: {error}. Install Codex and retry setup.")
        }
        ProbeFailure::TimedOut => "Codex version check timed out".into(),
        ProbeFailure::Cleanup(error) => format!("Could not clean up Codex version check: {error}"),
    }
}
#[derive(Clone, Copy)]
struct ModePolicy {
    sandbox: &'static str,
    approval: &'static str,
    reviewer: &'static str,
    wire_type: &'static str,
}
impl ModePolicy {
    fn for_id(id: &str) -> Result<Self, String> {
        match id {
            "read-only" | "manual" => Ok(Self {
                sandbox: "read-only",
                approval: if id == "read-only" {
                    "never"
                } else {
                    "on-request"
                },
                reviewer: "user",
                wire_type: "readOnly",
            }),
            "auto" | "workspace-write" => Ok(Self {
                sandbox: "workspace-write",
                approval: "on-request",
                reviewer: if id == "auto" { "auto_review" } else { "user" },
                wire_type: "workspaceWrite",
            }),
            "full-access" => Ok(Self {
                sandbox: "danger-full-access",
                approval: "never",
                reviewer: "user",
                wire_type: "dangerFullAccess",
            }),
            _ => Err(format!("Unsupported Codex work mode: {id}")),
        }
    }
    fn read_only(self) -> bool {
        self.sandbox == "read-only" && self.approval == "never"
    }
    fn turn_sandbox(self) -> Value {
        match self.wire_type {
            "readOnly" => json!({"type": self.wire_type, "networkAccess": false}),
            "workspaceWrite" => {
                json!({"type": self.wire_type, "networkAccess": false, "writableRoots": []})
            }
            _ => json!({"type": self.wire_type}),
        }
    }

    fn verify_config(self, result: &Value) -> Result<(), String> {
        let c = &result["config"];
        if c["approval_policy"] != self.approval
            || c["approvals_reviewer"] != self.reviewer
            || c["sandbox_mode"] != self.sandbox
        {
            return Err(format!(
                "Codex policy conflict: {} / {} / {} approvals are required. Managed constraints were not changed.",
                self.sandbox, self.approval, self.reviewer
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
    fn verify_thread(self, thread: &Value, request: &RuntimeLaunch) -> Result<(), String> {
        if thread["approvalPolicy"] != self.approval
            || thread["approvalsReviewer"] != self.reviewer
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
        runtime_mode: "manual".into(),
        interaction_mode: InteractionMode::Default,
    }
}
fn str_field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Codex protocol: missing {key}"))
}

async fn list_models(runtime: &mut Runtime, id_prefix: &str) -> Result<Vec<ModelInfo>, String> {
    let mut models = vec![];
    let mut cursor = Value::Null;
    for page in 0..4 {
        let list = runtime
            .rpc(
                &format!("{id_prefix}:{page}"),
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
            let efforts: Vec<String> = m["supportedReasoningEfforts"]
                .as_array()
                .ok_or("Codex efforts are invalid")?
                .iter()
                .map(|e| str_field(e, "reasoningEffort").map(String::from))
                .collect::<Result<_, _>>()?;
            if efforts.is_empty() {
                continue;
            }
            let default_effort = automatic_effort(m["defaultReasoningEffort"].as_str(), &efforts)
                .unwrap_or(&efforts[0])
                .to_owned();
            models.push(ModelInfo {
                id: str_field(m, "model")?.into(),
                label: model_name::model_name(str_field(m, "displayName")?),
                efforts,
                default_effort,
                is_default: m["isDefault"] == true,
                modes: m["serviceTiers"]
                    .as_array()
                    .is_some_and(|tiers| tiers.iter().any(|tier| tier["id"] == turn_run::FAST_TIER))
                    .then_some(ModelMode::Fast)
                    .into_iter()
                    .collect(),
                source: None,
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
    Ok(models)
}

impl CodexProvider {
    /// Inspect for a title: reuse the turn's known native version when the
    /// file is still the same; scripts, shims and failed reads still probe.
    async fn inspect_with_known_version(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        self.inspect_reading_version(workspace, registry, &mut None, true)
            .await
            .map_err(|error| error.message)
    }

    async fn inspect_reading_version(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        installed: &mut Option<String>,
        reuse_known_version: bool,
    ) -> Result<ProviderAvailability, InspectionError> {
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
            Some(search) => search.resolve_for_check(&CODEX_EXECUTABLE).await?,
            None => executable.filter(|path| path.is_file()).ok_or_else(|| InspectionError::missing("Codex is not available. Install Codex or correct the executable path and retry setup."))?,
        };
        let version = inspection_version(
            reuse_known_version,
            self.known_version(&executable, &workspace, registry.clone()),
            self.check_version(&executable, &workspace, registry.clone()),
        )
        .await?;
        *installed = Some(version.clone());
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
        let codex_home = self.configuration_directory(&workspace);
        let cache_before = models_cache::snapshot(codex_home.as_deref()).await;
        let spawned_at = std::time::SystemTime::now();
        let mut runtime = Runtime::spawn(
            &executable,
            &workspace,
            self.trace_output(),
            registry,
            ModePolicy::for_id("workspace-write")?,
            self.home_environment(),
        )
        .await
        .inspect_err(|_| CODEX_EXECUTABLE.forget_versions())?;
        let result = async {
            runtime
                .initialize(false)
                .await
                .inspect_err(|_| CODEX_EXECUTABLE.forget_versions())?;
            let account = runtime
                .rpc(
                    "bytebite-code:account",
                    "account/read",
                    json!({"refreshToken":false}),
                )
                .await?;
            match account.get("account") {
                Some(Value::Null) => return Err(InspectionError::signed_out(
                    "Codex is not signed in. Sign in from Settings → Providers, then retry setup.")),
                Some(Value::Object(_)) => {}
                _ => return Err(InspectionError::from("Codex account status is invalid")),
            }
            let config = runtime
                .rpc(
                    "bytebite-code:config",
                    "config/read",
                    json!({"includeLayers":true}),
                )
                .await?;
            ModePolicy::for_id("workspace-write")?.verify_config(&config)?;
            let title_unavailable_reason =
                title_configuration::unavailable_reason(&config).map(str::to_owned);
            let mut models = list_models(&mut runtime, "bytebite-code:models").await?;
            // App-server refreshes models_cache.json online at startup. Wait briefly
            // when the cache belongs to an older CLI version or has aged, then list
            // again so newly released models appear right after an update.
            let cli_version = models_cache::normalized_cli_version(&version);
            if let Some(cache_before) = &cache_before
                && cache_before.wait_for_refresh(cli_version, spawned_at).await
                && let Ok(refreshed) =
                    list_models(&mut runtime, "bytebite-code:models-refreshed").await
            {
                models = refreshed;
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
        let availability = result.map_err(|mut error| {
            error.message = runtime_job::with_cleanup_error(error.message, &cleanup);
            error
        })?;
        cleanup?;
        let mut selected = self.executable.lock().unwrap();
        // Cleanup may finish after a newer inspection. Only its own generation
        // can select an executable; an old success cannot undo a newer failure.
        if selected.generation == generation {
            selected.path = Some(executable);
        }
        Ok(availability)
    }
}

#[async_trait]
impl Provider for CodexProvider {
    fn extension_home(&self) -> Option<PathBuf> {
        if self.home.is_none()
            && std::env::var_os("CODEX_HOME")
                .is_some_and(|dir| !dir.is_empty() && !std::path::Path::new(&dir).is_absolute())
        {
            return None;
        }
        self.configuration_directory(std::path::Path::new(""))
    }
    fn plugin_market(&self) -> Option<bytebite_code_contracts::PluginMarket> {
        Some(bytebite_code_contracts::PluginMarket::Codex)
    }
    async fn plugin_command(
        &self,
        workspace: &std::path::Path,
        change: Option<&bytebite_code_contracts::PluginChange>,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Result<Vec<bytebite_code_contracts::MarketPlugin>, String> {
        use bytebite_code_contracts::PluginAction::*;
        use bytebite_code_provider::marketplace;
        let arguments: &[&str] = match change {
            None => &["plugin", "list", "--available", "--json"],
            Some(c) if matches!(c.action, Install | Update) => {
                &["plugin", "add", &c.selector, "--json"]
            }
            _ => return Err(marketplace::STALE.into()),
        };
        let executable = self
            .resolve_executable()
            .await
            .map_err(|_| "The harness executable is unavailable.")?;
        let bytes = bytebite_code_runtime::plugin_command(
            &executable,
            workspace,
            arguments,
            registry,
            self.home_environment(),
            Default::default(),
            change.is_some(),
        )
        .await?;
        if let Some(change) = change {
            let result: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|_| marketplace::INVALID)?;
            if result["pluginId"] != change.selector {
                return Err("Check the plugin in Codex before retrying.".into());
            }
            return Ok(Vec::new());
        }
        marketplace::directory(&bytes, bytebite_code_contracts::PluginMarket::Codex)
    }
    fn signs_in_to_servers(&self) -> bool {
        true
    }
    async fn sign_in_to_server(
        &self,
        workspace: &std::path::Path,
        name: &str,
        request: bytebite_code_provider::sign_in::SignInRequest,
    ) -> Result<(), String> {
        let executable = self
            .resolve_executable()
            .await
            .map_err(|_| "The harness executable is unavailable.")?;
        bytebite_code_runtime::server_sign_in(
            &executable,
            workspace,
            &["mcp", "login", name],
            false,
            self.home_environment(),
            Default::default(),
            request,
        )
        .await
    }
    fn extension_sources(&self) -> &'static [bytebite_code_provider::extensions::ExtensionSource] {
        extensions::SOURCES
    }

    /// Inside the tool timeout the app sets on its server entry.
    fn agent_call_seconds(&self) -> u32 {
        turn_run::AGENT_TOOL_TIMEOUT_SECONDS - 20
    }

    fn configuration_directory(&self, workspace: &std::path::Path) -> Option<PathBuf> {
        bytebite_code_runtime::configuration_directory(
            self.home.as_deref(),
            "CODEX_HOME",
            ".codex",
            workspace,
        )
    }

    fn runtime_reuse_key(
        &self,
        launch: &RuntimeLaunch,
    ) -> Option<bytebite_code_provider::execution::RuntimeReuseKey> {
        Some(bytebite_code_provider::execution::RuntimeReuseKey {
            executable: self.executable.lock().unwrap().path.clone(),
            config_home: self.configuration_directory(&launch.workspace),
            tool_restrictions: launch
                .work_modes
                .as_ref()
                .is_some_and(|m| m.runtime_mode == "read-only")
                .then_some("codex-read-only"),
            ..Default::default()
        })
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        let mut bound = self.clone();
        bound.executable = Arc::new(Mutex::new(self.executable.lock().unwrap().clone()));
        bound.prepared_version = Arc::new(Mutex::new(None));
        Arc::new(bound)
    }
    async fn install(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<(), String> {
        use bytebite_code_runtime::provider_installation::{self, Cli};
        let search = self
            .search
            .as_ref()
            .ok_or("Correct the configured executable path instead.")?;
        provider_installation::install(Cli::Codex, search, &CODEX_EXECUTABLE, registry, cancel)
            .await
    }
    async fn installation(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn bytebite_code_provider::maintenance::ProviderInstallation>> {
        use bytebite_code_runtime::provider_installation::{self, Cli};
        let executable = match &self.search {
            Some(search) => search.locate(&CODEX_EXECUTABLE).await.ok()?,
            None => self.resolve_executable().await.ok()?,
        };
        provider_installation::resolve(Cli::Codex, &executable, registry).await
    }

    async fn executable_version(
        &self,
        executable: PathBuf,
        workspace: PathBuf,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        self.check_version(&executable, &workspace, Some(registry))
            .await
            .ok()
    }

    fn classify_update_target(
        &self,
        version: &str,
    ) -> bytebite_code_contracts::ProviderCompatibility {
        compatibility::classify(version)
    }

    fn refresh_installation(&self) {
        CODEX_EXECUTABLE.forget_versions();
        if self.search.is_some() {
            let mut selected = self.executable.lock().unwrap();
            selected.generation += 1;
            selected.path = None;
        }
    }

    /// `codex login` in this instance's CODEX_HOME: it opens the browser, prints the sign-in
    /// address on stderr and exits once the browser returns to its local callback.
    async fn sign_in(
        &self,
        request: bytebite_code_provider::sign_in::SignInRequest,
    ) -> Result<(), String> {
        let executable = self.resolve_executable().await?;
        let mut on_url = request.on_url;
        runtime_job::sign_in(
            &executable,
            &["login"],
            request.registry,
            self.home_environment(),
            runtime_job::ProcessPolicy::default(),
            runtime_job::SIGN_IN_LIMIT,
            request.cancel,
            |line| {
                if let Some(url) = runtime_job::sign_in_url(line) {
                    on_url(url);
                }
            },
        )
        .await
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        let result = match self.resolve_executable().await {
            Ok(executable) => {
                self.executable.lock().unwrap().path = Some(executable.clone());
                self.known_version(&executable, &workspace, registry).await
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
            runtime_mode: "Ask".into(),
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                title_generation: Some(true),
                image_steering: Some(true),
                attachments: true,
                fork: true,
                continuation: true,
                interrupt: true,
                approvals: true,
                questions: true,
                steering: true,
                ..Default::default()
            },
        }
    }
    fn historical_mode_ceiling(&self, mode: &str) -> Option<&'static str> {
        // Legacy workspace writes used a human reviewer. Auto would delegate approval.
        (mode == "workspace-write").then_some("manual")
    }

    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            default_modes: default_modes(),
            runtime_modes: vec![
                PermissionLevel::ReadOnly.mode(),
                PermissionLevel::ApprovalRequired.mode(),
                PermissionLevel::Auto.mode(),
                PermissionLevel::FullAccess.mode(),
            ],
            supports_plan: true,
            plan_runtime_label: None,
        })
    }
    async fn generate_title(
        &self,
        request: bytebite_code_provider::title::TitleRequest,
    ) -> Result<String, String> {
        self.title(request).await
    }
    fn external_history_reader(
        &self,
    ) -> Option<bytebite_code_provider::external_history::HistoryReader> {
        use bytebite_code_provider::external_history::{HistoryReader, TranscriptLayout};
        Some(HistoryReader {
            layout: TranscriptLayout::Codex,
            header: external_history::header,
            decode: external_history::read,
        })
    }
    fn usage_history(&self) -> Option<bytebite_code_provider::usage_history::UsageHistorySource> {
        // Relative homes resolve against the user's home, not any one project.
        let home = std::env::home_dir()?;
        let directory = self.configuration_directory(&home)?;
        Some(usage_history::source(&directory))
    }
    fn reads_usage_limits(&self) -> bool {
        true
    }
    fn lists_commands(&self) -> bool {
        true
    }
    async fn read_command_catalog(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        cancel: bytebite_code_provider::catalog_cancel::CatalogCancel,
    ) -> Result<Vec<bytebite_code_contracts::ProviderCommand>, String> {
        self.command_catalog(workspace, registry, cancel).await
    }
    fn message_refusal(&self, text: &str, only_text: bool) -> Option<String> {
        only_text.then(|| command_catalog::refusal(text)).flatten()
    }
    fn is_compaction(&self, text: &str, only_text: bool) -> bool {
        only_text && command_catalog::is_compaction(text)
    }
    async fn read_usage_limits(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<bytebite_code_contracts::UsageLimitsReport, String> {
        self.usage_limits(workspace, registry).await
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
        self.inspect_with_version(workspace, registry, &mut None)
            .await
            .map_err(|error| error.message)
    }

    async fn inspect_with_version(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        installed: &mut Option<String>,
    ) -> Result<ProviderAvailability, InspectionError> {
        self.inspect_reading_version(workspace, registry, installed, false)
            .await
    }
    fn shares_runtime(&self) -> bool {
        true
    }

    async fn open_shared_runtime(
        &self,
        launch: bytebite_code_provider::execution::SharedRuntimeLaunch,
    ) -> Result<Arc<dyn bytebite_code_provider::execution::SharedProviderRuntime>, String> {
        let (executable, version) = self
            .prepare_run_executable(
                &launch.startup_directory,
                launch.runtime_registry.clone(),
                None,
            )
            .await?;
        let mut runtime = Runtime::spawn(
            &executable,
            &launch.startup_directory,
            self.trace_output(),
            launch.runtime_registry,
            ModePolicy::for_id("workspace-write")?,
            self.home_environment(),
        )
        .await
        .inspect_err(|_| CODEX_EXECUTABLE.forget_versions())?;
        #[cfg(feature = "measure")]
        measurement::provider_spawned(runtime.pid(), &launch.startup_directory);
        let initialized = async {
            runtime.initialize(true).await?;
            let account = runtime
                .rpc(
                    "bytebite-code:account",
                    "account/read",
                    json!({"refreshToken": false}),
                )
                .await?;
            if account.get("account").is_none_or(Value::is_null) {
                return Err(
                    "Codex is not signed in. Sign in with the Codex CLI, then retry.".into(),
                );
            }
            Ok(())
        }
        .await;
        if let Err(error) = initialized {
            CODEX_EXECUTABLE.forget_versions();
            return Err(runtime_job::with_cleanup_error(
                error,
                &runtime.shutdown().await,
            ));
        }
        Ok(Arc::new(shared_host::Host::start(runtime, version)))
    }

    async fn open_runtime(
        &self,
        request: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        let (executable, _) = self
            .prepare_run_executable(
                &request.workspace,
                request.runtime_registry.clone(),
                Some(events),
            )
            .await?;
        let modes = request.work_modes.clone().unwrap_or_else(default_modes);
        let selected_policy = ModePolicy::for_id(&modes.runtime_mode)?;
        let runtime = Runtime::spawn(
            &executable,
            &request.workspace,
            self.trace_output(),
            request.runtime_registry.clone(),
            selected_policy,
            self.home_environment(),
        )
        .await
        .inspect_err(|_| CODEX_EXECUTABLE.forget_versions())?;
        #[cfg(feature = "measure")]
        measurement::provider_spawned(runtime.pid(), &request.workspace);
        if let Some(grant) = &request.agent_endpoint {
            grant.origin.bind(runtime.root_process());
        }
        Ok(Box::new(AttachedRuntime::new(
            runtime.into(),
            request,
            selected_policy,
        )))
    }
}

/// The version an inspection reports. A title inspection reuses the known
/// version of the turn's native executable, probing when the file is a
/// script/shim (which `known_version` never keeps) or when reading it fails.
async fn inspection_version(
    reuse_known: bool,
    known: impl std::future::Future<Output = Result<String, String>>,
    probe: impl std::future::Future<Output = Result<String, String>>,
) -> Result<String, String> {
    if reuse_known && let Ok(version) = known.await {
        return Ok(version);
    }
    probe.await
}

struct AttachedRuntime {
    runtime: TurnConnection,
    launch: RuntimeLaunch,
    policy: ModePolicy,
    startup: turn_run::StartupControl,
    thread: Option<turn_run::Conversation>,
}

impl AttachedRuntime {
    fn new(runtime: TurnConnection, launch: RuntimeLaunch, policy: ModePolicy) -> Self {
        Self {
            runtime,
            launch,
            policy,
            startup: Default::default(),
            thread: None,
        }
    }
}

#[async_trait]
impl ProviderRuntime for AttachedRuntime {
    fn set_background_channel(
        &mut self,
        channel: bytebite_code_provider::background_task::BackgroundChannel,
    ) {
        self.runtime.tasks.channel = Some(channel);
    }

    fn set_prompt_guard(&mut self, guard: bytebite_code_provider::execution::PromptGuard) {
        self.runtime.prompt_guard = Some(guard);
    }

    async fn attach(
        &mut self,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        self.thread = self
            .startup
            .wait(
                turn_run::attach(&mut self.runtime, &self.launch, self.policy, events),
                controls,
                events,
            )
            .await?;
        Ok(if self.thread.is_some() {
            self.runtime.start_unobserved_idle().await;
            AttachmentStatus::Ready
        } else {
            AttachmentStatus::Ended(None)
        })
    }

    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let thread = self
            .thread
            .as_mut()
            .ok_or("Codex conversation is not attached")?;
        self.runtime.tasks.set_in_turn(true);
        let result = turn_run::drive(
            &mut self.runtime,
            thread,
            &request,
            &mut std::mem::take(&mut self.startup),
            controls,
            events,
        )
        .await;
        self.runtime.tasks.set_in_turn(false);
        if matches!(result, Ok(Some(_))) {
            self.runtime.tasks.schedule_scan();
        }
        self.runtime.start_unobserved_idle().await;
        result
    }

    async fn wait_for_exit(&mut self) -> String {
        self.runtime.wait_for_exit().await
    }

    async fn failure_detail(&mut self) -> Option<String> {
        self.runtime.failure_detail().await
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        self.runtime.close().await.map(|_| ())
    }

    async fn release(
        self: Box<Self>,
    ) -> Result<bytebite_code_provider::execution::AttachmentClose, String> {
        self.runtime.close().await
    }
}

struct RunState {
    workspace: PathBuf,
    usage: turn_progress::Usage,
    confirmed_sandbox: Option<Value>,
    thread_id: String,
    turn_id: String,
    turn_live: bool,
    selected_policy: ModePolicy,
    interaction_mode: InteractionMode,
    requested_settings: Value,
    approvals: HashMap<String, approval::Approval>,
    questions: HashMap<String, question::Request>,
    async_questions: async_question::AsyncQuestions,
    seen_question_ids: HashSet<String>,
    seen_approval_ids: HashSet<String>,
    items: HashMap<String, RetainedItem>,
    control_error: Option<String>,
    stop_deadline: Option<Instant>,
    /// A fatal limit error's message, until the Turn completes (GEN-72).
    limit_message: Option<String>,
    /// Codex's own subagents linked to this Turn (GEN-68).
    subagents: subagent::Subagents,
    /// Approvals of linked children, refused when this Turn ends unanswered.
    child_approvals: HashSet<String>,
    /// Numbers a child's malformed messages, each its own notice.
    child_faults: u32,
    /// A compaction Turn: its `contextCompaction` Item confirms it (GEN-73).
    compaction: bool,
}

/// A limit error's words: its additional details when present, else its message.
fn limit_message(error: &Value) -> String {
    error["additionalDetails"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .or_else(|| error["message"].as_str())
        .unwrap_or("Codex usage limit reached")
        .into()
}

impl RunState {
    async fn handle_mcp_request(
        &mut self,
        runtime: &mut TurnConnection,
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
        let approval = if self.selected_policy.read_only() {
            Err("Read only does not allow escalation".into())
        } else if stopping {
            Err("The turn is stopping".into())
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

    /// Handles one provider message and returns the Turn's outcome once it ends.
    async fn handle(
        &mut self,
        runtime: &mut TurnConnection,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        message: Value,
        stopping: bool,
    ) -> Result<Option<Outcome>, String> {
        let method = message.get("method").and_then(Value::as_str);
        let params = &message["params"];
        if let (Some(mcp_approval::METHOD), Some(id)) = (method, message.get("id")) {
            if let Some(child) = params["threadId"]
                .as_str()
                .filter(|thread| self.subagents.owns(thread))
            {
                if self.selected_policy.reviewer == "auto_review"
                    && self.turn_live
                    && !stopping
                    && params["turnId"].is_string()
                    && self
                        .subagents
                        .accepts_turn(child, params["turnId"].as_str(), false)
                    && mcp_approval::describe(params).is_ok()
                {
                    self.handle_child(
                        runtime,
                        events,
                        &message,
                        mcp_approval::METHOD,
                        child,
                        stopping,
                    )
                    .await?;
                    return Ok(None);
                }
                // Unsupported requests have no safe answer path.
                runtime
                    .write(&json!({"id":id,"result":{"action":"decline"}}))
                    .await?;
                self.child_fault(events, child, "Codex declined a subagent's MCP request.");
                return Ok(None);
            }
            self.handle_mcp_request(runtime, events, id, params, stopping)
                .await?;
            return Ok(None);
        }
        let Some(method) = method else {
            if message.get("id").is_some()
                && message.get("error").is_some()
                && !message["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with(subagent_interrupt::PREFIX))
            {
                self.fail_control(format!("Codex control response: {}", message["error"]));
            }
            return Ok(None);
        };
        // Account-wide, so it carries no thread to correlate.
        if message.get("id").is_none() && method == usage_limits::UPDATED_METHOD {
            usage_limits::record_snapshot(&runtime.rate_limits, params);
            if let Some(update) = usage_limits::update(params) {
                let _ = events.send(update);
            }
            return Ok(None);
        }
        // Workspace-wide: the menu reads the Skills again.
        if message.get("id").is_none() && method == command_catalog::CHANGED_METHOD {
            let _ = events.send(ProviderEvent::CommandsChanged { entries: None });
            return Ok(None);
        }
        if message.get("id").is_none()
            && matches!(method, "thread/tokenUsage/updated" | "turn/plan/updated")
        {
            self.on_telemetry(events, method, params);
            return Ok(None);
        }
        if !self.route(runtime, &message, method).await? {
            return Ok(None);
        }
        let carrier = params["threadId"]
            .as_str()
            .filter(|thread| *thread != self.thread_id)
            .map(str::to_owned);
        // Nested collaboration is routed before ordinary child Items. A
        // retired carrier cannot settle or reopen its current descendants.
        if let Some(child) = carrier.as_deref()
            && message.get("id").is_none()
            && matches!(method, "item/started" | "item/completed")
            && !self
                .subagents
                .accepts_turn(child, params["turnId"].as_str(), false)
        {
            return Ok(None);
        }
        if message.get("id").is_none()
            && matches!(method, "item/started" | "item/completed")
            && let Some(reported) = self.subagents.observe(
                &params["item"],
                method == "item/completed",
                carrier.as_deref(),
            )
        {
            for event in reported {
                let _ = events.send(event);
            }
            return Ok(None);
        }
        if let Some(child) = carrier {
            // A child's malformed message or unsupported request is the child's: it is refused
            // or skipped, noted on the child, and never fails the parent's Turn.
            if let Err(error) = self
                .handle_child(runtime, events, &message, method, &child, stopping)
                .await
            {
                // A broken connection still ends the Turn through its reader.
                self.child_fault(
                    events,
                    &child,
                    &format!("Codex sent a subagent message that could not be read: {error}"),
                );
            }
            return Ok(None);
        }
        match message.get("id") {
            Some(id) => {
                self.on_request(runtime, events, method, id, params, stopping)
                    .await?;
                Ok(None)
            }
            None => {
                let can_ask = !stopping
                    && !self.compaction
                    && self.confirmed_sandbox.is_some()
                    && self.turn_live
                    && self.interaction_mode == InteractionMode::Default
                    && params["threadId"] == self.thread_id
                    && params["turnId"] == self.turn_id;
                if self
                    .async_questions
                    .observe(method, params, can_ask, events)
                {
                    return Ok(None);
                }
                let outcome = self.on_notification(events, method, params)?;
                Ok(outcome.map(|outcome| match outcome {
                    // Codex's limit error has no reset; the runtime's usage snapshot may.
                    Outcome::Failed {
                        message,
                        detail,
                        limit: Some(_),
                    } => Outcome::Failed {
                        message,
                        detail,
                        limit: Some(TurnLimit {
                            resets_at_ms: runtime
                                .rate_limits
                                .lock()
                                .ok()
                                .and_then(|known| usage_limits::exhausted_reset(&known)),
                        }),
                    },
                    outcome => outcome,
                }))
            }
        }
    }

    /// Usage and task telemetry. Resume may report the conversation's
    /// previous Turn, which only seeds the usage baseline.
    fn on_telemetry(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        method: &str,
        params: &Value,
    ) {
        if params["threadId"].as_str() == Some(self.thread_id.as_str())
            && let Some(reported_turn) = params["turnId"].as_str()
        {
            match method {
                "thread/tokenUsage/updated" if reported_turn == self.turn_id => {
                    let _ = events.send(self.usage.current(&params["tokenUsage"]));
                }
                "thread/tokenUsage/updated" => {
                    self.usage.preceding(reported_turn, &params["tokenUsage"])
                }
                _ if reported_turn == self.turn_id => {
                    if let Some(tasks) = turn_progress::tasks(params) {
                        let _ = events.send(ProviderEvent::TasksUpdated { tasks });
                    }
                }
                _ => (),
            }
        }
    }

    /// Decides whether a message belongs to this Turn and should be handled.
    /// Another thread's messages never change the Turn. Late notifications
    /// from earlier Turns can be ignored, but mismatched control traffic fails.
    async fn route(
        &self,
        runtime: &mut TurnConnection,
        message: &Value,
        method: &str,
    ) -> Result<bool, String> {
        let params = &message["params"];
        // Resume may emit telemetry for the conversation's previous Turn.
        // Only messages that can affect this Turn need Turn correlation;
        // every blocking request still goes through the checks below.
        // A child's Turn starting matters for its Stop and reopening; the parent's own is known.
        if message.get("id").is_none() && method == "turn/started" {
            return Ok(params["threadId"]
                .as_str()
                .is_some_and(|thread| thread != self.thread_id && self.subagents.owns(thread)));
        }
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
            return Ok(false);
        }
        // Another thread, such as one of Codex's own subagents, does not
        // belong to this Turn. As in T3 Code, its notifications are ignored
        // and its blocking requests are refused, and the Turn goes on.
        if let Some(thread) = params.get("threadId").and_then(Value::as_str)
            && thread != self.thread_id
        {
            // A linked child's thread is the child's activity (GEN-68).
            if self.subagents.owns(thread) {
                return Ok(true);
            }
            if let Some(id) = message.get("id") {
                let error = "The request belongs to another Codex thread";
                runtime
                    .write(&json!({"id":id,"error":{"code":-32600,"message":error}}))
                    .await?;
            }
            return Ok(false);
        }
        if let Some(turn) = params.get("turnId").and_then(Value::as_str)
            && turn != self.turn_id
        {
            // A late item or terminal notification of an earlier Turn on this
            // thread changes nothing here. A blocking request, or a resolution
            // of one, that names another Turn is a mismatch and stays fatal.
            if message.get("id").is_none() && method != "serverRequest/resolved" {
                return Ok(false);
            }
            return Err("Codex event belongs to another Turn".into());
        }
        let ends_another = method == "turn/completed"
            && params["turn"]["id"]
                .as_str()
                .is_some_and(|turn| turn != self.turn_id);
        Ok(!ends_another)
    }

    /// A message on a linked child's thread: its Items, Requests and own Turn's end, reported
    /// as that child's. Its Turn never settles the parent's.
    async fn handle_child(
        &mut self,
        runtime: &mut TurnConnection,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        message: &Value,
        method: &str,
        child: &str,
        stopping: bool,
    ) -> Result<(), String> {
        let params = subagent::child_params(child, &message["params"]);
        let turn = params["turnId"]
            .as_str()
            .or_else(|| params["turn"]["id"].as_str());
        let started = message.get("id").is_none() && method == "turn/started";
        if !self.subagents.accepts_turn(child, turn, started) {
            if let Some(id) = message.get("id") {
                runtime
                    .write(&json!({"id":id,"error":{"code":-32600,"message":"The request belongs to another Codex child Turn"}}))
                    .await?;
            }
            return Ok(());
        }
        if started && let Some(event) = self.subagents.child_turn_started(child, turn) {
            let _ = events.send(event);
        }
        if let Some(turn) = self.subagents.note_turn(child, turn)
            && stopping
        {
            subagent_interrupt::send(runtime, child, &turn).await;
        }
        let (child_events, mut reported) = mpsc::unbounded_channel();
        match (message.get("id"), method) {
            (Some(id), "item/tool/requestUserInput") => {
                // A child's question has no answer path here yet; it is refused, as before.
                let error = "ByteBite Code cannot answer a Codex subagent's question";
                runtime
                    .write(&json!({"id":id,"error":{"code":-32600,"message":error}}))
                    .await?;
            }
            // A child's approval while its parent stops has no one to answer it (2.3).
            (Some(id), _) if stopping => {
                let _ = runtime
                    .write(&json!({"id":id,"error":{"code":-32600,"message":"The parent Codex Turn ended"}}))
                    .await;
            }
            (Some(id), _) => {
                if !id.is_string() && id.as_i64().is_none() {
                    return Err("Codex request id must be an integer or string".into());
                }
                if self.selected_policy.sandbox == "read-only" {
                    return approval::decline_child(runtime, method, id, &params).await;
                }
                self.on_approval(runtime, &child_events, method, id, &params, stopping)
                    .await?;
                let key = serde_json::to_string(id).unwrap();
                if self.approvals.contains_key(&key) {
                    self.child_approvals.insert(key);
                }
            }
            (None, "turn/completed") => {
                if let Some(status) = params["turn"]["status"].as_str()
                    && let Some(event) = self.subagents.child_turn_completed(child, status)
                {
                    let _ = events.send(event);
                }
            }
            (None, "serverRequest/resolved") => self.on_request_resolved(&child_events, &params),
            (
                None,
                "item/agentMessage/delta"
                | "item/reasoning/summaryTextDelta"
                | "item/reasoning/textDelta",
            ) => self.on_text_delta(&child_events, method, &params)?,
            (None, "item/commandExecution/outputDelta") => {
                self.on_output_delta(&child_events, &params)?
            }
            (None, "item/started" | "item/completed") => {
                self.on_item(&child_events, method, &params)?
            }
            _ => {}
        }
        while let Ok(event) = reported.try_recv() {
            if let Some(progress) = self.subagents.progress(child, &event) {
                let _ = events.send(progress);
            }
            let _ = events.send(ProviderEvent::Child {
                child: child.into(),
                event: Box::new(event),
            });
        }
        Ok(())
    }

    fn child_fault(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        child: &str,
        text: &str,
    ) {
        self.child_faults += 1;
        let _ = events.send(ProviderEvent::Child {
            child: child.into(),
            event: Box::new(ProviderEvent::ItemUpdated {
                completed: true,
                reference: format!("bytebite-code-child-fault:{}", self.child_faults),
                item_kind: ItemKind::Notice,
                text: text.into(),
                work: None,
            }),
        });
    }

    /// Refuse the linked children's approvals still open when this Turn ends: a child cannot
    /// be answered once its parent's Turn is over. An approval already answered gets no
    /// second answer.
    async fn refuse_child_approvals(&mut self, runtime: &mut TurnConnection) {
        for key in std::mem::take(&mut self.child_approvals) {
            // An answered approval keeps empty choices until serverRequest/resolved:
            // it already has its one answer.
            if let Some(approval) = self.approvals.remove(&key)
                && !approval.choices.is_empty()
            {
                let _ = runtime
                    .write(&json!({"id":approval.id,"error":{"code":-32600,"message":"The parent Codex Turn ended"}}))
                    .await;
            }
        }
    }

    /// A blocking request of this Turn: a question or an approval.
    async fn on_request(
        &mut self,
        runtime: &mut TurnConnection,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        method: &str,
        id: &Value,
        params: &Value,
        stopping: bool,
    ) -> Result<(), String> {
        if !id.is_string() && id.as_i64().is_none() {
            return Err("Codex request id must be an integer or string".into());
        }
        if method == "item/tool/requestUserInput" {
            self.on_question(runtime, events, id, params, stopping)
                .await
        } else {
            self.on_approval(runtime, events, method, id, params, stopping)
                .await
        }
    }

    fn request_id_reused(&self, key: &str) -> bool {
        self.seen_question_ids.contains(key)
            || self.seen_approval_ids.contains(key)
            || self.approvals.contains_key(key)
    }

    async fn on_question(
        &mut self,
        runtime: &mut TurnConnection,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        id: &Value,
        params: &Value,
        stopping: bool,
    ) -> Result<(), String> {
        let key = serde_json::to_string(id).unwrap();
        if stopping {
            return Ok(());
        }
        if !self.turn_live {
            let error = "Codex question arrived without a confirmed live Turn";
            let _ = runtime
                .write(&json!({"id":id,"error":{"code":-32600,"message":error}}))
                .await;
            return Err(error.into());
        }
        let reused = self.request_id_reused(&key);
        let result = if reused {
            Err("Codex reused a request id that cannot be safely correlated".into())
        } else {
            question::normalize(id.clone(), params, &self.thread_id, &self.turn_id)
        };
        match result {
            Ok((reference, question, event)) => {
                self.seen_question_ids.insert(key);
                self.questions.insert(reference, question);
                let _ = events.send(event);
            }
            Err(error) => {
                let refusal = runtime
                    .write(&json!({"id":id,"error":{"code":-32600,"message":error}}))
                    .await;
                if !reused
                    && params.get("isBlocking") == Some(&Value::Bool(false))
                    && params["threadId"].as_str() == Some(self.thread_id.as_str())
                    && params["turnId"].as_str() == Some(self.turn_id.as_str())
                    && let Some(item_id) =
                        params["itemId"].as_str().filter(|id| !id.trim().is_empty())
                {
                    refusal?;
                    self.seen_question_ids.insert(key);
                    let _ = events.send(ProviderEvent::ItemUpdated {
                        completed: true,
                        reference: item_id.into(),
                        item_kind: ItemKind::Notice,
                        text: "Codex requested an unsupported form of nonblocking input.".into(),
                        work: None,
                    });
                    return Ok(());
                }
                return Err(error);
            }
        }
        Ok(())
    }

    async fn on_approval(
        &mut self,
        runtime: &mut TurnConnection,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        method: &str,
        id: &Value,
        params: &Value,
        stopping: bool,
    ) -> Result<(), String> {
        let key = serde_json::to_string(id).unwrap();
        if self.selected_policy.read_only() {
            return runtime.write(&json!({"id":id,"error":{"code":-32600,"message":"Read only does not allow escalation"}})).await;
        }
        match approval::normalize(method, id.clone(), params) {
            Ok((approval, mut event)) => {
                if stopping {
                    return Ok(());
                }
                if self.seen_question_ids.contains(&key)
                    || !self.seen_approval_ids.insert(key.clone())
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
                    && let Some(RetainedItem::FilePaths(paths)) =
                        self.items.get(item_reference.as_str())
                    && !paths.is_empty()
                {
                    subject.clone_from(paths);
                }
                self.approvals.insert(key, approval);
                let _ = events.send(event);
            }
            Err(error) => {
                let _ = runtime
                    .write(&json!({"id":id,"error":{"code":-32601,"message":error}}))
                    .await;
                return Err(error);
            }
        }
        Ok(())
    }

    /// A notification of this Turn; `turn/completed` ends it.
    fn on_notification(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        method: &str,
        params: &Value,
    ) -> Result<Option<Outcome>, String> {
        match method {
            "thread/settings/updated" => self.on_settings_updated(params)?,
            "serverRequest/resolved" => self.on_request_resolved(events, params),
            "item/plan/delta"
            | "item/agentMessage/delta"
            | "item/reasoning/summaryTextDelta"
            | "item/reasoning/textDelta" => self.on_text_delta(events, method, params)?,
            "item/commandExecution/outputDelta" => self.on_output_delta(events, params)?,
            // Codex shortened the conversation on its own inside this Turn. A compaction
            // Turn's Item confirms that Turn instead (`on_item`).
            "item/started" | "item/completed"
                if !self.compaction && params["item"]["type"] == "contextCompaction" =>
            {
                let _ = events.send(ProviderEvent::InlineCompaction {
                    reference: str_field(&params["item"], "id")?.to_string(),
                    state: if method == "item/completed" {
                        CompactionState::Completed
                    } else {
                        CompactionState::Running
                    },
                });
            }
            "item/started" | "item/completed" => self.on_item(events, method, params)?,
            "turn/completed" => return self.on_turn_completed(events, params).map(Some),
            "error" if params["willRetry"] == false => {
                let error = &params["error"];
                // The last error that will not retry decides (GEN-72).
                self.limit_message = usage_limits::is_limit_error(&error["codexErrorInfo"])
                    .then(|| limit_message(error));
                self.fail_control(
                    error["message"]
                        .as_str()
                        .unwrap_or("Codex reported a fatal error")
                        .into(),
                )
            }
            _ => {}
        }
        Ok(None)
    }

    /// A fatal provider error or failed control response bounds how long the
    /// Turn may take to settle.
    fn fail_control(&mut self, error: String) {
        self.control_error = Some(error);
        self.stop_deadline
            .get_or_insert(Instant::now() + Duration::from_secs(5));
    }

    fn on_settings_updated(&mut self, params: &Value) -> Result<(), String> {
        if params["threadId"].as_str() != Some(self.thread_id.as_str()) {
            return Err("Codex settings update has no matching thread".into());
        }
        if !turn_run::confirms_settings(
            self.selected_policy,
            &self.requested_settings,
            &params["threadSettings"],
            "effort",
            "sandboxPolicy",
        ) {
            return Err(
                "Codex reported a different effective work mode, model or workspace".into(),
            );
        }
        self.confirmed_sandbox = Some(params["threadSettings"]["sandboxPolicy"].clone());
        Ok(())
    }

    fn on_request_resolved(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        params: &Value,
    ) {
        let native_id = &params["requestId"];
        let key = serde_json::to_string(native_id).unwrap();
        if self.approvals.remove(&key).is_some() {
            let _ = events.send(ProviderEvent::RequestResolved { reference: key });
        } else if params.get("threadId").and_then(Value::as_str) == Some(self.thread_id.as_str()) {
            let reference = self
                .questions
                .iter()
                .find(|(_, request)| {
                    request.id == *native_id
                        && request.thread_id == self.thread_id
                        && request.turn_id == self.turn_id
                        && !request.item_id.is_empty()
                })
                .map(|(reference, _)| reference.clone());
            if let Some(reference) = reference {
                self.questions.remove(&reference);
                // This notification retires the path, but has no answer outcome,
                // even if it arrived after a successful response write.
                let _ = events.send(ProviderEvent::RequestExpired { reference });
            }
        }
    }

    fn on_text_delta(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        method: &str,
        params: &Value,
    ) -> Result<(), String> {
        if method == "item/plan/delta"
            && (params["threadId"].as_str() != Some(self.thread_id.as_str())
                || params["turnId"].as_str() != Some(self.turn_id.as_str()))
        {
            return Err("Codex plan delta has no matching thread and Turn".into());
        }
        let reference = str_field(params, "itemId")?.to_string();
        let mut text = str_field(params, "delta")?.to_string();
        let kind = if method == "item/plan/delta" {
            ItemKind::Plan
        } else if method == "item/agentMessage/delta" {
            ItemKind::AssistantMessage
        } else {
            ItemKind::Reasoning
        };
        if kind == ItemKind::Reasoning {
            let retained = self
                .items
                .entry(reference.clone())
                .or_insert_with(|| RetainedItem::Reasoning(String::new()));
            if let RetainedItem::Reasoning(streamed) = retained {
                if streamed.trim().is_empty() {
                    streamed.push_str(&text);
                    if streamed.trim().is_empty() {
                        return Ok(());
                    }
                    // Preserve the original leading whitespace once there is text.
                    text = streamed.clone();
                } else {
                    streamed.push_str(&text);
                }
            }
        } else {
            // A bare output delta can introduce a command, so retain identities
            // already observed through another kind of item.
            self.items
                .entry(reference.clone())
                .or_insert(RetainedItem::Seen);
        }
        let _ = events.send(ProviderEvent::ItemDelta {
            reference,
            item_kind: kind,
            text,
        });
        Ok(())
    }

    fn on_output_delta(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        params: &Value,
    ) -> Result<(), String> {
        let reference = str_field(params, "itemId")?.to_string();
        let delta = str_field(params, "delta")?;
        let item = self
            .items
            .entry(reference.clone())
            .or_insert_with(|| RetainedItem::Command {
                output: CommandOutput::Live(CommandOutputTail::default()),
                action: None,
                title: String::new(),
            });
        if let RetainedItem::Command {
            output: CommandOutput::Live(output),
            ..
        } = item
        {
            let trim_start_bytes = output.append(delta);
            let _ = events.send(ProviderEvent::OutputDelta {
                reference,
                text: delta.to_string(),
                trim_start_bytes,
            });
        }
        Ok(())
    }

    fn on_item(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        method: &str,
        params: &Value,
    ) -> Result<(), String> {
        let native = &params["item"];
        let reference = str_field(native, "id")?.to_string();
        if self.compaction && native["type"] == "contextCompaction" {
            // The compaction Turn's own notice settles instead of a new one.
            if method == "item/completed" {
                let _ = events.send(ProviderEvent::Compacted {
                    tokens_before: None,
                    tokens_after: None,
                });
            }
            return Ok(());
        }
        if let Some((kind, mut text, work)) = normalize_item(
            native,
            self.items.get(&reference),
            method == "item/completed",
            &self.workspace,
        )? {
            if kind == ItemKind::AssistantMessage && method == "item/completed" {
                self.async_questions.take_prose(&reference, &mut text);
            }
            let settled = method == "item/completed" && terminal_item_completed(native);
            self.items.insert(
                reference.clone(),
                RetainedItem::from_update(kind, &text, work.as_ref(), settled),
            );
            let _ = events.send(ProviderEvent::ItemUpdated {
                // A notice records observed unsupported activity, not its work outcome,
                // and an image view has no duration: both are complete when they appear.
                completed: if matches!(kind, ItemKind::McpToolCall | ItemKind::WebSearch) {
                    activity_completed(work.as_ref())
                } else {
                    kind == ItemKind::Notice
                        || method == "item/completed"
                        || native["type"] == "imageView"
                },
                reference,
                item_kind: kind,
                text,
                work,
            });
        }
        Ok(())
    }

    fn on_turn_completed(
        &mut self,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        params: &Value,
    ) -> Result<Outcome, String> {
        let turn = &params["turn"];
        if str_field(turn, "id")? != self.turn_id {
            return Err("Codex terminal belongs to another Turn".into());
        }
        if let Some(final_items) = turn["items"].as_array() {
            for item in final_items {
                if self.compaction && item["type"] == "contextCompaction" {
                    continue;
                }
                let reference = str_field(item, "id")?.to_string();
                if self.async_questions.contains(&reference) {
                    continue;
                }
                if let Some((kind, mut text, work)) =
                    normalize_item(item, self.items.get(&reference), false, &self.workspace)?
                {
                    let unfinished = kind == ItemKind::AssistantMessage
                        && self.async_questions.take_prose(&reference, &mut text);
                    let _ = events.send(ProviderEvent::ItemUpdated {
                        completed: if matches!(kind, ItemKind::McpToolCall | ItemKind::WebSearch) {
                            activity_completed(work.as_ref())
                        } else {
                            !unfinished && terminal_item_completed(item)
                        },
                        reference,
                        item_kind: kind,
                        text,
                        work,
                    });
                }
            }
        }
        // A compaction runs no work under the selected mode.
        if turn["status"] == "completed" && self.confirmed_sandbox.is_none() && !self.compaction {
            return Err("Codex did not confirm the selected work mode".into());
        }
        Ok(match str_field(turn, "status")? {
            "completed" => Outcome::Completed,
            "interrupted" => Outcome::Interrupted,
            "failed" => {
                let error = &turn["error"];
                let info = &error["codexErrorInfo"];
                // The completion's own kind decides; a missing one keeps the
                // fatal notification's limit, as T3 Code does.
                let limited = usage_limits::is_limit_error(info)
                    || (info.is_null() && self.limit_message.is_some());
                Outcome::Failed {
                    detail: None,
                    limit: limited.then(TurnLimit::default),
                    message: match self.limit_message.take() {
                        Some(message) if limited && !usage_limits::is_limit_error(info) => message,
                        _ if limited => limit_message(error),
                        _ => error["message"]
                            .as_str()
                            .unwrap_or("Codex turn failed")
                            .into(),
                    },
                }
            }
            other => {
                return Err(format!("Codex terminal has nonterminal status {other}"));
            }
        })
    }
}

type ItemProjection = (ItemKind, String, Option<WorkItem>);

/// State needed to resolve later notifications and file approval requests.
enum RetainedItem {
    Seen,
    Reasoning(String),
    FilePaths(String),
    Command {
        output: CommandOutput,
        action: Option<ToolAction>,
        title: String,
    },
    Activity(ItemProjection),
}

/// What a later notification about a command may need of its output.
enum CommandOutput {
    /// Still running: the tail its deltas build.
    Live(CommandOutputTail),
    /// Completed and handed to the engine whole, so not kept here for the rest
    /// of the Turn. A later update that repeats less than that is skipped.
    Settled {
        #[allow(dead_code)]
        dropped_bytes: u32,
        retained_bytes: usize,
    },
}

impl RetainedItem {
    fn from_update(kind: ItemKind, text: &str, work: Option<&WorkItem>, settled: bool) -> Self {
        match (kind, work) {
            (ItemKind::FileChange, Some(work)) => Self::FilePaths(
                work.changes
                    .iter()
                    .map(|change| change.path.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            (ItemKind::Reasoning, _) => Self::Reasoning(text.to_owned()),
            (ItemKind::CommandExecution, Some(work)) => Self::Command {
                output: if settled {
                    CommandOutput::Settled {
                        dropped_bytes: work.output_dropped_bytes,
                        retained_bytes: work.output.len(),
                    }
                } else {
                    CommandOutput::Live(CommandOutputTail::from_output(
                        work.output.clone(),
                        work.output_dropped_bytes,
                    ))
                },
                action: work.action.clone(),
                title: work.title.clone(),
            },
            (ItemKind::McpToolCall | ItemKind::WebSearch, Some(work)) => {
                Self::Activity((kind, text.to_owned(), Some(work.clone())))
            }
            _ => Self::Seen,
        }
    }

    fn activity(&self) -> Option<&ItemProjection> {
        match self {
            Self::Activity(activity) => Some(activity),
            _ => None,
        }
    }
}

// Keep the newest UTF-8 boundary-aligned tail, and account for dropped bytes.
const OUTPUT_LIMIT: usize = runtime_job::FRAME_LIMIT;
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
/// The command's output and what was dropped from its start. `None` when it
/// already completed with more than this notification carries.
fn command_output(aggregate: Option<&str>, prior: Option<&RetainedItem>) -> Option<(String, u32)> {
    let previous = match prior {
        Some(RetainedItem::Command { output, .. }) => Some(output),
        _ => None,
    };
    // A complete authoritative output replaces deltas. Once a completion was
    // handed on, a later aggregate replaces it only if it carries more: a
    // terminal replay with a shorter or empty string never overwrites it.
    if let Some(full) = aggregate
        && match previous {
            Some(CommandOutput::Settled { retained_bytes, .. }) => {
                full.len() > *retained_bytes || full.len() > OUTPUT_LIMIT
            }
            Some(CommandOutput::Live(output)) => {
                full.len() > OUTPUT_LIMIT || output.dropped_bytes() == 0
            }
            None => true,
        }
    {
        let cut = full.ceil_char_boundary(full.len().saturating_sub(OUTPUT_LIMIT));
        return Some((full[cut..].to_owned(), cut as u32));
    }
    match previous {
        Some(CommandOutput::Live(output)) => Some(output.materialize()),
        Some(CommandOutput::Settled { .. }) => None,
        None => Some(Default::default()),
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

fn activity_completed(work: Option<&WorkItem>) -> bool {
    work.is_some_and(|work| work.status != WorkStatus::Running)
}

fn reasoning_text(native: &Value, prior: Option<&RetainedItem>) -> Option<String> {
    ["summary", "content"]
        .into_iter()
        .filter_map(|key| native[key].as_array())
        .map(|parts| {
            parts
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .find(|text| !text.trim().is_empty())
        .or_else(|| match prior {
            Some(RetainedItem::Reasoning(text)) if !text.trim().is_empty() => Some(text.clone()),
            _ => None,
        })
}

fn file_change(native: &Value, status: WorkStatus, workspace: &Path) -> Result<WorkItem, String> {
    let changes = native["changes"]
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
        .collect::<Result<Vec<_>, String>>()?;
    let kind = if !changes.is_empty() && changes.iter().all(|change| change.change == "add") {
        ToolActionKind::Create
    } else {
        ToolActionKind::Edit
    };
    let target = match changes.as_slice() {
        [one] => Path::new(&one.path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&one.path),
        _ => "",
    };
    let mut action = ToolAction::new(kind, target, None);
    if let [one] = changes.as_slice()
        && one.change != "delete"
        && !one.path.trim().is_empty()
    {
        action.path = Some(command_action::relative(&one.path, Some(workspace)));
    }
    Ok(WorkItem {
        title: target.to_owned(),
        status,
        output: String::new(),
        output_dropped_bytes: 0,
        action: Some(action),
        changes,
    })
}

fn image_view(native: &Value, workspace: &Path) -> WorkItem {
    let path = native["path"].as_str().unwrap_or("").trim();
    let target = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let mut action = ToolAction::new(ToolActionKind::Read, target, None);
    if !path.is_empty() {
        action.path = Some(command_action::relative(path, Some(workspace)));
    }
    WorkItem {
        title: target.to_owned(),
        // Codex reports the view without a status; it has happened once the item exists.
        status: WorkStatus::Succeeded,
        output: String::new(),
        output_dropped_bytes: 0,
        action: Some(action),
        changes: vec![],
    }
}

fn normalize_item(
    native: &Value,
    prior: Option<&RetainedItem>,
    completion_event: bool,
    workspace: &Path,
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
        "reasoning" => reasoning_text(native, prior).map(|text| (ItemKind::Reasoning, text, None)),
        "commandExecution" => {
            let Some((output, output_dropped_bytes)) =
                command_output(native["aggregatedOutput"].as_str(), prior)
            else {
                return Ok(None);
            };
            let mut title = text("command");
            let mut previous_action = None;
            if let Some(RetainedItem::Command {
                action,
                title: previous_title,
                ..
            }) = prior
            {
                if title.is_empty() {
                    title.clone_from(previous_title);
                }
                previous_action = action.as_ref();
            }
            let mut action =
                command_action::command_action(native, &title, previous_action, workspace);
            if let Some(action) = &mut action {
                let whole = |key: &str| native[key].as_i64();
                action.exit_code = whole("exitCode").and_then(|code| i32::try_from(code).ok());
                action.duration_ms = whole("durationMs").and_then(|ms| u32::try_from(ms).ok());
            }
            Some((
                ItemKind::CommandExecution,
                String::new(),
                Some(WorkItem {
                    title,
                    status,
                    output,
                    output_dropped_bytes,
                    action,
                    changes: vec![],
                }),
            ))
        }
        "fileChange" => Some((
            ItemKind::FileChange,
            String::new(),
            Some(file_change(native, status, workspace)?),
        )),
        "mcpToolCall" => Some(tool_activity::mcp(
            native,
            prior.and_then(RetainedItem::activity),
            completion_event,
        )),
        "webSearch" => Some(tool_activity::web(
            native,
            prior.and_then(RetainedItem::activity),
            completion_event,
        )),
        "functionCallOutput" => Some((
            ItemKind::Tool,
            String::new(),
            Some(WorkItem {
                title: text("name"),
                status: WorkStatus::Succeeded,
                output: bytebite_code_provider::tool_output::readable(&native["output"]),
                output_dropped_bytes: 0,
                action: None,
                changes: vec![],
            }),
        )),
        // The model looked at an image file. It reads like any other file read.
        "imageView" => Some((
            ItemKind::Tool,
            String::new(),
            Some(image_view(native, workspace)),
        )),
        // A subagent's own compaction, in that subagent's work. A notice is complete when it
        // appears, so it is written once the compaction has finished. The Turn's own is an
        // `InlineCompaction`, and its replay as the Turn ends adds nothing.
        "contextCompaction" => {
            completion_event.then(|| (ItemKind::Notice, "Context compacted".into(), None))
        }
        // A pause the model chose; T3 Code shows nothing for it either.
        "sleep" => None,
        _ => Some((ItemKind::Notice, format!("Codex activity: {kind}"), None)),
    })
}

/// Stop of the parent also interrupts each running child Turn (GEN-68). Its response is
/// not the parent's control result.
mod subagent_interrupt {
    use super::TurnConnection;
    use serde_json::json;

    pub const PREFIX: &str = "bytebite-code:interrupt-child:";

    pub async fn send(runtime: &mut TurnConnection, thread: &str, turn: &str) {
        let _ = runtime
            .write(&json!({
                "id": format!("{PREFIX}{thread}"),
                "method": "turn/interrupt",
                "params": {"threadId": thread, "turnId": turn},
            }))
            .await;
    }
}

#[test]
fn codex_advertises_the_supported_operations_only() {
    let codex = CodexProvider::new(std::path::PathBuf::from("/not-started/codex"));
    let available = codex.descriptor().capabilities;
    assert!(
        available.continuation && available.interrupt && available.approvals && available.questions
    );
    assert!(available.steering && available.attachments && !available.rollback && available.fork);
}

#[cfg(test)]
mod inspection_version_tests {
    use super::inspection_version;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test]
    async fn a_title_inspection_reuses_a_known_native_version_and_probes_on_failure() {
        let known_calls = AtomicU32::new(0);
        let probes = AtomicU32::new(0);
        let result = inspection_version(
            true,
            async {
                known_calls.fetch_add(1, Ordering::SeqCst);
                Ok("0.167.0".into())
            },
            async {
                probes.fetch_add(1, Ordering::SeqCst);
                Ok("probed".into())
            },
        )
        .await;
        assert_eq!(result.unwrap(), "0.167.0");
        assert_eq!(
            (
                known_calls.load(Ordering::SeqCst),
                probes.load(Ordering::SeqCst)
            ),
            (1, 0)
        );

        let result = inspection_version(true, async { Err("not cached".into()) }, async {
            probes.fetch_add(1, Ordering::SeqCst);
            Ok("0.168.0".into())
        })
        .await;
        assert_eq!(result.unwrap(), "0.168.0");
        assert_eq!(probes.load(Ordering::SeqCst), 1);

        let result = inspection_version(
            false,
            async {
                known_calls.fetch_add(1, Ordering::SeqCst);
                Ok("0.167.0".into())
            },
            async {
                probes.fetch_add(1, Ordering::SeqCst);
                Ok("fresh".into())
            },
        )
        .await;
        assert_eq!(result.unwrap(), "fresh");
        assert_eq!(known_calls.load(Ordering::SeqCst), 1);
        assert_eq!(probes.load(Ordering::SeqCst), 2);
    }
}

#[cfg(test)]
mod file_change_tests {
    use super::*;

    /// Codex names a changed file by its absolute path, spelled with the
    /// platform's own separators; inside the workspace it reads relative and
    /// `/`-separated, as on macOS.
    #[test]
    fn a_change_named_with_the_platforms_separators_reads_relative_with_slashes() {
        let workspace = std::env::temp_dir().join("workspace");
        let changed = workspace.join("src").join("updated.txt");
        let item = json!({"changes":[{"path":changed,"kind":{"type":"update"}}]});
        let work = file_change(&item, WorkStatus::Succeeded, &workspace).unwrap();
        let action = work.action.unwrap();
        assert_eq!(action.target, "updated.txt");
        assert_eq!(action.path.as_deref(), Some("src/updated.txt"));
    }

    #[test]
    fn a_single_change_keeps_its_basename_and_its_openable_path() {
        let workspace = Path::new("/work/app");
        for (path, change, expected) in [
            (
                "/work/app/apps/desktop/package.json",
                "update",
                Some("apps/desktop/package.json"),
            ),
            (
                "apps/desktop/package.json",
                "add",
                Some("apps/desktop/package.json"),
            ),
            (
                "/elsewhere/package.json",
                "update",
                Some("/elsewhere/package.json"),
            ),
            ("/work/app/apps/desktop/package.json", "delete", None),
        ] {
            let item = json!({"changes":[{"path":path,"kind":{"type":change}}]});
            let work = file_change(&item, WorkStatus::Succeeded, workspace).unwrap();
            let action = work.action.unwrap();
            assert_eq!(action.target, "package.json");
            assert_eq!(action.path.as_deref(), expected);
        }
    }

    #[test]
    fn an_image_view_reads_as_a_finished_file_read_not_a_notice() {
        let workspace = Path::new("/work/app");
        let item = json!({"type":"imageView","id":"view-1","path":"/work/app/artifacts/shot.png"});
        let (kind, text, work) = normalize_item(&item, None, false, workspace)
            .unwrap()
            .unwrap();
        assert_eq!(kind, ItemKind::Tool);
        assert!(text.is_empty());
        let work = work.unwrap();
        assert_eq!(work.status, WorkStatus::Succeeded);
        let action = work.action.unwrap();
        assert_eq!(action.kind, ToolActionKind::Read);
        assert_eq!(action.target, "shot.png");
        assert_eq!(action.path.as_deref(), Some("artifacts/shot.png"));
    }

    /// The Turn's end repeats its Items. A completed command's output is no
    /// longer held here, so a repeat that carries less of it changes nothing.
    #[test]
    fn a_repeat_of_a_completed_command_never_shortens_its_output() {
        let workspace = Path::new("/work/app");
        let command = |status: &str, output: Value| {
            json!({"type":"commandExecution","id":"c","command":"seq 9","status":status,
                "exitCode":0,"aggregatedOutput":output})
        };
        let settle = |output: Value, prior: Option<&RetainedItem>| {
            let (kind, text, work) =
                normalize_item(&command("completed", output), prior, true, workspace)
                    .unwrap()
                    .unwrap();
            let retained = RetainedItem::from_update(kind, &text, work.as_ref(), true);
            (work.unwrap(), retained)
        };
        // Streamed output only: the completion carries it once, a repeat none.
        let mut tail = CommandOutputTail::default();
        tail.append("streamed");
        let streamed = RetainedItem::Command {
            output: CommandOutput::Live(tail),
            action: None,
            title: "seq 9".into(),
        };
        let (work, retained) = settle(Value::Null, Some(&streamed));
        assert_eq!(work.output, "streamed");
        let repeat = |output: Value, retained: &RetainedItem| {
            normalize_item(
                &command("completed", output),
                Some(retained),
                false,
                workspace,
            )
            .unwrap()
            .map(|(_, _, work)| work.unwrap())
        };
        assert!(repeat(Value::Null, &retained).is_none());
        // A replay with an empty or shorter aggregate never shortens it.
        assert!(repeat(json!(""), &retained).is_none());
        assert!(repeat(json!("all"), &retained).is_none());
        // A longer whole aggregate still replaces it.
        assert_eq!(
            repeat(json!("streamed again"), &retained).unwrap().output,
            "streamed again"
        );
        // A short completed output is protected from a shorter replay too.
        let (work, retained) = settle(json!("short"), None);
        assert_eq!(work.output, "short");
        assert!(repeat(json!(""), &retained).is_none());
        assert!(repeat(json!("th"), &retained).is_none());
        assert_eq!(
            repeat(json!("shorter"), &retained).unwrap().output,
            "shorter"
        );
        // Of a truncated output only another over the limit is as much.
        let long = "x".repeat(OUTPUT_LIMIT + 3);
        let (work, retained) = settle(json!(long), None);
        assert_eq!(
            (work.output.len(), work.output_dropped_bytes),
            (OUTPUT_LIMIT, 3)
        );
        assert!(repeat(json!("short"), &retained).is_none());
        assert_eq!(
            repeat(json!(long), &retained).unwrap().output_dropped_bytes,
            3
        );
        // Nothing of the output stays behind for the rest of the Turn.
        assert!(matches!(
            retained,
            RetainedItem::Command {
                output: CommandOutput::Settled {
                    dropped_bytes: 3,
                    retained_bytes,
                },
                ..
            } if retained_bytes == OUTPUT_LIMIT
        ));
    }

    #[test]
    fn compaction_reads_in_words_and_a_sleep_adds_no_row() {
        let workspace = Path::new("/work/app");
        let compaction = json!({"type":"contextCompaction","id":"compact-1"});
        assert!(
            normalize_item(&compaction, None, false, workspace)
                .unwrap()
                .is_none()
        );
        let (kind, text, work) = normalize_item(&compaction, None, true, workspace)
            .unwrap()
            .unwrap();
        assert_eq!(
            (kind, text.as_str(), work.is_none()),
            (ItemKind::Notice, "Context compacted", true)
        );
        let sleep = json!({"type":"sleep","id":"sleep-1","durationMs":5000});
        assert!(
            normalize_item(&sleep, None, true, workspace)
                .unwrap()
                .is_none()
        );
    }
}
