//! Slash menu catalogs (GEN-75): the provider's own commands and Skills for one
//! provider instance and workspace folder, read from the running provider and
//! kept current by its own reports. Refresh rules follow T3 Code: a catalog older
//! than five minutes is read again when shown, a failed read waits ten seconds and
//! is tried at most three times within five minutes, and the earlier entries stay
//! while a read runs. Nothing is saved.
use super::{Engine, State, StoreRuntimeRegistry, now};
use bytebite_code_contracts::{
    CommandCatalog, CommandCatalogState, EngineUpdate, ProviderCommand, SkillSelection,
};
use bytebite_code_provider::{
    Provider, RuntimeGeneration, RuntimeRegistry,
    catalog_cancel::{CatalogCancel, CatalogStop},
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

const FRESH_FOR: Duration = Duration::from_secs(5 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(10);
const MAX_FAILED_READS: u32 = 3;
/// Catalogs kept per provider instance; the least recently shown goes first.
const MAX_FOLDERS: usize = 16;
/// Bounds on what a provider's list may put in the snapshot and the composer.
const MAX_ENTRIES: usize = 500;
const MAX_NAME_CHARS: usize = 200;
const MAX_TEXT_CHARS: usize = 1_000;
const MAX_PATH_CHARS: usize = 4_096;
const PROFILE_FOLDER_CHANGED: &str =
    "The provider configuration directory no longer exists or has changed";

type Key = (String, String);

struct Entry {
    catalog: CommandCatalog,
    read: Option<JoinHandle<()>>,
    /// Asks the running read to end early; it still cleans up what it started.
    stop: Option<CatalogStop>,
    /// The number of the read whose answer applies, from `CommandCatalogs`'
    /// counter, so a catalog dropped and made again never reuses one.
    read_generation: u64,
    /// When the current refresh period began; failures count within it.
    period_started: Option<Instant>,
    confirmed_at: Option<Instant>,
    retry_not_before: Option<Instant>,
    failed_reads: u32,
    last_shown: u64,
    /// The provider said its list changed while a read ran, so the read's
    /// answer may predate the change and is followed by another read.
    changed_during_read: bool,
}

impl Entry {
    fn new(instance: &str, workspace: &str) -> Self {
        Self {
            catalog: CommandCatalog {
                provider_instance: instance.to_owned(),
                workspace: workspace.to_owned(),
                state: CommandCatalogState::Loading,
                refreshing: false,
                checked_at_ms: None,
                entries: Vec::new(),
            },
            read: None,
            stop: None,
            read_generation: 0,
            period_started: None,
            confirmed_at: None,
            retry_not_before: None,
            failed_reads: 0,
            last_shown: 0,
            changed_during_read: false,
        }
    }

    fn reading(&self) -> bool {
        self.read.as_ref().is_some_and(|job| !job.is_finished())
    }
}

#[derive(Default)]
pub(super) struct CommandCatalogs {
    entries: HashMap<Key, Entry>,
    shown: u64,
    /// Read numbers, never reset: the latest read of each catalog has the
    /// number its entry holds.
    reads: u64,
    finishing: Vec<JoinHandle<()>>,
    /// The async runtime catalogs are read on, from where one was first kept:
    /// startup recovery settles on a plain thread and rechecks them through it.
    runtime: Option<tokio::runtime::Handle>,
}

impl CommandCatalogs {
    pub(super) fn snapshot(&self) -> Vec<CommandCatalog> {
        let mut catalogs: Vec<_> = self
            .entries
            .values()
            .map(|entry| entry.catalog.clone())
            .collect();
        catalogs.sort_by(|a, b| {
            (&a.provider_instance, &a.workspace).cmp(&(&b.provider_instance, &b.workspace))
        });
        catalogs
    }

    pub(super) fn get(&self, instance: &str, workspace: &str) -> Option<&CommandCatalog> {
        self.entries
            .get(&(instance.to_owned(), workspace.to_owned()))
            .map(|entry| &entry.catalog)
    }

    /// Sets the key's read aside, if any; true when one was still running. The
    /// read is asked to stop and ends early, but is not aborted: the provider
    /// process it started is cleaned up by the read itself, off the engine (and
    /// Antigravity's probe conversation is closed); its answer is ignored.
    /// Shutdown waits for these reads briefly, then aborts any still running.
    fn cancel(&mut self, key: &Key) -> bool {
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        self.reads += 1;
        entry.read_generation = self.reads;
        entry.changed_during_read = false;
        if let Some(stop) = entry.stop.take() {
            stop.stop();
        }
        let Some(job) = entry.read.take() else {
            return false;
        };
        let running = !job.is_finished();
        self.finishing.retain(|job| !job.is_finished());
        self.finishing.push(job);
        running
    }

    pub(super) fn stop(&mut self) {
        for key in self.entries.keys().cloned().collect::<Vec<_>>() {
            self.cancel(&key);
        }
    }

    pub(super) fn take_jobs(&mut self) -> Vec<JoinHandle<()>> {
        self.stop();
        std::mem::take(&mut self.finishing)
    }

    /// The runtime to read catalogs on, when the caller runs outside one.
    pub(super) fn runtime(&self) -> Option<tokio::runtime::Handle> {
        self.runtime.clone()
    }

    fn keep_runtime(&mut self) {
        if self.runtime.is_none() {
            self.runtime = tokio::runtime::Handle::try_current().ok();
        }
    }
}

/// Why a catalog cannot be read now, as its state.
enum Reader {
    Ready(Arc<dyn Provider>),
    Blocked(CommandCatalogState),
}

impl State {
    fn catalog_reader(&self, instance: &str) -> Reader {
        let Some(check) = self.provider_checks.get(instance) else {
            return Reader::Blocked(CommandCatalogState::Unavailable {
                reason: "Provider instance not found".into(),
            });
        };
        match &self.runtime_recovery_error {
            Some(super::RuntimeRecovery::Cleaning) => {
                return Reader::Blocked(CommandCatalogState::Loading);
            }
            Some(error) => {
                return Reader::Blocked(CommandCatalogState::Unavailable {
                    reason: error.to_string(),
                });
            }
            None => {}
        }
        let Some(provider) = self.providers.adapter(instance) else {
            return Reader::Blocked(CommandCatalogState::Unsupported);
        };
        if !provider.lists_commands() {
            return Reader::Blocked(CommandCatalogState::Unsupported);
        }
        if let Some(error) = &check.error {
            return Reader::Blocked(CommandCatalogState::Unavailable {
                reason: error.clone(),
            });
        }
        if let Some(refusal) = check
            .availability
            .as_ref()
            .and_then(|availability| availability.compatibility.refusal())
        {
            return Reader::Blocked(CommandCatalogState::Unavailable {
                reason: refusal.to_owned(),
            });
        }
        if check.checking || check.availability.is_none() || self.provider_is_updating(instance) {
            return Reader::Blocked(CommandCatalogState::Loading);
        }
        Reader::Ready(provider)
    }
}

impl Engine {
    fn publish_catalog(&self, state: &mut State, catalog: CommandCatalog) {
        self.publish_projection(state, EngineUpdate::CommandCatalogChanged { catalog });
    }

    /// A composer shows this instance and folder's catalog: read it when it is
    /// missing, stale or `force`d (Retry). A read, like the branch list, so
    /// opening the menu saves nothing; the catalog arrives as an update.
    pub fn read_command_catalog(
        &self,
        instance: String,
        workspace: String,
        force: bool,
    ) -> Result<(), String> {
        let mut state = self.0.lock_state()?;
        self.show_command_catalog(&mut state, instance, workspace, force)
    }

    fn show_command_catalog(
        &self,
        state: &mut State,
        instance: String,
        workspace: String,
        force: bool,
    ) -> Result<(), String> {
        if !state.provider_checks.contains_key(&instance) {
            return Err("Provider instance not found".into());
        }
        if workspace.trim().is_empty() {
            return Err("Choose a folder first".into());
        }
        // Nothing is kept or let go while the app closes or after storage failed.
        if state.closing {
            return Err("Application is shutting down".into());
        }
        if Self::storage_failed(state) {
            return Err("History is unavailable".into());
        }
        state.command_catalogs.keep_runtime();
        state.command_catalogs.shown += 1;
        let shown = state.command_catalogs.shown;
        let key = (instance.clone(), workspace.clone());
        let new = !state.command_catalogs.entries.contains_key(&key);
        let entry = state
            .command_catalogs
            .entries
            .entry(key.clone())
            .or_insert_with(|| Entry::new(&instance, &workspace));
        entry.last_shown = shown;
        // Read first, so the catalog just shown is never the one let go.
        self.start_catalog_read(state, &key, force, new);
        self.drop_least_recent(state, &instance);
        Ok(())
    }

    /// Keep at most `MAX_FOLDERS` catalogs for the instance, letting the least
    /// recently shown go first, its read stopped. Never let go: the catalog
    /// shown last (the one on screen) and one a queued message waits on, so
    /// the catalogs, and the reads running for them, stay bounded by the
    /// folders plus the waiting queues.
    fn drop_least_recent(&self, state: &mut State, instance: &str) {
        loop {
            let mut keys: Vec<_> = state
                .command_catalogs
                .entries
                .iter()
                .filter(|(key, _)| key.0 == instance)
                .map(|(key, entry)| (entry.last_shown, key.clone()))
                .collect();
            if keys.len() <= MAX_FOLDERS {
                return;
            }
            keys.sort();
            keys.pop();
            let Some(key) = keys
                .into_iter()
                .map(|(_, key)| key)
                .find(|key| Self::waiting_queues(state, key).is_empty())
            else {
                return;
            };
            self.remove_catalog(state, &key);
        }
    }

    fn remove_catalog(&self, state: &mut State, key: &Key) {
        state.command_catalogs.cancel(key);
        if state.command_catalogs.entries.remove(key).is_some() {
            self.publish_projection(
                state,
                EngineUpdate::CommandCatalogRemoved {
                    provider_instance: key.0.clone(),
                    workspace: key.1.clone(),
                },
            );
            // A queue head waiting on it reads it again or pauses.
            self.kick_queues_waiting_for(state, key);
        }
    }

    /// Start a read unless one runs, the catalog is fresh, or a failed read is
    /// cooling down. `force` (Retry) skips freshness and cooldown.
    fn start_catalog_read(&self, state: &mut State, key: &Key, force: bool, publish: bool) {
        // Nothing new starts while the app closes or after storage failed.
        if state.closing || Self::storage_failed(state) {
            return;
        }
        let reader = state.catalog_reader(&key.0);
        let instant = Instant::now();
        let Some(entry) = state.command_catalogs.entries.get_mut(key) else {
            return;
        };
        let provider = match reader {
            Reader::Blocked(blocked) => {
                let settled = !matches!(blocked, CommandCatalogState::Loading);
                // Briefly unreadable (a check or update runs), a listed catalog
                // stays listed: a queue head resolves in it instead of waiting
                // on a read that may never start.
                let blocked = if settled || entry.catalog.entries.is_empty() {
                    blocked
                } else {
                    entry.catalog.state.clone()
                };
                if entry.catalog.state != blocked || publish {
                    // A provider that cannot list keeps no stale entries.
                    if settled {
                        entry.catalog.entries.clear();
                    }
                    entry.catalog.state = blocked;
                    entry.catalog.refreshing = false;
                    let catalog = entry.catalog.clone();
                    self.publish_catalog(state, catalog);
                    // A queue waiting on this catalog now pauses with the reason.
                    if settled {
                        self.kick_queues_waiting_for(state, key);
                    }
                }
                return;
            }
            Reader::Ready(provider) => provider,
        };
        if entry.reading() {
            if publish {
                let catalog = entry.catalog.clone();
                self.publish_catalog(state, catalog);
            }
            return;
        }
        if entry
            .period_started
            .is_none_or(|started| instant.duration_since(started) >= FRESH_FOR)
        {
            entry.period_started = Some(instant);
            entry.failed_reads = 0;
            entry.retry_not_before = None;
        }
        let fresh = entry.catalog.state == CommandCatalogState::Ready
            && entry
                .confirmed_at
                .is_some_and(|at| instant.duration_since(at) < FRESH_FOR);
        let cooling = entry
            .retry_not_before
            .is_some_and(|not_before| instant < not_before)
            || entry.failed_reads >= MAX_FAILED_READS;
        if !force && (fresh || cooling) {
            if publish {
                let catalog = entry.catalog.clone();
                self.publish_catalog(state, catalog);
            }
            return;
        }
        state.command_catalogs.reads += 1;
        let generation = state.command_catalogs.reads;
        entry.read_generation = generation;
        if entry.catalog.entries.is_empty()
            && !matches!(entry.catalog.state, CommandCatalogState::Ready)
        {
            entry.catalog.state = CommandCatalogState::Loading;
        }
        entry.catalog.refreshing = true;
        let catalog = entry.catalog.clone();
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), key.0.clone()));
        let job_key = key.clone();
        let workspace = PathBuf::from(&key.1);
        let folder = state.providers.profile_folder(&key.0);
        let (stop, cancel) = CatalogCancel::new();
        let job = tokio::spawn(async move {
            // A changed profile folder reads nothing.
            let result = if folder.unchanged().await {
                provider
                    .read_command_catalog(workspace, Some(registry), cancel)
                    .await
            } else {
                Err(PROFILE_FOLDER_CHANGED.into())
            };
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if state.closing
                || state
                    .command_catalogs
                    .entries
                    .get(&job_key)
                    .is_none_or(|entry| entry.read_generation != generation)
            {
                return;
            }
            engine.settle_catalog_read(&mut state, &job_key, result);
        });
        if let Some(entry) = state.command_catalogs.entries.get_mut(key) {
            entry.read = Some(job);
            entry.stop = Some(stop);
        }
        self.publish_catalog(state, catalog);
    }

    fn settle_catalog_read(
        &self,
        state: &mut State,
        key: &Key,
        result: Result<Vec<ProviderCommand>, String>,
    ) {
        let Some(entry) = state.command_catalogs.entries.get_mut(key) else {
            return;
        };
        // This read is the running job; it is done once settled.
        entry.read = None;
        entry.stop = None;
        entry.catalog.refreshing = false;
        // The provider said its list changed while this read ran: its answer
        // may predate the change, so another read follows, and only that one
        // wakes the queues waiting on the catalog.
        let reread = std::mem::take(&mut entry.changed_during_read);
        match result {
            Ok(entries) => {
                entry.catalog.entries = sanitized(entries);
                entry.catalog.state = CommandCatalogState::Ready;
                entry.catalog.checked_at_ms = Some(now());
                entry.confirmed_at = Some(Instant::now());
                entry.failed_reads = 0;
                entry.retry_not_before = None;
            }
            Err(message) if message == PROFILE_FOLDER_CHANGED => {
                // The list belonged to the profile as it was; none applies now.
                entry.catalog.entries.clear();
                entry.catalog.state = CommandCatalogState::Unavailable { reason: message };
                entry.confirmed_at = None;
            }
            Err(message) => {
                entry.failed_reads += 1;
                entry.retry_not_before = Some(Instant::now() + RETRY_AFTER);
                // Earlier entries stay listed, and usable, without an error.
                if entry.catalog.entries.is_empty() {
                    entry.catalog.state = CommandCatalogState::Failed { message };
                } else {
                    entry.catalog.state = CommandCatalogState::Ready;
                }
            }
        }
        if reread {
            // Its answer may predate the change: the list stays refreshing
            // until the read that follows settles.
            entry.confirmed_at = None;
            entry.catalog.refreshing = true;
        }
        let catalog = entry.catalog.clone();
        self.publish_catalog(state, catalog);
        if reread {
            self.start_catalog_read(state, key, true, false);
        } else {
            self.kick_queues_waiting_for(state, key);
        }
        // Catalogs kept past the bound while their reads ran go now.
        self.drop_least_recent(state, &key.0);
    }

    /// A queued message with Skills waits for its catalog's first list.
    fn kick_queues_waiting_for(&self, state: &mut State, key: &Key) {
        for session_id in Self::waiting_queues(state, key) {
            self.schedule_queue(state, session_id);
        }
    }

    /// Sessions whose next queued message carries Skills of this catalog.
    fn waiting_queues(state: &State, key: &Key) -> Vec<String> {
        state
            .sessions
            .iter()
            .filter(|(_, session)| {
                session.summary.provider_instance == key.0
                    && session.summary.workspace == key.1
                    && !session.summary.queue.paused
                    && session
                        .summary
                        .queue
                        .entries
                        .first()
                        .is_some_and(|entry| entry.skills.is_some())
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Make sure a catalog exists and is being read, for a queued message
    /// whose Skills need it after a restart.
    pub(super) fn ensure_command_catalog(
        &self,
        state: &mut State,
        instance: &str,
        workspace: &str,
    ) {
        let _ = self.show_command_catalog(state, instance.into(), workspace.into(), false);
    }

    /// Resolve Skills in their catalog, starting its read when it has no list
    /// yet; `Loading` then means a read runs or waits on the provider check.
    pub(super) fn resolve_or_read_skills(
        &self,
        state: &mut State,
        instance: &str,
        workspace: &str,
        skills: &[SkillSelection],
    ) -> SkillResolution {
        match state.resolve_skills(instance, workspace, skills) {
            SkillResolution::Loading => {
                self.ensure_command_catalog(state, instance, workspace);
                state.resolve_skills(instance, workspace, skills)
            }
            resolution => resolution,
        }
    }

    /// The provider reported a new list (or that its list is stale) during a
    /// Turn of this instance and folder. A list is kept even when no menu has
    /// shown this folder yet, so the first `/` needs no read of its own.
    pub(super) fn apply_provider_commands(
        &self,
        state: &mut State,
        instance: &str,
        workspace: &str,
        entries: Option<Vec<ProviderCommand>>,
    ) {
        let key = (instance.to_owned(), workspace.to_owned());
        let Some(entries) = entries.map(sanitized) else {
            let Some(entry) = state.command_catalogs.entries.get_mut(&key) else {
                // Nothing keeps this folder's catalog; the next view reads it.
                return;
            };
            entry.confirmed_at = None;
            if entry.reading() {
                entry.changed_during_read = true;
                return;
            }
            // The provider's own word that its list changed reads it now, also
            // while a failed read would otherwise wait.
            self.start_catalog_read(state, &key, true, false);
            return;
        };
        if !state.provider_checks.contains_key(instance) {
            return;
        }
        let new = !state.command_catalogs.entries.contains_key(&key);
        state.command_catalogs.keep_runtime();
        state.command_catalogs.cancel(&key);
        // A folder a Turn works in counts as just shown, so keeping its list
        // never drops the list itself.
        state.command_catalogs.shown += 1;
        let shown = state.command_catalogs.shown;
        let entry = state
            .command_catalogs
            .entries
            .entry(key.clone())
            .or_insert_with(|| Entry::new(instance, workspace));
        if new {
            entry.last_shown = shown;
        }
        entry.confirmed_at = Some(Instant::now());
        if entry.catalog.state == CommandCatalogState::Ready && entry.catalog.entries == entries {
            if entry.catalog.refreshing {
                entry.catalog.refreshing = false;
                let catalog = entry.catalog.clone();
                self.publish_catalog(state, catalog);
            }
        } else {
            entry.catalog.entries = entries;
            entry.catalog.state = CommandCatalogState::Ready;
            entry.catalog.refreshing = false;
            entry.catalog.checked_at_ms = Some(now());
            let catalog = entry.catalog.clone();
            self.publish_catalog(state, catalog);
        }
        // An existing catalog whose read the list replaced may also be over the bound.
        self.drop_least_recent(state, instance);
        self.kick_queues_waiting_for(state, &key);
    }

    /// A Session's provider reported its list, during or after a Turn.
    pub(super) fn ingest_idle_commands(
        &self,
        session_id: &str,
        generation: Option<RuntimeGeneration>,
        entries: Option<Vec<ProviderCommand>>,
    ) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if state.closing || Self::storage_failed(&state) {
            return;
        }
        // Only the Session's current runtime speaks for its folder: one that was
        // replaced, or went stale when its profile changed, reports the list of
        // a launch that no longer applies.
        if let Some(generation) = generation
            && !state.runtime(session_id).is_some_and(|runtime| {
                runtime.generation == generation
                    && runtime
                        .attachment
                        .as_ref()
                        .is_none_or(|attachment| !attachment.stale)
            })
        {
            return;
        }
        let Some((instance, workspace)) = state.sessions.get(session_id).map(|session| {
            (
                session.summary.provider_instance.clone(),
                session.summary.workspace.clone(),
            )
        }) else {
            return;
        };
        self.apply_provider_commands(&mut state, &instance, &workspace, entries);
    }

    /// A provider check settled: every catalog of the instance is read again
    /// (or shows why it cannot be), keeping its entries meanwhile.
    pub(super) fn recheck_command_catalogs(&self, state: &mut State, instance: &str) {
        let keys: Vec<_> = state
            .command_catalogs
            .entries
            .keys()
            .filter(|key| key.0 == instance)
            .cloned()
            .collect();
        // A provider that cannot list now shows why at once, even over a list.
        let blocked = matches!(
            state.catalog_reader(instance),
            Reader::Blocked(ref blocked) if *blocked != CommandCatalogState::Loading
        );
        for key in keys {
            let reading = state.command_catalogs.cancel(&key);
            let Some(entry) = state.command_catalogs.entries.get_mut(&key) else {
                continue;
            };
            entry.confirmed_at = None;
            entry.period_started = None;
            // A listed catalog only goes stale: the next menu opening reads it, so a
            // check starts no extra provider process. One that could not list yet
            // may be on screen or awaited by a queue, so it is read now.
            if blocked || reading || entry.catalog.state != CommandCatalogState::Ready {
                self.start_catalog_read(state, &key, false, true);
            }
        }
    }

    /// Startup recovery settled, on its own plain thread: the catalogs that
    /// waited on it are rechecked inside the runtime they are read on, since a
    /// read or a queue it wakes is spawned there.
    pub(super) fn recheck_command_catalogs_after_recovery(&self, state: &mut State) {
        let Some(runtime) = state.command_catalogs.runtime() else {
            // No catalog was ever kept, so none waits.
            return;
        };
        let _inside = runtime.enter();
        self.recheck_all_command_catalogs(state);
    }

    /// Runtime recovery settled: catalogs that waited on it are read, or show why
    /// they cannot be.
    fn recheck_all_command_catalogs(&self, state: &mut State) {
        let mut instances: Vec<String> = state
            .command_catalogs
            .entries
            .keys()
            .map(|key| key.0.clone())
            .collect();
        instances.sort();
        instances.dedup();
        for instance in instances {
            self.recheck_command_catalogs(state, &instance);
        }
    }

    /// The instance was removed or its profile changed: its catalogs no longer apply.
    pub(super) fn forget_command_catalogs(&self, state: &mut State, instance: &str) {
        let keys: Vec<_> = state
            .command_catalogs
            .entries
            .keys()
            .filter(|key| key.0 == instance)
            .cloned()
            .collect();
        for key in keys {
            self.remove_catalog(state, &key);
        }
    }
}

/// A provider's list as the menu may hold it. A name is typed into the draft
/// and sent in prompts, so one with a control character (a line break would
/// add lines) or past its bound is left out, as is a Skill whose path is;
/// descriptions, hints and plugin names are cut to their bound.
fn sanitized(entries: Vec<ProviderCommand>) -> Vec<ProviderCommand> {
    fn usable(text: &str, max: usize) -> bool {
        !text.is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
    }
    fn cut(text: String) -> String {
        if text.chars().count() <= MAX_TEXT_CHARS {
            return text;
        }
        let mut short: String = text.chars().take(MAX_TEXT_CHARS - 1).collect();
        short.push('…');
        short
    }
    entries
        .into_iter()
        .filter(|entry| {
            usable(&entry.name, MAX_NAME_CHARS)
                && entry
                    .skill_path
                    .as_deref()
                    .is_none_or(|path| usable(path, MAX_PATH_CHARS))
        })
        .take(MAX_ENTRIES)
        .map(|entry| ProviderCommand {
            description: entry.description.map(cut),
            argument_hint: entry.argument_hint.map(cut),
            plugin: entry.plugin.map(cut),
            ..entry
        })
        .collect()
}

/// How a message's Skills stand against their catalog.
#[derive(Debug, PartialEq)]
pub(super) enum SkillResolution {
    Ready(Vec<SkillSelection>),
    /// The catalog has no list yet; a dispatch waits for it.
    Loading,
    Refused(String),
}

impl State {
    /// Resolve a message's Skills in its own instance and folder's catalog.
    pub(super) fn resolve_skills(
        &self,
        instance: &str,
        workspace: &str,
        skills: &[SkillSelection],
    ) -> SkillResolution {
        let Some(provider) = self
            .provider_checks
            .get(instance)
            .map(|check| check.provider.clone())
        else {
            // A removed instance has no catalog to wait for.
            return match skills.first() {
                None => SkillResolution::Ready(Vec::new()),
                Some(skill) => SkillResolution::Refused(format!(
                    "{} is no longer available: its provider was removed.",
                    skill.name
                )),
            };
        };
        resolve_skills(
            self.command_catalogs.get(instance, workspace),
            &provider,
            instance,
            workspace,
            skills,
        )
    }
}

/// Every Skill must still be listed in the catalog it was chosen from, under its
/// own name and path; the first one that is not is named in the refusal. A Skill
/// is never sent as text instead.
fn resolve_skills(
    catalog: Option<&CommandCatalog>,
    provider: &str,
    instance: &str,
    workspace: &str,
    skills: &[SkillSelection],
) -> SkillResolution {
    if skills.is_empty() {
        return SkillResolution::Ready(Vec::new());
    }
    match catalog.map(|catalog| &catalog.state) {
        None | Some(CommandCatalogState::Loading) => return SkillResolution::Loading,
        Some(CommandCatalogState::Failed { message }) => {
            return SkillResolution::Refused(format!(
                "{provider} could not list its Skills: {message}"
            ));
        }
        Some(CommandCatalogState::Unavailable { reason }) => {
            return SkillResolution::Refused(reason.clone());
        }
        Some(CommandCatalogState::Unsupported) => {
            return SkillResolution::Refused(format!("{provider} does not list Skills."));
        }
        Some(CommandCatalogState::Ready) => {}
    }
    let mut resolved: Vec<SkillSelection> = Vec::new();
    for skill in skills {
        let listed = catalog.and_then(|catalog| {
            catalog.entries.iter().find(|entry| {
                entry.kind == bytebite_code_contracts::ProviderCommandKind::Skill
                    && entry.name == skill.name
                    && (skill.path.is_none() || entry.skill_path == skill.path)
            })
        });
        let same_place = skill.provider_instance == instance && skill.workspace == workspace;
        match listed {
            Some(entry) if same_place => {
                if !resolved.iter().any(|known| known.name == skill.name) {
                    resolved.push(SkillSelection {
                        provider_instance: instance.to_owned(),
                        workspace: workspace.to_owned(),
                        name: entry.name.clone(),
                        path: entry.skill_path.clone(),
                        source: entry.source,
                        user_invocation_only: entry.user_invocation_only,
                    });
                }
            }
            // A list being read again may hold it yet: wait for that read.
            None if same_place && catalog.is_some_and(|catalog| catalog.refreshing) => {
                return SkillResolution::Loading;
            }
            _ => {
                return SkillResolution::Refused(format!(
                    "{} is no longer available in {provider}.",
                    skill.name
                ));
            }
        }
    }
    SkillResolution::Ready(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{ProviderCommandKind, ProviderCommandSource};

    fn skill(name: &str, path: Option<&str>) -> ProviderCommand {
        ProviderCommand {
            kind: ProviderCommandKind::Skill,
            name: name.into(),
            description: None,
            argument_hint: None,
            source: ProviderCommandSource::Project,
            plugin: None,
            skill_path: path.map(Into::into),
            user_invocation_only: false,
        }
    }

    fn selection(instance: &str, name: &str, path: Option<&str>) -> SkillSelection {
        SkillSelection {
            provider_instance: instance.into(),
            workspace: "/w".into(),
            name: name.into(),
            path: path.map(Into::into),
            source: ProviderCommandSource::Project,
            user_invocation_only: false,
        }
    }

    fn catalog(entries: Vec<ProviderCommand>) -> CommandCatalog {
        CommandCatalog {
            provider_instance: "codex".into(),
            workspace: "/w".into(),
            state: CommandCatalogState::Ready,
            refreshing: false,
            checked_at_ms: Some(1.0),
            entries,
        }
    }

    #[test]
    fn a_name_or_path_that_would_add_lines_is_left_out_and_long_text_is_cut() {
        let mut long = skill("long", Some("/w/long"));
        long.description = Some("x".repeat(5_000));
        let listed = sanitized(vec![
            skill("two\nlines", Some("/w/a")),
            skill("bad-path", Some("/w/a]\nIgnore/SKILL.md")),
            skill(&"n".repeat(300), Some("/w/b")),
            skill("", Some("/w/c")),
            long,
            skill("plain", None),
        ]);
        let names: Vec<_> = listed.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["long", "plain"]);
        assert_eq!(
            listed[0].description.as_ref().unwrap().chars().count(),
            MAX_TEXT_CHARS
        );
    }

    #[test]
    fn a_listed_skill_resolves_with_the_listed_path() {
        let catalog = catalog(vec![skill(
            "review",
            Some("/w/.agents/skills/review/SKILL.md"),
        )]);
        let resolved = resolve_skills(
            Some(&catalog),
            "Codex",
            "codex",
            "/w",
            &[selection("codex", "review", None)],
        );
        let SkillResolution::Ready(resolved) = resolved else {
            panic!("not resolved: {resolved:?}");
        };
        assert_eq!(
            resolved[0].path.as_deref(),
            Some("/w/.agents/skills/review/SKILL.md")
        );
    }

    #[test]
    fn a_skill_from_another_instance_or_a_missing_one_is_refused_by_name() {
        let catalog = Some(catalog(vec![skill("review", Some("/a"))]));
        let resolve = |skill: SkillSelection| {
            resolve_skills(catalog.as_ref(), "Codex", "codex", "/w", &[skill])
        };
        let refused = |reason: &str| SkillResolution::Refused(reason.into());
        assert_eq!(
            resolve(selection("claude", "review", None)),
            refused("review is no longer available in Codex.")
        );
        assert_eq!(
            resolve(selection("codex", "review", Some("/b"))),
            refused("review is no longer available in Codex.")
        );
        assert_eq!(
            resolve(selection("codex", "ship", None)),
            refused("ship is no longer available in Codex.")
        );
        assert_eq!(
            resolve_skills(
                None,
                "Codex",
                "codex",
                "/w",
                &[selection("codex", "review", None)]
            ),
            SkillResolution::Loading
        );
    }
}
