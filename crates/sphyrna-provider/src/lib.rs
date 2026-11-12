mod process;
pub mod protocol;
use async_trait::async_trait;
pub use process::ProcessProvider;
use sphyrna_contracts::{ModelSelection, ProviderAvailability};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::mpsc;

#[derive(Clone, Debug)]
pub struct StartRequest {
    pub workspace: PathBuf,
    pub text: String,
    pub model_selection: ModelSelection,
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

#[derive(Clone, Debug)]
pub enum ProviderControl {
    Interrupt,
    Shutdown,
    Answer {
        reference: String,
        option_id: String,
        permit: ResponsePermit,
    },
}

#[derive(Clone)]
pub struct ProviderDescriptor {
    pub name: String,
    pub requires_setup: bool,
    /// Permission policy the provider enforces, shown before submission and recorded on the Turn.
    pub runtime_mode: String,
}

#[async_trait]
pub trait Provider: Send + Sync {
    /// Freeze verified configuration for an accepted Turn, independent of later draft inspection.
    fn for_turn(&self) -> Arc<dyn Provider>;
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Scripted fake provider".into(),
            requires_setup: false,
            runtime_mode: "Scripted peer".into(),
        }
    }
    async fn inspect(&self, _workspace: PathBuf) -> Result<ProviderAvailability, String> {
        Err("Provider does not require setup".into())
    }
    /// Own and reap the runtime and its work before returning, including errors/shutdown.
    async fn run(
        &self,
        request: StartRequest,
        controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<protocol::ProviderEvent>,
    ) -> Result<(), String>;
}
