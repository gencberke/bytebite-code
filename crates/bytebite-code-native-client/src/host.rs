//! One process owns the store, engine and both external admission paths.
#[cfg(feature = "acceptance")]
mod acceptance;
#[cfg(any(
    all(windows, any(test, not(feature = "acceptance"))),
    all(target_os = "linux", not(feature = "acceptance"))
))]
mod activation;
mod agent_endpoint;
mod crash;
#[cfg(not(feature = "acceptance"))]
mod providers;
mod store;
#[cfg(feature = "transfer")]
pub mod transfer;

use crate::{
    app_updates::{AppUpdates, Channel, Restart},
    drafts::DraftStore,
};
use bytebite_code_agent_endpoint::AgentEndpoint;
use bytebite_code_engine::{Engine, ErrorLog, LocalError};
use bytebite_code_remote::RemoteHost;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::OnceCell;

pub struct Host {
    pub(crate) engine: Engine,
    pub workspace: crate::workspace_access::LocalWorkspace,
    pub local_settings: crate::local_settings::LocalSettings,
    pub(crate) directory: PathBuf,
    pub(crate) remote: RemoteHost,
    upgrade: std::sync::Mutex<Option<crate::app_updates::UpgradeNotice>>,
    pub imported_channel: Option<crate::app_updates::Channel>,
    pub diagnostics: Diagnostics,
    pub reopen: Option<async_channel::Receiver<()>>,
    endpoint: Option<Arc<AgentEndpoint>>,
    started: std::sync::Once,
    stopped: OnceCell<bool>,
    // Drop last. The engine also locks the database for the lifetime of its clones.
    ownership: std::sync::Mutex<Option<store::Ownership>>,
}

#[derive(Clone)]
pub struct Diagnostics(Option<ErrorLog>);

impl Diagnostics {
    pub fn read(&self) -> Result<bytebite_code_contracts::LocalErrorLogSnapshot, String> {
        self.0
            .as_ref()
            .ok_or("The local error log is unavailable.")?
            .read()
    }
}

impl Host {
    pub fn connect(&self) -> Result<crate::connection::Connected, String> {
        crate::connection::Connection::start(self.engine.clone())
    }

    pub fn open_editor(
        &self,
        request: bytebite_code_contracts::EditorOpenRequest,
    ) -> impl std::future::Future<Output = Result<bytebite_code_contracts::EditorOpenResult, String>>
    + Send
    + 'static
    + use<> {
        crate::platform::open_editor(self.engine.clone(), request)
    }

    pub fn scene_folder(&self) -> PathBuf {
        self.directory.join("scenes")
    }

    pub fn page_recovery(&self) -> crate::page_recovery::Recovery {
        crate::page_recovery::Recovery::open(&self.directory)
    }

    pub fn workspace_preferences(&self) -> crate::workspace::WorkspacePreferences {
        crate::workspace::WorkspacePreferences::open(&self.directory)
    }

    pub fn branches(
        &self,
        dispatch: &crate::dispatch::Dispatch,
    ) -> Result<crate::branches::Branches, String> {
        crate::branches::Branches::open(&self.directory, self.engine.clone(), dispatch.clone())
    }

    pub fn remote_has_live_work(&self) -> bool {
        self.remote.has_live_work()
    }

    pub fn remote_access_at_risk(&self) -> bool {
        self.remote.has_unsaved_access().unwrap_or(true)
    }

    /// Call on a worker with the application's Tokio runtime entered. Storage
    /// and runtime recovery must be owned before provider discovery begins.
    /// None means another instance owns this profile and took the launch.
    pub fn open_or_activate(
        revision: &'static str,
    ) -> Result<Option<(Self, crate::delivery::LocalMessages)>, String> {
        Self::open(
            Some(revision),
            #[cfg(feature = "acceptance")]
            acceptance::Launch::read()?,
        )
    }

