//! The OpenCode adapter: the user's installed `opencode` CLI as a provider,
//! driven through its Agent Client Protocol server (`opencode acp`).
//!
//! Checks, the descriptor and the work-mode catalog came with GEN-302 slice
//! 2; Turns (settings, approvals, questions, Stop and resume) with slice 4;
//! efforts and labels learned from Sessions with slice 5; OpenCode's own
//! subagents with slice 4b; the slash menu's list with slice 6; the app's
//! agent endpoint with slice 7. OpenCode
//! offers Manual and Full access, without Plan.

mod catalog;
mod command_catalog;
mod compatibility;
mod extensions;
mod launch_rules;
mod model_options;
mod permission_mode;
mod request;
mod steering;
mod subagent;
mod turn;
mod usage_history;
mod usage_limits;

use async_trait::async_trait;
use bytebite_code_acp::{CallFailure, ConfigOption, Connection, HttpMcpServer, Incoming};
use bytebite_code_contracts::{
    InteractionMode, ModelInfo, ModelSelection, PermissionLevel, ProviderAvailability,
    ProviderCapabilities, ProviderCompatibility, WorkModeCatalog, WorkModes,
};
use bytebite_code_provider::InspectionError;
use bytebite_code_provider::{
    AGENT_SERVER, AttachmentStatus, Provider, ProviderControl, ProviderDescriptor, ProviderRuntime,
    ProviderVersion, RuntimeLaunch, RuntimeRegistry, TurnEnd, TurnRequest,
    background_task::{BackgroundChannel, BackgroundControl, BackgroundEvent},
    execution::{FollowupSettings, PromptGuard, RuntimeActivity, RuntimeReuseKey},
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

const AGENT: &str = "OpenCode";
const EXECUTABLE: ProviderExecutable = ProviderExecutable {
    binary: "opencode",
    product: AGENT,
    home_folders: &[".opencode/bin"],
    names_searched_folders: true,
};

fn missing_at(path: &Path) -> String {
    format!(
        "OpenCode is not available at {}. Install OpenCode or correct the executable path and retry setup.",
        path.display()
    )
}

#[derive(Clone, Default)]
struct Selection {
    generation: u64,
    path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct OpenCodeProvider {
    selected: Arc<Mutex<Selection>>,
    search: Option<ExecutableSearch>,
    prepared: Arc<Mutex<Option<Result<String, String>>>>,
}

impl OpenCodeProvider {
    /// Find `opencode` on the user's PATH and in its install folder.
    pub fn installed(search: ExecutableSearch) -> Self {
        Self {
            selected: Arc::new(Mutex::new(Selection::default())),
            search: Some(search),
            prepared: Arc::new(Mutex::new(None)),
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
        }
    }

    async fn resolve_executable(&self) -> Result<PathBuf, String> {
        let path = self.selected.lock().unwrap().path.clone();
        match path {
            Some(path) if path.is_file() => Ok(path),
            Some(path) if self.search.is_none() => Err(missing_at(&path)),
            _ => {
                self.search
                    .as_ref()
                    .ok_or("OpenCode executable is unavailable")?
                    .resolve(&EXECUTABLE)
                    .await
            }
        }
    }
}

pub(crate) fn probe_failure(failure: ProbeFailure) -> String {
    match failure {
        ProbeFailure::Oversized => "OpenCode check output exceeds 64 KiB".into(),
        failure => listing_failure(failure),
    }
}

/// The failure of a probe that lists the user's models, read up to
/// [`bytebite_code_runtime::LISTING_OUTPUT_LIMIT`].
pub(crate) fn listing_failure(failure: ProbeFailure) -> String {
    match failure {
        ProbeFailure::Start(error) | ProbeFailure::Read(error) | ProbeFailure::Cleanup(error) => {
            error
        }
        ProbeFailure::Oversized => "OpenCode check output exceeds 2 MiB".into(),
        ProbeFailure::Launch(error) => format!("OpenCode check failed: {error}"),
        ProbeFailure::TimedOut => "OpenCode check timed out".into(),
    }
}

/// `opencode --version` prints `opencode v2.4.2`.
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
                return Err("OpenCode check failed".into());
            }
            let printed =
                String::from_utf8(output.bytes).map_err(|_| "OpenCode version is not UTF-8")?;
            compatibility::read_version(&printed)
        },
    )
    .await
}

