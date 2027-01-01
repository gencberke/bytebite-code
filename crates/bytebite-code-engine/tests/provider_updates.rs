use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, EngineUpdate, ModelInfo, ModelSelection, ProviderAvailability, ProviderCapabilities,
    ProviderDriver, ProviderProfileConfig, ProviderUpdate, ProviderUpdateCheckState,
    ProviderUpdateState, TurnStatus,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry,
    maintenance::ProviderInstallation,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
    },
};
use tokio::{
    sync::Notify,
    time::{Duration, sleep, timeout},
};

#[derive(Default)]
struct Installed {
    version: AtomicU32,
    mode: AtomicU32,
    calls: AtomicU32,
    discoveries: AtomicU32,
    inspect_calls: AtomicU32,
    models_for_version: AtomicBool,
    canonicalize_availability: AtomicBool,
    stuck_inspect_version: Mutex<Option<String>>,
    discovery_gate: Notify,
    held_discoveries: AtomicU32,
    unowned: AtomicBool,
    moved: AtomicBool,
    offline: AtomicU32,
    failing_checks: AtomicU32,
    catalog_failed: AtomicBool,
    signed_out: AtomicBool,
    held_checks: AtomicU32,
    check_gate: Notify,
    held_latest: AtomicU32,
    latest_gate: Notify,
    fresh_probes: AtomicU32,
    held_spawns: AtomicU32,
    spawn_gate: Notify,
    held_authorizations: AtomicU32,
    authorization_gate: Notify,
    hold: Notify,
    release_turn: Notify,
    runs: Mutex<Vec<u32>>,
    /// A scripted executable the adapter currently finds; its script prints its version.
    active: Mutex<Option<PathBuf>>,
    /// Executables whose own version the engine read.
    probed_executables: Mutex<Vec<PathBuf>>,
    /// An executable resolved by the real installer resolution.
    resolved: Mutex<Option<PathBuf>>,
}

/// The version a scripted executable prints: `echo <version>`.
fn script_version(path: &std::path::Path) -> String {
    std::fs::read_to_string(path)
        .unwrap()
        .trim()
        .rsplit(' ')
        .next()
        .unwrap()
        .to_owned()
}

#[cfg(unix)]
fn script(path: &std::path::Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[derive(Clone)]
struct Peer {
    name: &'static str,
    manual: bool,
    installed: Arc<Installed>,
    bound: Option<u32>,
}

impl Peer {
    fn new(name: &'static str, manual: bool) -> Self {
        let installed = Arc::new(Installed::default());
        installed.version.store(1, SeqCst);
        Self {
            name,
            manual,
            installed,
            bound: None,
        }
    }

    fn version(&self) -> u32 {
        self.bound
            .unwrap_or_else(|| self.installed.version.load(SeqCst))
    }
}

#[async_trait]
impl ProviderInstallation for Peer {
    fn identity(&self) -> String {
        match self.installed.active.lock().unwrap().as_ref() {
            Some(path) => path.display().to_string(),
            None => self.name.into(),
        }
    }
    fn command(&self) -> String {
        format!("installer upgrade {}", self.name)
    }
    fn can_update(&self) -> bool {
        !self.manual
    }
    fn executable(&self) -> Option<PathBuf> {
        self.installed.active.lock().unwrap().clone()
    }

    async fn latest(
        &self,
        fresh_since: Option<std::time::Instant>,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        if fresh_since.is_some() {
            // Hold inside the provider after the engine has asked for a probe,
            // so a refusal depends on the runtime's launch boundary.
            if take_one(&self.installed.held_latest) {
                self.installed.latest_gate.notified().await;
            }
            registry.store("release-probe", "fixture").ok()?;
            let started = registry.authorize_start(&mut || {
                self.installed.fresh_probes.fetch_add(1, SeqCst);
                Ok(())
            });
            registry.remove("release-probe").ok()?;
            started.ok()?;
        }
        (self.installed.offline.load(SeqCst) == 0).then(|| "1.0.2".into())
    }

    async fn update(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
        progress: &mut (dyn FnMut(String) + Send),
    ) -> Result<Option<String>, String> {
        // The gap between the engine's start decision and the spawn.
        if take_one(&self.installed.held_spawns) {
            self.installed.spawn_gate.notified().await;
        }
        // Like the real installer, record the owned runtime before it starts;
        // a refused record means nothing started.
        registry.store(INSTALLER_JOB, "fake-installer")?;
        registry.store(INSTALLER_JOB, "fake-installer-with-identity")?;
        if take_one(&self.installed.held_authorizations) {
            self.installed.authorization_gate.notified().await;
        }
        if let Err(error) = registry.authorize_start(&mut || {
            self.installed.calls.fetch_add(1, SeqCst);
            Ok(())
        }) {
            registry.remove(INSTALLER_JOB)?;
            return Err(error);
        }
        progress("Installer started".into());
        let result = match self.installed.mode.load(SeqCst) {
            1 => Err("Installer could not write the package".into()),
            2 => Ok(None),
            3 => {
                registry.remove(INSTALLER_JOB)?;
                panic!("the scripted installer panicked")
            }
            _ => {
                self.installed.hold.notified().await;
                self.installed.version.store(2, SeqCst);
                Ok(None)
            }
        };
        registry.remove(INSTALLER_JOB)?;
        result
    }
}

const INSTALLER_JOB: &str = "fake-installer-job";

fn owned_runtimes(store: &tempfile::TempDir) -> Vec<String> {
    let db = rusqlite::Connection::open(store.path().join("history.sqlite3")).unwrap();
    let mut rows = db.prepare("SELECT id FROM owned_runtimes").unwrap();
    rows.query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[async_trait]
impl Provider for Peer {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: self.name.into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                ..Default::default()
            },
        }
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self {
            bound: Some(self.version()),
            ..self.clone()
        })
    }

    fn prepare_version(&self) -> Result<Option<ProviderVersion>, String> {
        Ok(Some(ProviderVersion {
            version: format!("1.0.{}", self.version()),
            compatibility: Default::default(),
        }))
    }

    async fn installation(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn ProviderInstallation>> {
        self.installed.discoveries.fetch_add(1, SeqCst);
        if take_one(&self.installed.held_discoveries) {
            self.installed.discovery_gate.notified().await;
        }
        let resolved = self.installed.resolved.lock().unwrap().clone();
        if let Some(executable) = resolved {
            use bytebite_code_runtime::provider_installation::{Cli, resolve};
            return resolve(Cli::Codex, &executable, registry).await;
        }
        (!self.installed.unowned.load(SeqCst)).then(|| Arc::new(self.clone()) as _)
    }

    async fn executable_version(
        &self,
        executable: PathBuf,
        _: PathBuf,
        _: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        self.installed
            .probed_executables
            .lock()
            .unwrap()
            .push(executable.clone());
        Some(if self.installed.active.lock().unwrap().is_some() {
            script_version(&executable)
        } else {
            format!("1.0.{}", self.version())
        })
    }

    async fn inspect_with_version(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        installed: &mut Option<String>,
    ) -> Result<ProviderAvailability, bytebite_code_provider::InspectionError> {
        if take_one(&self.installed.failing_checks) {
            return Err("The provider version check failed once".into());
        }
        *installed = Some(format!("1.0.{}", self.version()));
        self.inspect(workspace, registry).await.map_err(Into::into)
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        self.installed.inspect_calls.fetch_add(1, SeqCst);
        if self.installed.signed_out.load(SeqCst) {
            return Err("Codex is not signed in.".into());
        }
        if self.installed.catalog_failed.load(SeqCst) {
            return Err("Model listing failed".into());
        }
        if take_one(&self.installed.held_checks) {
            // Only cancellation ends a held check.
            self.installed.check_gate.notified().await;
        }
        let active = self.installed.active.lock().unwrap().clone();
        let version = self
            .installed
            .stuck_inspect_version
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| {
                active
                    .as_deref()
                    .map_or_else(|| format!("1.0.{}", self.version()), script_version)
            });
        let executable = if let Some(path) = &active {
            if self.installed.canonicalize_availability.load(SeqCst) {
                bytebite_code_contracts::path_spelling::canonical(path)
                    .unwrap_or_else(|_| path.clone())
                    .display()
                    .to_string()
            } else {
                path.display().to_string()
            }
        } else if self.installed.moved.load(SeqCst) {
            format!("elsewhere/{}", self.name)
        } else {
            self.name.into()
        };
        let mut models = vec![ModelInfo {
            id: "test-model".into(),
            label: "Test model".into(),
            efforts: vec!["medium".into()],
            default_effort: "medium".into(),
            is_default: true,
            modes: vec![],
            source: None,
        }];
        if self.installed.models_for_version.load(SeqCst) && version == "1.0.2" {
            models.push(ModelInfo {
                id: "new-release-model".into(),
                label: "New Release Model".into(),
                efforts: vec!["medium".into(), "high".into()],
                default_effort: "medium".into(),
                is_default: false,
                modes: vec![],
                source: None,
            });
        }
        Ok(ProviderAvailability {
            executable,
            version,
            compatibility: Default::default(),
            title_unavailable_reason: None,
            models,
        })
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, mut controls, events| async move {
                    self.installed.runs.lock().unwrap().push(self.version());
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "confirmed-conversation".into(),
                        })
                        .unwrap();
                    if request.text == "hold original Turn" {
                        tokio::select! {
                            _ = controls.recv() => return Ok(()),
                            _ = self.installed.release_turn.notified() => {}
                        }
                    }
                    events
                        .send(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        })
                        .unwrap();
                    Ok(())
                },
            ),
        )
    }
}

fn take_one(counter: &AtomicU32) -> bool {
    counter
        .try_update(SeqCst, SeqCst, |left| left.checked_sub(1))
        .is_ok()
}

fn dismiss(engine: &Engine, id: &str, instance: &str) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::DismissProviderUpdate {
        command_id: id.into(),
        provider_instance: instance.into(),
    })
}

fn recheck(engine: &Engine, id: &str, instance: &str) {
    let receipt = engine.dispatch(Command::RecheckProvider {
        command_id: id.into(),
        provider_instance: instance.into(),
    });
    assert!(receipt.accepted, "{:?}", receipt.error);
}

