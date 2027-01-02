mod admission;
mod agent_calls;
mod agent_credentials;
mod agent_delegate;
mod agent_introduction;
mod agent_messages;
mod agent_pending;
mod agent_session_start;
mod agent_task_requests;
mod agent_task_wait;
mod agent_tasks;
mod attachment_content;
mod attachments;
mod background_task_store;
mod background_tasks;
mod branches;
mod changed_lines;
mod child_request_notices;
mod command_catalog;
mod command_decision;
mod compaction;
mod continuation;
mod default_runtime_mode;
mod delegated_children;
mod delegated_tasks;
mod delivery_push;
mod directory_identity;
mod draft;
mod editor;
mod extensions;
pub use extensions::NewSkillFile;
pub mod external_sessions;
mod folder_reads;
mod hidden_models;
mod history_canonical;
mod history_index;
mod history_live;
mod history_output_retention;
mod history_projection;
mod history_read;
mod history_recovery;
mod history_space;
mod history_store;
mod interrupt;
mod limit_recovery;
mod live_fragments;
mod live_output;
mod live_work;
mod local_branch;
mod local_errors;
mod local_message;
mod local_sessions;
mod local_target;
mod managed_workspace;
pub mod measurement;
#[cfg(feature = "measure")]
mod measurement_store;
mod message_input;
mod model_memory;
mod model_modes;
mod organization;
mod prepared_statements;
pub mod profile_copy;
mod provider_checks;
mod provider_continuation;
mod provider_event_batch;
mod provider_ingest;
mod provider_log;
mod provider_maintenance;
mod provider_profiles;
mod provider_registry;
mod provider_removal;
mod provider_runtime;
mod provider_setup;
mod question;
mod queue;
mod remote_agent;
pub use remote_agent::RemoteOwner;
mod reported_model_options;
mod resource_usage;
mod restart_continuation;
mod session_archive;
mod session_fork;
mod session_live;
mod session_preview;
mod session_search;
pub use session_search::find_count;
mod session_start;
mod session_state;
mod session_title;
mod session_wake;
mod session_worktrees;
mod settings;
mod shared_runtime;
mod side_chat;
mod steering;
mod subagent_wait;
mod subagents;
mod turn_changes;
mod turn_start;
mod usage_history;
mod usage_limits;
mod usage_pricing;
mod workspace_changes;
mod workspace_files;
mod workspace_readers;
use admission::{AdmissionPath, Obstacle};
pub use agent_credentials::AcceptedCredential;
use bytebite_code_contracts::*;
#[cfg(test)]
use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
use bytebite_code_provider::{
    Provider, ProviderControl, ProviderVersion, ResponsePermit, RuntimeGeneration, RuntimeLaunch,
    RuntimeRegistry, TurnRequest,
};
use command_decision::{Claim, Decision, Given, Refused};
use history_store::HistoryStore;
pub use local_branch::{LocalBranchReceipt, LocalForkOpening, LocalForkProgress};
pub use local_errors::{ErrorLog, ErrorProvider, LocalError};
pub use local_sessions::{LocalSession, LocalSessions};
pub use local_target::LocalTarget;
use managed_workspace::ManagedWorkspace;
use prepared_statements::PreparedStatements;
pub use provider_registry::ProviderRegistry;
use rusqlite::{OptionalExtension, params};
pub use session_archive::{LocalArchiveEntry, LocalArchivePage};
use session_state::SessionState;
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{broadcast, mpsc, watch},
    task::JoinHandle,
};
use uuid::Uuid;

const SUBSCRIPTION_CAPACITY: usize = 256;
pub struct Subscription {
    pub snapshot: Snapshot,
    pub events: broadcast::Receiver<EngineEvent>,
}

/// Explicit diagnostics for integration tests; never used by the live connection.
#[cfg(any(test, feature = "diagnostics"))]
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct HistorySnapshot {
    pub sequence: u32,
    pub sessions: Vec<Session>,
    pub draft: Option<DraftState>,
    pub storage: Option<StorageState>,
}
/// One Session's full diagnostic state at a sequence; integration tests only.
#[cfg(any(test, feature = "diagnostics"))]
#[derive(Clone, Debug, PartialEq)]
pub struct SessionDetail {
    pub sequence: u32,
    pub session: Session,
}
struct Runtime {
    generation: RuntimeGeneration,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
    check_generation: u64,
    provider_instance: String,
    turn: Option<RuntimeTurn>,
    attachment: Option<provider_runtime::Attachment>,
}

struct RuntimeTurn {
    /// Results offered to this Turn by a wait remain replayable until its
    /// caller confirms receipt. Do not race them with a push.
    offered_results: std::collections::HashSet<String>,
    /// Auto messages from this Turn's children delayed by another steer.
    /// Explicit Queue messages and messages from an earlier Turn never qualify.
    deferred_child_messages: std::collections::HashSet<String>,
    controls: mpsc::UnboundedSender<ProviderControl>,
    id: String,
    native_boundary: Option<String>,
    final_usage: Option<TurnUsage>,
    /// Work after prompt acceptance, excluding setup and independent provider wakes.
    confirmed_work: bool,
    started: bool,
}

impl Runtime {
    /// Begin this runtime's teardown. Every caller ends the attachment, so its
    /// agent endpoint credential is revoked here, under the engine lock.
    fn request_close(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(attachment) = &mut self.attachment {
            attachment.revoke_agent_credential();
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.request_close();
    }
}
/// Cleanup of provider work the previous application run left behind. Only its
/// message reaches the wire; the state is never matched by its text.
enum RuntimeRecovery {
    /// Cleanup is running; provider checks wait for its outcome.
    Cleaning,
    /// Cleanup failed or could not finish; provider work stays refused.
    Failed(String),
}
impl RuntimeRecovery {
    const CLEANING_MESSAGE: &str = "Cleaning up work from the previous application run";
}
/// A published recovery error is always a failure: `Cleaning` is set only at startup.
impl From<&str> for RuntimeRecovery {
    fn from(error: &str) -> Self {
        Self::Failed(error.into())
    }
}
impl std::fmt::Display for RuntimeRecovery {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Cleaning => Self::CLEANING_MESSAGE,
            Self::Failed(error) => error,
        })
    }
}

/// More than one window sends before it reads an answer.
const UNSAVED_RECEIPTS: usize = 64;

/// All engine state behind the one engine lock, grouped by what it is. Unit
/// tests reach some fields directly, so the groups are sections, not nested types.
struct State {
    page_previews: bool,
    turn_changes: turn_changes::TurnChangesState,
    // Store: the history connection, the published sequence and storage health.
    store: Option<HistoryStore>,
    epoch: String,
    sequence: u32,
    /// Last committed removal of an imported session within this engine epoch.
    import_removal: Option<u32>,
    local_sessions: Option<LocalSessions>,
    remote_updates: remote_agent::RemoteUpdates,
    /// A worker is returning the disk space of deleted Sessions (GEN-388).
    returning_space: bool,
    // `fault` tells a refused write (committed history stays readable and navigation
    // stays available, but nothing new is persisted) from unreadable storage.
    storage: Option<StorageState>,

    // Shared data: what every Session and the draft read.
    projects: HashMap<String, Project>,
    settings: BTreeMap<String, Setting>,
    providers: ProviderRegistry,
    provider_checks: BTreeMap<String, ProviderCheck>,
    maintenance: provider_maintenance::Maintenance,
    usage: usage_limits::UsageLimits,
    /// Owned jobs and the sampler while the resource readout shows (GEN-44).
    resource_usage: resource_usage::ResourceUsage,
    command_catalogs: command_catalog::CommandCatalogs,
    usage_history: usage_history::TranscriptCache,
    draft: Option<DraftState>,
    draft_model: Option<String>,
    draft_effort: Option<String>,
    /// The modes on with `draft_model`, kept while a check replaces the selection.
    draft_modes: Vec<ModelMode>,
    selected_session: Option<String>,
    /// Answers to the last commands that saved nothing. A repeated selection
    /// must not select again or clear a newer unread mark.
    unsaved_receipts: VecDeque<CommandReceipt>,
    search: session_search::SearchState,
    runtime_recovery_error: Option<RuntimeRecovery>,
    startup_checks_started: bool,
    restart_ready: bool,
    closing: bool,
    /// Startup recovery is queuing delegated task results: each is held, as
    /// a restart holds every waiting queue (GEN-69).
    holding_deliveries: bool,
    /// What `delegate` allows (GEN-69).
    delegation_limits: delegated_tasks::DelegationLimits,
    /// Sessions the user archives once their delegated tasks end (GEN-69).
    /// Kept in memory: a restart drops the request and the Session stays.
    archive_after_tasks: HashSet<String>,
    /// The delegated tasks still running, in step with the store (GEN-69).
    running_tasks: delegated_tasks::RunningTasks,
    /// The children's Requests each parent's agent was told of in this run,
    /// by `task_wait` or by its notice starting a Turn (GEN-69).
    reported_requests: agent_task_wait::ReportedRequests,
    /// The `task_wait` calls open now; a result one covers is not pushed
    /// into the caller's Turn (GEN-69, D-79).
    open_task_waits: agent_task_wait::OpenTaskWaits,

    // Per-Session data: saved Session state and its display order.
    sessions: HashMap<String, SessionState>,
    order: Vec<String>,

    // Live handles. Each Session's runtime, permits, title job and restart
    // offer have one owner here; the rest is engine-wide. Admissions are keyed
    // by admission, not Session: a direct first message has no Session yet.
    live: HashMap<String, session_live::SessionLive>,
    shared_runtimes: HashMap<String, shared_runtime::SharedRuntime>,
    finishing_runtimes: Vec<JoinHandle<()>>,
    deleting_sessions: HashSet<String>,
    /// Worktree roots whose checkout a branch switch is changing now.
    branch_switches: Vec<PathBuf>,
    /// New worktrees being made for a Session's Turn, by Session (GEN-74).
    worktree_launches: HashMap<String, session_worktrees::WorktreeLaunch>,
    /// Worktrees Git is removing: after a deletion, a stopped launch or at
    /// startup recovery. No work or workspace read starts in them, nor a read
    /// of a folder holding one, and Git waits for reads already there.
    removing_worktrees: Vec<PathBuf>,
    /// Sessions whose unfinished new worktree startup is still cleaning up;
    /// no Turn starts in them until it ends (GEN-74).
    recovering_worktrees: HashSet<String>,
    finishing_title_jobs: Vec<JoinHandle<()>>,
    admissions: HashMap<String, Admission>,
    queue_kicks: Vec<watch::Receiver<bool>>,
    provider_check_jobs: HashMap<String, JoinHandle<()>>,
    finishing_check_jobs: Vec<JoinHandle<()>>,
    startup_check_waiter: Option<JoinHandle<()>>,

    // Fences: counters that let work started earlier see that its inputs changed.
    draft_generation: u64,
    provider_check_generations: HashMap<String, u64>,
    // Installations and sign-ins started from the app, by instance.
    setup_jobs: HashMap<String, provider_setup::SetupRun>,
    server_sign_ins: HashMap<uuid::Uuid, extensions::servers::ServerSignInRun>,
    /// Changes declined in each Session's latest Turn, and that Turn.
    declined_extensions: HashMap<String, (String, Vec<bytebite_code_contracts::ProposedChange>)>,
    provider_observed_versions: HashMap<String, (u64, String)>,
    /// The models each instance's last check listed, before what Sessions
    /// reported is merged in (GEN-302 slice 5).
    listed_models: HashMap<String, Vec<bytebite_code_contracts::ModelInfo>>,
    provider_check_attempted: HashSet<String>,
    /// The inactivity sweep's wait for the next due Session (GEN-45).
    archive_sweep: Option<session_archive::SweepTimer>,
    output_worker: Option<history_output_retention::Worker>,
    /// Moves the archive clock forward so tests can age Sessions.
    #[cfg(test)]
    archive_clock_offset_ms: f64,
}
impl State {
    /// Stop all live work after history can no longer be written: each
    /// Session's live work, then admissions, provider checks and the startup waiter.
    fn stop_live_work(&mut self) {
        self.stop_sessions_live_work();
        self.stop_shared_runtimes();
        for admission in self.admissions.values() {
            admission.cancel.send_replace(true);
        }
        for id in self.provider_check_jobs.keys().cloned().collect::<Vec<_>>() {
            self.cancel_provider_check(&id);
        }
        if let Some(job) = self.startup_check_waiter.take() {
            job.abort();
        }
        for sign_in in self.setup_jobs.values_mut() {
            sign_in.cancel();
        }
        for sign_in in self.server_sign_ins.values_mut() {
            sign_in.cancel();
        }
        self.usage.stop();
        self.resource_usage.stop();
        self.command_catalogs.stop();
    }
    fn cancel_provider_check(&mut self, instance: &str) {
        if let Some(job) = self.provider_check_jobs.remove(instance) {
            job.abort();
            self.finishing_check_jobs.retain(|job| !job.is_finished());
            self.finishing_check_jobs.push(job);
        }
    }
    fn snapshot(&self) -> Snapshot {
        let background: Vec<_> = self
            .order
            .iter()
            .filter(|session| !self.archived(session) && self.has_background_tasks(session))
            .cloned()
            .collect();
        Snapshot {
            background_agent_sessions: Some(
                background
                    .iter()
                    .filter(|session| self.has_background_agents(session))
                    .cloned()
                    .collect(),
            ),
            background_task_sessions: Some(background),
            provider_updates: self.provider_updates(),
            restart_continuations: self
                .order
                .iter()
                .filter(|id| !self.archived(id))
                .filter_map(|id| self.restart_view(id))
                .collect(),
            epoch: self.epoch.clone(),
            provider_checks: self.provider_checks.values().cloned().collect(),
            usage_limits: self.usage.snapshot(),
            command_catalogs: self.command_catalogs.snapshot(),
            provider_profiles: self.providers.active_profiles.clone(),
            removed_providers: self.providers.removed_providers(),
            projects: self.ordered_projects(),
            runtime_recovery_error: self
                .runtime_recovery_error
                .as_ref()
                .map(ToString::to_string),
            runtime_cleaning: matches!(
                self.runtime_recovery_error,
                Some(RuntimeRecovery::Cleaning)
            ),
            sequence: self.sequence,
            sessions: self
                .order
                .iter()
                .filter_map(|id| self.sessions.get(id))
                .filter(|session| session.summary.archive.is_none())
                .map(SessionState::visible_summary)
                .collect(),
            draft: self.draft.clone(),
            storage: self.storage.clone(),
        }
    }
    fn forget_turn_workspace(&mut self, workspace: &str) {
        if !self
            .sessions
            .values()
            .any(|session| session.summary.workspace == workspace)
        {
            self.turn_changes.forget_workspace(Path::new(workspace));
        }
    }

