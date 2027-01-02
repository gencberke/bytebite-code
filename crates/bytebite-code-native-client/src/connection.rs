//! The native event stream carries typed projections. No local IPC serialization,
//! polling, or second source of provider/Turn state.
use async_channel::{Receiver, SendError, Sender, TrySendError};
use bytebite_code_contracts::*;
use bytebite_code_engine::{Engine, LocalForkOpening, LocalTarget, Subscription};
use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    time::Duration,
};
use tokio::{
    sync::broadcast::error::{RecvError, TryRecvError},
    task::JoinHandle,
};

mod changes;
pub use changes::{Change, Changes, Drawn};

pub const NOTIFICATION_SETTING_KEY: &str = "notifications";
pub const STABLE_CONNECTION: Duration = Duration::from_secs(30);

pub struct Model {
    pub snapshot: Snapshot,
    pub reads: crate::activity::state::ReadTimes,
    pub settings: SettingsSnapshot,
    pub resources: Option<Box<ResourceUsageSample>>,
    queue_targets: HashMap<String, LocalTarget>,
    // A button press belongs to one occurrence of the wait. Unrelated
    // progress must not invalidate it, even in a busy Session.
    archive_waits: HashMap<String, u32>,
    /// Where the last lookup found its Session. Most ask for the same one.
    found: Cell<usize>,
}

pub enum Delivery {
    Reconnected(Box<Model>),
    Events(Vec<EngineEvent>),
    Offline,
}

pub struct Connection {
    task: JoinHandle<()>,
    #[cfg(feature = "driver")]
    gaps: Sender<()>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub type Connected = (Connection, Model, Receiver<Delivery>);

impl Connection {
    pub(crate) fn start(engine: Engine) -> Result<Connected, String> {
        let (model, live) = subscribe(&engine)?;
        let (tx, rx) = async_channel::bounded(8);
        #[cfg(feature = "driver")]
        let (gaps, inject) = async_channel::bounded(3);
        let task = tokio::spawn(forward(
            engine,
            live,
            model.snapshot.sequence,
            tx,
            #[cfg(feature = "driver")]
            inject,
        ));
        Ok((
            Self {
                task,
                #[cfg(feature = "driver")]
                gaps,
            },
            model,
            rx,
        ))
    }

    /// Exercise both recovery subscriptions and then the offline path.
    #[cfg(feature = "driver")]
    pub fn lose_events(&self) -> bool {
        (0..3).all(|_| self.gaps.try_send(()).is_ok())
    }
}

type Live = tokio::sync::broadcast::Receiver<EngineEvent>;

fn subscribe(engine: &Engine) -> Result<(Model, Live), String> {
    let Subscription { snapshot, events } = engine.subscribe();
    let settings = engine.read_settings().or_else(|error| {
        // Storage failure must still reach the window with its recovery message.
        if snapshot.storage.as_ref().is_some_and(|s| s.error.is_some()) {
            Ok(SettingsSnapshot {
                sequence: snapshot.sequence,
                settings: vec![],
            })
        } else {
            Err(error)
        }
    })?;
    let queue_targets = snapshot
        .sessions
        .iter()
        .filter_map(|row| LocalTarget::queue(&snapshot.epoch, row).map(|t| (row.id.clone(), t)))
        .collect();
    Ok((
        Model {
            queue_targets,
            archive_waits: snapshot
                .sessions
                .iter()
                .filter(|s| s.archive_wait.is_some())
                .map(|s| (s.id.clone(), snapshot.sequence))
                .collect(),
            reads: Default::default(),
            snapshot,
            settings,
            resources: None,
            found: Cell::default(),
        },
        events,
    ))
}

/// The most events one window update applies, even if a commit has more.
const BATCH_EVENTS: usize = 24;
/// How long streamed text waits for more of itself.
const TEXT_WAIT: Duration = Duration::from_millis(8);
/// Events held while the window takes none. Past either, a snapshot is cheaper.
const BACKLOG_EVENTS: usize = 4096;
const BACKLOG_BYTES: usize = 8 * 1024 * 1024;

/// Nothing the window follows closely: these may wait to arrive together.
fn streams(update: &EngineUpdate) -> bool {
    matches!(
        update,
        EngineUpdate::ContentAppended { .. } | EngineUpdate::SessionPreviewChanged { .. }
    )
}

/// The size of an event as one encoding of it, without building that.
fn event_bytes(event: &EngineEvent) -> usize {
    struct Counter(usize);
    impl std::io::Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = Counter(0);
    serde_json::to_writer(&mut counter, event).map_or(BACKLOG_BYTES, |()| counter.0)
}

/// The subscription can no longer continue the sequence the window has.
struct Gap;

/// The live subscription and the last event taken from it in order.
struct Follower {
    live: Live,
    sequence: u32,
    /// Taken while an earlier batch still waited for the window.
    backlog: VecDeque<(EngineEvent, usize)>,
    backlog_bytes: usize,
}

impl Follower {
    fn new(live: Live, sequence: u32) -> Self {
        Self {
            live,
            sequence,
            backlog: VecDeque::new(),
            backlog_bytes: 0,
        }
    }