fn check(engine: &Engine, id: &str) -> bytebite_code_contracts::ProviderCheck {
    engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == id)
        .unwrap()
}

fn open_codex(peer: &Peer, store: &tempfile::TempDir, workspace: &tempfile::TempDir) -> Engine {
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        ProviderRegistry::new("codex", Arc::new(peer.clone())).unwrap(),
        store.path().into(),
    );
    engine.start_provider_checks();
    engine
}

fn update(
    engine: &Engine,
    id: &str,
    instance: Option<&str>,
) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::UpdateProviders {
        command_id: id.into(),
        provider_instance: instance.map(str::to_owned),
    })
}

fn refresh_releases(engine: &Engine, id: &str) {
    let receipt = engine.dispatch(Command::RefreshProviderUpdates {
        command_id: id.into(),
    });
    assert!(receipt.accepted, "{:?}", receipt.error);
}

fn entry(engine: &Engine, id: &str) -> Option<ProviderUpdate> {
    engine
        .subscribe()
        .snapshot
        .provider_updates
        .entries
        .into_iter()
        .find(|entry| entry.provider_instance == id)
}

async fn wait<T>(mut read: impl FnMut() -> Option<T>) -> T {
    timeout(Duration::from_secs(5), async {
        loop {
            if let Some(value) = read() {
                return value;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("provider update state reached")
}

async fn state(engine: &Engine, id: &str, desired: ProviderUpdateState) -> ProviderUpdate {
    wait(|| entry(engine, id).filter(|entry| entry.state == desired)).await
}

#[tokio::test]
async fn a_catalog_failure_keeps_release_checks_separate_from_readiness() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let agy = Peer::new("Antigravity", false);
    let opencode = Peer::new("OpenCode", true);
    let codex = Peer::new("Codex", false);
    codex.installed.version.store(2, SeqCst);
    agy.installed.catalog_failed.store(true, SeqCst);
    opencode.installed.catalog_failed.store(true, SeqCst);
    let mut registry = ProviderRegistry::new("codex", Arc::new(codex)).unwrap();
    registry.register("agy", Arc::new(agy.clone())).unwrap();
    registry
        .register("opencode", Arc::new(opencode.clone()))
        .unwrap();
    let engine = Engine::open_with_registry(
        workspace.path().canonicalize().unwrap(),
        registry,
        store.path().into(),
    );
    assert!(
        engine
            .dispatch(Command::SetProviderUpdateChecks {
                command_id: "off".into(),
                enabled: false,
            })
            .accepted
    );
    engine.start_provider_checks();
    wait(|| check(&engine, "codex").availability).await;
    for (id, peer) in [("agy", &agy), ("opencode", &opencode)] {
        wait(|| check(&engine, id).error).await;
        assert_eq!(peer.installed.discoveries.load(SeqCst), 0);
    }
    let settled = || {
        engine
            .subscribe()
            .snapshot
            .provider_updates
            .check_state
            .filter(|status| *status != ProviderUpdateCheckState::Checking)
    };
    refresh_releases(&engine, "include-unready");
    assert_eq!(wait(settled).await, ProviderUpdateCheckState::Current);
    for (id, peer) in [("agy", &agy), ("opencode", &opencode)] {
        assert_eq!(peer.installed.fresh_probes.load(SeqCst), 1, "{id}");
        let offer = entry(&engine, id).unwrap();
        assert_eq!(offer.current_version.as_deref(), Some("1.0.1"));
        assert_eq!(offer.manual_command.is_some(), peer.manual);
        assert_eq!(peer.installed.calls.load(SeqCst), 0);
        assert!(check(&engine, id).availability.is_none());
        assert_eq!(
            check(&engine, id).error.as_deref(),
            Some("Model listing failed")
        );
    }
    // A later failed version probe leaves no verified installation for that row.
    agy.installed.failing_checks.store(1, SeqCst);
    recheck(&engine, "version-gone", "agy");
    wait(|| check(&engine, "agy").error).await;
    refresh_releases(&engine, "partial");
    assert_eq!(wait(settled).await, ProviderUpdateCheckState::Unavailable);
    assert!(entry(&engine, "agy").is_none());
    assert_eq!(agy.installed.fresh_probes.load(SeqCst), 1);
    assert_eq!(opencode.installed.fresh_probes.load(SeqCst), 2);

    // The CLI resolved by the installer changed after the readiness check.
    // A catalog failure gives no path to match to the previous manual offer.
    let replacement = workspace.path().join("opencode");
    std::fs::write(&replacement, "echo 1.0.0").unwrap();
    *opencode.installed.active.lock().unwrap() = Some(replacement.clone());
    recheck(&engine, "different-install", "opencode");
    wait(|| check(&engine, "opencode").error).await;
    assert!(entry(&engine, "opencode").is_none());
    assert!(
        engine
            .dispatch(Command::SetProviderUpdateChecks {
                command_id: "on".into(),
                enabled: true,
            })
            .accepted
    );
    let offer = state(&engine, "opencode", ProviderUpdateState::Available).await;
    assert_eq!(offer.current_version.as_deref(), Some("1.0.0"));
    assert_eq!(
        opencode
            .installed
            .probed_executables
            .lock()
            .unwrap()
            .as_slice(),
        &[replacement]
    );
    assert!(check(&engine, "opencode").availability.is_none());
    engine.shutdown().await;
}

#[tokio::test]
async fn a_replacement_gets_its_own_offer_instead_of_the_previous_installers_retry() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(1, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "first", Some("codex")).accepted);
    state(&engine, "codex", ProviderUpdateState::Failed).await;

    let replacement = workspace.path().join("new-codex");
    std::fs::write(&replacement, "echo 1.0.1").unwrap();
    *codex.installed.active.lock().unwrap() = Some(replacement);
    refresh_releases(&engine, "replacement");
    wait(|| {
        (engine.subscribe().snapshot.provider_updates.check_state
            == Some(ProviderUpdateCheckState::Current))
        .then_some(())
    })
    .await;
    let offer = entry(&engine, "codex").unwrap();
    assert_eq!(offer.state, ProviderUpdateState::Available);
    assert!(offer.output.is_none());
    assert_eq!(codex.installed.calls.load(SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_catalog_failure_hides_the_old_fallback_until_ownership_is_verified() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(1, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "first", Some("codex")).accepted);
    let failed = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert!(failed.fallback_command.is_some());

    codex.installed.catalog_failed.store(true, SeqCst);
    codex.installed.held_discoveries.store(1, SeqCst);
    recheck(&engine, "no-catalog", "codex");
    wait(|| (codex.installed.held_discoveries.load(SeqCst) == 0).then_some(())).await;
    assert!(check(&engine, "codex").error.is_some());
    let pending = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert!(pending.fallback_command.is_none());
    codex.installed.discovery_gate.notify_one();
    wait(|| entry(&engine, "codex").filter(|entry| entry.fallback_command.is_some())).await;
    assert_eq!(codex.installed.calls.load(SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn retry_after_a_signed_out_recheck_requires_the_same_installer() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.signed_out.store(true, SeqCst);
    codex.installed.mode.store(1, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    assert!(
        engine
            .dispatch(Command::SetProviderUpdateChecks {
                command_id: "off".into(),
                enabled: false,
            })
            .accepted
    );
    wait(|| check(&engine, "codex").error).await;
    refresh_releases(&engine, "refresh");
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "first", Some("codex")).accepted);
    state(&engine, "codex", ProviderUpdateState::Failed).await;
    let discoveries = codex.installed.discoveries.load(SeqCst);
    recheck(&engine, "still-signed-out", "codex");
    wait(|| check(&engine, "codex").error).await;
    assert_eq!(codex.installed.discoveries.load(SeqCst), discoveries);

    // Retry must discover the install again, without running a replacement.
    *codex.installed.active.lock().unwrap() = Some(workspace.path().join("another-codex"));
    let retry = update(&engine, "changed", Some("codex"));
    assert!(retry.accepted, "{:?}", retry.error);
    let changed = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert!(changed.output.unwrap().contains("Refresh"));
    assert!(changed.fallback_command.is_none());
    assert_eq!(codex.installed.calls.load(SeqCst), 1);

    *codex.installed.active.lock().unwrap() = None;
    codex.installed.mode.store(0, SeqCst);
    assert!(update(&engine, "retry", Some("codex")).accepted);
    codex.installed.hold.notify_one();
    state(&engine, "codex", ProviderUpdateState::Updated).await;
    assert_eq!(codex.installed.calls.load(SeqCst), 2);
    assert!(!engine.subscribe().snapshot.provider_updates.checks_enabled);
    assert!(check(&engine, "codex").availability.is_none());
    engine.shutdown().await;
}

#[tokio::test]
async fn a_signed_out_cli_can_update_without_becoming_ready_for_work() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.signed_out.store(true, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "upgrade", None).accepted);
    codex.installed.hold.notify_one();
    let result = state(&engine, "codex", ProviderUpdateState::Updated).await;
    assert_eq!(result.current_version.as_deref(), Some("1.0.2"));
    let status = check(&engine, "codex");
    assert!(status.availability.is_none());
    assert_eq!(status.error.as_deref(), Some("Codex is not signed in."));
    assert_eq!(codex.installed.calls.load(SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn running_turn_and_queued_followup_straddle_update_without_reconfiguration() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let claude = Peer::new("Claude", true);
    let mut registry = ProviderRegistry::new("codex", Arc::new(codex.clone())).unwrap();
    registry
        .register("claude", Arc::new(claude.clone()))
        .unwrap();
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        registry,
        store.path().into(),
    );
    engine.start_provider_checks();
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(
        state(&engine, "claude", ProviderUpdateState::Available)
            .await
            .manual_command
            .is_some()
    );
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "hold original Turn".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{:?}", first.error);
    let session = first.session_id.unwrap();
    wait(|| (!codex.installed.runs.lock().unwrap().is_empty()).then_some(())).await;
    let model_selection = ModelSelection {
        provider: "Codex".into(),
        model: "test-model".into(),
        effort: Some("medium".into()),
        modes: vec![],
    };
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "before-update".into(),
        session_id: session.clone(),
        text: "Run once the new version is ready.".into(),
        model_selection: model_selection.clone(),
    });
    assert!(queued.accepted, "{:?}", queued.error);
    assert!(update(&engine, "update", None).accepted);
    wait(|| {
        entry(&engine, "codex").filter(|entry| entry.output.as_deref() == Some("Installer started"))
    })
    .await;
    let blocked = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "while-updating".into(),
        session_id: session.clone(),
        text: "Keep my draft".into(),
        model_selection,
    });
    assert!(
        blocked
            .error
            .as_deref()
            .is_some_and(|error| error.contains("updating"))
    );
    let other = engine.dispatch(Command::RecheckProvider {
        command_id: "other-recheck".into(),
        provider_instance: "claude".into(),
    });
    assert!(other.accepted, "{:?}", other.error);
    assert_eq!(claude.installed.calls.load(SeqCst), 0);

    codex.installed.release_turn.notify_one();
    wait(|| {
        let detail = engine.detail(&session).unwrap().session;
        (detail.turns.len() == 1 && detail.turns[0].status == TurnStatus::Completed).then_some(())
    })
    .await;
    assert_eq!(&*codex.installed.runs.lock().unwrap(), &[1]);

    codex.installed.hold.notify_one();
    let updated = state(&engine, "codex", ProviderUpdateState::Updated).await;
    assert_eq!(updated.current_version.as_deref(), Some("1.0.2"));
    wait(|| {
        let detail = engine.detail(&session).unwrap().session;
        (detail.turns.len() == 2 && detail.turns[1].status == TurnStatus::Completed).then_some(())
    })
    .await;
    assert_eq!(&*codex.installed.runs.lock().unwrap(), &[1, 2]);
    assert!(
        engine
            .detail(&session)
            .unwrap()
            .session
            .queue
            .entries
            .is_empty()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn installer_failures_and_unchanged_versions_remain_retryable_and_quit_waits() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(1, SeqCst);
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        ProviderRegistry::new("codex", Arc::new(codex.clone())).unwrap(),
        store.path().into(),
    );
    engine.start_provider_checks();
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "fail", None).accepted);
    let failed = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert_eq!(
        failed.output.as_deref(),
        Some("Installer could not write the package")
    );
    assert!(failed.manual_command.is_none());
    assert!(failed.fallback_command.is_some());

    let before_recheck = codex.installed.discoveries.load(SeqCst);
    codex.installed.offline.store(1, SeqCst);
    let recheck = engine.dispatch(Command::RecheckProvider {
        command_id: "offline-recheck".into(),
        provider_instance: "codex".into(),
    });
    assert!(recheck.accepted, "{:?}", recheck.error);
    // The explicit check keeps ownership but cannot get a latest version.
    wait(|| (codex.installed.discoveries.load(SeqCst) > before_recheck).then_some(())).await;
    assert!(update(&engine, "retry-offline", Some("codex")).accepted);
    let offline = wait(|| {
        entry(&engine, "codex").filter(|entry| {
            entry.state == ProviderUpdateState::Failed
                && entry
                    .output
                    .as_deref()
                    .is_some_and(|output| output.contains("could not verify the latest version"))
        })
    })
    .await;
    assert_eq!(offline.latest_version, failed.latest_version);
    assert_eq!(codex.installed.calls.load(SeqCst), 1);

    codex.installed.offline.store(0, SeqCst);
    codex.installed.mode.store(2, SeqCst);
    assert!(update(&engine, "unchanged", Some("codex")).accepted);
    let outdated = state(&engine, "codex", ProviderUpdateState::Outdated).await;
    assert_eq!(outdated.current_version.as_deref(), Some("1.0.1"));

    codex.installed.mode.store(0, SeqCst);
    assert!(update(&engine, "retry", Some("codex")).accepted);
    wait(|| (codex.installed.calls.load(SeqCst) == 3).then_some(())).await;
    let mut quit = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    assert!(timeout(Duration::from_millis(80), &mut quit).await.is_err());
    codex.installed.hold.notify_one();
    timeout(Duration::from_secs(5), quit)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(codex.installed.version.load(SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn ownership_checks_share_the_latest_lookup_window_and_short_offline_retry() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        ProviderRegistry::new("codex", Arc::new(codex.clone())).unwrap(),
        store.path().into(),
    );
    engine.start_provider_checks();
    state(&engine, "codex", ProviderUpdateState::Available).await;
    let discoveries = &codex.installed.discoveries;
    assert_eq!(discoveries.load(SeqCst), 1);
    tokio::time::advance(Duration::from_secs(60 * 10)).await;
    // The poller has had time to run without calling the installer again.
    sleep(Duration::from_millis(1)).await;
    assert_eq!(discoveries.load(SeqCst), 1);
    let forced = codex.installed.fresh_probes.load(SeqCst);
    let recheck = engine.dispatch(Command::RecheckProvider {
        command_id: "fresh-check".into(),
        provider_instance: "codex".into(),
    });
    assert!(recheck.accepted, "{:?}", recheck.error);
    codex.installed.offline.store(1, SeqCst);
    wait(|| (discoveries.load(SeqCst) == 2 && entry(&engine, "codex").is_none()).then_some(()))
        .await;
    assert_eq!(codex.installed.fresh_probes.load(SeqCst), forced);
    tokio::time::advance(Duration::from_secs(60 * 2)).await;
    wait(|| (discoveries.load(SeqCst) == 3).then_some(())).await;
    codex.installed.offline.store(0, SeqCst);
    tokio::time::advance(Duration::from_secs(61)).await;
    sleep(Duration::from_millis(1)).await;
    assert_eq!(discoveries.load(SeqCst), 3);
    tokio::time::advance(Duration::from_secs(61)).await;
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert_eq!(discoveries.load(SeqCst), 4);
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn manual_refresh_bypasses_the_release_cache_and_leaves_automatic_checks_disabled() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = open_codex(&codex, &store, &workspace);
    let offer = state(&engine, "codex", ProviderUpdateState::Available).await;
    let updates = || engine.subscribe().snapshot.provider_updates;
    let mut events = engine.subscribe().events;
    assert_eq!(updates().check_state, None);
    assert_eq!(codex.installed.discoveries.load(SeqCst), 1);

    codex.installed.held_latest.store(1, SeqCst);
    refresh_releases(&engine, "refresh");
    wait(|| (codex.installed.held_latest.load(SeqCst) == 0).then_some(())).await;
    assert_eq!(
        updates().check_state,
        Some(ProviderUpdateCheckState::Checking)
    );
    refresh_releases(&engine, "duplicate-refresh");
    let bulk_update = update(&engine, "update-all-during-refresh", None);
    assert!(!bulk_update.accepted);
    assert_eq!(
        bulk_update.error.as_deref(),
        Some("Wait for the provider update check to finish.")
    );
    assert!(
        engine
            .dispatch(Command::SetProviderUpdateChecks {
                command_id: "disable-automatic-release-checks".into(),
                enabled: false,
            })
            .accepted
    );
    assert!(updates().entries.is_empty());
    codex.installed.latest_gate.notify_one();
    wait(|| (updates().check_state == Some(ProviderUpdateCheckState::Current)).then_some(())).await;
    assert_eq!(updates().entries, vec![offer.clone()]);
    assert!(!updates().checks_enabled);
    assert_eq!(codex.installed.fresh_probes.load(SeqCst), 1);
    assert_eq!(codex.installed.discoveries.load(SeqCst), 2);

    codex.installed.offline.store(1, SeqCst);
    refresh_releases(&engine, "refresh-while-automatic-checks-disabled");
    wait(|| (updates().check_state == Some(ProviderUpdateCheckState::Unavailable)).then_some(()))
        .await;
    assert_eq!(updates().entries, vec![offer]);
    assert_eq!(codex.installed.fresh_probes.load(SeqCst), 2);
    tokio::time::advance(Duration::from_secs(60 * 2)).await;
    sleep(Duration::from_millis(1)).await;
    assert_eq!(codex.installed.discoveries.load(SeqCst), 3);
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    assert!(check(&engine, "codex").availability.is_some());

    let check_states: Vec<_> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event.update {
            EngineUpdate::ProviderUpdatesChanged { updates } => updates.check_state,
            _ => None,
        })
        .collect();
    assert_eq!(
        check_states,
        [
            ProviderUpdateCheckState::Checking,
            ProviderUpdateCheckState::Checking,
            ProviderUpdateCheckState::Current,
            ProviderUpdateCheckState::Checking,
            ProviderUpdateCheckState::Unavailable,
        ]
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_manual_offer_stays_with_its_executable_after_turning_off_automatic_checks() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", true);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    refresh_releases(&engine, "check-current-path");
    wait(|| {
        (engine.subscribe().snapshot.provider_updates.check_state
            == Some(ProviderUpdateCheckState::Current))
        .then_some(())
    })
    .await;
    assert!(
        engine
            .dispatch(Command::SetProviderUpdateChecks {
                command_id: "disable-after-refresh".into(),
                enabled: false,
            })
            .accepted
    );
    assert!(entry(&engine, "codex").unwrap().manual_command.is_some());

    codex.installed.moved.store(true, SeqCst);
    recheck(&engine, "verify-replacement", "codex");
    wait(|| {
        check(&engine, "codex")
            .availability
            .filter(|available| available.executable == "elsewhere/Codex")
    })
    .await;
    assert!(entry(&engine, "codex").is_none());
    assert_eq!(codex.installed.discoveries.load(SeqCst), 2);
    engine.shutdown().await;
}