/// `opencode --standalone models` lists the model ids without starting
/// OpenCode's background service, which plain `opencode models` leaves
/// running. It opens no conversation and starts no login. A fresh install
/// lists OpenCode's free models, so a listing proves no sign-in. A user with
/// many providers lists thousands of models, so it is read up to 2 MiB.
async fn models(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<Vec<ModelInfo>, String> {
    bytebite_code_runtime::probe_bounded(
        executable,
        workspace,
        &["--standalone", "models"],
        registry,
        None,
        bytebite_code_runtime::LISTING_OUTPUT_LIMIT,
        bytebite_code_runtime::ProcessPolicy::default(),
        listing_failure,
        |output| {
            let listed = output
                .success
                .then(|| String::from_utf8(output.bytes).ok())
                .flatten()
                .and_then(|listing| catalog::models(&listing).ok());
            listed.ok_or_else(|| "OpenCode did not list its models.".into())
        },
    )
    .await
}

#[async_trait]
impl Provider for OpenCodeProvider {
    fn extension_home(&self) -> Option<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
            .filter(|path| path.is_absolute())
            .map(|path| path.join("opencode"))
    }

    fn plugin_market(&self) -> Option<bytebite_code_contracts::PluginMarket> {
        Some(bytebite_code_contracts::PluginMarket::OpenCode)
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
            Some(c) if c.action == Install => &["--standalone", "plugin", "add", &c.selector],
            Some(c) if c.action == Update => &["--standalone", "plugin", "update", &c.selector],
            _ => return Err(marketplace::STALE.into()),
        };
        let executable = self
            .resolve_executable()
            .await
            .map_err(|_| "The harness executable is unavailable.")?;
        let _bytes = bytebite_code_runtime::plugin_command(
            &executable,
            workspace,
            arguments,
            registry,
            None,
            Default::default(),
            change.is_some(),
        )
        .await?;
        Ok(Vec::new())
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
            &["--standalone", "mcp", "auth", name],
            false,
            None,
            Default::default(),
            request,
        )
        .await
    }
    fn extension_sources(&self) -> &'static [bytebite_code_provider::extensions::ExtensionSource] {
        extensions::SOURCES
    }

    /// OpenCode held a 240-second tool call on the agent endpoint open
    /// (verified live), so a waiting call may hold that long.
    fn agent_call_seconds(&self) -> u32 {
        240
    }

    /// Manual and Full access require different launch policies.
    fn runtime_reuse_key(&self, launch: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        let level = permission_mode::selected(launch.work_modes.as_ref()).ok()?;
        Some(RuntimeReuseKey {
            executable: self.selected.lock().unwrap().path.clone(),
            workspace: Some(launch.workspace.clone()),
            config_home: None,
            tool_restrictions: match level {
                PermissionLevel::ReadOnly => Some("opencode-read-only"),
                PermissionLevel::ApprovalRequired => Some("opencode-manual"),
                _ => None,
            },
        })
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        let mut provider = self.clone();
        provider.selected = Arc::new(Mutex::new(self.selected.lock().unwrap().clone()));
        provider.prepared = Arc::new(Mutex::new(None));
        Arc::new(provider)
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

    fn caps_quiet_runtimes(&self) -> bool {
        true
    }

    fn usage_databases(
        &self,
    ) -> Option<bytebite_code_provider::usage_history::UsageDatabaseSource> {
        usage_history::source(self.search.is_some())
    }

    fn reads_usage_limits(&self) -> bool {
        true
    }

    // Console sign-in and Go activation can change outside the app.
    fn retries_unsupported_usage(&self) -> bool {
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

    async fn read_command_catalog(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        cancel: bytebite_code_provider::catalog_cancel::CatalogCancel,
    ) -> Result<Vec<bytebite_code_contracts::ProviderCommand>, String> {
        let path = self.resolve_executable().await?;
        command_catalog::read(&path, &workspace, registry, cancel).await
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
        provider_installation::install(Cli::OpenCode, search, &EXECUTABLE, registry, cancel).await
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
        provider_installation::resolve(Cli::OpenCode, &executable, registry).await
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

    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            default_modes: WorkModes {
                runtime_mode: permission_mode::FULL_ACCESS.into(),
                interaction_mode: InteractionMode::Default,
            },
            runtime_modes: vec![
                PermissionLevel::ReadOnly.mode(),
                PermissionLevel::ApprovalRequired.mode(),
                PermissionLevel::FullAccess.mode(),
            ],
            supports_plan: false,
            plan_runtime_label: None,
        })
    }

    /// Exactly `/compact`, OpenCode's own command (GEN-73).
    fn is_compaction(&self, text: &str, only_text: bool) -> bool {
        only_text && text.trim() == "/compact"
    }

    fn is_user_compaction_command(&self, text: &str, _only_text: bool) -> bool {
        text.split_whitespace().next() == Some("/compact")
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: AGENT.into(),
            requires_setup: true,
            runtime_mode: "Full access".into(),
            capabilities: ProviderCapabilities {
                attachments: true,
                image_steering: Some(true),
                continuation: true,
                interrupt: true,
                approvals: true,
                questions: true,
                // The user's steer and the app's own input (a delegated task's
                // result, D-79) both enter a working Turn (D-83). Each Turn
                // opens steering only when its agent advertised
                // `_session/steering`.
                steering: true,
                ..Default::default()
            },
        }
    }

    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        Job::reap(token)
    }

    fn passive_check_directory(&self) -> Option<Result<PathBuf, String>> {
        Some(usage_limits::read_directory())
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
                .ok_or("OpenCode setup generation exhausted")?;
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
                None => return Err(InspectionError::missing("OpenCode executable unavailable")),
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
        let level = permission_mode::selected(launch.work_modes.as_ref())?;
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
        let rules = if level != PermissionLevel::FullAccess {
            Some(
                launch_rules::read(
                    &path,
                    &launch.workspace,
                    launch.runtime_registry.clone(),
                    level == PermissionLevel::ReadOnly,
                )
                .await?,
            )
        } else {
            None
        };
        let environment = rules
            .as_deref()
            .map(|value| [(launch_rules::VARIABLE, value)]);
        let connection = Connection::spawn_with_environment(
            AGENT,
            &path,
            &launch.workspace,
            &["acp"],
            launch.runtime_registry.clone(),
            environment
                .as_ref()
                .map_or(&[][..], |values| values.as_slice()),
        )
        .await?;
        // The credential is accepted only from this process and the
        // processes below it, OpenCode's own server among them.
        if let Some(grant) = &launch.agent_endpoint {
            grant.origin.bind(connection.root_process());
        }
        Ok(Box::new(AttachedRuntime {
            connection,
            launch_policy: rules.map(|rules| (path, rules)),
            launch,
            version,
            session: None,
            fresh: false,
            options: vec![],
            applied: None,
            reported: None,
            prompt_guard: None,
            steers: false,
            children: subagent::Children::default(),
            background: None,
            events: None,
        }))
    }
}