    fn follows(&mut self, event: &EngineEvent) -> Result<(), Gap> {
        if self.sequence.checked_add(1) != Some(event.sequence) {
            return Err(Gap);
        }
        self.sequence = event.sequence;
        Ok(())
    }

    /// What reaches the window with `first`: a burst of text, the rest of the
    /// commit an event belongs to, and whatever already waits.
    async fn batch(
        &mut self,
        engine: &Engine,
        first: EngineEvent,
    ) -> Result<Vec<EngineEvent>, Gap> {
        self.follows(&first)?;
        let deadline = tokio::time::Instant::now() + TEXT_WAIT;
        let mut text = streams(&first.update);
        let mut batch = vec![first];
        while batch.len() < BATCH_EVENTS {
            // A commit publishes its events one by one, so the rest of it can
            // be a moment behind. Nothing else holds a control change up.
            let event = if text || self.sequence < engine.published_batch_end() {
                match tokio::time::timeout_at(deadline, self.live.recv()).await {
                    Ok(event) => event.map_err(|_| Gap)?,
                    Err(_) => break,
                }
            } else {
                match self.live.try_recv() {
                    Ok(event) => event,
                    Err(TryRecvError::Lagged(_)) => return Err(Gap),
                    Err(TryRecvError::Empty | TryRecvError::Closed) => break,
                }
            };
            self.follows(&event)?;
            text &= streams(&event.update);
            batch.push(event);
        }
        Ok(batch)
    }

    fn take_backlog(&mut self) -> Option<Vec<EngineEvent>> {
        let count = self.backlog.len().min(BATCH_EVENTS);
        if count == 0 {
            return None;
        }
        let held = self.backlog.drain(..count);
        Some(
            held.map(|(event, bytes)| {
                self.backlog_bytes -= bytes;
                event
            })
            .collect(),
        )
    }

    fn hold(&mut self, event: EngineEvent) -> Result<(), Gap> {
        self.follows(&event)?;
        let bytes = event_bytes(&event);
        self.backlog_bytes += bytes;
        self.backlog.push_back((event, bytes));
        if self.backlog.len() > BACKLOG_EVENTS || self.backlog_bytes > BACKLOG_BYTES {
            return Err(Gap);
        }
        Ok(())
    }