#[tokio::test]
async fn provider_checks_reconcile_manual_offers_with_automatic_release_checks_disabled() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(
        engine
            .dispatch(Command::SetProviderUpdateChecks {
                command_id: "disable-automatic-release-checks".into(),
                enabled: false,
            })
            .accepted
    );
    refresh_releases(&engine, "show-available-release");
    state(&engine, "codex", ProviderUpdateState::Available).await;

    codex.installed.version.store(2, SeqCst);
    recheck(&engine, "verify-external-upgrade", "codex");
    wait(|| {
        check(&engine, "codex")
            .availability
            .filter(|available| available.version == "1.0.2")
    })
    .await;
    assert!(entry(&engine, "codex").is_none());

    codex.installed.version.store(1, SeqCst);
    recheck(&engine, "verify-earlier-version", "codex");
    state(&engine, "codex", ProviderUpdateState::Available).await;
    codex.installed.failing_checks.store(1, SeqCst);
    recheck(&engine, "cannot-verify-installation", "codex");
    wait(|| check(&engine, "codex").error).await;
    assert!(entry(&engine, "codex").is_none());
    refresh_releases(&engine, "refresh-without-known-installation");
    let updates = engine.subscribe().snapshot.provider_updates;
    assert_eq!(
        updates.check_state,
        Some(ProviderUpdateCheckState::Unavailable)
    );
    assert!(updates.entries.is_empty());
    assert_eq!(codex.installed.discoveries.load(SeqCst), 2);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_removed_profile_cannot_publish_its_in_flight_release_refresh() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let default = Peer::new("Codex", false);
    default.installed.version.store(2, SeqCst);
    let named = Peer::new("Codex", false);
    let registry = ProviderRegistry::new("codex", Arc::new(default))
        .unwrap()
        .with_named_provider_factory({
            let named = named.clone();
            move |_| Arc::new(named.clone())
        });
    let engine = Engine::open_with_registry(
        workspace.path().canonicalize().unwrap(),
        registry,
        store.path().into(),
    );
    engine.start_provider_checks();
    wait(|| check(&engine, "codex").availability).await;
    let added = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-profile".into(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Named".into(),
            config_home: home.path().to_string_lossy().into_owned(),
            executable_path: None,
        },
    });
    assert!(added.accepted);
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    state(
        &engine,
        &profile.provider_instance,
        ProviderUpdateState::Available,
    )
    .await;
    named.installed.held_latest.store(1, SeqCst);
    refresh_releases(&engine, "refresh-named-install");
    wait(|| (named.installed.held_latest.load(SeqCst) == 0).then_some(())).await;

    let removed = engine.dispatch(Command::RemoveProviderProfile {
        command_id: "remove-during-refresh".into(),
        profile_id: profile.id,
        expected_revision: profile.revision,
    });
    assert!(removed.accepted);
    named.installed.latest_gate.notify_one();
    let updates = || engine.subscribe().snapshot.provider_updates;
    wait(|| (updates().check_state == Some(ProviderUpdateCheckState::Unavailable)).then_some(()))
        .await;
    assert!(updates().entries.is_empty());
    assert_eq!(named.installed.fresh_probes.load(SeqCst), 0);
    refresh_releases(&engine, "refresh-remaining-install");
    wait(|| (updates().check_state == Some(ProviderUpdateCheckState::Current)).then_some(())).await;
    assert!(updates().entries.is_empty());
    engine.shutdown().await;
}