/// The model and effort a Turn runs with.
#[derive(Clone, Debug, PartialEq)]
struct Settings {
    model: String,
    effort: Option<String>,
}

struct AttachedRuntime {
    connection: Connection,
    launch: RuntimeLaunch,
    version: String,
    launch_policy: Option<(PathBuf, String)>,
    /// The conversation this runtime serves, once opened.
    session: Option<String>,
    /// Whether the conversation is new and no prompt has been accepted yet.
    fresh: bool,
    /// The agent's settings as it last reported them.
    options: Vec<ConfigOption>,
    /// The settings the agent last acknowledged in full.
    applied: Option<Settings>,
    /// What the Session reported about the model just set, not yet passed on.
    reported: Option<ProviderEvent>,
    prompt_guard: Option<PromptGuard>,
    /// Whether `initialize` advertised `_session/steering`.
    steers: bool,
    /// OpenCode's own subagents, which outlive the Turn that started them.
    children: subagent::Children,
    /// Where a child working in the background reports between Turns.
    background: Option<BackgroundChannel>,
    /// Where the runtime reports what concerns no Turn, such as the slash
    /// menu's list, also between Turns; given at `attach`.
    events: Option<mpsc::UnboundedSender<ProviderEvent>>,
}

/// OpenCode's effort setting, which exists only once a model offering it is
/// set (observed).
const EFFORT: &str = "effort";
const EFFORT_CATEGORY: &str = "thought_level";

impl AttachedRuntime {
    fn settings_for(
        &self,
        selection: &ModelSelection,
        modes: Option<&WorkModes>,
    ) -> Result<Settings, String> {
        if permission_mode::selected(modes)?
            != permission_mode::selected(self.launch.work_modes.as_ref())?
        {
            return Err("OpenCode permission changes require a new runtime".into());
        }
        Ok(Settings {
            model: selection.model.clone(),
            effort: selection.effort.clone(),
        })
    }

