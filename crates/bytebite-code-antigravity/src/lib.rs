//! The Antigravity adapter: the user's installed `agy` CLI as a provider,
//! driven through its Agent Client Protocol server (`agy acp`).

mod catalog;
mod command_catalog;
mod compatibility;
mod dashboard;
mod extensions;
mod permission_mode;
mod request;
mod steering;
mod subagent;
mod turn;
mod usage_history;
mod usage_limits;

use async_trait::async_trait;
use bytebite_code_acp::{CallFailure, ConfigOption, Connection, HttpMcpServer};
use bytebite_code_contracts::{
    InteractionMode, ModelSelection, PermissionLevel, ProviderAvailability, ProviderCapabilities,
    ProviderCompatibility, WorkModeCatalog, WorkModeInfo, WorkModes,
};
use bytebite_code_provider::InspectionError;
use bytebite_code_provider::{
    AGENT_SERVER, AttachmentStatus, Provider, ProviderControl, ProviderDescriptor, ProviderRuntime,
    ProviderVersion, RuntimeLaunch, RuntimeRegistry, TurnEnd, TurnRequest,
    execution::{FollowupSettings, PromptGuard, RuntimeReuseKey},
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_runtime::{Job, ProbeFailure, ProviderExecutable};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::mpsc, time};

pub use bytebite_code_runtime::ExecutableSearch;
pub use permission_mode::Mode;

const AGENT: &str = "Antigravity";
const EXECUTABLE: ProviderExecutable = ProviderExecutable {
    binary: "agy",
    product: AGENT,
    home_folders: &[".local/bin"],
    names_searched_folders: true,
};

fn missing_at(path: &Path) -> String {
    format!(
        "Antigravity is not available at {}. Install Antigravity or correct the executable path and retry setup.",
        path.display()
    )
}

#[derive(Clone, Default)]
struct Selection {
    generation: u64,
    path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct AntigravityProvider {
    selected: Arc<Mutex<Selection>>,
    search: Option<ExecutableSearch>,
    prepared: Arc<Mutex<Option<Result<String, String>>>>,
    mode: Mode,
}

impl AntigravityProvider {
    /// Find `agy` on the user's PATH and in its install folder.
    pub fn installed(search: ExecutableSearch) -> Self {
        Self {
            selected: Arc::new(Mutex::new(Selection::default())),
            search: Some(search),
            prepared: Arc::new(Mutex::new(None)),
            mode: Mode::Manual,
        }
    }

    /// Use the executable at this path.
    pub fn new(executable: PathBuf) -> Self {
        Self {
            selected: Arc::new(Mutex::new(Selection {
                generation: 0,
                path: Some(executable),
            })),
            search: None,
            prepared: Arc::new(Mutex::new(None)),
            mode: Mode::Manual,
        }
    }

