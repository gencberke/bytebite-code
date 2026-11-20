use super::*;
use sphyrna_provider::{
    compatibility::stable_release,
    maintenance::{FOUND_TTL, MISSING_TTL, ProviderInstallation},
};
use std::time::Duration;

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

struct ProbeStamp {
    checked: CheckedExecutable,
    refresh_at: tokio::time::Instant,
}

impl ProbeStamp {
    fn new(checked: CheckedExecutable, found: bool) -> Self {
        Self {
            checked,
            refresh_at: tokio::time::Instant::now() + if found { FOUND_TTL } else { MISSING_TTL },
        }
    }

    fn covers(&self, checked: &CheckedExecutable) -> bool {
        self.checked == *checked && self.refresh_at > tokio::time::Instant::now()
    }
}

#[derive(Default)]
pub(super) struct Maintenance {
    installations: BTreeMap<String, Installation>,
    notices: BTreeMap<String, ProviderUpdate>,
    dismissed: HashMap<String, String>,
    probing: HashMap<String, JoinHandle<()>>,
    probes: HashMap<String, ProbeStamp>,
    finishing_probes: Vec<JoinHandle<()>>,
    pub(super) poll: Option<JoinHandle<()>>,
    active: HashSet<String>,
    verifying: HashSet<String>,
    revisions: HashMap<String, u64>,
    pub(super) jobs: Vec<watch::Receiver<bool>>,
    published: Option<ProviderUpdates>,
}

pub(super) struct UpdateTarget {
    instance: String,
    kind: String,
    installed: Installation,
    latest: String,
    instances: Vec<String>,
}

struct Completion(watch::Sender<bool>);
impl Drop for Completion {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

impl State {
    pub(super) fn update_checks_enabled(&self) -> bool {
        self.settings
            .get(CHECKS_SETTING)
            .and_then(|setting| setting.value.as_bool())
            .unwrap_or(true)
    }

