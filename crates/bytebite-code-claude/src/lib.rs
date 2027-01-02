mod attached_input;
mod background_task;
mod command_catalog;
mod compaction;
mod compatibility;
mod extensions;
mod external_history;
mod hosted_tool;
mod mcp_approval;
mod model_name;
mod models_cache;
mod process_policy;
mod prompt_result;
mod request;
mod runtime;
mod steering;
mod stream;
mod subagent;
mod title;
mod tool_action;
mod turn_progress;
mod turn_settings;
mod usage_history;
mod usage_limits;
use async_trait::async_trait;
use bytebite_code_contracts::{
    InteractionMode, ItemKind, ModelInfo, ModelMode, ModelSelection, PermissionLevel,
    ProviderAvailability, ProviderCapabilities, ToolAction, WorkItem, WorkModeCatalog, WorkModes,
    WorkStatus, path_spelling,
};
use bytebite_code_provider::InspectionError;
use bytebite_code_provider::{
    AttachmentStatus, Provider, ProviderControl, ProviderDescriptor, ProviderRuntime,
    ProviderVersion, RuntimeLaunch, RuntimeRegistry, TurnEnd, TurnRequest,
    execution::{FollowupSettings, PromptReadiness, RuntimeActivity},
    is_agent_tool,
    protocol::{Outcome, ProviderEvent, SteerResult},
};
use bytebite_code_runtime::{
    Job, ProbeFailure, ProviderExecutable, SelectedExecutable, with_cleanup_error,
};
use runtime::Runtime;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{self, Instant},
};
use uuid::Uuid;

pub use bytebite_code_runtime::ExecutableSearch;
const CLAUDE_EXECUTABLE: ProviderExecutable = ProviderExecutable {
    binary: "claude",
    product: "Claude Code",
    home_folders: &[".local/bin", "bin"],
    names_searched_folders: true,
};
#[derive(Clone, Copy, Default)]
pub enum Mode {
    #[default]
    Manual,
    ReadOnly,
    Auto,
    Plan,
    FullAccess,
}
impl Mode {
    fn selected(modes: Option<&WorkModes>, legacy: Self) -> Result<Self, String> {
        let Some(modes) = modes else {
            return Ok(legacy);
        };
        let execution = match modes.runtime_mode.as_str() {
            "manual" => Self::Manual,
            "read-only" => Self::ReadOnly,
            "auto" => Self::Auto,
            "full-access" => Self::FullAccess,
            _ => return Err("Unsupported Claude permission mode".into()),
        };
        Ok(match modes.interaction_mode {
            InteractionMode::Default => execution,
            InteractionMode::Plan if matches!(execution, Self::ReadOnly) => Self::ReadOnly,
            InteractionMode::Plan => Self::Plan,
        })
    }
    fn flag(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::ReadOnly => "dontAsk",
            Self::Auto => "auto",
            Self::Plan => "plan",
            Self::FullAccess => "bypassPermissions",
        }
    }
    fn reported(self) -> &'static str {
        match self {
            Self::Manual => "default",
            _ => self.flag(),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Manual => "Ask",
            Self::ReadOnly => "Read only",
            Self::Auto => "Auto",
            Self::Plan => "Plan",
            Self::FullAccess => "Full access",
        }
    }
    fn tool_restrictions(self) -> &'static str {
        match self {
            Self::ReadOnly => {
                "EnterPlanMode,ExitPlanMode,Write,Edit,NotebookEdit,Bash,PowerShell,Agent"
            }
            Self::Plan => "EnterPlanMode",
            _ => "EnterPlanMode,ExitPlanMode",
        }
    }
}
/// The allowed-tools rule for the app's agent endpoint (GEN-300). Plan mode
/// asks for the endpoint's tools even so; the Turn allows those itself.
const AGENT_TOOLS_RULE: &str = "mcp__bytebite-code__*";

