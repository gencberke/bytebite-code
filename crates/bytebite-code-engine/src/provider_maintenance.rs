use super::command_decision::{Decision, Refused};
use super::{Effect, Engine, Inner, State, StoreRuntimeRegistry};
use bytebite_code_contracts::{
    EngineEvent, EngineUpdate, EntityUpdate, ProviderCompatibility, ProviderManualUpdate,
    ProviderUpdate, ProviderUpdateCheckState, ProviderUpdateState, ProviderUpdates, Setting,
};
use bytebite_code_provider::{Provider, RuntimeRegistry};
use bytebite_code_provider::{
    compatibility::stable_release,
    maintenance::{FOUND_TTL, MISSING_TTL, ProviderInstallation},
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub(super) const CHECKS_SETTING: &str = "providers.checkForUpdates";
const POLL_INTERVAL: Duration = Duration::from_secs(60);
const FOCUS_CHECK_FLOOR: Duration = Duration::from_secs(10);
const LAUNCH_GRACE: Duration = Duration::from_secs(45);
const VERIFY_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone)]
struct Installation {
    target: Arc<dyn ProviderInstallation>,
    current: String,
    latest: Option<String>,
    manually_checked: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn read(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct CheckedExecutable {
    generation: Option<u64>,
    /// Executable path reported by the last readiness check (canonicalized on Unix).
    path: String,
    /// Launcher path resolved for installer ownership (e.g. `/opt/homebrew/bin/claude`),
    /// which may be a symlink that moves when an external upgrade installs a new release.
    launcher: Option<PathBuf>,
    canonical: Option<PathBuf>,
    file: Option<FileStamp>,
}

impl CheckedExecutable {
    fn inspect(generation: Option<u64>, path: &str, launcher: Option<PathBuf>) -> Self {
        let probe_path = launcher
            .as_deref()
            .filter(|candidate| !candidate.as_os_str().is_empty())
            .or_else(|| (!path.is_empty()).then(|| Path::new(path)));
        let canonical = probe_path.and_then(|candidate| {
            bytebite_code_contracts::path_spelling::canonical(candidate).ok()
        });
        let file = canonical
            .as_deref()
            .or(probe_path)
            .and_then(FileStamp::read);
        Self {
            generation,
            path: path.to_owned(),
            launcher,
            canonical,
            file,
        }
    }

    fn same_installation(&self, other: &Self) -> bool {
        self.path == other.path
            && self.launcher == other.launcher
            && self.canonical == other.canonical
            && self.file == other.file
    }

    fn matches_availability(&self, executable: &str) -> bool {
        if self.path == executable {
            return true;
        }
        let path = Path::new(executable);
        self.canonical.as_deref() == Some(path) || self.launcher.as_deref() == Some(path)
    }
}

#[derive(Clone)]
struct ProbeStamp {
    checked: CheckedExecutable,
    refresh_at: tokio::time::Instant,
    refresh_wall: SystemTime,
    retry: Option<Duration>,
}

impl ProbeStamp {
    fn new(checked: CheckedExecutable, previous: Option<&Self>, retry_needed: bool) -> Self {
        // A transient outage gets one quick retry. Persistent failures back off
        // until the same interval as successful lookups.
        let retry = retry_needed.then(|| {
            previous
                .filter(|stamp| stamp.checked == checked)
                .and_then(|stamp| stamp.retry)
                .map_or(MISSING_TTL, |delay| (delay * 2).min(FOUND_TTL))
        });
        let ttl = retry.unwrap_or(FOUND_TTL);
        Self {
            checked,
            refresh_at: tokio::time::Instant::now() + ttl,
            refresh_wall: SystemTime::now() + ttl,
            retry,
        }
    }

    fn is_fresh(&self) -> bool {
        self.refresh_at > tokio::time::Instant::now() && self.refresh_wall > SystemTime::now()
    }

    fn covers(&self, checked: &CheckedExecutable) -> bool {
        self.checked == *checked && self.is_fresh()
    }
}

struct InstallationProbe {
    manual: bool,
    handle: JoinHandle<()>,
    finished: watch::Receiver<bool>,
}

struct ReleaseRefresh {
    pending: HashSet<String>,
    unavailable: bool,
}

struct UpdateNotice {
    // Only a comparison key. A retry must rediscover the installer for every profile.
    identity: String,
    entry: ProviderUpdate,
}

#[derive(Default)]
pub(super) struct Maintenance {
    installations: BTreeMap<String, Installation>,
    // A verified CLI version outlives a later account or catalog error in the same check.
    pub(super) versions_without_catalog: HashMap<String, String>,
    notices: BTreeMap<String, UpdateNotice>,
    probing: HashMap<String, InstallationProbe>,
    probes: HashMap<String, ProbeStamp>,
    /// Baseline executable metadata observed when automatic release checks are
    /// disabled, so external CLI replacements still trigger local readiness
    /// refreshes without contacting release registries or looping.
    watched_executables: HashMap<String, CheckedExecutable>,
    /// Last `(canonical_target, version)` for which a release probe triggered a
    /// readiness recheck, preventing repeated rechecks if an adapter reports a
    /// different version string or fails to refresh.
    last_probe_recheck: HashMap<String, (Option<PathBuf>, String)>,
    /// Check generation started by `provider_maintenance` itself, so completing
    /// that check advances the existing `ProbeStamp` instead of re-probing.
    recheck_generations: HashMap<String, u64>,
    last_focus_check: Option<(tokio::time::Instant, SystemTime)>,
    finishing_probes: Vec<JoinHandle<()>>,
    refreshing: Option<ReleaseRefresh>,
    last_refresh: Option<ProviderUpdateCheckState>,
    pub(super) poll: Option<JoinHandle<()>>,
    active: HashSet<String>,
    verifying: HashSet<String>,
    cancel_verification: watch::Sender<()>,
    revisions: HashMap<String, u64>,
    pub(super) jobs: Vec<watch::Receiver<bool>>,
    /// One installer runs at a time; an update waits here before its Quit check.
    installs: Arc<tokio::sync::Mutex<()>>,
    published: Option<ProviderUpdates>,
}

impl Maintenance {
    fn begin_focus_check(&mut self) -> bool {
        let now = tokio::time::Instant::now();
        let wall = SystemTime::now();
        // Some monotonic clocks pause while the machine sleeps.
        if self.last_focus_check.is_some_and(|(at, then)| {
            now.saturating_duration_since(at) < FOCUS_CHECK_FLOOR
                && wall.duration_since(then).unwrap_or_default() < FOCUS_CHECK_FLOOR
        }) {
            return false;
        }
        self.last_focus_check = Some((now, wall));
        true
    }

    pub(super) fn record_maintenance_recheck(&mut self, instance: String, generation: u64) {
        self.recheck_generations.insert(instance, generation);
    }
}

pub(super) struct UpdateTarget {
    instance: String,
    kind: String,
    identity: String,
    latest: String,
    instances: Vec<String>,
}

impl UpdateTarget {
    /// The scan can be stale for any profile sharing this installer.
    async fn verify_installations(
        &self,
        weak: &Weak<Inner>,
    ) -> Result<Arc<dyn ProviderInstallation>, String> {
        const CHANGED: &str =
            "The provider installation changed. Refresh provider updates before trying again.";
        let mut selected = None;
        for instance in &self.instances {
            let (folder, adapter) = {
                let inner = weak.upgrade().ok_or(CLOSING_MESSAGE)?;
                let state = inner.lock_state()?;
                (
                    state.providers.profile_folder(instance),
                    state.providers.adapter(instance).ok_or(CHANGED)?,
                )
            };
            if !folder.unchanged().await {
                return Err(CHANGED.into());
            }
            update_may_start(weak)?;
            let registry = Arc::new(StoreRuntimeRegistry::for_update(
                weak.clone(),
                instance.clone(),
            ));
            let current = adapter.installation(registry).await.ok_or(CHANGED)?;
            if !current.can_update() || current.identity() != self.identity {
                return Err(CHANGED.into());
            }
            if *instance == self.instance {
                selected = Some(current);
            }
        }
        selected.ok_or_else(|| CHANGED.into())
    }
}

struct Completion(watch::Sender<bool>);
impl Drop for Completion {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

impl State {
    pub(super) fn installed_version(&self, instance: &str) -> Option<&str> {
        let check = self.provider_checks.get(instance)?;
        if let Some(available) = &check.availability {
            return Some(&available.version);
        }
        if check.error.is_some() {
            return self
                .maintenance
                .versions_without_catalog
                .get(instance)
                .map(String::as_str);
        }
        None
    }

    pub(super) fn update_checks_enabled(&self) -> bool {
        self.settings
            .get(CHECKS_SETTING)
            .and_then(|setting| setting.value.as_bool())
            .unwrap_or(true)
    }

    pub(super) fn driver_is_updating(
        &self,
        driver: bytebite_code_contracts::ProviderDriver,
    ) -> bool {
        use bytebite_code_contracts::ProviderDriver;
        self.kind_is_updating(match driver {
            ProviderDriver::Codex => "Codex",
            ProviderDriver::Claude => "Claude",
        })
    }

    /// Whether the CLI every account of this provider runs is being replaced.
    pub(super) fn kind_is_updating(&self, provider: &str) -> bool {
        self.maintenance.active.contains(provider)
    }

    pub(super) fn provider_is_updating(&self, instance: &str) -> bool {
        self.provider_checks
            .get(instance)
            .is_some_and(|check| self.maintenance.active.contains(&check.provider))
    }

    /// The one admission gate for "the provider is updating": a command that
    /// would start or reach provider work is refused while its provider kind
    /// updates. Background work skips instead, through `provider_is_updating`.
    pub(super) fn admit_while_updating(&self, instance: &str) -> Result<(), String> {
        if self.provider_is_updating(instance) {
            Err(UPDATE_WAIT_MESSAGE.into())
        } else {
            Ok(())
        }
    }

    pub(super) fn update_revision(&self, instance: &str) -> u64 {
        self.provider_checks
            .get(instance)
            .and_then(|check| self.maintenance.revisions.get(&check.provider))
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn defer_provider_inspection(&self, instance: &str) -> bool {
        self.provider_checks.get(instance).is_some_and(|check| {
            self.maintenance.active.contains(&check.provider)
                && !self.maintenance.verifying.contains(&check.provider)
        })
    }

    fn same_provider_instances<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a str> {
        self.provider_checks.values().filter_map(move |check| {
            (check.provider == kind).then_some(check.provider_instance.as_str())
        })
    }

    fn group_can_update(&self, kind: &str, target: &dyn ProviderInstallation) -> bool {
        if !target.can_update() {
            return false;
        }
        let identity = target.identity();
        self.same_provider_instances(kind).all(|instance| {
            self.maintenance
                .installations
                .get(instance)
                .is_some_and(|other| {
                    other.target.can_update() && other.target.identity() == identity
                })
        })
    }

    pub(super) fn remember_provider_updates(&mut self) {
        self.maintenance.published = Some(self.provider_updates());
    }

    /// Whether an update result still describes the installation as last checked.
    /// A newer release supersedes any result, and a Failed or Outdated result no
    /// longer applies once a check verifies a version at or above its target.
    fn notice_applies(&self, instance: &str, notice: &ProviderUpdate) -> bool {
        let Some(installed) = self.maintenance.installations.get(instance) else {
            return true;
        };
        let superseded = installed
            .latest
            .as_deref()
            .is_some_and(|latest| behind(&notice.latest_version, latest));
        let reached = release(&installed.current).is_some()
            && !behind(&installed.current, &notice.latest_version);
        match notice.state {
            ProviderUpdateState::Available | ProviderUpdateState::Updating => true,
            ProviderUpdateState::Updated => !superseded,
            ProviderUpdateState::Failed | ProviderUpdateState::Outdated => !superseded && !reached,
        }
    }

    /// Whether a running update already covers this request: the provider kind
    /// is updating, or for Update all, an update is running and nothing else is eligible.
    pub(super) fn update_covers(&self, instance: Option<&str>) -> bool {
        match instance {
            Some(instance) => self.provider_is_updating(instance),
            None => !self.maintenance.active.is_empty(),
        }
    }

    pub(super) fn refreshing_provider_updates(&self) -> bool {
        self.maintenance.refreshing.is_some()
    }

    pub(super) fn provider_updates(&self) -> ProviderUpdates {
        let mut entries = Vec::new();
        let mut manual_commands = Vec::new();
        let checks_enabled = self.update_checks_enabled();
        for (instance, check) in &self.provider_checks {
            if let Some(notice) = self
                .maintenance
                .notices
                .get(instance)
                .map(|notice| &notice.entry)
                && self.notice_applies(instance, notice)
                && (checks_enabled || notice.state != ProviderUpdateState::Available)
            {
                let mut entry = notice.clone();
                if !self.maintenance.installations.contains_key(instance) {
                    entry.fallback_command = None;
                }
                if entry.state == ProviderUpdateState::Outdated && entry.current_version.is_none() {
                    let reason =
                        "The installer finished, but the installed version could not be verified.";
                    entry.output = Some(match entry.output {
                        Some(note) => format!("{reason} {note}"),
                        None => reason.to_owned(),
                    });
                }
                entries.push(entry);
                continue;
            }
            let Some(installed) = self.maintenance.installations.get(instance) else {
                continue;
            };
            if !checks_enabled && !installed.manually_checked {
                continue;
            }
            let command = installed.target.command();
            let Some(latest) = installed.latest.as_deref() else {
                if !installed.target.can_update() {
                    manual_commands.push(ProviderManualUpdate {
                        provider_instance: instance.clone(),
                        command,
                    });
                }
                continue;
            };
            if !behind(&installed.current, latest) {
                continue;
            }
            entries.push(ProviderUpdate {
                provider_instance: instance.clone(),
                state: ProviderUpdateState::Available,
                current_version: Some(display_version(&installed.current)),
                latest_version: latest.to_owned(),
                output: None,
                manual_command: (!self
                    .group_can_update(&check.provider, installed.target.as_ref()))
                .then_some(command),
                fallback_command: None,
            });
        }
        ProviderUpdates {
            checks_enabled,
            check_state: if self.maintenance.refreshing.is_some() {
                Some(ProviderUpdateCheckState::Checking)
            } else {
                self.maintenance.last_refresh
            },
            entries,
            manual_commands,
        }
    }

    fn installer_turns_ready(&self, kind: &str) -> bool {
        !self.parked_launch_of_kind(kind)
            && self.runtimes().all(|(session, runtime)| {
                runtime.turn.as_ref().is_none_or(|turn| turn.started)
                    || self
                        .sessions
                        .get(session)
                        .is_none_or(|state| state.summary.provider != kind)
            })
    }
}

const CLOSING_MESSAGE: &str = "The app is closing, so the update did not start.";
const STORAGE_MESSAGE: &str = "Saving stopped, so the update did not start.";
const STOPPED_MESSAGE: &str = "The update stopped unexpectedly. Check again and retry.";

const UPDATE_WAIT_MESSAGE: &str =
    "This provider is updating. Wait for the update to finish and send again.";

fn release(version: &str) -> Option<[u32; 3]> {
    stable_release(version.trim())
        .or_else(|| version.split_ascii_whitespace().find_map(stable_release))
}

fn display_version(version: &str) -> String {
    release(version).map_or_else(
        || version.to_owned(),
        |[major, minor, patch]| format!("{major}.{minor}.{patch}"),
    )
}

fn behind(current: &str, latest: &str) -> bool {
    release(current)
        .zip(release(latest))
        .is_some_and(|(current, latest)| current < latest)
}

impl Engine {
    fn publish_provider_updates(&self, state: &mut State) {
        let updates = state.provider_updates();
        if state.maintenance.published.as_ref() == Some(&updates) {
            return;
        }
        let Some(sequence) = state.sequence.checked_add(1) else {
            Self::sequence_exhausted(state);
            return;
        };
        state.maintenance.published = Some(updates.clone());
        state.sequence = sequence;
        let _ = self.0.updates.send(EngineEvent {
            sequence,
            update: EngineUpdate::ProviderUpdatesChanged { updates },
        });
    }

    pub(super) fn start_update_poller(&self, state: &mut State) {
        if state.maintenance.poll.is_some()
            || !state
                .provider_checks
                .values()
                .any(|check| check.check_required)
        {
            return;
        }
        let weak = Arc::downgrade(&self.0);
        state.maintenance.poll = Some(tokio::spawn(async move {
            loop {
                tokio::time::sleep(POLL_INTERVAL).await;
                let Some(inner) = weak.upgrade() else { break };
                let engine = Engine(inner);
                {
                    let Ok(state) = engine.0.lock_state() else {
                        break;
                    };
                    if state.closing {
                        break;
                    }
                }
                engine.scan_installed_providers(false).await;
            }
        }));
    }

    /// Lightweight window-focus trigger: detects externally replaced provider
    /// CLIs via cheap file metadata and runs expired release lookups (including
    /// after system sleep) without spawning probes or network calls when fresh
    /// and unchanged.
    pub async fn check_provider_updates_on_focus(&self) {
        self.scan_installed_providers(true).await;
    }

    async fn scan_installed_providers(&self, focus: bool) {
        let candidates = {
            let Ok(mut state) = self.0.lock_state() else {
                return;
            };
            if state.closing || Self::storage_failed(&state) {
                return;
            }
            if focus && !state.maintenance.begin_focus_check() {
                return;
            }
            let checks_enabled = state.update_checks_enabled();
            state
                .provider_checks
                .keys()
                .filter(|instance| {
                    state.installed_version(instance).is_some()
                        && !state.provider_is_updating(instance)
                        && !state
                            .maintenance
                            .probing
                            .get(*instance)
                            .is_some_and(|probe| !probe.handle.is_finished())
                })
                .map(|instance| {
                    let generation = state.provider_check_generations.get(instance).copied();
                    let executable = state.provider_checks[instance]
                        .availability
                        .as_ref()
                        .map(|checked| checked.executable.clone())
                        .unwrap_or_default();
                    let stamp = state.maintenance.probes.get(instance).cloned();
                    let watched = state.maintenance.watched_executables.get(instance).cloned();
                    let launcher = state
                        .maintenance
                        .installations
                        .get(instance)
                        .and_then(|install| install.target.executable())
                        .or_else(|| stamp.as_ref().and_then(|s| s.checked.launcher.clone()))
                        .or_else(|| watched.as_ref().and_then(|w| w.launcher.clone()));
                    (
                        instance.clone(),
                        generation,
                        executable,
                        launcher,
                        stamp,
                        watched,
                        checks_enabled,
                    )
                })
                .collect::<Vec<_>>()
        };
        if candidates.is_empty() {
            return;
        }
        enum ScanAction {
            Probe,
            Seed(CheckedExecutable),
            LocalChange(CheckedExecutable),
        }
        let mut actions: Vec<(String, ScanAction)> = Vec::new();
        let mut fs_checks = Vec::new();
        for (instance, generation, executable, launcher, stamp, watched, checks_enabled) in
            candidates
        {
            let expired = stamp.as_ref().is_none_or(|s| !s.is_fresh());
            if checks_enabled && expired {
                actions.push((instance, ScanAction::Probe));
            } else if !executable.is_empty() || launcher.is_some() {
                let baseline = stamp.map(|s| s.checked).or(watched);
                fs_checks.push((instance, generation, executable, launcher, baseline));
            }
        }
        if !fs_checks.is_empty() {
            let inspected = tokio::task::spawn_blocking(move || {
                fs_checks
                    .into_iter()
                    .filter_map(|(instance, generation, executable, launcher, baseline)| {
                        let current = CheckedExecutable::inspect(generation, &executable, launcher);
                        match baseline {
                            None => Some((instance, ScanAction::Seed(current))),
                            Some(previous) if !previous.same_installation(&current) => {
                                Some((instance, ScanAction::LocalChange(current)))
                            }
                            Some(_) => None,
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            actions.extend(inspected);
        }
        if actions.is_empty() {
            return;
        }
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if state.closing || Self::storage_failed(&state) {
            return;
        }
        for (instance, action) in actions {
            if state.provider_is_updating(&instance) {
                continue;
            }
            match action {
                ScanAction::Probe => {
                    if state.update_checks_enabled() {
                        self.probe_installation(&mut state, &instance);
                    }
                }
                ScanAction::Seed(checked) => {
                    if state.provider_check_generations.get(&instance).copied()
                        == checked.generation
                    {
                        state
                            .maintenance
                            .watched_executables
                            .insert(instance, checked);
                    }
                }
                ScanAction::LocalChange(checked) => {
                    if state.update_checks_enabled() {
                        self.probe_installation(&mut state, &instance);
                    } else {
                        // Automatic release checks are off, so do not contact any
                        // package registry; only refresh the local readiness check
                        // and model catalog for the replaced executable.
                        if state.provider_check_generations.get(&instance).copied()
                            != checked.generation
                        {
                            continue;
                        }
                        if let Some(probe) = state.maintenance.probes.get_mut(&instance) {
                            probe.checked = checked.clone();
                        }
                        state
                            .maintenance
                            .watched_executables
                            .insert(instance.clone(), checked);
                        if state
                            .provider_checks
                            .get(&instance)
                            .is_some_and(|check| check.availability.is_some())
                            && let Some(adapter) = state.providers.adapter(&instance)
                        {
                            adapter.refresh_installation();
                            self.refresh_instance_from_maintenance(&mut state, instance);
                        }
                    }
                }
            }
        }
    }

    fn probe_installed_providers(&self, state: &mut State) {
        if !state.update_checks_enabled() {
            return;
        }
        let installed: Vec<_> = state
            .provider_checks
            .values()
            .filter(|check| state.installed_version(&check.provider_instance).is_some())
            .map(|check| check.provider_instance.clone())
            .collect();
        for instance in installed {
            self.probe_installation(state, &instance);
        }
    }

    /// The completed provider check verifies the installed version even when
    /// installer ownership or a release lookup is unavailable. An active update
    /// publishes its own result after all of its verification checks settle.
    pub(super) fn reconcile_checked_installation(&self, state: &mut State, instance: &str) {
        if state.provider_is_updating(instance) {
            return;
        }
        let version = state.installed_version(instance).map(str::to_owned);
        let manually_checked = state
            .maintenance
            .installations
            .get(instance)
            .is_some_and(|installed| installed.manually_checked);
        // A failed catalog returns a version but no executable path. Never
        // pair that version with the installer from an earlier check.
        let checked_executable = state
            .provider_checks
            .get(instance)
            .and_then(|check| check.availability.as_ref())
            .map(|availability| availability.executable.clone());
        let current_generation = state.provider_check_generations.get(instance).copied();
        let from_maintenance = state
            .maintenance
            .recheck_generations
            .remove(instance)
            .is_some_and(|recorded| Some(recorded) == current_generation);
        let executable_changed = checked_executable
            .as_deref()
            .zip(state.maintenance.probes.get(instance))
            .is_some_and(|(executable, probe)| !probe.checked.matches_availability(executable));
        if checked_executable.is_none() || (manually_checked && executable_changed) {
            self.cancel_installation_probe(state, instance);
            state.maintenance.probes.remove(instance);
            state.maintenance.watched_executables.remove(instance);
            state.maintenance.installations.remove(instance);
        } else if from_maintenance && let Some(executable) = &checked_executable {
            // When a maintenance-triggered readiness check catches up to the
            // executable a release scan already verified, advance the stamp's
            // generation and path so the post-check probe does not repeat the
            // same lookup immediately.
            if let Some(probe) = state.maintenance.probes.get_mut(instance) {
                probe.checked.generation = current_generation;
                probe.checked.path.clone_from(executable);
            }
            if let Some(watched) = state.maintenance.watched_executables.get_mut(instance) {
                watched.generation = current_generation;
                watched.path.clone_from(executable);
            }
        } else if !from_maintenance {
            state.maintenance.watched_executables.remove(instance);
        }
        if !from_maintenance && checked_executable.is_some() {
            state.maintenance.last_probe_recheck.remove(instance);
        }
        if let Some(version) = version {
            if let Some(installation) = state.maintenance.installations.get_mut(instance) {
                installation.current.clone_from(&version);
            }
            Self::reconcile_update_notice(state, instance, &version);
        }
        self.publish_provider_updates(state);
    }

    fn reconcile_update_notice(state: &mut State, instance: &str, version: &str) {
        let Some(current) = release(version) else {
            return;
        };
        let Some(notice) = state
            .maintenance
            .notices
            .get_mut(instance)
            .map(|notice| &mut notice.entry)
            .filter(|notice| {
                matches!(
                    notice.state,
                    ProviderUpdateState::Failed | ProviderUpdateState::Outdated
                )
            })
        else {
            return;
        };
        if release(&notice.latest_version).is_some_and(|latest| current >= latest) {
            state.maintenance.notices.remove(instance);
        } else {
            notice.current_version = Some(display_version(version));
        }
    }

    pub(super) fn probe_installation(&self, state: &mut State, instance: &str) {
        if state.closing || Self::storage_failed(state) || state.provider_is_updating(instance) {
            return;
        }
        if !state.update_checks_enabled() {
            self.record_watched_executable(state, instance);
            return;
        }
        if state
            .maintenance
            .probing
            .get(instance)
            .is_some_and(|probe| !probe.handle.is_finished())
        {
            return;
        }
        if state.installed_version(instance).is_some() {
            self.start_installation_probe(state, instance, None);
        }
    }

    fn record_watched_executable(&self, state: &mut State, instance: &str) {
        let Some(executable) = state
            .provider_checks
            .get(instance)
            .and_then(|check| check.availability.as_ref())
            .map(|availability| availability.executable.clone())
            .filter(|path| !path.is_empty())
        else {
            return;
        };
        let generation = state.provider_check_generations.get(instance).copied();
        let launcher = state
            .maintenance
            .installations
            .get(instance)
            .and_then(|install| install.target.executable())
            .or_else(|| {
                state
                    .maintenance
                    .probes
                    .get(instance)
                    .and_then(|stamp| stamp.checked.launcher.clone())
            })
            .or_else(|| {
                state
                    .maintenance
                    .watched_executables
                    .get(instance)
                    .and_then(|watched| watched.launcher.clone())
            });
        let key = instance.to_owned();
        let weak = Arc::downgrade(&self.0);
        tokio::spawn(async move {
            let Ok(checked) = tokio::task::spawn_blocking(move || {
                CheckedExecutable::inspect(generation, &executable, launcher)
            })
            .await
            else {
                return;
            };
            let Some(inner) = weak.upgrade() else { return };
            let Ok(mut state) = inner.lock_state() else {
                return;
            };
            if !state.closing
                && !state.update_checks_enabled()
                && state.provider_check_generations.get(&key).copied() == generation
            {
                state.maintenance.watched_executables.insert(key, checked);
            }
        });
    }

    pub(super) fn refresh_provider_updates(&self, state: &mut State) {
        if state.refreshing_provider_updates() {
            return;
        }
        let pending: HashSet<_> = state
            .provider_checks
            .keys()
            .filter(|instance| {
                state.installed_version(instance).is_some() && !state.provider_is_updating(instance)
            })
            .cloned()
            .collect();
        if pending.is_empty() {
            state.maintenance.last_refresh = Some(ProviderUpdateCheckState::Unavailable);
            self.publish_provider_updates(state);
            return;
        }
        // A partial scan cannot establish that every installation is current.
        let unavailable = state
            .provider_checks
            .values()
            .any(|check| check.check_required && !pending.contains(&check.provider_instance));
        state.maintenance.refreshing = Some(ReleaseRefresh {
            pending: pending.clone(),
            unavailable,
        });
        // Profiles sharing a CLI share one release lookup in this scan.
        let scan_started = Instant::now();
        for instance in pending {
            self.start_installation_probe(state, &instance, Some(scan_started));
        }
        self.publish_provider_updates(state);
    }

    /// `refresh` is the start of the manual Refresh scan this probe belongs to;
    /// `None` is a passive check.
    fn start_installation_probe(
        &self,
        state: &mut State,
        instance: &str,
        refresh: Option<Instant>,
    ) {
        let manual = refresh.is_some();
        let Some((version, provider)) = state
            .installed_version(instance)
            .map(str::to_owned)
            .zip(state.providers.adapter(instance))
        else {
            self.finish_release_refresh(state, instance, false);
            return;
        };
        let generation = state.provider_check_generations.get(instance).copied();
        let revision = state.update_revision(instance);
        let executable = state.provider_checks[instance]
            .availability
            .as_ref()
            .map(|checked| checked.executable.clone())
            .unwrap_or_default();
        let previous = state.maintenance.probes.get(instance).cloned();
        let previous_launcher = state
            .maintenance
            .installations
            .get(instance)
            .and_then(|install| install.target.executable())
            .or_else(|| {
                previous
                    .as_ref()
                    .and_then(|stamp| stamp.checked.launcher.clone())
            });
        // Skip spawning a probe when no file path exists to watch and the cache is fresh.
        if !manual
            && executable.is_empty()
            && previous_launcher.is_none()
            && previous.as_ref().is_some_and(|stamp| {
                stamp.checked.generation == generation
                    && stamp.checked.path.is_empty()
                    && stamp.is_fresh()
            })
        {
            return;
        }
        // Let the cancelled passive probe clean up its process before starting
        // fresh work. Its handle stays tracked independently for Quit.
        let previous_job = self.cancel_installation_probe(state, instance);
        let folder = state.providers.profile_folder(instance);
        let key = instance.to_owned();
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), key.clone()));
        let (finished, wait_for_finish) = watch::channel(false);
        let completion = Completion(finished);
        let job = tokio::spawn(async move {
            let _completion = completion;
            if let Some(mut previous_job) = previous_job {
                let _ = previous_job.wait_for(|finished| *finished).await;
            }
            let result = async {
                // Resolving these paths reads the disk: off the engine lock.
                let checked = tokio::task::spawn_blocking({
                    let executable = executable.clone();
                    let launcher = previous_launcher.clone();
                    move || CheckedExecutable::inspect(generation, &executable, launcher)
                })
                .await
                .ok()?;
                if !manual
                    && previous
                        .as_ref()
                        .is_some_and(|stamp| stamp.covers(&checked))
                {
                    return None;
                }
                if !folder.unchanged().await {
                    return Some((checked, None, None));
                }
                // A scheduled scan can outlive the readiness result even if the CLI
                // was replaced in place. Only reuse a newly checked version when
                // the executable's file stamp also stayed unchanged.
                let reuse_check = !manual
                    && previous.as_ref().is_none_or(|stamp| {
                        stamp.checked.generation != checked.generation
                            && stamp.checked.file == checked.file
                            && stamp.checked.canonical == checked.canonical
                    });
                let availability_canonical = tokio::task::spawn_blocking({
                    let executable = executable.clone();
                    move || {
                        (!executable.is_empty())
                            .then(|| {
                                bytebite_code_contracts::path_spelling::canonical(&executable).ok()
                            })
                            .flatten()
                    }
                })
                .await
                .ok()
                .flatten();
                let (checked, installed) = match provider.installation(registry.clone()).await {
                    Some(target) => {
                        let resolved_launcher = target.executable();
                        let updated_checked = if resolved_launcher != checked.launcher {
                            tokio::task::spawn_blocking({
                                let executable = executable.clone();
                                move || {
                                    CheckedExecutable::inspect(
                                        generation,
                                        &executable,
                                        resolved_launcher,
                                    )
                                }
                            })
                            .await
                            .ok()
                            .unwrap_or(checked)
                        } else {
                            checked
                        };
                        let fresh_since = refresh.or_else(|| {
                            previous
                                .is_some_and(|stamp| {
                                    !stamp.checked.same_installation(&updated_checked)
                                })
                                .then(Instant::now)
                        });
                        let current = Self::installation_version(
                            provider.clone(),
                            target.as_ref(),
                            &updated_checked,
                            availability_canonical.as_ref(),
                            reuse_check,
                            &version,
                            registry.clone(),
                        )
                        .await;
                        match current {
                            Some(current) => (
                                updated_checked,
                                Some(Installation {
                                    latest: target.latest(fresh_since, registry).await,
                                    target,
                                    current,
                                    manually_checked: manual,
                                }),
                            ),
                            // A version that is not the target's own cannot be compared with its release.
                            None => (updated_checked, None),
                        }
                    }
                    None => (checked, None),
                };
                Some((checked, availability_canonical, installed))
            }
            .await;
            let Some(inner) = weak.upgrade() else { return };
            let engine = Engine(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if state
                .maintenance
                .probing
                .get(&key)
                .is_none_or(|probe| probe.handle.id() != tokio::task::id())
            {
                return;
            }
            state.maintenance.probing.remove(&key);
            if state.closing {
                return;
            }
            let mut found = false;
            let mut recheck_needed: Option<(Option<PathBuf>, String)> = None;
            if let Some((checked, availability_canonical, installed)) = result
                && !Self::storage_failed(&state)
                && (manual || state.update_checks_enabled())
                && !state.provider_is_updating(&key)
                && state.update_revision(&key) == revision
                && state.provider_check_generations.get(&key).copied() == generation
                && state.installed_version(&key) == Some(version.as_str())
            {
                let (probe_found, changed_cli) = engine.record_installation_probe(
                    &mut state,
                    &key,
                    checked,
                    availability_canonical,
                    &version,
                    installed,
                );
                found = probe_found;
                recheck_needed = changed_cli;
                if !manual {
                    state.maintenance.last_refresh = None;
                }
            }
            if manual {
                engine.finish_release_refresh(&mut state, &key, found);
            }
            engine.publish_provider_updates(&mut state);
            if let Some((target_canonical, observed_version)) = recheck_needed
                && state
                    .provider_checks
                    .get(&key)
                    .is_some_and(|check| check.availability.is_some())
                && state.maintenance.last_probe_recheck.get(&key)
                    != Some(&(target_canonical.clone(), observed_version.clone()))
                && let Some(adapter) = state.providers.adapter(&key)
            {
                state
                    .maintenance
                    .last_probe_recheck
                    .insert(key.clone(), (target_canonical, observed_version.clone()));
                engine.stale_attachments(&mut state, false, |id, launched| {
                    id == key && launched.is_some_and(|launched| launched != observed_version)
                });
                adapter.refresh_installation();
                engine.refresh_instance_from_maintenance(&mut state, key);
            }
        });
        state.maintenance.probing.insert(
            instance.to_owned(),
            InstallationProbe {
                manual,
                handle: job,
                finished: wait_for_finish,
            },
        );
    }

    /// The installed version to compare with `target`'s release. The active CLI
    /// can change after the last readiness check (another one first in PATH, or
    /// one replaced in place), so a manual Refresh reads the version of the exact
    /// executable the target was resolved from. Only the first scan following
    /// a readiness check can reuse its version for that same executable.
    async fn installation_version(
        provider: Arc<dyn Provider>,
        target: &dyn ProviderInstallation,
        checked: &CheckedExecutable,
        availability_canonical: Option<&PathBuf>,
        reuse_check: bool,
        checked_version: &str,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        let Some(executable) = target.executable() else {
            return Some(checked_version.to_owned());
        };
        if reuse_check {
            // Without a readiness catalog there is no verified executable path
            // to pair the cached version with; read the resolved binary's own version.
            let same = availability_canonical
                .zip(checked.canonical.as_ref())
                .is_some_and(|(a, b)| a == b);
            if same {
                return Some(checked_version.to_owned());
            }
        }
        let directory = super::provider_checks::CheckDirectory::resolve(provider.clone(), None)
            .await
            .ok()?;
        let version = provider
            .executable_version(executable, directory.path.clone(), registry)
            .await;
        directory.release().await;
        version
    }

    fn record_installation_probe(
        &self,
        state: &mut State,
        instance: &str,
        checked: CheckedExecutable,
        availability_canonical: Option<PathBuf>,
        checked_version: &str,
        installed: Option<Installation>,
    ) -> (bool, Option<(Option<PathBuf>, String)>) {
        let found = installed.as_ref().is_some_and(|entry| {
            release(&entry.current).is_some() && entry.latest.as_deref().and_then(release).is_some()
        });
        let retry_needed = !found
            && installed
                .as_ref()
                .is_none_or(|entry| entry.target.can_update());
        let target_canonical = checked.canonical.clone();
        state.maintenance.watched_executables.remove(instance);
        let probes = &mut state.maintenance.probes;
        let stamp = ProbeStamp::new(checked, probes.get(instance), retry_needed);
        probes.insert(instance.to_owned(), stamp);
        let mut recheck = None;
        if let Some(mut installed) = installed {
            // A failed manual lookup cannot contradict a release already seen for
            // the same installation. A different owner must prove its own release.
            if installed.manually_checked
                && installed.latest.is_none()
                && let Some(previous) = state.maintenance.installations.get(instance)
                && previous.target.identity() == installed.target.identity()
            {
                installed.latest.clone_from(&previous.latest);
            }
            // A replacement can report the same version. The previous
            // installer's result and retry still belong to its old target.
            if state
                .maintenance
                .notices
                .get(instance)
                .is_some_and(|notice| notice.identity != installed.target.identity())
            {
                state.maintenance.notices.remove(instance);
            }
            let current = installed.current.clone();
            let version_changed = match (release(&current), release(checked_version)) {
                (Some(a), Some(b)) => a != b,
                _ => current != checked_version,
            };
            let executable_changed = target_canonical.is_some()
                && availability_canonical.is_some()
                && target_canonical != availability_canonical;
            if version_changed || executable_changed {
                recheck = Some((target_canonical, current.clone()));
            }
            state
                .maintenance
                .installations
                .insert(instance.to_owned(), installed);
            // A result recorded against the version last checked follows the
            // version this probe read.
            Self::reconcile_update_notice(state, instance, &current);
            if state
                .maintenance
                .notices
                .get(instance)
                .is_some_and(|notice| !state.notice_applies(instance, &notice.entry))
            {
                state.maintenance.notices.remove(instance);
            }
        } else {
            state.maintenance.installations.remove(instance);
        }
        (found, recheck)
    }

    fn finish_release_refresh(&self, state: &mut State, instance: &str, found: bool) {
        let Some(refreshing) = state.maintenance.refreshing.as_mut() else {
            return;
        };
        if !refreshing.pending.remove(instance) {
            return;
        }
        refreshing.unavailable |= !found;
        if refreshing.pending.is_empty() {
            state.maintenance.last_refresh = Some(if refreshing.unavailable {
                ProviderUpdateCheckState::Unavailable
            } else {
                ProviderUpdateCheckState::Current
            });
            state.maintenance.refreshing = None;
        }
    }

    /// A provider change makes the prior refresh incomplete for the new roster.
    pub(super) fn invalidate_release_refresh(&self, state: &mut State) {
        state.maintenance.last_refresh = None;
        if let Some(refreshing) = state.maintenance.refreshing.as_mut() {
            refreshing.unavailable = true;
        }
        self.publish_provider_updates(state);
    }

    fn cancel_installation_probe(
        &self,
        state: &mut State,
        instance: &str,
    ) -> Option<watch::Receiver<bool>> {
        let probe = state.maintenance.probing.remove(instance)?;
        probe.handle.abort();
        state
            .maintenance
            .finishing_probes
            .retain(|job| !job.is_finished());
        state.maintenance.finishing_probes.push(probe.handle);
        if probe.manual {
            self.finish_release_refresh(state, instance, false);
        }
        Some(probe.finished)
    }

    pub(super) fn forget_installation(&self, state: &mut State, instance: &str) {
        self.cancel_installation_probe(state, instance);
        state.maintenance.probes.remove(instance);
        state.maintenance.last_probe_recheck.remove(instance);
        state.maintenance.recheck_generations.remove(instance);
        state.maintenance.versions_without_catalog.remove(instance);
        state.maintenance.installations.remove(instance);
        state.maintenance.notices.remove(instance);
        self.publish_provider_updates(state);
    }

    pub(super) fn update_checks_changed(&self, state: &mut State) {
        if state.update_checks_enabled() {
            self.probe_installed_providers(state);
        } else {
            let passive: Vec<_> = state
                .maintenance
                .probing
                .iter()
                .filter(|(_, probe)| !probe.manual)
                .map(|(instance, _)| instance.clone())
                .collect();
            for instance in passive {
                self.cancel_installation_probe(state, &instance);
            }
            // Keep the last verified executable as the local watch baseline so
            // a CLI replaced just as automatic checks are disabled is still
            // detected by the next focus or readiness scan.
            let baselines: Vec<_> = state
                .maintenance
                .probes
                .iter()
                .map(|(instance, probe)| (instance.clone(), probe.checked.clone()))
                .collect();
            for (instance, checked) in baselines {
                state
                    .maintenance
                    .watched_executables
                    .insert(instance, checked);
            }
            // Manual offers remain visible. Keep their executable identity so
            // a later readiness check can retire a command for a replaced CLI.
            let installations = &state.maintenance.installations;
            state.maintenance.probes.retain(|instance, _| {
                installations
                    .get(instance)
                    .is_some_and(|installation| installation.manually_checked)
            });
        }
        self.publish_provider_updates(state);
    }

    /// Dismissing removes only the result; an available release stays offered.
    pub(super) fn dismiss_provider_update(&self, state: &mut State, instance: &str) {
        if state.maintenance.notices.remove(instance).is_some() {
            self.publish_provider_updates(state);
        }
    }

    pub(super) fn accept_dismissal(
        &self,
        state: &State,
        instance: String,
    ) -> Result<Decision, Refused> {
        let result = state.provider_updates().entries.iter().any(|entry| {
            entry.provider_instance == instance
                && matches!(
                    entry.state,
                    ProviderUpdateState::Updated
                        | ProviderUpdateState::Failed
                        | ProviderUpdateState::Outdated
                )
        });
        if !result {
            return Err("There is no update result to dismiss.".into());
        }
        Ok(Decision {
            effect: Some(Effect::DismissProviderUpdate {
                provider_instance: instance,
            }),
            ..Default::default()
        })
    }

    pub(super) fn set_update_checks(&self, state: &State, enabled: bool) -> Decision {
        let changed = state.update_checks_enabled() != enabled;
        let setting = Setting {
            key: CHECKS_SETTING.into(),
            value: enabled.into(),
        };
        Decision {
            changes: changed
                .then_some(EntityUpdate::SettingChanged { setting })
                .into_iter()
                .collect(),
            ..Default::default()
        }
    }

    pub(super) fn accept_updates(
        &self,
        state: &State,
        instance: Option<&str>,
    ) -> Result<Decision, Refused> {
        if instance.is_none() && state.refreshing_provider_updates() {
            return Err("Wait for the provider update check to finish.".into());
        }
        let targets = self.select_updates(state, instance);
        // The running update installs for every instance of the kind.
        if targets.is_empty() && !state.update_covers(instance) {
            return Err("No eligible provider update is available.".into());
        }
        Ok(Decision {
            effect: (!targets.is_empty()).then_some(Effect::UpdateProviders { targets }),
            ..Default::default()
        })
    }

    fn select_updates(&self, state: &State, instance: Option<&str>) -> Vec<UpdateTarget> {
        let mut targets = Vec::new();
        let mut kinds = HashSet::new();
        for entry in state.provider_updates().entries {
            if entry.manual_command.is_some()
                || (instance.is_none() && entry.state != ProviderUpdateState::Available)
                || instance.is_some_and(|instance| instance != entry.provider_instance)
                || !matches!(
                    entry.state,
                    ProviderUpdateState::Available
                        | ProviderUpdateState::Failed
                        | ProviderUpdateState::Outdated
                )
            {
                continue;
            }
            let Some(kind) = state
                .provider_checks
                .get(&entry.provider_instance)
                .map(|check| &check.provider)
            else {
                continue;
            };
            if state.maintenance.active.contains(kind)
                || kinds.contains(kind)
                || state.kind_installing(kind)
            {
                continue;
            }
            let identity = match state
                .maintenance
                .installations
                .get(&entry.provider_instance)
            {
                Some(install) if state.group_can_update(kind, install.target.as_ref()) => {
                    install.target.identity()
                }
                // A signed-out recheck can invalidate the cached installer. A
                // retry still knows which installation it must verify afresh.
                _ if matches!(
                    entry.state,
                    ProviderUpdateState::Failed | ProviderUpdateState::Outdated
                ) =>
                {
                    let Some(notice) = state.maintenance.notices.get(&entry.provider_instance)
                    else {
                        continue;
                    };
                    notice.identity.clone()
                }
                _ => continue,
            };
            kinds.insert(kind.clone());
            targets.push(UpdateTarget {
                instances: state
                    .same_provider_instances(kind)
                    .map(str::to_owned)
                    .collect(),
                instance: entry.provider_instance,
                kind: kind.clone(),
                identity,
                latest: entry.latest_version,
            });
        }
        targets
    }

    pub(super) fn launch_provider_updates(&self, state: &mut State, targets: Vec<UpdateTarget>) {
        state.maintenance.jobs.retain(|job| !*job.borrow());
        for target in targets {
            let Some(provider) = state.providers.adapter(&target.instance) else {
                continue;
            };
            state.maintenance.active.insert(target.kind.clone());
            self.stale_attachments(state, false, |instance, _| {
                target.instances.iter().any(|affected| affected == instance)
            });
            *state
                .maintenance
                .revisions
                .entry(target.kind.clone())
                .or_default() += 1;
            // A queue head checking against the old version waits, and the
            // settled update kicks it again; an uncancelled check would
            // swallow that kick and strand the head.
            for session in state.sessions.values().filter(|session| {
                target
                    .instances
                    .contains(&session.summary.provider_instance)
            }) {
                Self::cancel_queued_admissions(state, &session.summary.id, None);
            }
            for instance in &target.instances {
                self.cancel_installation_probe(state, instance);
                self.stop_check_for_update(state, instance);
                let current = state
                    .maintenance
                    .installations
                    .get(instance)
                    .map(|installation| installation.current.as_str())
                    .or_else(|| state.installed_version(instance))
                    .map(display_version);
                state.maintenance.notices.insert(
                    instance.clone(),
                    UpdateNotice {
                        identity: target.identity.clone(),
                        entry: ProviderUpdate {
                            provider_instance: instance.clone(),
                            state: ProviderUpdateState::Updating,
                            current_version: current,
                            latest_version: target.latest.clone(),
                            output: None,
                            manual_command: None,
                            fallback_command: None,
                        },
                    },
                );
            }
            let weak = Arc::downgrade(&self.0);
            let installs = state.maintenance.installs.clone();
            let (completion, receiver) = watch::channel(false);
            state.maintenance.jobs.push(receiver);
            tokio::spawn(async move {
                let _completion = Completion(completion);
                let kind = target.kind.clone();
                let run = tokio::spawn(Self::run_provider_update(
                    weak.clone(),
                    provider,
                    target,
                    installs,
                ));
                // Recover here, after the unwind: a guard must not lock while unwinding.
                if run.await.is_err() {
                    Self::recover_stopped_update(&weak, &kind);
                }
            });
        }
        self.publish_provider_updates(state);
    }

    /// Cancels a running check so its result cannot land during the update,
    /// and clears its Checking state; verification checks again afterwards.
    fn stop_check_for_update(&self, state: &mut State, instance: &str) {
        if !state.provider_check_jobs.contains_key(instance) {
            return;
        }
        state.cancel_provider_check(instance);
        // A check that already returned may be waiting for the lock; abort cannot stop it.
        *state
            .provider_check_generations
            .entry(instance.to_owned())
            .or_default() += 1;
        if let Some(mut check) = state
            .provider_checks
            .get(instance)
            .filter(|check| check.checking)
            .cloned()
        {
            check.checking = false;
            self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        }
        if let Some(mut draft) = state
            .draft
            .clone()
            .filter(|draft| draft.provider_instance == instance && draft.checking)
        {
            draft.checking = false;
            self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
        }
    }

    async fn run_provider_update(
        weak: Weak<Inner>,
        provider: Arc<dyn Provider>,
        target: UpdateTarget,
        installs: Arc<tokio::sync::Mutex<()>>,
    ) {
        let mut latest = target.latest.clone();
        let registry: Arc<dyn RuntimeRegistry> = Arc::new(StoreRuntimeRegistry::for_update(
            weak.clone(),
            target.instance.clone(),
        ));
        let kind = target.kind.clone();
        let reported_instances = target.instances.clone();
        let mut report = |output: String| {
            let Some(inner) = weak.upgrade() else { return };
            let engine = Engine(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            for UpdateNotice { entry: notice, .. } in state.maintenance.notices.values_mut() {
                if notice.state == ProviderUpdateState::Updating
                    && reported_instances.contains(&notice.provider_instance)
                {
                    notice.output = Some(output.clone());
                }
            }
            engine.publish_provider_updates(&mut state);
        };
        let mut fallback = None;
        let run = async {
            update_may_start(&weak)?;
            report("Checking the latest version…".to_owned());
            let current = target.verify_installations(&weak).await?;
            fallback = Some(current.command());
            update_may_start(&weak)?;
            let fresh = current.latest(Some(Instant::now()), registry.clone()).await;
            update_may_start(&weak)?;
            let fresh = fresh
                .ok_or("The installer could not verify the latest version. Check the connection and retry.")?;
            latest = fresh;
            if let ProviderCompatibility::Broken { message } | ProviderCompatibility::Unsupported { message } =
                provider.classify_update_target(&latest)
            {
                return Err(message);
            }
            timeout_launches(&weak, &kind).await?;
            provider.refresh_installation();
            let installed = provider.for_turn().prepare_version_owned(
                std::env::temp_dir(), Some(registry.clone())
            ).await;
            update_may_start(&weak)?;
            let installed = installed?.ok_or("The installed version could not be verified. Check again and retry.")?;
            if !behind(&installed.version, &latest) && release(&installed.version).is_some() {
                return Ok(None);
            }
            let _install = installs.lock().await;
            // Quit after acceptance stops an install that has not started (GEN-149).
            update_may_start(&weak)?;
            // A slow release probe, an active Turn or another installer may have
            // kept us waiting while a profile changed outside the application.
            fallback = None;
            let current = target.verify_installations(&weak).await?;
            fallback = Some(current.command());
            update_may_start(&weak)?;
            report(format!("Running {}…", current.command()));
            current.update(registry, &mut report).await
        }.await;

        let Some(inner) = weak.upgrade() else { return };
        let engine = Engine(inner);
        let (verification_instances, mut cancelled) = {
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            state.maintenance.verifying.insert(target.kind.clone());
            // A check cannot land after a storage failure, so none is awaited.
            let mut instances = Vec::new();
            if !state.closing && !Engine::storage_failed(&state) {
                let probes: Vec<_> = state
                    .same_provider_instances(&target.kind)
                    .filter_map(|id| Some((id.to_owned(), state.providers.adapter(id)?)))
                    .collect();
                for (instance, adapter) in probes {
                    adapter.refresh_installation();
                    engine.start_unchecked_instance(&mut state, instance.clone());
                    instances.push(instance);
                }
            }
            (instances, state.maintenance.cancel_verification.subscribe())
        };

        let _ = tokio::time::timeout(VERIFY_TIMEOUT, async {
            loop {
                let notified = engine.0.maintenance_checks.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                {
                    let Ok(state) = engine.0.lock_state() else {
                        break;
                    };
                    if state.closing
                        || Engine::storage_failed(&state)
                        || verification_instances.iter().all(|instance| {
                            state
                                .provider_checks
                                .get(instance)
                                .is_none_or(|check| !check.checking)
                        })
                    {
                        break;
                    }
                }
                tokio::select! {
                    _ = cancelled.changed() => break,
                    _ = notified => {}
                }
            }
        })
        .await;

        let verified_stamps = {
            let paths: Vec<_> = {
                let Ok(state) = engine.0.lock_state() else {
                    return;
                };
                target
                    .instances
                    .iter()
                    .filter_map(|instance| {
                        let executable = state
                            .provider_checks
                            .get(instance)?
                            .availability
                            .as_ref()?
                            .executable
                            .clone();
                        let generation = state.provider_check_generations.get(instance).copied();
                        let launcher = state
                            .maintenance
                            .installations
                            .get(instance)
                            .and_then(|install| install.target.executable())
                            .or_else(|| {
                                state
                                    .maintenance
                                    .probes
                                    .get(instance)
                                    .and_then(|stamp| stamp.checked.launcher.clone())
                            });
                        Some((instance.clone(), generation, executable, launcher))
                    })
                    .collect()
            };
            tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|(instance, generation, executable, launcher)| {
                        let checked = CheckedExecutable::inspect(generation, &executable, launcher);
                        (instance, checked)
                    })
                    .collect::<HashMap<_, _>>()
            })
            .await
            .unwrap_or_default()
        };

        let Ok(mut state) = engine.0.lock_state() else {
            return;
        };
        state.maintenance.verifying.remove(&target.kind);
        state.maintenance.active.remove(&target.kind);
        for instance in target.instances {
            if !state.provider_checks.contains_key(&instance) {
                continue;
            }
            state.maintenance.last_probe_recheck.remove(&instance);
            state.maintenance.watched_executables.remove(&instance);
            let current = state
                .installed_version(&instance)
                .filter(|version| {
                    verification_instances.contains(&instance) && release(version).is_some()
                })
                .map(str::to_owned);
            let outcome = match (&run, current.as_deref()) {
                (Err(_), _) => ProviderUpdateState::Failed,
                (Ok(_), Some(current)) if !behind(current, &latest) => ProviderUpdateState::Updated,
                (Ok(_), _) => ProviderUpdateState::Outdated,
            };
            let output = match &run {
                Err(error) => Some(error.clone()),
                Ok(note) => note.clone(),
            };
            let reported_latest = match current.as_deref() {
                Some(current)
                    if outcome == ProviderUpdateState::Updated && behind(&latest, current) =>
                {
                    display_version(current)
                }
                _ => latest.clone(),
            };
            if outcome == ProviderUpdateState::Updated {
                // Drop the pre-update installer target (which may point at a
                // removed versioned binary) and stamp the verified post-update
                // executable so the poller does not re-probe immediately.
                state.maintenance.installations.remove(&instance);
                if let Some(checked) = verified_stamps.get(&instance).cloned() {
                    state
                        .maintenance
                        .probes
                        .insert(instance.clone(), ProbeStamp::new(checked, None, false));
                } else {
                    state.maintenance.probes.remove(&instance);
                }
            } else {
                state.maintenance.probes.remove(&instance);
                if let Some(install) = state.maintenance.installations.get_mut(&instance) {
                    if let Some(version) = &current {
                        install.current.clone_from(version);
                    }
                    install.latest = Some(latest.clone());
                }
            }
            state.maintenance.notices.insert(
                instance.clone(),
                UpdateNotice {
                    identity: target.identity.clone(),
                    entry: ProviderUpdate {
                        provider_instance: instance,
                        state: outcome,
                        current_version: current.as_deref().map(display_version),
                        latest_version: reported_latest,
                        output,
                        manual_command: None,
                        fallback_command: fallback
                            .clone()
                            .filter(|_| outcome != ProviderUpdateState::Updated),
                    },
                },
            );
        }
        engine.settle_provider_update(&mut state, &target.kind);
    }

    /// Publishes a settled update and lets the provider's waiting work continue.
    fn settle_provider_update(&self, state: &mut State, kind: &str) {
        self.publish_provider_updates(state);
        self.restart_setting_changed(state);
        self.sync_all_limit_wakes(state);
        // Catalogs that waited while the provider updated are read now.
        let instances: Vec<_> = state
            .same_provider_instances(kind)
            .map(str::to_owned)
            .collect();
        for instance in instances {
            self.recheck_command_catalogs(state, &instance);
        }
        let queued: Vec<_> = state
            .sessions
            .values()
            .filter(|session| {
                session.summary.provider == kind && !session.summary.queue.entries.is_empty()
            })
            .map(|session| session.summary.id.clone())
            .collect();
        for session in queued {
            self.schedule_queue(state, session);
        }
    }

    /// An update task that panicked must not leave its provider updating for the
    /// rest of the run: its Updating results become Failed and checks run again.
    fn recover_stopped_update(weak: &Weak<Inner>, kind: &str) {
        let Some(inner) = weak.upgrade() else { return };
        let engine = Engine(inner);
        // A panic under the state lock leaves the engine failed; nothing to settle.
        let Ok(mut state) = engine.0.lock_state() else {
            return;
        };
        state.maintenance.verifying.remove(kind);
        state.maintenance.active.remove(kind);
        let instances: Vec<_> = state
            .same_provider_instances(kind)
            .map(str::to_owned)
            .collect();
        for instance in &instances {
            let fallback = state
                .maintenance
                .installations
                .get(instance)
                .map(|install| install.target.command());
            if let Some(notice) = state
                .maintenance
                .notices
                .get_mut(instance)
                .map(|notice| &mut notice.entry)
                .filter(|notice| notice.state == ProviderUpdateState::Updating)
            {
                notice.state = ProviderUpdateState::Failed;
                notice.output = Some(STOPPED_MESSAGE.into());
                notice.fallback_command = fallback;
            }
            if !state.closing
                && let Some(adapter) = state.providers.adapter(instance)
            {
                adapter.refresh_installation();
                engine.start_unchecked_instance(&mut state, instance.clone());
            }
        }
        engine.settle_provider_update(&mut state, kind);
    }

    /// Whether accepted installer work is still running. Quit waits for it
    /// (provider-checks spec), so a host shutdown limit must not cut it off.
    pub fn installer_running(&self) -> bool {
        let state = self
            .0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.maintenance.jobs.iter().any(|job| !*job.borrow())
    }

    pub(super) fn cancel_update_probes(&self, state: &mut State) -> Vec<JoinHandle<()>> {
        // Quit aborts provider checks without publishing a completion event.
        // Wake verification only. A running installer still owns its job.
        state.maintenance.cancel_verification.send_replace(());
        state.maintenance.refreshing = None;
        let mut jobs = std::mem::take(&mut state.maintenance.finishing_probes);
        jobs.extend(
            state
                .maintenance
                .probing
                .drain()
                .map(|(_, probe)| probe.handle),
        );
        jobs.extend(state.maintenance.poll.take());
        for job in &jobs {
            job.abort();
        }
        jobs
    }
}

/// Why an update's next process may no longer begin: the app is closing, or
/// a refused write means its owned runtime could not be recorded safely.
pub(super) fn update_start_refusal(state: &State) -> Option<&'static str> {
    if state.closing {
        Some(CLOSING_MESSAGE)
    } else if Engine::storage_failed(state) {
        Some(STORAGE_MESSAGE)
    } else {
        None
    }
}

/// Exit between update steps. The registry also guards runtime registration
/// and authorizes the launcher, since either can happen after this check.
fn update_may_start(weak: &Weak<Inner>) -> Result<(), String> {
    let inner = weak.upgrade().ok_or(CLOSING_MESSAGE)?;
    match update_start_refusal(&*inner.lock_state()?) {
        Some(refusal) => Err(refusal.into()),
        None => Ok(()),
    }
}

struct LaunchWaiter<'a>(&'a std::sync::atomic::AtomicUsize);
impl Drop for LaunchWaiter<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

async fn timeout_launches(weak: &Weak<Inner>, kind: &str) -> Result<(), String> {
    tokio::time::timeout(LAUNCH_GRACE, async {
        loop {
            update_may_start(weak)?;
            let inner = weak.upgrade().ok_or(CLOSING_MESSAGE)?;
            inner
                .maintenance_launch_waiters
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            let _waiter = LaunchWaiter(&inner.maintenance_launch_waiters);
            // Register before reading readiness, so no change in between is lost.
            let notified = inner.maintenance_launch.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let ready = {
                let state = inner.lock_state()?;
                if let Some(refusal) = update_start_refusal(&state) {
                    return Err(refusal.to_owned());
                }
                state.installer_turns_ready(kind)
            };
            if ready {
                return Ok(());
            }
            notified.await;
        }
    })
    .await
    .map_err(|_| "A running turn is still starting. Retry when it is ready.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::Setting;
    use bytebite_code_provider::RuntimeGeneration;

    #[tokio::test(start_paused = true)]
    async fn sleep_expires_the_focus_floor_even_when_monotonic_time_stops() {
        let mut maintenance = Maintenance::default();
        assert!(maintenance.begin_focus_check());
        assert!(!maintenance.begin_focus_check());
        maintenance.last_focus_check.as_mut().unwrap().1 -= Duration::from_secs(3600);
        assert!(maintenance.begin_focus_check());
    }

    fn test_engine() -> (tempfile::TempDir, Engine) {
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(
            root.path().to_path_buf(),
            Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
                root.path().join("unused"),
            )),
        );
        (root, engine)
    }

    #[tokio::test]
    async fn disabling_checks_keeps_the_verified_executable_as_the_local_baseline() {
        let (_root, engine) = test_engine();
        let checked = CheckedExecutable {
            generation: Some(7),
            path: "/bin/codex".into(),
            launcher: None,
            canonical: None,
            file: None,
        };
        let mut state = engine.0.lock_state().unwrap();
        state.settings.insert(
            CHECKS_SETTING.into(),
            Setting {
                key: CHECKS_SETTING.into(),
                value: false.into(),
            },
        );
        state.maintenance.probes.insert(
            "default".into(),
            ProbeStamp {
                checked: checked.clone(),
                refresh_at: tokio::time::Instant::now() + FOUND_TTL,
                refresh_wall: SystemTime::now() + FOUND_TTL,
                retry: None,
            },
        );
        engine.update_checks_changed(&mut state);
        assert!(state.maintenance.probes.is_empty());
        assert!(
            state.maintenance.watched_executables.get("default") == Some(&checked),
            "the last verified executable must remain the comparison baseline"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn timeout_launches_wakes_when_the_turn_starts_without_polling() {
        let (_root, engine) = test_engine();
        let summary: bytebite_code_contracts::SessionSummary =
            serde_json::from_value(serde_json::json!({
                "id": "session",
                "title": "test",
                "workspace": "/tmp",
                "provider": "Codex",
                "providerInstance": "default",
                "createdAtMs": 0.0,
                "lastActivityAtMs": 0.0,
                "latestTurnStatus": "working",
                "latestModelSelection": {"provider": "Codex", "model": "model"},
                "pendingRequests": 0
            }))
            .unwrap();
        {
            let mut state = engine.0.lock_state().unwrap();
            state.sessions.insert(
                "session".into(),
                crate::session_state::SessionState::new(summary),
            );
            state.live_mut("session").runtime = Some(crate::Runtime {
                generation: RuntimeGeneration::next(),
                shutdown: None,
                task: None,
                check_generation: 0,
                provider_instance: "default".into(),
                turn: Some(crate::RuntimeTurn {
                    offered_results: Default::default(),
                    deferred_child_messages: Default::default(),
                    controls: tokio::sync::mpsc::unbounded_channel().0,
                    id: "turn".into(),
                    native_boundary: None,
                    final_usage: None,
                    confirmed_work: false,
                    started: false,
                }),
                attachment: None,
            });
        }
        let weak = Arc::downgrade(&engine.0);
        let handle = tokio::spawn(async move { timeout_launches(&weak, "Codex").await });
        for _ in 0..100 {
            if engine
                .0
                .maintenance_launch_waiters
                .load(std::sync::atomic::Ordering::Acquire)
                > 0
            {
                break;
            }
            tokio::task::yield_now().await;
        }
        for _ in 0..5 {
            tokio::task::yield_now().await;
        }
        assert!(!handle.is_finished());
        // The first event of this Turn publishes nothing.
        engine.ingest_turn_event(
            "session",
            "turn",
            None,
            bytebite_code_provider::protocol::ProviderEvent::NativeBoundary {
                reference: "boundary".into(),
            },
            false,
            None,
            &mut None,
        );
        let result = tokio::time::timeout(Duration::from_millis(10), handle)
            .await
            .expect("timeout_launches woke on the turn start instead of polling")
            .unwrap();
        assert!(result.is_ok(), "{result:?}");
    }
}