    pub(super) fn provider_is_updating(&self, instance: &str) -> bool {
        self.provider_checks
            .get(instance)
            .is_some_and(|check| self.maintenance.active.contains(&check.provider))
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
            if let Some(other) = self.maintenance.installations.get(instance) {
                other.target.can_update() && other.target.identity() == identity
            } else {
                self.provider_checks[instance].availability.is_none()
            }
        })
    }

    pub(super) fn remember_provider_updates(&mut self) {
        self.maintenance.published = Some(self.provider_updates());
    }

    pub(super) fn provider_updates(&self) -> ProviderUpdates {
        let mut entries = Vec::new();
        let mut manual_commands = Vec::new();
        let checks_enabled = self.update_checks_enabled();
        for (instance, check) in &self.provider_checks {
            if let Some(notice) = self.maintenance.notices.get(instance)
                && (checks_enabled || notice.state != ProviderUpdateState::Available)
            {
                entries.push(notice.clone());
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
            if self
                .maintenance
                .dismissed
                .get(instance)
                .is_some_and(|version| version == latest)
                || !behind(&installed.current, latest)
            {
                continue;
            }
            entries.push(ProviderUpdate {
                provider_instance: instance.clone(),
                state: ProviderUpdateState::Available,
                current_version: display_version(&installed.current),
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
            manual_commands: (!manual_commands.is_empty()).then_some(manual_commands),
        }
    }

    fn installer_turns_ready(&self, kind: &str) -> bool {
        self.runtimes.iter().all(|(session, runtime)| {
            runtime.started
                || self
                    .sessions
                    .get(session)
                    .is_none_or(|state| state.summary.provider != kind)
        })
    }
}

pub(super) fn update_wait_message() -> String {
    "This provider is updating. Wait for the update to finish and send again.".into()
}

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
                let mut state = engine.0.state.lock().unwrap();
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
            .filter(|check| check.availability.is_some())
            .map(|check| check.provider_instance.clone())
            .collect();
        for instance in installed {
            self.probe_installation(state, &instance);
        }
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
        let Some(checked) = state
            .provider_checks
            .get(instance)
            .and_then(|check| check.availability.as_ref())
        else {
            if !state.maintenance.notices.contains_key(instance) {
                self.forget_installation(state, instance);
            }
            return;
        };
        let Some(provider) = state.providers.adapter(instance) else {
            return;
        };
        let version = checked.version.clone();
        let checked = CheckedExecutable::new(
            state.provider_check_generations.get(instance).copied(),
            &checked.executable,
        );
        let previous = state.maintenance.probes.get(instance);
        if previous.is_some_and(|stamp| stamp.covers(&checked)) {
            return;
        }
        let fresh = previous.is_some_and(|stamp| stamp.checked != checked);
        let instance = instance.to_owned();
        let key = instance.clone();
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), key.clone()));
        let job = tokio::spawn(async move {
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
            let mut state = engine.0.state.lock().unwrap();
            if state.closing
                || !state.update_checks_enabled()
                || state.provider_is_updating(&key)
                || state.provider_check_generations.get(&key).copied() != checked.generation
                || state
                    .provider_checks
                    .get(&key)
                    .and_then(|check| check.availability.as_ref())
                    .is_none_or(|checked| checked.version != version)
            {
                return;
            }
            let found = installed
                .as_ref()
                .is_some_and(|entry| entry.latest.is_some());
            state
                .maintenance
                .probes
                .insert(key.clone(), ProbeStamp::new(checked, found));
            if let Some(installation) = installed {
                if state.maintenance.notices.get(&key).is_some_and(|notice| {
                    installation
                        .latest
                        .as_deref()
                        .is_some_and(|latest| behind(&notice.latest_version, latest))
                }) {
                    state.maintenance.notices.remove(&key);
                }
                state.maintenance.installations.insert(key, installation);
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
        let installation_removed = state.maintenance.installations.remove(instance).is_some();
        let notice_removed = state.maintenance.notices.remove(instance).is_some();
        state.maintenance.dismissed.remove(instance);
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

    pub(super) fn dismiss_provider_update(&self, state: &mut State, instance: &str) {
        if let Some(notice) = state.maintenance.notices.remove(instance) {
            state
                .maintenance
                .dismissed
                .insert(instance.into(), notice.latest_version);
            self.publish_provider_updates(state);
        }
    }

    pub(super) fn can_dismiss_provider_update(&self, state: &State, instance: &str) -> bool {
        state
            .maintenance
            .notices
            .get(instance)
            .is_some_and(|notice| {
                matches!(
                    notice.state,
                    ProviderUpdateState::Failed | ProviderUpdateState::Outdated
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
            let kind = &state.provider_checks[&entry.provider_instance].provider;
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
            *state
                .maintenance
                .revisions
                .entry(target.kind.clone())
                .or_default() += 1;
            for instance in &target.instances {
                state.cancel_provider_check(instance);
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
                        current_version: display_version(&current),
                        latest_version: target.latest.clone(),
                        output: None,
                        manual_command: None,
                        fallback_command: None,
                    },
                );
                state.maintenance.dismissed.remove(instance);
            }
            let weak = Arc::downgrade(&self.0);
            let (completion, receiver) = watch::channel(false);
            state.maintenance.jobs.push(receiver);
            tokio::spawn(async move {
                let _completion = Completion(completion);
                Self::run_provider_update(weak, provider, target).await;
            });
        }
        self.publish_provider_updates(state);
    }

    async fn run_provider_update(
        weak: Weak<Inner>,
        provider: Arc<dyn Provider>,
        target: UpdateTarget,
    ) {
        let mut latest = target.latest.clone();
        let registry: Arc<dyn RuntimeRegistry> = Arc::new(StoreRuntimeRegistry::new(
            weak.clone(),
            target.instance.clone(),
        ));
        let kind = target.kind.clone();
        let reported_instances = target.instances.clone();
        let mut report = |output: String| {
            let Some(inner) = weak.upgrade() else { return };
            let engine = Engine(inner);
            let mut state = engine.0.state.lock().unwrap();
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
            report("Checking the latest version…".to_owned());
            let current = provider.installation(registry.clone()).await.ok_or(
                "The provider installation changed. Check again and retry."
            )?;
            if !current.can_update() || current.identity() != target.installed.target.identity() {
                return Err("The provider installation changed. Check again and retry.".into());
            }
            let fresh = current.latest(true, registry.clone()).await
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
            ).await?.ok_or("The installed version could not be verified. Check again and retry.")?;
            if !behind(&installed.version, &latest) && release(&installed.version).is_some() {
                return Ok(());
            }
            report(format!("Running {}…", current.command()));
            current.update(registry, &mut report).await
        }.await;

        let Some(inner) = weak.upgrade() else { return };
        let engine = Engine(inner);
        let mut events = engine.0.updates.subscribe();
        let verification_instances = {
            let mut state = engine.0.state.lock().unwrap();
            state.maintenance.verifying.insert(target.kind.clone());
            let instances: Vec<_> = state
                .same_provider_instances(&target.kind)
                .map(str::to_owned)
                .collect();
            if !state.closing {
                for instance in &instances {
                    if let Some(adapter) = state.providers.adapter(instance) {
                        adapter.refresh_installation();
                        engine.start_unchecked_instance(&mut state, instance.clone());
                    }
                }
            }
            instances
        };

        let _ = tokio::time::timeout(VERIFY_TIMEOUT, async {
            loop {
                {
                    let state = engine.0.state.lock().unwrap();
                    if state.closing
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
                if matches!(
                    events.recv().await,
                    Err(broadcast::error::RecvError::Closed)
                ) {
                    break;
                }
            }
        })
        .await;

        let mut state = engine.0.state.lock().unwrap();
        state.maintenance.verifying.remove(&target.kind);
        state.maintenance.active.remove(&target.kind);
        for instance in target.instances {
            let Some(check) = state.provider_checks.get(&instance) else {
                continue;
            };
            let original = state.maintenance.installations.get(&instance);
            let current = check
                .availability
                .as_ref()
                .map(|value| value.version.clone());
            let fallback = target.installed.target.command();
            let outcome = match (&run, current.as_deref()) {
                (Err(_), _) => ProviderUpdateState::Failed,
                (Ok(()), Some(current))
                    if release(current).is_some() && !behind(current, &latest) =>
                {
                    ProviderUpdateState::Updated
                }
                (Ok(()), _) => ProviderUpdateState::Outdated,
            };
            let output = run.as_ref().err().cloned().or_else(|| {
                (outcome == ProviderUpdateState::Outdated && current.is_none()).then(|| {
                    "The installer finished, but the installed version could not be verified."
                        .into()
                })
            });
            let current = current
                .or_else(|| original.map(|value| value.current.clone()))
                .unwrap_or_else(|| target.installed.current.clone());
            if let Some(install) = state.maintenance.installations.get_mut(&instance) {
                install.current = current.clone();
                install.latest = Some(latest.clone());
            }
            state.maintenance.notices.insert(
                instance.clone(),
                ProviderUpdate {
                    provider_instance: instance,
                    state: outcome,
                    current_version: display_version(&current),
                    latest_version: latest.clone(),
                    output,
                    manual_command: None,
                    fallback_command: (outcome != ProviderUpdateState::Updated).then_some(fallback),
                },
            );
        }
        engine.publish_provider_updates(&mut state);
        engine.restart_setting_changed(&mut state);
        let queued: Vec<_> = state
            .sessions
            .values()
            .filter(|session| {
                session.summary.provider == target.kind && !session.summary.queue.entries.is_empty()
            })
            .map(|session| session.summary.id.clone())
            .collect();
        for session in queued {
            engine.schedule_queue(&mut state, session);
        }
    }

    pub(super) fn cancel_update_probes(&self, state: &mut State) -> Vec<JoinHandle<()>> {
        let mut jobs = std::mem::take(&mut state.maintenance.finishing_probes);
        jobs.extend(state.maintenance.probing.drain().map(|(_, job)| job));
        jobs.extend(state.maintenance.poll.take());
        for job in &jobs {
            job.abort();
        }
        jobs
    }
}

async fn timeout_launches(weak: &Weak<Inner>, kind: &str) -> Result<(), String> {
    tokio::time::timeout(LAUNCH_GRACE, async {
        loop {
            let Some(inner) = weak.upgrade() else { break };
            let ready = {
                let state = inner.state.lock().unwrap();
                state.closing || state.installer_turns_ready(kind)
            };
            if ready {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .map_err(|_| "A running Turn is still starting. Retry when it is ready.".into())
}
