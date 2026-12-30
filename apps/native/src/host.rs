//! One process owns the store, engine and both external admission paths.
#[cfg(feature = "acceptance")]
mod acceptance;
#[cfg(all(
    any(windows, target_os = "linux"),
    any(test, not(feature = "acceptance"))
))]
mod activation;
mod agent_endpoint;
#[cfg(not(feature = "acceptance"))]
mod providers;
mod store;

use crate::drafts::DraftStore;
use bytebite_code_agent_endpoint::AgentEndpoint;
use bytebite_code_engine::{Engine, ErrorLog, LocalError};
use bytebite_code_remote::RemoteHost;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::OnceCell;

pub struct Host {
    pub engine: Engine,
    pub directory: PathBuf,
    pub remote: RemoteHost,
    pub upgraded: bool,
    pub(crate) imported_channel: Option<crate::app_updates::Channel>,
    pub errors: Option<ErrorLog>,
    pub reopen: Option<async_channel::Receiver<()>>,
    endpoint: Option<Arc<AgentEndpoint>>,
    started: std::sync::Once,
    stopped: OnceCell<()>,
    // Drop last. The engine also locks the database for the lifetime of its clones.
    _ownership: store::Ownership,
}

impl Host {
    /// Call on a worker with the application's Tokio runtime entered. Storage
    /// and runtime recovery must be owned before provider discovery begins.
    /// None means another instance owns this profile and took the launch.
    pub fn open_or_activate() -> Result<Option<(Self, DraftStore)>, String> {
        #[cfg(feature = "acceptance")]
        let launch = acceptance::Launch::read()?;
        #[cfg(feature = "acceptance")]
        let path = launch.store.clone();
        #[cfg(not(feature = "acceptance"))]
        let path = store::application()?;

        #[cfg(feature = "acceptance")]
        let (directory, ownership) = store::acquire(&path)?;
        #[cfg(not(feature = "acceptance"))]
        let (directory, ownership) = {
            let (directory, owner) = store::claim(&path)?;
            let Some(owner) = owner else {
                #[cfg(any(windows, target_os = "linux"))]
                if activation::request(&directory) {
                    return Ok(None);
                }
                return Err("The store is already in use.".into());
            };
            (directory, owner)
        };
        #[cfg(all(any(windows, target_os = "linux"), not(feature = "acceptance")))]
        let reopen = activation::listen(&directory);
        #[cfg(any(feature = "acceptance", not(any(windows, target_os = "linux"))))]
        let reopen = None;
        #[cfg(feature = "acceptance")]
        let (providers, workspace) = launch.providers(&directory)?;
        #[cfg(not(feature = "acceptance"))]
        let (providers, workspace) = (providers::installed()?, PathBuf::new());

        let retained = crate::drafts::attachments::retained(&directory)?;
        // Keep the ownership scan read-only, then verify writable composer
        // setup before starting the engine, its workers or external access.
        let store = DraftStore::open(&directory)?;
        let errors = ErrorLog::start(&directory).ok();
        let engine = Engine::open_with_managed_drafts(
            workspace,
            providers,
            directory.clone(),
            errors.clone(),
            &retained,
        );

        // A storage fault stays visible in the engine snapshot. Remote access
        // must not restore a profile when the store is unavailable.
        let endpoint = agent_endpoint::start(&engine, errors.as_ref());
        let folder = engine
            .read_settings()
            .is_ok()
            .then_some(directory.as_path());
        let remote = RemoteHost::new(engine.clone(), folder);
        // This only records the installed version. It cannot start a check,
        // download or installer, including in isolated acceptance profiles.
        // Only a disposable acceptance profile can activate a rehearsed
        // choice. The current native setting takes precedence on every read.
        let imported_channel = if cfg!(feature = "acceptance") && folder.is_some() {
            store
                .beta_preference(crate::drafts::LOCAL, "bytebite.appUpdateChannel", &[])
                .ok()
                .flatten()
                .and_then(|channel| match channel.as_str() {
                    "stable" => Some(crate::app_updates::Channel::Stable),
                    "beta" => Some(crate::app_updates::Channel::Beta),
                    _ => None,
                })
        } else {
            None
        };
        let upgraded = folder.is_some_and(|path| {
            crate::app_updates::upgrade_notice(
                path,
                env!("CARGO_PKG_VERSION"),
                imported_channel.is_some(),
            )
            .unwrap_or(false)
        });
        let host = Self {
            reopen,
            upgraded,
            imported_channel,
            engine,
            directory,
            remote,
            errors,
            endpoint,
            started: std::sync::Once::new(),
            stopped: OnceCell::new(),
            _ownership: ownership,
        };
        Ok(Some((host, store)))
    }

    /// Startup checks arm the engine's automatic resume timers. The first
    /// usable frame, including its Cancel controls, must precede that clock.
    pub fn window_ready(&self) {
        self.started.call_once(|| {
            let restoring = self.remote.clone();
            tokio::spawn(async move {
                restoring.restore().await;
            });
            let engine = self.engine.clone();
            tokio::task::spawn_blocking(move || engine.start_provider_checks());
        });
    }

    /// The engine also leases every remote workspace operation, including
    /// open terminals and file transfers. Its admission lock is the last check.
    pub fn reserve_idle_quit(&self) -> bool {
        !self.remote.has_live_work() && self.engine.reserve_idle_shutdown()
    }

    fn close_access(&self) {
        if let Some(reopen) = &self.reopen {
            reopen.close();
        }
        self.remote.shutdown();
        if let Some(endpoint) = &self.endpoint {
            endpoint.close();
        }
        self.engine.stop_agent_endpoint();
    }

    pub async fn shutdown(&self) {
        self.stopped
            .get_or_init(|| async {
                self.close_access();
                // Match desktop Quit. Only an already accepted installer can
                // extend the deadline. Startup recovery reaps any other leftovers.
                let clean = self.engine.shutdown_within(Duration::from_secs(10)).await;
                let errors = self.errors.clone();
                let engine = self.engine.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    if let Some(log) = errors {
                        if !clean {
                            log.record(LocalError::HostOperation);
                        }
                        let _ = log.flush();
                    }
                    let _ = engine.flush_provider_log();
                })
                .await;
            })
            .await;
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // Even an aborted launch must not leave an endpoint holding the engine.
        if !self.stopped.initialized() {
            self.close_access();
        }
    }
}