    fn open(
        revision: Option<&'static str>,
        #[cfg(feature = "acceptance")] launch: acceptance::Launch,
    ) -> Result<Option<(Self, crate::delivery::LocalMessages)>, String> {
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
        // Only the profile owner may install process-wide diagnostics. A
        // missing or redirected log folder must not block engine recovery. The
        // hook then keeps its reports in the profile folder itself.
        if let Some(revision) = revision {
            crash::install(&directory, revision);
        }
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
        let mut store = DraftStore::open(&directory)?;
        let errors = ErrorLog::start(&directory).ok();
        let engine = Engine::open_with_managed_drafts(
            workspace,
            providers,
            directory.clone(),
            errors.clone(),
            &retained,
        );

        // A busy journal must not take away Stop. Unpaired edits revoke
        // cleanup on the next launch, even after an earlier history restore.
        if store.recover_local_drafts(&engine).is_err()
            && let Some(log) = &errors
        {
            log.record(LocalError::StorageWrite);
        }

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
        let upgrade = folder.and_then(|path| {
            crate::app_updates::upgrade_notice(
                path,
                env!("CARGO_PKG_VERSION"),
                imported_channel.is_some(),
            )
            .ok()
            .flatten()
        });
        let host = Self {
            reopen,
            upgrade: std::sync::Mutex::new(upgrade),
            imported_channel,
            workspace: crate::workspace_access::LocalWorkspace::new(engine.clone()),
            local_settings: crate::local_settings::LocalSettings::new(engine.clone()),
            engine,
            directory,
            remote,
            diagnostics: Diagnostics(errors),
            endpoint,
            started: std::sync::Once::new(),
            stopped: OnceCell::new(),
            ownership: std::sync::Mutex::new(Some(ownership)),
        };
        let messages = crate::delivery::Composers::new(host.engine.clone(), store);
        Ok(Some((host, messages)))
    }

    pub fn show_upgrade_notice(&self) -> bool {
        self.upgrade
            .lock()
            .is_ok_and(|n| n.as_ref().is_some_and(|n| n.show))
    }

    /// Startup checks arm the engine's automatic resume timers. The first
    /// usable frame, including its Cancel controls, must precede that clock.
    pub fn window_ready(&self) {
        self.started.call_once(|| {
            if let Ok(mut notice) = self.upgrade.lock()
                && let Some(pending) = notice.take()
            {
                // The file is already synced. Only the atomic rename remains.
                let _ = pending.window_ready();
            }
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

    pub fn app_updates(&self, saved: Option<Channel>) -> AppUpdates {
        AppUpdates::private(saved, self.imported_channel)
    }

    pub fn reserve_restart(self: &Arc<Self>, restart: Restart) -> Option<IdleRestart> {
        if self.remote.has_live_work()
            || !self
                .engine
                .reserve_idle_restart(restart.saved.map(Channel::key))
        {
            return None;
        }
        Some(IdleRestart {
            host: self.clone(),
            restart,
        })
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

    pub async fn shutdown(&self) -> bool {
        *self
            .stopped
            .get_or_init(|| async {
                self.close_access();
                // Match desktop Quit. Only an already accepted installer can
                // extend the deadline. Startup recovery reaps any other leftovers.
                let clean = self.engine.shutdown_within(Duration::from_secs(10)).await;
                let errors = self.diagnostics.0.clone();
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
                clean
            })
            .await
    }
}

/// No normal Quit approval can produce this single-use handoff.
pub struct IdleRestart {
    host: Arc<Host>,
    restart: Restart,
}

impl IdleRestart {
    pub async fn finish(self) -> Result<(), String> {
        let clean = self.host.shutdown().await;
        self.restart.handoff(clean, || {
            self.host.engine.release_history_for_restart()
                && self
                    .host
                    .ownership
                    .lock()
                    .is_ok_and(|mut guard| guard.take().is_some())
        })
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

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    #[test]
    fn diagnostic_reader_is_bound_to_the_supplied_profile_and_has_no_fallback() {
        let one = tempfile::tempdir().unwrap();
        let two = tempfile::tempdir().unwrap();
        let first = ErrorLog::start(one.path()).unwrap();
        let second = ErrorLog::start(two.path()).unwrap();
        first.record(bytebite_code_engine::LocalError::HostOperation);
        let snapshot = Diagnostics(Some(first)).read().unwrap();
        assert!(snapshot.content.contains("[host.operation]"));
        assert!(std::path::Path::new(&snapshot.path).starts_with(one.path()));
        assert!(Diagnostics(Some(second)).read().unwrap().content.is_empty());
        assert!(Diagnostics(None).read().is_err());
    }
}