    /// The app's agent endpoint as this runtime's one MCP server (GEN-300,
    /// GEN-302 slice 7). Each runtime opens its conversation once, so a
    /// reused runtime never receives it again. OpenCode advertises HTTP
    /// servers and sends the header with every request.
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

    /// The app's tools are optional: when OpenCode refuses the request that
    /// carries their server, the conversation opens once more without it,
    /// and the credential it carried is never accepted. Whether there was a
    /// server to withdraw.
    fn withdraw_agent_server(&self) -> bool {
        let Some(grant) = &self.launch.agent_endpoint else {
            return false;
        };
        grant.origin.withdraw();
        true
    }

    /// Initialize, open the conversation and apply the launch settings.
    async fn open(&mut self) -> Result<(), String> {
        // The opt-in makes every child report its status and work on its
        // own, never as the conversation's updates.
        let agent = self
            .connection
            .initialize_with_meta(
                "bytebite-code",
                "ByteBite Code",
                env!("CARGO_PKG_VERSION"),
                true,
                Some(serde_json::json!({subagent::OPT_IN: true})),
            )
            .await
            .map_err(|failure| format!("OpenCode {}: {}", self.version, failure.into_message()))?;
        self.steers = steering::advertised(&agent.meta);
        if !agent.loads_sessions() {
            return Err(format!(
                "OpenCode {} cannot reopen saved conversations",
                self.version
            ));
        }
        let mut servers = self.agent_servers();
        match self.launch.conversation_reference.clone() {
            Some(reference) => {
                // A failed load never falls back to a new conversation. The
                // history it replays before its reply is dropped by the client.
                let mut loaded = self
                    .connection
                    .load_session(&reference, &self.launch.workspace, &servers, None)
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
                        format!("OpenCode could not reopen this conversation: {message}")
                    }
                    CallFailure::Broken(message) => message,
                })?;
                self.session = Some(reference);
            }
            None => {
                let mut started = self
                    .connection
                    .new_session(&self.launch.workspace, &servers, None)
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
                        format!("OpenCode could not start a conversation: {message}")
                    }
                    CallFailure::Broken(message) => message,
                })?;
                self.options = session.config_options;
                self.session = Some(session.id);
                self.fresh = true;
            }
        }
        // ACP has now loaded the workspace. Refuse a policy derived from
        // stale rules if an edit raced launch. No prompt has been sent.
        if let Some((path, expected)) = self.launch_policy.take() {
            let actual = launch_rules::read(
                &path,
                &self.launch.workspace,
                self.launch.runtime_registry.clone(),
                permission_mode::selected(self.launch.work_modes.as_ref())?
                    == PermissionLevel::ReadOnly,
            )
            .await?;
            if expected != actual {
                return Err(
                    "OpenCode permissions changed during launch. Retry the selected mode.".into(),
                );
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

    /// Bring the agent to `settings`, one acknowledged setting at a time: the
    /// model first, because the effort it offers appears only after it.
    async fn apply(&mut self, settings: &Settings) -> Result<(), CallFailure> {
        self.applied = None;
        self.reported = None;
        self.set("model", "model", &settings.model).await?;
        self.reported =
            model_options::report(&settings.model, self.option("model"), self.option(EFFORT));
        let offered = self
            .option(EFFORT)
            .map(|option| option.values.iter().any(|choice| choice.value == "default"));
        match (&settings.effort, offered) {
            (Some(effort), Some(_)) => self.set(EFFORT, "effort", effort).await?,
            (Some(_), None) => {
                return Err(CallFailure::Refused(format!(
                    "OpenCode model '{}' offers no effort levels. Choose it without an effort.",
                    settings.model
                )));
            }
            // A Turn without an effort runs at the model's default, so an
            // effort restored by `session/load` never carries over unasked.
            (None, Some(true)) => self.set(EFFORT, "effort", "default").await?,
            (None, Some(false) | None) => {}
        }
        self.set("mode", "mode", permission_mode::NATIVE_MODE)
            .await?;
        self.applied = Some(settings.clone());
        Ok(())
    }

    fn option(&self, id: &str) -> Option<&ConfigOption> {
        self.options
            .iter()
            .find(|option| option.id == id)
            .or_else(|| {
                (id == EFFORT)
                    .then(|| {
                        self.options
                            .iter()
                            .find(|option| option.category.as_deref() == Some(EFFORT_CATEGORY))
                    })
                    .flatten()
            })
    }

    /// Pass on what the Session reported about its model, even when a later
    /// setting failed: the report itself was acknowledged.
    fn send_reported(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        if let Some(report) = self.reported.take() {
            let _ = events.send(report);
        }
    }

    async fn set(&mut self, id: &str, what: &str, value: &str) -> Result<(), CallFailure> {
        let known = self.option(id);
        match known {
            Some(option) if option.current == value => return Ok(()),
            Some(option)
                if !option.values.is_empty()
                    && !option.values.iter().any(|choice| choice.value == value) =>
            {
                return Err(CallFailure::Refused(format!(
                    "OpenCode {what} '{value}' is unavailable. Choose another {what}."
                )));
            }
            _ => {}
        }
        let config_id = known.map_or(id, |option| option.id.as_str()).to_owned();
        let session = self
            .session
            .clone()
            .ok_or_else(|| CallFailure::Broken("OpenCode has no open conversation".into()))?;
        // OpenCode may report a new value only in the update after its reply.
        // A child working in the background goes on reporting meanwhile, and
        // a conversation just opened lists its commands.
        let reports = between_turns(
            &mut self.children,
            self.background.as_ref(),
            self.events.as_ref(),
            &session,
            &self.launch.workspace,
        );
        self.options = self
            .connection
            .set_config_option_with_update_observing(&session, &config_id, value, reports)
            .await?;
        Ok(())
    }
}

/// Pass what OpenCode reports outside a Turn on: a child's reports to the
/// background channel (`opencode/session/child_update`), without one not
/// kept, and the slash menu's list to the engine.
fn between_turns<'a>(
    children: &'a mut subagent::Children,
    channel: Option<&'a BackgroundChannel>,
    events: Option<&'a mpsc::UnboundedSender<ProviderEvent>>,
    session: &'a str,
    workspace: &'a Path,
) -> impl FnMut(&str, &serde_json::Value) + 'a {
    move |method, params| {
        if method == subagent::CHILD_UPDATE
            && let Some(channel) = channel
        {
            for event in children.notification(session, params, workspace) {
                emit_between_turns(channel, event);
            }
        }
        if method == "session/update"
            && let Some(events) = events
        {
            command_catalog::report(params, session, events);
        }
    }
}