    /// Hand a batch to the window. While the window is busy, keep taking events
    /// from the engine, whose own ring holds only a few hundred.
    async fn deliver(
        &mut self,
        tx: &Sender<Delivery>,
        batch: Vec<EngineEvent>,
    ) -> Result<Result<(), Gap>, SendError<Delivery>> {
        let batch = match tx.try_send(Delivery::Events(batch)) {
            Ok(()) => return Ok(Ok(())),
            Err(TrySendError::Closed(batch)) => return Err(SendError(batch)),
            Err(TrySendError::Full(batch)) => batch,
        };
        let sending = tx.send(batch);
        tokio::pin!(sending);
        loop {
            tokio::select! {
                biased;
                sent = &mut sending => return sent.map(Ok),
                event = self.live.recv() => {
                    let held = event.map_err(|_| Gap).and_then(|event| self.hold(event));
                    if held.is_err() {
                        // The snapshot that follows covers what waits here.
                        self.backlog.clear();
                        return sending.await.map(|()| Err(Gap));
                    }
                }
            }
        }
    }
}

async fn forward(
    engine: Engine,
    live: Live,
    sequence: u32,
    tx: Sender<Delivery>,
    #[cfg(feature = "driver")] gaps: Receiver<()>,
) {
    let mut recoveries = 0;
    let mut subscribed = tokio::time::Instant::now();
    let mut follower = Follower::new(live, sequence);
    loop {
        let batch = if let Some(batch) = follower.take_backlog() {
            Ok(batch)
        } else {
            #[cfg(not(feature = "driver"))]
            let first = follower.live.recv().await;
            #[cfg(feature = "driver")]
            let first = tokio::select! {
                biased;
                Ok(()) = gaps.recv() => Err(RecvError::Lagged(1)),
                event = follower.live.recv() => event,
            };
            match first {
                Err(RecvError::Closed) => break,
                Err(RecvError::Lagged(_)) => Err(Gap),
                Ok(first) => follower.batch(&engine, first).await,
            }
        };
        // A window that fell too far behind reads a snapshot when it is ready
        // for one. Its own pace says nothing about the connection.
        let mut behind = false;
        if let Ok(batch) = batch {
            match follower.deliver(&tx, batch).await {
                Err(_) => return,
                Ok(Ok(())) => continue,
                Ok(Err(Gap)) => behind = true,
            }
        }
        // A replacement subscription is atomic with its snapshot. Never append a
        // fragment to the pre-gap revision or resubmit an uncertain command.
        // A single event between bursts of lag is not a healthy stream.
        // Bound the number of eager full snapshots in a noisy interval.
        if subscribed.elapsed() >= STABLE_CONNECTION {
            recoveries = 0;
        }
        recoveries += u32::from(!behind);
        if recoveries > 2 {
            break;
        }
        let source = engine.clone();
        match tokio::task::spawn_blocking(move || subscribe(&source)).await {
            Ok(Ok((model, next))) => {
                subscribed = tokio::time::Instant::now();
                follower = Follower::new(next, model.snapshot.sequence);
                if tx
                    .send(Delivery::Reconnected(Box::new(model)))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            _ => break,
        }
    }
    let _ = tx.send(Delivery::Offline).await;
}

fn replace<T>(items: &mut Vec<T>, value: T, same: impl Fn(&T, &T) -> bool) {
    if let Some(existing) = items.iter_mut().find(|old| same(old, &value)) {
        *existing = value;
    } else {
        items.push(value);
    }
}

impl Model {
    pub fn session(&self, id: &str) -> Option<&SessionSummary> {
        let sessions = &self.snapshot.sessions;
        Self::session_index(sessions, &self.found, id).map(|index| &sessions[index])
    }

    // Classifying an incoming update already located its Session. Recheck the
    // ID in case removal or a new snapshot moved it before applying the update.
    fn session_index(sessions: &[SessionSummary], found: &Cell<usize>, id: &str) -> Option<usize> {
        let index = found.get();
        if sessions.get(index).is_some_and(|row| row.id == id) {
            return Some(index);
        }
        let index = sessions.iter().position(|row| row.id == id)?;
        found.set(index);
        Some(index)
    }

    /// Capture at render time. A click may arrive after the row has changed.
    pub fn queue_target(&self, session: &str) -> Option<&LocalTarget> {
        self.queue_targets.get(session)
    }

    pub fn archive_wait_observed(&self, session: &str) -> Option<u32> {
        self.archive_waits.get(session).copied()
    }

    /// History cannot be written, so no new work may start.
    pub fn storage_unavailable(&self) -> bool {
        self.snapshot
            .storage
            .as_ref()
            .is_some_and(|s| s.error.is_some())
    }

    pub fn check(&self, instance: &str) -> Option<&ProviderCheck> {
        self.snapshot
            .provider_checks
            .iter()
            .find(|p| p.provider_instance == instance)
    }

    pub fn setting(&self, key: &str) -> Option<&serde_json::Value> {
        self.settings
            .settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| &s.value)
    }

    /// The receiver has already checked that the sequence is contiguous.
    pub fn apply(&mut self, event: EngineEvent) {
        let EngineEvent { sequence, update } = event;
        let s = &mut self.snapshot;
        s.sequence = sequence;
        use EngineUpdate::*;
        match update {
            SessionChanged { session } => {
                // Hash only on a queue change. Text fragments, timers and
                // repaints must never rescan a queue of large prompts.
                let old = Self::session_index(&s.sessions, &self.found, &session.id)
                    .map(|index| &mut s.sessions[index]);
                if old.as_ref().and_then(|s| s.archive_wait.as_ref())
                    != session.archive_wait.as_ref()
                {
                    if session.archive_wait.is_some() {
                        self.archive_waits.insert(session.id.clone(), sequence);
                    } else {
                        self.archive_waits.remove(&session.id);
                    }
                }
                if old.as_ref().is_none_or(|row| {
                    row.queue != session.queue
                        || row.provider_instance != session.provider_instance
                        || row.archive.is_some() != session.archive.is_some()
                }) {
                    match LocalTarget::queue(&s.epoch, &session) {
                        Some(target) => {
                            self.queue_targets.insert(session.id.clone(), target);
                        }
                        None => {
                            self.queue_targets.remove(&session.id);
                        }
                    }
                }
                if let Some(row) = old {
                    self.reads
                        .changed(row, &session, chrono::Utc::now().timestamp_millis());
                    *row = session;
                } else {
                    s.sessions.push(session);
                }
            }
            SessionPreviewChanged {
                session_id,
                preview,
                last_activity_at_ms,
            } => {
                if let Some(index) = Self::session_index(&s.sessions, &self.found, &session_id) {
                    let row = &mut s.sessions[index];
                    row.latest_turn_preview = preview;
                    if let Some(at) = last_activity_at_ms {
                        row.last_activity_at_ms = at;
                    }
                }
            }
            SessionRemoved { session_id } | SessionArchived { session_id } => {
                self.reads.forget(&session_id);
                self.queue_targets.remove(&session_id);
                self.archive_waits.remove(&session_id);
                s.sessions.retain(|item| item.id != session_id);
                s.restart_continuations
                    .retain(|item| item.session_id != session_id);
                for ids in [
                    &mut s.background_task_sessions,
                    &mut s.background_agent_sessions,
                ]
                .into_iter()
                .flatten()
                {
                    ids.retain(|id| id != &session_id);
                }
            }
            ProjectChanged { project } => replace(&mut s.projects, project, |a, b| a.id == b.id),
            ProjectRemoved { project_id } => s.projects.retain(|item| item.id != project_id),
            ProviderCheckChanged { check } => replace(&mut s.provider_checks, check, |a, b| {
                a.provider_instance == b.provider_instance
            }),
            ProviderCheckRemoved { provider_instance } => s
                .provider_checks
                .retain(|p| p.provider_instance != provider_instance),
            ProviderUpdatesChanged { updates } => s.provider_updates = updates,
            ProviderProfilesChanged { profiles } => {
                s.provider_checks.retain(|p| {
                    !s.provider_profiles
                        .iter()
                        .any(|old| old.provider_instance == p.provider_instance)
                        || profiles
                            .iter()
                            .any(|active| active.provider_instance == p.provider_instance)
                });
                s.command_catalogs.retain(|catalog| {
                    let instance = &catalog.provider_instance;
                    s.provider_profiles
                        .iter()
                        .find(|p| &p.provider_instance == instance)
                        .is_none_or(|old| {
                            profiles.iter().any(|p| {
                                &p.provider_instance == instance && p.revision == old.revision
                            })
                        })
                });
                s.provider_profiles = profiles;
            }
            RemovedProvidersChanged { removed } => s.removed_providers = removed,
            UsageLimitsChanged { limits } => replace(&mut s.usage_limits, limits, |a, b| {
                a.provider_instance == b.provider_instance
            }),
            UsageLimitsRemoved { provider_instance } => s
                .usage_limits
                .retain(|p| p.provider_instance != provider_instance),
            CommandCatalogChanged { catalog } => {
                replace(&mut s.command_catalogs, catalog, |a, b| {
                    a.provider_instance == b.provider_instance && a.workspace == b.workspace
                })
            }
            CommandCatalogRemoved {
                provider_instance,
                workspace,
            } => s
                .command_catalogs
                .retain(|p| p.provider_instance != provider_instance || p.workspace != workspace),
            SettingChanged { setting } if sequence > self.settings.sequence => {
                replace(&mut self.settings.settings, setting, |a, b| a.key == b.key);
                self.settings.sequence = sequence;
            }
            SettingRemoved { key } if sequence > self.settings.sequence => {
                self.settings.settings.retain(|v| v.key != key);
                self.settings.sequence = sequence;
            }
            SessionControlChanged {
                session_id,
                has_background_tasks,
                has_background_agents,
                ..
            } => {
                for (list, present) in [
                    (&mut s.background_task_sessions, has_background_tasks),
                    (&mut s.background_agent_sessions, has_background_agents),
                ] {
                    if let Some(present) = present {
                        let ids = list.get_or_insert_default();
                        ids.retain(|id| id != &session_id);
                        if present {
                            ids.push(session_id.clone());
                        }
                    }
                }
            }
            RestartContinuationChanged {
                session_id,
                continuation,
            } => {
                s.restart_continuations
                    .retain(|item| item.session_id != session_id);
                s.restart_continuations.extend(continuation);
            }
            DraftChanged { draft } => s.draft = draft,
            StorageChanged { storage } => s.storage = Some(storage),
            RuntimeRecoveryChanged { error } => {
                s.runtime_recovery_error = error;
                s.runtime_cleaning = false;
            }
            ResourceUsageChanged { sample } => self.resources = Some(sample),
            _ => {}
        }
    }
}

pub struct CommandOutcome {
    pub(crate) receipt: CommandReceipt,
    pub(crate) through: u32,
    pub(crate) destination_unavailable: bool,
    pub(crate) branch: Option<Box<Command>>,
    pub(crate) fork: Option<LocalForkOpening>,
    pub(crate) message_key: Option<String>,
}

pub(crate) enum MessageOrigin {
    First,
    Send(String),
    FollowUp(String),
}

impl CommandOutcome {
    pub fn receipt(&self) -> &CommandReceipt {
        &self.receipt
    }