    pub fn with_mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    async fn resolve_executable(&self) -> Result<PathBuf, String> {
        let path = self.selected.lock().unwrap().path.clone();
        match path {
            Some(path) if path.is_file() => Ok(path),
            Some(path) if self.search.is_none() => Err(missing_at(&path)),
            _ => {
                self.search
                    .as_ref()
                    .ok_or("Antigravity executable is unavailable")?
                    .resolve(&EXECUTABLE)
                    .await
            }
        }
    }
}

fn probe_failure(failure: ProbeFailure) -> String {
    match failure {
        ProbeFailure::Start(error) | ProbeFailure::Read(error) | ProbeFailure::Cleanup(error) => {
            error
        }
        ProbeFailure::Oversized => "Antigravity check output exceeds 64 KiB".into(),
        ProbeFailure::Launch(error) => format!("Antigravity check failed: {error}"),
        ProbeFailure::TimedOut => "Antigravity check timed out".into(),
    }
}

/// `agy --version` prints the bare version.
async fn version(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<String, String> {
    bytebite_code_runtime::probe(
        executable,
        workspace,
        &["--version"],
        registry,
        None,
        probe_failure,
        |output| {
            if !output.success {
                return Err("Antigravity check failed".into());
            }
            let version = String::from_utf8(output.bytes)
                .map_err(|_| "Antigravity version is not UTF-8")?
                .trim()
                .to_string();
            if version.is_empty() {
                return Err("Antigravity version is empty".into());
            }
            Ok(version)
        },
    )
    .await
}

/// `agy models` lists the catalog only for a signed-in account. It opens no
/// conversation and starts no login.
async fn models(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<Vec<bytebite_code_contracts::ModelInfo>, InspectionError> {
    // agy has no structured login field. Only its explicit signed-out
    // diagnostic on a failed listing is actionable, never an empty catalog.
    let result = bytebite_code_runtime::catalog_probe(
        executable,
        workspace,
        &["models"],
        registry,
        probe_failure,
        |output, detail| {
            if !output.success
                && detail.as_deref().is_some_and(|text| {
                    text.lines()
                        .any(|line| line.trim() == "Error: you are not signed in.")
                })
            {
                return Ok(None);
            }
            output
                .success
                .then(|| String::from_utf8(output.bytes).ok())
                .flatten()
                .and_then(|listing| catalog::models(&listing).ok())
                .map(Some)
                .ok_or_else(|| {
                    "Antigravity did not list its models. Check the CLI and retry.".into()
                })
        },
    )
    .await?;
    result.ok_or_else(|| InspectionError::signed_out("Antigravity did not list its models. Sign in to Antigravity in a terminal, then retry."))
}

#[async_trait]
impl Provider for AntigravityProvider {
    fn extension_home(&self) -> Option<PathBuf> {
        std::env::home_dir().map(|home| home.join(".gemini/config"))
    }

    fn plugin_market(&self) -> Option<bytebite_code_contracts::PluginMarket> {
        Some(bytebite_code_contracts::PluginMarket::Antigravity)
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
            None => &["plugin", "list", "--json"],
            Some(c) => match c.action {
                Install => &["plugin", "install", &c.selector],
                Enable => &["plugin", "enable", &c.selector],
                Disable => &["plugin", "disable", &c.selector],
                _ => return Err(marketplace::STALE.into()),
            },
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
            None,
            Default::default(),
            change.is_some(),
        )
        .await?;
        if change.is_some() {
            return Ok(Vec::new());
        }
        extensions::plugins(&bytes)
    }
    fn extension_sources(&self) -> &'static [bytebite_code_provider::extensions::ExtensionSource] {
        extensions::SOURCES
    }

    /// Antigravity ends a tool call after 3 minutes (verified), so a waiting
    /// call on the agent endpoint holds at most 170 seconds.
    fn agent_call_seconds(&self) -> u32 {
        170
    }

    fn runtime_reuse_key(&self, launch: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        // Model, thinking level and mode all change on a live runtime.
        Mode::selected(launch.work_modes.as_ref(), self.mode).ok()?;
        Some(RuntimeReuseKey {
            executable: self.selected.lock().unwrap().path.clone(),
            workspace: Some(launch.workspace.clone()),
            config_home: None,
            tool_restrictions: None,
        })
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        let mut provider = self.clone();
        provider.selected = Arc::new(Mutex::new(self.selected.lock().unwrap().clone()));
        provider.prepared = Arc::new(Mutex::new(None));
        Arc::new(provider)
    }

    async fn installation(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn bytebite_code_provider::maintenance::ProviderInstallation>> {
        use bytebite_code_runtime::provider_installation::{self, Cli};
        let executable = match &self.search {
            Some(search) => search.locate(&EXECUTABLE).await.ok()?,
            None => self.resolve_executable().await.ok()?,
        };
        provider_installation::resolve(Cli::Antigravity, &executable, registry).await
    }

    async fn executable_version(
        &self,
        executable: PathBuf,
        workspace: PathBuf,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        version(&executable, &workspace, Some(registry)).await.ok()
    }

    fn classify_update_target(&self, version: &str) -> ProviderCompatibility {
        compatibility::classify(version)
    }

    fn refresh_installation(&self) {
        if self.search.is_some() {
            let mut selected = self.selected.lock().unwrap();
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
            Ok(path) => {
                self.selected.lock().unwrap().path = Some(path.clone());
                version(&path, &workspace, registry).await
            }
            Err(error) => Err(error),
        };
        *self.prepared.lock().unwrap() = Some(result.clone());
        result.map(|version| {
            Some(ProviderVersion {
                compatibility: compatibility::classify(&version),
                version,
            })
        })
    }

    fn usage_databases(
        &self,
    ) -> Option<bytebite_code_provider::usage_history::UsageDatabaseSource> {
        usage_history::source(self.search.is_some())
    }

    fn reads_usage_limits(&self) -> bool {
        true
    }
    async fn read_usage_limits(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<bytebite_code_contracts::UsageLimitsReport, String> {
        let path = self.resolve_executable().await?;
        usage_limits::read(&path, &workspace, registry).await
    }

    fn lists_commands(&self) -> bool {
        true
    }
    /// Exactly `/compact`, which agy 1.5.24 runs as its own command (GEN-73).
    fn is_compaction(&self, text: &str, only_text: bool) -> bool {
        only_text && text.trim() == "/compact"
    }
    async fn read_command_catalog(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        cancel: bytebite_code_provider::catalog_cancel::CatalogCancel,
    ) -> Result<Vec<bytebite_code_contracts::ProviderCommand>, String> {
        let path = self.resolve_executable().await?;
        command_catalog::read(&path, &workspace, registry, cancel).await
    }
    fn caps_quiet_runtimes(&self) -> bool {
        true
    }

    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            default_modes: WorkModes {
                runtime_mode: self.mode.runtime_mode().into(),
                interaction_mode: if self.mode == Mode::Plan {
                    InteractionMode::Plan
                } else {
                    InteractionMode::Default
                },
            },
            runtime_modes: vec![
                WorkModeInfo {
                    id: "manual".into(),
                    label: "Manual".into(),
                    description: "Ask before edits and commands.".into(),
                    warning: false,
                    level: PermissionLevel::ApprovalRequired,
                },
                WorkModeInfo {
                    id: "accept-edits".into(),
                    label: "Accept edits".into(),
                    description: "Accept file edits and ask about other actions.".into(),
                    warning: false,
                    level: PermissionLevel::AutoAcceptEdits,
                },
                WorkModeInfo {
                    id: "full-access".into(),
                    label: "Full access".into(),
                    description: "Allow each action without asking; questions still wait for you."
                        .into(),
                    warning: true,
                    level: PermissionLevel::FullAccess,
                },
            ],
            supports_plan: true,
            plan_runtime_label: Some("Plan".into()),
        })
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: AGENT.into(),
            requires_setup: true,
            runtime_mode: self.mode.label().into(),
            capabilities: ProviderCapabilities {
                attachments: true,
                image_steering: Some(true),
                fork: true,
                continuation: true,
                interrupt: true,
                approvals: true,
                questions: true,
                // The user's steer and the app's own input (a delegated
                // task's result, D-79) both enter a working Turn as a
                // second prompt (D-83).
                steering: true,
                ..Default::default()
            },
        }
    }

    fn supports_dashboard(&self, version: &str) -> bool {
        // This is the first agy version verified for the isolated JSON CLI.
        bytebite_code_provider::compatibility::stable_release(version)
            .is_some_and(|release| release >= [1, 6, 2])
    }
    async fn dashboard(
        &self,
        request: bytebite_code_provider::title::TitleRequest,
        conversation: Option<&str>,
    ) -> Result<(bytebite_code_contracts::DashboardReply, Option<String>), String> {
        self.dashboard_reply(request, conversation).await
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
        let (generation, path) = {
            let mut selected = self.selected.lock().unwrap();
            selected.generation = selected
                .generation
                .checked_add(1)
                .ok_or("Antigravity setup generation exhausted")?;
            if self.search.is_some() {
                selected.path = None;
            }
            (selected.generation, selected.path.clone())
        };
        let path = match &self.search {
            Some(search) => search.resolve_for_check(&EXECUTABLE).await?,
            None => match path {
                Some(path) if path.is_file() => path,
                Some(path) => return Err(InspectionError::missing(missing_at(&path))),
                None => {
                    return Err(InspectionError::missing(
                        "Antigravity executable unavailable",
                    ));
                }
            },
        };
        let version = version(&path, &workspace, registry.clone()).await?;
        *installed = Some(version.clone());
        let compatibility = compatibility::classify(&version);
        let models = if compatibility.refusal().is_some() {
            Vec::new()
        } else {
            models(&path, &workspace, registry).await?
        };
        let availability = ProviderAvailability {
            executable: path.to_string_lossy().into(),
            title_unavailable_reason: None,
            version,
            compatibility,
            models,
        };
        let mut selected = self.selected.lock().unwrap();
        if selected.generation == generation {
            selected.path = Some(path);
        }
        Ok(availability)
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        Mode::selected(launch.work_modes.as_ref(), self.mode)?;
        let prepared = self.prepared.lock().unwrap().clone();
        let path = self.resolve_executable().await?;
        let version = match prepared {
            Some(version) => version?,
            None => version(&path, &launch.workspace, launch.runtime_registry.clone()).await?,
        };
        events
            .send(ProviderEvent::VersionDetected {
                version: version.clone(),
            })
            .map_err(|_| "Engine unavailable")?;
        if let Some(message) = compatibility::classify(&version).refusal() {
            return Err(message.into());
        }
        let connection = Connection::spawn(
            AGENT,
            &path,
            &launch.workspace,
            &["acp"],
            launch.runtime_registry.clone(),
            None,
        )
        .await?;
        if let Some(grant) = &launch.agent_endpoint {
            grant.origin.bind(connection.root_process());
        }
        Ok(Box::new(AttachedRuntime {
            connection,
            launch,
            version,
            default_mode: self.mode,
            session: None,
            fresh: false,
            options: vec![],
            applied: None,
            prompt_guard: None,
        }))
    }
}