/// One report about a child outside a Turn: its record and work, or the
/// background task that carries it.
fn emit_between_turns(channel: &BackgroundChannel, event: ProviderEvent) {
    match event {
        ProviderEvent::BackgroundTask { event } => channel.emit(event),
        event => channel.emit_subagent(event),
    }
}

/// What happened while the runtime waited between Turns.
enum Waited {
    Frame(Result<Incoming, String>),
    Control(BackgroundControl),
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

impl AttachedRuntime {
    /// Leave the connection between exchanges. With a background channel the
    /// engine reads it between Turns, so a child's reports are kept;
    /// without one nothing reads it and its output is drained unread.
    async fn idle(&mut self) {
        if self.background.is_none() {
            self.connection.enter_idle().await;
        }
    }

    /// Settle what arrived since the last exchange, passing a child's
    /// reports to the background channel.
    async fn leave_idle(&mut self) -> Result<(), String> {
        let Some(session) = self.session.as_deref() else {
            return self.connection.leave_idle().await;
        };
        let reports = between_turns(
            &mut self.children,
            self.background.as_ref(),
            self.events.as_ref(),
            session,
            &self.launch.workspace,
        );
        self.connection.leave_idle_observing(reports).await
    }
}

#[async_trait]
impl ProviderRuntime for AttachedRuntime {
    fn set_background_channel(&mut self, channel: BackgroundChannel) {
        self.background = Some(channel);
    }

    fn set_prompt_guard(&mut self, guard: PromptGuard) {
        self.prompt_guard = Some(guard);
    }

    async fn attach(
        &mut self,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        self.events = Some(events.clone());
        let opened = tokio::select! {
            result = self.open() => result,
            interrupted = stopped(controls) => {
                let terminal = interrupted.then(|| Outcome::Interrupted.into());
                return Ok(AttachmentStatus::Ended(terminal));
            }
        };
        self.send_reported(events);
        opened?;
        self.idle().await;
        Ok(AttachmentStatus::Ready)
    }