#[tokio::test]
async fn quit_cancels_a_manual_release_refresh_before_its_probe_starts() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    codex.installed.held_latest.store(1, SeqCst);
    refresh_releases(&engine, "refresh-before-quit");
    wait(|| (codex.installed.held_latest.load(SeqCst) == 0).then_some(())).await;

    timeout(Duration::from_secs(2), engine.shutdown())
        .await
        .expect("Quit cancels a release probe before launch");
    assert_eq!(codex.installed.fresh_probes.load(SeqCst), 0);
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    assert!(owned_runtimes(&store).is_empty());
    let refused = engine.dispatch(Command::RefreshProviderUpdates {
        command_id: "refresh-after-quit".into(),
    });
    assert!(!refused.accepted);
}

#[tokio::test]
async fn a_shared_update_requires_every_profile_to_still_match() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let default = Peer::new("Codex", false);
    let named = Peer::new("Codex", false);
    named.installed.held_checks.store(1, SeqCst);
    let registry = ProviderRegistry::new("codex", Arc::new(default.clone()))
        .unwrap()
        .with_named_provider_factory({
            let named = named.clone();
            move |_| Arc::new(named.clone())
        });
    let engine = Engine::open_with_registry(
        workspace.path().canonicalize().unwrap(),
        registry,
        store.path().into(),
    );
    engine.start_provider_checks();
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(
        engine
            .dispatch(Command::AddProviderProfile {
                command_id: "add".into(),
                config: ProviderProfileConfig {
                    driver: ProviderDriver::Codex,
                    display_name: "Second".into(),
                    config_home: home.path().to_string_lossy().into_owned(),
                    executable_path: None,
                },
            })
            .accepted
    );
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    wait(|| (named.installed.held_checks.load(SeqCst) == 0).then_some(())).await;
    assert!(!update(&engine, "pending", None).accepted);
    named.installed.check_gate.notify_one();
    state(
        &engine,
        &profile.provider_instance,
        ProviderUpdateState::Available,
    )
    .await;
    default.installed.held_latest.store(1, SeqCst);
    assert!(update(&engine, "changed", Some("codex")).accepted);
    wait(|| (default.installed.held_latest.load(SeqCst) == 0).then_some(())).await;
    named.installed.unowned.store(true, SeqCst);
    default.installed.latest_gate.notify_one();
    wait(|| {
        entry(&engine, "codex").filter(|entry| {
            entry.state == ProviderUpdateState::Failed || default.installed.calls.load(SeqCst) != 0
        })
    })
    .await;
    assert_eq!(default.installed.calls.load(SeqCst), 0);
    engine.shutdown().await;
}

#[tokio::test]
async fn an_accepted_update_keeps_its_profile_installation_until_settlement() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let profile_home = tempfile::tempdir().unwrap();
    let original = Peer::new("Codex", false);
    let replacement = Peer::new("Codex", false);
    let old_executable = store
        .path()
        .join("old-codex")
        .to_string_lossy()
        .into_owned();
    let new_executable = store
        .path()
        .join("new-codex")
        .to_string_lossy()
        .into_owned();
    let registry = ProviderRegistry::new("codex", Arc::new(original.clone()))
        .unwrap()
        .with_named_provider_factory({
            let original = original.clone();
            let replacement = replacement.clone();
            let new_executable = new_executable.clone();
            move |profile| {
                if profile.executable_path.as_deref() == Some(new_executable.as_str()) {
                    Arc::new(replacement.clone())
                } else {
                    Arc::new(original.clone())
                }
            }
        });
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        registry,
        store.path().into(),
    );
    engine.start_provider_checks();
    let config = |path: String| ProviderProfileConfig {
        driver: ProviderDriver::Codex,
        display_name: "Named Codex".into(),
        config_home: profile_home.path().to_string_lossy().into_owned(),
        executable_path: Some(path),
    };
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "add".into(),
        config: config(old_executable.clone()),
    });
    assert!(add.accepted, "{:?}", add.error);
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(
        state(
            &engine,
            &profile.provider_instance,
            ProviderUpdateState::Available
        )
        .await
        .manual_command
        .is_none()
    );
    assert!(update(&engine, "update", Some(&profile.provider_instance)).accepted);

    let edit = |command_id: &str| {
        engine.dispatch(Command::EditProviderProfile {
            command_id: command_id.into(),
            profile_id: profile.id.clone(),
            expected_revision: profile.revision.clone(),
            config: config(new_executable.clone()),
        })
    };
    let added = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-during-update".into(),
        config: ProviderProfileConfig {
            display_name: "Another Codex".into(),
            ..config(new_executable.clone())
        },
    });
    assert!(!added.accepted);
    assert!(added.error.unwrap().contains("provider update"));
    let blocked = edit("edit-before-installer-start");
    assert!(!blocked.accepted);
    assert!(blocked.error.unwrap().contains("provider update"));
    let removal = engine.dispatch(Command::RemoveProviderProfile {
        command_id: "remove-during-update".into(),
        profile_id: profile.id.clone(),
        expected_revision: profile.revision.clone(),
    });
    assert!(!removal.accepted);
    let built_in = engine.dispatch(Command::RemoveProvider {
        command_id: "remove-built-in-during-update".into(),
        provider_instance: "codex".into(),
    });
    assert!(built_in.error.unwrap().contains("provider update"));
    let still_saved = engine.subscribe().snapshot.provider_profiles.remove(0);
    assert_eq!(
        still_saved.executable_path.as_deref(),
        Some(old_executable.as_str())
    );

    wait(|| (original.installed.calls.load(SeqCst) == 1).then_some(())).await;
    original.installed.hold.notify_one();
    state(
        &engine,
        &profile.provider_instance,
        ProviderUpdateState::Updated,
    )
    .await;
    assert_eq!(replacement.installed.calls.load(SeqCst), 0);
    let saved = edit("edit-after-update");
    assert!(saved.accepted, "{:?}", saved.error);
    let retargeted = engine.subscribe().snapshot.provider_profiles.remove(0);
    assert_eq!(
        retargeted.executable_path.as_deref(),
        Some(new_executable.as_str())
    );
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_refused_write_starts_no_installation_discovery_after_the_cache_expires() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        ProviderRegistry::new("codex", Arc::new(codex.clone())).unwrap(),
        store.path().into(),
    );
    engine.start_provider_checks();
    state(&engine, "codex", ProviderUpdateState::Available).await;
    let discoveries = &codex.installed.discoveries;
    assert_eq!(discoveries.load(SeqCst), 1);
    let db = rusqlite::Connection::open(store.path().join("history.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_receipt BEFORE INSERT ON receipts
         BEGIN SELECT RAISE(ABORT,'fixture receipt write failure'); END;",
    )
    .unwrap();
    let fault = engine.dispatch(Command::SaveSetting {
        command_id: "fault".into(),
        setting: bytebite_code_contracts::Setting {
            key: "fixture".into(),
            value: serde_json::json!(true),
        },
    });
    assert!(!fault.accepted);
    assert!(engine.subscribe().snapshot.storage.unwrap().error.is_some());

    // Past the found-installation cache lifetime the poller has run several times.
    tokio::time::advance(Duration::from_secs(60 * 61)).await;
    for _ in 0..3 {
        tokio::time::advance(Duration::from_secs(60)).await;
        sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(discoveries.load(SeqCst), 1);
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .expect("owned work still finishes after the write fault");
}

#[tokio::test]
async fn a_later_good_check_clears_an_outdated_result_and_updated_can_be_dismissed() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "update", None).accepted);
    wait(|| (codex.installed.calls.load(SeqCst) == 1).then_some(())).await;
    // The check right after the installer fails once, so the new version is unverified.
    codex.installed.failing_checks.store(1, SeqCst);
    codex.installed.hold.notify_one();
    let outdated = state(&engine, "codex", ProviderUpdateState::Outdated).await;
    assert!(
        serde_json::to_value(&outdated).unwrap()["currentVersion"].is_null(),
        "the wire result cannot report a cached version as the installed version"
    );
    assert!(
        outdated
            .output
            .as_deref()
            .is_some_and(|output| output.contains("could not be verified"))
    );

    // A later check can verify the old release; only the installer's own output remains.
    codex.installed.version.store(1, SeqCst);
    recheck(&engine, "verify-old", "codex");
    wait(|| {
        let notice = entry(&engine, "codex")?;
        (notice.current_version.as_deref() == Some("1.0.1") && notice.output.is_none())
            .then_some(())
    })
    .await;
    codex.installed.version.store(2, SeqCst);
    recheck(&engine, "recheck", "codex");
    wait(|| entry(&engine, "codex").is_none().then_some(())).await;
    let refused = dismiss(&engine, "dismiss-cleared", "codex");
    assert!(!refused.accepted);

    // A real Updated result is dismissible.
    codex.installed.version.store(1, SeqCst);
    recheck(&engine, "back-to-old", "codex");
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "again", Some("codex")).accepted);
    wait(|| (codex.installed.calls.load(SeqCst) == 2).then_some(())).await;
    codex.installed.hold.notify_one();
    state(&engine, "codex", ProviderUpdateState::Updated).await;
    let dismissed = dismiss(&engine, "dismiss-updated", "codex");
    assert!(dismissed.accepted, "{:?}", dismissed.error);
    assert!(entry(&engine, "codex").is_none());
    engine.shutdown().await;
}