/// The model, thinking level and mode a Turn runs with.
#[derive(Clone, Debug, PartialEq)]
struct Settings {
    model: String,
    effort: String,
    mode: Mode,
}

struct AttachedRuntime {
    connection: Connection,
    launch: RuntimeLaunch,
    version: String,
    default_mode: Mode,
    /// The conversation this runtime serves, once opened.
    session: Option<String>,
    /// Whether the conversation is new and no prompt has been accepted yet.
    fresh: bool,
    /// The agent's settings as it last reported them.
    options: Vec<ConfigOption>,
    /// The settings the agent last acknowledged in full.
    applied: Option<Settings>,
    prompt_guard: Option<PromptGuard>,
}

impl AttachedRuntime {
    fn settings_for(
        &self,
        selection: &ModelSelection,
        modes: Option<&WorkModes>,
    ) -> Result<Settings, String> {
        Ok(Settings {
            model: selection.model.clone(),
            effort: selection
                .effort
                .clone()
                .ok_or("Antigravity requires an explicit thinking level")?,
            mode: Mode::selected(modes, self.default_mode)?,
        })
    }

    /// The app's agent endpoint as this runtime's one MCP server (GEN-300).
    /// Each runtime opens its conversation once, so a reused runtime never
    /// receives it again.
    fn agent_servers(&self) -> Vec<HttpMcpServer> {
        self.launch
            .agent_endpoint
            .iter()
            .map(|grant| HttpMcpServer {
                name: AGENT_SERVER.into(),
                url: grant.url.clone(),
                headers: vec![("Authorization".into(), grant.authorization.clone())],
            })
            .collect()
    }

