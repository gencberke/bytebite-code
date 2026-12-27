pub mod agent_endpoint;
pub mod attached_input;
pub mod background_task;
pub mod catalog_cancel;
pub mod catalog_reports;
pub mod command_title;
pub mod compatibility;
pub mod diagnostics;
pub mod extensions;
pub mod external_history;
pub mod maintenance;
pub mod marketplace;
pub mod protocol;
pub mod sign_in;
pub mod skill_files;
pub mod title;
pub mod tool_output;
pub mod turn_usage;
pub mod usage_history;
use async_trait::async_trait;
use bytebite_code_contracts::{
    ProviderAvailability, ProviderCapabilities, ProviderCheckFailure, ProviderCompatibility,
    QuestionAnswer, UsageLimitsReport, WorkModeCatalog,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};
use tokio::sync::mpsc;

pub mod execution;
pub use agent_endpoint::{
    AGENT_SERVER, AGENT_TOKEN_PREFIX, AGENT_TOOLS, AgentEndpointGrant, CredentialOrigin,
    RootProcess, is_agent_tool, redact_agent_credential_bytes, redact_agent_credentials,
};
pub use execution::{
    AttachmentStatus, ProviderRuntime, RuntimeGeneration, RuntimeLaunch, TurnEnd, TurnRequest,
};

/// Failure of a passive provider check. Only a positive signal at the
/// adapter boundary changes the action offered by Settings.
#[derive(Debug)]
pub struct InspectionError {
    pub failure: ProviderCheckFailure,
    pub message: String,
}

impl InspectionError {
    pub fn missing(message: impl Into<String>) -> Self {
        Self {
            failure: ProviderCheckFailure::Missing,
            message: message.into(),
        }
    }

    pub fn signed_out(message: impl Into<String>) -> Self {
        Self {
            failure: ProviderCheckFailure::SignedOut,
            message: message.into(),
        }
    }
}

impl From<String> for InspectionError {
    fn from(message: String) -> Self {
        Self {
            failure: ProviderCheckFailure::Failed,
            message,
        }
    }
}

impl From<&str> for InspectionError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

/// Durable store-owned records fence runtime launch and recovery.
pub trait RuntimeRegistry: Send + Sync {
    /// Optional nonblocking observer. It never receives a raw frame or provider identifier.
    fn diagnostic_sink(&self) -> Option<diagnostics::Sink> {
        None
    }
    fn store(&self, id: &str, token: &str) -> Result<(), String>;
    fn remove(&self, id: &str) -> Result<(), String>;
    /// Authorize a ready launcher with a single nonblocking signal. All launch
    /// data is staged first, and the launcher must wait for this signal to run.
    fn authorize_start(&self, start: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        start()
    }
}

/// Admits one approval or question answer write. The adapter claims it with
/// `try_submit` at the exact point its write begins, so Stop either revokes
/// the permit before the claim (no write) or finds the write already begun.
#[derive(Clone, Debug, Default)]
pub struct ResponsePermit(Arc<AtomicU8>);
impl ResponsePermit {
    const LIVE: u8 = 0;
    const SUBMITTING: u8 = 1;
    const REVOKED: u8 = 2;