#[tokio::test]
async fn manual_recheck_reconciles_an_outdated_result_with_update_checks_disabled() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "update", None).accepted);
    wait(|| (codex.installed.calls.load(SeqCst) == 1).then_some(())).await;
    codex.installed.failing_checks.store(1, SeqCst);
    codex.installed.hold.notify_one();
    let outdated = state(&engine, "codex", ProviderUpdateState::Outdated).await;
    assert!(outdated.current_version.is_none());
    assert!(
        engine
            .dispatch(Command::SetProviderUpdateChecks {
                command_id: "disable-automatic-checks".into(),
                enabled: false,
            })
            .accepted
    );
    let discoveries = codex.installed.discoveries.load(SeqCst);
    let mut events = engine.subscribe().events;

    codex.installed.version.store(1, SeqCst);
    recheck(&engine, "manual-old", "codex");
    wait(|| {
        check(&engine, "codex")
            .availability
            .filter(|check| check.version == "1.0.1")
    })
    .await;
    let outdated = entry(&engine, "codex").unwrap();
    assert_eq!(outdated.state, ProviderUpdateState::Outdated);
    assert_eq!(outdated.current_version.as_deref(), Some("1.0.1"));
    assert!(outdated.output.is_none());

    codex.installed.version.store(2, SeqCst);
    recheck(&engine, "manual-target", "codex");
    wait(|| {
        check(&engine, "codex")
            .availability
            .filter(|check| check.version == "1.0.2")
    })
    .await;
    assert!(entry(&engine, "codex").is_none());
    let published: Vec<_> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event.update {
            EngineUpdate::ProviderUpdatesChanged { updates } => Some(updates.entries),
            _ => None,
        })
        .collect();
    assert_eq!(published, [vec![outdated], vec![]]);
    assert_eq!(codex.installed.discoveries.load(SeqCst), discoveries);
    engine.shutdown().await;
}

#[tokio::test]
async fn manual_recheck_clears_a_failed_result_without_installer_ownership() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(1, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    codex.installed.failing_checks.store(1, SeqCst);
    assert!(update(&engine, "fails", None).accepted);
    let failed = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert!(failed.current_version.is_none());

    codex.installed.unowned.store(true, SeqCst);
    let discoveries = codex.installed.discoveries.load(SeqCst);
    recheck(&engine, "manual-old", "codex");
    wait(|| (codex.installed.discoveries.load(SeqCst) > discoveries).then_some(())).await;
    let still_failed = entry(&engine, "codex").unwrap();
    assert_eq!(still_failed.state, ProviderUpdateState::Failed);
    assert_eq!(still_failed.current_version.as_deref(), Some("1.0.1"));
    assert_eq!(still_failed.output, failed.output);

    codex.installed.version.store(2, SeqCst);
    let discoveries = codex.installed.discoveries.load(SeqCst);
    recheck(&engine, "manual-target", "codex");
    wait(|| (codex.installed.discoveries.load(SeqCst) > discoveries).then_some(())).await;
    assert_eq!(
        check(&engine, "codex").availability.unwrap().version,
        "1.0.2"
    );
    assert!(entry(&engine, "codex").is_none());
    engine.shutdown().await;
}

#[tokio::test]
async fn dismissing_failed_keeps_the_release_retryable() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(1, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "fail", None).accepted);
    state(&engine, "codex", ProviderUpdateState::Failed).await;
    let dismissed = dismiss(&engine, "dismiss", "codex");
    assert!(dismissed.accepted, "{:?}", dismissed.error);
    let available = state(&engine, "codex", ProviderUpdateState::Available).await;
    assert_eq!(available.latest_version, "1.0.2");
    codex.installed.mode.store(2, SeqCst);
    let retry = update(&engine, "retry", Some("codex"));
    assert!(retry.accepted, "{:?}", retry.error);
    engine.shutdown().await;
}

#[tokio::test]
async fn dismissing_outdated_leaves_the_release_available_after_a_failing_check() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    // The installer succeeds without changing the version: Outdated.
    codex.installed.mode.store(2, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "unchanged", None).accepted);
    state(&engine, "codex", ProviderUpdateState::Outdated).await;
    assert!(dismiss(&engine, "dismiss", "codex").accepted);
    // The installation is still below the latest release.
    state(&engine, "codex", ProviderUpdateState::Available).await;

    codex.installed.failing_checks.store(1, SeqCst);
    recheck(&engine, "fails", "codex");
    wait(|| check(&engine, "codex").error.is_some().then_some(())).await;
    recheck(&engine, "recovers", "codex");
    // The dismissed result stays dismissed; the release is offered again.
    let available = state(&engine, "codex", ProviderUpdateState::Available).await;
    assert_eq!(available.latest_version, "1.0.2");
    let retry = update(&engine, "update-again", Some("codex"));
    assert!(retry.accepted, "{:?}", retry.error);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_second_request_during_an_update_is_covered_by_it() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let profile_home = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let registry = ProviderRegistry::new("codex", Arc::new(codex.clone()))
        .unwrap()
        .with_named_provider_factory({
            let codex = codex.clone();
            move |_| Arc::new(codex.clone())
        });
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        registry,
        store.path().into(),
    );
    engine.start_provider_checks();
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "add".into(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Second Codex".into(),
            config_home: profile_home.path().to_string_lossy().into_owned(),
            executable_path: None,
        },
    });
    assert!(add.accepted, "{:?}", add.error);
    let second = engine
        .subscribe()
        .snapshot
        .provider_profiles
        .remove(0)
        .provider_instance;
    state(&engine, "codex", ProviderUpdateState::Available).await;
    state(&engine, &second, ProviderUpdateState::Available).await;

    assert!(update(&engine, "first", Some("codex")).accepted);
    state(&engine, &second, ProviderUpdateState::Updating).await;
    for (id, instance) in [
        ("other-instance", Some(second.as_str())),
        ("repeated-click", Some("codex")),
        ("update-all", None),
    ] {
        let receipt = update(&engine, id, instance);
        assert!(receipt.accepted, "{id}: {:?}", receipt.error);
    }
    wait(|| (codex.installed.calls.load(SeqCst) == 1).then_some(())).await;
    codex.installed.hold.notify_one();
    state(&engine, "codex", ProviderUpdateState::Updated).await;
    state(&engine, &second, ProviderUpdateState::Updated).await;
    assert_eq!(codex.installed.calls.load(SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn starting_an_update_clears_the_check_it_cancels() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    codex.installed.held_checks.store(1, SeqCst);
    recheck(&engine, "held", "codex");
    // The check is running inside the provider.
    wait(|| (codex.installed.held_checks.load(SeqCst) == 0).then_some(())).await;
    assert!(check(&engine, "codex").checking);
    assert!(update(&engine, "update", None).accepted);
    let cancelled = check(&engine, "codex");
    assert!(!cancelled.checking);
    assert_eq!(cancelled.availability, None);

    wait(|| (codex.installed.calls.load(SeqCst) == 1).then_some(())).await;
    codex.installed.hold.notify_one();
    let updated = state(&engine, "codex", ProviderUpdateState::Updated).await;
    assert_eq!(updated.current_version.as_deref(), Some("1.0.2"));
    let verified = check(&engine, "codex");
    assert!(!verified.checking);
    assert_eq!(verified.availability.unwrap().version, "1.0.2");
    engine.shutdown().await;
}

const CLOSING: &str = "The app is closing, so the update did not start.";

#[tokio::test]
async fn quit_does_not_wait_for_the_cancelled_post_install_check() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "upgrade", None).accepted);
    wait(|| (codex.installed.calls.load(SeqCst) == 1).then_some(())).await;
    codex.installed.held_checks.store(1, SeqCst);
    codex.installed.hold.notify_one();
    wait(|| (codex.installed.held_checks.load(SeqCst) == 0).then_some(())).await;
    assert!(check(&engine, "codex").checking);
    timeout(Duration::from_secs(2), engine.shutdown())
        .await
        .expect("Quit cancels verification after installer exit");
    assert!(!engine.installer_running());
}

#[tokio::test]
async fn quit_after_acceptance_starts_no_installer_that_has_not_started() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(2, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    // Hold the accepted update in its revalidation, before the installer.
    codex.installed.held_latest.store(1, SeqCst);
    assert!(update(&engine, "update", Some("codex")).accepted);
    wait(|| (codex.installed.held_latest.load(SeqCst) == 0).then_some(())).await;
    let mut quit = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    assert!(timeout(Duration::from_millis(80), &mut quit).await.is_err());
    codex.installed.latest_gate.notify_one();
    timeout(Duration::from_secs(5), quit)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    let failed = entry(&engine, "codex").unwrap();
    assert_eq!(failed.state, ProviderUpdateState::Failed);
    assert_eq!(failed.output.as_deref(), Some(CLOSING));
}

