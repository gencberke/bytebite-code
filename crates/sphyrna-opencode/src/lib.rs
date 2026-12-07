//! The OpenCode adapter: the user's installed `opencode` CLI as a provider,
//! driven through its Agent Client Protocol server (`opencode acp`).
//!
//! This slice holds the checks, the descriptor and the work-mode catalog
//! (GEN-302 slice 2). Turns over `opencode acp` come with slice 4; until then
//! `open_runtime` refuses before starting anything.

mod catalog;
mod compatibility;

use async_trait::async_trait;
use sphyrna_contracts::{
    InteractionMode, ModelInfo, PermissionLevel, ProviderAvailability, ProviderCapabilities,
    ProviderCompatibility, WorkModeCatalog, WorkModeInfo, WorkModes,
};
use sphyrna_provider::{
    Provider, ProviderDescriptor, ProviderRuntime, RuntimeLaunch, RuntimeRegistry,
    protocol::ProviderEvent,
};
use sphyrna_runtime::{Job, ProbeFailure, ProviderExecutable};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::sync::mpsc;

pub use sphyrna_runtime::ExecutableSearch;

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
}

impl OpenCodeProvider {
    /// Find `opencode` on the user's PATH and in its install folder.
    pub fn installed(search: ExecutableSearch) -> Self {
        Self {
            selected: Arc::new(Mutex::new(Selection::default())),
            search: Some(search),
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
        }
    }
}

fn probe_failure(failure: ProbeFailure) -> String {
    match failure {
        ProbeFailure::Start(error) | ProbeFailure::Read(error) | ProbeFailure::Cleanup(error) => {
            error
        }
        ProbeFailure::Oversized => "OpenCode check output exceeds 64 KiB".into(),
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
    sphyrna_runtime::probe(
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
/// lists OpenCode's free models, so a listing proves no sign-in.
async fn models(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<Vec<ModelInfo>, String> {
    sphyrna_runtime::probe(
        executable,
        workspace,
        &["--standalone", "models"],
        registry,
        None,
        probe_failure,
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
    fn for_turn(&self) -> Arc<dyn Provider> {
        let mut provider = self.clone();
        provider.selected = Arc::new(Mutex::new(self.selected.lock().unwrap().clone()));
        Arc::new(provider)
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

    /// The modes Antigravity offers, mapped onto OpenCode's permission rules
    /// when Turns are built (spec, Runtime modes).
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            default_modes: WorkModes {
                runtime_mode: "manual".into(),
                interaction_mode: InteractionMode::Default,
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
            runtime_mode: "Manual".into(),
            capabilities: ProviderCapabilities {
                attachments: true,
                continuation: true,
                interrupt: true,
                approvals: true,
                questions: true,
                ..Default::default()
            },
        }
    }

    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        Job::reap(token)
    }

    async fn inspect(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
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
            Some(search) => search.resolve(&EXECUTABLE).await?,
            None => match path {
                Some(path) if path.is_file() => path,
                Some(path) => return Err(missing_at(&path)),
                None => return Err("OpenCode executable unavailable".into()),
            },
        };
        let version = version(&path, &workspace, registry.clone()).await?;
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
        _: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        Err("OpenCode Turns are not available in this build yet".into())
    }
}