    /// The app's tools are optional: when the agent refuses the request that
    /// carries their server, the conversation opens once more without it,
    /// and the credential it carried is never accepted. Whether there was a
    /// server to withdraw.
    fn withdraw_agent_server(&mut self) -> bool {
        // The fallback never attached our tools. Drop their identity as well
        // as the credential before deriving permissions for this runtime.
        let Some(grant) = self.launch.agent_endpoint.take() else {
            return false;
        };
        grant.origin.withdraw();
        true
    }

    /// Initialize, open the conversation and apply the launch settings.
    async fn open(&mut self, forking: &std::sync::atomic::AtomicBool) -> Result<(), String> {
        let agent = self
            .connection
            .initialize(
                "bytebite-code",
                "ByteBite Code",
                env!("CARGO_PKG_VERSION"),
                true,
            )
            .await
            .map_err(|failure| {
                format!("Antigravity {}: {}", self.version, failure.into_message())
            })?;
        if !agent.loads_sessions() {
            return Err(format!(
                "Antigravity {} cannot reopen saved conversations",
                self.version
            ));
        }
        let mut servers = self.agent_servers();
        // Antigravity does not read a server's `instructions`, so
        // the app's introduction joins its system prompt (verified
        // live in the subagent flow findings). It goes with the
        // server, whose tools it describes.
        let introduction = self
            .launch
            .agent_endpoint
            .as_ref()
            .filter(|grant| !grant.introduction.is_empty())
            .map(|grant| {
                serde_json::json!({"antigravity": {"systemPrompt": {"append": grant.introduction}}})
            });
        match self.launch.conversation_reference.clone() {
            Some(reference) => {
                // A failed load never falls back to a new conversation.
                let mut loaded = self
                    .connection
                    .load_session(
                        &reference,
                        &self.launch.workspace,
                        &servers,
                        introduction.as_ref(),
                    )
                    .await;
                if matches!(loaded, Err(CallFailure::Refused(_))) && self.withdraw_agent_server() {
                    servers.clear();
                    loaded = self
                        .connection
                        .load_session(&reference, &self.launch.workspace, &servers, None)
                        .await;
                }
                self.options = loaded.map_err(|failure| match failure {
                    CallFailure::Refused(message) => {
                        format!("Antigravity could not reopen this conversation: {message}")
                    }
                    CallFailure::Broken(message) => message,
                })?;
                self.session = Some(reference);
            }
            None if self.launch.fork.is_some() => {
                let fork = self.launch.fork.take().expect("fork launch");
                forking.store(true, std::sync::atomic::Ordering::Relaxed);
                let mut forked = self
                    .connection
                    .fork_session(
                        &fork.source,
                        &self.launch.workspace,
                        &servers,
                        introduction.as_ref(),
                    )
                    .await;
                if matches!(forked, Err(CallFailure::Refused(_)))
                    && forking.load(std::sync::atomic::Ordering::Relaxed)
                    && self.withdraw_agent_server()
                {
                    servers.clear();
                    forked = self
                        .connection
                        .fork_session(&fork.source, &self.launch.workspace, &servers, None)
                        .await;
                }
                // Stop clears this flag while draining the outstanding RPC.
                // Save a successful bind, but never start settings in that drain.
                let stopped = !forking.swap(false, std::sync::atomic::Ordering::Relaxed);
                let session = forked.map_err(CallFailure::into_message)?;
                (fork.bind)(&session.id)?;
                self.options = session.config_options;
                self.session = Some(session.id);
                if stopped {
                    return Ok(());
                }
            }
            None => {
                let mut started = self
                    .connection
                    .new_session(&self.launch.workspace, &servers, introduction.as_ref())
                    .await;
                if matches!(started, Err(CallFailure::Refused(_))) && self.withdraw_agent_server() {
                    servers.clear();
                    started = self
                        .connection
                        .new_session(&self.launch.workspace, &servers, None)
                        .await;
                }
                let session = started.map_err(|failure| match failure {
                    CallFailure::Refused(message) => {
                        format!("Antigravity could not start a conversation: {message}")
                    }
                    CallFailure::Broken(message) => message,
                })?;
                self.options = session.config_options;
                self.session = Some(session.id);
                self.fresh = true;
            }
        }
        let settings = self.settings_for(
            &self.launch.model_selection,
            self.launch.work_modes.as_ref(),
        )?;
        self.apply(&settings)
            .await
            .map_err(CallFailure::into_message)
    }