#[tokio::test]
async fn quit_just_before_the_installer_records_its_runtime_starts_nothing() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(2, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    // Hold the installer after the engine's last Quit check, before its record.
    codex.installed.held_spawns.store(1, SeqCst);
    assert!(update(&engine, "update", Some("codex")).accepted);
    wait(|| (codex.installed.held_spawns.load(SeqCst) == 0).then_some(())).await;
    let mut quit = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    assert!(timeout(Duration::from_millis(80), &mut quit).await.is_err());
    codex.installed.spawn_gate.notify_one();
    timeout(Duration::from_secs(5), quit)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    assert!(owned_runtimes(&store).is_empty());
    let failed = entry(&engine, "codex").unwrap();
    assert_eq!(failed.state, ProviderUpdateState::Failed);
    assert_eq!(failed.output.as_deref(), Some(CLOSING));
}

#[tokio::test]
async fn a_refused_write_during_an_accepted_update_starts_no_installer() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(2, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    // Hold the accepted update in its revalidation, then refuse a write.
    codex.installed.held_latest.store(1, SeqCst);
    assert!(update(&engine, "update", Some("codex")).accepted);
    wait(|| (codex.installed.held_latest.load(SeqCst) == 0).then_some(())).await;
    let db = rusqlite::Connection::open(store.path().join("history.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_receipt BEFORE INSERT ON receipts
         BEGIN SELECT RAISE(ABORT,'fixture receipt write failure'); END;",
    )
    .unwrap();
    let fault = engine.dispatch(Command::SaveSetting {
        command_id: "fault".into(),
        setting: bytebite_code_contracts::Setting {
            key: "fixture".into(),
            value: serde_json::json!(true),
        },
    });
    assert!(!fault.accepted);
    codex.installed.latest_gate.notify_one();
    let failed = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert_eq!(
        failed.output.as_deref(),
        Some("Saving stopped, so the update did not start.")
    );
    assert_eq!(codex.installed.fresh_probes.load(SeqCst), 0);
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    assert!(owned_runtimes(&store).is_empty());
    timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .expect("owned work still finishes after the write fault");
}

#[tokio::test]
async fn quit_after_the_installer_records_its_identity_refuses_authorization() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(2, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;

    codex.installed.held_authorizations.store(1, SeqCst);
    assert!(update(&engine, "update", Some("codex")).accepted);
    wait(|| (codex.installed.held_authorizations.load(SeqCst) == 0).then_some(())).await;
    assert_eq!(owned_runtimes(&store), [INSTALLER_JOB]);
    assert_eq!(codex.installed.calls.load(SeqCst), 0);

    // The host has accepted Quit, but its asynchronous cleanup has not been polled.
    let quit = engine.shutdown_within(Duration::from_secs(5));
    codex.installed.authorization_gate.notify_one();
    wait(|| {
        let denied = entry(&engine, "codex")?.state == ProviderUpdateState::Failed;
        (denied || codex.installed.calls.load(SeqCst) > 0).then_some(())
    })
    .await;
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    assert!(quit.await);
    assert!(owned_runtimes(&store).is_empty());
    let failed = entry(&engine, "codex").unwrap();
    assert_eq!(failed.state, ProviderUpdateState::Failed);
    assert_eq!(failed.output.as_deref(), Some(CLOSING));
}

#[tokio::test]
async fn quit_while_an_update_waits_for_another_installer_starts_only_the_running_one() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    let claude = Peer::new("Claude", false);
    let mut registry = ProviderRegistry::new("codex", Arc::new(codex.clone())).unwrap();
    registry
        .register("claude", Arc::new(claude.clone()))
        .unwrap();
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        registry,
        store.path().into(),
    );
    engine.start_provider_checks();
    state(&engine, "codex", ProviderUpdateState::Available).await;
    state(&engine, "claude", ProviderUpdateState::Available).await;
    assert!(update(&engine, "update-all", None).accepted);
    let calls = || codex.installed.calls.load(SeqCst) + claude.installed.calls.load(SeqCst);
    wait(|| (calls() == 1).then_some(())).await;
    // One installer runs at a time; the other update waits before its Quit check.
    sleep(Duration::from_millis(100)).await;
    assert_eq!(calls(), 1);
    let mut quit = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    assert!(timeout(Duration::from_millis(80), &mut quit).await.is_err());
    codex.installed.hold.notify_one();
    claude.installed.hold.notify_one();
    timeout(Duration::from_secs(5), quit)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(calls(), 1);
    let waiting = if codex.installed.calls.load(SeqCst) == 0 {
        "codex"
    } else {
        "claude"
    };
    let failed = entry(&engine, waiting).unwrap();
    assert_eq!(failed.state, ProviderUpdateState::Failed);
    assert_eq!(failed.output.as_deref(), Some(CLOSING));
}

#[tokio::test]
async fn a_panicking_update_does_not_leave_the_provider_updating() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(3, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "panic", Some("codex")).accepted);
    let failed = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert_eq!(
        failed.output.as_deref(),
        Some("The update stopped unexpectedly. Check again and retry.")
    );
    assert!(failed.fallback_command.is_some());
    // Recovery starts the provider's check again in the same step that shows
    // Failed, so the draft is checking at that moment; wait for that check.
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .filter(|draft| !draft.checking)
    })
    .await;
    // The provider accepts work again and the update can be retried.
    let started = engine.dispatch(Command::StartSession {
        command_id: "after-panic".into(),
        text: "Runs after the failed update".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{:?}", started.error);
    codex.installed.mode.store(2, SeqCst);
    assert!(update(&engine, "retry", Some("codex")).accepted);
    wait(|| (codex.installed.calls.load(SeqCst) == 2).then_some(())).await;
    engine.shutdown().await;
}

/// A Git project whose checkout waits until the test releases it, so a new
/// worktree's Turn stays parked while `git worktree add` runs (GEN-74).
struct HeldCheckout {
    _root: tempfile::TempDir,
    repo: PathBuf,
    entered: PathBuf,
    release: PathBuf,
}

impl HeldCheckout {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = bytebite_code_contracts::path_spelling::canonical(root.path()).unwrap();
        let repo = base.join("project");
        let entered = base.join("checkout-entered");
        let release = base.join("checkout-release");
        std::fs::create_dir(&repo).unwrap();
        let git = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .current_dir(&repo)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "git {args:?}: {output:?}");
        };
        git(&["init", "--quiet", "--initial-branch=main"]);
        std::fs::write(repo.join(".gitattributes"), "*.held filter=held\n").unwrap();
        std::fs::write(repo.join("file.held"), "held\n").unwrap();
        // The wait also ends once the test's folder is gone, so a failed test
        // leaves no filter running.
        let smudge = format!(
            "touch '{}'; while [ -d '{}' ] && [ ! -e '{}' ]; do sleep 0.02; done; cat",
            entered.display(),
            base.display(),
            release.display()
        );
        git(&["config", "filter.held.smudge", &smudge]);
        git(&["config", "filter.held.clean", "cat"]);
        git(&["add", "-A"]);
        git(&["commit", "--quiet", "-m", "base"]);
        Self {
            _root: root,
            repo,
            entered,
            release,
        }
    }

    /// Starts a first message in a new worktree of the project on the draft's
    /// provider and returns its Session once Git is inside the checkout.
    async fn start(&self, engine: &Engine, provider_instance: &str, text: &str) -> String {
        let project = engine.dispatch(Command::AddProject {
            command_id: "add project".into(),
            folder: self.repo.to_string_lossy().into(),
        });
        assert!(project.accepted, "{project:?}");
        let configured = engine.dispatch(Command::Configure {
            command_id: "configure".into(),
            workspace: String::new(),
            project_id: project.project_id,
            model: None,
            effort: None,
            modes: vec![],
            provider_instance: None,
        });
        assert!(configured.accepted, "{configured:?}");
        let selected = engine.dispatch(Command::SelectProvider {
            command_id: "select".into(),
            provider_instance: provider_instance.into(),
        });
        assert!(selected.accepted, "{selected:?}");
        let draft = || engine.subscribe().snapshot.draft.unwrap();
        wait(|| {
            let draft = draft();
            (draft.provider_instance == provider_instance
                && draft.selection.is_some()
                && !draft.checking)
                .then_some(())
        })
        .await;
        let chosen = engine.dispatch(Command::ChooseDraftWorkspace {
            command_id: "choose".into(),
            choice: bytebite_code_contracts::WorkspaceChoice::NewWorktree {
                base: "main".into(),
            },
            expected_draft_revision: draft().work_mode_revision,
        });
        assert!(chosen.accepted, "{chosen:?}");
        let started = engine.dispatch(Command::StartSession {
            command_id: "start".into(),
            text: text.into(),
            expected_draft_revision: Some(draft().work_mode_revision),
        });
        assert!(started.accepted, "{started:?}");
        wait(|| self.entered.exists().then_some(())).await;
        started.session_id.unwrap()
    }

    fn release(&self) {
        std::fs::write(&self.release, "").unwrap();
    }
}

impl Drop for HeldCheckout {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.release, "");
    }
}

fn worktree_state(engine: &Engine, session: &str) -> bytebite_code_contracts::SessionWorktreeState {
    engine
        .read_session_control(session)
        .unwrap()
        .summary
        .worktree
        .unwrap()
        .state
}