#[derive(Clone)]
pub struct ClaudeProvider {
    executable: SelectedExecutable,
    home: Option<PathBuf>,
    prepared: Arc<Mutex<Option<Result<String, String>>>>,
    mode: Mode,
    context_windows: turn_progress::ContextWindows,
}
impl ClaudeProvider {
    pub fn installed(search: ExecutableSearch) -> Self {
        Self {
            executable: SelectedExecutable::installed("Claude", &CLAUDE_EXECUTABLE, search),
            home: None,
            prepared: Arc::new(Mutex::new(None)),
            mode: Mode::Manual,
            context_windows: Default::default(),
        }
    }
    pub fn new(executable: PathBuf) -> Self {
        Self {
            executable: SelectedExecutable::configured("Claude", &CLAUDE_EXECUTABLE, executable),
            home: None,
            prepared: Arc::new(Mutex::new(None)),
            mode: Mode::Manual,
            context_windows: Default::default(),
        }
    }
    pub fn with_mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }
    /// Select a native Claude config directory for this instance. Pass an absolute, canonical path.
    pub fn with_home(mut self, home: PathBuf) -> Self {
        self.home = Some(home);
        self.executable = self.executable.detached();
        self.prepared = Arc::new(Mutex::new(None));
        self
    }

    fn home_environment(&self) -> Option<(&'static str, &Path)> {
        self.home.as_deref().map(|home| ("CLAUDE_CONFIG_DIR", home))
    }

    /// What `--version` prints now, for a check the user or an update asked for.
    async fn check_version(
        &self,
        executable: &Path,
        workspace: &Path,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<String, String> {
        let probe = version(executable, workspace, registry, self.home_environment());
        CLAUDE_EXECUTABLE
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
        CLAUDE_EXECUTABLE
            .known_version(executable, self.home.as_deref(), probe)
            .await
    }
}
async fn probe(
    executable: &Path,
    workspace: &Path,
    args: &[&str],
    registry: Option<Arc<dyn RuntimeRegistry>>,
    home_environment: Option<(&str, &Path)>,
) -> Result<Vec<u8>, String> {
    bytebite_code_runtime::probe_bounded(
        executable,
        workspace,
        args,
        registry,
        home_environment,
        bytebite_code_runtime::PROBE_OUTPUT_LIMIT,
        process_policy::POLICY,
        probe_failure,
        |output| {
            if !output.success {
                if args == ["auth", "status", "--json"]
                    && serde_json::from_slice::<Value>(&output.bytes)
                        .is_ok_and(|value| value["loggedIn"] == false)
                {
                    return Ok(output.bytes);
                }
                return Err("Claude check failed".into());
            }
            Ok(output.bytes)
        },
    )
    .await
}
fn probe_failure(failure: ProbeFailure) -> String {
    failure.check_message("Claude", "64 KiB")
}
async fn version(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
    home_environment: Option<(&str, &Path)>,
) -> Result<String, String> {
    let data = probe(
        executable,
        workspace,
        &["--version"],
        registry,
        home_environment,
    )
    .await?;
    let v = String::from_utf8(data)
        .map_err(|_| "Claude version is not UTF-8")?
        .trim()
        .to_string();
    if v.is_empty() {
        Err("Claude version is empty".into())
    } else {
        Ok(v)
    }
}
fn verify_mode(init: &Value, mode: Mode) -> Result<(), String> {
    if init["current_permission_mode"] != mode.reported() {
        return Err(format!(
            "Claude permission mode mismatch: requested {}, reported {}",
            mode.reported(),
            init["current_permission_mode"]
        ));
    }
    Ok(())
}
fn models(init: &Value) -> Result<Vec<ModelInfo>, String> {
    let raw = init["models"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= 1000)
        .ok_or("Claude model catalog is invalid")?;
    let models = raw
        .iter()
        // A model without effort levels (Haiku 4.5 lists none) cannot start: every Claude run
        // passes an effort. Skip null or empty effort lists instead of failing the catalog.
        .filter(|m| {
            !m["supportedEffortLevels"].is_null()
                && m["supportedEffortLevels"]
                    .as_array()
                    .is_none_or(|levels| !levels.is_empty())
        })
        .map(|m| {
            let id = m["value"].as_str().ok_or("Claude model missing value")?;
            let efforts = m["supportedEffortLevels"]
                .as_array()
                .ok_or("Claude model missing efforts")?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(String::from)
                        .ok_or("Claude model effort invalid".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            if efforts.is_empty() || efforts.iter().any(|effort| effort.is_empty()) {
                return Err("Claude model has no usable effort levels".into());
            }
            let default_effort = if efforts.iter().any(|v| v == "medium") {
                "medium".to_string()
            } else {
                efforts.first().cloned().unwrap_or_default()
            };
            Ok(ModelInfo {
                id: id.into(),
                label: model_name::model_name(
                    m["displayName"]
                        .as_str()
                        .ok_or("Claude model missing display name")?,
                    m["resolvedModel"].as_str(),
                ),
                efforts,
                default_effort,
                is_default: id == "default",
                modes: vec![],
                source: None,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if models.is_empty() {
        return Err("Claude lists no model with effort levels".into());
    }
    Ok(models)
}
#[async_trait]
impl Provider for ClaudeProvider {
    fn extension_home(&self) -> Option<PathBuf> {
        if self.home.is_none()
            && std::env::var_os("CLAUDE_CONFIG_DIR")
                .is_some_and(|dir| !dir.is_empty() && !std::path::Path::new(&dir).is_absolute())
        {
            return None;
        }
        self.configuration_directory(std::path::Path::new(""))
    }
    fn plugin_market(&self) -> Option<bytebite_code_contracts::PluginMarket> {
        Some(bytebite_code_contracts::PluginMarket::Claude)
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
            Some(c) => match c.action {
                Install => &[
                    "plugin",
                    "install",
                    &c.selector,
                    "--scope",
                    "user",
                    "--json",
                ],
                Update => &["plugin", "update", &c.selector, "--scope", "user", "--json"],
                _ => return Err(marketplace::STALE.into()),
            },
        };
        let executable = self
            .executable
            .resolve()
            .await
            .map_err(|_| "The harness executable is unavailable.")?;
        let bytes = bytebite_code_runtime::plugin_command(
            &executable,
            workspace,
            arguments,
            registry,
            self.home_environment(),
            process_policy::POLICY,
            change.is_some(),
        )
        .await?;
        if let Some(change) = change {
            let result: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|_| marketplace::INVALID)?;
            if result["outcome"] != "ok"
                || result["pluginId"] != change.selector
                || result["scope"] != "user"
            {
                return Err("Check the plugin in Claude Code before retrying.".into());
            }
            return Ok(Vec::new());
        }
        marketplace::directory(&bytes, bytebite_code_contracts::PluginMarket::Claude)
    }
    async fn change_server(
        &self,
        workspace: &std::path::Path,
        change: &bytebite_code_provider::extensions::ServerChange,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Result<(), String> {
        use bytebite_code_provider::extensions::ServerChange::*;
        let arguments: &[&str] = match change {
            Add { name, url } => &[
                "mcp",
                "add",
                "--transport",
                "http",
                "--scope",
                "user",
                name,
                url,
            ],
            Remove { name } => &["mcp", "remove", "--scope", "user", name],
        };
        let executable = self
            .executable
            .resolve()
            .await
            .map_err(|_| "The harness executable is unavailable.")?;
        bytebite_code_runtime::plugin_command(
            &executable,
            workspace,
            arguments,
            registry,
            self.home_environment(),
            process_policy::POLICY,
            true,
        )
        .await
        .map(|_| ())
    }
    fn signs_in_to_servers(&self) -> bool {
        bytebite_code_runtime::TERMINAL_SIGN_IN
    }
    async fn sign_in_to_server(
        &self,
        workspace: &std::path::Path,
        name: &str,
        request: bytebite_code_provider::sign_in::SignInRequest,
    ) -> Result<(), String> {
        let executable = self
            .executable
            .resolve()
            .await
            .map_err(|_| "The harness executable is unavailable.")?;
        bytebite_code_runtime::server_sign_in(
            &executable,
            workspace,
            &["mcp", "login", name],
            true,
            self.home_environment(),
            process_policy::SIGN_IN_POLICY,
            request,
        )
        .await
    }
    fn extension_sources(&self) -> &'static [bytebite_code_provider::extensions::ExtensionSource] {
        if self.home.is_some()
            || std::env::var_os("CLAUDE_CONFIG_DIR").is_some_and(|dir| !dir.is_empty())
        {
            extensions::DIRECTORY_SOURCES
        } else {
            extensions::SOURCES
        }
    }

    /// Inside the 300 s tool timeout the launch sets (`MCP_TOOL_TIMEOUT`).
    fn agent_call_seconds(&self) -> u32 {
        240
    }

    fn configuration_directory(&self, workspace: &std::path::Path) -> Option<PathBuf> {
        bytebite_code_runtime::configuration_directory(
            self.home.as_deref(),
            "CLAUDE_CONFIG_DIR",
            ".claude",
            workspace,
        )
    }

    fn runtime_reuse_key(
        &self,
        launch: &RuntimeLaunch,
    ) -> Option<bytebite_code_provider::execution::RuntimeReuseKey> {
        let mode = Mode::selected(launch.work_modes.as_ref(), self.mode).ok()?;
        Some(bytebite_code_provider::execution::RuntimeReuseKey {
            executable: self.executable.path(),
            workspace: Some(launch.workspace.clone()),
            config_home: self.configuration_directory(&launch.workspace),
            tool_restrictions: Some(mode.tool_restrictions()),
        })
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        let mut p = self.clone();
        p.executable = self.executable.detached();
        p.prepared = Arc::new(Mutex::new(None));
        Arc::new(p)
    }
    async fn install(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<(), String> {
        use bytebite_code_runtime::provider_installation::{self, Cli};
        let search = self
            .executable
            .search()
            .ok_or("Correct the configured executable path instead.")?;
        provider_installation::install(Cli::Claude, search, &CLAUDE_EXECUTABLE, registry, cancel)
            .await
    }
    async fn installation(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn bytebite_code_provider::maintenance::ProviderInstallation>> {
        use bytebite_code_runtime::provider_installation::{self, Cli};
        let executable = self.executable.locate().await?;
        provider_installation::resolve_with_profile(
            Cli::Claude,
            &executable,
            self.home.as_deref(),
            registry,
        )
        .await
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
        CLAUDE_EXECUTABLE.forget_versions();
        self.executable.refresh();
    }

    /// `claude auth login` in this instance's CLAUDE_CONFIG_DIR, with the email pre-filled. It
    /// opens the browser and exits once the browser returns to its local callback. The address it
    /// prints is the paste-a-code fallback, which needs a terminal, so none is offered.
    async fn sign_in(
        &self,
        request: bytebite_code_provider::sign_in::SignInRequest,
    ) -> Result<(), String> {
        let executable = self.executable.resolve().await?;
        let mut arguments = vec!["auth", "login"];
        let email = request
            .email
            .as_deref()
            .map(str::trim)
            .filter(|email| !email.is_empty());
        if let Some(email) = email {
            arguments.extend(["--email", email]);
        }
        bytebite_code_runtime::sign_in(
            &executable,
            &arguments,
            request.registry,
            self.home_environment(),
            process_policy::SIGN_IN_POLICY,
            bytebite_code_runtime::SIGN_IN_LIMIT,
            request.cancel,
            |_| {},
        )
        .await
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        let result = match self.executable.resolve().await {
            Ok(path) => {
                self.executable.select(path.clone());
                self.known_version(&path, &workspace, registry).await
            }
            Err(e) => Err(e),
        };
        *self.prepared.lock().unwrap() = Some(result.clone());
        result.map(|version| {
            Some(ProviderVersion {
                compatibility: compatibility::classify(&version),
                version,
            })
        })
    }
    fn caps_quiet_runtimes(&self) -> bool {
        true
    }

    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            default_modes: WorkModes {
                runtime_mode: match self.mode {
                    Mode::ReadOnly => "read-only",
                    Mode::Auto => "auto",
                    Mode::FullAccess => "full-access",
                    Mode::Manual | Mode::Plan => "manual",
                }
                .into(),
                interaction_mode: if matches!(self.mode, Mode::Plan) {
                    InteractionMode::Plan
                } else {
                    InteractionMode::Default
                },
            },
            runtime_modes: vec![
                PermissionLevel::ReadOnly.mode(),
                PermissionLevel::ApprovalRequired.mode(),
                PermissionLevel::Auto.mode(),
                PermissionLevel::FullAccess.mode(),
            ],
            supports_plan: true,
            plan_runtime_label: Some("Plan".into()),
        })
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Claude".into(),
            requires_setup: true,
            runtime_mode: self.mode.label().into(),
            capabilities: ProviderCapabilities {
                title_generation: Some(true),
                attachments: true,
                image_steering: Some(true),
                fork: true,
                continuation: true,
                interrupt: true,
                approvals: true,
                questions: true,
                // The user's steer and the app's own input (a delegated task's
                // result, D-79) both enter a working Turn as a `next` frame
                // (D-83).
                steering: true,
                ..Default::default()
            },
        }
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
            layout: TranscriptLayout::Claude,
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
    fn message_refusal(&self, text: &str, _only_text: bool) -> Option<String> {
        command_catalog::refusal(text)
    }
    fn is_compaction(&self, text: &str, only_text: bool) -> bool {
        only_text && compaction::is_command(text)
    }
    fn reads_usage_limits(&self) -> bool {
        true
    }
    async fn read_usage_limits(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<bytebite_code_contracts::UsageLimitsReport, String> {
        self.usage_limits(workspace, registry).await
    }
    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        Job::reap(token)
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
        let (generation, path) = self.executable.check().await?;
        let v = self
            .check_version(&path, &workspace, registry.clone())
            .await?;
        *installed = Some(v.clone());
        let compatibility = compatibility::classify(&v);
        if compatibility.refusal().is_some() {
            return Ok(ProviderAvailability {
                executable: path.to_string_lossy().into(),
                title_unavailable_reason: None,
                version: v,
                compatibility,
                models: Vec::new(),
            });
        }
        let auth = probe(
            &path,
            &workspace,
            &["auth", "status", "--json"],
            registry.clone(),
            self.home_environment(),
        )
        .await
        .inspect_err(|_| CLAUDE_EXECUTABLE.forget_versions())?;
        let auth: Value =
            serde_json::from_slice(&auth).map_err(|_| "Claude authentication status is invalid")?;
        // Only Claude's own `loggedIn: false` says it is signed out, as for a
        // failed status; a status without the field is not read as one
        // (GEN-298, sixth outside review).
        match auth["loggedIn"] {
            Value::Bool(true) => {}
            Value::Bool(false) => {
                return Err(InspectionError::signed_out(
                    "Claude Code is not signed in; sign in from Settings → Providers and retry",
                ));
            }
            _ => return Err("Claude authentication status is invalid".into()),
        }
        let cache = models_cache::watch(self.configuration_directory(&workspace), &auth).await;
        let mut rt = Runtime::spawn(
            &path,
            &workspace,
            &[
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--safe-mode",
                "--strict-mcp-config",
                "--tools",
                "",
                "--no-session-persistence",
                "--permission-mode",
                "manual",
            ],
            registry,
            self.home_environment(),
        )
        .await
        .inspect_err(|_| CLAUDE_EXECUTABLE.forget_versions())?;
        let result = async {
            let init = rt
                .initialize()
                .await
                .inspect_err(|_| CLAUDE_EXECUTABLE.forget_versions())?;
            verify_mode(&init, Mode::Manual)?;
            let mut catalog = models(&init);
            // Claude can answer initialize before its background refresh lands.
            // Keep the original result if a second passive read isn't supported.
            if let Some(cache) = cache
                && cache.refreshed().await
                && let Ok(Ok(fresh)) = time::timeout(Duration::from_secs(2), rt.initialize()).await
                && verify_mode(&fresh, Mode::Manual).is_ok()
                && let Ok(updated) = models(&fresh)
            {
                catalog = Ok(updated);
            }
            let mut catalog = catalog?;
            // Claude says whether workflows are on for this account and
            // machine; a check that gets no answer offers no Ultracode.
            if let Ok(Ok(applied)) =
                time::timeout(Duration::from_secs(2), rt.applied_settings()).await
                && applied["ultracodeAvailable"] == true
            {
                for model in &mut catalog {
                    if model.efforts.iter().any(|effort| effort == "xhigh") {
                        model.modes.push(ModelMode::Ultracode);
                    }
                }
            }
            Ok(ProviderAvailability {
                executable: path.to_string_lossy().into(),
                title_unavailable_reason: None,
                compatibility,
                version: v,
                models: catalog,
            })
        }
        .await;
        let cleanup = rt.cleanup().await;
        let availability = result.map_err(|error| with_cleanup_error(error, &cleanup))?;
        cleanup?;
        self.executable.confirm(generation, path);
        Ok(availability)
    }
    async fn open_runtime(
        &self,
        request: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        let mode = Mode::selected(request.work_modes.as_ref(), self.mode)?;
        let prepared = self.prepared.lock().unwrap().clone();
        let path = self.executable.resolve().await?;
        let v = match prepared {
            Some(v) => v?,
            None => {
                self.known_version(&path, &request.workspace, request.runtime_registry.clone())
                    .await?
            }
        };
        events
            .send(ProviderEvent::VersionDetected { version: v.clone() })
            .map_err(|_| "Engine unavailable")?;
        if let Some(message) = compatibility::classify(&v).refusal() {
            return Err(message.into());
        }
        let effort = request
            .model_selection
            .effort
            .as_deref()
            .ok_or("Claude requires an explicit effort")?;
        let reference = request
            .conversation_reference
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let flag = if request.conversation_reference.is_some() {
            "--resume"
        } else {
            "--session-id"
        };
        let mut settings = json!({"env":{"CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR":"1","CLAUDE_CODE_ENABLE_TODO_TOOLS":"1","MCP_TOOL_TIMEOUT":"300000"}});
        // Written either way, so the user's own Claude settings never turn it on.
        settings["ultracode"] = json!(turn_settings::ultracode(&request.model_selection));
        if matches!(mode, Mode::ReadOnly) {
            settings["disableAllHooks"] = json!(true);
        }
        let settings = settings.to_string();
        let mut args = vec![
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            // A child's own text arrives as frames under its launching call (GEN-68).
            "--forward-subagent-text",
            "--permission-prompt-tool",
            "stdio",
            "--permission-mode",
            mode.flag(),
            "--disallowedTools",
            mode.tool_restrictions(),
            // Make the native task tools available on models such as Haiku.
            "--settings",
            // Claude Code ends a tool call on an HTTP server after 60 s by
            // default; a waiting call on the app's tools is held up to
            // `agent_call_seconds` (verified live: a 90 s call returned).
            // Keep a shell cd from changing the next prompt's system/init cwd.
            &settings,
            "--model",
            &request.model_selection.model,
            "--effort",
            effort,
            flag,
            &reference,
        ];
        if matches!(mode, Mode::ReadOnly) {
            // dontAsk alone still permits actions allowed in user settings.
            args.extend(["--tools", "Read,Glob,Grep", "--strict-mcp-config"]);
        }
        if let Some(fork) = &request.fork {
            args.extend(["--resume", &fork.source, "--fork-session"]);
            if let Some(boundary) = &fork.boundary {
                args.extend(["--resume-session-at", boundary]);
            }
        }
        if request.agent_endpoint.is_some() {
            // The app's own tools never ask: the endpoint enforces the
            // caller's permission ceiling (GEN-300). A rule naming tools, not
            // a secret; the server itself arrives over stdin in `attach`.
            args.extend(["--allowedTools", AGENT_TOOLS_RULE]);
        }
        let runtime = Runtime::spawn(
            &path,
            &request.workspace,
            &args,
            request.runtime_registry.clone(),
            self.home_environment(),
        )
        .await
        .inspect_err(|_| CLAUDE_EXECUTABLE.forget_versions())?;
        if let Some(grant) = &request.agent_endpoint {
            grant.origin.bind(runtime.job.root.root_process());
        }
        let config_dir = self.configuration_directory(&request.workspace);
        Ok(Box::new(AttachedRuntime {
            runtime,
            config_dir,
            settings: turn_settings::Applied::launch(&request.model_selection, mode),
            launch: request,
            reference,
            launch_mode: mode,
            version: v,
            catalog: Value::Null,
            prompted: false,
            echoes_prompt_uuids: false,
            prompt_guard: None,
            verified_settings: None,
            context_windows: self.context_windows.clone(),
            lists: Default::default(),
            steers: Default::default(),
        }))
    }
}

struct AttachedRuntime {
    runtime: Runtime,
    /// Where Claude reads user Skills and plugins, for the slash menu list.
    config_dir: Option<PathBuf>,
    launch: RuntimeLaunch,
    reference: String,
    launch_mode: Mode,
    version: String,
    catalog: Value,
    settings: turn_settings::Applied,
    prompted: bool,
    echoes_prompt_uuids: bool,
    prompt_guard: Option<bytebite_code_provider::execution::PromptGuard>,
    verified_settings: Option<(ModelSelection, Mode)>,
    context_windows: turn_progress::ContextWindows,
    /// Lists Claude reports, read one at a time, latest first.
    lists: bytebite_code_provider::catalog_reports::CatalogReports,
    /// Steers written into the working Turn and not yet taken in.
    steers: steering::Steers,
}

#[async_trait]
impl ProviderRuntime for AttachedRuntime {
    fn set_prompt_guard(&mut self, guard: bytebite_code_provider::execution::PromptGuard) {
        self.prompt_guard = Some(guard);
    }

    fn set_background_channel(
        &mut self,
        channel: bytebite_code_provider::background_task::BackgroundChannel,
    ) {
        self.runtime.tasks.channel = Some(channel);
        self.runtime.tasks.conversation = Some(self.reference.clone());
    }

    async fn attach(
        &mut self,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        self.initialize(controls, events)
            .await
            .inspect_err(|_| CLAUDE_EXECUTABLE.forget_versions())
    }

    async fn apply_followup_settings(
        &mut self,
        request: &TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<FollowupSettings, String> {
        let mode = Mode::selected(request.work_modes.as_ref(), self.launch_mode)?;
        if mode.tool_restrictions() != self.launch_mode.tool_restrictions() {
            return Ok(FollowupSettings::Rejected(format!(
                "Claude permission mode mismatch: requested {}, requires different launch restrictions",
                mode.reported()
            )));
        }
        use runtime::SettingResponse;
        loop {
            if self.runtime.check_for_wake().await?
                && let Some(end) = self.absorb_wake(controls, events).await?
            {
                return Ok(end);
            }
            // A provisional init buffered before a model or permission-mode
            // change belongs to the superseded settings; drop it before
            // applying the new settings so any fresh init arriving during
            // `apply()` is kept and effort-only changes leave `wake_init` intact.
            if !self
                .settings
                .model_or_mode_matches(&request.model_selection, mode)
            {
                self.runtime.tasks.wake_init = None;
            }
            match self
                .settings
                .apply(
                    &mut self.runtime,
                    &self.catalog,
                    &request.model_selection,
                    mode,
                    controls,
                )
                .await?
            {
                SettingResponse::Ready => return Ok(FollowupSettings::Ready),
                SettingResponse::Interrupted => return Ok(FollowupSettings::Interrupted),
                SettingResponse::Rejected(message) => {
                    return Ok(FollowupSettings::Rejected(message));
                }
                SettingResponse::Wake => continue,
            }
        }
    }

    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let result = run_turn(self, &request, controls, events).await;
        self.runtime.task_origin_active = false;
        self.runtime.idle_without_task_owner().await;
        result
    }

    async fn wait_for_activity(&mut self) -> RuntimeActivity {
        self.runtime.wait_for_activity().await
    }

    async fn wait_for_exit(&mut self) -> String {
        loop {
            match self.runtime.wait_for_activity().await {
                RuntimeActivity::Exited(detail) => return detail,
                // This standalone caller has no Turn owner to handle the wake.
                RuntimeActivity::Continuation { .. } => {
                    if let Some(frame) = self.runtime.take_wake_frame()
                        && let Err(error) = self.runtime.refuse_idle_request(&frame).await
                    {
                        return error;
                    }
                }
            }
        }
    }

    async fn continue_turn(
        &mut self,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        self.read_wake(false, controls, events).await
    }

    async fn failure_detail(&mut self) -> Option<String> {
        self.runtime.failure_detail().await
    }

    async fn close(mut self: Box<Self>) -> Result<(), String> {
        // The process gets its exit grace while its output is drained (GEN-298).
        self.runtime
            .cleanup()
            .await
            .map_err(|e| format!("Claude cleanup failed: {e}"))
    }
}
impl AttachedRuntime {
    async fn initialize(
        &mut self,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        let mut init = tokio::select! {
            result = self.runtime.initialize() => result.map_err(|e| format!("Claude {}: {e}", self.version))?,
            control = controls.recv() => {
                let terminal = matches!(control, Some(ProviderControl::Interrupt))
                    .then(|| Outcome::Interrupted.into());
                return Ok(AttachmentStatus::Ended(terminal));
            }
        };
        verify_mode(&init, self.launch_mode)?;
        // Each launch's list keeps the slash menu current at no extra cost.
        let (commands, workspace, config) = (
            init["commands"].take(),
            self.launch.workspace.clone(),
            self.config_dir.clone(),
        );
        self.lists.report(events, move || {
            command_catalog::entries(&commands, &workspace, config.as_deref())
        });
        self.catalog = init["models"].take();
        turn_settings::resolve(&self.catalog, &self.launch.model_selection)?;
        if let Some(grant) = &self.launch.agent_endpoint {
            // The first prompt waits for Claude's reply; Stop and Quit do not.
            tokio::select! {
                result = self.runtime.set_agent_server(&grant.url, &grant.authorization) => {
                    // A refused entry's credential is never accepted.
                    if !result.map_err(|e| format!("Claude {}: {e}", self.version))? {
                        grant.origin.withdraw();
                    }
                }
                control = controls.recv() => {
                    let terminal = matches!(control, Some(ProviderControl::Interrupt))
                        .then(|| Outcome::Interrupted.into());
                    return Ok(AttachmentStatus::Ended(terminal));
                }
            }
        }
        if turn_settings::ultracode(&self.launch.model_selection) {
            tokio::select! {
                result = self.runtime.applied_settings() => {
                    let on = result.map(|applied| applied["ultracode"] == true);
                    if !matches!(on, Ok(true)) {
                        let _ = events.send(ProviderEvent::PromptWithheld);
                    }
                    if !on.map_err(|e| format!("Claude {}: {e}", self.version))? {
                        return Err("Claude did not turn on Ultracode. Turn it off and send the message again.".into());
                    }
                }
                control = controls.recv() => {
                    let terminal = matches!(control, Some(ProviderControl::Interrupt))
                        .then(|| Outcome::Interrupted.into());
                    return Ok(AttachmentStatus::Ended(terminal));
                }
            }
        }
        self.runtime.idle_without_task_owner().await;
        Ok(AttachmentStatus::Ready)
    }

    async fn read_wake(
        &mut self,
        leading: bool,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let (selection, mode) = self
            .verified_settings
            .clone()
            .ok_or("Claude continuation has no verified settings")?;
        let frame = self
            .runtime
            .take_wake_frame()
            .ok_or("Claude continuation has no start frame")?;
        self.runtime.playing_wake = true;
        self.runtime.task_origin_active = true;
        let result = read_turn(
            self,
            ClaudeTurn {
                selection: &selection,
                mode,
                fresh: false,
                prompt: None,
                first_frame: Some(frame),
                leading,
                compaction: false,
            },
            controls,
            events,
        )
        .await;
        self.runtime.task_origin_active = false;
        self.runtime.playing_wake = false;
        result
    }

    /// The user won admission while Claude was waking. Handle that leading
    /// work on the same Turn, then write the user's still-unsent prompt.
    async fn absorb_wake(
        &mut self,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<FollowupSettings>, String> {
        if let Some(observed_at) = self.runtime.wake_observed_at() {
            let _ = events.send(ProviderEvent::LeadingContinuation { observed_at });
        }
        match self.read_wake(true, controls, events).await? {
            Some(end) if end.retain_runtime => match end.outcome {
                Outcome::Completed => Ok(None),
                Outcome::Interrupted => Ok(Some(FollowupSettings::Interrupted)),
                Outcome::Failed { message, .. } => {
                    let _ = events.send(ProviderEvent::ItemUpdated {
                        completed: true,
                        reference: format!("claude-wake-failed:{}", Uuid::new_v4()),
                        item_kind: ItemKind::Notice,
                        text: message,
                        work: None,
                    });
                    Ok(None)
                }
            },
            _ => Err("Claude ended before the user's prompt was sent".into()),
        }
    }
}

fn verify_init(
    frame: &Value,
    workspace: &Path,
    selected_model: &str,
    reference: &str,
    resolved: &str,
    mode: Mode,
) -> Result<(), String> {
    let cwd = frame["cwd"]
        .as_str()
        .ok_or("Claude init missing workspace")?;
    let expected = path_spelling::canonical(workspace)
        .map_err(|e| format!("Claude workspace unavailable: {e}"))?;
    let reported = path_spelling::canonical(cwd)
        .map_err(|e| format!("Claude reported invalid workspace {cwd}: {e}"))?;
    if expected != reported {
        return Err(format!(
            "Claude workspace mismatch: requested {}, reported {}",
            expected.display(),
            reported.display()
        ));
    }
    let model = frame["model"].as_str().unwrap_or("");
    if model != selected_model && model != resolved {
        return Err(format!(
            "Claude model mismatch: requested {selected_model} or {resolved}, reported {model}"
        ));
    }
    let session = frame["session_id"].as_str().unwrap_or("");
    if session != reference {
        return Err(format!(
            "Claude conversation mismatch: requested {reference}, reported {session}"
        ));
    }
    if frame["permissionMode"] != mode.reported() {
        return Err(format!(
            "Claude permission mode mismatch: requested {}, reported {}",
            mode.reported(),
            frame["permissionMode"]
        ));
    }
    Ok(())
}
async fn run_turn(
    attached: &mut AttachedRuntime,
    request: &TurnRequest,
    controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<Option<TurnEnd>, String> {
    let fresh = !attached.prompted && attached.launch.conversation_reference.is_none();
    let mode = Mode::selected(request.work_modes.as_ref(), attached.launch_mode)?;
    let selection = &request.model_selection;
    turn_settings::resolve(&attached.catalog, selection)?;
    if !attached.settings.matches(selection, mode) {
        return Err("Claude settings were not acknowledged before this turn".into());
    }
    // The idle drain itself can report late child activity before any wake.
    if attached.prompted {
        let _ = events.send(ProviderEvent::AwaitingPrompt);
    }
    while attached.runtime.check_for_wake().await? {
        if attached.absorb_wake(controls, events).await?.is_some() {
            return Ok(Some(Outcome::Interrupted.into()));
        }
    }
    // A fresh prompt uuid per Turn lets Claude Code echo it on its frames.
    let prompt = prompt_result::Prompt::new();
    match attached.runtime.write_guarded(
        &json!({"type":"user","uuid":prompt.uuid(),"message":{"role":"user","content":command_catalog::message_content(&request.text, &request.attachments, &request.skills)},"parent_tool_use_id":null}),
        attached.prompt_guard.as_ref(),
        || {
            // Reserve the UUID only after serialization and the final Stop check.
            // Once queued, a lost init must not replay the prompt in another fork.
            if fresh && let Some(fork) = &attached.launch.fork {
                (fork.bind)(&attached.reference)?;
            }
            Ok(())
        },
    ).await? {
        PromptReadiness::Ready => attached.prompted = true,
        PromptReadiness::Stopped => return Ok(Some(Outcome::Interrupted.into())),
        // A stale attachment can still own pinned work. The engine closes it
        // when quiet and excludes it from admission for future prompts.
        PromptReadiness::ProviderChanged => return Ok(Some(Outcome::Failed {
            message: "The provider changed before this turn could start. Send the message again.".into(),
            detail: None,
            limit: None,
        }.into())),
    }
    attached.runtime.task_origin_active = true;
    read_turn(
        attached,
        ClaudeTurn {
            selection,
            mode,
            fresh,
            prompt: Some(prompt),
            first_frame: None,
            leading: false,
            compaction: request.compaction,
        },
        controls,
        events,
    )
    .await
}

struct ClaudeTurn<'a> {
    selection: &'a ModelSelection,
    mode: Mode,
    fresh: bool,
    prompt: Option<prompt_result::Prompt>,
    first_frame: Option<Value>,
    leading: bool,
    /// A compaction Turn: `compact_boundary` confirms it (GEN-73).
    compaction: bool,
}

/// Read a Turn to its end. Until Claude confirms the Turn stopped, closing
/// its input would not end the process, so a runtime closed meanwhile or
/// after an unconfirmed end is asked to end at once (GEN-298).
async fn read_turn(
    attached: &mut AttachedRuntime,
    turn: ClaudeTurn<'_>,
    controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<Option<TurnEnd>, String> {
    attached.runtime.set_busy(true);
    let fresh = turn.fresh;
    let mut result = read_turn_frames(attached, turn, controls, events).await;
    let mut busy = !matches!(&result, Ok(Some(end)) if end.cessation_confirmed);
    match &mut result {
        // A steer still waiting would start a Turn of its own: the Turn failed, was
        // stopped, or Claude did not start it as the Turn's next turn in time.
        Ok(Some(end)) if end.cessation_confirmed => {
            attached.runtime.tasks.limited =
                matches!(end.outcome, Outcome::Failed { limit: Some(_), .. });
            if !attached
                .steers
                .withdraw_leftovers(
                    &mut attached.runtime,
                    events,
                    end,
                    fresh,
                    &attached.reference,
                )
                .await
            {
                // Claude may still run it: this runtime takes no more work.
                end.retain_runtime = false;
                busy = true;
            }
        }
        _ => {
            attached.runtime.tasks.limited = false;
            attached.steers.abandon();
        }
    }
    attached.runtime.set_busy(busy);
    result
}

async fn read_turn_frames(
    attached: &mut AttachedRuntime,
    turn: ClaudeTurn<'_>,
    controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> Result<Option<TurnEnd>, String> {
    let AttachedRuntime {
        runtime: rt,
        config_dir,
        echoes_prompt_uuids,
        launch,
        reference,
        catalog,
        verified_settings,
        context_windows,
        lists,
        steers,
        ..
    } = attached;
    let ClaudeTurn {
        selection,
        mode,
        fresh,
        mut prompt,
        mut first_frame,
        leading,
        compaction,
    } = turn;
    let reference = reference.as_str();
    let resolved = turn_settings::resolve(catalog, selection)?;
    let autonomous = prompt.is_none();
    let mut wake_init = rt.tasks.wake_init.take();
    // A continuation inherits the already-verified attachment. Some versions
    // send another init before model frames, while a request can come first.
    let mut saw_init = false;
    let mut init_may_be_wake = false;
    let mut permit_user_init = false;
    if autonomous && !leading {
        let _ = events.send(ProviderEvent::ModelResolved {
            model: resolved.into(),
        });
    }
    let mut verified = autonomous;
    // The user's own Turn in Default mode takes guidance while it works;
    // Plan uses the ordinary queue, as Codex Plan does.
    let steerable = !autonomous && !compaction && !matches!(mode, Mode::Plan);
    let mut steering_ready = false;
    let ready_to_steer = |ready: &mut bool, stopping: bool| {
        if steerable && !*ready && !stopping {
            *ready = true;
            let _ = events.send(ProviderEvent::SteeringReady);
        }
    };
    let mut pending = request::Requests::new();
    let mut submitted: HashMap<String, request::Submitted> = HashMap::new();
    let mut seen = HashSet::new();
    let mut stopping = false;
    let mut deadline = None;
    let mut streams = stream::Streams::default();
    let mut usage = turn_progress::Usage::new(context_windows.clone(), &selection.model);
    let mut tasks = turn_progress::Tasks::default();
    let mut limits = usage_limits::LimitWatch::default();
    let mut tools: HashMap<String, (String, String, Option<ToolAction>)> = HashMap::new();
    let mut hosted_tools = hosted_tool::HostedTools::default();
    // A child's frames are read as the parent's are, then reported as that child's (GEN-68).
    let (child_events, mut child_reader) = mpsc::unbounded_channel::<ProviderEvent>();
    // A child's open permission requests, denied when this Turn ends: a background child
    // outlives it and would otherwise wait on a request no one can answer.
    let mut child_requests: HashSet<String> = HashSet::new();
    let startup_deadline = Instant::now() + Duration::from_secs(15);
    // A descendant can keep Claude's output open after Claude itself exits, so
    // end of output alone may never arrive. Watch the process, as Codex does.
    let root_exit = rt.root_exit.clone();
    let mut exit_deadline = None;
    let mut compacting = compaction::Compacting::default();
    let mut inline_compaction = compaction::Inline::default();
    // A successful result came while steers still waited: until when Claude may start
    // one as this Turn's next turn, and the end reported if it does not (D-79).
    let mut awaiting_steer: Option<(Instant, TurnEnd)> = None;
    // The turns this Turn went on into, the usage of the results before the latest,
    // and whether the latest such turn's own `init` is still to come.
    let mut continuations = 0u32;
    let mut carried_usage = None;
    let mut continuation_init = false;
    enum Incoming {
        Control(Option<ProviderControl>),
        Frame(Result<Value, String>),
        Deadline,
        SteerWait,
        TurnDeadline,
        RootExited,
        ExitDeadline,
    }
    loop {
        let incoming = tokio::select! {
            biased;
            // Controls stay read while stopping, so Quit is not held up by
            // Stop's deadline (GEN-298, sixth outside review).
            control=controls.recv() => Incoming::Control(control),
            _=async {if let Some(d)=deadline {time::sleep_until(d).await} else {std::future::pending::<()>().await}}, if stopping => Incoming::Deadline,
            _=async {if let Some((d, _))=&awaiting_steer {time::sleep_until(*d).await} else {std::future::pending::<()>().await}}, if awaiting_steer.is_some() => Incoming::SteerWait,
            _=time::sleep_until(
                compacting
                    .deadline()
                    .or(inline_compaction.startup_deadline())
                    .unwrap_or(startup_deadline),
            ),
                if !stopping && (!verified || compacting.deadline().is_some()) => Incoming::TurnDeadline,
            frame=async {
                match wake_init.take().or_else(|| first_frame.take()) {
                    Some(frame) => Ok(frame),
                    None => rt.read().await,
                }
            }=>Incoming::Frame(frame),
            _=root_exit.wait(), if exit_deadline.is_none() => Incoming::RootExited,
            _=async {if let Some(d)=exit_deadline {time::sleep_until(d).await} else {std::future::pending::<()>().await}}, if exit_deadline.is_some() => Incoming::ExitDeadline,
        };
        match incoming {
            Incoming::RootExited => {
                // Frames already written still drain before the deadline.
                exit_deadline = Some(Instant::now() + Duration::from_secs(1));
            }
            Incoming::ExitDeadline => {
                // The Turn's work had ended; its waiting steers cannot be withdrawn now.
                if let Some((_, end)) = awaiting_steer.take() {
                    return Ok(Some(end));
                }
                if stopping {
                    return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                }
                return Err("Claude ended without a result".into());
            }
            Incoming::Control(control) => match control {
                // Stop was sent; nothing is answered after it.
                Some(
                    ProviderControl::Interrupt
                    | ProviderControl::Answer { .. }
                    | ProviderControl::AnswerQuestion { .. },
                ) if stopping => {}
                // The Turn's work had ended: it ends now, and its waiting steers are withdrawn.
                Some(ProviderControl::Interrupt) if awaiting_steer.is_some() => {
                    deny_child_requests(rt, &pending, &child_requests).await;
                    return Ok(awaiting_steer.take().map(|(_, end)| end));
                }
                Some(ProviderControl::Interrupt) => {
                    // A child outlives Stop when it runs in the background; its open request
                    // is denied now, since clearing it leaves nothing to deny when Stop settles.
                    deny_child_requests(rt, &pending, &child_requests).await;
                    child_requests.clear();
                    pending.clear();
                    stopping = true;
                    deadline = Some(Instant::now() + Duration::from_secs(3));
                    rt.write(&json!({"type":"control_request","request_id":"bytebite-code:interrupt","request":{"subtype":"interrupt"}})).await?;
                }
                Some(ProviderControl::Shutdown) | None => return Ok(None),
                Some(ProviderControl::Steer {
                    command_id,
                    text,
                    skills,
                    permit,
                    origin,
                    attachments,
                }) => {
                    if !steering_ready || stopping {
                        steering::reject(events, command_id, "Claude cannot steer this turn now");
                    } else {
                        steers
                            .send(
                                rt,
                                events,
                                command_id,
                                &text,
                                &skills,
                                &attachments,
                                permit,
                                origin,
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
                        && let Some(p) = pending.get(&reference)
                    {
                        let answer = p.approval(&option_id)?;
                        // Claim where the write begins; a Stop recorded first
                        // keeps the request pending and nothing is written.
                        if permit.try_submit() {
                            rt.write(&request::response(&reference, answer)).await?;
                            let tool_id = p.tool_id().map(str::to_owned);
                            pending.remove(&reference);
                            submitted.insert(
                                reference.clone(),
                                request::Submitted {
                                    tool_id,
                                    denied: option_id == "deny",
                                },
                            );
                            let _ = events.send(ProviderEvent::ResponseSubmitted { reference });
                        }
                    }
                }
                Some(ProviderControl::AnswerQuestion {
                    reference,
                    answers,
                    permit,
                }) => {
                    if permit.is_live()
                        && let Some(p) = pending.get(&reference)
                    {
                        let answer = p.question(&answers)?;
                        if permit.try_submit() {
                            rt.write(&request::response(&reference, answer)).await?;
                            let tool_id = p.tool_id().map(str::to_owned);
                            pending.remove(&reference);
                            submitted.insert(
                                reference.clone(),
                                request::Submitted {
                                    tool_id,
                                    denied: false,
                                },
                            );
                            let _ = events.send(ProviderEvent::ResponseSubmitted { reference });
                        }
                    }
                }
            },
            // Claude did not start the waiting steers: they are withdrawn.
            Incoming::SteerWait => {
                deny_child_requests(rt, &pending, &child_requests).await;
                return Ok(awaiting_steer.take().map(|(_, end)| end));
            }
            Incoming::Deadline => {
                return Ok(Some(TurnEnd {
                    retain_runtime: rt.tasks.retire(),
                    ..TurnEnd::closing(Outcome::Interrupted)
                }));
            }
            Incoming::TurnDeadline => {
                let _ = rt.write(&json!({"type":"control_request","request_id":"bytebite-code:interrupt","request":{"subtype":"interrupt"}})).await;
                if compacting
                    .deadline()
                    .or(inline_compaction.startup_deadline())
                    .is_some()
                {
                    return Err("Claude did not finish compacting the conversation in time".into());
                }
                return Err("Claude did not confirm the workspace and model in time".into());
            }
            Incoming::Frame(frame) => {
                let frame = match frame {
                    Ok(v) => v,
                    Err(e) => {
                        if let Some((_, end)) = awaiting_steer.take() {
                            return Ok(Some(end));
                        }
                        if stopping {
                            return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                        }
                        return Err(e);
                    }
                };
                let kind = frame["type"].as_str().unwrap_or("");
                if let Some(prompt) = &prompt {
                    let echoes = prompt.is_echoed_by(&frame);
                    *echoes_prompt_uuids |= echoes;
                    // A queued or refused command can echo the UUID without
                    // taking the input. Only attributed output proves work.
                    if init_may_be_wake
                        && echoes
                        && matches!(kind, "assistant" | "stream_event")
                        && frame["session_id"].as_str() == Some(reference)
                        && frame["parent_tool_use_id"].is_null()
                    {
                        init_may_be_wake = false;
                        ready_to_steer(&mut steering_ready, stopping);
                        let _ = events.send(ProviderEvent::ModelResolved {
                            model: resolved.into(),
                        });
                    }
                }
                match steers.observe(&frame, events) {
                    steering::Observed::Other => {}
                    steering::Observed::Settled => {
                        // Claude turned down the last waiting steer: nothing follows.
                        if awaiting_steer.is_some() && !steers.waiting() {
                            deny_child_requests(rt, &pending, &child_requests).await;
                            return Ok(awaiting_steer.take().map(|(_, end)| end));
                        }
                        continue;
                    }
                    steering::Observed::Started {
                        uuid,
                        command_id,
                        origin,
                    } => {
                        if awaiting_steer.is_some()
                            && origin == bytebite_code_provider::SteerOrigin::User
                        {
                            prompt = Some(prompt_result::Prompt::from_uuid(uuid));
                        } else if let Some(prompt) = &mut prompt {
                            prompt.adopt(uuid);
                        }
                        let mut result = SteerResult::Applied;
                        if let Some((_, end)) = awaiting_steer.take() {
                            continuations += 1;
                            continuation_init = true;
                            streams.next_turn();
                            limits.next_prompt();
                            if origin != bytebite_code_provider::SteerOrigin::User {
                                carried_usage = Some(end.usage);
                            } else {
                                deny_child_requests(rt, &pending, &child_requests).await;
                                child_requests.clear();
                                pending.clear();
                                submitted.clear();
                                seen.clear();
                                carried_usage = None;
                                usage = turn_progress::Usage::new(
                                    context_windows.clone(),
                                    &selection.model,
                                );
                                tasks = turn_progress::Tasks::default();
                                inline_compaction.discard(events);
                                result = SteerResult::StartedNextTurn {
                                    previous_usage: end.usage,
                                };
                            }
                        }
                        steering::report(events, command_id, result);
                        continue;
                    }
                }
                if autonomous
                    && (frame["session_id"]
                        .as_str()
                        .is_some_and(|id| id != reference)
                        || prompt_result::has_prompt_echo(&frame)
                        || frame["origin"]["kind"] == "human")
                {
                    if kind == "control_request" {
                        rt.refuse_idle_request(&frame).await?;
                    }
                    continue;
                }
                // Account-wide usage, independent of this Turn's verification.
                if kind == usage_limits::EVENT_TYPE {
                    limits.event(&frame);
                    if let Some(update) = usage_limits::update(&frame) {
                        let _ = events.send(update);
                    }
                    continue;
                }
                if kind == "result" {
                    let failed = prompt_result::failure(&frame);
                    let completed = frame["is_error"] != true
                        && frame["subtype"] == "success"
                        && !prompt_result::interrupted(&frame)
                        && failed.is_none();
                    let owner = prompt.as_ref().map_or(prompt_result::Owner::Turn, |p| {
                        p.owner(&frame, reference, *echoes_prompt_uuids)
                    });
                    // Claude may start a wake in the gap between our last
                    // idle read and its receipt of a follow-up prompt.
                    let preceding_wake = (init_may_be_wake
                        || (!autonomous && !saw_init && rt.tasks.has_wake_candidate()))
                        && prompt_result::task_notification(&frame)
                        && (frame["num_turns"].as_u64().is_some_and(|count| count > 0)
                            || (rt.tasks.limited
                                && init_may_be_wake
                                && prompt_result::empty_notification(&frame)))
                        && !prompt_result::has_prompt_echo(&frame)
                        && frame["session_id"].as_str() == Some(reference);
                    if preceding_wake && !stopping {
                        limits.next_prompt();
                        permit_user_init = true;
                        init_may_be_wake = false;
                        inline_compaction.discard(events);
                        let _ = events.send(ProviderEvent::AwaitingPrompt);
                        rt.tasks.clear_wake_candidate();
                        continue;
                    }
                    match owner {
                        // A background task notification or another prompt settles nothing here.
                        prompt_result::Owner::OtherPrompt => {
                            if prompt_result::task_notification(&frame) {
                                rt.tasks.clear_wake_candidate();
                            }
                            continue;
                        }
                        prompt_result::Owner::OtherConversation if stopping => {
                            deny_child_requests(rt, &pending, &child_requests).await;
                            return Ok(Some(TurnEnd::closing(Outcome::Interrupted)));
                        }
                        // A launch failure, such as a missing conversation, keeps its own message.
                        prompt_result::Owner::OtherConversation if verified || completed => {
                            return Err(format!(
                                "Claude reported a result for another conversation: expected {reference}, reported {}",
                                frame["session_id"]
                            ));
                        }
                        _ => {}
                    }
                    // Some peers return the waiting prompt's own result
                    // directly after a verified wake, without a second init.
                    if verified
                        && (init_may_be_wake || permit_user_init)
                        && owner == prompt_result::Owner::Turn
                    {
                        init_may_be_wake = false;
                        let _ = events.send(ProviderEvent::ModelResolved {
                            model: resolved.into(),
                        });
                    }
                    // A completion racing Stop remains a completion; anything else is the interruption.
                    if prompt_result::interrupted(&frame)
                        || (stopping
                            && (leading
                                || !(verified
                                    && completed
                                    && prompt_result::confirmed_completion(&frame))))
                    {
                        deny_child_requests(rt, &pending, &child_requests).await;
                        return Ok(Some(Outcome::Interrupted.into()));
                    }
                    let authentication_failed = !completed
                        && !autonomous
                        && owner == prompt_result::Owner::Turn
                        && !prompt_result::task_notification(&frame)
                        && limits.authentication_failed(&frame);
                    let outcome = if completed {
                        if !verified {
                            return Err(
                                "Claude returned a result before confirming workspace and model"
                                    .into(),
                            );
                        }
                        match compacting.outcome(compaction, stopping) {
                            Some(failed) => failed,
                            None => Outcome::Completed,
                        }
                    } else if authentication_failed {
                        let message = "Claude Code rejected authentication for this request. Check the account in Settings → Providers or sign in again.";
                        let _ = events.send(ProviderEvent::AuthenticationFailed {
                            message: message.into(),
                        });
                        Outcome::Failed {
                            message: message.into(),
                            detail: None,
                            limit: None,
                        }
                    } else {
                        Outcome::Failed {
                            message: prompt_result::failure_message(&frame),
                            detail: None,
                            limit: limits.limit(&frame, now_ms()),
                        }
                    };
                    let answered = streams.final_root_reply_delivered();
                    let unfinished = streams.unfinished_root_text();
                    // A compaction's result is its notice, not a reply.
                    if completed && !compaction && (!answered || unfinished.is_some()) {
                        let (item_kind, text) = match prompt_result::reply(&frame) {
                            Some(text) => (ItemKind::AssistantMessage, text),
                            None if answered => {
                                (ItemKind::Notice, "Claude did not finish its last reply.")
                            }
                            None => (
                                ItemKind::Notice,
                                frame["result"]
                                    .as_str()
                                    .filter(|text| !text.trim().is_empty())
                                    .unwrap_or("Claude completed without a reply."),
                            ),
                        };
                        let reference = unfinished
                            .filter(|_| item_kind == ItemKind::AssistantMessage)
                            .map(str::to_owned)
                            .unwrap_or_else(|| {
                                let uuid = prompt
                                    .as_ref()
                                    .map(|p| p.uuid())
                                    .or_else(|| frame["uuid"].as_str())
                                    .unwrap_or("continuation");
                                match continuations {
                                    0 => format!("claude-result:{uuid}"),
                                    n => format!("claude-result:{uuid}:{n}"),
                                }
                            });
                        let _ = events.send(ProviderEvent::ItemUpdated {
                            completed: true,
                            reference,
                            item_kind,
                            text: text.into(),
                            work: None,
                        });
                    }
                    let mut final_usage = None;
                    if verified
                        && frame["session_id"]
                            .as_str()
                            .is_none_or(|session| session == reference)
                    {
                        // A form reply has no tool id or separate acknowledgement.
                        // A successful result also settles replies that survived withdrawal.
                        if completed {
                            for (reference, _) in submitted
                                .iter()
                                .filter(|(_, answer)| answer.tool_id.is_none())
                            {
                                let _ = events.send(ProviderEvent::RequestResolved {
                                    reference: reference.clone(),
                                });
                            }
                        }
                        if let Some(event) = usage.reported_context_window(&frame) {
                            let _ = events.send(event);
                        }
                        final_usage = turn_progress::result_usage(
                            &frame,
                            fresh && launch.fork.is_none(),
                            completed,
                        );
                    }
                    if leading {
                        for reference in seen.drain() {
                            let _ = events.send(ProviderEvent::RequestExpired { reference });
                        }
                    }
                    // Only synthetic deliveries share the preceding Turn's usage.
                    if let Some(earlier) = carried_usage {
                        final_usage =
                            bytebite_code_provider::turn_usage::summed(earlier, final_usage);
                    }
                    let end = TurnEnd {
                        cessation_confirmed: true,
                        outcome,
                        usage: final_usage,
                        // Reject further prompts, but let the engine keep this
                        // process until pinned tasks and their final reads end.
                        retain_runtime: if authentication_failed {
                            rt.tasks.retire()
                        } else {
                            verified
                        },
                    };
                    // A steer still waits: Claude starts it as its next turn at once, and
                    // wait for its receipt before choosing the history boundary.
                    if steerable
                        && !stopping
                        && matches!(end.outcome, Outcome::Completed)
                        && steers.waiting()
                    {
                        // Replies already settled by this result are not settled again.
                        submitted.retain(|_, answer| answer.tool_id.is_some());
                        awaiting_steer = Some((Instant::now() + steering::START_LIMIT, end));
                        continue;
                    }
                    deny_child_requests(rt, &pending, &child_requests).await;
                    return Ok(Some(end));
                }
                let native = &frame["request"];
                let is_elicitation =
                    kind == "control_request" && native["subtype"] == mcp_approval::SUBTYPE;
                // A child's frame names its launching call; a child's request may instead name
                // the child's task in `agent_id` (GEN-68).
                let child = rt.subagents.child_of(&frame).or_else(|| {
                    (kind == "control_request")
                        .then(|| rt.subagents.request_owner(native))
                        .flatten()
                });
                if stopping {
                    // A background child keeps running past Stop; its request is declined, not
                    // left waiting.
                    if kind == "control_request"
                        && (native["subtype"] == "can_use_tool" || is_elicitation)
                        && child.is_some()
                        && let Some(id) = frame["request_id"].as_str()
                    {
                        let answer = if is_elicitation {
                            json!({"action":"decline"})
                        } else {
                            child_denial()
                        };
                        let _ = rt.write(&request::response(id, answer)).await;
                        continue;
                    }
                    // A child's own work goes on through Stop's grace period; anything else of
                    // the Turn being stopped is not shown (Gemini round 2, 2.5).
                    if !(matches!(kind, "assistant" | "user" | "stream_event") && child.is_some()) {
                        continue;
                    }
                }
                if matches!(kind, "assistant" | "stream_event" | "user")
                    && turn_progress::root(&frame)
                    && prompt.as_ref().is_some_and(|p| {
                        p.owner(&frame, reference, *echoes_prompt_uuids)
                            != prompt_result::Owner::Turn
                    })
                {
                    continue;
                }
                if kind == "system" && frame["subtype"] == "init" {
                    if let Some(prompt) = &prompt
                        && prompt.owner(&frame, reference, *echoes_prompt_uuids)
                            == prompt_result::Owner::OtherPrompt
                    {
                        continue;
                    }
                    if let Err(error) = verify_init(
                        &frame,
                        &launch.workspace,
                        &selection.model,
                        reference,
                        resolved,
                        mode,
                    ) {
                        let _ = rt.write(&json!({"type":"control_request","request_id":"bytebite-code:interrupt","request":{"subtype":"interrupt"}})).await;
                        return Err(error);
                    }
                    // A waiting steer can start a new prompt on this attachment.
                    if saw_init && continuation_init {
                        continuation_init = false;
                        continue;
                    }
                    if saw_init {
                        rt.tasks.accept_user_init_after_wake(
                            permit_user_init,
                            init_may_be_wake && !autonomous,
                        )?;
                        for reference in seen.drain() {
                            let _ = events.send(ProviderEvent::RequestExpired { reference });
                        }
                        deny_child_requests(rt, &pending, &child_requests).await;
                        child_requests.clear();
                        pending.clear();
                        submitted.clear();
                        streams = stream::Streams::default();
                        usage =
                            turn_progress::Usage::new(context_windows.clone(), &selection.model);
                        tasks = turn_progress::Tasks::default();
                        tools.clear();
                        // A limit the wake saw is not this Turn's.
                        limits = usage_limits::LimitWatch::default();
                        permit_user_init = false;
                    }
                    saw_init = true;
                    init_may_be_wake = !autonomous
                        && rt.tasks.has_wake_candidate()
                        && !prompt_result::has_prompt_echo(&frame);
                    verified = true;
                    *verified_settings = Some((selection.clone(), mode));
                    // Guidance waits for the user's own Turn, never a wake
                    // that came before it.
                    if !init_may_be_wake {
                        ready_to_steer(&mut steering_ready, stopping);
                    }
                    if init_may_be_wake {
                        let _ = events.send(ProviderEvent::PossibleWake);
                    } else if !leading {
                        let _ = events.send(ProviderEvent::ModelResolved {
                            model: resolved.to_owned(),
                        });
                    }
                    if fresh && launch.fork.is_none() {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: reference.into(),
                        });
                    }
                    continue;
                }
                // Progress buys time for this command only. It never verifies
                // the attachment or authorizes output before system/init.
                if kind == "system"
                    && compaction
                    && frame["session_id"].as_str() == Some(reference)
                    && frame["parent_tool_use_id"].is_null()
                    && prompt.as_ref().is_some_and(|p| {
                        p.owner(&frame, reference, *echoes_prompt_uuids)
                            == prompt_result::Owner::Turn
                    })
                    && compacting.frame(&frame, events)
                {
                    continue;
                }
                if matches!(kind, "system" | "assistant" | "stream_event")
                    && !compaction
                    && frame["session_id"].as_str() == Some(reference)
                    && frame["parent_tool_use_id"].is_null()
                    && prompt.as_ref().is_none_or(|p| {
                        p.owner(&frame, reference, *echoes_prompt_uuids)
                            == prompt_result::Owner::Turn
                    })
                {
                    inline_compaction.frame(&frame, events);
                }
                if kind == "system" && frame["subtype"] == "commands_changed" {
                    let (commands, workspace, config) = (
                        frame["commands"].clone(),
                        launch.workspace.clone(),
                        config_dir.clone(),
                    );
                    lists.report(events, move || {
                        command_catalog::entries(&commands, &workspace, config.as_deref())
                    });
                    continue;
                }
                if kind == "system"
                    && frame["subtype"] == "status"
                    && let Some(reported) =
                        frame.get("permissionMode").filter(|value| !value.is_null())
                    && reported.as_str() != Some(mode.reported())
                {
                    let _ = rt.write(&json!({"type":"control_request","request_id":"bytebite-code:interrupt","request":{"subtype":"interrupt"}})).await;
                    return Err(format!(
                        "Claude permission mode mismatch: requested {}, reported {}",
                        mode.reported(),
                        reported
                    ));
                }
                if kind == "control_request"
                    && (frame["session_id"]
                        .as_str()
                        .is_some_and(|id| id != reference)
                        || prompt.as_ref().is_some_and(|p| {
                            p.owner(&frame, reference, *echoes_prompt_uuids)
                                == prompt_result::Owner::OtherPrompt
                        }))
                {
                    rt.refuse_idle_request(&frame).await?;
                    continue;
                }
                // A child's frame may come before this Turn's own `init`: a background child of
                // an earlier Turn keeps working while the next prompt is read (GEN-68).
                if !verified && !is_elicitation && child.is_none() {
                    if matches!(
                        kind,
                        "assistant" | "user" | "stream_event" | "control_request"
                    ) {
                        let _=rt.write(&json!({"type":"control_request","request_id":"bytebite-code:interrupt","request":{"subtype":"interrupt"}})).await;
                        return Err(
                            "Claude output arrived before workspace and model verification".into(),
                        );
                    }
                    continue;
                }
                // A frame naming a launching call this runtime does not know is a child's
                // work the parent cannot attribute: it never joins the parent's reply.
                if child.is_none()
                    && matches!(kind, "assistant" | "user" | "stream_event")
                    && frame["parent_tool_use_id"]
                        .as_str()
                        .is_some_and(|parent| !parent.is_empty())
                {
                    continue;
                }
                let root_events = events;
                let events = if child.is_some() {
                    &child_events
                } else {
                    events
                };
                // A child's malformed frame loses that frame, never its parent's Turn
                // (Gemini round 1 #8); the parent's own frames still fail it.
                let handled: Result<(), String> = async {
                    match kind {
                        // A child's request leaves this block, never the loop, so the child's
                        // events below still go out under that child (Gemini round 2, 2.4).
                        "control_request" => 'request: {
                            let id = frame["request_id"]
                                .as_str()
                                .filter(|id| !id.is_empty())
                                .ok_or("Claude request missing id")?
                                .to_owned();
                            if !seen.insert(id.clone()) {
                                return Err("Duplicate Claude request id".into());
                            }
                            let restricted = matches!(mode, Mode::ReadOnly)
                                || (child.is_some() && matches!(mode, Mode::Manual));
                            if is_elicitation {
                                let approval = if restricted {
                                    Err("This task cannot request additional permissions.")
                                } else if verified {
                                    mcp_approval::normalize(&id, native)
                                } else {
                                    Err("Claude has not finished verifying this turn.")
                                };
                                match approval {
                                    Ok((request, event)) => {
                                        if child.is_some() {
                                            child_requests.insert(id.clone());
                                        }
                                        pending.insert(id, request);
                                        let _ = events.send(event);
                                    }
                                    Err(reason) => {
                                        rt.write(&request::response(&id, json!({"action":"decline"})))
                                            .await?;
                                        let _ = events.send(ProviderEvent::ItemUpdated {
                                            completed: true,
                                            reference: format!("declined-elicitation:{id}"),
                                            item_kind: ItemKind::Notice,
                                            text: format!("MCP request declined. {reason}"),
                                            work: None,
                                        });
                                    }
                                }
                                break 'request;
                            }
                            if native["subtype"] != "can_use_tool" {
                                return Err(format!(
                                    "Unsupported blocking Claude request: {}",
                                    native["subtype"]
                                ));
                            }
                            // The app's own tools never ask, in any mode (GEN-300,
                            // decision 1). Plan mode asks for them past the
                            // allowed-tools rule, so the adapter allows them there,
                            // once this Turn's mode and workspace are verified: a
                            // background child's request before `init` is shown as
                            // a normal approval. Elsewhere only a user's own ask
                            // rule sends one here, and that is shown the same way.
                            if verified
                                && matches!(mode, Mode::Plan)
                                && launch.agent_endpoint.is_some()
                                && native["tool_name"]
                                    .as_str()
                                    .is_some_and(|name| is_agent_tool(name, "mcp__", "__"))
                            {
                                let input = native["input"].clone();
                                rt.write(&request::response(
                                    &id,
                                    json!({"behavior":"allow","updatedInput":input}),
                                ))
                                .await?;
                                break 'request;
                            }
                            if let Some(plan) = request::mode_transition(native)? {
                                if let Some((reference, text)) = plan {
                                    let _ = events.send(ProviderEvent::ItemUpdated {
                                        completed: true,
                                        reference,
                                        item_kind: ItemKind::Plan,
                                        text,
                                        work: None,
                                    });
                                }
                                rt.write(&json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":{"behavior":"deny","message":"Mode changes require an explicit selection in the next turn. Stop and wait for the user."}}})).await?;
                                break 'request;
                            }
                            if restricted && native["tool_name"] != "AskUserQuestion" {
                                rt.write(&json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":{"behavior":"deny","message":"This task cannot request additional permissions."}}})).await?;
                                break 'request;
                            }
                            let (p, event) = request::normalize(&id, native)?;
                            if child.is_some() {
                                child_requests.insert(id.clone());
                            }
                            if let Some(tool_id) = p.tool_id() {
                                let describe = || {
                                    let name = native["tool_name"].as_str().unwrap_or("Tool");
                                    let (title, action) = tool_action::describe(
                                        name,
                                        &native["input"],
                                        &launch.workspace,
                                    );
                                    (title, native["input"].to_string(), action)
                                };
                                if let Some(child) = &child {
                                    rt.subagents.remember_tool(child, tool_id, describe());
                                } else {
                                    tools.entry(tool_id.to_owned()).or_insert_with(describe);
                                }
                            }
                            pending.insert(id, p);
                            let _ = events.send(event);
                        }
                        "control_cancel_request" => {
                            let id = frame["request_id"]
                                .as_str()
                                .ok_or("Claude cancellation missing id")?;
                            if pending.remove(id).is_some() || submitted.remove(id).is_some() {
                                let _ = events.send(ProviderEvent::RequestCancelled {
                                    reference: id.into(),
                                });
                            }
                        }
                        "stream_event" => streams.ingest(&frame, events)?,
                        "assistant" => {
                            let root = turn_progress::root(&frame);
                            if root {
                                let _ = events.send(ProviderEvent::NativeBoundary {
                                    reference: frame["uuid"].as_str().unwrap_or_default().into(),
                                });
                                limits.assistant(&frame);
                            }
                            let content = frame["message"]["content"]
                                .as_array()
                                .ok_or("Claude assistant missing content")?;
                            let references = streams.snapshot_references(&frame)?;
                            if root && let Some(event) = usage.assistant(&frame["message"]) {
                                let _ = events.send(event);
                            }
                            for (reference, block) in references.into_iter().zip(content) {
                                if root {
                                    streams.root_tool_block(block);
                                }
                                match block["type"].as_str() {
                                    Some("text") => {
                                        let text = block["text"].as_str().unwrap_or("");
                                        if root {
                                            streams.finish_root_text(&reference, text);
                                        }
                                        let _ = events.send(ProviderEvent::ItemUpdated {
                                            completed: true,
                                            reference,
                                            // An SDK error frame is a provider notice. Treating it
                                            // as a reply would confirm an undelivered prompt.
                                            item_kind: if frame["error"].as_str().is_some_and(|kind| !kind.is_empty()) {
                                                ItemKind::Notice
                                            } else {
                                                ItemKind::AssistantMessage
                                            },
                                            text: text.into(),
                                            work: None,
                                        });
                                    }
                                    Some("thinking") => {
                                        let text = block["thinking"].as_str().unwrap_or("");
                                        if !text.is_empty() {
                                            let _ = events.send(ProviderEvent::ItemUpdated {
                                                completed: true,
                                                reference,
                                                item_kind: ItemKind::Reasoning,
                                                text: text.into(),
                                                work: None,
                                            });
                                        }
                                    }
                                    Some("tool_use") => {
                                        let tool_id = block["id"]
                                            .as_str()
                                            .ok_or("Claude tool missing id")?
                                            .to_owned();
                                        let name = block["name"]
                                            .as_str()
                                            .ok_or("Claude tool missing name")?
                                            .to_owned();
                                        if let Some(event) = rt.subagents.launch(
                                            &tool_id,
                                            &name,
                                            &block["input"],
                                            child.clone(),
                                        ) {
                                            let _ = root_events.send(event);
                                            continue;
                                        }
                                        if root
                                            && let Some(event) =
                                                tasks.start(&tool_id, &name, &block["input"])
                                        {
                                            let _ = events.send(event);
                                        }
                                        let text = block["input"].to_string();
                                        let (title, action) = tool_action::describe(
                                            &name,
                                            &block["input"],
                                            &launch.workspace,
                                        );
                                        let tool = (title.clone(), text.clone(), action.clone());
                                        if let Some(child) = &child {
                                            rt.subagents.remember_tool(child, &tool_id, tool);
                                        } else {
                                            tools.insert(tool_id.clone(), tool);
                                        }
                                        let _ = events.send(ProviderEvent::ItemUpdated {
                                            completed: false,
                                            reference: tool_id,
                                            item_kind: ItemKind::Tool,
                                            text,
                                            work: Some(WorkItem {
                                                title,
                                                status: WorkStatus::Running,
                                                output: String::new(),
                                                output_dropped_bytes: 0,
                                                action,
                                                changes: vec![],
                                            }),
                                        });
                                    }
                                    _ => {
                                        let event = match &child {
                                            Some(child) => rt.subagents.hosted_tool(child, block),
                                            None => hosted_tools.observe(None, block, usize::MAX),
                                        };
                                        if let Some(event) = event {
                                            let _ = events.send(event);
                                        }
                                    }
                                }
                            }
                        }
                        "user" => {
                            if let Some(blocks) = frame["message"]["content"].as_array() {
                                let structured = if blocks
                                    .iter()
                                    .filter(|block| block["type"] == "tool_result")
                                    .count()
                                    == 1
                                {
                                    frame
                                        .get("tool_use_result")
                                        .filter(|value| !value.is_null())
                                } else {
                                    None
                                };
                                for block in blocks {
                                    if block["type"] == "tool_result" {
                                        let id = block["tool_use_id"]
                                            .as_str()
                                            .ok_or("Claude tool result missing id")?;
                                        let mut denied = false;
                                        submitted.retain(|request_id, response| {
                                            if response.tool_id.as_deref() != Some(id) {
                                                return true;
                                            }
                                            denied |= response.denied;
                                            let _ = events.send(ProviderEvent::RequestResolved {
                                                reference: request_id.clone(),
                                            });
                                            false
                                        });
                                        if let Some(settled) = rt.subagents.launch_result(
                                            id,
                                            block["is_error"] == true || denied,
                                            &block["content"],
                                        ) {
                                            if let Some(event) = settled {
                                                let _ = root_events.send(event);
                                            }
                                            continue;
                                        }
                                        if turn_progress::root(&frame)
                                            && let Some(event) = tasks.result(
                                                id,
                                                block["is_error"] != true && !denied,
                                                &block["content"],
                                                structured,
                                            )
                                        {
                                            let _ = events.send(event);
                                        }
                                        {
                                            let tool = match &child {
                                                Some(child) => rt.subagents.finish_tool(child, id),
                                                None => tools.remove(id),
                                            };
                                            let (name, text, action) = tool.unwrap_or_else(||
                                                ("Tool result".into(), String::new(), None));
                                            let status = match (block["is_error"] == true, denied) {
                                                (true, true) => WorkStatus::Declined,
                                                (true, false) => WorkStatus::Failed,
                                                (false, _) => WorkStatus::Succeeded,
                                            };
                                            // A result can arrive as text blocks, such as an MCP
                                            // server's. History keeps their text, not their JSON.
                                            let output = bytebite_code_provider::tool_output::readable(
                                                &block["content"],
                                            );
                                            let _ = events.send(ProviderEvent::ItemUpdated {
                                                completed: true,
                                                reference: id.into(),
                                                item_kind: ItemKind::Tool,
                                                text,
                                                work: Some(WorkItem {
                                                    title: name.clone(),
                                                    status,
                                                    output_dropped_bytes: 0,
                                                    action: tool_action::completed_action(
                                                        &name,
                                                        tool_action::with_exit(
                                                            action,
                                                            &output,
                                                            status,
                                                        ),
                                                        structured.filter(|_| {
                                                            status == WorkStatus::Succeeded && !denied
                                                        }),
                                                    ),
                                                    output,
                                                    changes: vec![],
                                                }),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    Ok(())
                }
                .await;
                if let Err(error) = handled {
                    if child.is_none() {
                        return Err(error);
                    }
                    // A child's request this Turn could not read is declined, so the child never
                    // waits on it, and the child says why (provider-subagents.md, failure modes).
                    if kind == "control_request"
                        && let Some(id) = frame["request_id"].as_str().filter(|id| !id.is_empty())
                        && !pending.contains_key(id)
                    {
                        let answer = if is_elicitation {
                            json!({"action":"decline"})
                        } else {
                            json!({"behavior":"deny","message":"ByteBite Code could not read this request."})
                        };
                        let _ = rt.write(&request::response(id, answer)).await;
                        let _ = child_events.send(ProviderEvent::ItemUpdated {
                            completed: true,
                            reference: format!("declined-request:{id}"),
                            item_kind: ItemKind::Notice,
                            text: format!("Request declined. {error}"),
                            work: None,
                        });
                    }
                }
                if let Some(child) = child {
                    while let Ok(event) = child_reader.try_recv() {
                        let _ = root_events.send(ProviderEvent::Child {
                            child: child.clone(),
                            event: Box::new(event),
                        });
                    }
                }
            }
        }
    }
}

fn child_denial() -> Value {
    json!({"behavior":"deny","message":"The parent turn ended before this request was answered."})
}

/// Deny the child requests this Turn still holds open (GEN-68). A denial that cannot be
/// written finds Claude gone, and its children with it; the Turn's own outcome stands.
async fn deny_child_requests(
    rt: &mut runtime::Runtime,
    pending: &request::Requests,
    children: &HashSet<String>,
) {
    for (id, request) in children
        .iter()
        .filter_map(|id| pending.get(id).map(|request| (id, request)))
    {
        let answer = match request {
            request::Pending::McpApproval { .. } => json!({"action":"decline"}),
            _ => child_denial(),
        };
        let _ = rt.write(&request::response(id, answer)).await;
    }
}

/// Wall-clock milliseconds, for a reset a result words as a delay (GEN-72).
fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as f64
}

#[cfg(test)]
mod catalog_tests {
    use super::models;
    use serde_json::json;

    #[test]
    fn a_model_without_effort_levels_leaves_the_rest_of_the_catalog_usable() {
        // Claude Code 2.1.311 lists Haiku 4.5 with neither supportsEffort nor effort levels,
        // and newer releases can also emit an empty supportedEffortLevels array.
        let init = json!({"models": [
            {"value": "default", "resolvedModel": "claude-opus-5-5", "displayName": "Default (recommended)",
             "supportsEffort": true, "supportedEffortLevels": ["low", "medium", "high"]},
            {"value": "claude-haiku-4-5-20251001", "resolvedModel": "claude-haiku-4-5-20251001",
             "displayName": "Haiku 4.5", "supportsThinkingOff": true},
            {"value": "claude-effortless-test", "resolvedModel": "claude-effortless-test",
             "displayName": "Effortless", "supportsEffort": true, "supportedEffortLevels": []}
        ]});
        let catalog = models(&init).expect("the catalog stays usable");
        assert_eq!(
            catalog.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["default"]
        );
        assert_eq!(catalog[0].default_effort, "medium");
    }

    #[test]
    fn a_catalog_with_no_effort_capable_model_is_refused() {
        let init = json!({"models": [
            {"value": "claude-haiku-4-5-20251001", "displayName": "Haiku 4.5"}
        ]});
        assert!(models(&init).is_err());
    }
}

#[cfg(test)]
mod prompt_tests {
    use super::*;
    use bytebite_code_provider::{
        AttachmentStatus, Provider, RuntimeLaunch, TurnRequest,
        execution::{PromptReadiness, RuntimeGeneration},
        protocol::{Outcome, ProviderEvent},
    };
    use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use tokio::sync::mpsc;

    /// A Stop before the first prompt must not mark the attachment prompted:
    /// the next message is still its first and confirms the conversation.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_stopped_first_prompt_keeps_the_attachment_fresh() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let peer = scripted_peer("bytebite-code-scripted-claude");
        let executable = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_CLAUDE_SCENARIO", "text")
            .variable("BYTEBITE_CODE_CLAUDE_CONTROL_DIR", root.path())
            .stage(root.path(), "claude");
        let provider = ClaudeProvider::new(executable);
        let selection = ModelSelection {
            provider: "claude".into(),
            model: "scripted-model".into(),
            effort: Some("medium".into()),
            modes: vec![],
        };
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "claude".into(),
            generation: RuntimeGeneration::next(),
            workspace,
            runtime_registry: None,
            conversation_reference: None,
            model_selection: selection.clone(),
            work_modes: None,
            agent_endpoint: None,
        };
        let (events, mut received) = mpsc::unbounded_channel();
        let (_controls, mut controls) = mpsc::unbounded_channel();
        let mut runtime = provider.open_runtime(launch, &events).await.unwrap();
        assert!(matches!(
            runtime.attach(&mut controls, &events).await.unwrap(),
            AttachmentStatus::Ready
        ));
        let stopped = Arc::new(AtomicBool::new(true));
        let flag = stopped.clone();
        runtime.set_prompt_guard(Arc::new(move || {
            if flag.load(Ordering::SeqCst) {
                PromptReadiness::Stopped
            } else {
                PromptReadiness::Ready
            }
        }));
        let request = || TurnRequest {
            text: "Hello".into(),
            attachments: vec![],
            skills: vec![],
            model_selection: selection.clone(),
            work_modes: None,
            compaction: false,
        };
        let end = runtime
            .send_turn(request(), &mut controls, &events)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(end.outcome, Outcome::Interrupted));
        while received.try_recv().is_ok() {}
        stopped.store(false, Ordering::SeqCst);
        let end = runtime
            .send_turn(request(), &mut controls, &events)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(end.outcome, Outcome::Completed));
        let mut confirmed = false;
        while let Ok(event) = received.try_recv() {
            if matches!(event, ProviderEvent::ConversationConfirmed { .. }) {
                confirmed = true;
            }
        }
        let _ = runtime.close().await;
        assert!(
            confirmed,
            "the first real prompt confirmed the conversation"
        );
    }
}