    pub fn awaiting_fork(&self) -> bool {
        self.fork.is_some()
    }

    pub fn through(&self) -> u32 {
        self.through
    }

    pub(crate) fn origin(command: &Command) -> Option<MessageOrigin> {
        Some(match command.message_scope()? {
            MessageScope::New => MessageOrigin::First,
            MessageScope::Session(id) => {
                let key = crate::drafts::session_key(id);
                match command {
                    Command::SendMessage { .. }
                    | Command::SubmitAttachedMessage {
                        target: AttachedMessageTarget::Session { .. },
                        ..
                    } => MessageOrigin::Send(key),
                    _ => MessageOrigin::FollowUp(key),
                }
            }
        })
    }

    pub(crate) fn resolve(
        engine: &Engine,
        receipt: CommandReceipt,
        through: u32,
        origin: Option<MessageOrigin>,
    ) -> Result<Self, String> {
        // A replay can return an accepted receipt for an archived session.
        // Query the engine on this worker, before the UI settles its draft.
        let destination_unavailable = matches!(origin, Some(MessageOrigin::First))
            && receipt.accepted
            && !engine.session_is_active(
                receipt
                    .session_id
                    .as_deref()
                    .ok_or("Missing first message destination.")?,
            )?;
        let fork = if matches!(origin, Some(MessageOrigin::Send(_))) && receipt.accepted {
            engine.pending_local_fork(&receipt)?
        } else {
            None
        };
        let message_key = origin.map(|source| match source {
            MessageOrigin::First => crate::drafts::draft_key("new"),
            MessageOrigin::Send(key) | MessageOrigin::FollowUp(key) => key,
        });
        Ok(Self {
            receipt,
            through,
            fork,
            destination_unavailable,
            message_key,
            branch: None,
        })
    }
}

/// A stored observation can restrict a new admission. It can never select
/// a lookup, which only the client recovery path can request.
#[derive(Debug, PartialEq)]
pub(crate) enum Operation {
    Admit(Option<LocalTarget>),
    CheckMessage,
    CheckBranch,
}

/// Admission and completion are different. A join failure cannot establish
/// rejection; the sender must keep its pending identity for reconciliation.
pub(crate) async fn dispatch(
    engine: Engine,
    command: Command,
    operation: Operation,
) -> Result<CommandOutcome, String> {
    match command {
        Command::DeleteSession {
            command_id,
            session_id,
            remove_worktree,
        } if operation == Operation::Admit(None) => Ok(CommandOutcome {
            receipt: engine
                .dispatch_delete(command_id, session_id, remove_worktree)
                .await,
            through: 0,
            destination_unavailable: false,
            message_key: None,
            fork: None,
            branch: None,
        }),
        other => tokio::task::spawn_blocking(move || {
            let synchronize = matches!(
                &other,
                Command::Configure { .. }
                    | Command::StopBackgroundTask { .. }
                    | Command::SignInProvider { .. }
                    | Command::AddProviderProfile { .. }
                    | Command::RestoreProvider { .. }
                    | Command::UpdateProviders { .. }
                    | Command::DismissProviderUpdate { .. }
                    | Command::RefreshProviderUpdates { .. }
                    | Command::RefreshUsageLimits { .. }
                    | Command::RecheckProvider { .. }
                    | Command::AddProject { .. }
                    | Command::SelectProvider { .. }
                    | Command::ConfigureSessionModel { .. }
                    | Command::ConfigureWorkModes { .. }
                    | Command::ChooseDraftWorkspace { .. }
            ) || matches!(&other, Command::SaveSetting { setting, .. }
                if matches!(setting.key.as_str(), crate::activity::SIDEBAR_SETTING_KEY | NOTIFICATION_SETTING_KEY | APPEARANCE_SETTING_KEY | SESSION_VIEW_SETTING_KEY));
            let origin = CommandOutcome::origin(&other);
            let branch = matches!(
                &other,
                Command::CreateFork { .. } | Command::StartSideChat { .. }
            )
            .then(|| Box::new(other.clone()));
            let receipt = match (operation, branch.as_deref()) {
                (Operation::Admit(None), Some(opening)) => {
                    // A panic or failed publication can produce a synthetic refusal.
                    // Only the history transaction establishes the launch outcome.
                    engine.dispatch(other);
                    engine.local_branch_receipt(opening)?.receipt
                }
                (Operation::CheckBranch, Some(opening)) => {
                    engine.resolve_local_branch(opening)?.receipt
                }
                (Operation::CheckBranch, None) | (_, Some(_)) => {
                    return Err("Invalid opening request.".into());
                }
                (Operation::CheckMessage, None) => engine.local_message_receipt(&other)?.ok_or(
                    "Delivery is unconfirmed. Review the session before sending a new message.",
                )?,
                (Operation::Admit(target), None) if origin.is_some() => {
                    engine.deliver_local_message(other, target.as_ref())?
                }
                (Operation::Admit(Some(target)), None) => engine.dispatch_current(other, &target),
                (Operation::Admit(None), None) => engine.dispatch(other),
            };
            let through = if synchronize && receipt.accepted {
                engine.event_sequence()?
            } else {
                0
            };
            let mut outcome = CommandOutcome::resolve(&engine, receipt, through, origin)?;
            outcome.branch = branch;
            Ok(outcome)
        })
        .await
        .map_err(|_| {
            "Delivery could not be confirmed. Check the session before retrying.".to_owned()
        })?,
    }
}

#[cfg(test)]
#[tokio::test]
async fn setting_receipts_cover_the_saved_fields_before_the_next_edit() {
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(
        root.path().to_owned(),
        std::sync::Arc::new(bytebite_code_codex::CodexProvider::new(
            root.path().join("unused"),
        )),
    );
    let (mut model, mut events) = subscribe(&engine).unwrap();
    for (key, value) in [
        (
            NOTIFICATION_SETTING_KEY,
            serde_json::json!({"enabled":true,"inputNeeded":false,"workCompletes":true}),
        ),
        (
            APPEARANCE_SETTING_KEY,
            serde_json::json!({"conversationFontSize":16}),
        ),
    ] {
        let outcome = dispatch(
            engine.clone(),
            Command::SaveSetting {
                command_id: format!("edit-{key}"),
                setting: Setting {
                    key: key.into(),
                    value: value.clone(),
                },
            },
            Operation::Admit(None),
        )
        .await
        .unwrap();
        assert!(outcome.receipt().accepted);
        // Hold the stream until the receipt, then consume only what it promises.
        while model.snapshot.sequence < outcome.through() {
            model.apply(events.try_recv().unwrap());
        }
        assert_eq!(model.setting(key), Some(&value), "{key}");
    }
    engine.shutdown().await;
}

#[cfg(test)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn task_stop_receipt_covers_the_transition_before_another_surface_can_retry() {
    use bytebite_code_provider::{
        Provider, ProviderRuntime, RuntimeLaunch,
        background_task::{BackgroundEvent, DescribedTask},
        protocol::ProviderEvent,
    };
    use bytebite_code_provider_test_support::execution::scripted_runtime;
    use std::sync::Arc;
    use tokio::sync::mpsc::UnboundedSender;

