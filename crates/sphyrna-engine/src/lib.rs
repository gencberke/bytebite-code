mod continuation;
mod history_store;
mod organization;
mod provider_ingest;
mod session_state;
mod setup;
use history_store::HistoryStore;
use session_state::SessionState;
use sphyrna_contracts::*;
use sphyrna_provider::{
    Provider, ProviderControl, ProviderVersion, ResponsePermit, RuntimeRegistry, StartRequest,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{broadcast, mpsc},
    task::JoinHandle,
};
use uuid::Uuid;

const SUBSCRIPTION_CAPACITY: usize = 256;
pub struct Subscription {
    pub snapshot: Snapshot,
    pub events: broadcast::Receiver<EngineEvent>,
}

/// Explicit diagnostics for integration tests; never used by the live connection.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct HistorySnapshot {
    pub sequence: u32,
    pub sessions: Vec<Session>,
    pub setup: Option<SetupState>,
    pub storage: Option<StorageState>,
}
struct Runtime {
    controls: mpsc::UnboundedSender<ProviderControl>,
    task: Option<JoinHandle<()>>,
    turn_id: String,
    setup_generation: u64,
}
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.controls.send(ProviderControl::Shutdown);
    }
}
struct State {
    store: Option<HistoryStore>,
    sequence: u32,
    sessions: HashMap<String, SessionState>,
    projects: HashMap<String, Project>,
    selected_session: Option<String>,
    order: Vec<String>,
    active_workspaces: HashMap<String, String>,
    setup: Option<SetupState>,
    storage: Option<StorageState>,
    receipts: HashMap<String, CommandReceipt>,
    runtimes: HashMap<String, Runtime>,
    closing: bool,
    setup_generation: u64,
    setup_job: Option<JoinHandle<()>>,
    response_permits: HashMap<String, HashMap<String, ResponsePermit>>,
    acknowledged_versions: HashSet<String>,
    runtime_recovery_error: Option<String>,
}
impl State {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            projects: self.ordered_projects(),
            runtime_recovery_error: self.runtime_recovery_error.clone(),
            sequence: self.sequence,
            sessions: self
                .order
                .iter()
                .map(|id| self.sessions[id].summary.clone())
                .collect(),
            setup: self.setup.clone(),
            storage: self.storage.clone(),
        }
    }
    fn apply(&mut self, update: &EntityUpdate) {
        match update {
            EntityUpdate::ProjectChanged { project } => {
                self.projects.insert(project.id.clone(), project.clone());
            }
            EntityUpdate::ProjectRemoved { project_id } => {
                self.projects.remove(project_id);
            }
            EntityUpdate::SessionRemoved { session_id } => {
                self.sessions.remove(session_id);
                self.order.retain(|id| id != session_id);
                self.receipts
                    .retain(|_, receipt| receipt.session_id.as_ref() != Some(session_id));
                if self.selected_session.as_ref() == Some(session_id) {
                    self.selected_session = None;
                }
            }
            EntityUpdate::SessionChanged { session } => {
                if let Some(state) = self.sessions.get_mut(&session.id) {
                    state.summary = session.clone();
                    state.detail.title = session.title.clone();
                    state.detail.project_id = session.project_id.clone();
                    state.detail.pinned = session.pinned;
                    state.detail.unread = session.unread;
                    state.detail.last_activity_at_ms = session.last_activity_at_ms;
                    state.detail.provider_conversation_reference =
                        session.provider_conversation_reference.clone();
                } else {
                    self.order.insert(0, session.id.clone());
                    self.sessions
                        .insert(session.id.clone(), SessionState::new(session.clone()));
                }
            }
            EntityUpdate::TurnChanged { session_id, turn } => {
                let session = self.sessions.get_mut(session_id).unwrap();
                if turn.status.is_active() {
                    self.active_workspaces
                        .insert(session.detail.workspace.clone(), session_id.clone());
                } else if self.active_workspaces.get(&session.detail.workspace) == Some(session_id)
                {
                    self.active_workspaces.remove(&session.detail.workspace);
                }
                session.turn(turn.clone());
            }
            EntityUpdate::ItemChanged { session_id, item } => self
                .sessions
                .get_mut(session_id)
                .unwrap()
                .item(item.clone()),
            EntityUpdate::RequestChanged {
                session_id,
                request,
            } => self
                .sessions
                .get_mut(session_id)
                .unwrap()
                .request(request.clone()),
            EntityUpdate::ContentAppended {
                session_id,
                item_id,
                field,
                fragment,
                trim_start_bytes,
            } => {
                let s = self.sessions.get_mut(session_id).unwrap();
                let item = &mut s.detail.items[s.items[item_id]];
                match field {
                    ContentField::Text => item.text.push_str(fragment),
                    ContentField::Output => {
                        if let Some(work) = &mut item.work {
                            work.output.push_str(fragment);
                            let trim = *trim_start_bytes as usize;
                            work.output.drain(..trim);
                            work.output_dropped_bytes =
                                work.output_dropped_bytes.saturating_add(*trim_start_bytes);
                        }
                    }
                }
            }
            EntityUpdate::DraftChanged { setup } => self.setup = setup.clone(),
            EntityUpdate::StorageChanged { storage } => self.storage = Some(storage.clone()),
            EntityUpdate::RuntimeRecoveryChanged { error } => {
                self.runtime_recovery_error = error.clone()
            }
        }
    }
}
struct Inner {
    state: Mutex<State>,
    updates: broadcast::Sender<EngineEvent>,
    provider: Arc<dyn Provider>,
    fixture_workspace: PathBuf,
}
struct PreparedVersion {
    provider: Arc<dyn Provider>,
    generation: u64,
    result: Result<Option<ProviderVersion>, String>,
}
struct StoreRuntimeRegistry {
    inner: Weak<Inner>,
    pending: Mutex<HashSet<String>>,
}
impl StoreRuntimeRegistry {
    fn new(inner: Weak<Inner>) -> Self {
        Self {
            inner,
            pending: Mutex::new(HashSet::new()),
        }
    }
}
impl RuntimeRegistry for StoreRuntimeRegistry {
    fn store(&self, id: &str, token: &str) -> Result<(), String> {
        self.update(|store| store.store_runtime(id, token))?;
        self.pending.lock().unwrap().insert(id.to_string());
        Ok(())
    }
    fn remove(&self, id: &str) -> Result<(), String> {
        self.update(|store| store.remove_runtime(id))?;
        self.pending.lock().unwrap().remove(id);
        Ok(())
    }
}
impl StoreRuntimeRegistry {
    fn update(
        &self,
        operation: impl FnOnce(&mut HistoryStore) -> Result<(), String>,
    ) -> Result<(), String> {
        let inner = self
            .inner
            .upgrade()
            .ok_or("Application is no longer available")?;
        let mut state = inner.state.lock().unwrap();
        let result = state
            .store
            .as_mut()
            .ok_or("History is unavailable".to_string())
            .and_then(operation);
        if let Err(error) = &result {
            Engine(inner.clone()).fail_storage(&mut state, error);
        }
        result
    }
}
impl Drop for StoreRuntimeRegistry {
    fn drop(&mut self) {
        if self.pending.get_mut().unwrap().is_empty() {
            return;
        }
        if let Some(inner) = self.inner.upgrade() {
            let mut state = inner.state.lock().unwrap();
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
        .unwrap()
        .as_millis() as f64
}

impl Engine {
    pub fn new(workspace: PathBuf, provider: Arc<dyn Provider>) -> Self {
        Self::initialize(workspace, provider, HistoryStore::memory(), None)
    }
    pub fn open(workspace: PathBuf, provider: Arc<dyn Provider>, directory: PathBuf) -> Self {
        let path = directory
            .join("history.sqlite3")
            .to_string_lossy()
            .into_owned();
        Self::initialize(
            workspace,
            provider,
            HistoryStore::open(&directory),
            Some(path),
        )
    }
    pub fn unavailable(
        workspace: PathBuf,
        provider: Arc<dyn Provider>,
        path: String,
        error: String,
    ) -> Self {
        Self::initialize(workspace, provider, Err(error), Some(path))
    }
    fn initialize(
        workspace: PathBuf,
        provider: Arc<dyn Provider>,
        store: Result<HistoryStore, String>,
        path: Option<String>,
    ) -> Self {
        let descriptor = provider.descriptor();
        let setup = descriptor.requires_setup.then(|| SetupState {
            project_id: None,
            untested_version: None,
            acknowledged_version: None,
            workspace: workspace.to_string_lossy().into(),
            provider: descriptor.name,
            checking: false,
            availability: None,
            selection: None,
            error: None,
            runtime_mode: descriptor.runtime_mode,
        });
        let (updates, _) = broadcast::channel(SUBSCRIPTION_CAPACITY);
        let mut state = State {
            store: None,
            sequence: 0,
            sessions: HashMap::new(),
            projects: HashMap::new(),
            selected_session: None,
            order: vec![],
            active_workspaces: HashMap::new(),
            setup,
            storage: path.as_ref().map(|p| StorageState {
                path: p.clone(),
                error: None,
            }),
            receipts: HashMap::new(),
            runtimes: HashMap::new(),
            closing: false,
            setup_generation: 0,
            setup_job: None,
            response_permits: HashMap::new(),
            acknowledged_versions: HashSet::new(),
            runtime_recovery_error: None,
        };
        let mut owned = vec![];
        let loaded = store.and_then(|mut store| {
            let (saved,receipts) = store.load()?;
            state.projects = store.projects()?.into_iter().map(|project| (project.id.clone(),project)).collect();
            owned = store.owned_runtimes()?;
            state.sequence = saved.sequence;
            state.receipts = receipts;
            for session in saved.sessions { state.order.push(session.id.clone()); state.sessions.insert(session.id.clone(),SessionState::loaded(session)); }
            let changes = recovery(&state, "Application lost its live connection. This Turn was interrupted; unfinished content was not saved.");
            if !changes.is_empty() {
                state.sequence = state.sequence.checked_add(changes.len() as u32).ok_or("History sequence exhausted")?;
                store.commit(state.sequence, &changes, None)?;
                for change in &changes { state.apply(change); }
            }
            if let Some(storage) = &mut state.storage { storage.path = store.path.to_string_lossy().into_owned(); }
            Ok(store)
        });
        match loaded {
            Ok(store) => state.store = Some(store),
            Err(error) => {
                state.storage = Some(StorageState {
                    path: path.unwrap_or_else(|| ":memory:".into()),
                    error: Some(error),
                })
            }
        }
        if !owned.is_empty() && state.store.is_some() {
            state.runtime_recovery_error =
                Some("Cleaning up work from the previous application run".into());
        }
        let engine = Self(Arc::new(Inner {
            state: Mutex::new(state),
            updates,
            provider,
            fixture_workspace: workspace,
        }));
        if !owned.is_empty() && engine.0.state.lock().unwrap().store.is_some() {
            // Keep the single-store lock until the recovery worker has finished.
            let inner = engine.0.clone();
            let provider = engine.0.provider.clone();
            std::thread::spawn(move || {
                for (id, token) in owned {
                    let result = provider.reap_runtime(&token).and_then(|()| {
                        let mut state = inner.state.lock().unwrap();
                        state
                            .store
                            .as_mut()
                            .ok_or("History is unavailable")?
                            .remove_runtime(&id)
                    });
                    if let Err(error) = result {
                        let mut state = inner.state.lock().unwrap();
                        Engine(inner.clone()).publish(
                            &mut state,
                            EntityUpdate::RuntimeRecoveryChanged {
                                error: Some(format!(
                                    "Could not clean up previous provider work: {error}"
                                )),
                            },
                        );
                        return;
                    }
                }
                let mut state = inner.state.lock().unwrap();
                Engine(inner.clone()).publish(
                    &mut state,
                    EntityUpdate::RuntimeRecoveryChanged { error: None },
                );
            });
        }
        engine
    }
    pub fn snapshot(&self) -> HistorySnapshot {
        let s = self.0.state.lock().unwrap();
        HistorySnapshot {
            sequence: s.sequence,
            sessions: s
                .order
                .iter()
                .map(|id| s.sessions[id].detail.clone())
                .collect(),
            setup: s.setup.clone(),
            storage: s.storage.clone(),
        }
    }
    pub fn detail(&self, session_id: &str) -> Result<SessionDetail, String> {
        let s = self.0.state.lock().unwrap();
        Ok(SessionDetail {
            sequence: s.sequence,
            session: s
                .sessions
                .get(session_id)
                .ok_or("Session not found")?
                .detail
                .clone(),
        })
    }
    pub fn subscribe(&self) -> Subscription {
        let state = self.0.state.lock().unwrap();
        Subscription {
            snapshot: state.snapshot(),
            events: self.0.updates.subscribe(),
        }
    }
    fn storage_failed(state: &State) -> bool {
        state.storage.as_ref().is_some_and(|s| s.error.is_some())
    }
    fn fail_storage(&self, state: &mut State, error: &str) {
        let storage = StorageState {
            path: state
                .storage
                .as_ref()
                .map(|s| s.path.clone())
                .unwrap_or_else(|| ":memory:".into()),
            error: Some(format!("History write failed: {error}")),
        };
        for permits in state.response_permits.values() {
            for permit in permits.values() {
                permit.revoke();
            }
        }
        for runtime in state.runtimes.values() {
            let _ = runtime.controls.send(ProviderControl::Shutdown);
        }
        if let Some(job) = state.setup_job.take() {
            job.abort();
        }
        self.publish(state, EntityUpdate::StorageChanged { storage });
    }
    fn publish(&self, state: &mut State, update: EntityUpdate) {
        state.sequence = state
            .sequence
            .checked_add(1)
            .expect("History sequence exhausted");
        state.apply(&update);
        let _ = self.0.updates.send(EngineEvent {
            sequence: state.sequence,
            update,
        });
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
        if durable || receipt.is_some() {
            let sequence = state
                .sequence
                .checked_add(changes.len() as u32)
                .expect("History sequence exhausted");
            let result = state
                .store
                .as_mut()
                .ok_or("History is unavailable".to_string())
                .and_then(|s| s.commit(sequence, &changes, receipt));
            if let Err(error) = result {
                self.fail_storage(state, &error);
                return false;
            }
        }
        for change in changes {
            self.publish(state, change);
        }
        true
    }
    pub fn dispatch(&self, command: Command) -> CommandReceipt {
        self.dispatch_prepared(command, None)
    }
    fn dispatch_prepared(
        &self,
        command: Command,
        prepared: Option<PreparedVersion>,
    ) -> CommandReceipt {
        let mut state = self.0.state.lock().unwrap();
        if let Some(receipt) = state.receipts.get(command.id()) {
            return receipt.clone();
        }
        let mut receipt = CommandReceipt {
            project_id: None,
            command_id: command.id().into(),
            accepted: false,
            session_id: None,
            turn_id: None,
            error: None,
        };
        receipt.session_id = match &command {
            Command::AnswerRequest { session_id, .. }
            | Command::SendMessage { session_id, .. }
            | Command::Interrupt { session_id, .. }
            | Command::RenameSession { session_id, .. }
            | Command::PinSession { session_id, .. }
            | Command::MarkSession { session_id, .. }
            | Command::DeleteSession { session_id, .. } => Some(session_id.clone()),
            Command::SelectSession { session_id, .. } => session_id.clone(),
            _ => None,
        };
        if Self::storage_failed(&state) {
            receipt.error = Some("History is unavailable; no command was accepted".into());
            return receipt;
        }
        let mut changes = vec![];
        let mut effect = None;
        let mut next_selection = None;
        if state.closing {
            receipt.error = Some("Application is shutting down".into());
        } else {
            match command.clone() {
                Command::Configure {
                    workspace,
                    model,
                    effort,
                    project_id,
                    ..
                } => {
                    if let Some(error) = &state.runtime_recovery_error {
                        receipt.error = Some(error.clone());
                    } else {
                        effect = self.configure(
                            &mut state,
                            &mut receipt,
                            &mut changes,
                            setup::DraftTarget {
                                workspace,
                                project_id,
                            },
                            model,
                            effort,
                        );
                    }
                }
                Command::AddProject { folder, .. } => {
                    self.add_project(&state, &mut receipt, &mut changes, folder, false)
                }
                Command::PromoteFolder { folder, .. } => {
                    self.add_project(&state, &mut receipt, &mut changes, folder, true)
                }
                Command::RenameProject {
                    project_id, name, ..
                } => self.change_project(
                    &state,
                    &mut receipt,
                    &mut changes,
                    project_id,
                    organization::ProjectChange::Rename(name),
                ),
                Command::PinProject {
                    project_id, pinned, ..
                } => self.change_project(
                    &state,
                    &mut receipt,
                    &mut changes,
                    project_id,
                    organization::ProjectChange::Pin(pinned),
                ),
                Command::MoveProject {
                    project_id,
                    position,
                    ..
                } => self.change_project(
                    &state,
                    &mut receipt,
                    &mut changes,
                    project_id,
                    organization::ProjectChange::Move(position),
                ),
                Command::RemoveProject { project_id, .. } => {
                    self.remove_project(&state, &mut receipt, &mut changes, project_id.clone());
                    if receipt.accepted
                        && let Some(mut setup) = state.setup.clone()
                        && setup.project_id.as_ref() == Some(&project_id)
                    {
                        setup.project_id = None;
                        setup.checking = false;
                        setup.selection = None;
                        setup.availability = None;
                        setup.error = Some("Project removed; choose a new target".into());
                        changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
                        effect = Some(Effect::InvalidateTarget);
                    }
                }
                Command::RenameSession {
                    session_id, title, ..
                } => self.change_session(
                    &state,
                    &mut receipt,
                    &mut changes,
                    session_id,
                    organization::SessionChange::Rename(title),
                ),
                Command::PinSession {
                    session_id, pinned, ..
                } => self.change_session(
                    &state,
                    &mut receipt,
                    &mut changes,
                    session_id,
                    organization::SessionChange::Pin(pinned),
                ),
                Command::MarkSession {
                    session_id, unread, ..
                } => self.change_session(
                    &state,
                    &mut receipt,
                    &mut changes,
                    session_id,
                    organization::SessionChange::Unread(unread),
                ),
                Command::DeleteSession { session_id, .. } => {
                    self.delete_session(&state, &mut receipt, &mut changes, session_id)
                }
                Command::SelectSession { session_id, .. } => {
                    if let Some(id) = &session_id {
                        self.change_session(
                            &state,
                            &mut receipt,
                            &mut changes,
                            id.clone(),
                            organization::SessionChange::Unread(false),
                        );
                    } else {
                        receipt.accepted = true;
                    }
                    if receipt.accepted {
                        next_selection = Some(session_id);
                    }
                }
                Command::AcknowledgeVersion {
                    provider_instance,
                    version,
                    ..
                } => {
                    if provider_instance != "default"
                        || !state
                            .setup
                            .as_ref()
                            .is_some_and(|s| s.untested_version.as_ref() == Some(&version))
                    {
                        receipt.error =
                            Some("This provider version is not awaiting acknowledgement".into());
                    } else {
                        let mut setup = state.setup.clone().unwrap();
                        setup.acknowledged_version = Some(version.clone());
                        changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
                        receipt.accepted = true;
                        effect = Some(Effect::AcknowledgeVersion { version });
                    }
                }
                Command::SendMessage {
                    session_id, text, ..
                } => {
                    effect =
                        self.send_message(&state, &mut receipt, &mut changes, session_id, text);
                }
                Command::AnswerRequest {
                    session_id,
                    request_id,
                    option_id,
                    ..
                } => {
                    effect = self.answer(
                        &state,
                        &mut receipt,
                        &mut changes,
                        session_id,
                        request_id,
                        option_id,
                    );
                }
                Command::StartSession { text, .. } => {
                    let workspace = state
                        .setup
                        .as_ref()
                        .map(|s| PathBuf::from(&s.workspace))
                        .unwrap_or_else(|| self.0.fixture_workspace.clone());
                    let canonical = std::fs::canonicalize(&workspace)
                        .ok()
                        .filter(|p| p.is_dir());
                    if let Some(error) = &state.runtime_recovery_error {
                        receipt.error = Some(error.clone());
                    } else if text.trim().is_empty() {
                        receipt.error = Some("Enter a message".into());
                    } else if canonical.is_none() {
                        receipt.error = Some(format!(
                            "Choose an existing workspace directory: {}",
                            workspace.display()
                        ));
                    } else if state
                        .setup
                        .as_ref()
                        .and_then(|s| s.project_id.as_ref())
                        .is_some_and(|id| {
                            state.projects.get(id).is_none_or(|p| {
                                Some(p.root.as_str())
                                    != canonical.as_ref().and_then(|path| path.to_str())
                            })
                        })
                    {
                        receipt.error = Some(format!(
                            "The Project folder no longer matches its workspace: {}",
                            workspace.display()
                        ));
                    } else if state.setup.as_ref().is_some_and(|s| {
                        s.checking
                            || s.availability.is_none()
                            || s.selection.is_none()
                            || s.error.is_some()
                    }) {
                        receipt.error =
                            Some("Complete provider setup before sending a message".into());
                    } else {
                        let workspace = canonical.unwrap().to_string_lossy().into_owned();
                        if state.active_workspaces.contains_key(&workspace) {
                            receipt.error =
                                Some(format!("A Turn is already active in {workspace}"));
                        } else {
                            let descriptor = self.0.provider.descriptor();
                            let selection = state
                                .setup
                                .as_ref()
                                .and_then(|s| s.selection.clone())
                                .unwrap_or(ModelSelection {
                                    provider: descriptor.name.clone(),
                                    model: "Scripted peer".into(),
                                    effort: None,
                                });
                            let session_id = id();
                            let turn_id = id();
                            let timestamp = now();
                            let summary = SessionSummary {
                                project_id: state.setup.as_ref().and_then(|s| s.project_id.clone()),
                                pinned: false,
                                unread: false,
                                id: session_id.clone(),
                                title: text.chars().take(64).collect(),
                                workspace: workspace.clone(),
                                provider: descriptor.name,
                                provider_instance: "default".into(),
                                provider_conversation_reference: None,
                                continuation_unavailable_reason: Some("This Session cannot be continued because its provider conversation was not confirmed".into()),
                                created_at_ms: timestamp,
                                last_activity_at_ms: timestamp,
                                latest_turn_status: TurnStatus::Working,
                                latest_model_selection: selection.clone(),
                                pending_requests: 0,
                            };
                            let turn = Turn {
                                id: turn_id.clone(),
                                session_id: session_id.clone(),
                                position: 0,
                                model_selection: selection.clone(),
                                runtime_mode: descriptor.runtime_mode,
                                status: TurnStatus::Working,
                                error: None,
                                started_at_ms: timestamp,
                                settled_at_ms: None,
                            };
                            let item = Item {
                                id: id(),
                                session_id: session_id.clone(),
                                turn_id: turn_id.clone(),
                                position: 0,
                                completed: true,
                                kind: ItemKind::UserMessage,
                                text: text.clone(),
                                created_at_ms: timestamp,
                                provider_reference: None,
                                work: None,
                            };
                            changes.extend([
                                EntityUpdate::SessionChanged { session: summary },
                                EntityUpdate::TurnChanged {
                                    session_id: session_id.clone(),
                                    turn,
                                },
                                EntityUpdate::ItemChanged {
                                    session_id: session_id.clone(),
                                    item,
                                },
                            ]);
                            receipt.accepted = true;
                            receipt.session_id = Some(session_id.clone());
                            receipt.turn_id = Some(turn_id.clone());
                            next_selection = Some(Some(session_id.clone()));
                            effect = Some(Effect::Start {
                                session_id,
                                turn_id,
                                request: StartRequest {
                                    workspace: PathBuf::from(workspace),
                                    text,
                                    model_selection: selection,
                                    conversation_reference: None,
                                    acknowledged_versions: state
                                        .acknowledged_versions
                                        .iter()
                                        .cloned()
                                        .collect(),
                                    runtime_registry: Some(Arc::new(StoreRuntimeRegistry::new(
                                        Arc::downgrade(&self.0),
                                    ))),
                                },
                            });
                        }
                    }
                }
                Command::Interrupt {
                    session_id,
                    turn_id,
                    ..
                } => {
                    if let Some(session) = state.sessions.get(&session_id) {
                        if let Some(index) = session.turns.get(&turn_id) {
                            let mut turn = session.detail.turns[*index].clone();
                            receipt.accepted = true;
                            receipt.session_id = Some(session_id.clone());
                            receipt.turn_id = Some(turn_id.clone());
                            if turn.status == TurnStatus::Working {
                                turn.status = TurnStatus::Stopping;
                                changes.push(EntityUpdate::TurnChanged {
                                    session_id: session_id.clone(),
                                    turn,
                                });
                                close_requests(
                                    session,
                                    &turn_id,
                                    RequestStatus::Cancelled,
                                    &mut changes,
                                );
                                let mut summary = session.summary.clone();
                                summary.latest_turn_status = TurnStatus::Stopping;
                                summary.pending_requests = 0;
                                summary.last_activity_at_ms = now();
                                changes.push(EntityUpdate::SessionChanged { session: summary });
                                effect = Some(Effect::Interrupt { session_id });
                            }
                        } else {
                            receipt.error = Some("Turn not found".into());
                        }
                    } else {
                        receipt.error = Some("Session not found".into());
                    }
                }
            }
        }
        if matches!(effect, Some(Effect::Start { .. })) {
            let Some(preflight) = prepared.as_ref() else {
                let provider = self.0.provider.for_turn();
                let generation = state.setup_generation;
                drop(state);
                let result = provider.prepare_version();
                // Revalidate the command and its receipt after provider I/O. Other
                // Sessions, selection and shutdown remain responsive while it waits.
                return self.dispatch_prepared(
                    command,
                    Some(PreparedVersion {
                        provider,
                        generation,
                        result,
                    }),
                );
            };
            let mut refusal = None;
            if preflight.generation != state.setup_generation {
                refusal = Some(
                    "Provider setup changed while checking its version. Send the message again."
                        .to_string(),
                );
            } else if let Ok(Some(version)) = &preflight.result
                && !version.tested
                && !state.acknowledged_versions.contains(&version.version)
            {
                refusal = Some(
                    "Acknowledge the untested provider version before starting work".to_string(),
                );
            }
            if let Some(error) = refusal {
                changes.clear();
                effect = None;
                next_selection = None;
                receipt.accepted = false;
                receipt.turn_id = None;
                receipt.session_id = match &command {
                    Command::SendMessage { session_id, .. } => Some(session_id.clone()),
                    _ => None,
                };
                receipt.error = Some(error);
            }
            if preflight.generation == state.setup_generation
                && let Ok(Some(version)) = &preflight.result
                && let Some(mut setup) = state.setup.clone()
            {
                setup.untested_version = (!version.tested).then(|| version.version.clone());
                setup.acknowledged_version = state
                    .acknowledged_versions
                    .contains(&version.version)
                    .then(|| version.version.clone());
                changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
            }
        }
        if !self.transition(&mut state, changes, Some(&receipt), true) {
            receipt.accepted = false;
            receipt.session_id = None;
            receipt.turn_id = None;
            receipt.error = Some("History write failed; command was not accepted".into());
            return receipt;
        }
        state
            .receipts
            .insert(receipt.command_id.clone(), receipt.clone());
        if let Some(selected) = next_selection {
            state.selected_session = selected;
        }
        if let Some(effect) = effect {
            self.execute(&mut state, effect, prepared);
        }
        receipt
    }
    fn execute(&self, state: &mut State, effect: Effect, prepared: Option<PreparedVersion>) {
        match effect {
            Effect::InvalidateTarget => {
                state.setup_generation += 1;
                if let Some(job) = state.setup_job.take() {
                    job.abort();
                }
            }
            Effect::Inspect {
                generation,
                workspace,
                model,
                effort,
            } => self.inspect(state, generation, workspace, model, effort),
            Effect::Start {
                session_id,
                turn_id,
                request,
            } => {
                let (controls, control_rx) = mpsc::unbounded_channel();
                let engine = Arc::downgrade(&self.0);
                let provider = prepared.expect("Start was prepared before commit").provider;
                let target = session_id.clone();
                let runtime_turn = turn_id.clone();
                let task = tokio::spawn(async move {
                    Self::run_provider(engine, provider, target, turn_id, request, control_rx)
                        .await;
                });
                state.runtimes.insert(
                    session_id,
                    Runtime {
                        controls,
                        task: Some(task),
                        turn_id: runtime_turn,
                        setup_generation: state.setup_generation,
                    },
                );
            }
            Effect::AcknowledgeVersion { version } => {
                state.acknowledged_versions.insert(version);
            }
            Effect::Interrupt { session_id } => {
                revoke(state, &session_id);
                if let Some(runtime) = state.runtimes.get(&session_id) {
                    let _ = runtime.controls.send(ProviderControl::Interrupt);
                }
            }
            Effect::Answer {
                session_id,
                request_id,
                control,
                permit,
            } => {
                state
                    .response_permits
                    .entry(session_id.clone())
                    .or_default()
                    .insert(request_id, permit);
                if let Some(runtime) = state.runtimes.get(&session_id) {
                    let _ = runtime.controls.send(control);
                }
            }
        }
    }
    async fn run_provider(
        engine: Weak<Inner>,
        provider: Arc<dyn Provider>,
        session_id: String,
        turn_id: String,
        request: StartRequest,
        controls: mpsc::UnboundedReceiver<ProviderControl>,
    ) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let ingest = |event| {
            if let Some(inner) = engine.upgrade() {
                Self(inner).ingest(&session_id, &turn_id, event);
            }
        };
        let result = {
            let provider = provider.run(request, controls, sender);
            tokio::pin!(provider);
            // Ingest serially, without a provider I/O await in the command path.
            let result = loop {
                tokio::select! {
                    biased;
                    event = receiver.recv() => match event {
                        Some(event) => ingest(event),
                        None => break provider.await,
                    },
                    result = &mut provider => break result,
                }
            };
            // Drain frames accepted before process completion before detecting missing terminal.
            while let Ok(event) = receiver.try_recv() {
                ingest(event);
            }
            result
        };
        if let Err(error) = result {
            ingest(ProviderEvent::Terminal {
                outcome: Outcome::Failed { message: error },
            });
        } else {
            let closing = engine
                .upgrade()
                .is_none_or(|inner| inner.state.lock().unwrap().closing);
            if !closing {
                ingest(ProviderEvent::Terminal {
                    outcome: Outcome::Failed {
                        message: "Provider ended without a terminal event".into(),
                    },
                });
            }
        }
        if let Some(inner) = engine.upgrade() {
            let mut state = inner.state.lock().unwrap();
            if !state.closing {
                state.runtimes.remove(&session_id);
            }
        }
    }

    pub async fn shutdown(&self) {
        let (runtimes, setup_job) = {
            let mut state = self.0.state.lock().unwrap();
            state.closing = true;
            for permits in state.response_permits.values() {
                for permit in permits.values() {
                    permit.revoke();
                }
            }
            let setup_job = state.setup_job.take();
            if let Some(job) = &setup_job {
                job.abort();
            }
            (std::mem::take(&mut state.runtimes), setup_job)
        };
        if let Some(job) = setup_job {
            let _ = job.await;
        }
        for runtime in runtimes.values() {
            let _ = runtime.controls.send(ProviderControl::Shutdown);
        }
        for mut runtime in runtimes.into_values() {
            if let Some(task) = runtime.task.take() {
                let _ = task.await;
            }
        }
        let mut state = self.0.state.lock().unwrap();
        if !Self::storage_failed(&state) {
            let changes = recovery(
                &state,
                "Application closed during this Turn. Unfinished content was not saved; work outcome is unconfirmed.",
            );
            if !changes.is_empty() {
                self.transition(&mut state, changes, None, true);
            }
        }
    }
}
enum Effect {
    InvalidateTarget,
    AcknowledgeVersion {
        version: String,
    },
    Inspect {
        generation: u64,
        workspace: PathBuf,
        model: Option<String>,
        effort: Option<String>,
    },
    Start {
        session_id: String,
        turn_id: String,
        request: StartRequest,
    },
    Interrupt {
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
    if let Some(permits) = state.response_permits.remove(session_id) {
        for permit in permits.values() {
            permit.revoke();
        }
    }
}
fn close_requests(
    session: &SessionState,
    turn_id: &str,
    status: RequestStatus,
    changes: &mut Vec<EntityUpdate>,
) {
    for index in session.pending_requests.get(turn_id).into_iter().flatten() {
        let request = &session.detail.requests[*index];
        if request.turn_id == turn_id && request.status == RequestStatus::Pending {
            let mut request = request.clone();
            request.status = status;
            request.uncertain = request.selected_option.is_some();
            changes.push(EntityUpdate::RequestChanged {
                session_id: session.summary.id.clone(),
                request,
            });
        }
    }
}
fn recovery(state: &State, notice: &str) -> Vec<EntityUpdate> {
    let mut changes = vec![];
    for session in state.sessions.values() {
        let mut changed = false;
        for turn in &session.detail.turns {
            if turn.status.is_active() {
                let mut turn = turn.clone();
                turn.status = TurnStatus::Interrupted;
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
        for item in &session.detail.items {
            if !item.completed {
                let mut item = item.clone();
                item.text.clear();
                if let Some(work) = &mut item.work {
                    work.status = WorkStatus::Unconfirmed;
                    work.output.clear();
                    work.output_dropped_bytes = 0;
                    for change in &mut work.changes {
                        change.diff.clear();
                    }
                }
                if item != session.detail.items[session.items[&item.id]] {
                    changes.push(EntityUpdate::ItemChanged {
                        session_id: session.summary.id.clone(),
                        item,
                    });
                }
            }
        }
        if changed {
            let mut summary = session.summary.clone();
            summary.latest_turn_status = TurnStatus::Interrupted;
            if state.selected_session.as_deref() != Some(session.summary.id.as_str()) {
                summary.unread = true;
            }
            summary.pending_requests = 0;
            summary.last_activity_at_ms = now();
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
    }
    changes
}

#[cfg(test)]
mod continuation_tests;
#[cfg(test)]
mod foundation_cost;
#[cfg(test)]
mod organization_tests;