    /// Apply one change to memory. A change for a missing Session or Item is
    /// refused, never indexed, so inconsistent state cannot panic under the lock.
    fn apply(&mut self, update: &EntityUpdate) -> Result<(), String> {
        self.search.changed(update, &self.sessions, self.sequence);
        if let EntityUpdate::ItemChanged { session_id, .. }
        | EntityUpdate::ContentAppended { session_id, .. }
        | EntityUpdate::RequestChanged { session_id, .. }
        | EntityUpdate::TurnChanged { session_id, .. } = update
            && let Some(session) = self.sessions.get_mut(session_id)
        {
            session.content_sequence = self.sequence;
        }
        match update {
            EntityUpdate::ProviderProfilesChanged {
                profiles: active,
                retired,
            } => {
                self.providers
                    .replace_profiles(active.clone(), retired.clone());
            }
            EntityUpdate::RemovedProvidersChanged { removed } => {
                self.providers
                    .set_removed(removed.iter().map(|entry| entry.provider_instance.clone()));
            }
            EntityUpdate::ProviderCheckRemoved { provider_instance } => {
                self.provider_checks.remove(provider_instance);
            }
            EntityUpdate::ProviderCheckChanged { check } => {
                self.provider_checks
                    .insert(check.provider_instance.clone(), check.clone());
            }
            EntityUpdate::SettingChanged { setting } => {
                self.settings.insert(setting.key.clone(), setting.clone());
            }
            EntityUpdate::SettingRemoved { key } => {
                self.settings.remove(key);
            }
            EntityUpdate::ProjectChanged { project } => {
                self.projects.insert(project.id.clone(), project.clone());
            }
            EntityUpdate::ProjectRemoved { project_id } => {
                self.projects.remove(project_id);
            }
            EntityUpdate::SessionRemoved { session_id } => {
                self.reported_requests.forget_parent(session_id);
                self.declined_extensions.remove(session_id);
                self.turn_changes.cancel_session(session_id);
                if let Some(session) = self.sessions.remove(session_id) {
                    if session.summary.external_origin.is_some() {
                        self.import_removal = Some(self.sequence);
                    }
                    self.forget_turn_workspace(&session.summary.workspace);
                }
                Engine::prune_turn_changes(self);
                self.order.retain(|id| id != session_id);
                if self.selected_session.as_ref() == Some(session_id) {
                    self.selected_session = None;
                }
            }
            EntityUpdate::SessionChanged { session } => {
                if let Some(state) = self.sessions.get_mut(&session.id) {
                    let old_workspace = (state.summary.workspace != session.workspace)
                        .then(|| state.summary.workspace.clone());
                    // A definite refusal permits a queue fallback. A later
                    // rejection cannot release a different self-message.
                    if let Some(steer) = &session.latest_steer
                        && steer.status == SteerStatus::Rejected
                        && state.self_input_item.as_deref() == Some(steer.item_id.as_str())
                    {
                        state.self_input_item = None;
                    }
                    if state.summary.archive.is_some() != session.archive.is_some() {
                        state.archive_sequence = self.sequence;
                    }
                    if state.summary.archive_wait != session.archive_wait {
                        state.archive_wait_sequence = self.sequence;
                    }
                    state.summary = session.clone();
                    if let Some(old_workspace) = old_workspace {
                        self.turn_changes.cancel_session(&session.id);
                        self.forget_turn_workspace(&old_workspace);
                        Engine::prune_turn_changes(self);
                    }
                } else {
                    self.order.insert(0, session.id.clone());
                    self.sessions
                        .insert(session.id.clone(), SessionState::new(session.clone()));
                }
            }
            EntityUpdate::TurnChanged { session_id, turn } => {
                let session = self
                    .sessions
                    .get_mut(session_id)
                    .ok_or("Session is missing")?;
                if session
                    .detail
                    .turns
                    .last()
                    .is_some_and(|latest| latest.position > turn.position)
                {
                    return Ok(());
                }
                session.turn(turn.clone());
                if !turn.status.is_active() {
                    session.discard_completed();
                }
            }
            EntityUpdate::ItemChanged { session_id, item } => self
                .sessions
                .get_mut(session_id)
                .ok_or("Session is missing")?
                .item(item.clone()),
            EntityUpdate::RequestChanged {
                session_id,
                request,
            } => self
                .sessions
                .get_mut(session_id)
                .ok_or("Session is missing")?
                .request(request.clone()),
            EntityUpdate::ContentAppended {
                session_id,
                item_id,
                field,
                fragment,
                trim_start_bytes,
            } => {
                let s = self
                    .sessions
                    .get_mut(session_id)
                    .ok_or("Session is missing")?;
                let index = *s.items.get(item_id).ok_or("Live Item is missing")?;
                let item = s
                    .detail
                    .items
                    .get_mut(index)
                    .ok_or("Live Item is missing")?;
                let revisions = s
                    .live_revisions
                    .get_mut(item_id)
                    .ok_or("Live Item revision is missing")?;
                match field {
                    ContentField::Text => {
                        if !session_state::append_text(&mut item.text, fragment, *trim_start_bytes)
                        {
                            return Err("Live text trim is outside the text".into());
                        }
                        revisions.text.advance(
                            item.text.len(),
                            !fragment.is_empty() && *trim_start_bytes == 0,
                        );
                    }
                    ContentField::Output => {
                        if let Some(work) = &mut item.work {
                            let tail = s.live_outputs.entry(item_id.clone()).or_default();
                            if !tail.append(fragment, *trim_start_bytes) {
                                return Err("Live output trim is outside the output".into());
                            }
                            work.output_dropped_bytes =
                                work.output_dropped_bytes.saturating_add(*trim_start_bytes);
                            revisions.output.advance(
                                tail.len(),
                                !fragment.is_empty() && *trim_start_bytes == 0,
                            );
                        }
                    }
                }
            }
            EntityUpdate::BackgroundTaskChanged { .. } => {}
            EntityUpdate::DraftChanged { draft } => self.draft = draft.clone(),
            EntityUpdate::StorageChanged { storage } => self.storage = Some(storage.clone()),
            EntityUpdate::RuntimeRecoveryChanged { error } => {
                self.runtime_recovery_error = error.as_deref().map(RuntimeRecovery::from)
            }
        }
        Ok(())
    }
    fn apply_owned(&mut self, update: EntityUpdate) -> Result<(), String> {
        match update {
            EntityUpdate::ItemChanged { session_id, item } => {
                let change = EntityUpdate::ItemChanged { session_id, item };
                self.search.changed(&change, &self.sessions, self.sequence);
                let EntityUpdate::ItemChanged { session_id, item } = change else {
                    unreachable!();
                };
                let session = self
                    .sessions
                    .get_mut(&session_id)
                    .ok_or("Session is missing")?;
                session.content_sequence = self.sequence;
                session.item(item);
                Ok(())
            }
            other => self.apply(&other),
        }
    }
}
/// The refusal for every command once a panic under the engine lock has left
/// state that can no longer be trusted (GEN-157).
pub(crate) const ENGINE_FAILED: &str =
    "An internal error stopped the engine; restart the application to continue.";
/// A command panicked without holding the engine lock; engine state is intact.
const COMMAND_FAILED: &str = "An internal error stopped this command; try it again.";
/// Rereads allowed when a command's folders change while they are read.
const FOLDER_READ_ATTEMPTS: usize = 3;
struct Inner {
    search_index: session_search::MessageIndex,
    find_counts: session_search::FindCounts,
    workspace_reads: workspace_files::WorkspaceReads,
    workspace_readers: Arc<workspace_readers::WorkspaceReaders>,
    /// Agent endpoint credentials, behind their own lock (GEN-300).
    agent_credentials: Arc<agent_credentials::CredentialIndex>,
    /// The store, or why a Turn has no checkpoints without it.
    turn_checkpoint_store: Result<
        bytebite_code_checkpoint::TurnCheckpointStore,
        bytebite_code_contracts::TurnChangesUnavailableReason,
    >,
    state: measurement::EngineLock<State>,
    #[cfg(test)]
    queue_start_hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Runs as an admission checks a Session's saved folders, standing in for
    /// a stalled mount.
    #[cfg(test)]
    admission_folder_hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Runs at a branch switch's stages: "opened" before it claims the
    /// checkout, "claimed" once it holds it, "rechecked" after its last Git
    /// probe and before its final serialized step.
    #[cfg(test)]
    branch_switch_hook: Mutex<Option<branches::StageHook>>,
    /// A branch checkout's run limit and stop grace in place of the real ones.
    #[cfg(test)]
    branch_checkout_limits: Mutex<Option<(std::time::Duration, std::time::Duration)>>,
    #[cfg(test)]
    panic_under_lock: std::sync::atomic::AtomicBool,
    updates: broadcast::Sender<EngineEvent>,
    /// The updates of [`ends_waits`] alone, for the held agent calls: they
    /// would otherwise wake for every streamed fragment of every Session.
    waited: broadcast::Sender<EngineEvent>,
    /// Wakes an update that waits for a provider Turn to finish launching.
    maintenance_launch: tokio::sync::Notify,
    /// Waiters registered on `maintenance_launch`, so a Turn that starts does
    /// no work when no update is waiting.
    maintenance_launch_waiters: AtomicUsize,
    /// Wakes update verification on provider-check, closing or storage changes.
    maintenance_checks: tokio::sync::Notify,
    /// The last sequence of the change being published, so a subscriber can
    /// tell that more of one commit follows.
    batch_end: AtomicU32,
    recovery_worker: Mutex<Option<std::thread::JoinHandle<()>>>,
    fixture_workspace: PathBuf,
    managed_workspace_root: Option<PathBuf>,
    /// Where new Session worktrees are made, beside managed workspaces (GEN-74).
    worktree_root: Option<PathBuf>,
    /// Where profiles added without a configuration directory get one: beside the store.
    provider_home_root: Option<PathBuf>,
    error_log: Option<ErrorLog>,
    provider_log: Option<provider_log::ProviderLog>,
}
impl Inner {
    /// Lock engine state, or refuse once a panic under the lock has poisoned it.
    /// The poisoned state is never used for new work.
    #[track_caller]
    fn lock_state(&self) -> Result<impl std::ops::DerefMut<Target = State> + '_, String> {
        self.state.lock().map_err(|_| ENGINE_FAILED.to_string())
    }
    /// The same lock when it is free now, for work that can also wait elsewhere.
    #[track_caller]
    fn try_lock_state(&self) -> Option<impl std::ops::DerefMut<Target = State> + '_> {
        #[cfg(feature = "measure")]
        return self.state.try_lock();
        #[cfg(not(feature = "measure"))]
        return self.state.try_lock().ok();
    }
    fn failed(&self) -> bool {
        self.state.lock().is_err()
    }
}
#[derive(Clone)]
struct Admission {
    /// The Session this work is for, once it exists.
    session_id: Option<String>,
    cancel: watch::Sender<bool>,
    finished: watch::Receiver<bool>,
    queued: Option<(String, String)>,
}
struct AdmissionGuard {
    id: String,
    engine: Weak<Inner>,
    finished: watch::Sender<bool>,
}
impl Drop for AdmissionGuard {
    fn drop(&mut self) {
        // While unwinding this thread may still hold the engine lock; never
        // lock here then. The admission entry only matters to a live engine.
        if !std::thread::panicking()
            && let Some(inner) = self.engine.upgrade()
            && let Ok(mut state) = inner.lock_state()
        {
            state.admissions.remove(&self.id);
        }
        self.finished.send_replace(true);
    }
}
enum AdmissionResult {
    SavedTargetUnavailable(String),
    Cancelled,
    Unavailable(String),
    Completed(Result<Option<ProviderVersion>, String>),
}
#[cfg(feature = "measure")]
impl AdmissionResult {
    fn measured_label(&self) -> &'static str {
        match self {
            Self::SavedTargetUnavailable(_) => "target-unavailable",
            Self::Cancelled => "cancelled",
            Self::Unavailable(_) => "unavailable",
            Self::Completed(Ok(_)) => "completed",
            Self::Completed(Err(_)) => "failed",
        }
    }
}
/// Where a version check runs while its caller waits for it.
enum AdmissionWorker {
    /// On the caller's runtime.
    Task(std::sync::mpsc::Receiver<AdmissionResult>),
    /// On a thread and runtime of its own.
    Thread(std::thread::JoinHandle<AdmissionResult>),
}
/// The race fences admission captures before the provider version probe and
/// checks after it, once the lock is held again.
#[derive(Clone)]
struct AdmissionFences {
    draft_generation: u64,
    binding_revision: Option<String>,
    check_generation: u64,
    update_revision: u64,
}
impl AdmissionFences {
    fn capture(state: &State, provider_instance: &str) -> Self {
        Self {
            draft_generation: state.draft_generation,
            binding_revision: state
                .providers
                .binding_revision(provider_instance)
                .map(str::to_owned),
            check_generation: state
                .provider_check_generations
                .get(provider_instance)
                .copied()
                .unwrap_or(0),
            update_revision: state.update_revision(provider_instance),
        }
    }
    fn draft_changed(&self, state: &State) -> bool {
        self.draft_generation != state.draft_generation
    }
    fn binding_changed(&self, state: &State, provider_instance: &str) -> bool {
        self.binding_revision.as_deref() != state.providers.binding_revision(provider_instance)
    }
    fn update_changed(&self, state: &State, provider_instance: &str) -> bool {
        self.update_revision != state.update_revision(provider_instance)
    }
}
/// Work performed outside the state lock and revalidated at admission.
#[derive(Default)]
struct CommandReads<'a> {
    /// A paired client owns its navigation independently of the host window.
    keep_selection: bool,
    remote: Option<&'a remote_agent::SendFence<'a>>,
    local: Option<&'a LocalTarget>,
    folders: folder_reads::FolderReads,
    images: attachments::ImageCopies,
}

struct PreparedVersion {
    workspace: PathBuf,
    model_selection: Option<ModelSelection>,
    work_modes: Option<WorkModes>,
    provider: Arc<dyn Provider>,
    provider_instance: String,
    fences: AdmissionFences,
    result: AdmissionResult,
    /// Whether a new conversation's first Turn may generate the Session's
    /// title; not when an agent gave the title (GEN-300).
    generate_title: bool,
}
struct StoreRuntimeRegistry {
    inner: Weak<Inner>,
    provider_instance: String,
    pending: Mutex<HashSet<String>>,
    provider_update: bool,
    plugin_fences: Option<(AdmissionFences, Arc<dyn Provider>)>,
    /// Whose work its jobs are, for the resource readout (GEN-44).
    owner: resource_usage::JobOwner,
}
impl StoreRuntimeRegistry {
    fn new(inner: Weak<Inner>, provider_instance: String) -> Self {
        Self {
            inner,
            provider_instance,
            pending: Mutex::new(HashSet::new()),
            provider_update: false,
            plugin_fences: None,
            owner: resource_usage::JobOwner::App,
        }
    }
    /// The jobs it records are the work of `owner`.
    fn serving(mut self, owner: resource_usage::JobOwner) -> Self {
        self.owner = owner;
        self
    }
    /// Report a refused discovery, probe or installer as an update result.
    fn for_update(inner: Weak<Inner>, provider_instance: String) -> Self {
        let mut registry = Self::new(inner, provider_instance);
        registry.provider_update = true;
        registry
    }

    fn require_start(&self, state: &State) -> Result<(), String> {
        if let Some((fences, provider)) = &self.plugin_fences {
            let instance = &self.provider_instance;
            // Disk identity is checked before spawning. Check the in-memory
            // profile again under the same lock as the launcher's go signal.
            if fences.binding_changed(state, instance)
                || fences.update_changed(state, instance)
                || state.runtime_recovery_error.is_some()
                || state.provider_is_updating(instance)
                || state.setup_jobs.contains_key(instance)
                || state
                    .providers
                    .checked(instance, |_| true)
                    .is_none_or(|p| !Arc::ptr_eq(provider, &p))
            {
                return Err("The harness or profile changed. Refresh Extensions.".into());
            }
        }
        let refusal = if self.provider_update {
            provider_maintenance::update_start_refusal(state)
        } else if state.closing {
            Some("The app is closing, so provider work did not start.")
        } else if Engine::storage_failed(state) {
            Some("Saving stopped, so provider work did not start.")
        } else {
            None
        };
        match refusal {
            Some(message) => Err(message.into()),
            None => Ok(()),
        }
    }
}
impl RuntimeRegistry for StoreRuntimeRegistry {
    fn diagnostic_sink(&self) -> Option<bytebite_code_provider::diagnostics::Sink> {
        Some(self.inner.upgrade()?.provider_log.as_ref()?.sink.clone())
    }

    fn store(&self, id: &str, token: &str) -> Result<(), String> {
        let coalition = bytebite_code_runtime::process_usage::recorded_coalition(token);
        self.update(true, |state| {
            state
                .store
                .as_mut()
                .ok_or("History is unavailable".to_string())
                .and_then(|store| store.store_runtime(id, token, &self.provider_instance))?;
            state.resource_usage.record_job(id, coalition, &self.owner);
            Ok(())
        })?;
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.to_string());
        Ok(())
    }
    fn remove(&self, id: &str) -> Result<(), String> {
        self.update(false, |state| {
            state.resource_usage.forget_job(id);
            state
                .store
                .as_mut()
                .ok_or("History is unavailable".to_string())
                .and_then(|store| store.remove_runtime(id, &self.provider_instance))
        })?;
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(id);
        Ok(())
    }
    fn authorize_start(&self, start: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        let inner = self
            .inner
            .upgrade()
            .ok_or("Application is no longer available")?;
        let state = inner.lock_state()?;
        self.require_start(&state)?;
        // Serialize the nonblocking authorization with Quit and storage faults.
        start()
    }
}
impl StoreRuntimeRegistry {
    fn update(
        &self,
        gated: bool,
        operation: impl FnOnce(&mut State) -> Result<(), String>,
    ) -> Result<(), String> {
        let inner = self
            .inner
            .upgrade()
            .ok_or("Application is no longer available")?;
        let mut state = inner.lock_state()?;
        if gated {
            self.require_start(&state)?;
        }
        let result = operation(&mut state);
        if let Err(error) = &result {
            Engine(inner.clone()).fail_storage(&mut state, error);
        }
        result
    }
}
impl Drop for StoreRuntimeRegistry {
    fn drop(&mut self) {
        let clean = self
            .pending
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty();
        // Never lock while unwinding: this thread may hold the engine lock.
        if clean || std::thread::panicking() {
            return;
        }
        if let Some(inner) = self.inner.upgrade()
            && let Ok(mut state) = inner.lock_state()
        {
            Engine(inner.clone()).publish(&mut state, EntityUpdate::RuntimeRecoveryChanged {
                error: Some("Provider work could not be cleaned up. Restart the application to retry cleanup.".into()),
            });
        }
    }
}
#[derive(Clone)]
pub struct Engine(Arc<Inner>);
fn id() -> String {
    Uuid::new_v4().to_string()
}
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as f64
}