#[tokio::test]
async fn an_update_waits_for_a_turn_parked_for_its_new_worktree() {
    let store = tempfile::tempdir().unwrap();
    let project = HeldCheckout::new();
    let codex = Peer::new("Codex", false);
    let engine = Engine::open_with_managed_workspaces(
        PathBuf::new(),
        ProviderRegistry::new("codex", Arc::new(codex.clone())).unwrap(),
        store.path().into(),
    );
    engine.start_provider_checks();
    state(&engine, "codex", ProviderUpdateState::Available).await;
    let session = project.start(&engine, "codex", "parked Turn").await;
    assert_eq!(
        worktree_state(&engine, &session),
        bytebite_code_contracts::SessionWorktreeState::Provisioning
    );

    assert!(update(&engine, "update", None).accepted);
    // The installer waits for the parked Turn, as for any Turn not yet started.
    sleep(Duration::from_millis(400)).await;
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    assert!(codex.installed.runs.lock().unwrap().is_empty());

    project.release();
    wait(|| (codex.installed.calls.load(SeqCst) == 1).then_some(())).await;
    // The Turn started on the version it was checked with, before the installer.
    assert_eq!(&*codex.installed.runs.lock().unwrap(), &[1]);
    codex.installed.hold.notify_one();
    state(&engine, "codex", ProviderUpdateState::Updated).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn a_profile_change_fails_a_turn_parked_for_its_new_worktree() {
    let store = tempfile::tempdir().unwrap();
    let profile_home = tempfile::tempdir().unwrap();
    let project = HeldCheckout::new();
    let original = Peer::new("Codex", false);
    let replacement = Peer::new("Codex", false);
    let new_executable = store
        .path()
        .join("new-codex")
        .to_string_lossy()
        .into_owned();
    let registry = ProviderRegistry::new("codex", Arc::new(original.clone()))
        .unwrap()
        .with_named_provider_factory({
            let original = original.clone();
            let replacement = replacement.clone();
            let new_executable = new_executable.clone();
            move |profile| {
                if profile.executable_path.as_deref() == Some(new_executable.as_str()) {
                    Arc::new(replacement.clone())
                } else {
                    Arc::new(original.clone())
                }
            }
        });
    let engine =
        Engine::open_with_managed_workspaces(PathBuf::new(), registry, store.path().into());
    engine.start_provider_checks();
    let config = |path: String| ProviderProfileConfig {
        driver: ProviderDriver::Codex,
        display_name: "Named Codex".into(),
        config_home: profile_home.path().to_string_lossy().into_owned(),
        executable_path: Some(path),
    };
    let old_executable = store
        .path()
        .join("old-codex")
        .to_string_lossy()
        .into_owned();
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "add".into(),
        config: config(old_executable),
    });
    assert!(add.accepted, "{:?}", add.error);
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    let session = project
        .start(&engine, &profile.provider_instance, "parked Turn")
        .await;

    let edit = engine.dispatch(Command::EditProviderProfile {
        command_id: "edit".into(),
        profile_id: profile.id.clone(),
        expected_revision: profile.revision.clone(),
        config: config(new_executable),
    });
    assert!(edit.accepted, "{:?}", edit.error);
    project.release();
    let turn = wait(|| {
        let turn = engine.detail(&session).unwrap().session.turns.pop()?;
        (!turn.status.is_active()).then_some(turn)
    })
    .await;
    // As for a Turn waiting for its runtime: it fails, and nothing starts.
    assert_eq!(turn.status, TurnStatus::Failed);
    assert_eq!(
        turn.error.as_deref(),
        Some(
            "The session's provider profile changed while this turn was waiting. Send the message again."
        )
    );
    assert_eq!(
        worktree_state(&engine, &session),
        bytebite_code_contracts::SessionWorktreeState::Ready
    );
    assert!(original.installed.runs.lock().unwrap().is_empty());
    assert!(replacement.installed.runs.lock().unwrap().is_empty());
    engine.shutdown().await;
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn scheduled_scans_notice_a_cli_replaced_at_the_same_path() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().canonicalize().unwrap().join("codex");
    script(&path, "echo 1.0.2");
    let codex = Peer::new("Codex", false);
    *codex.installed.active.lock().unwrap() = Some(path.clone());
    let engine = open_codex(&codex, &store, &workspace);
    wait(|| check(&engine, "codex").availability).await;
    refresh_releases(&engine, "current");
    wait(|| {
        (engine.subscribe().snapshot.provider_updates.check_state
            == Some(ProviderUpdateCheckState::Current))
        .then_some(())
    })
    .await;
    assert!(entry(&engine, "codex").is_none());

    script(&path, "echo 1.0.1");
    tokio::time::advance(Duration::from_secs(61 * 60)).await;
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_updates
            .check_state
            .is_none()
            .then_some(())
    })
    .await;
    let offer = entry(&engine, "codex").expect("the replacement is behind");
    assert_eq!(offer.current_version.as_deref(), Some("1.0.1"));

    script(&path, "echo 1.0.2");
    tokio::time::advance(Duration::from_secs(61 * 60)).await;
    wait(|| entry(&engine, "codex").is_none().then_some(())).await;
    assert_eq!(codex.installed.calls.load(SeqCst), 0);
    engine.shutdown().await;
}

/// The active CLI can change after the last readiness check while the old
/// binary stays executable on disk. Refresh pairs the release of the CLI it
/// resolves with that CLI's own version, not the version last checked, and a
/// later passive check keeps it.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn refresh_reads_the_version_of_the_cli_it_resolves() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let old = bin.path().canonicalize().unwrap().join("old/codex");
    let new = bin.path().canonicalize().unwrap().join("new/codex");
    script(&old, "echo 1.0.0");
    script(&new, "echo 1.0.1");
    let codex = Peer::new("Codex", false);
    *codex.installed.active.lock().unwrap() = Some(old.clone());
    codex.installed.mode.store(1, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    let offer = state(&engine, "codex", ProviderUpdateState::Available).await;
    assert_eq!(offer.current_version.as_deref(), Some("1.0.0"));
    assert!(update(&engine, "fail", None).accepted);
    let failed = state(&engine, "codex", ProviderUpdateState::Failed).await;
    assert_eq!(failed.current_version.as_deref(), Some("1.0.0"));
    wait(|| (!check(&engine, "codex").checking).then_some(())).await;

    // Another Codex comes first; the old one is still there and still runs.
    *codex.installed.active.lock().unwrap() = Some(new.clone());
    refresh_releases(&engine, "refresh");
    wait(|| {
        (engine.subscribe().snapshot.provider_updates.check_state
            == Some(ProviderUpdateCheckState::Current))
        .then_some(())
    })
    .await;
    let offer = entry(&engine, "codex").unwrap();
    assert_eq!(
        offer.state,
        ProviderUpdateState::Available,
        "the old installer's failure cannot follow a different executable"
    );
    assert!(offer.output.is_none());
    assert_eq!(
        offer.current_version.as_deref(),
        Some("1.0.1"),
        "the result follows the version of the CLI Refresh resolved"
    );
    assert_eq!(
        codex.installed.probed_executables.lock().unwrap().last(),
        Some(&new)
    );
    // Discovering a different active CLI refreshes readiness and models automatically
    // without disturbing the completed Refresh state.
    let updated_availability = wait(|| {
        let availability = check(&engine, "codex").availability?;
        (availability.executable == new.display().to_string()).then_some(availability)
    })
    .await;
    assert_eq!(updated_availability.version, "1.0.1");
    assert_eq!(
        engine.subscribe().snapshot.provider_updates.check_state,
        Some(ProviderUpdateCheckState::Current)
    );

    // A passive check once the Refresh's lookup expires keeps the version read.
    // Its recorded result clears the Refresh's check state.
    let discoveries = codex.installed.discoveries.load(SeqCst);
    tokio::time::advance(Duration::from_secs(16 * 60)).await;
    wait(|| {
        (codex.installed.discoveries.load(SeqCst) > discoveries
            && engine
                .subscribe()
                .snapshot
                .provider_updates
                .check_state
                .is_none())
        .then_some(())
    })
    .await;
    let offer = state(&engine, "codex", ProviderUpdateState::Available).await;
    assert_eq!(offer.current_version.as_deref(), Some("1.0.1"));
    engine.shutdown().await;
}