    /// Bring the agent to `settings`, one acknowledged setting at a time.
    async fn apply(&mut self, settings: &Settings) -> Result<(), CallFailure> {
        self.applied = None;
        self.set("model", "model", &settings.model).await?;
        self.set("thought_level", "thinking level", &settings.effort)
            .await?;
        self.set("mode", "permission mode", settings.mode.native())
            .await?;
        self.applied = Some(settings.clone());
        Ok(())
    }

    async fn set(&mut self, id: &str, what: &str, value: &str) -> Result<(), CallFailure> {
        let known = self
            .options
            .iter()
            .find(|option| option.id == id)
            .or_else(|| {
                self.options
                    .iter()
                    .find(|option| option.category.as_deref() == Some(id))
            });
        match known {
            Some(option) if option.current == value => return Ok(()),
            Some(option)
                if !option.values.is_empty()
                    && !option.values.iter().any(|choice| choice.value == value) =>
            {
                return Err(CallFailure::Refused(format!(
                    "Antigravity {what} '{value}' is unavailable for this account. Choose another {what}."
                )));
            }
            _ => {}
        }
        let config_id = known.map_or(id, |option| option.id.as_str()).to_owned();
        let session = self
            .session
            .clone()
            .ok_or_else(|| CallFailure::Broken("Antigravity has no open conversation".into()))?;
        self.options = self
            .connection
            .set_config_option(&session, &config_id, value)
            .await?;
        Ok(())
    }
}