/// Whether an update can answer a held agent call: a wait for a Turn
/// (`agent_calls`), for delegated tasks (`agent_task_wait`) or for the
/// provider's answer to a steer (`agent_messages`).
fn ends_waits(update: &EngineUpdate) -> bool {
    matches!(
        update,
        EngineUpdate::SessionChanged { .. }
            | EngineUpdate::SessionArchived { .. }
            | EngineUpdate::SessionRemoved { .. }
            | EngineUpdate::TurnChanged { .. }
            | EngineUpdate::RequestChanged { .. }
    )
}

/// A Session update that only moved `last_activity_at_ms` cannot end a held
/// agent wait; both `task_wait` and `turn wait` read only lifecycle state.
fn session_changed_only_activity(previous: &SessionSummary, next: &SessionSummary) -> bool {
    previous.last_activity_at_ms != next.last_activity_at_ms
        && previous.remote_fork == next.remote_fork
        && previous.side_chat_parent_id == next.side_chat_parent_id
        && previous.side_chat_expires_at_ms == next.side_chat_expires_at_ms
        && previous.fork == next.fork
        && previous.fork_markers == next.fork_markers
        && previous.earlier_fork_point == next.earlier_fork_point
        && previous.external_origin == next.external_origin
        && previous.provider_config_home == next.provider_config_home
        && previous.next_model_selection == next.next_model_selection
        && previous.steerable_turn_id == next.steerable_turn_id
        && previous.steering_unavailable == next.steering_unavailable
        && previous.latest_steer == next.latest_steer
        && previous.next_work_modes == next.next_work_modes
        && previous.queue == next.queue
        && previous.project_id == next.project_id
        && previous.pinned == next.pinned
        && previous.unread == next.unread
        && previous.id == next.id
        && previous.title == next.title
        && previous.workspace == next.workspace
        && previous.provider == next.provider
        && previous.provider_instance == next.provider_instance
        && previous.provider_conversation_reference == next.provider_conversation_reference
        && previous.created_at_ms == next.created_at_ms
        && previous.prompt_unsent == next.prompt_unsent
        && previous.continuation_unavailable_reason == next.continuation_unavailable_reason
        && previous.latest_turn_status == next.latest_turn_status
        && previous.latest_turn_started_at_ms == next.latest_turn_started_at_ms
        && previous.latest_turn_compaction == next.latest_turn_compaction
        && previous.latest_turn_preview == next.latest_turn_preview
        && previous.latest_model_selection == next.latest_model_selection
        && previous.pending_requests == next.pending_requests
        && previous.pending_questions == next.pending_questions
        && previous.archive == next.archive
        && previous.restored_at_ms == next.restored_at_ms
        && previous.limit == next.limit
        && previous.worktree == next.worktree
        && previous.created_by_session_id == next.created_by_session_id
        && previous.delegated_by == next.delegated_by
        && previous.child_requests == next.child_requests
        && previous.archive_wait == next.archive_wait
        && previous.running_delegated_tasks == next.running_delegated_tasks
}

/// The compact lifecycle update a held wait needs, never a Session summary
/// clone with its queue text, preview or attachments.
fn compact_wait_update(update: &EngineUpdate) -> Option<EngineUpdate> {
    Some(match update {
        EngineUpdate::SessionChanged { session } => EngineUpdate::SessionChanged {
            session: wait_session_summary(session),
        },
        EngineUpdate::SessionArchived { session_id } => EngineUpdate::SessionArchived {
            session_id: session_id.clone(),
        },
        EngineUpdate::SessionRemoved { session_id } => EngineUpdate::SessionRemoved {
            session_id: session_id.clone(),
        },
        EngineUpdate::TurnChanged { session_id, turn } => EngineUpdate::TurnChanged {
            session_id: session_id.clone(),
            turn: Box::new(wait_turn_overview(turn)),
        },
        EngineUpdate::RequestChanged { session_id, .. } => EngineUpdate::RequestChanged {
            session_id: session_id.clone(),
            request: None,
            history: Box::new(wait_history_request()),
        },
        _ => return None,
    })
}

fn wait_session_summary(summary: &SessionSummary) -> SessionSummary {
    SessionSummary {
        remote_fork: None,
        side_chat_parent_id: None,
        side_chat_expires_at_ms: None,
        fork: None,
        fork_markers: None,
        earlier_fork_point: None,
        external_origin: None,
        provider_config_home: None,
        next_model_selection: None,
        steerable_turn_id: None,
        steering_unavailable: None,
        latest_steer: summary.latest_steer.as_ref().map(|steer| {
            Box::new(SteerReceipt {
                command_id: String::new(),
                turn_id: String::new(),
                item_id: steer.item_id.clone(),
                queue_message_id: None,
                text: String::new(),
                status: steer.status,
                reason: steer.reason.clone(),
            })
        }),
        next_work_modes: None,
        queue: MessageQueue::default(),
        project_id: None,
        pinned: false,
        unread: false,
        id: summary.id.clone(),
        title: String::new(),
        workspace: String::new(),
        provider: String::new(),
        provider_instance: String::new(),
        provider_conversation_reference: None,
        created_at_ms: 0.0,
        last_activity_at_ms: summary.last_activity_at_ms,
        continuation_unavailable_reason: None,
        latest_turn_status: summary.latest_turn_status,
        latest_turn_started_at_ms: None,
        latest_turn_compaction: None,
        latest_turn_preview: None,
        latest_model_selection: ModelSelection {
            provider: String::new(),
            model: String::new(),
            effort: None,
            modes: vec![],
        },
        pending_requests: summary.pending_requests,
        pending_questions: summary.pending_questions,
        archive: None,
        restored_at_ms: None,
        limit: None,
        worktree: None,
        created_by_session_id: None,
        delegated_by: None,
        child_requests: None,
        archive_wait: None,
        prompt_unsent: false,
        running_delegated_tasks: None,
        subagent_wait: None,
    }
}

fn wait_history_text() -> HistoryTextValue {
    HistoryTextValue {
        preview: String::new(),
        complete: true,
        byte_length: "0".into(),
        text_ref: HistoryTextRef {
            id: String::new(),
            revision: String::new(),
        },
    }
}

fn wait_turn_overview(turn: &TurnOverview) -> TurnOverview {
    TurnOverview {
        text_only_retry: None,
        native_boundary: None,
        has_native_boundary: None,
        changes: None,
        background_task_id: None,
        delegated_task_ids: None,
        origin: turn.origin,
        compaction: None,
        progress: None,
        id: turn.id.clone(),
        session_id: turn.session_id.clone(),
        position: turn.position,
        status: turn.status,
        started_at_ms: turn.started_at_ms,
        settled_at_ms: turn.settled_at_ms,
        model_provider: wait_history_text(),
        model_id: wait_history_text(),
        model_effort: None,
        model_modes: turn.model_modes.clone(),
        resolved_model: None,
        runtime_mode: wait_history_text(),
        work_modes: None,
        error: None,
        failure_detail: None,
        limit: None,
        limit_continuation: None,
        user_message: None,
        opening_notice: None,
        final_assistant_message: None,
        item_count: 0,
        request_count: 0,
        notice_count: 0,
        plan_count: 0,
        launch_count: None,
        has_unfinished_content: false,
        has_unfinished_message_content: false,
    }
}

fn wait_history_request() -> HistoryRequest {
    HistoryRequest {
        id: String::new(),
        turn_id: String::new(),
        item_id: None,
        position: 0,
        status: RequestStatus::Pending,
        is_question: false,
        has_selected_option: false,
        response_submitted: false,
        uncertain: false,
        title: wait_history_text(),
        subject: wait_history_text(),
        selected_option_label: None,
        question_count: 0,
        has_answers: false,
        child_item_id: None,
        child_title: None,
    }
}

/// Wake an update waiting for a provider Turn to finish launching. Called for
/// what that wait reads: a Turn that starts, a runtime, Turn or parked launch
/// that comes or goes, storage and closing. Streamed updates are none of these.
pub(crate) fn wake_launch_waiters(inner: &Inner) {
    if inner.maintenance_launch_waiters.load(Ordering::Acquire) > 0 {
        inner.maintenance_launch.notify_waiters();
    }
}

impl Engine {
    /// Set by the desktop host before launching agents.
    pub fn set_page_previews(&self, enabled: bool) -> Result<(), String> {
        self.0.lock_state()?.page_previews = enabled;
        Ok(())
    }

    fn valid_work_modes(state: &State, instance: &str, modes: Option<&WorkModes>) -> bool {
        let Some(provider) = state.providers.adapter(instance) else {
            return false;
        };
        match (provider.work_mode_catalog(), modes) {
            (None, None) => true,
            (None, Some(_)) => false,
            (Some(catalog), modes) => {
                let modes = modes.unwrap_or(&catalog.default_modes);
                catalog
                    .runtime_modes
                    .iter()
                    .any(|item| item.id == modes.runtime_mode)
                    && (modes.interaction_mode != InteractionMode::Plan || catalog.supports_plan)
            }
        }
    }
    pub fn new(workspace: PathBuf, provider: Arc<dyn Provider>) -> Self {
        Self::new_with_registry(
            workspace,
            ProviderRegistry::new("default", provider).unwrap(),
        )
    }
    pub fn new_with_registry(workspace: PathBuf, providers: ProviderRegistry) -> Self {
        Self::initialize(
            workspace,
            providers,
            HistoryStore::memory(),
            None,
            None,
            None,
        )
    }
    pub fn open(workspace: PathBuf, provider: Arc<dyn Provider>, directory: PathBuf) -> Self {
        Self::open_with_registry(
            workspace,
            ProviderRegistry::new("default", provider).unwrap(),
            directory,
        )
    }
    pub fn open_with_registry(
        workspace: PathBuf,
        providers: ProviderRegistry,
        directory: PathBuf,
    ) -> Self {
        Self::open_store(workspace, providers, directory, None, None, &HashSet::new())
    }

    /// Open the desktop store with per-Session folders for the projectless target.
    /// Native acceptance builds may pass a fixture workspace as the initial target.
    pub fn open_with_managed_workspaces(
        workspace: PathBuf,
        providers: ProviderRegistry,
        directory: PathBuf,
    ) -> Self {
        Self::open_with_managed_workspaces_and_errors(workspace, providers, directory, None)
    }

    /// Attach the local error recorder before opening the store or starting recovery.
    pub fn open_with_managed_workspaces_and_errors(
        workspace: PathBuf,
        providers: ProviderRegistry,
        directory: PathBuf,
        error_log: Option<ErrorLog>,
    ) -> Self {
        Self::open_with_managed_drafts(workspace, providers, directory, error_log, &HashSet::new())
    }

    /// The owning client can retain unsent attachment handles recorded in
    /// its local durable drafts. Each handle must still belong to that exact
    /// draft Session. This does not queue any work or restore a provider.
    pub fn open_with_managed_drafts(
        workspace: PathBuf,
        providers: ProviderRegistry,
        directory: PathBuf,
        error_log: Option<ErrorLog>,
        drafts: &HashSet<(Option<String>, String)>,
    ) -> Self {
        let managed_workspace_root = directory.join("scratch");
        Self::open_store(
            workspace,
            providers,
            directory,
            Some(managed_workspace_root),
            error_log,
            drafts,
        )
    }