/// Profiles sharing one CLI share one release lookup per Refresh, through the
/// real installation cache: a scripted npm answers a newer release each time it
/// is asked, so a repeated lookup would show the profiles different releases.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn one_refresh_asks_for_a_shared_cli_release_once() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let prefix = directory.path().canonicalize().unwrap();
    let modules = prefix.join("lib/node_modules");
    let executable = modules.join("@openai/codex/bin/codex");
    script(&executable, "echo 1.0.1");
    let lookups = prefix.join("lookups");
    script(
        &prefix.join("bin/npm"),
        &format!(
            "case \"$1\" in\n  --version) echo 11.16.0 ;;\n  root) printf '%s\\n' '{modules}' ;;\n  view) echo lookup >> '{lookups}'; printf '\"1.0.%s\"\\n' $((10 + $(wc -l < '{lookups}'))) ;;\n  *) exit 2 ;;\nesac",
            modules = modules.display(),
            lookups = lookups.display(),
        ),
    );
    let count = || {
        std::fs::read_to_string(&lookups)
            .map(|text| text.lines().count())
            .unwrap_or(0)
    };
    let default = Peer::new("Codex", false);
    let work = Peer::new("Codex", false);
    for peer in [&default, &work] {
        *peer.installed.resolved.lock().unwrap() = Some(executable.clone());
    }
    let mut registry = ProviderRegistry::new("codex", Arc::new(default.clone())).unwrap();
    registry
        .register("codex-work", Arc::new(work.clone()))
        .unwrap();
    let engine = Engine::open_with_registry(
        workspace.path().canonicalize().unwrap(),
        registry,
        store.path().into(),
    );
    engine.start_provider_checks();
    let latest = |instance: &str| entry(&engine, instance).map(|entry| entry.latest_version);
    let both = |release: &'static str| {
        let latest = &latest;
        wait(move || {
            (latest("codex").as_deref() == Some(release)
                && latest("codex-work").as_deref() == Some(release))
            .then_some(())
        })
    };
    // Automatic checks share the cached lookup.
    both("1.0.11").await;
    assert_eq!(count(), 1);

    for (scan, release) in [("refresh", "1.0.12"), ("refresh-again", "1.0.13")] {
        let before = count();
        refresh_releases(&engine, scan);
        wait(|| {
            (engine.subscribe().snapshot.provider_updates.check_state
                == Some(ProviderUpdateCheckState::Current))
            .then_some(())
        })
        .await;
        assert_eq!(count(), before + 1, "{scan} asked npm once");
        assert_eq!(latest("codex").as_deref(), Some(release));
        assert_eq!(latest("codex-work").as_deref(), Some(release));
    }
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn in_app_update_lists_new_models_and_skips_redundant_post_update_probe() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.models_for_version.store(true, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    let before_models: Vec<_> = check(&engine, "codex")
        .availability
        .unwrap()
        .models
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(before_models, ["test-model"]);

    assert!(update(&engine, "update", Some("codex")).accepted);
    wait(|| (codex.installed.calls.load(SeqCst) == 1).then_some(())).await;
    codex.installed.hold.notify_one();
    state(&engine, "codex", ProviderUpdateState::Updated).await;
    let after = check(&engine, "codex").availability.unwrap();
    assert_eq!(after.version, "1.0.2");
    let after_models: Vec<_> = after.models.into_iter().map(|m| m.id).collect();
    assert_eq!(after_models, ["test-model", "new-release-model"]);

    // The verified post-update executable is already stamped fresh; subsequent
    // poller ticks and focus checks do not re-probe or re-inspect it.
    let discoveries = codex.installed.discoveries.load(SeqCst);
    let inspects = codex.installed.inspect_calls.load(SeqCst);
    tokio::time::advance(Duration::from_secs(2 * 60 + 5)).await;
    engine.check_provider_updates_on_focus().await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(codex.installed.discoveries.load(SeqCst), discoveries);
    assert_eq!(codex.installed.inspect_calls.load(SeqCst), inspects);
    engine.shutdown().await;
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn external_symlink_and_in_place_upgrades_refresh_models_on_focus_without_reprobing_when_unchanged()
 {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let root = bin.path().canonicalize().unwrap();
    let v1 = root.join("v1/codex");
    let v2 = root.join("v2/codex");
    script(&v1, "echo 1.0.1");
    script(&v2, "echo 1.0.2");
    let launcher = root.join("bin/codex");
    std::fs::create_dir_all(launcher.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&v1, &launcher).unwrap();

    // Part A: moving launcher symlink when availability.executable is canonicalized.
    let codex = Peer::new("Codex", false);
    codex.installed.models_for_version.store(true, SeqCst);
    codex
        .installed
        .canonicalize_availability
        .store(true, SeqCst);
    *codex.installed.active.lock().unwrap() = Some(launcher.clone());
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    let initial = check(&engine, "codex").availability.unwrap();
    assert_eq!(initial.executable, v1.display().to_string());
    assert_eq!(initial.models.len(), 1);

    // Focus while unchanged triggers neither installation discovery nor readiness inspection.
    let discoveries = codex.installed.discoveries.load(SeqCst);
    let inspects = codex.installed.inspect_calls.load(SeqCst);
    engine.check_provider_updates_on_focus().await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(codex.installed.discoveries.load(SeqCst), discoveries);
    assert_eq!(codex.installed.inspect_calls.load(SeqCst), inspects);

    // Upgrade externally by repointing the launcher symlink (leaving v1 on disk).
    std::fs::remove_file(&launcher).unwrap();
    std::os::unix::fs::symlink(&v2, &launcher).unwrap();
    tokio::time::advance(Duration::from_secs(11)).await;
    engine.check_provider_updates_on_focus().await;
    let upgraded = wait(|| {
        let availability = check(&engine, "codex").availability?;
        (availability.version == "1.0.2").then_some(availability)
    })
    .await;
    assert_eq!(upgraded.executable, v2.display().to_string());
    assert!(
        upgraded
            .models
            .iter()
            .any(|model| model.id == "new-release-model")
    );
    wait(|| entry(&engine, "codex").is_none().then_some(())).await;

    // Repeated focus checks while unchanged stay idle.
    let settled_discoveries = codex.installed.discoveries.load(SeqCst);
    let settled_inspects = codex.installed.inspect_calls.load(SeqCst);
    tokio::time::advance(Duration::from_secs(15)).await;
    engine.check_provider_updates_on_focus().await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(
        codex.installed.discoveries.load(SeqCst),
        settled_discoveries
    );
    assert_eq!(codex.installed.inspect_calls.load(SeqCst), settled_inspects);
    engine.shutdown().await;

    // Part B: in-place binary replacement detected on the next 60s poll tick.
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let plain = root.join("plain/codex");
    script(&plain, "echo 1.0.1");
    let codex = Peer::new("Codex", false);
    codex.installed.models_for_version.store(true, SeqCst);
    *codex.installed.active.lock().unwrap() = Some(plain.clone());
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;

    // Replace the file in place (changing size/content) and advance one poll tick (not 15 min).
    script(&plain, "# upgraded in place\necho 1.0.2");
    tokio::time::advance(Duration::from_secs(65)).await;
    let refreshed = wait(|| {
        let availability = check(&engine, "codex").availability?;
        (availability.version == "1.0.2").then_some(availability)
    })
    .await;
    assert!(
        refreshed
            .models
            .iter()
            .any(|model| model.id == "new-release-model")
    );
    wait(|| entry(&engine, "codex").is_none().then_some(())).await;
    engine.shutdown().await;
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn focus_detects_external_replacement_with_automatic_checks_disabled_without_release_lookups()
{
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let plain = bin.path().canonicalize().unwrap().join("codex");
    script(&plain, "echo 1.0.1");
    let codex = Peer::new("Codex", false);
    codex.installed.models_for_version.store(true, SeqCst);
    *codex.installed.active.lock().unwrap() = Some(plain.clone());
    let engine = Engine::open_with_registry(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        ProviderRegistry::new("codex", Arc::new(codex.clone())).unwrap(),
        store.path().into(),
    );
    let disabled = engine.dispatch(Command::SetProviderUpdateChecks {
        command_id: "disable-checks".into(),
        enabled: false,
    });
    assert!(disabled.accepted, "{:?}", disabled.error);
    engine.start_provider_checks();
    let initial = wait(|| check(&engine, "codex").availability).await;
    assert_eq!(initial.version, "1.0.1");
    assert_eq!(initial.models.len(), 1);
    // Let the off-lock baseline watch task record the initial file stamp.
    sleep(Duration::from_millis(50)).await;
    assert_eq!(codex.installed.discoveries.load(SeqCst), 0);
    assert_eq!(codex.installed.fresh_probes.load(SeqCst), 0);

    // Replace in place and focus: refreshes readiness & models with zero release lookups.
    script(&plain, "# externally upgraded\necho 1.0.2");
    engine.check_provider_updates_on_focus().await;
    let upgraded = wait(|| {
        let availability = check(&engine, "codex").availability?;
        (availability.version == "1.0.2").then_some(availability)
    })
    .await;
    assert!(
        upgraded
            .models
            .iter()
            .any(|model| model.id == "new-release-model")
    );
    assert_eq!(codex.installed.discoveries.load(SeqCst), 0);
    assert_eq!(codex.installed.fresh_probes.load(SeqCst), 0);

    // Later polls and focus events do not loop re-checking the settled executable.
    sleep(Duration::from_millis(50)).await;
    let inspects = codex.installed.inspect_calls.load(SeqCst);
    tokio::time::advance(Duration::from_secs(2 * 60 + 5)).await;
    engine.check_provider_updates_on_focus().await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(codex.installed.inspect_calls.load(SeqCst), inspects);
    assert_eq!(codex.installed.discoveries.load(SeqCst), 0);
    engine.shutdown().await;
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn manual_refresh_skips_readiness_recheck_when_unchanged_and_guards_mismatch_loops() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let plain = bin.path().canonicalize().unwrap().join("codex");
    script(&plain, "echo 1.0.1");
    let codex = Peer::new("Codex", false);
    *codex.installed.active.lock().unwrap() = Some(plain.clone());
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    let inspects_before = codex.installed.inspect_calls.load(SeqCst);

    // Unchanged CLI: manual Refresh does not re-run readiness inspection.
    refresh_releases(&engine, "refresh-unchanged");
    wait(|| {
        (engine.subscribe().snapshot.provider_updates.check_state
            == Some(ProviderUpdateCheckState::Current))
        .then_some(())
    })
    .await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(codex.installed.inspect_calls.load(SeqCst), inspects_before);

    // Mismatch guard: if inspect stays stuck reporting 1.0.1 while the binary
    // reports 1.0.2, maintenance attempts only one readiness recheck instead of looping.
    *codex.installed.stuck_inspect_version.lock().unwrap() = Some("1.0.1".into());
    script(&plain, "# mismatch binary\necho 1.0.2");
    refresh_releases(&engine, "refresh-mismatch-1");
    wait(|| (codex.installed.inspect_calls.load(SeqCst) == inspects_before + 1).then_some(()))
        .await;
    wait(|| {
        (!check(&engine, "codex").checking
            && engine.subscribe().snapshot.provider_updates.check_state
                == Some(ProviderUpdateCheckState::Current))
        .then_some(())
    })
    .await;

    // Repeated Refresh and expired poll ticks do not trigger another readiness recheck.
    refresh_releases(&engine, "refresh-mismatch-2");
    wait(|| {
        (engine.subscribe().snapshot.provider_updates.check_state
            == Some(ProviderUpdateCheckState::Current))
        .then_some(())
    })
    .await;
    tokio::time::advance(Duration::from_secs(16 * 60)).await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(
        codex.installed.inspect_calls.load(SeqCst),
        inspects_before + 1
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_queued_dismissal_cannot_hide_a_new_installer_failure() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let codex = Peer::new("Codex", false);
    codex.installed.mode.store(2, SeqCst);
    let engine = open_codex(&codex, &store, &workspace);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    assert!(update(&engine, "unchanged", None).accepted);
    state(&engine, "codex", ProviderUpdateState::Outdated).await;
    let displayed = engine.subscribe().snapshot;

    codex.installed.mode.store(1, SeqCst);
    assert!(update(&engine, "retry", Some("codex")).accepted);
    state(&engine, "codex", ProviderUpdateState::Failed).await;
    let dismiss_at = |id: &str, snapshot: &bytebite_code_contracts::Snapshot| {
        let target = bytebite_code_engine::LocalTarget::provider_updates(
            &snapshot.epoch,
            &snapshot.provider_updates,
            Some("codex"),
        )
        .unwrap();
        engine.dispatch_current(
            Command::DismissProviderUpdate {
                command_id: id.into(),
                provider_instance: "codex".into(),
            },
            &target,
        )
    };
    assert!(!dismiss_at("old", &displayed).accepted);
    assert_eq!(
        entry(&engine, "codex").unwrap().state,
        ProviderUpdateState::Failed
    );
    assert!(dismiss_at("new", &engine.subscribe().snapshot).accepted);
    state(&engine, "codex", ProviderUpdateState::Available).await;
    engine.shutdown().await;
}
