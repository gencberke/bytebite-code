pub mod attached_input;
pub mod compatibility;
pub mod maintenance;
pub mod protocol;
pub mod title;
use async_trait::async_trait;
use sphyrna_contracts::{
    ModelSelection, ProviderAvailability, ProviderCapabilities, ProviderCompatibility,
    QuestionAnswer, WorkModeCatalog, WorkModes,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct StartRequest {
    pub attachments: Vec<attached_input::PreparedAttachment>,
    pub work_modes: Option<WorkModes>,
    pub workspace: PathBuf,
    pub text: String,
    pub model_selection: ModelSelection,
    pub conversation_reference: Option<String>,
    pub runtime_registry: Option<Arc<dyn RuntimeRegistry>>,
}

/// Durable store-owned records fence runtime launch and recovery.
pub trait RuntimeRegistry: Send + Sync {
    fn store(&self, id: &str, token: &str) -> Result<(), String>;
    fn remove(&self, id: &str) -> Result<(), String>;
}

#[derive(Clone, Debug)]
pub struct ResponsePermit(Arc<AtomicBool>);
impl Default for ResponsePermit {
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }
}
impl ResponsePermit {
    pub fn revoke(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
    pub fn is_live(&self) -> bool {
        self.0.load(Ordering::SeqCst)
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

#[derive(Clone, Debug)]
pub enum ProviderControl {
    Steer {
        command_id: String,
        text: String,
        permit: SteerPermit,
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
    /// The native configuration directory used for a conversation in this workspace.
    fn configuration_directory(&self, _workspace: &std::path::Path) -> Option<PathBuf> {
        None
    }
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        None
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
    async fn inspect(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Err("Provider does not require setup".into())
    }
    /// Resolve the installation behind the selected executable without mutating it.
    async fn installation(
        &self,
        _registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn maintenance::ProviderInstallation>> {
        None
    }
    fn classify_update_target(&self, _version: &str) -> ProviderCompatibility {
        ProviderCompatibility::Unknown
    }
    /// Drop executable discovery cached by this instance, leaving already bound Turns alone.
    fn refresh_installation(&self) {}
    /// A separate, bounded and isolated text-generation operation.
    async fn generate_title(&self, _request: title::TitleRequest) -> Result<String, String> {
        Err("Provider does not support title generation".into())
    }
    /// End only the runtime named by a durable store-owned token.
    fn reap_runtime(&self, _token: &str) -> Result<(), String> {
        Err("Provider cannot reap owned runtime".into())
    }
    /// Own and reap the runtime and its work before returning, including errors/shutdown.
    async fn run(
        &self,
        request: StartRequest,
        controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<protocol::ProviderEvent>,
    ) -> Result<(), String>;
}
