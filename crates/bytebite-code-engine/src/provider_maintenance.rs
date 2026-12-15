use super::{Engine, Inner, State, StoreRuntimeRegistry};
use bytebite_code_contracts::{
    EngineEvent, EngineUpdate, EntityUpdate, ProviderCompatibility, ProviderManualUpdate,
    ProviderUpdate, ProviderUpdateState, ProviderUpdates,
};
use bytebite_code_provider::{Provider, RuntimeRegistry};
use bytebite_code_provider::{
    compatibility::stable_release,
    maintenance::{FOUND_TTL, MISSING_TTL, ProviderInstallation},
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

pub(super) const CHECKS_SETTING: &str = "providers.checkForUpdates";
const POLL_INTERVAL: Duration = Duration::from_secs(60);
const LAUNCH_GRACE: Duration = Duration::from_secs(45);
const VERIFY_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone)]
struct Installation {
    target: Arc<dyn ProviderInstallation>,
    current: String,
    latest: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct CheckedExecutable {
    generation: Option<u64>,
    path: String,
    canonical: Option<PathBuf>,
}

impl CheckedExecutable {
    fn new(generation: Option<u64>, path: &str) -> Self {
        Self {
            generation,
            path: path.to_owned(),
            canonical: std::fs::canonicalize(path).ok(),
        }
    }
}

#[derive(Clone)]
struct ProbeStamp {
    checked: CheckedExecutable,
    refresh_at: tokio::time::Instant,
    retry: Option<Duration>,
}

impl ProbeStamp {
    fn new(checked: CheckedExecutable, previous: Option<&Self>, retry_needed: bool) -> Self {
        // A transient outage gets one quick retry. Persistent failures back off
        // until the same hourly interval as successful lookups.
        let retry = retry_needed.then(|| {
            previous
                .filter(|stamp| stamp.checked == checked)
                .and_then(|stamp| stamp.retry)
                .map_or(MISSING_TTL, |delay| (delay * 2).min(FOUND_TTL))
        });
        Self {
            checked,
            refresh_at: tokio::time::Instant::now() + retry.unwrap_or(FOUND_TTL),
            retry,
        }
    }