    fn open_store(
        workspace: PathBuf,
        providers: ProviderRegistry,
        directory: PathBuf,
        managed_workspace_root: Option<PathBuf>,
        error_log: Option<ErrorLog>,
        drafts: &HashSet<(Option<String>, String)>,
    ) -> Self {
        let path = directory
            .join("history.sqlite3")
            .to_string_lossy()
            .into_owned();
        Self::initialize(
            workspace,
            providers,
            if drafts.is_empty() {
                HistoryStore::open(&directory)
            } else {
                HistoryStore::open_retaining(&directory, drafts)
            },
            Some(path),
            managed_workspace_root,
            error_log,
        )
    }
    pub fn unavailable(
        workspace: PathBuf,
        provider: Arc<dyn Provider>,
        path: String,
        error: String,
    ) -> Self {
        Self::initialize(
            workspace,
            ProviderRegistry::new("default", provider).unwrap(),
            Err(error),
            Some(path),
            None,
            None,
        )
    }
    fn initialize(
        workspace: PathBuf,
        providers: ProviderRegistry,
        store: Result<HistoryStore, String>,
        path: Option<String>,
        managed_workspace_root: Option<PathBuf>,
        error_log: Option<ErrorLog>,
    ) -> Self {
        let provider_home_root = path
            .as_deref()
            .and_then(|path| std::path::Path::new(path).parent())
            .map(|store| store.join("providers"));
        let provider_checks = providers.checks().collect();
        let workspace_text: String = workspace.to_string_lossy().into();
        let draft = draft::starting(&providers, workspace_text.clone());
        let (updates, _) = broadcast::channel(SUBSCRIPTION_CAPACITY);
        let (waited, _) = broadcast::channel(SUBSCRIPTION_CAPACITY);
        let epoch = store
            .as_ref()
            .map(|store| store.epoch.clone())
            .unwrap_or_else(|_| id());
        let mut state = State {
            page_previews: false,
            turn_changes: Default::default(),
            store: None,
            epoch,
            sequence: 0,
            import_removal: None,
            local_sessions: None,
            remote_updates: Default::default(),
            returning_space: false,
            sessions: HashMap::new(),
            projects: HashMap::new(),
            settings: BTreeMap::new(),
            providers,
            provider_checks,
            maintenance: provider_maintenance::Maintenance::default(),
            usage: usage_limits::UsageLimits::default(),
            resource_usage: Default::default(),
            command_catalogs: command_catalog::CommandCatalogs::default(),
            usage_history: usage_history::TranscriptCache::default(),
            provider_check_generations: HashMap::new(),
            setup_jobs: HashMap::new(),
            server_sign_ins: HashMap::new(),
            declined_extensions: HashMap::new(),
            provider_observed_versions: HashMap::new(),
            listed_models: HashMap::new(),
            provider_check_attempted: HashSet::new(),
            provider_check_jobs: HashMap::new(),
            finishing_check_jobs: vec![],
            finishing_title_jobs: vec![],
            admissions: HashMap::new(),
            queue_kicks: vec![],
            startup_checks_started: false,
            startup_check_waiter: None,
            selected_session: None,
            unsaved_receipts: VecDeque::new(),
            search: Default::default(),
            order: vec![],
            draft,
            draft_model: None,
            draft_effort: None,
            draft_modes: vec![],
            storage: path.as_ref().map(|p| StorageState {
                path: p.clone(),
                error: None,
                fault: None,
            }),
            live: HashMap::new(),
            shared_runtimes: HashMap::new(),
            finishing_runtimes: vec![],
            deleting_sessions: HashSet::new(),
            branch_switches: Vec::new(),
            worktree_launches: HashMap::new(),
            removing_worktrees: Vec::new(),
            recovering_worktrees: HashSet::new(),
            closing: false,
            draft_generation: 0,
            runtime_recovery_error: None,
            restart_ready: false,
            holding_deliveries: false,
            delegation_limits: Default::default(),
            archive_after_tasks: HashSet::new(),
            running_tasks: Default::default(),
            reported_requests: Default::default(),
            open_task_waits: Default::default(),
            archive_sweep: None,
            output_worker: None,
            #[cfg(test)]
            archive_clock_offset_ms: 0.0,
        };
        let mut owned = vec![];
        let loaded = store.and_then(|mut store| {
            let mut summaries = store.summaries()?;
            let projects = store.projects()?.into_iter().map(|project| (project.id.clone(),project)).collect();
            let mut settings: BTreeMap<_, _> = store.settings()?.into_iter().map(|setting| (setting.key.clone(),setting)).collect();
            if let Some(saved) = settings.remove(provider_profiles::SETTING_KEY) {
                let profiles = provider_profiles::decode(saved.value, &state.providers)?;
                state.providers.replace_profiles(profiles.active, profiles.retired);
                state.providers.history_revisions = profiles.history_revisions;
                state.provider_checks.extend(state.providers.checks());
            }
            if let Some(saved) = settings.remove(provider_removal::SETTING_KEY) {
                state.providers.set_removed(provider_removal::decode(saved.value));
                let providers = &state.providers;
                state.provider_checks.retain(|id, _| providers.adapter(id).is_some());
                state.draft = draft::starting(providers, workspace_text);
            }
            let runtimes = store.owned_runtimes()?;
            state.running_tasks = delegated_tasks::RunningTasks::load(&store.connection)?;
            let positions = store.all_positions(&summaries)?;
            let (sequence, restart_offers) = history_recovery::startup_with_registry(&mut store, &mut summaries, Some(&state.providers), "Application lost its live connection. This Turn was interrupted; unfinished content was not saved.", now())?;
            state.projects=projects;
            state.settings=settings;
            if let Some(draft) = state.draft.as_mut() { default_runtime_mode::start(draft, &state.providers, &state.settings); }
            state.sequence=background_task_store::recover(&store, sequence)?;
            for (session_id, offer) in restart_offers {
                if !summaries.iter().any(|s| s.id == session_id && s.side_chat_parent_id.is_some()) {
                    state.live_mut(&session_id).restart_offer = Some(offer);
                }
            }
            owned=runtimes;
            for (mut summary,(next_turn,next_item)) in summaries.into_iter().zip(positions) {
                default_runtime_mode::offered(&state.providers, &mut summary);
                state.order.push(summary.id.clone());
                state.sessions.insert(summary.id.clone(), SessionState::from_summary(summary, next_turn, next_item));
            }
            // A parent shows the tasks it delegated that still run (GEN-69).
            let parents: Vec<String> = state.running_tasks.parents().map(str::to_owned).collect();
            for parent in parents {
                let shown = state.running_tasks.shown_for_parent(&parent);
                if let Some(session) = state.sessions.get_mut(&parent) { session.summary.running_delegated_tasks = shown; }
            }
            if let Some(storage) = &mut state.storage { storage.path = store.path.to_string_lossy().into_owned(); }
            Ok(store)
        });
        match loaded {
            Ok(store) => {
                if let Some(log) = error_log.as_ref().filter(|_| store.rewrite_failed) {
                    log.record(LocalError::StorageSpace);
                }
                state.store = Some(store);
            }
            Err(error) => {
                if let Some(log) = &error_log {
                    log.record(LocalError::StorageOpen);
                }
                state.storage = Some(StorageState {
                    path: path.unwrap_or_else(|| ":memory:".into()),
                    error: Some(error),
                    fault: Some(StorageFault::Unreadable),
                })
            }
        }
        if !owned.is_empty() && state.store.is_some() {
            state.runtime_recovery_error = Some(RuntimeRecovery::Cleaning);
        }
        state.remember_provider_updates();
        #[cfg(feature = "measure")]
        let ready = serde_json::json!({
            "storeAvailable": state.store.is_some(),
            "sessions": state.order.len(),
        });
        let recover_runtimes =
            (!owned.is_empty() && state.store.is_some()).then(|| state.providers.clone());
        let turn_checkpoint_store = turn_changes::open_checkpoint_store(
            state
                .store
                .as_ref()
                .filter(|_| state.storage.is_some())
                .and_then(|store| store.path.parent()),
        );
        let provider_log = managed_workspace_root
            .as_deref()
            .and_then(Path::parent)
            .filter(|_| state.store.is_some())
            .and_then(provider_log::ProviderLog::start);
        let engine = Self(Arc::new(Inner {
            provider_log,
            search_index: Default::default(),
            find_counts: Default::default(),
            workspace_reads: workspace_files::WorkspaceReads::default(),
            workspace_readers: Arc::default(),
            agent_credentials: Arc::default(),
            turn_checkpoint_store,
            state: measurement::EngineLock::new(state),
            #[cfg(test)]
            queue_start_hook: Mutex::new(None),
            #[cfg(test)]
            admission_folder_hook: Mutex::new(None),
            #[cfg(test)]
            branch_switch_hook: Mutex::new(None),
            #[cfg(test)]
            branch_checkout_limits: Mutex::new(None),
            #[cfg(test)]
            panic_under_lock: std::sync::atomic::AtomicBool::new(false),
            updates,
            waited,
            maintenance_launch: tokio::sync::Notify::new(),
            maintenance_launch_waiters: AtomicUsize::new(0),
            maintenance_checks: tokio::sync::Notify::new(),
            batch_end: AtomicU32::new(0),
            recovery_worker: Mutex::new(None),
            fixture_workspace: workspace,
            // Resolved like the store's folder, so the folders Git reports match it.
            worktree_root: managed_workspace_root
                .as_deref()
                .and_then(Path::parent)
                .map(|directory| {
                    bytebite_code_contracts::path_spelling::canonical(directory)
                        .unwrap_or_else(|_| directory.to_path_buf())
                        .join("worktrees")
                }),
            managed_workspace_root,
            provider_home_root,
            error_log,
        }));
        engine.reconcile_worktree_launches();
        // Before anything is admitted: a task whose child a restart left
        // with nothing to do settles, and its result waits in its parent's
        // queue (GEN-69).
        engine.recover_delegated_tasks();
        if let Some(providers) = recover_runtimes {
            // Keep the single-store lock until the recovery worker has finished.
            let inner = engine.0.clone();
            let worker = std::thread::spawn(move || {
                let mut first_error = None;
                for (id, token, provider_instance) in owned {
                    let result = providers
                        .reaper(&provider_instance)
                        .ok_or_else(|| {
                            format!("Provider instance '{provider_instance}' is unavailable")
                        })
                        .and_then(|provider| provider.reap_runtime(&token))
                        .and_then(|()| {
                            let mut state = inner.lock_state()?;
                            state
                                .store
                                .as_mut()
                                .ok_or("History is unavailable")?
                                .remove_runtime(&id, &provider_instance)
                        });
                    if let Err(error) = result {
                        // Each owner is independent. Keep failed rows for retry,
                        // and keep admission closed until the whole pass finishes.
                        first_error.get_or_insert(error);
                    }
                }
                let engine = Engine(inner.clone());
                if first_error.is_some() {
                    engine.record_local_error(LocalError::Recovery);
                }
                let Ok(mut state) = inner.lock_state() else {
                    return;
                };
                engine.publish(
                    &mut state,
                    EntityUpdate::RuntimeRecoveryChanged {
                        error: first_error.map(|error| {
                            format!("Could not clean up previous provider work: {error}")
                        }),
                    },
                );
                engine.recheck_command_catalogs_after_recovery(&mut state);
            });
            *engine
                .0
                .recovery_worker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(worker);
        }
        // Space a Quit or a crash left to return.
        if let Ok(mut state) = engine.0.lock_state() {
            engine.return_freed_space(&mut state);
        }
        #[cfg(feature = "measure")]
        measurement::record_event("startup.engineReady", None, None, None, Some(ready));
        engine
    }
    #[cfg(any(test, feature = "diagnostics"))]
    fn diagnostic_sessions(state: &State) -> Result<Vec<Session>, String> {
        let mut saved = state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .load_history()?
            .sessions;
        for session in &mut saved {
            if let Some(current) = state.sessions.get(&session.id) {
                session.queue = current.summary.queue.clone();
                session.project_id = current.summary.project_id.clone();
                session.pinned = current.summary.pinned;
                session.unread = current.summary.unread;
                session.title = current.summary.title.clone();
                session.last_activity_at_ms = current.summary.last_activity_at_ms;
                session.provider_conversation_reference =
                    current.summary.provider_conversation_reference.clone();
                for item in &current.detail.items {
                    if let Some(saved) = session.items.iter_mut().find(|saved| saved.id == item.id)
                    {
                        let mut materialized = item.clone();
                        if !materialized.completed
                            && let Some(work) = &mut materialized.work
                            && let Some(tail) = current.live_outputs.get(&item.id)
                        {
                            work.output = tail.materialize();
                        }
                        *saved = materialized;
                    }
                }
                for request in &current.detail.requests {
                    if let Some(saved) = session
                        .requests
                        .iter_mut()
                        .find(|saved| saved.id == request.id)
                    {
                        *saved = request.clone();
                    }
                }
            }
        }
        Ok(saved)
    }
    #[cfg(any(test, feature = "diagnostics"))]
    pub fn snapshot(&self) -> HistorySnapshot {
        // Diagnostics read the last state even after a failure.
        let s = self
            .0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (sessions, storage) = match Self::diagnostic_sessions(&s) {
            Ok(sessions) => (sessions, s.storage.clone()),
            Err(error) if s.store.is_some() => (
                vec![],
                Some(StorageState {
                    path: s
                        .storage
                        .as_ref()
                        .map(|s| s.path.clone())
                        .unwrap_or_else(|| ":memory:".into()),
                    error: Some(format!("History diagnostic read failed: {error}")),
                    fault: Some(StorageFault::Unreadable),
                }),
            ),
            Err(_) => (vec![], s.storage.clone()),
        };
        HistorySnapshot {
            sequence: s.sequence,
            sessions,
            draft: s.draft.clone(),
            storage,
        }
    }
    #[cfg(any(test, feature = "diagnostics"))]
    pub fn detail(&self, session_id: &str) -> Result<SessionDetail, String> {
        let s = self.0.lock_state()?;
        Ok(SessionDetail {
            sequence: s.sequence,
            session: Self::diagnostic_sessions(&s)?
                .into_iter()
                .find(|session| session.id == session_id)
                .ok_or("Session not found")?,
        })
    }
    /// A client that receives commands and events on independent queues can
    /// wait for this revision without cloning the session list or settings.
    pub fn event_sequence(&self) -> Result<u32, String> {
        Ok(self.0.lock_state()?.sequence)
    }
    /// A first-message receipt can predate an archive or the current event
    /// subscription. The UI cannot infer availability from a missing event.
    pub fn session_is_active(&self, id: &str) -> Result<bool, String> {
        let state = self.0.lock_state()?;
        Ok(state
            .sessions
            .get(id)
            .is_some_and(|s| s.summary.archive.is_none()))
    }

    pub fn read_settings(&self) -> Result<SettingsSnapshot, String> {
        let state = self.0.lock_state()?;
        if state.store.is_none() {
            return Err("Settings are unavailable because the store could not be opened".into());
        }
        Ok(SettingsSnapshot {
            sequence: state.sequence,
            settings: state.settings.values().cloned().collect(),
        })
    }
    pub fn subscribe(&self) -> Subscription {
        // After a failure the renderer still gets the last state to show;
        // every command it sends is then refused with the restart message.
        let state = self
            .0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Subscription {
            snapshot: state.snapshot(),
            events: self.0.updates.subscribe(),
        }
    }
    /// One change can publish several events. Until a subscriber has the event
    /// with this sequence, the rest of them follow at once.
    pub fn published_batch_end(&self) -> u32 {
        self.0.batch_end.load(Ordering::Acquire)
    }
    fn record_local_error(&self, error: LocalError) {
        if let Some(log) = &self.0.error_log {
            log.record(error);
        }
    }
    fn storage_failed(state: &State) -> bool {
        state.storage.as_ref().is_some_and(|s| s.error.is_some())
    }
    /// Committed history may be read: storage is healthy or only a write was refused.
    fn history_readable(state: &State) -> bool {
        state
            .storage
            .as_ref()
            .is_none_or(|s| s.error.is_none() || s.fault == Some(StorageFault::WriteFailed))
    }
    fn fail_storage(&self, state: &mut State, error: &str) {
        self.record_local_error(LocalError::StorageWrite);
        // A write refused after history became unreadable leaves it unreadable.
        let fault = if Self::history_readable(state) {
            StorageFault::WriteFailed
        } else {
            StorageFault::Unreadable
        };
        self.fail_storage_operation(state, "write", error, fault);
    }
    fn fail_storage_read(&self, state: &mut State, error: &str) {
        self.record_local_error(LocalError::StorageRead);
        self.fail_storage_operation(state, "read", error, StorageFault::Unreadable);
    }
    /// A read failed while a write fault is already exposed: keep that error and
    /// stop serving history, as a read failure on healthy storage would.
    fn fail_storage_read_after_write(&self, state: &mut State) {
        self.record_local_error(LocalError::StorageRead);
        if let Some(mut storage) = state.storage.clone() {
            storage.fault = Some(StorageFault::Unreadable);
            self.publish(state, EntityUpdate::StorageChanged { storage });
        }
    }
    fn fail_storage_operation(
        &self,
        state: &mut State,
        operation: &str,
        error: &str,
        fault: StorageFault,
    ) {
        let storage = StorageState {
            path: state
                .storage
                .as_ref()
                .map(|s| s.path.clone())
                .unwrap_or_else(|| ":memory:".into()),
            error: Some(format!("History {operation} failed: {error}")),
            fault: Some(fault),
        };
        state.stop_live_work();
        wake_launch_waiters(&self.0);
        self.0.maintenance_checks.notify_waiters();
        self.publish(state, EntityUpdate::StorageChanged { storage });
        let checking: Vec<_> = state
            .provider_checks
            .values()
            .filter(|check| check.checking)
            .cloned()
            .collect();
        for mut check in checking {
            check.checking = false;
            check.availability = None;
            check.catalog_revision = None;
            check.failure = Some(bytebite_code_contracts::ProviderCheckFailure::Failed);
            check.error = Some("History is unavailable; provider check stopped".into());
            self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        }
    }
    fn sequence_exhausted(state: &mut State) {
        if let Some(local) = &state.local_sessions {
            local.invalidate();
        }
        state.storage = Some(StorageState {
            path: state
                .storage
                .as_ref()
                .map(|storage| storage.path.clone())
                .unwrap_or_else(|| ":memory:".into()),
            error: Some("History sequence exhausted".into()),
            fault: Some(StorageFault::Unreadable),
        });
        state.stop_live_work();
    }
    /// Durable and live history use the same sequence for local and remote readers.
    fn broadcast_update(&self, state: &mut State, update: EngineUpdate) {
        self.broadcast_update_with_wait(state, update, true);
    }