    struct Worker;

    #[async_trait::async_trait]
    impl Provider for Worker {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(Self)
        }

        async fn open_runtime(
            &self,
            launch: RuntimeLaunch,
            _: &UnboundedSender<ProviderEvent>,
        ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
            Ok(scripted_runtime(
                launch,
                |_, mut controls, events| async move {
                    events
                        .send(ProviderEvent::BackgroundTask {
                            event: BackgroundEvent::Observed(DescribedTask {
                                id: "worker".into(),
                                item_reference: None,
                                kind: BackgroundTaskKind::Command,
                                label: "worker".into(),
                                output_while_running: false,
                            }),
                        })
                        .unwrap();
                    // Keep this generation alive until engine shutdown.
                    let _ = controls.recv().await;
                    Ok(())
                },
            ))
        }
    }

    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(root.path().into(), Arc::new(Worker));
    let (_, mut events) = subscribe(&engine).unwrap();
    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "run a background task".into(),
        expected_draft_revision: None,
    });
    assert!(start.accepted, "{start:?}");
    let session = start.session_id.unwrap();
    let task_id = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let EngineUpdate::BackgroundTaskChanged { session_id, task } =
                events.recv().await.unwrap().update
                && session_id == session
                && task.state == BackgroundTaskState::Running
            {
                break task.id.clone();
            }
        }
    })
    .await
    .unwrap();
    let stop = |token: &str| {
        dispatch(
            engine.clone(),
            Command::StopBackgroundTask {
                command_id: token.into(),
                session_id: session.clone(),
                task_id: task_id.clone(),
            },
            Operation::Admit(None),
        )
    };

    // Delay consumption of the stream until the command receipt arrives.
    let accepted = stop("stop").await.unwrap();
    assert!(accepted.receipt().accepted, "{:?}", accepted.receipt());
    let mut observed = false;
    while let Ok(event) = events.try_recv() {
        if event.sequence > accepted.through() {
            break;
        }
        if let EngineUpdate::BackgroundTaskChanged { session_id, task } = event.update
            && session_id == session
            && task.id == task_id
            && matches!(task.state, BackgroundTaskState::Stopping { .. })
        {
            observed = true;
            break;
        }
    }
    let refused = stop("stale-stop").await.unwrap();
    engine.shutdown().await;
    assert!(
        observed,
        "the receipt released Stop before the task changed"
    );
    assert!(!refused.receipt().accepted);
    assert_eq!(refused.through(), 0);
}

#[cfg(test)]
mod tests;
