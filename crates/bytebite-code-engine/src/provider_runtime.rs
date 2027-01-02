//! Session attachment admission, idle eviction and generation-fenced cleanup.

use super::background_tasks::RuntimeTasks;
use super::provider_event_batch;
use super::provider_ingest::UsageReport;
use super::session_wake::Moment;
use super::{
    AdmissionResult, Engine, Inner, PreparedVersion, Runtime, RuntimeTurn, State, close_requests,
    revoke,
};
use bytebite_code_contracts::{EntityUpdate, RequestStatus, Turn};
use bytebite_code_provider::{
    Provider, ProviderControl, RuntimeGeneration, RuntimeLaunch, TurnRequest,
    background_task::BackgroundChannel,
    execution::{
        AttachmentClose, FollowupSettings, PromptReadiness, RuntimeActivity, RuntimeReuseKey,
        RuntimeTurnInput, drive_runtime_turn,
    },
    protocol::{Outcome, ProviderEvent, SteerResult},
};
use std::{
    future::pending,
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::sync::{Notify, mpsc, oneshot, watch};

pub(super) const QUIET_LIMIT: Duration = Duration::from_secs(30 * 60);
/// Why an admitted Turn that had not started yet fails after a profile change.
pub(super) const PROFILE_CHANGED_WHILE_WAITING: &str =
    "The session's provider profile changed while this turn was waiting. Send the message again.";
const QUIET_CAP: usize = 5;

/// `first` with what else already waits: one bounded batch, without waiting.
fn batch(
    first: ProviderEvent,
    receiver: &mut mpsc::UnboundedReceiver<ProviderEvent>,
) -> Vec<ProviderEvent> {
    let mut batch = vec![first];
    while batch.len() < 32
        && let Ok(event) = receiver.try_recv()
    {
        batch.push(event);
    }
    batch
}

/// Everything the next generation needs if the attached runtime cannot take
/// the Turn. Admission has already committed the Turn and its opening Item.
struct AdmittedTurn {
    id: String,
    launch: Box<RuntimeLaunch>,
    request: TurnRequest,
    provider: Arc<dyn Provider>,
    check_generation: u64,
    identity: Option<LaunchIdentity>,
    profile_changed: bool,
    controls: mpsc::UnboundedReceiver<ProviderControl>,
    /// Whether opening a new conversation for it may generate the title.
    generate_title: bool,
}

#[derive(Clone, PartialEq)]
pub(super) struct LaunchIdentity {
    key: RuntimeReuseKey,
    pub(super) version: Option<String>,
}

impl LaunchIdentity {
    /// Shared providers apply tool restrictions when opening each attachment.
    /// Keep them in the full identity used for follow-ups on that Session.
    pub(super) fn shared_process(&self) -> Self {
        let mut process = self.clone();
        process.key.tool_restrictions = None;
        process
    }
}

pub(super) enum DeliveryWindow {
    Open,
    Settings,
    AwaitingPrompt,
    PossibleWake { work: bool },
}

pub(super) struct Attachment {
    pub(super) identity: Option<LaunchIdentity>,
    pub(super) stale: bool,
    pub(super) last_verified_turn: Option<Turn>,
    /// Settings and an absorbed autonomous run can produce real work
    /// before the new prompt. Neither confirms an outstanding delivery.
    pub(super) delivery_window: DeliveryWindow,
    // Only work observed after the previous driven Turn can lead the next one.
    pub(super) continuation_since: Option<std::time::Instant>,
    // Sequence breaks ties when several Turns settle at the same clock instant.
    pub(super) quiet_since: Option<(Moment, u32)>,
    wake: Arc<Notify>,
    next: Option<AdmittedTurn>,
    pub(super) finished: watch::Receiver<bool>,
    pub(super) tasks: RuntimeTasks,
    pub(super) live_tasks: usize,
    pub(super) queue_waits_for_tasks: bool,
    capped: bool,
    /// This attachment's agent endpoint credential; dropping it revokes it.
    agent_credential: Option<super::agent_credentials::CredentialRegistration>,
}

impl Attachment {
    /// Teardown has begun: end the credential now, not when the runtime is
    /// finally dropped, which can take as long as the provider's own close.
    pub(super) fn revoke_agent_credential(&mut self) {
        self.agent_credential = None;
    }
}

impl State {
    pub(super) fn runtime_blocks(&self, session_id: &str) -> bool {
        self.runtime(session_id).is_some_and(|runtime| {
            runtime.turn.is_some() || runtime.shutdown.is_none() || runtime.attachment.is_none()
        })
    }

    fn quiet_since(&self, session_id: &str) -> Option<(Moment, u32)> {
        let runtime = self.runtime(session_id)?;
        let attachment = runtime.attachment.as_ref()?;
        if runtime.turn.is_some()
            || runtime.shutdown.is_none()
            || self.attachment_pinned(session_id)
        {
            return None;
        }
        attachment.quiet_since
    }

    /// Native children share the root credential. The endpoint cannot tell
    /// whose checklist it received while any such child is running.
    pub(super) fn bind_agent_progress(&self, session: &str) {
        if let Some(runtime) = self.runtime(session)
            && let Some(registration) = runtime
                .attachment
                .as_ref()
                .and_then(|a| a.agent_credential.as_ref())
        {
            registration.bind_turn(
                runtime
                    .turn
                    .as_ref()
                    .filter(|_| !self.subagent_working(session))
                    .map(|turn| turn.id.as_str()),
            );
        }
    }

    pub(super) fn task_pinned(&self, session: &str) -> bool {
        self.runtime(session)
            .and_then(|r| r.attachment.as_ref())
            .is_some_and(|attachment| {
                attachment.live_tasks != 0 || !attachment.tasks.final_outputs.is_empty()
            })
    }

    fn attachment_pinned(&self, session_id: &str) -> bool {
        self.task_pinned(session_id)
            || self
                .sessions
                .get(session_id)
                .is_some_and(|session| session.summary.pending_requests != 0)
    }
}

impl Engine {
    pub(super) fn must_wait_for_background(
        &self,
        state: &State,
        session: &str,
        launch: &RuntimeLaunch,
        prepared: &PreparedVersion,
    ) -> bool {
        if !state.task_pinned(session) {
            return false;
        }
        let version = match &prepared.result {
            AdmissionResult::Completed(Ok(Some(version))) => Some(version.version.clone()),
            _ => None,
        };
        let identity = prepared
            .provider
            .runtime_reuse_key(launch)
            .map(|key| LaunchIdentity { key, version });
        state
            .runtime(session)
            .and_then(|runtime| runtime.attachment.as_ref())
            .is_some_and(|attachment| {
                attachment.stale || attachment.identity.is_none() || attachment.identity != identity
            })
    }

    pub(super) fn admit_runtime_turn(
        &self,
        state: &mut State,
        session_id: String,
        id: String,
        launch: Box<RuntimeLaunch>,
        request: TurnRequest,
        prepared: PreparedVersion,
    ) {
        let version = match prepared.result {
            AdmissionResult::Completed(Ok(Some(version))) => Some(version.version),
            _ => None,
        };
        let identity = prepared
            .provider
            .runtime_reuse_key(&launch)
            .map(|key| LaunchIdentity { key, version });
        let generation = state
            .runtime(&session_id)
            .map_or(launch.generation, |runtime| runtime.generation);
        self.register_turn_changes(
            state,
            &session_id,
            &id,
            generation,
            launch.workspace.clone(),
            None,
        );
        if Self::storage_failed(state) {
            return;
        }
        if let Some(session) = state.sessions.get(&session_id)
            && let Some(current) = session.detail.turns.last().filter(|turn| turn.id == id)
        {
            use bytebite_code_provider::diagnostics::{Operation, Phase};
            let operation = if current
                .limit_continuation
                .as_ref()
                .is_some_and(|resume| resume.automatic)
            {
                Some(Operation::LimitResume)
            } else if current.automatic_restart_chain.is_some() {
                Some(Operation::RestartResume)
            } else if session.summary.delegated_by.is_some()
                && state.running_tasks.of_child(&session_id)
            {
                Some(Operation::DelegatedTurn)
            } else {
                None
            };
            if let Some(operation) = operation {
                self.activity(&session.summary.provider, operation, Phase::Admitted);
            }
        }
        let (controls, receive) = mpsc::unbounded_channel();
        let turn = RuntimeTurn {
            id: id.clone(),
            controls,
            offered_results: Default::default(),
            deferred_child_messages: Default::default(),
            native_boundary: None,
            final_usage: None,
            confirmed_work: false,
            started: false,
        };
        let admitted = AdmittedTurn {
            id,
            launch,
            request,
            provider: prepared.provider,
            check_generation: prepared.fences.check_generation,
            identity,
            profile_changed: false,
            controls: receive,
            generate_title: prepared.generate_title,
        };

        if let Some(runtime) = state.runtime_mut(&session_id) {
            // The lock orders admission against idle expiry, staleness and
            // process loss. The same Turn can wait across a generation change.
            let attachment = runtime.attachment.as_mut().expect("live attachment");
            let reuse = runtime.shutdown.is_some()
                && !attachment.stale
                && runtime.provider_instance == admitted.launch.provider_instance
                && attachment.identity.is_some()
                && attachment.identity == admitted.identity;
            attachment.quiet_since = None;
            // A reused process can serve a new Turn after a passive recheck.
            // Attribute prompt failures to the check that admitted this Turn.
            if reuse {
                runtime.check_generation = admitted.check_generation;
            }
            attachment.next = Some(admitted);
            if reuse {
                attachment.wake.notify_one();
            } else {
                runtime.request_close();
            }
            runtime.turn = Some(turn);
            state.bind_agent_progress(&session_id);
        } else {
            self.open_attachment(state, session_id.clone(), admitted, turn);
        }
        self.publish_control(state, session_id, true);
    }

    fn open_attachment(
        &self,
        state: &mut State,
        session_id: String,
        mut admitted: AdmittedTurn,
        turn: RuntimeTurn,
    ) {
        let generation = admitted.launch.generation;
        state.turn_changes.bind_generation(&turn.id, generation);
        let provider_instance = admitted.launch.provider_instance.clone();
        // The jobs this runtime starts are this Session's in the resource readout (GEN-44).
        if admitted.launch.runtime_registry.is_some() {
            admitted.launch.runtime_registry = Some(Arc::new(
                super::StoreRuntimeRegistry::new(
                    Arc::downgrade(&self.0),
                    provider_instance.clone(),
                )
                .serving(super::resource_usage::JobOwner::Session(session_id.clone())),
            ));
        }
        let agent_credential = self
            .0
            .agent_credentials
            .issue(super::agent_credentials::CallerScope {
                progress_turn: Some(turn.id.clone()),
                session_id: session_id.clone(),
                provider_instance: provider_instance.clone(),
                generation,
            })
            .map(|(mut grant, registration)| {
                grant.introduction = super::agent_introduction::introduction(state, &session_id);
                admitted.launch.agent_endpoint = Some(grant);
                registration
            });
        let check_generation = admitted.check_generation;
        let wake = Arc::new(Notify::new());
        let (shutdown, close) = oneshot::channel();
        let (completion, finished) = watch::channel(false);
        let (task_controls, receive_tasks) = mpsc::unbounded_channel();
        if admitted.launch.conversation_reference.is_none()
            && let Some(lineage) = state
                .sessions
                .get(&session_id)
                .and_then(|s| s.summary.fork.as_deref())
        {
            admitted.launch.fork = Some(self.fork_launch(
                lineage,
                session_id.clone(),
                admitted.id.clone(),
                generation,
            ));
        }
        let title_seed = (admitted.generate_title
            && admitted.launch.fork.is_none()
            && admitted.launch.conversation_reference.is_none()
            && !admitted.request.text.trim().is_empty())
        .then(|| admitted.request.text.clone());
        let identity = admitted.identity.clone();
        let capped = admitted.provider.caps_quiet_runtimes();
        let engine = Arc::downgrade(&self.0);
        let target = session_id.clone();
        let worker_wake = wake.clone();
        let task = tokio::spawn(async move {
            // A panic in the adapter cannot strand the Turn or its attachment.
            // Await the worker so all provider and registry handles drop first.
            let result = tokio::spawn(Self::drive_attachment(
                engine.clone(),
                target.clone(),
                admitted,
                worker_wake,
                close,
                receive_tasks,
            ))
            .await;
            Self::attachment_ended(&engine, &target, generation, result);
            completion.send_replace(true);
        });
        state.insert_runtime(
            session_id.clone(),
            Runtime {
                generation,
                shutdown: Some(shutdown),
                task: Some(task),
                check_generation,
                provider_instance,
                turn: Some(turn),
                attachment: Some(Attachment {
                    identity,
                    stale: false,
                    last_verified_turn: None,
                    delivery_window: DeliveryWindow::Open,
                    continuation_since: None,
                    quiet_since: None,
                    wake,
                    next: None,
                    finished,
                    tasks: RuntimeTasks::new(task_controls),
                    live_tasks: 0,
                    queue_waits_for_tasks: false,
                    capped,
                    agent_credential,
                }),
            },
        );
        if let Some(seed) = title_seed {
            self.schedule_title(state, session_id, seed);
        }
    }

    async fn drive_attachment(
        engine: Weak<Inner>,
        session_id: String,
        mut first: AdmittedTurn,
        wake: Arc<Notify>,
        mut close: oneshot::Receiver<()>,
        task_controls: mpsc::UnboundedReceiver<
            bytebite_code_provider::background_task::BackgroundControl,
        >,
    ) -> Result<AttachmentClose, String> {
        let generation = first.launch.generation;
        let provider = first.provider.clone();
        #[cfg(feature = "measure")]
        let workspace = first.launch.workspace.clone();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        #[cfg(feature = "measure")]
        let first_id = first.id.clone();
        #[cfg(feature = "measure")]
        let mut first_observer = Some(super::measurement::TurnObserver::new(
            &session_id,
            &first_id,
            &workspace,
        ));
        let mut lease = None;
        let opening = if provider.shares_runtime() {
            let acquire = async {
                let identity = first
                    .identity
                    .as_ref()
                    .ok_or("Missing shared runtime launch identity")?;
                super::shared_runtime::acquire(
                    &engine,
                    &session_id,
                    &first.launch,
                    identity,
                    &provider,
                )
                .await
            };
            match tokio::select! {
                biased;
                _ = &mut close => return Ok(AttachmentClose::Released),
                control = first.controls.recv() => {
                    if matches!(control, Some(ProviderControl::Interrupt))
                        && let Some(inner) = engine.upgrade()
                    {
                        let engine = Self(inner);
                        engine.mark_attachment_closing(&session_id, generation, false);
                        engine.ingest_for_runtime(&session_id, &first.id, Some(generation),
                            ProviderEvent::Terminal { outcome: Outcome::Interrupted });
                    }
                    return Ok(AttachmentClose::Released);
                }
                result = acquire => result,
            } {
                Ok((reservation, host)) => {
                    lease = Some(reservation);
                    host.open_attachment(*first.launch, &sender).await
                }
                Err(error) => Err(error),
            }
        } else {
            // Opening can read the provider first (OpenCode's configuration),
            // so Stop and Quit race it as they race a shared acquisition; the
            // dropped opening cleans up what it started. An opening already
            // done goes ahead, and the runtime then sees the Stop.
            tokio::select! {
                biased;
                _ = &mut close => return Ok(AttachmentClose::Released),
                result = provider.open_runtime(*first.launch, &sender) => result,
                control = first.controls.recv() => {
                    if matches!(control, Some(ProviderControl::Interrupt))
                        && let Some(inner) = engine.upgrade()
                    {
                        let engine = Self(inner);
                        engine.mark_attachment_closing(&session_id, generation, false);
                        engine.ingest_for_runtime(&session_id, &first.id, Some(generation),
                            ProviderEvent::Terminal { outcome: Outcome::Interrupted });
                    }
                    return Ok(AttachmentClose::Released);
                }
            }
        };
        let mut runtime = match opening {
            Ok(runtime) => runtime,
            Err(error) => {
                if let Some(inner) = engine.upgrade() {
                    let engine = Self(inner);
                    engine.mark_attachment_closing(&session_id, generation, false);
                    while let Ok(event) = receiver.try_recv() {
                        #[cfg(feature = "measure")]
                        if let Some(observer) = &first_observer {
                            observer.observe(&event);
                        }
                        engine.ingest_for_runtime(&session_id, &first.id, Some(generation), event);
                    }
                    engine.fail_runtime_turn(&session_id, &first.id, generation, error);
                }
                return Ok(AttachmentClose::Released);
            }
        };
        runtime.set_background_channel(BackgroundChannel::new(task_controls, sender.clone()));
        // A background command can print as fast between Turns as in one, so
        // its events are batched and leave SQLite off this task there too.
        let ingest_idle = async |batch: Vec<ProviderEvent>| {
            let target = (engine.clone(), session_id.clone());
            tokio::task::spawn_blocking(move || {
                let (engine, session) = target;
                for event in provider_event_batch::merged(batch) {
                    let Some(inner) = engine.upgrade() else { break };
                    Self(inner).ingest_between_turns(&session, generation, event);
                }
            })
            .await
            .expect("provider event ingestion failed");
        };
        let mut turn = (
            first.id,
            RuntimeTurnInput::Prompt(Box::new(first.request)),
            first.controls,
        );
        let mut attach = true;
        let mut close_received = false;
        'turns: loop {
            let (turn_id, input, controls) = turn;
            if matches!(input, RuntimeTurnInput::Prompt(_)) {
                Self::capture_turn_before(&engine, &session_id, &turn_id, generation).await;
            }
            let prompt_engine = engine.clone();
            let prompt_session = session_id.clone();
            let prompt_turn = turn_id.clone();
            runtime.set_prompt_guard(Arc::new(move || {
                prompt_engine
                    .upgrade()
                    .map_or(PromptReadiness::ProviderChanged, |inner| {
                        Self(inner).attachment_prompt_readiness(
                            &prompt_session,
                            generation,
                            &prompt_turn,
                        )
                    })
            }));
            #[cfg(feature = "measure")]
            let observer = first_observer.take().unwrap_or_else(|| {
                super::measurement::TurnObserver::new(&session_id, &turn_id, &workspace)
            });
            // One bounded batch in flight per attachment. Poll the adapter
            // again only after the commit, keeping its events ahead of its
            // outcome without making other Tokio tasks wait on SQLite.
            let mut target = Arc::new((engine.clone(), session_id.clone(), turn_id.clone()));
            let mut ingest = async |batch: Vec<ProviderEvent>, confirmed| {
                #[cfg(feature = "measure")]
                for event in &batch {
                    observer.observe(event);
                }
                let mut batch = provider_event_batch::merged(batch);
                if let Some(inner) = engine.upgrade() {
                    batch = Self(inner).ingest_live(&session_id, &target.2, generation, batch);
                }
                if batch.is_empty() {
                    return;
                }
                let mut cursor = target.clone();
                target = tokio::task::spawn_blocking(move || {
                    let mut batch = batch.into_iter().peekable();
                    while let Some(event) = batch.next() {
                        let (event, mut usage) =
                            provider_event_batch::with_usage(event, &mut batch);
                        let (engine, session, turn) = cursor.as_ref();
                        let Some(inner) = engine.upgrade() else { break };
                        let engine = Self(inner);
                        // Claude can already be sending the next reply in this batch.
                        // Retarget only this driver, after the boundary commits.
                        if let ProviderEvent::SteerResult {
                            command_id,
                            result: SteerResult::StartedNextTurn { previous_usage },
                        } = event
                        {
                            if let Some(next) = engine.advance_steer(
                                session,
                                turn,
                                generation,
                                &command_id,
                                previous_usage,
                            ) {
                                Arc::make_mut(&mut cursor).2 = next;
                            }
                        } else {
                            engine.ingest_reported(
                                session,
                                turn,
                                Some(generation),
                                event,
                                confirmed,
                                &mut usage,
                            );
                            // Nothing was saved that it could join.
                            if let Some(UsageReport { usage, context }) = usage {
                                engine.ingest_runtime_event(
                                    session,
                                    turn,
                                    Some(generation),
                                    ProviderEvent::UsageUpdated { usage, context },
                                    confirmed,
                                );
                            }
                        }
                    }
                    cursor
                })
                .await
                .expect("provider event ingestion failed");
            };
            let (end, reusable) = {
                let drive = drive_runtime_turn(
                    runtime.as_mut(),
                    attach,
                    input,
                    controls,
                    async {
                        let _ = (&mut close).await;
                        close_received = true;
                    },
                    &sender,
                );
                tokio::pin!(drive);
                // Keep the event receiver alive if polling the adapter unwinds.
                let guarded = std::future::poll_fn(|cx| {
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        drive.as_mut().poll(cx)
                    })) {
                        Ok(poll) => poll.map(Ok),
                        Err(panic) => std::task::Poll::Ready(Err(panic)),
                    }
                });
                tokio::pin!(guarded);
                loop {
                    tokio::select! {
                        biased;
                        Some(event) = receiver.recv() => ingest(batch(event, &mut receiver), true).await,
                        result = &mut guarded => match result {
                            Ok(end) => break end,
                            Err(panic) => {
                                while let Ok(event) = receiver.try_recv() {
                                    ingest(batch(event, &mut receiver), true).await;
                                }
                                std::panic::resume_unwind(panic);
                            }
                        },
                    }
                }
            };
            // Buffered adapter events precede the outcome returned by the
            // driver, and the attachment closing: a task a closing Turn ended,
            // such as an OpenCode child its Stop ended, ends as it reported
            // rather than lost with the attachment (GEN-302, fifth outside
            // review).
            while let Ok(event) = receiver.try_recv() {
                ingest(batch(event, &mut receiver), true).await;
            }
            if !reusable && let Some(inner) = engine.upgrade() {
                Self(inner).mark_attachment_closing(&session_id, generation, false);
            }
            let (outcome, confirmed) = match end {
                Ok(Some(terminal)) => {
                    if let Some(usage) = terminal.usage {
                        ingest(vec![ProviderEvent::UsageFinalized { usage }], true).await;
                    }
                    (terminal.outcome, terminal.cessation_confirmed)
                }
                other => {
                    let message = other
                        .err()
                        .unwrap_or_else(|| "Provider ended without a terminal event".into());
                    (
                        Outcome::Failed {
                            message,
                            detail: None,
                            limit: None,
                        },
                        false,
                    )
                }
            };
            ingest(vec![ProviderEvent::Terminal { outcome }], confirmed).await;

            if !reusable || close_received {
                break;
            }

            // The reader keeps draining even while the owner waits. A turn
            // notification and the timer both re-check the generation under
            // the engine lock before they may affect the attachment.
            turn = 'idle_result: loop {
                let quiet = engine.upgrade().and_then(|inner| {
                    let state = inner.lock_state().ok()?;
                    state.quiet_since(&session_id)
                });
                tokio::select! {
                    biased;
                    _ = &mut close => break 'turns,
                    _ = wake.notified() => {
                        while let Ok(event) = receiver.try_recv() {
                            ingest_idle(batch(event, &mut receiver)).await;
                        }
                        let next = engine.upgrade().and_then(|inner| {
                            let mut state = inner.lock_state().ok()?;
                            // A shared host can close before this idle reader sees EOF.
                            // Leave the unsent Turn in place for attachment_ended.
                            if lease.as_ref().is_some_and(|lease| lease.host_exited(&state)) {
                                drop(state);
                                Self(inner).mark_attachment_closing(&session_id, generation, true);
                                return None;
                            }
                            let current = state.runtime_mut(&session_id)?;
                            if current.generation != generation || current.shutdown.is_none() {
                                return None;
                            }
                            let attachment = current.attachment.as_mut()?;
                            let next = attachment.next.take()?;
                            attachment.delivery_window = DeliveryWindow::Settings;
                            Some(next)
                        });
                        if let Some(mut next) = next {
                            let ingest_leading_work = |event| {
                                if let Some(inner) = engine.upgrade() {
                                    Self(inner).ingest_for_runtime(&session_id, &next.id, Some(generation), event);
                                }
                            };
                            let settings = tokio::select! {
                                biased;
                                _ = &mut close => break 'turns,
                                result = async {
                                    let settings = runtime.apply_followup_settings(&next.request, &mut next.controls, &sender);
                                    tokio::pin!(settings);
                                    loop {
                                        tokio::select! {
                                            biased;
                                            Some(event) = receiver.recv() => ingest_leading_work(event),
                                            result = &mut settings => break result,
                                        }
                                    }
                                } => result,
                            };
                            while let Ok(event) = receiver.try_recv() {
                                ingest_leading_work(event);
                            }
                            let Some(inner) = engine.upgrade() else { break 'turns };
                            let engine = Self(inner);
                            match settings {
                                Ok(FollowupSettings::Ready) => {
                                    match engine.attachment_prompt_readiness(&session_id, generation, &next.id) {
                                        PromptReadiness::Ready => break 'idle_result (next.id, RuntimeTurnInput::Prompt(Box::new(next.request)), next.controls),
                                        // Stop came after the settings: the runtime ends what its
                                        // Stop must end without a prompt (GEN-302, fifth outside review).
                                        PromptReadiness::Stopped => {
                                            let end = runtime.stopped_before_prompt(&sender);
                                            while let Ok(event) = receiver.try_recv() {
                                                ingest_leading_work(event);
                                            }
                                            // As after a Turn: a closing runtime is marked so
                                            // before the Turn settles, which then never counts
                                            // it as quiet and reusable (GEN-302, sixth outside
                                            // review).
                                            if !end.retain_runtime {
                                                engine.mark_attachment_closing(&session_id, generation, false);
                                            }
                                            engine.ingest_runtime_event(&session_id, &next.id, Some(generation), ProviderEvent::Terminal { outcome: end.outcome }, end.cessation_confirmed);
                                            if !end.retain_runtime {
                                                break 'turns;
                                            }
                                        }
                                        PromptReadiness::ProviderChanged => engine.fail_runtime_turn(&session_id, &next.id, generation,
                                            "The provider changed before this turn could start. Send the message again.".into()),
                                    }
                                }
                                Ok(FollowupSettings::Interrupted) => {
                                    engine.ingest_for_runtime(&session_id, &next.id, Some(generation), ProviderEvent::Terminal { outcome: Outcome::Interrupted });
                                }
                                Ok(FollowupSettings::Rejected(message)) => {
                                    if !engine.keep_after_settings_rejection(&session_id, generation, next, message) {
                                        break 'turns;
                                    }
                                }
                                Err(error) => {
                                    engine.mark_attachment_closing(&session_id, generation, false);
                                    engine.fail_runtime_turn(&session_id, &next.id, generation, error);
                                    break 'turns;
                                }
                            }
                        }
                    }
                    Some(event) = receiver.recv() => ingest_idle(batch(event, &mut receiver)).await,
                    activity = runtime.wait_for_activity() => {
                        while let Ok(event) = receiver.try_recv() {
                            ingest_idle(batch(event, &mut receiver)).await;
                        }
                        let Some(inner) = engine.upgrade() else { break 'turns };
                        let engine = Self(inner);
                        match activity {
                            RuntimeActivity::Continuation { task_id, observed_at } => {
                                match engine.admit_provider_continuation(&session_id, generation, &task_id, observed_at) {
                                    super::provider_continuation::Admission::Started(id, controls) => {
                                        break 'idle_result (id, RuntimeTurnInput::Continuation, controls);
                                    }
                                    // The admitted prompt will pick up the buffered frames first.
                                    super::provider_continuation::Admission::PromptWaiting => {}
                                    super::provider_continuation::Admission::Refused => {
                                        engine.mark_attachment_closing(&session_id, generation, false);
                                        break 'turns;
                                    }
                                }
                            }
                            RuntimeActivity::Exited(_) => {
                                engine.mark_attachment_closing(&session_id, generation, true);
                                break 'turns;
                            }
                        }
                    }
                    _ = quiet_deadline(quiet) => {
                        if let Some(inner) = engine.upgrade() {
                            Self(inner).expire_quiet_attachment(&session_id, generation, quiet);
                        }
                    }
                }
            };
            attach = false;
        }
        let result = runtime.release().await;
        if let Some(lease) = lease {
            lease.release().await;
        }
        result
    }

    fn ingest_between_turns(
        &self,
        session_id: &str,
        generation: RuntimeGeneration,
        event: ProviderEvent,
    ) {
        match event {
            ProviderEvent::BackgroundTask { event } => {
                self.ingest_background_task(session_id, None, generation, event);
            }
            // A list read while a Turn ran can arrive after it ended.
            ProviderEvent::CommandsChanged { entries } => {
                self.ingest_idle_commands(session_id, Some(generation), entries);
            }
            // A background child keeps reporting between Turns (D-64).
            event @ (ProviderEvent::Subagent { .. } | ProviderEvent::Child { .. }) => {
                self.ingest_subagent(session_id, None, Some(generation), event);
            }
            // Model options concern the instance, whenever they arrive.
            ProviderEvent::ModelOptionsReported {
                model,
                efforts,
                default_effort,
                labels,
            } => {
                let report = super::reported_model_options::Report {
                    model,
                    efforts,
                    default_effort,
                    labels,
                };
                self.ingest_model_options(session_id, Some(generation), report);
            }
            _ => {}
        }
    }

    fn attachment_prompt_readiness(
        &self,
        session: &str,
        generation: RuntimeGeneration,
        id: &str,
    ) -> PromptReadiness {
        let Ok(mut state) = self.0.lock_state() else {
            return PromptReadiness::ProviderChanged;
        };
        if state.closing
            || Self::storage_failed(&state)
            || !state.runtime(session).is_some_and(|runtime| {
                runtime.generation == generation
                    && runtime.shutdown.is_some()
                    && runtime.turn.as_ref().is_some_and(|turn| turn.id == id)
                    && runtime
                        .attachment
                        .as_ref()
                        .is_some_and(|attachment| !attachment.stale)
            })
        {
            return PromptReadiness::ProviderChanged;
        }
        if state.sessions.get(session).is_some_and(|session| {
            session.summary.latest_turn_status == bytebite_code_contracts::TurnStatus::Stopping
        }) {
            return PromptReadiness::Stopped;
        }
        // On reuse, all settings events have drained. A later guard at
        // the actual write must leave the adapter's own attribution intact.
        if let Some(attachment) = state
            .runtime_mut(session)
            .and_then(|runtime| runtime.attachment.as_mut())
            && matches!(attachment.delivery_window, DeliveryWindow::Settings)
        {
            attachment.delivery_window = DeliveryWindow::Open;
        }
        PromptReadiness::Ready
    }

    /// A rejected pre-prompt change can retry the same accepted Turn after
    /// confirmed cleanup, unless closing the attachment would end pinned work.
    fn keep_after_settings_rejection(
        &self,
        session_id: &str,
        generation: RuntimeGeneration,
        next: AdmittedTurn,
        message: String,
    ) -> bool {
        let Ok(mut state) = self.0.lock_state() else {
            return false;
        };
        if state.closing || Self::storage_failed(&state) {
            return false;
        }
        let pinned = state.attachment_pinned(session_id);
        let Some(runtime) = state.runtime_mut(session_id).filter(|runtime| {
            runtime.generation == generation
                && runtime.shutdown.is_some()
                && runtime.turn.as_ref().is_some_and(|turn| turn.id == next.id)
        }) else {
            return false;
        };
        let attachment = runtime.attachment.as_mut().expect("live attachment");
        if pinned || attachment.stale {
            drop(state);
            self.fail_runtime_turn(session_id, &next.id, generation, message);
            return true;
        }
        attachment.next = Some(next);
        self.close_attachment(&mut state, session_id);
        false
    }

    pub(super) fn settle_runtime_turn(&self, state: &mut State, session_id: &str, turn_id: &str) {
        let sequence = state.sequence;
        let autonomous = state
            .sessions
            .get(session_id)
            .and_then(|session| session.detail.turns.last())
            .is_some_and(|turn| {
                turn.id == turn_id && turn.origin == bytebite_code_contracts::TurnOrigin::Provider
            });
        let Some(runtime) = state.runtime_mut(session_id) else {
            return;
        };
        if runtime.turn.as_ref().is_none_or(|turn| turn.id != turn_id) {
            return;
        }
        runtime.turn = None;
        super::wake_launch_waiters(&self.0);
        let Some(attachment) = &mut runtime.attachment else {
            return;
        };
        if attachment
            .last_verified_turn
            .as_ref()
            .is_some_and(|turn| autonomous || turn.id == turn_id)
        {
            attachment.continuation_since = Some(std::time::Instant::now());
        }
        let reusable = runtime.shutdown.is_some();
        if reusable {
            attachment.quiet_since = Some((Moment::now(), sequence));
        }
        Self::prune_turn_changes(state);
        if !reusable {
            return;
        }
        if self.maybe_close_after_stop_all(state, session_id) {
            return;
        }
        if state.quiet_since(session_id).is_some()
            && state
                .runtime(session_id)
                .and_then(|runtime| runtime.attachment.as_ref())
                .is_some_and(|attachment| attachment.stale || attachment.identity.is_none())
        {
            self.close_attachment(state, session_id);
            return;
        }
        self.publish_control(state, session_id.into(), false);
        self.enforce_quiet_cap(state);
        self.schedule_queue(state, session_id.into());
    }

    fn enforce_quiet_cap(&self, state: &mut State) {
        let mut quiet: Vec<_> = state
            .runtimes()
            .filter_map(|(id, runtime)| {
                if !runtime.attachment.as_ref()?.capped {
                    return None;
                }
                state.quiet_since(id).map(|since| (since, id.clone()))
            })
            .collect();
        quiet.sort_unstable();
        let excess = quiet.len().saturating_sub(QUIET_CAP);
        for (_, session) in quiet.into_iter().take(excess) {
            self.close_attachment(state, &session);
        }
    }

    fn expire_quiet_attachment(
        &self,
        id: &str,
        generation: RuntimeGeneration,
        quiet: Option<(Moment, u32)>,
    ) {
        if let Ok(mut state) = self.0.lock_state()
            && state
                .runtime(id)
                .is_some_and(|runtime| runtime.generation == generation)
            && quiet.is_some_and(|(since, _)| since.age() >= QUIET_LIMIT)
            && state.quiet_since(id) == quiet
        {
            self.close_attachment(&mut state, id);
        }
    }

    pub(super) fn stale_attachments(
        &self,
        state: &mut State,
        invalidate_pending: bool,
        matches: impl Fn(&str, Option<&str>) -> bool,
    ) {
        state.stale_shared_runtimes(&matches);
        self.mark_stale_attachments(state, invalidate_pending, |instance, identity| {
            matches(
                instance,
                identity.and_then(|identity| identity.version.as_deref()),
            )
        });
    }

    pub(super) fn mark_stale_attachments(
        &self,
        state: &mut State,
        invalidate_pending: bool,
        matches: impl Fn(&str, Option<&LaunchIdentity>) -> bool,
    ) {
        let sessions: Vec<_> = state
            .runtimes()
            .filter_map(|(id, runtime)| {
                let attachment = runtime.attachment.as_ref()?;
                matches(&runtime.provider_instance, attachment.identity.as_ref())
                    .then(|| id.clone())
            })
            .collect();
        for id in sessions {
            let mut close = state.quiet_since(&id).is_some();
            if let Some(attachment) = state
                .runtime_mut(&id)
                .and_then(|runtime| runtime.attachment.as_mut())
            {
                attachment.stale = true;
                if invalidate_pending && let Some(next) = &mut attachment.next {
                    next.profile_changed = true;
                    close = attachment.live_tasks == 0 && attachment.tasks.final_outputs.is_empty();
                }
            }
            if close {
                self.close_attachment(state, &id);
            }
        }
        if invalidate_pending {
            // A parked start has no attachment, so no launch identity yet.
            state.invalidate_parked_launches(|instance| matches(instance, None));
        }
    }

    pub(super) fn background_pin_changed(&self, state: &mut State, id: &str) {
        let present = state.runtime_blocks(id);
        let sequence = state.sequence;
        let pinned = state.attachment_pinned(id);
        let idle = state
            .runtime(id)
            .is_some_and(|runtime| runtime.turn.is_none() && runtime.shutdown.is_some());
        if let Some(attachment) = state.runtime_mut(id).and_then(|r| r.attachment.as_mut()) {
            if !pinned {
                attachment.queue_waits_for_tasks = false;
                if idle {
                    attachment.quiet_since = Some((Moment::now(), sequence));
                    attachment.wake.notify_one();
                }
            }
            if idle && !pinned && (attachment.stale || attachment.identity.is_none()) {
                self.close_attachment(state, id);
                return;
            }
        }
        self.publish_control(state, id.into(), present);
        if idle && !pinned {
            self.enforce_quiet_cap(state);
            self.schedule_queue(state, id.into());
        }
    }

    pub(super) fn close_attachment(&self, state: &mut State, session_id: &str) {
        if let Some(runtime) = state.runtime_mut(session_id)
            && runtime.shutdown.is_some()
        {
            runtime.request_close();
            self.publish_control(state, session_id.into(), true);
        }
    }

    fn mark_attachment_closing(&self, id: &str, generation: RuntimeGeneration, lost: bool) {
        if let Ok(mut state) = self.0.lock_state()
            && state
                .runtime(id)
                .is_some_and(|runtime| runtime.generation == generation)
        {
            self.close_attachment(&mut state, id);
            if lost && !state.closing && !Self::storage_failed(&state) {
                self.expire_attachment_requests(&mut state, id);
            }
        }
    }

    fn expire_attachment_requests(&self, state: &mut State, id: &str) {
        let Some(session) = state.sessions.get(id) else {
            return;
        };
        if session.summary.pending_requests == 0 {
            return;
        }
        let mut changes = Vec::new();
        for turn in &session.detail.turns {
            close_requests(session, &turn.id, RequestStatus::Expired, &mut changes);
        }
        let mut summary = session.summary.clone();
        summary.pending_requests = 0;
        summary.pending_questions = 0;
        changes.push(EntityUpdate::SessionChanged { session: summary });
        if self.transition(state, changes, None, true) {
            revoke(state, id);
        }
    }

    fn fail_runtime_turn(
        &self,
        id: &str,
        turn: &str,
        generation: RuntimeGeneration,
        message: String,
    ) {
        self.ingest_runtime_event(
            id,
            turn,
            Some(generation),
            ProviderEvent::Terminal {
                outcome: Outcome::Failed {
                    message,
                    detail: None,
                    limit: None,
                },
            },
            false,
        );
    }

    pub(super) fn attachment_ended(
        engine: &Weak<Inner>,
        id: &str,
        generation: RuntimeGeneration,
        result: Result<Result<AttachmentClose, String>, tokio::task::JoinError>,
    ) {
        let Some(inner) = engine.upgrade() else {
            return;
        };
        let engine = Self(inner.clone());
        let cleanup_failed = matches!(result, Ok(Err(_)));
        let lost = matches!(result, Ok(Ok(AttachmentClose::RuntimeLost)));
        let error = match result {
            Ok(Ok(_)) => None,
            Ok(Err(error)) => Some(error),
            Err(error) => Some(format!(
                "The provider stopped unexpectedly ({}).",
                if error.is_panic() {
                    "internal error"
                } else {
                    "cancelled"
                },
            )),
        };
        let Ok(mut state) = inner.lock_state() else {
            return;
        };
        if state.closing
            || state
                .runtime(id)
                .is_none_or(|runtime| runtime.generation != generation)
        {
            return;
        }
        let reason = state
            .runtime(id)
            .and_then(|runtime| runtime.attachment.as_ref())
            .map(|attachment| attachment.tasks.close_reason)
            .unwrap_or(bytebite_code_contracts::BackgroundTaskEnd::Lost);
        engine.close_attachment(&mut state, id);
        engine.lose_subagents(&mut state, id, generation);
        engine.finish_attachment_tasks(
            &mut state,
            id,
            if lost || error.is_some() {
                bytebite_code_contracts::BackgroundTaskEnd::Lost
            } else {
                reason
            },
        );
        if cleanup_failed && state.runtime_recovery_error.is_none() {
            engine.publish(&mut state, EntityUpdate::RuntimeRecoveryChanged {
                error: Some("Provider work could not be cleaned up. Restart the application to retry cleanup.".into()),
            });
        }

        // Retire a dead generation atomically with promoting its waiting Turn.
        // If it failed with accepted work, settle that Turn while it is still
        // registered so terminal events remain fenced.
        loop {
            let Some(runtime) = state.runtime(id) else {
                return;
            };
            if state.closing || runtime.generation != generation {
                return;
            }
            let failure = runtime.turn.as_ref().and_then(|turn| {
                let next = runtime
                    .attachment
                    .as_ref()
                    .and_then(|attachment| attachment.next.as_ref());
                let reason = match next {
                    _ if error.is_some() => error.clone(),
                    None => Some("Provider ended without a terminal event".into()),
                    Some(next) if next.profile_changed => {
                        Some(PROFILE_CHANGED_WHILE_WAITING.into())
                    }
                    Some(_) => state
                        .runtime_recovery_error
                        .as_ref()
                        .map(ToString::to_string),
                };
                reason.map(|reason| (turn.id.clone(), reason))
            });
            let Some((turn, reason)) = failure else { break };
            if Self::storage_failed(&state) {
                break;
            }
            drop(state);
            engine.fail_runtime_turn(id, &turn, generation, reason);
            let Ok(current) = inner.lock_state() else {
                return;
            };
            state = current;
            // The same Turn can still be in memory when the history transition
            // failed. In that case, release the runtime and retain the fault.
            if state
                .runtime_turn(id)
                .is_some_and(|current| current.id == turn)
            {
                break;
            }
        }
        let mut runtime = state.take_runtime(id).expect("generation was checked");
        let next = runtime
            .attachment
            .take()
            .and_then(|attachment| attachment.next);
        if !cleanup_failed && error.is_none() {
            // The admitted follow-up still owns its window when it moves to
            // a new generation. Only the old generation's completed work ends.
            let waiting = next.as_ref().map(|turn| turn.id.as_str());
            Self::close_unconfirmed_change_windows(&mut state, id, generation, waiting);
        }
        Self::prune_turn_changes(&mut state);
        state.finishing_runtimes.retain(|task| !task.is_finished());
        state.finishing_runtimes.extend(runtime.task.take());
        if let (Some(next), Some(turn)) = (next, runtime.turn.take())
            && !Self::storage_failed(&state)
        {
            engine.open_attachment(&mut state, id.into(), next, turn);
            return;
        }
        engine.publish_control(&mut state, id.into(), false);
        engine.schedule_queue(&mut state, id.into());
    }
}

async fn quiet_deadline(quiet: Option<(Moment, u32)>) {
    match quiet {
        Some((since, _)) => since.until_aged(QUIET_LIMIT).await,
        None => pending().await,
    }
}

#[cfg(test)]
#[path = "provider_runtime_tests.rs"]
mod tests;