    fn broadcast_update_with_wait(
        &self,
        state: &mut State,
        update: EngineUpdate,
        wait_relevant: bool,
    ) {
        if let Some(local) = &state.local_sessions {
            local.observe(state, &update);
        }
        let sequence = state.sequence;
        state
            .remote_updates
            .observe(sequence, &update, &state.sessions);
        let event = EngineEvent { sequence, update };
        // A wait subscribes before its first read under the lock held here,
        // so one that subscribes later reads this change itself. It only
        // needs the compact lifecycle part: never clone a Session's summary,
        // queued text or preview, and skip last-activity-only bumps.
        if wait_relevant
            && self.0.waited.receiver_count() > 0
            && ends_waits(&event.update)
            && let Some(signal) = compact_wait_update(&event.update)
        {
            let _ = self.0.waited.send(EngineEvent {
                sequence,
                update: signal,
            });
        }
        if matches!(
            event.update,
            EngineUpdate::ProviderCheckChanged { .. }
                | EngineUpdate::ProviderCheckRemoved { .. }
                | EngineUpdate::StorageChanged { .. }
        ) {
            self.0.maintenance_checks.notify_waiters();
        }
        if matches!(event.update, EngineUpdate::StorageChanged { .. }) {
            wake_launch_waiters(&self.0);
        }
        let _ = self.0.updates.send(event);
    }
    /// Publish an unsaved engine-wide projection: no entity row, no receipt.
    fn publish_projection(&self, state: &mut State, update: EngineUpdate) {
        let Some(sequence) = state.sequence.checked_add(1) else {
            Self::sequence_exhausted(state);
            return;
        };
        state.sequence = sequence;
        self.broadcast_update(state, update);
    }
    fn publish(&self, state: &mut State, update: EntityUpdate) {
        let Some(sequence) = state.sequence.checked_add(1) else {
            Self::sequence_exhausted(state);
            return;
        };
        state.sequence = sequence;
        let wait_relevant = match &update {
            EntityUpdate::SessionChanged { session } => {
                session.archive.is_some()
                    || state.sessions.get(&session.id).is_none_or(|previous| {
                        !session_changed_only_activity(&previous.summary, session)
                    })
            }
            _ => true,
        };
        let wire = match update {
            EntityUpdate::ItemChanged { .. } => {
                let (session_id, item_id, turn_id, kind, completed) = match &update {
                    EntityUpdate::ItemChanged { session_id, item } => (
                        session_id.clone(),
                        item.id.clone(),
                        item.turn_id.clone(),
                        item.kind,
                        item.completed,
                    ),
                    _ => unreachable!(),
                };
                state.apply_owned(update).and_then(|()| {
                    // An unsaved change leaves the saved row as the running
                    // Item's live header was projected from, so a live-only
                    // change (a child's progress) reads no history.
                    let cached = state
                        .sessions
                        .get(&session_id)
                        .filter(|_| !completed)
                        .and_then(|session| session.live_headers.get(&item_id))
                        .cloned();
                    let projected = match cached {
                        Some(header) => header,
                        None => state
                            .store
                            .as_ref()
                            .ok_or("History is unavailable")?
                            .stored_item(&session_id, &turn_id, &item_id, kind, completed)
                            .map_err(|e| e.message)?,
                    };
                    let projected = history_live::live_item(state, &session_id, projected)
                        .map_err(|e| e.message)?;
                    if !completed {
                        state
                            .sessions
                            .get_mut(&session_id)
                            .ok_or("Session is missing")?
                            .live_headers
                            .insert(item_id, projected.clone());
                    }
                    Ok(EngineUpdate::ItemChanged {
                        session_id,
                        item: Box::new(projected),
                    })
                })
            }
            update => state
                .apply(&update)
                .and_then(|()| -> Result<EngineUpdate, String> {
                    Ok(match update {
                        EntityUpdate::ProviderProfilesChanged {
                            profiles: active, ..
                        } => EngineUpdate::ProviderProfilesChanged { profiles: active },
                        EntityUpdate::RemovedProvidersChanged { removed } => {
                            EngineUpdate::RemovedProvidersChanged { removed }
                        }
                        EntityUpdate::ProviderCheckRemoved { provider_instance } => {
                            EngineUpdate::ProviderCheckRemoved { provider_instance }
                        }
                        EntityUpdate::ProviderCheckChanged { check } => {
                            EngineUpdate::ProviderCheckChanged { check }
                        }
                        EntityUpdate::SettingChanged { setting } => {
                            EngineUpdate::SettingChanged { setting }
                        }
                        EntityUpdate::SettingRemoved { key } => {
                            EngineUpdate::SettingRemoved { key }
                        }
                        EntityUpdate::ProjectChanged { project } => {
                            EngineUpdate::ProjectChanged { project }
                        }
                        EntityUpdate::ProjectRemoved { project_id } => {
                            EngineUpdate::ProjectRemoved { project_id }
                        }
                        EntityUpdate::SessionRemoved { session_id } => {
                            EngineUpdate::SessionRemoved { session_id }
                        }
                        EntityUpdate::SessionChanged { session } => {
                            state.session_update(&session.id)?
                        }
                        EntityUpdate::TurnChanged { session_id, turn } => {
                            let store = state.store.as_ref().ok_or("History is unavailable")?;
                            let projected = store
                                .read_one_turn(&session_id, &turn.id)
                                .map_err(|e| e.message)?;
                            EngineUpdate::TurnChanged {
                                session_id,
                                turn: Box::new(projected),
                            }
                        }
                        EntityUpdate::ItemChanged { .. } => unreachable!(),
                        EntityUpdate::RequestChanged {
                            session_id,
                            request,
                        } => {
                            let store = state.store.as_ref().ok_or("History is unavailable")?;
                            let history = store
                                .read_one_request(&session_id, &request.turn_id, &request.id)
                                .map_err(|e| e.message)?;
                            EngineUpdate::RequestChanged {
                                session_id,
                                request: (request.status == RequestStatus::Pending)
                                    .then(|| Box::new(request)),
                                history: Box::new(history),
                            }
                        }
                        EntityUpdate::ContentAppended {
                            session_id,
                            item_id,
                            field,
                            fragment,
                            trim_start_bytes,
                        } => {
                            let session = state
                                .sessions
                                .get_mut(&session_id)
                                .ok_or("Session is missing")?;
                            let (previous_revision, value, output_dropped_bytes) =
                                history_live::project_live_append(
                                    session,
                                    &item_id,
                                    &state.epoch,
                                    field,
                                )?;
                            EngineUpdate::ContentAppended {
                                session_id,
                                item_id,
                                field,
                                previous_revision,
                                value,
                                fragment,
                                trim_start_bytes,
                                output_dropped_bytes,
                            }
                        }
                        EntityUpdate::BackgroundTaskChanged { session_id, record } => {
                            EngineUpdate::BackgroundTaskChanged {
                                session_id,
                                task: Box::new(record.task),
                            }
                        }
                        EntityUpdate::DraftChanged { draft } => {
                            EngineUpdate::DraftChanged { draft }
                        }
                        EntityUpdate::StorageChanged { storage } => {
                            EngineUpdate::StorageChanged { storage }
                        }
                        EntityUpdate::RuntimeRecoveryChanged { error } => {
                            EngineUpdate::RuntimeRecoveryChanged { error }
                        }
                    })
                }),
        };
        match wire {
            Ok(update) => self.broadcast_update_with_wait(state, update, wait_relevant),
            Err(error) if !Self::storage_failed(state) => self.fail_storage_read(state, &error),
            Err(_) => {}
        }
    }
    fn publish_control(&self, state: &mut State, session_id: String, runtime_present: bool) {
        let Some(sequence) = state.sequence.checked_add(1) else {
            Self::sequence_exhausted(state);
            return;
        };
        state.sequence = sequence;
        let _ = self.0.updates.send(EngineEvent {
            sequence: state.sequence,
            update: EngineUpdate::SessionControlChanged {
                has_background_tasks: Some(state.has_background_tasks(&session_id)),
                has_background_agents: Some(state.has_background_agents(&session_id)),
                waiting_for_background_tasks: Some(state.waiting_for_background_tasks(&session_id)),
                session_id,
                runtime_present,
            },
        });
        wake_launch_waiters(&self.0);
    }
    fn publish_overview(&self, state: &mut State, session_id: String, turn_id: String) -> bool {
        let result = state
            .store
            .as_ref()
            .ok_or("History is unavailable".to_string())
            .and_then(|store| {
                store
                    .read_one_turn(&session_id, &turn_id)
                    .map_err(|error| error.message)
            });
        let turn = match result {
            Ok(turn) => turn,
            Err(error) => {
                self.fail_storage_read(state, &error);
                return false;
            }
        };
        let Some(sequence) = state.sequence.checked_add(1) else {
            Self::sequence_exhausted(state);
            return false;
        };
        state.sequence = sequence;
        self.broadcast_update(
            state,
            EngineUpdate::TurnChanged {
                session_id,
                turn: Box::new(turn),
            },
        );
        true
    }
    /// Prepare changed entities, commit the saved subset, then expose live changes.
    /// A failed commit has no memory rollback to perform and emits no unsaved success.
    fn transition(
        &self,
        state: &mut State,
        changes: Vec<EntityUpdate>,
        receipt: Option<&CommandReceipt>,
        durable: bool,
    ) -> bool {
        self.transition_recording(state, changes, receipt, durable, None)
    }
    /// [`Self::transition`] that also commits an agent request's first
    /// receipt (GEN-300) and its delegated tasks (GEN-69) in the same
    /// transaction. A result delivery the change ends unstarted is disposed
    /// in it; once it commits, a child Session it lets settle settles its
    /// task (`delegated_tasks`), new work it gives a Session waiting to be
    /// archived once its tasks end ends that request (`session_archive`),
    /// and a Request it opens in a running task's child is told to the
    /// parent's agent (`child_request_notices`).
    fn transition_recording(
        &self,
        state: &mut State,
        changes: Vec<EntityUpdate>,
        receipt: Option<&CommandReceipt>,
        durable: bool,
        agent: Option<&history_store::AgentRecords<'_>>,
    ) -> bool {
        let children = delegated_children::ChildChanges::of(state, &changes);
        let waits = subagent_wait::WaitChanges::of(state, &changes);
        let notices = child_request_notices::NoticeChanges::of(
            state,
            &changes,
            agent.map_or(&[][..], |agent| &agent.tasks),
        );
        // The parents whose running tasks the commit may change.
        let task_parents: Vec<String> = agent.map_or_else(Vec::new, |agent| {
            agent
                .tasks
                .iter()
                .map(|task| task.parent_session_id.clone())
                .collect()
        });
        if !durable {
            let committed = self.commit_transition(state, changes, receipt, durable, agent, None);
            if committed {
                self.show_running_tasks(state, task_parents);
                self.show_delegated_children(state, children);
                self.show_subagent_waits(state, waits);
                self.tell_parents(state, notices);
            }
            return committed;
        }
        let explicit = agent.map_or(&[][..], |agent| &agent.tasks);
        let disposed = match delegated_tasks::disposals(state, &changes, explicit) {
            Ok(disposed) => disposed,
            Err(error) => {
                self.fail_storage_read(state, &error);
                return false;
            }
        };
        let settling = delegated_tasks::settling_children(state, &changes);
        let archive_requests = session_archive::archive_requests_ended(state, &changes);
        let committed = if disposed.is_empty() {
            self.commit_transition(state, changes, receipt, durable, agent, None)
        } else {
            let records = history_store::AgentRecords {
                request: agent.and_then(|agent| agent.request),
                tasks: explicit.iter().cloned().chain(disposed).collect(),
            };
            self.commit_transition(state, changes, receipt, durable, Some(&records), None)
        };
        if committed && !settling.is_empty() && !state.closing {
            self.settle_delegated_tasks(state, &settling);
        }
        if committed {
            for session_id in archive_requests {
                self.end_archive_request(state, &session_id);
            }
            self.show_running_tasks(state, task_parents);
            self.show_delegated_children(state, children);
            self.show_subagent_waits(state, waits);
            self.tell_parents(state, notices);
        }
        committed
    }
    fn commit_transition(
        &self,
        state: &mut State,
        changes: Vec<EntityUpdate>,
        receipt: Option<&CommandReceipt>,
        durable: bool,
        agent: Option<&history_store::AgentRecords<'_>>,
        opening: Option<(&str, &str)>,
    ) -> bool {
        let queue_waiting_before: HashMap<_, _> = changes
            .iter()
            .filter_map(|change| match change {
                EntityUpdate::SessionChanged { session }
                    if state
                        .runtime(&session.id)
                        .and_then(|runtime| runtime.attachment.as_ref())
                        .is_some_and(|attachment| attachment.queue_waits_for_tasks) =>
                {
                    Some((
                        session.id.clone(),
                        state.waiting_for_background_tasks(&session.id),
                    ))
                }
                _ => None,
            })
            .collect();
        let explicit: HashSet<_> = changes
            .iter()
            .filter_map(|update| match update {
                EntityUpdate::TurnChanged { session_id, turn } => {
                    Some((session_id.clone(), turn.id.clone()))
                }
                _ => None,
            })
            .collect();
        // A committed Session change may arm or clear its usage-limit wake
        // (GEN-72) or its compaction wake (GEN-73).
        let wake_sessions: Vec<String> = changes
            .iter()
            .filter_map(|change| match change {
                EntityUpdate::SessionChanged { session } => Some(session.id.clone()),
                EntityUpdate::SessionRemoved { session_id } => Some(session_id.clone()),
                _ => None,
            })
            .collect();
        let mut overviews = Vec::new();
        let mut seen = HashSet::new();
        if durable {
            let result = (|| -> Result<(), String> {
                let store = state.store.as_ref().ok_or("History is unavailable")?;
                for update in &changes {
                    let affected = match update {
                        // A child's work is in none of its parent Turn's overview fields, so it
                        // never rebuilds or rebroadcasts that Turn (GEN-68).
                        EntityUpdate::ItemChanged { item, .. } if item.child_item_id.is_some() => {
                            None
                        }
                        EntityUpdate::ItemChanged { session_id, item } => {
                            let previous: Option<(String,bool)> = store.connection.query_row_prepared(
                                "SELECT kind,completed FROM paging_items WHERE session_id=?1 AND id=?2",
                                params![session_id,item.id], |row|Ok((row.get(0)?,row.get(1)?)),
                            ).optional().map_err(|error|error.to_string())?;
                            let kind = serde_json::to_string(&item.kind)
                                .map_err(|error| error.to_string())?;
                            let changed = previous.is_none_or(|(old_kind, completed)| {
                                old_kind != kind || completed != item.completed
                            }) || item.kind == ItemKind::UserMessage
                                || (item.kind == ItemKind::AssistantMessage && item.completed);
                            changed.then(|| (session_id.clone(), item.turn_id.clone()))
                        }
                        EntityUpdate::RequestChanged {
                            session_id,
                            request,
                        } => {
                            let exists: bool = store
                                .connection
                                .query_row_prepared(
                                    "SELECT EXISTS(SELECT 1 FROM paging_requests WHERE id=?1)",
                                    [&request.id],
                                    |row| row.get(0),
                                )
                                .map_err(|error| error.to_string())?;
                            (!exists).then(|| (session_id.clone(), request.turn_id.clone()))
                        }
                        _ => None,
                    };
                    if let Some(key) = affected
                        && !explicit.contains(&key)
                        && seen.insert(key.clone())
                    {
                        overviews.push(key);
                    }
                }
                Ok(())
            })();
            if let Err(error) = result {
                self.fail_storage_read(state, &error);
                return false;
            }
        }
        // Only a committed batch is prepared, and only preparation adds these events.
        let continued = if durable || receipt.is_some() {
            history_projection::continued_live_bodies(state, &changes)
        } else {
            HashMap::new()
        };
        let continued_events = continued
            .values()
            .map(|link| link.event_count())
            .sum::<usize>();
        let event_count = u32::try_from(overviews.len() + continued_events)
            .map_err(|_| "History sequence exhausted")
            .and_then(|initial| {
                changes.iter().try_fold(initial, |count, update| {
                    let pieces = match update {
                        EntityUpdate::ContentAppended { fragment, .. } => {
                            live_fragments::piece_count(fragment)?
                        }
                        _ => 1,
                    };
                    count
                        .checked_add(pieces)
                        .ok_or("History sequence exhausted")
                })
            });
        let sequence = match event_count.and_then(|count| {
            state
                .sequence
                .checked_add(count)
                .ok_or("History sequence exhausted")
        }) {
            Ok(sequence) => sequence,
            Err(error) => {
                self.fail_storage(state, error);
                return false;
            }
        };
        if durable || receipt.is_some() {
            // A deleted Session's read identities go only once its deletion is committed: a
            // failed commit leaves it live and still bound to the folder it first read.
            let removed: Vec<String> = changes
                .iter()
                .filter_map(|change| match change {
                    EntityUpdate::SessionRemoved { session_id } => Some(session_id.clone()),
                    _ => None,
                })
                .collect();
            let result = match state.store.as_ref() {
                Some(store) => {
                    store.commit_with(sequence, changes, receipt, agent, |store, changes| {
                        state.record_fork_bindings(store, &changes)?;
                        if let Some((id, prefix)) = opening {
                            store
                                .connection
                                .execute(
                                    "INSERT INTO side_chat_openings VALUES (?1,?2)",
                                    params![id, prefix],
                                )
                                .map_err(|e| e.to_string())?;
                        }
                        history_projection::prepare(state, store, changes, &overviews, continued)
                    })
                }
                None => Err(history_store::CommitError::Write(
                    "History is unavailable".into(),
                )),
            };
            match result {
                Ok(events) => {
                    if let Some(agent) = agent {
                        state.running_tasks.record(&agent.tasks);
                    }
                    for session_id in &removed {
                        self.0.workspace_reads.forget(session_id);
                    }
                    self.0.batch_end.store(sequence, Ordering::Release);
                    for event in events {
                        if let Err(error) = event.publish(self, state) {
                            self.fail_storage_read(state, &error);
                            return false;
                        }
                    }
                    if !removed.is_empty() {
                        self.return_freed_space(state);
                    }
                    for session_id in removed {
                        self.remove_restart(state, &session_id);
                        self.end_archive_request(state, &session_id);
                        state.cancel_title(&session_id);
                    }
                    for (session_id, was_waiting) in queue_waiting_before {
                        self.publish_queue_waiting_change(state, session_id, was_waiting);
                    }
                    self.sync_limit_wakes(state, wake_sessions.iter().map(String::as_str));
                    self.sync_compaction_wakes(state, wake_sessions.iter().map(String::as_str));
                    return true;
                }
                Err(history_store::CommitError::Write(error)) => {
                    self.fail_storage(state, &error);
                    return false;
                }
                Err(history_store::CommitError::Projection(error)) => {
                    self.fail_storage_read(state, &error);
                    return false;
                }
            }
        }
        self.0.batch_end.store(sequence, Ordering::Release);
        for change in changes {
            match change {
                EntityUpdate::ContentAppended {
                    session_id,
                    item_id,
                    field,
                    fragment,
                    trim_start_bytes,
                } if !live_fragments::fits_one_piece(&fragment) => {
                    for (piece, trim_start_bytes) in
                        live_fragments::pieces(&fragment, trim_start_bytes)
                    {
                        self.publish(
                            state,
                            EntityUpdate::ContentAppended {
                                session_id: session_id.clone(),
                                item_id: item_id.clone(),
                                field,
                                fragment: piece.into(),
                                trim_start_bytes,
                            },
                        );
                        if Self::storage_failed(state) {
                            return false;
                        }
                    }
                }
                change => self.publish(state, change),
            }
            if Self::storage_failed(state) {
                return false;
            }
        }
        for (session, turn) in overviews {
            if !self.publish_overview(state, session, turn) {
                return false;
            }
        }
        for (session_id, was_waiting) in queue_waiting_before {
            self.publish_queue_waiting_change(state, session_id, was_waiting);
        }
        self.sync_limit_wakes(state, wake_sessions.iter().map(String::as_str));
        self.sync_compaction_wakes(state, wake_sessions.iter().map(String::as_str));
        true
    }
    fn begin_admission(
        state: &mut State,
        engine: Weak<Inner>,
        provider: Arc<dyn Provider>,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        session_id: Option<&str>,
        queued: Option<(String, String)>,
    ) -> Result<(AdmissionGuard, AdmissionWorker), String> {
        let id = id();
        let (cancel, mut cancellation) = watch::channel(false);
        let (finished, completion) = watch::channel(false);
        let saved_target = session_id
            .and_then(|id| state.sessions.get(id))
            .map(|session| {
                (
                    state.providers.clone(),
                    session.summary.provider_instance.clone(),
                    session.summary.provider_config_home.clone(),
                )
            });
        let queue_head = queued.is_some();
        #[cfg(test)]
        let folder_hook = engine
            .upgrade()
            .and_then(|inner| inner.admission_folder_hook.lock().unwrap().clone());
        // A Session mount or named profile can stall both metadata reads.
        // They run on a blocking thread, raced against cancellation, so Stop
        // and Quit detach a stalled read instead of waiting on it.
        let check_workspace = workspace.clone();
        let check_target = Arc::new(move || {
            #[cfg(test)]
            if let Some(hook) = &folder_hook {
                hook();
            }
            if let Some((providers, instance, expected_home)) = saved_target.as_ref()
                && providers
                    .for_saved_binding(instance, &check_workspace, expected_home)
                    .is_none()
            {
                return Some(AdmissionResult::SavedTargetUnavailable(
                    Obstacle::ProviderInstanceUnavailable.refusal(),
                ));
            }
            // A new Session has no saved binding to check, but its workspace
            // still has to exist unchanged before and after the version probe.
            if directory_identity::directory_unchanged(&check_workspace) {
                return None;
            }
            let reason = "The session workspace no longer exists or has changed";
            let message = if queue_head {
                reason.into()
            } else {
                format!("{reason}: {}", check_workspace.display())
            };
            Some(AdmissionResult::SavedTargetUnavailable(message))
        });
        let checked = move || {
            let check = check_target.clone();
            async move {
                tokio::task::spawn_blocking(move || check())
                    .await
                    .unwrap_or_else(|_| {
                        Some(AdmissionResult::Unavailable(
                            "Provider version check failed unexpectedly".into(),
                        ))
                    })
            }
        };
        let admit = async move {
            tokio::select! {
                biased;
                _ = cancellation.changed() => AdmissionResult::Cancelled,
                result = async {
                    if let Some(obstacle) = checked().await {
                        return obstacle;
                    }
                    let result = provider.clone().prepare_version_owned(workspace.clone(), registry).await;
                    checked().await.unwrap_or(AdmissionResult::Completed(result))
                } => result,
            }
        };
        // The version is usually known already, which is not worth a thread
        // and a runtime for each message. The caller blocks until the check
        // ends, so a runtime with a single thread, or none, cannot run it.
        let shared = tokio::runtime::Handle::try_current()
            .ok()
            .filter(|runtime| {
                runtime.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
            });
        let worker = if let Some(runtime) = shared {
            let (result, receiver) = std::sync::mpsc::sync_channel(1);
            runtime.spawn(async move {
                let _ = result.send(admit.await);
            });
            AdmissionWorker::Task(receiver)
        } else {
            let thread = std::thread::Builder::new()
                .name("provider-admission".into())
                .spawn(move || {
                    let runtime = match tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        Ok(runtime) => runtime,
                        Err(error) => {
                            return AdmissionResult::Unavailable(format!(
                                "Could not start provider version check: {error}"
                            ));
                        }
                    };
                    let result = runtime.block_on(admit);
                    // The default compatibility check can be a blocking, non-process
                    // callback. It must not retain the store or delay shutdown.
                    runtime.shutdown_background();
                    result
                })
                .map_err(|error| format!("Could not start provider version check: {error}"))?;
            AdmissionWorker::Thread(thread)
        };
        state.admissions.insert(
            id.clone(),
            Admission {
                session_id: session_id.map(str::to_owned),
                cancel,
                finished: completion,
                queued,
            },
        );
        Ok((
            AdmissionGuard {
                id,
                engine,
                finished,
            },
            worker,
        ))
    }
    fn finish_admission(worker: AdmissionWorker) -> AdmissionResult {
        match worker {
            // The check needs this runtime, so a caller on one of its workers
            // gives up its place while it waits.
            AdmissionWorker::Task(result) => {
                tokio::task::block_in_place(|| result.recv().map_err(drop))
            }
            AdmissionWorker::Thread(thread) => thread.join().map_err(drop),
        }
        .unwrap_or_else(|()| {
            AdmissionResult::Unavailable("Provider version check failed unexpectedly".into())
        })
    }
    fn cancel_queued_admissions(state: &State, session_id: &str, entry_id: Option<&str>) {
        for admission in state.admissions.values() {
            if admission.queued.as_ref().is_some_and(|(session, entry)| {
                session == session_id && entry_id.is_none_or(|expected| expected == entry)
            }) {
                admission.cancel.send_replace(true);
            }
        }
    }
    pub fn dispatch(&self, command: Command) -> CommandReceipt {
        self.dispatch_guarded(command, None)
    }
    /// Admit a local command only while its observed target is current.
    pub fn dispatch_current(&self, command: Command, target: &LocalTarget) -> CommandReceipt {
        self.dispatch_guarded(command, Some(target))
    }
    fn dispatch_guarded(&self, command: Command, local: Option<&LocalTarget>) -> CommandReceipt {
        let command_id = command.id().to_string();
        // An internal error ends this command with a receipt, never the caller.
        // A panic under the lock poisons it, and every later command is refused.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.dispatch_prepared(command, local, None, None)
        }))
        .unwrap_or_else(|_| {
            let error = if self.0.failed() {
                ENGINE_FAILED
            } else {
                COMMAND_FAILED
            };
            Self::refused(command_id, error)
        })
    }
    fn refused(command_id: String, error: &str) -> CommandReceipt {
        CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id,
            accepted: false,
            session_id: None,
            turn_id: None,
            error: Some(error.into()),
            archive_blocker: None,
            refusal: None,
        }
    }
    /// Reads the command's folders with the lock released, then runs it under the
    /// lock once the folders it reads there are the ones read (GEN-157).
    fn dispatch_prepared(
        &self,
        command: Command,
        local: Option<&LocalTarget>,
        managed_workspace: Option<ManagedWorkspace>,
        restart_ticket: Option<String>,
    ) -> CommandReceipt {
        if let Some(target) = local
            && matches!(&command, Command::SubmitAttachedMessage { attachment_ids, .. } if !attachment_ids.is_empty())
        {
            let Ok(mut state) = self.0.lock_state() else {
                return Self::refused(command.id().into(), ENGINE_FAILED);
            };
            if !Self::answers_without_folders(&state, &command)
                && let Some(refused) = self.refuse_stale_local(
                    &mut state,
                    &attachments::message_operation(&command).0,
                    target,
                )
            {
                return refused;
            }
        }
        let images = self.command_images(&command);
        self.dispatch_reading(
            command,
            None,
            managed_workspace,
            restart_ticket,
            None,
            CommandReads {
                images,
                local,
                ..Default::default()
            },
        )
    }
    // A cached receipt still wins. Avoid waiting on a drive or decoding
    // attachments when an unconfirmed command has already lost its target.
    fn refuse_stale_local(
        &self,
        state: &mut State,
        operation: &Command,
        target: &LocalTarget,
    ) -> Option<CommandReceipt> {
        if !matches!(
            operation,
            Command::ArchiveSession { .. }
                | Command::ArchiveWithDelegatedTasks { .. }
                | Command::RestoreSession { .. }
                | Command::CancelArchiveWait { .. }
        ) && let Some(session) = operation.session_id()
            && self.load_latest_turn(state, session).is_err()
        {
            return Some(Self::refused(
                operation.id().into(),
                "History is unavailable; no command was accepted",
            ));
        }
        (!target.current(state, operation)).then(|| {
            Self::refused(
                operation.id().into(),
                if matches!(operation, Command::SaveSetting { .. }) {
                    "The saved period changed. Review the current setting and try again."
                } else if matches!(
                    operation,
                    Command::DismissProviderUpdate { .. } | Command::UpdateProviders { .. }
                ) {
                    "Provider updates changed. Review the latest results and try again."
                } else if matches!(
                    operation,
                    Command::RemoveProvider { .. } | Command::RemoveProviderProfile { .. }
                ) {
                    "Sessions using this provider changed. Review them before removing it."
                } else if matches!(operation, Command::SignInProvider { .. }) {
                    "This account changed. Check it before signing in again."
                } else {
                    "This session changed. Review it and try again."
                },
            )
        })
    }

    /// [`Self::dispatch_prepared`] for the pass after a provider check, given
    /// the worktree choice the first pass resolved (GEN-74).
    fn dispatch_reading(
        &self,
        command: Command,
        prepared: Option<PreparedVersion>,
        mut managed_workspace: Option<ManagedWorkspace>,
        restart_ticket: Option<String>,
        carried: Option<folder_reads::ResolvedLaunch>,
        mut inputs: CommandReads<'_>,
    ) -> CommandReceipt {
        let mut verified: Option<(_, PathBuf)> = None;
        let reads = &mut inputs.folders;
        for attempt in 0..=FOLDER_READ_ATTEMPTS {
            let Ok(mut state) = self.0.lock_state() else {
                return Self::refused(command.id().into(), ENGINE_FAILED);
            };
            let operation = attachments::message_operation(&command).0;
            let request = self.folder_request(&state, &operation);
            if let Some(target) = inputs.local
                && (!reads.covers(request.query())
                    || (prepared.is_some()
                        && operation
                            .session_id()
                            .and_then(|id| state.sessions.get(id))
                            .is_some_and(|s| s.summary.external_origin.is_some())))
                && !Self::answers_without_folders(&state, &command)
                && let Some(refused) = self.refuse_stale_local(&mut state, &operation, target)
            {
                return refused;
            }
            // Verify once, on the final pass after version admission. No prompt
            // can be launched on the speculative pass, and a long version probe
            // must not leave us relying on an earlier transcript snapshot.
            if prepared.is_some()
                && let Command::SendMessage { session_id, .. } = operation.as_ref()
                && !Self::answers_without_folders(&state, &command)
                && let Some(session) = state.sessions.get(session_id)
                && let Some(origin) = &session.summary.external_origin
            {
                let binding = (
                    session.summary.project_id.clone().unwrap_or_default(),
                    session.summary.provider_instance.clone(),
                    origin.clone(),
                );
                if verified.as_ref().is_none_or(|(prior, _)| prior != &binding) {
                    drop(state);
                    let Some(path) = self.verify_external(&binding.0, &binding.1, &binding.2)
                    else {
                        return Self::refused(
                            command.id().into(),
                            "The original conversation changed or cannot safely resume. Continue in the original client.",
                        );
                    };
                    verified = Some((binding, path));
                    continue;
                }
                reads.reviewed_transcript = verified.as_ref().map(|(_, path)| path.clone());
            } else {
                reads.reviewed_transcript = None;
            }
            if reads.covers(request.query()) || Self::answers_without_folders(&state, &command) {
                return self.dispatch_locked(
                    state,
                    command,
                    prepared,
                    &mut managed_workspace,
                    restart_ticket,
                    inputs,
                );
            }
            drop(state);
            if attempt == FOLDER_READ_ATTEMPTS {
                break;
            }
            *reads = folder_reads::FolderReads::read(
                request,
                &managed_workspace,
                self.0.worktree_root.as_deref(),
                carried.as_ref(),
            );
        }
        Self::refused(command.id().into(), folder_reads::FOLDERS_CHANGED)
    }
    /// A repeated command answers its saved receipt, and a closing app or a
    /// failed store refuses, before any folder is read: a stalled folder must
    /// not hold an answer that does not depend on it.
    fn answers_without_folders(state: &State, command: &Command) -> bool {
        state.closing
            || Self::storage_failed(state)
            || state
                .store
                .as_ref()
                .is_some_and(|store| !matches!(store.receipt(command.id()), Ok(None)))
    }
    /// Read a Session's latest Turn from the store when only its summary is
    /// in memory, so a command can continue or stop it. A store that does
    /// not match its counters fails reads, as any storage read does.
    fn load_latest_turn(&self, state: &mut State, session_id: &str) -> Result<(), ()> {
        let Some(session) = state
            .sessions
            .get(session_id)
            .filter(|session| session.detail.turns.is_empty() && session.next_turn != 0)
        else {
            return Ok(());
        };
        let result = state
            .store
            .as_ref()
            .ok_or("History is unavailable".to_string())
            .and_then(|store| history_canonical::action_turn(&store.connection, &session.summary))
            .and_then(|turn| {
                if u64::from(turn.position) + 1 != session.next_turn {
                    Err("Latest Turn position does not match its durable counter".into())
                } else {
                    Ok(turn)
                }
            });
        match result {
            Ok(turn) => {
                if let Some(session) = state.sessions.get_mut(session_id) {
                    session.turn(turn);
                }
                Ok(())
            }
            Err(error) => {
                self.fail_storage_read(state, &error);
                Err(())
            }
        }
    }
    fn dispatch_locked(
        &self,
        mut state: impl std::ops::DerefMut<Target = State>,
        mut command: Command,
        prepared: Option<PreparedVersion>,
        managed_workspace: &mut Option<ManagedWorkspace>,
        restart_ticket: Option<String>,
        inputs: CommandReads<'_>,
    ) -> CommandReceipt {
        #[cfg(test)]
        if self
            .0
            .panic_under_lock
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            panic!("test panic under the engine lock");
        }
        match state
            .store
            .as_ref()
            .map(|store| store.receipt(command.id()))
        {
            Some(Ok(Some(receipt))) => return receipt,
            Some(Err(error)) if !Self::storage_failed(&state) => {
                self.fail_storage_read(&mut state, &error);
            }
            _ => {}
        }
        let mut unsaved = state.unsaved_receipts.iter();
        if let Some(receipt) = unsaved.find(|receipt| receipt.command_id == command.id()) {
            return receipt.clone();
        }
        // Resolve Stop once under the admission lock. The local guard and
        // the interrupt effect must address the same Turn.
        if let Command::Interrupt {
            session_id,
            turn_id,
            ..
        } = &mut command
            && !Self::storage_failed(&state)
            && let Some(session) = state.sessions.get(session_id)
            && let Err(error) = session.resolve_interrupt(turn_id, state.store.as_ref())
        {
            self.fail_storage_read(&mut state, &error);
            return Self::refused(
                command.id().into(),
                "History is unavailable; no command was accepted",
            );
        }
        let (operation, attached) = attachments::message_operation(&command);
        let mut receipt = CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: command.id().into(),
            accepted: false,
            session_id: None,
            turn_id: None,
            error: None,
            archive_blocker: None,
            refusal: None,
        };
        // Work modes name their Session only in an accepted receipt.
        receipt.session_id = match operation.as_ref() {
            Command::ConfigureWorkModes { .. } => None,
            operation => operation.session_id().map(str::to_owned),
        };
        if Self::storage_failed(&state) {
            if let Command::SelectSession { session_id, .. } = operation.as_ref()
                && Self::history_readable(&state)
            {
                // Read-only navigation after a refused write: nothing is persisted,
                // so the unread flag stays as stored and no receipt is saved.
                if session_id
                    .as_ref()
                    .is_some_and(|id| !state.sessions.contains_key(id))
                {
                    receipt.error = Some("Session not found".into());
                } else {
                    receipt.accepted = true;
                    state.selected_session = session_id.clone();
                }
                return receipt;
            }
            receipt.error = Some("History is unavailable; no command was accepted".into());
            return receipt;
        }
        if prepared.is_none()
            && let Command::ContinueInterruptedTurn { session_id, .. } = &command
            && state.preparing_restart(session_id, command.id())
        {
            // A competing delivery must not save a refusal over this command's receipt.
            receipt.error = Some("Continuation is already being prepared.".into());
            return receipt;
        }
        // Repeat the remote admission fence after every unlocked folder or
        // provider read. Only a still-current, connected send can commit.
        if let Some(fence) = inputs.remote
            && !fence.current(&state)
        {
            return Self::refused(command.id().into(), "Remote send is stale");
        }
        // Repeat the local check after all unlocked reads, under the lock
        // used for admission. A local check loads the latest Turn if needed.
        if let Some(target) = inputs.local
            && let Some(refused) = self.refuse_stale_local(&mut state, &operation, target)
        {
            return refused;
        }
        let needs_latest = match operation.as_ref() {
            _ if inputs.local.is_some() => None,
            Command::SendMessage { session_id, .. }
            | Command::ContinueInterruptedTurn { session_id, .. }
            | Command::ResumeLimitedTurn { session_id, .. }
            | Command::CompactIdleSession { session_id, .. }
            | Command::SetLimitAutoResume { session_id, .. }
            | Command::QueueMessage { session_id, .. }
            | Command::ResumeQueue { session_id, .. }
            | Command::Interrupt { session_id, .. } => Some(session_id.as_str()),
            _ => None,
        };
        if let Some(session_id) = needs_latest
            && self.load_latest_turn(&mut state, session_id).is_err()
        {
            receipt.error = Some("History is unavailable; no command was accepted".into());
            return receipt;
        }
        let prepared_attachments = if state.closing {
            Err("Application is shutting down".into())
        } else if let Some((target, ids, text)) = attached
            && !ids.is_empty()
        {
            self.load_message_attachments(&state, target, ids, text, &inputs.images)
                .map(Some)
        } else {
            Ok(None)
        };
        let attached =
            matches!(&prepared_attachments, Ok(Some(files)) if !files.metadata.is_empty());
        let unavailable = state
            .archived_refusal(operation.as_ref())
            .or_else(|| state.side_chat_refusal(operation.as_ref()));
        // A message refused for another reason (shutdown, attachments, an
        // archived Session) starts no catalog read; that refusal is the answer.
        let may_read = prepared_attachments.is_ok() && unavailable.is_none();
        // Skills ride only with an attached message; a hidden command typed by
        // hand is refused here, with the draft kept (GEN-75).
        let message_skills = self.check_message(&mut state, &command, operation.as_ref(), may_read);
        let settings = state.followed_settings();
        let ticket = restart_ticket.as_deref();
        let decided = match (prepared_attachments, unavailable, message_skills) {
            // The archive is checked again after any provider check, so a Send
            // that raced one is refused rather than starting hidden work. It comes
            // before the message's own checks: restore first, then send.
            (Err(error), _, _) => Err(error.into()),
            (_, Some(refused), _) => Err(refused),
            (_, _, Err(error)) => Err(error.into()),
            (Ok(attachments), None, Ok(skills)) => self.decide(
                &mut state,
                operation.into_owned(),
                Given {
                    reads: &inputs.folders,
                    images: &inputs.images,
                    attachments,
                    skills,
                    checked: prepared.is_some(),
                    ticket,
                    keep_selection: inputs.keep_selection,
                    managed_workspace: &mut *managed_workspace,
                },
            ),
        };
        let mut observed_version = None;
        let decided = match (decided, &prepared) {
            (Ok(decision), None) if decision.start.is_some() => {
                return self.dispatch_after_check(
                    state,
                    command,
                    receipt,
                    decision,
                    managed_workspace,
                    restart_ticket,
                    inputs,
                );
            }
            (Ok(decision), Some(checked)) => {
                if let Some(Effect::Start { launch, .. }) = &decision.effect
                    && checked.provider_instance == launch.provider_instance
                    && let AdmissionResult::Completed(Ok(Some(version))) = &checked.result
                {
                    observed_version = Some((
                        checked.provider_instance.clone(),
                        checked.fences.check_generation,
                        version.version.clone(),
                    ));
                }
                if decision.start == Some(AdmissionPath::AgentStart) {
                    // A Side chat refused here names no Session: it opened none.
                    receipt.session_id = None;
                }
                self.admit_checked(&state, decision, checked, attached)
            }
            (decided, _) => decided,
        };
        let mut decision = match decided {
            Ok(decision) => {
                receipt.accepted = true;
                decision
            }
            Err(Refused::Recorded {
                error,
                refusal,
                archive_blocker,
                changes,
            }) => {
                receipt.error = Some(error);
                receipt.refusal = refusal;
                receipt.archive_blocker = archive_blocker;
                Decision {
                    changes,
                    ..Default::default()
                }
            }
            Err(Refused::AtOnce { error, session_id }) => {
                receipt.error = Some(error);
                receipt.session_id = session_id;
                return receipt;
            }
        };
        receipt.project_id = decision.project_id;
        receipt.provider_profile_id = decision.provider_profile_id;
        receipt.session_id = decision.session_id.or(receipt.session_id);
        receipt.turn_id = decision.turn_id;
        decision.after.claim = Claim::of(&command);
        let records = (!decision.tasks.is_empty()).then_some(history_store::AgentRecords {
            request: None,
            tasks: decision.tasks,
        });
        // The new chat has no delegated children. Save its original context
        // atomically with the first Send until a provider thread takes over.
        let committed = decision.unsaved
            || if let (Some(prefix), Some(session_id)) = (&decision.opening, &receipt.session_id) {
                self.commit_transition(
                    &mut state,
                    decision.changes,
                    Some(&receipt),
                    true,
                    records.as_ref(),
                    Some((session_id, prefix)),
                )
            } else {
                self.transition_recording(
                    &mut state,
                    decision.changes,
                    Some(&receipt),
                    true,
                    records.as_ref(),
                )
            };
        if !committed {
            receipt.accepted = false;
            receipt.provider_profile_id = None;
            receipt.session_id = None;
            receipt.turn_id = None;
            receipt.archive_blocker = None;
            receipt.refusal = None;
            receipt.error = Some("History write failed; command was not accepted".into());
            return receipt;
        }
        if decision.unsaved {
            if state.unsaved_receipts.len() == UNSAVED_RECEIPTS {
                state.unsaved_receipts.pop_front();
            }
            state.unsaved_receipts.push_back(receipt.clone());
        }
        // The receipt is committed: the engine's durable acceptance or refusal.
        #[cfg(feature = "measure")]
        measurement::record_event(
            "command.durable",
            Some(&receipt.command_id),
            receipt.session_id.as_deref(),
            receipt.turn_id.as_deref(),
            Some(serde_json::json!({
                "kind": measurement::command_kind(&command),
                "accepted": receipt.accepted,
            })),
        );
        if receipt.accepted
            && let Some(workspace) = managed_workspace.take()
        {
            workspace.keep();
        }
        self.after_commit(&mut state, decision.after, &settings, &receipt, ticket);
        match (decision.effect, decision.worktree) {
            (Some(effect @ Effect::Start { .. }), Some(plan)) => {
                self.begin_worktree_launch(&mut state, plan, effect, prepared)
            }
            (Some(effect), _) => self.execute(&mut state, effect, prepared),
            // Accepted without a provider start (a failed admission): the
            // worktree is not made, and the next Send makes it.
            (None, Some(plan)) => self.abandon_worktree_launch(&mut state, plan),
            (None, None) => {}
        }
        if let Some((instance, generation, version)) = observed_version {
            self.observe_provider_version(&mut state, &instance, generation, &version);
        }
        receipt
    }
    /// Run the provider's version check with the lock released, then decide the
    /// command again: state read before the check is stale after it. Other
    /// Sessions, selection and shutdown remain responsive while it waits.
    #[allow(clippy::too_many_arguments)]
    fn dispatch_after_check(
        &self,
        mut state: impl std::ops::DerefMut<Target = State>,
        command: Command,
        mut receipt: CommandReceipt,
        decision: Decision,
        managed_workspace: &mut Option<ManagedWorkspace>,
        restart_ticket: Option<String>,
        inputs: CommandReads<'_>,
    ) -> CommandReceipt {
        // The Session the command names, before the one it would open.
        let session_id = receipt.session_id.take();
        receipt.session_id = decision.session_id.or_else(|| session_id.clone());
        let Some(Effect::Start {
            launch, request, ..
        }) = decision.effect
        else {
            return receipt;
        };
        let Some(provider) = state.providers.adapter(&launch.provider_instance) else {
            receipt.error = Some(format!(
                "Provider instance '{}' is unavailable",
                launch.provider_instance
            ));
            return receipt;
        };
        let provider = provider.for_turn();
        let fences = AdmissionFences::capture(&state, &launch.provider_instance);
        #[cfg(feature = "measure")]
        measurement::record_event(
            "send.versionProbe.start",
            Some(command.id()),
            receipt.session_id.as_deref(),
            None,
            None,
        );
        let admission = Self::begin_admission(
            &mut state,
            Arc::downgrade(&self.0),
            provider.clone(),
            launch.workspace.clone(),
            launch.runtime_registry.clone(),
            session_id.as_deref(),
            None,
        );
        let generate_title = decision.start != Some(AdmissionPath::AgentStart)
            && !session_id.is_some_and(|id| state.is_side_chat(&id));
        // Revalidation rebuilds the start. Release its registry before
        // waiting so cleanup failure is published before admission ends.
        let (workspace, provider_instance, model_selection, work_modes) = {
            let (launch, request) = (*launch, request);
            (
                launch.workspace,
                launch.provider_instance,
                request.model_selection,
                request.work_modes,
            )
        };
        drop(state);
        let (guard, result) = match admission {
            Ok((guard, worker)) => (Some(guard), Self::finish_admission(worker)),
            Err(error) => (None, AdmissionResult::Unavailable(error)),
        };
        #[cfg(feature = "measure")]
        measurement::record_event(
            "send.versionProbe.end",
            Some(command.id()),
            receipt.session_id.as_deref(),
            None,
            Some(serde_json::json!({ "result": result.measured_label() })),
        );
        // The worktree choice resolved before the check is only rechecked.
        let receipt = self.dispatch_reading(
            command,
            Some(PreparedVersion {
                workspace,
                model_selection: Some(model_selection),
                work_modes,
                provider,
                provider_instance,
                fences,
                result,
                generate_title,
            }),
            managed_workspace.take(),
            restart_ticket,
            inputs.folders.resolved_launch(),
            CommandReads {
                images: inputs.images,
                remote: inputs.remote,
                local: inputs.local,
                ..Default::default()
            },
        );
        drop(guard);
        receipt
    }
    fn execute(&self, state: &mut State, effect: Effect, prepared: Option<PreparedVersion>) {
        match effect {
            Effect::RefreshProviderUpdates => self.refresh_provider_updates(state),
            Effect::UpdateProviders { targets } => self.launch_provider_updates(state, targets),
            Effect::DismissProviderUpdate { provider_instance } => {
                self.dismiss_provider_update(state, &provider_instance)
            }
            Effect::RefreshProviderProfile {
                previous,
                current,
                launch_changed,
            } => {
                self.refresh_provider_profile(state, previous, current, launch_changed);
            }
            Effect::InvalidateTarget => {
                state.draft_generation += 1;
                let id = state
                    .draft
                    .as_ref()
                    .map(|s| s.provider_instance.clone())
                    .unwrap_or_else(|| state.providers.primary_id().to_string());
                *state
                    .provider_check_generations
                    .entry(id.to_string())
                    .or_default() += 1;
                state.cancel_provider_check(&id);
                if let Some(mut check) = state.provider_checks.get(&id).cloned() {
                    check.checking = false;
                    check.availability = None;
                    check.catalog_revision = None;
                    check.failure = Some(bytebite_code_contracts::ProviderCheckFailure::Failed);
                    check.error = Some("Provider target changed; retry the check".into());
                    self.publish(state, EntityUpdate::ProviderCheckChanged { check });
                }
            }
            Effect::Inspect {
                generation,
                workspace,
                model,
                effort,
            } => self.inspect(state, generation, workspace, model, effort),
            Effect::RecheckSecondary { provider_instance } => {
                self.inspect_instance(state, provider_instance, None, None, None, None);
            }
            Effect::Setup {
                provider_instance,
                action,
            } => self.run_setup(state, provider_instance, action),
            Effect::Start {
                session_id,
                turn_id,
                launch,
                request,
            } => {
                if let Some(prepared) = prepared {
                    self.admit_runtime_turn(state, session_id, turn_id, launch, request, prepared);
                }
            }
            Effect::HoldQueueForTasks { session_id } => {
                self.set_waiting_for_background(state, &session_id, true)
            }
            Effect::KickQueue { session_id } => self.schedule_queue(state, session_id),
            Effect::Steer {
                session_id,
                control,
            } => self.execute_steer(state, session_id, control),
            Effect::StopBackgroundTasks {
                session_id,
                tasks,
                all,
            } => {
                self.send_background_stops(state, session_id, tasks, all);
            }
            Effect::Interrupt { session_id } => {
                Self::stop_worktree_launch(state, &session_id);
                revoke(state, &session_id);
                self.stop_steer(state, &session_id);
                if let Some(turn) = state.runtime_turn(&session_id) {
                    let _ = turn.controls.send(ProviderControl::Interrupt);
                    let turn_id = turn.id.clone();
                    state.turn_changes.interrupt_before(&turn_id);
                }
            }
            Effect::Answer {
                session_id,
                request_id,
                control,
                permit,
            } => {
                state
                    .live_mut(&session_id)
                    .response_permits
                    .insert(request_id, permit);
                if let Some(turn) = state.runtime_turn(&session_id) {
                    let _ = turn.controls.send(control);
                }
            }
        }
    }
    /// Shut down, but stop waiting once `limit` passes with no accepted
    /// installer work running: Quit waits for that work (provider-checks spec),
    /// and anything else left is reaped by startup recovery, as after a crash.
    /// Closes admission in the caller. The returned future waits for cleanup.
    pub fn shutdown_within(
        &self,
        limit: std::time::Duration,
    ) -> impl Future<Output = bool> + use<> {
        {
            let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
            state.closing = true;
            // Under the engine lock, so no call or issue lands in between.
            self.0.agent_credentials.close();
        }
        wake_launch_waiters(&self.0);
        self.0.maintenance_checks.notify_waiters();
        let engine = self.clone();
        async move {
            let shutdown = engine.shutdown();
            tokio::pin!(shutdown);
            loop {
                match tokio::time::timeout(limit, &mut shutdown).await {
                    Ok(()) => return true,
                    Err(_) if engine.installer_running() => {}
                    Err(_) => return false,
                }
            }
        }
    }
    pub async fn shutdown(&self) {
        let (
            runtimes,
            shared_runtimes,
            finishing_runtimes,
            check_jobs,
            finishing_check_jobs,
            usage_jobs,
            setup_jobs,
            title_jobs,
            startup_check_waiter,
            admissions,
            queue_kicks,
            update_probes,
            updater_jobs,
            worktree_launches,
        ) = {
            // After a failure, still stop and reap owned work, but write nothing
            // from state that can no longer be trusted.
            let (mut state, failed) = match self.0.state.lock() {
                Ok(state) => (state, false),
                Err(poisoned) => (poisoned.into_inner(), true),
            };
            state.closing = true;
            self.0.agent_credentials.close();
            state.archive_sweep = None;
            state.output_worker = None;
            state.turn_changes.cancel_all();
            // A `git worktree add` in flight is asked to stop (GEN-74), and
            // awaited below so Git does not write after the app is gone.
            let worktree_launches: Vec<_> = state
                .worktree_launches
                .values()
                .map(session_worktrees::WorktreeLaunch::stop_git)
                .collect();
            // Provider writes are revoked before the recovery transition; the
            // rest of each Session's live work stops after it.
            for live in state.live.values() {
                live.revoke_writes();
            }
            state.clear_restart_offers();
            if !failed && !Self::storage_failed(&state) {
                let changes = recovery(
                    &state,
                    "Application closed during this turn. Unfinished content was not saved; work outcome is unconfirmed.",
                );
                match changes.and_then(|mut changes| {
                    changes.extend(background_task_store::finish_all(
                        &state,
                        bytebite_code_contracts::BackgroundTaskEnd::Closed,
                    )?);
                    Ok(changes)
                }) {
                    Ok(changes) if !changes.is_empty() => {
                        self.transition(&mut state, changes, None, true);
                    }
                    Ok(_) => {}
                    Err(error) => self.fail_storage_read(&mut state, &error),
                }
            }
            // Runtimes move out first, so stopping each Session sends them
            // nothing here; they are shut down and awaited below, in order.
            let mut runtimes = state.take_runtimes();
            for runtime in runtimes.values_mut() {
                runtime.request_close();
            }
            state.stop_sessions_live_work();
            let check_jobs = std::mem::take(&mut state.provider_check_jobs);
            for job in check_jobs.values() {
                job.abort();
            }
            let startup_check_waiter = state.startup_check_waiter.take();
            if let Some(job) = &startup_check_waiter {
                job.abort();
            }
            let admissions: Vec<_> = state.admissions.values().cloned().collect();
            for admission in &admissions {
                admission.cancel.send_replace(true);
            }
            (
                runtimes,
                state.close_shared_runtimes(),
                std::mem::take(&mut state.finishing_runtimes),
                check_jobs,
                std::mem::take(&mut state.finishing_check_jobs),
                state.usage.take_jobs(),
                // Asked to stop now; they wind down while the rest shuts down.
                state
                    .command_catalogs
                    .take_jobs()
                    .into_iter()
                    .chain(
                        std::mem::take(&mut state.setup_jobs)
                            .into_values()
                            .map(|run| run.stop()),
                    )
                    .chain(
                        std::mem::take(&mut state.server_sign_ins)
                            .into_values()
                            .map(|run| run.stop()),
                    )
                    .map(AbortOnDrop)
                    .collect::<Vec<_>>(),
                std::mem::take(&mut state.finishing_title_jobs),
                startup_check_waiter,
                admissions,
                state.queue_kicks.clone(),
                self.cancel_update_probes(&mut state),
                state.maintenance.jobs.clone(),
                worktree_launches,
            )
        };
        wake_launch_waiters(&self.0);
        self.0.maintenance_checks.notify_waiters();
        // Git, sign-ins and slash menu reads were asked to stop above. They
        // wind down alongside the rest within one Quit (GEN-309).
        let git = async move {
            // A `git worktree add` past its grace is left to startup recovery.
            let deadline = tokio::time::Instant::now() + WORKTREE_STOP_WAIT;
            for mut launch in worktree_launches {
                let _ = tokio::time::timeout_at(deadline, launch.wait_for(|ended| *ended)).await;
            }
        };
        let setup = async move {
            // Cancelled sign-ins and slash menu reads clean up what they started
            // (Antigravity closes its probe conversation, OpenCode deletes its
            // own within the grace). One still running at the grace, or when
            // the host stops waiting for shutdown, is aborted, and its abort
            // awaited: a process it was ending by itself, a Claude one given
            // its exit grace, is waited for, so Quit leaves none behind
            // (GEN-298, sixth outside review).
            let mut jobs = setup_jobs;
            let deadline = tokio::time::Instant::now() + SETUP_JOB_GRACE;
            for job in &mut jobs {
                if tokio::time::timeout_at(deadline, &mut job.0).await.is_err() {
                    job.0.abort();
                    let _ = (&mut job.0).await;
                }
            }
        };
        let rest = async move {
            for mut admission in admissions {
                while !*admission.finished.borrow_and_update() {
                    if admission.finished.changed().await.is_err() {
                        break;
                    }
                }
            }
            for mut kick in queue_kicks {
                while !*kick.borrow_and_update() {
                    if kick.changed().await.is_err() {
                        break;
                    }
                }
            }
            for job in check_jobs.into_values() {
                let _ = job.await;
            }
            for job in finishing_check_jobs {
                let _ = job.await;
            }
            for job in usage_jobs {
                let _ = job.await;
            }
            if let Some(job) = startup_check_waiter {
                let _ = job.await;
            }
            for job in title_jobs {
                let _ = job.await;
            }
            for mut runtime in runtimes.into_values() {
                if let Some(task) = runtime.task.take() {
                    let _ = task.await;
                }
            }
            for task in shared_runtimes {
                let _ = task.await;
            }
            for task in finishing_runtimes {
                let _ = task.await;
            }
            for probe in update_probes {
                let _ = probe.await;
            }
            for mut job in updater_jobs {
                while !*job.borrow_and_update() {
                    if job.changed().await.is_err() {
                        break;
                    }
                }
            }
            let recovery_worker = self
                .0
                .recovery_worker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some(worker) = recovery_worker {
                let _ = tokio::task::spawn_blocking(move || worker.join()).await;
            }
            if let Ok(mut state) = self.0.lock_state()
                && !Self::storage_failed(&state)
            {
                let pending: Vec<_> = state
                    .sessions
                    .values()
                    .filter_map(|session| {
                        let steer = session.summary.latest_steer.as_ref()?;
                        (steer.status == SteerStatus::Submitting)
                            .then(|| (session.summary.id.clone(), steer.turn_id.clone()))
                    })
                    .collect();
                for (session, turn) in pending {
                    self.settle_interrupted_steer(&mut state, &session, &turn);
                }
            }
        };
        tokio::join!(rest, git, setup);
    }
}
/// How long shutdown waits for cancelled sign-ins and slash menu reads to clean up.
const SETUP_JOB_GRACE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long shutdown waits for a stopped `git worktree add` to exit; Git has a
/// shorter grace of its own after it is asked to stop.
const WORKTREE_STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// A task that is aborted when its handle is dropped, so work a cut-off
/// shutdown stops waiting for is ended rather than left running.
struct AbortOnDrop(JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
enum Effect {
    RefreshProviderUpdates,
    UpdateProviders {
        targets: Vec<provider_maintenance::UpdateTarget>,
    },
    DismissProviderUpdate {
        provider_instance: String,
    },
    RefreshProviderProfile {
        previous: Option<String>,
        current: Option<String>,
        launch_changed: bool,
    },
    Steer {
        session_id: String,
        control: ProviderControl,
    },
    InvalidateTarget,
    Inspect {
        generation: u64,
        workspace: Option<PathBuf>,
        model: Option<String>,
        effort: Option<String>,
    },
    RecheckSecondary {
        provider_instance: String,
    },
    Setup {
        provider_instance: String,
        action: provider_setup::Setup,
    },
    Start {
        session_id: String,
        turn_id: String,
        launch: Box<RuntimeLaunch>,
        request: TurnRequest,
    },
    StopBackgroundTasks {
        session_id: String,
        tasks: Vec<background_tasks::StopTarget>,
        all: bool,
    },
    Interrupt {
        session_id: String,
    },
    HoldQueueForTasks {
        session_id: String,
    },
    KickQueue {
        session_id: String,
    },
    Answer {
        session_id: String,
        request_id: String,
        control: ProviderControl,
        permit: ResponsePermit,
    },
}
fn revoke(state: &mut State, session_id: &str) {
    if let Some(permits) = state.update_live(session_id, |live| {
        std::mem::take(&mut live.response_permits)
    }) {
        for permit in permits.values() {
            permit.revoke();
        }
    }
}
fn has_proposed_response(request: &ApprovalRequest) -> bool {
    request.selected_option.is_some()
        || request
            .question
            .as_ref()
            .is_some_and(|q| q.answers.is_some())
}

fn close_requests(
    session: &SessionState,
    turn_id: &str,
    status: RequestStatus,
    changes: &mut Vec<EntityUpdate>,
) {
    // The live list keeps pending requests in arrival order.
    for request in &session.detail.requests {
        if request.turn_id == turn_id && request.status == RequestStatus::Pending {
            let mut request = request.clone();
            request.status = status;
            request.uncertain = has_proposed_response(&request);
            changes.push(EntityUpdate::RequestChanged {
                session_id: session.summary.id.clone(),
                request,
            });
        }
    }
}

fn recovery(state: &State, notice: &str) -> Result<Vec<EntityUpdate>, String> {
    let mut changes = vec![];
    for session in state.sessions.values() {
        let mut changed = false;
        for turn in &session.detail.turns {
            if turn.status.is_active() {
                let mut turn = turn.clone();
                turn.status = TurnStatus::Interrupted;
                turn.changes = turn_changes::lost_boundary(turn.changes);
                turn.error = Some(notice.into());
                turn.settled_at_ms = Some(now());
                close_requests(session, &turn.id, RequestStatus::Expired, &mut changes);
                changes.push(EntityUpdate::TurnChanged {
                    session_id: session.summary.id.clone(),
                    turn,
                });
                changed = true;
            }
        }
        for original in &session.detail.items {
            if !original.completed {
                let mut item = history_store::saved_item(original).into_owned();
                if let Some(work) = &mut item.work {
                    work.status = WorkStatus::Unconfirmed;
                }
                if item != *original {
                    changes.push(EntityUpdate::ItemChanged {
                        session_id: session.summary.id.clone(),
                        item,
                    });
                }
            }
        }
        let mut summary = session.summary.clone();
        let revoked = summary
            .latest_steer
            .as_ref()
            .is_some_and(|steer| steer.status == SteerStatus::Submitting)
            && state
                .live(&summary.id)
                .and_then(|live| live.steer_permit.as_ref())
                .is_some_and(bytebite_code_provider::SteerPermit::revoke_before_submit);
        if revoked {
            let settled = steering::settle_item(
                &state
                    .store
                    .as_ref()
                    .ok_or("History is unavailable")?
                    .connection,
                &mut summary,
                bytebite_code_provider::protocol::SteerResult::Rejected {
                    reason: "The application closed before the steer was sent".into(),
                },
            )?;
            changes.push(EntityUpdate::ItemChanged {
                session_id: summary.id.clone(),
                item: settled.item,
            });
        }
        if revoked || changed || (!summary.queue.entries.is_empty() && !summary.queue.paused) {
            if changed {
                summary.latest_turn_status = TurnStatus::Interrupted;
            }
            summary.steerable_turn_id = None;
            summary.steering_unavailable = None;
            summary.queue = bytebite_code_queue::hold_waiting(
                &summary.queue,
                "Application restarted or closed",
            );
            if state.selected_session.as_deref() != Some(session.summary.id.as_str()) {
                summary.unread = true;
            }
            summary.pending_requests = 0;
            summary.pending_questions = 0;
            summary.last_activity_at_ms = now();
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
    }
    Ok(changes)
}

#[cfg(test)]
mod agent_calls_tests;
#[cfg(test)]
mod agent_credentials_tests;
#[cfg(test)]
mod commit_meter;
#[cfg(test)]
mod compaction_tests;
#[cfg(test)]
mod continuation_tests;
#[cfg(test)]
mod delivery_cost_tests;
#[cfg(test)]
mod engine_failure_tests;
#[cfg(test)]
mod folder_reads_tests;
#[cfg(test)]
mod foundation_cost;
#[cfg(test)]
mod history_paging_tests;
#[cfg(test)]
mod organization_tests;
#[cfg(test)]
mod queue_shutdown_tests;
#[cfg(test)]
mod session_archive_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use bytebite_code_contracts::agent_calls::{
        AGENT_MESSAGE_CHARACTERS, AGENT_TITLE_CHARACTERS, AgentCallFailure, AgentErrorCode,
        StartSessionCall,
    };
    use bytebite_code_provider::ProviderRuntime;

    struct TestProvider;

    #[async_trait]
    impl Provider for TestProvider {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(TestProvider)
        }

        async fn open_runtime(
            &self,
            _launch: RuntimeLaunch,
            _events: &mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
        ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
            Err("not used in this test".into())
        }
    }

    struct RemovingProvider;

    #[async_trait]
    impl Provider for RemovingProvider {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(RemovingProvider)
        }

        async fn prepare_version_owned(
            self: Arc<Self>,
            workspace: PathBuf,
            _registry: Option<Arc<dyn RuntimeRegistry>>,
        ) -> Result<Option<ProviderVersion>, String> {
            std::fs::remove_dir_all(&workspace).unwrap();
            Ok(None)
        }

        async fn open_runtime(
            &self,
            _launch: RuntimeLaunch,
            _events: &mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
        ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
            Err("not used in this test".into())
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn first_message_admission_rechecks_a_new_session_workspace() {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path().canonicalize().unwrap();
        let provider: Arc<dyn Provider> = Arc::new(RemovingProvider);
        let engine = Engine::new(root.clone(), provider.clone());
        let mut state = engine.0.lock_state().unwrap();
        let (guard, worker) = Engine::begin_admission(
            &mut state,
            Arc::downgrade(&engine.0),
            provider,
            root.clone(),
            None,
            None,
            None,
        )
        .unwrap();
        drop(state);
        let result = Engine::finish_admission(worker);
        drop(guard);
        match result {
            AdmissionResult::SavedTargetUnavailable(message) => {
                assert!(
                    message.contains("The session workspace no longer exists or has changed"),
                    "{message}"
                );
                assert!(message.contains(&root.display().to_string()), "{message}");
            }
            AdmissionResult::Completed(Err(_)) => panic!("the version check must not run"),
            AdmissionResult::Cancelled | AdmissionResult::Unavailable(_) => {
                panic!("unexpected admission result")
            }
            AdmissionResult::Completed(Ok(_)) => {
                panic!("a workspace removed during the version check must refuse admission")
            }
        }
    }

    fn start_session_call(message: String, title: Option<String>) -> StartSessionCall {
        StartSessionCall {
            message,
            provider_instance: None,
            model: None,
            effort: None,
            permission_level: None,
            title,
            request_id: None,
        }
    }

    #[test]
    fn start_session_enforces_agent_message_and_title_character_limits() {
        let workspace = tempfile::tempdir().unwrap();
        let engine = Engine::new(workspace.path().to_path_buf(), Arc::new(TestProvider));
        let scope = agent_credentials::CallerScope {
            progress_turn: None,
            session_id: "caller".into(),
            provider_instance: "default".into(),
            generation: bytebite_code_provider::RuntimeGeneration::next(),
        };
        let hash = [0u8; 32];
        let message = "a".repeat(AGENT_MESSAGE_CHARACTERS + 1);
        let failure = engine
            .agent_start_session(&scope, &hash, start_session_call(message, None))
            .expect_err("oversized message is refused");
        match failure {
            AgentCallFailure::Refused(error) => {
                assert_eq!(error.code, AgentErrorCode::InvalidRequest)
            }
            other => panic!("unexpected failure: {other:?}"),
        }
        let title = "t".repeat(AGENT_TITLE_CHARACTERS + 1);
        let failure = engine
            .agent_start_session(
                &scope,
                &hash,
                start_session_call("hello".into(), Some(title)),
            )
            .expect_err("oversized title is refused");
        match failure {
            AgentCallFailure::Refused(error) => {
                assert_eq!(error.code, AgentErrorCode::InvalidRequest)
            }
            other => panic!("unexpected failure: {other:?}"),
        }
    }

    fn wait_summary(id: &str, queue_text: &str) -> SessionSummary {
        SessionSummary {
            remote_fork: None,
            side_chat_parent_id: None,
            side_chat_expires_at_ms: None,
            fork: None,
            fork_markers: None,
            earlier_fork_point: None,
            external_origin: None,
            provider_config_home: None,
            next_model_selection: None,
            steerable_turn_id: None,
            steering_unavailable: None,
            latest_steer: None,
            next_work_modes: None,
            queue: MessageQueue {
                entries: vec![QueuedMessage {
                    skills: None,
                    background_task_id: None,
                    sender_session_id: None,
                    delegated_task_ids: None,
                    child_request_id: None,
                    child_request: None,
                    delivery_turn_id: None,
                    possible_repeat: None,
                    attachments: None,
                    work_modes: None,
                    id: "queued".into(),
                    text: queue_text.into(),
                    model_selection: ModelSelection {
                        provider: "Provider".into(),
                        model: "model".into(),
                        effort: None,
                        modes: vec![],
                    },
                    runtime_mode: "Provider-defined".into(),
                }],
                paused: false,
                pause_reason: None,
            },
            project_id: None,
            pinned: false,
            unread: false,
            id: id.into(),
            title: "title".into(),
            workspace: String::new(),
            provider: "Provider".into(),
            provider_instance: "default".into(),
            provider_conversation_reference: None,
            created_at_ms: 0.0,
            last_activity_at_ms: 1.0,
            continuation_unavailable_reason: None,
            latest_turn_status: TurnStatus::Working,
            latest_turn_started_at_ms: None,
            latest_turn_compaction: None,
            latest_turn_preview: None,
            latest_model_selection: ModelSelection {
                provider: "Provider".into(),
                model: "model".into(),
                effort: None,
                modes: vec![],
            },
            pending_requests: 0,
            pending_questions: 0,
            archive: None,
            restored_at_ms: None,
            limit: None,
            worktree: None,
            created_by_session_id: None,
            delegated_by: None,
            child_requests: None,
            archive_wait: None,
            prompt_unsent: false,
            running_delegated_tasks: None,
            subagent_wait: None,
        }
    }

    #[tokio::test]
    async fn waits_skip_activity_only_bumps_and_receive_compact_session_changes() {
        let workspace = tempfile::tempdir().unwrap();
        let engine = Engine::new(workspace.path().to_path_buf(), Arc::new(TestProvider));
        let original = wait_summary("target", &"queued text ".repeat(500));
        {
            let mut state = engine.0.lock_state().unwrap();
            state
                .sessions
                .insert(original.id.clone(), SessionState::new(original.clone()));
        }
        let mut waited = engine.0.waited.subscribe();
        let mut activity = original.clone();
        activity.last_activity_at_ms += 5_000.0;
        {
            let mut state = engine.0.lock_state().unwrap();
            engine.publish(
                &mut state,
                EntityUpdate::SessionChanged { session: activity },
            );
        }
        assert!(matches!(
            waited.try_recv(),
            Err(tokio::sync::broadcast::error::TryRecvError::Empty)
        ));
        let mut changed = original.clone();
        changed.title = "renamed".into();
        changed.latest_steer = Some(Box::new(SteerReceipt {
            command_id: "command".into(),
            turn_id: "turn".into(),
            item_id: "item".into(),
            queue_message_id: None,
            text: "steer".into(),
            status: SteerStatus::Applied,
            reason: None,
        }));
        {
            let mut state = engine.0.lock_state().unwrap();
            engine.publish(
                &mut state,
                EntityUpdate::SessionChanged { session: changed },
            );
        }
        let event = waited.try_recv().expect("a wait-relevant change is sent");
        match event.update {
            EngineUpdate::SessionChanged { session } => {
                assert_eq!(session.id, "target");
                assert_eq!(
                    session.latest_steer.as_deref().unwrap().status,
                    SteerStatus::Applied
                );
                assert!(session.queue.entries.is_empty(), "queued text was cloned");
                assert!(session.title.is_empty(), "the full summary was cloned");
            }
            other => panic!("unexpected waited update: {other:?}"),
        }
    }
}