    fn covers(&self, checked: &CheckedExecutable) -> bool {
        self.checked == *checked && self.refresh_at > tokio::time::Instant::now()
    }
}

#[derive(Default)]
pub(super) struct Maintenance {
    installations: BTreeMap<String, Installation>,
    // The CLI can still update when account inspection failed at sign-in.
    pub(super) signed_out_versions: HashMap<String, String>,
    notices: BTreeMap<String, ProviderUpdate>,
    probing: HashMap<String, JoinHandle<()>>,
    probes: HashMap<String, ProbeStamp>,
    finishing_probes: Vec<JoinHandle<()>>,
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

pub(super) struct UpdateTarget {
    instance: String,
    kind: String,
    installed: Installation,
    latest: String,
    instances: Vec<String>,
}

impl UpdateTarget {
    /// The scan can be stale for any profile sharing this installer.
    async fn verify_installations(
        &self,
        weak: &Weak<Inner>,
    ) -> Result<Arc<dyn ProviderInstallation>, String> {
        const CHANGED: &str = "The provider installation changed. Check again and retry.";
        let identity = self.installed.target.identity();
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
            if !current.can_update() || current.identity() != identity {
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
    fn installed_version(&self, instance: &str) -> Option<&str> {
        let check = self.provider_checks.get(instance)?;
        if let Some(available) = &check.availability {
            return Some(&available.version);
        }
        if check
            .error
            .as_deref()
            .is_some_and(bytebite_code_provider::sign_in::reports_signed_out)
        {
            return self
                .maintenance
                .signed_out_versions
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
        self.maintenance.active.contains(match driver {
            ProviderDriver::Codex => "Codex",
            ProviderDriver::Claude => "Claude",
        })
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

    pub(super) fn provider_updates(&self) -> ProviderUpdates {
        let mut entries = Vec::new();
        let mut manual_commands = Vec::new();
        let checks_enabled = self.update_checks_enabled();
        for (instance, check) in &self.provider_checks {
            if let Some(notice) = self.maintenance.notices.get(instance)
                && self.notice_applies(instance, notice)
                && (checks_enabled || notice.state != ProviderUpdateState::Available)
            {
                let mut entry = notice.clone();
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
            if !checks_enabled {
                continue;
            }
            let Some(installed) = self.maintenance.installations.get(instance) else {
                continue;
            };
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
                let Ok(mut state) = engine.0.lock_state() else {
                    break;
                };
                if state.closing {
                    break;
                }
                engine.probe_installed_providers(&mut state);
            }
        }));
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
    pub(super) fn reconcile_update_notice(&self, state: &mut State, instance: &str, version: &str) {
        if state.provider_is_updating(instance) {
            return;
        }
        let Some(current) = release(version) else {
            return;
        };
        let Some(notice) = state
            .maintenance
            .notices
            .get_mut(instance)
            .filter(|notice| {
                matches!(
                    notice.state,
                    ProviderUpdateState::Failed | ProviderUpdateState::Outdated
                )
            })
        else {
            return;
        };
        if let Some(installation) = state.maintenance.installations.get_mut(instance) {
            installation.current = version.to_owned();
        }
        if release(&notice.latest_version).is_some_and(|latest| current >= latest) {
            state.maintenance.notices.remove(instance);
        } else {
            notice.current_version = Some(display_version(version));
        }
        self.publish_provider_updates(state);
    }

    pub(super) fn probe_installation(&self, state: &mut State, instance: &str) {
        if state.closing
            || Self::storage_failed(state)
            || !state.update_checks_enabled()
            || state.provider_is_updating(instance)
            || state
                .maintenance
                .probing
                .get(instance)
                .is_some_and(|job| !job.is_finished())
        {
            return;
        }
        let Some(version) = state.installed_version(instance).map(str::to_owned) else {
            if !state.maintenance.notices.contains_key(instance) {
                self.forget_installation(state, instance);
            }
            return;
        };
        let Some(provider) = state.providers.adapter(instance) else {
            return;
        };
        let generation = state.provider_check_generations.get(instance).copied();
        let executable = state.provider_checks[instance]
            .availability
            .as_ref()
            .map(|checked| checked.executable.clone())
            .unwrap_or_default();
        let previous = state.maintenance.probes.get(instance).cloned();
        let instance = instance.to_owned();
        let key = instance.clone();
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), key.clone()));
        let job = tokio::spawn(async move {
            // Resolving the executable reads the disk: off the engine lock.
            let Ok(checked) = tokio::task::spawn_blocking(move || {
                CheckedExecutable::new(generation, &executable)
            })
            .await
            else {
                return;
            };
            if previous
                .as_ref()
                .is_some_and(|stamp| stamp.covers(&checked))
            {
                return;
            }
            let fresh = previous.is_some_and(|stamp| stamp.checked != checked);
            let installed = match provider.installation(registry.clone()).await {
                Some(target) => {
                    let latest = target.latest(fresh, registry).await;
                    Some(Installation {
                        target,
                        current: version.clone(),
                        latest,
                    })
                }
                None => None,
            };
            let Some(inner) = weak.upgrade() else { return };
            let engine = Engine(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if state.closing
                || !state.update_checks_enabled()
                || state.provider_is_updating(&key)
                || state.provider_check_generations.get(&key).copied() != checked.generation
                || state.installed_version(&key) != Some(version.as_str())
            {
                return;
            }
            let found = installed
                .as_ref()
                .is_some_and(|entry| entry.latest.is_some());
            let retry_needed = !found
                && installed
                    .as_ref()
                    .is_none_or(|entry| entry.target.can_update());
            let probes = &mut state.maintenance.probes;
            let stamp = ProbeStamp::new(checked, probes.get(&key), retry_needed);
            probes.insert(key.clone(), stamp);
            if let Some(installation) = installed {
                state
                    .maintenance
                    .installations
                    .insert(key.clone(), installation);
                // A result that no longer applies stays gone even if the version changes back.
                if state
                    .maintenance
                    .notices
                    .get(&key)
                    .is_some_and(|notice| !state.notice_applies(&key, notice))
                {
                    state.maintenance.notices.remove(&key);
                }
            } else {
                state.maintenance.installations.remove(&key);
            }
            engine.publish_provider_updates(&mut state);
        });
        state.maintenance.probing.insert(instance, job);
    }

    pub(super) fn forget_installation(&self, state: &mut State, instance: &str) {
        if let Some(probe) = state.maintenance.probing.remove(instance) {
            probe.abort();
            state
                .maintenance
                .finishing_probes
                .retain(|job| !job.is_finished());
            state.maintenance.finishing_probes.push(probe);
        }
        state.maintenance.probes.remove(instance);
        state.maintenance.signed_out_versions.remove(instance);
        let installation_removed = state.maintenance.installations.remove(instance).is_some();
        let notice_removed = state.maintenance.notices.remove(instance).is_some();
        if installation_removed || notice_removed {
            self.publish_provider_updates(state);
        }
    }

    pub(super) fn update_checks_changed(&self, state: &mut State) {
        if state.update_checks_enabled() {
            self.probe_installed_providers(state);
        } else {
            for job in state.maintenance.probing.drain().map(|(_, job)| job) {
                job.abort();
                state.maintenance.finishing_probes.push(job);
            }
            state.maintenance.probes.clear();
        }
        self.publish_provider_updates(state);
    }

    /// Dismissing removes only the result; an available release stays offered.
    pub(super) fn dismiss_provider_update(&self, state: &mut State, instance: &str) {
        if state.maintenance.notices.remove(instance).is_some() {
            self.publish_provider_updates(state);
        }
    }

    pub(super) fn can_dismiss_provider_update(&self, state: &State, instance: &str) -> bool {
        state.provider_updates().entries.iter().any(|entry| {
            entry.provider_instance == instance
                && matches!(
                    entry.state,
                    ProviderUpdateState::Updated
                        | ProviderUpdateState::Failed
                        | ProviderUpdateState::Outdated
                )
        })
    }

    pub(super) fn select_updates(
        &self,
        state: &State,
        instance: Option<&str>,
    ) -> Vec<UpdateTarget> {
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
            let Some(installed) = state
                .maintenance
                .installations
                .get(&entry.provider_instance)
            else {
                continue;
            };
            if state.maintenance.active.contains(kind)
                || !state.group_can_update(kind, installed.target.as_ref())
                || !kinds.insert(kind.clone())
            {
                continue;
            }
            targets.push(UpdateTarget {
                instances: state
                    .same_provider_instances(kind)
                    .map(str::to_owned)
                    .collect(),
                instance: entry.provider_instance,
                kind: kind.clone(),
                installed: installed.clone(),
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
            for session in state
                .sessions
                .values()
                .filter(|session| target.instances.contains(&session.detail.provider_instance))
            {
                Self::cancel_queued_admissions(state, &session.summary.id, None);
            }
            for instance in &target.instances {
                self.stop_check_for_update(state, instance);
                let current = state
                    .maintenance
                    .installations
                    .get(instance)
                    .map(|installation| installation.current.clone())
                    .unwrap_or_else(|| target.installed.current.clone());
                state.maintenance.notices.insert(
                    instance.clone(),
                    ProviderUpdate {
                        provider_instance: instance.clone(),
                        state: ProviderUpdateState::Updating,
                        current_version: Some(display_version(&current)),
                        latest_version: target.latest.clone(),
                        output: None,
                        manual_command: None,
                        fallback_command: None,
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
                let fallback = target.installed.target.command();
                let run = tokio::spawn(Self::run_provider_update(
                    weak.clone(),
                    provider,
                    target,
                    installs,
                ));
                // Recover here, after the unwind: a guard must not lock while unwinding.
                if run.await.is_err() {
                    Self::recover_stopped_update(&weak, &kind, fallback);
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
            for notice in state.maintenance.notices.values_mut() {
                if notice.state == ProviderUpdateState::Updating
                    && reported_instances.contains(&notice.provider_instance)
                {
                    notice.output = Some(output.clone());
                }
            }
            engine.publish_provider_updates(&mut state);
        };
        let run = async {
            update_may_start(&weak)?;
            report("Checking the latest version…".to_owned());
            let current = target.verify_installations(&weak).await?;
            update_may_start(&weak)?;
            let fresh = current.latest(true, registry.clone()).await;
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
            let current = target.verify_installations(&weak).await?;
            update_may_start(&weak)?;
            report(format!("Running {}…", current.command()));
            current.update(registry, &mut report).await
        }.await;

        let Some(inner) = weak.upgrade() else { return };
        let engine = Engine(inner);
        let mut events = engine.0.updates.subscribe();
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
                    event = events.recv() => {
                        if matches!(event, Err(broadcast::error::RecvError::Closed)) {
                            break;
                        }
                    }
                }
            }
        })
        .await;

        let Ok(mut state) = engine.0.lock_state() else {
            return;
        };
        state.maintenance.verifying.remove(&target.kind);
        state.maintenance.active.remove(&target.kind);
        for instance in target.instances {
            if !state.provider_checks.contains_key(&instance) {
                continue;
            }
            let current = state
                .installed_version(&instance)
                .filter(|version| {
                    verification_instances.contains(&instance) && release(version).is_some()
                })
                .map(str::to_owned);
            let fallback = target.installed.target.command();
            let outcome = match (&run, current.as_deref()) {
                (Err(_), _) => ProviderUpdateState::Failed,
                (Ok(_), Some(current)) if !behind(current, &latest) => ProviderUpdateState::Updated,
                (Ok(_), _) => ProviderUpdateState::Outdated,
            };
            let output = match &run {
                Err(error) => Some(error.clone()),
                Ok(note) => note.clone(),
            };
            if let Some(install) = state.maintenance.installations.get_mut(&instance) {
                if let Some(version) = &current {
                    install.current.clone_from(version);
                }
                install.latest = Some(latest.clone());
            }
            state.maintenance.notices.insert(
                instance.clone(),
                ProviderUpdate {
                    provider_instance: instance,
                    state: outcome,
                    current_version: current.as_deref().map(display_version),
                    latest_version: latest.clone(),
                    output,
                    manual_command: None,
                    fallback_command: (outcome != ProviderUpdateState::Updated).then_some(fallback),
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
    fn recover_stopped_update(weak: &Weak<Inner>, kind: &str, fallback: String) {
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
            if let Some(notice) = state
                .maintenance
                .notices
                .get_mut(instance)
                .filter(|notice| notice.state == ProviderUpdateState::Updating)
            {
                notice.state = ProviderUpdateState::Failed;
                notice.output = Some(STOPPED_MESSAGE.into());
                notice.fallback_command = Some(fallback.clone());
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
        let mut jobs = std::mem::take(&mut state.maintenance.finishing_probes);
        jobs.extend(state.maintenance.probing.drain().map(|(_, job)| job));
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

async fn timeout_launches(weak: &Weak<Inner>, kind: &str) -> Result<(), String> {
    tokio::time::timeout(LAUNCH_GRACE, async {
        loop {
            update_may_start(weak)?;
            let ready = weak
                .upgrade()
                .ok_or(CLOSING_MESSAGE)?
                .lock_state()?
                .installer_turns_ready(kind);
            if ready {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .map_err(|_| "A running Turn is still starting. Retry when it is ready.".to_string())?
}