    async fn apply_followup_settings(
        &mut self,
        request: &TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<FollowupSettings, String> {
        let settings = self.settings_for(&request.model_selection, request.work_modes.as_ref())?;
        if self.applied.as_ref() == Some(&settings) {
            return Ok(FollowupSettings::Ready);
        }
        self.leave_idle().await?;
        let applied = tokio::select! {
            biased;
            _ = stopped(controls) => None,
            result = self.apply(&settings) => Some(result),
        };
        if applied.is_some() {
            self.send_reported(events);
        }
        let outcome = match applied {
            Some(Ok(())) => Ok(FollowupSettings::Ready),
            Some(Err(CallFailure::Refused(message))) => Ok(FollowupSettings::Rejected(message)),
            Some(Err(CallFailure::Broken(message))) => Err(message),
            None => {
                // A reply may still be on its way, so nothing reported is trusted.
                self.applied = None;
                self.options.clear();
                // Stop with a child working closes the process (D-76): the
                // runtime retires once the tasks carrying children end.
                if self.children.any_open() {
                    let _ = events.send(ProviderEvent::BackgroundTask {
                        event: BackgroundEvent::RetireAfterTasks,
                    });
                    for event in self.children.stop_all(&self.launch.workspace) {
                        let _ = events.send(event);
                    }
                }
                Ok(FollowupSettings::Interrupted)
            }
        };
        self.idle().await;
        outcome
    }

    /// Stop after the settings and before the prompt still ends the
    /// children earlier Turns left working, closing the process (D-76).
    fn stopped_before_prompt(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>) -> TurnEnd {
        turn::stop_children(&mut self.children, &self.launch.workspace, events)
    }

    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let result = turn::run_turn(self, &request, controls, events).await;
        self.idle().await;
        result
    }

    /// Between Turns a child working in the background still reports; its
    /// requests are refused, as no Turn can answer them (GEN-68). Stopping
    /// the task that carries a child ends every child: OpenCode cannot stop
    /// one, so the runtime retires and its process closes (D-76).
    ///
    /// The engine drops this wait whenever it takes an event, so all that
    /// outlives one wait lives with the runtime: the timer that checks the
    /// process, and a refusal not yet written, which goes first in the next
    /// wait or exchange (GEN-302, fifth outside review).
    async fn wait_for_activity(&mut self) -> RuntimeActivity {
        let Some(session) = self.session.clone() else {
            return RuntimeActivity::Exited(self.connection.wait_for_exit().await);
        };
        if self.background.is_none() {
            return RuntimeActivity::Exited(self.connection.wait_for_exit().await);
        }
        loop {
            if let Err(error) = self.connection.flush().await {
                return RuntimeActivity::Exited(error);
            }
            // Each wait is cancel-safe, so the one that loses is dropped.
            let waited = tokio::select! {
                biased;
                control = BackgroundChannel::recv(&mut self.background) => Waited::Control(control),
                frame = self.connection.read_idle() => Waited::Frame(frame),
            };
            match waited {
                Waited::Frame(Ok(Incoming::Notification { method, params })) => {
                    between_turns(
                        &mut self.children,
                        self.background.as_ref(),
                        self.events.as_ref(),
                        &session,
                        &self.launch.workspace,
                    )(&method, &params);
                }
                Waited::Frame(Ok(Incoming::Request { id, .. })) => {
                    if let Err(error) = self.connection.refuse(&id).await {
                        return RuntimeActivity::Exited(error);
                    }
                }
                Waited::Frame(Ok(Incoming::Response { .. })) => {}
                Waited::Frame(Err(detail)) => return RuntimeActivity::Exited(detail),
                Waited::Control(BackgroundControl::Stop(_)) => {
                    let stopped = self.children.stop_all(&self.launch.workspace);
                    if let Some(channel) = &self.background
                        && !stopped.is_empty()
                    {
                        channel.emit(BackgroundEvent::RetireAfterTasks);
                        for event in stopped {
                            emit_between_turns(channel, event);
                        }
                    }
                }
                // A child's output is its own work, not a task's output.
                Waited::Control(_) => {}
            }
        }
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
            .map_err(|error| format!("OpenCode cleanup failed: {error}"))
    }
}