/// Resolves when the Turn is stopped or its controls end.
async fn stopped(controls: &mut mpsc::UnboundedReceiver<ProviderControl>) -> bool {
    loop {
        match controls.recv().await {
            Some(ProviderControl::Interrupt) => return true,
            Some(ProviderControl::Shutdown) | None => return false,
            Some(_) => {}
        }
    }
}

#[async_trait]
impl ProviderRuntime for AttachedRuntime {
    fn set_prompt_guard(&mut self, guard: PromptGuard) {
        self.prompt_guard = Some(guard);
    }

    async fn attach(
        &mut self,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        {
            let forking = std::sync::atomic::AtomicBool::new(false);
            let opening = self.open(&forking);
            tokio::pin!(opening);
            tokio::select! {
                result = &mut opening => result?,
                interrupted = stopped(controls) => {
                    // Drain an outstanding fork reply on Stop without dispatching the prompt.
                    if interrupted && forking.swap(false, std::sync::atomic::Ordering::Relaxed) {
                        let _ = time::timeout(Duration::from_secs(10), opening).await;
                    }
                    let terminal = interrupted.then(|| Outcome::Interrupted.into());
                    return Ok(AttachmentStatus::Ended(terminal));
                }
            }
        }
        self.connection.enter_idle().await;
        Ok(AttachmentStatus::Ready)
    }

    async fn apply_followup_settings(
        &mut self,
        request: &TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<FollowupSettings, String> {
        let settings = self.settings_for(&request.model_selection, request.work_modes.as_ref())?;
        if self.applied.as_ref() == Some(&settings) {
            return Ok(FollowupSettings::Ready);
        }
        self.connection.leave_idle().await?;
        let applied = tokio::select! {
            biased;
            _ = stopped(controls) => None,
            result = self.apply(&settings) => Some(result),
        };
        let outcome = match applied {
            Some(Ok(())) => Ok(FollowupSettings::Ready),
            Some(Err(CallFailure::Refused(message))) => Ok(FollowupSettings::Rejected(message)),
            Some(Err(CallFailure::Broken(message))) => Err(message),
            None => {
                // A reply may still be on its way, so nothing reported is trusted.
                self.applied = None;
                self.options.clear();
                Ok(FollowupSettings::Interrupted)
            }
        };
        self.connection.enter_idle().await;
        outcome
    }

    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let result = turn::run_turn(self, &request, controls, events).await;
        self.connection.enter_idle().await;
        result
    }

    async fn wait_for_exit(&mut self) -> String {
        self.connection.wait_for_exit().await
    }

    async fn failure_detail(&mut self) -> Option<String> {
        self.connection.failure_detail().await
    }

    async fn close(mut self: Box<Self>) -> Result<(), String> {
        self.connection.close();
        let _ = time::timeout(Duration::from_millis(700), self.connection.drain()).await;
        self.connection
            .cleanup()
            .await
            .map_err(|error| format!("Antigravity cleanup failed: {error}"))
    }
}