    /// Claims the write; false once the permit was revoked or already claimed.
    pub fn try_submit(&self) -> bool {
        self.0
            .compare_exchange(
                Self::LIVE,
                Self::SUBMITTING,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
    }

    /// Stops a write that has not begun. A claimed write is left alone: it
    /// began before Stop was recorded and its result stays uncertain.
    pub fn revoke(&self) {
        let _ = self.0.compare_exchange(
            Self::LIVE,
            Self::REVOKED,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
    }

    /// An early check only; a write must claim the permit with `try_submit`.
    pub fn is_live(&self) -> bool {
        self.0.load(Ordering::SeqCst) == Self::LIVE
    }
}

/// A single native write can win against cancellation of an admitted steer.
#[derive(Clone, Debug, Default)]
pub struct SteerPermit(Arc<AtomicU8>);
impl SteerPermit {
    const WAITING: u8 = 0;
    const SUBMITTING: u8 = 1;
    const REVOKED: u8 = 2;

    pub fn try_submit(&self) -> bool {
        self.0
            .compare_exchange(
                Self::WAITING,
                Self::SUBMITTING,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
    }

    pub fn revoke_before_submit(&self) -> bool {
        self.0.compare_exchange(
            Self::WAITING,
            Self::REVOKED,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) != Err(Self::SUBMITTING)
    }
}

/// An agent can send ordinary text without being the user. Only app-composed
/// deliveries use synthetic input on providers that support it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteerOrigin {
    User,
    Agent,
    App,
}

#[derive(Clone, Debug)]
pub enum ProviderControl {
    Steer {
        command_id: String,
        text: String,
        attachments: Vec<attached_input::PreparedAttachment>,
        /// The resolved Skills the guidance carries (GEN-75).
        skills: Vec<bytebite_code_contracts::SkillSelection>,
        permit: SteerPermit,
        origin: SteerOrigin,
    },
    Interrupt,
    Shutdown,
    Answer {
        reference: String,
        option_id: String,
        permit: ResponsePermit,
    },
    AnswerQuestion {
        reference: String,
        answers: Vec<QuestionAnswer>,
        permit: ResponsePermit,
    },
}

#[derive(Clone)]
pub struct ProviderDescriptor {
    pub name: String,
    pub requires_setup: bool,
    /// Permission policy the provider enforces, shown before submission and recorded on the Turn.
    pub runtime_mode: String,
    pub capabilities: ProviderCapabilities,
}

#[derive(Clone, Debug)]
pub struct ProviderVersion {
    pub version: String,
    pub compatibility: ProviderCompatibility,
}

#[async_trait]
pub trait Provider: Send + Sync + 'static {
    /// Local metadata only. Opening Extensions must never launch the provider.
    fn extension_sources(&self) -> &'static [extensions::ExtensionSource] {
        &[]
    }
    fn plugin_market(&self) -> Option<bytebite_code_contracts::PluginMarket> {
        None
    }
    /// Only engine-authorized operations. No renderer-supplied process, path or flags.
    async fn plugin_command(
        &self,
        _workspace: &std::path::Path,
        _change: Option<&bytebite_code_contracts::PluginChange>,
        _registry: Arc<dyn RuntimeRegistry>,
    ) -> Result<Vec<bytebite_code_contracts::MarketPlugin>, String> {
        Err("This harness has no plugin marketplace.".into())
    }
    /// Change a server in a file the harness rewrites itself.
    async fn change_server(
        &self,
        _workspace: &std::path::Path,
        _change: &extensions::ServerChange,
        _registry: Arc<dyn RuntimeRegistry>,
    ) -> Result<(), String> {
        Err("This harness has no command for this change.".into())
    }
    fn signs_in_to_servers(&self) -> bool {
        false
    }
    /// The harness opens the browser and keeps the credentials.
    async fn sign_in_to_server(
        &self,
        _workspace: &std::path::Path,
        _name: &str,
        _request: sign_in::SignInRequest,
    ) -> Result<(), String> {
        Err("Sign in to this server from the harness.".into())
    }
    /// Only a workspace-independent configuration directory is a profile target.
    fn extension_home(&self) -> Option<PathBuf> {
        None
    }
    /// The native configuration directory used for a conversation in this workspace.
    fn configuration_directory(&self, _workspace: &std::path::Path) -> Option<PathBuf> {
        None
    }
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        None
    }
    /// A current mode no more permissive than a retired Turn mode, solely
    /// for comparing remote launch permissions. Unknown modes stay blocked.
    fn historical_mode_ceiling(&self, _mode: &str) -> Option<&'static str> {
        None
    }
    /// The longest, in seconds and with margin, this provider holds one tool
    /// call on the app's agent endpoint open: the cap of a waiting call its
    /// agent makes there (`wait`, `task_wait`, a waiting `delegate`).
    fn agent_call_seconds(&self) -> u32 {
        bytebite_code_contracts::agent_calls::AGENT_WAIT_MAX_SECONDS
    }
    /// After a successful admission probe, return the identity of the settings
    /// this adapter fixes at launch. A one-shot adapter has no reuse key.
    fn runtime_reuse_key(&self, _launch: &RuntimeLaunch) -> Option<execution::RuntimeReuseKey> {
        None
    }
    /// This adapter can attach independent Sessions to an instance's process.
    fn shares_runtime(&self) -> bool {
        false
    }
    /// Include this provider's dedicated processes in the quiet-process cap.
    fn caps_quiet_runtimes(&self) -> bool {
        false
    }
    async fn open_shared_runtime(
        &self,
        _launch: execution::SharedRuntimeLaunch,
    ) -> Result<Arc<dyn execution::SharedProviderRuntime>, String> {
        Err("This provider does not share runtimes".into())
    }
    /// Freeze verified configuration for an accepted Turn, independent of later draft inspection.
    fn for_turn(&self) -> Arc<dyn Provider>;
    /// Inspect only the executable version on a Turn-bound provider, before accepting
    /// a message. Called off the UI thread and without the engine lock. The bound
    /// provider retains the result so execution uses this preparation once.
    fn prepare_version(&self) -> Result<Option<ProviderVersion>, String> {
        Ok(None)
    }
    /// Prepare admission in the chosen workspace. Implementations that start a
    /// process must register it durably and release it when this future is dropped.
    async fn prepare_version_owned(
        self: Arc<Self>,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        // Legacy non-process checks may block. They retain no runtime registry or
        // engine state and can finish independently after cancellation.
        tokio::task::spawn_blocking(move || self.prepare_version())
            .await
            .map_err(|error| format!("Provider version check failed: {error}"))?
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Provider".into(),
            requires_setup: false,
            runtime_mode: "Provider-defined".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }
    /// Some CLIs register every check directory as a project. They can supply
    /// a kept directory for checks without a selected workspace.
    fn passive_check_directory(&self) -> Option<Result<PathBuf, String>> {
        None
    }
    async fn inspect(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Err("Provider does not require setup".into())
    }
    /// Keep the CLI version from this check when a later sign-in check prevents
    /// catalog discovery. The output belongs to this invocation only.
    async fn inspect_with_version(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        _installed: &mut Option<String>,
    ) -> Result<ProviderAvailability, InspectionError> {
        self.inspect(workspace, registry).await.map_err(Into::into)
    }
    /// Install a missing CLI using only the adapter's built-in installer.
    async fn install(
        &self,
        _registry: Arc<dyn RuntimeRegistry>,
        _cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<(), String> {
        Err("This provider requires manual installation.".into())
    }
    /// Resolve the installation behind the selected executable without mutating it.
    async fn installation(
        &self,
        _registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn maintenance::ProviderInstallation>> {
        None
    }
    /// Read the version of exactly `executable`, a path `installation` resolved,
    /// in a bounded, owned process that sends no model request. Like `inspect`,
    /// a started process is registered durably and released when this future is
    /// dropped. `None` when it could not be read.
    async fn executable_version(
        &self,
        _executable: PathBuf,
        _workspace: PathBuf,
        _registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        None
    }
    fn classify_update_target(&self, _version: &str) -> ProviderCompatibility {
        ProviderCompatibility::Unknown
    }
    /// Drop executable discovery cached by this instance, leaving already bound Turns alone.
    fn refresh_installation(&self) {}
    /// Run the provider's own sign-in for this instance's configuration directory and return when
    /// it finished, failed or was cancelled. A finished sign-in is confirmed by the next check.
    async fn sign_in(&self, _request: sign_in::SignInRequest) -> Result<(), String> {
        Err("This provider cannot sign in from ByteBite Code.".into())
    }
    /// Whether `read_usage_limits` reads the account's plan usage limits.
    fn reads_usage_limits(&self) -> bool {
        false
    }
    /// Whether an explicit refresh can discover limits for a previously
    /// unsupported account without first rechecking the provider.
    fn retries_unsupported_usage(&self) -> bool {
        false
    }
    /// Read the signed-in account's plan usage limits in a bounded, owned
    /// runtime that sends no model request. Like `inspect`, a started process is
    /// registered durably and released when this future is dropped.
    async fn read_usage_limits(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<UsageLimitsReport, String> {
        Err("Provider does not report usage limits".into())
    }
    /// Whether `read_command_catalog` lists this provider's commands and Skills.
    fn lists_commands(&self) -> bool {
        false
    }
    /// Read the slash menu list for a workspace folder in a bounded, owned
    /// runtime that sends no prompt (GEN-75). Like `inspect`, a started process
    /// is registered durably and released when this future is dropped.
    /// `cancel` asks the read to end early, cleaning up what it started.
    async fn read_command_catalog(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
        _cancel: catalog_cancel::CatalogCancel,
    ) -> Result<Vec<bytebite_code_contracts::ProviderCommand>, String> {
        Err("Provider does not list commands".into())
    }
    /// Refuse a message before it is accepted, with the sentence to show; the
    /// draft stays. Claude Code refuses its hidden commands typed by hand.
    /// `only_text`: the message has neither attachments nor Skills.
    fn message_refusal(&self, _text: &str, _only_text: bool) -> Option<String> {
        None
    }
    /// Whether a message is this provider's compaction command, which the
    /// engine runs as a compaction Turn (GEN-73). `only_text`: the message has
    /// neither attachments nor Skills. Such a provider also compacts
    /// automatically, with the message `/compact`.
    fn is_compaction(&self, _text: &str, _only_text: bool) -> bool {
        false
    }

    /// Commands reserved for the user, including adapters that can run
    /// compaction but cannot report its outcome to the engine.
    fn is_user_compaction_command(&self, text: &str, only_text: bool) -> bool {
        self.is_compaction(text, only_text)
    }
    /// Input-only decoder for an external conversation, where supported.
    fn external_history_reader(&self) -> Option<external_history::HistoryReader> {
        None
    }
    /// Where this instance's provider keeps native session history on this
    /// machine and how to read its token use. Reading performs no provider I/O
    /// beyond local files.
    fn usage_history(&self) -> Option<usage_history::UsageHistorySource> {
        None
    }
    fn usage_databases(&self) -> Option<usage_history::UsageDatabaseSource> {
        None
    }
    /// A separate, bounded and isolated text-generation operation.
    async fn generate_title(&self, _request: title::TitleRequest) -> Result<String, String> {
        Err("Provider does not support title generation".into())
    }
    /// Check the installed CLI before offering read-only generation.
    fn supports_dashboard(&self, _version: &str) -> bool {
        false
    }
    /// One read-only Dashboard generation. Only the engine can authorize
    /// resuming a previous answer via the opaque ID returned alongside it.
    async fn dashboard(
        &self,
        _request: title::TitleRequest,
        _conversation: Option<&str>,
    ) -> Result<(bytebite_code_contracts::DashboardReply, Option<String>), String> {
        Err("Provider does not support Dashboard".into())
    }
    /// End only the runtime named by a durable store-owned token.
    fn reap_runtime(&self, _token: &str) -> Result<(), String> {
        Err("Provider cannot reap owned runtime".into())
    }
    /// Launch using this factory's frozen executable, version and profile.
    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<protocol::ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String>;
}

#[cfg(test)]
mod tests {
    use super::ResponsePermit;

    #[test]
    fn a_response_permit_revoked_before_its_claim_admits_no_write() {
        let permit = ResponsePermit::default();
        permit.revoke();
        assert!(!permit.try_submit());
        assert!(!permit.is_live());
    }

    #[test]
    fn revoking_a_claimed_response_permit_leaves_the_write_begun() {
        let permit = ResponsePermit::default();
        assert!(permit.try_submit());
        permit.revoke();
        // The claim stands; a second claim of the same permit is refused.
        assert!(!permit.try_submit());
        assert!(!permit.is_live());
    }
}
