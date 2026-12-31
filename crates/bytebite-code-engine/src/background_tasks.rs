//! Durable task records are independent of the history page and provider Turn.
use super::background_task_store::{NativeTask, finish, live_records, native_record};
use super::command_decision::{Decision, Refused};
use super::{Effect, Engine, EngineUpdate, State, history_store::HistoryStore, id, now};
use bytebite_code_contracts::{
    BackgroundTask, BackgroundTaskEnd, BackgroundTaskKind, BackgroundTaskOutput,
    BackgroundTaskRecord, BackgroundTaskState, BackgroundTasksSnapshot, EntityUpdate,
    HistoryReadError, HistoryReadErrorCode,
};
use bytebite_code_provider::{
    RuntimeGeneration,
    background_task::{BackgroundControl, BackgroundEvent, DescribedTask, OUTPUT_TAIL_BYTES},
};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use tokio::{sync::mpsc, time::Instant};

const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const FINAL_OUTPUT_WAIT: Duration = Duration::from_secs(2);
const ROSTER_GRACE: Duration = Duration::from_secs(1);

pub(super) struct StopTarget {
    id: String,
    provider_id: String,
}

pub(super) struct RuntimeTasks {
    pub generation: String,
    pub controls: mpsc::UnboundedSender<BackgroundControl>,
    pub close_reason: BackgroundTaskEnd,
    // Both sets use durable task IDs. The provider's name is only a wire address.
    stop_all: HashSet<String>,
    stop_attempts: HashSet<String>,
    output_requests: HashMap<String, Instant>,
    pub final_outputs: HashSet<String>,
    pub continued: HashSet<String>,
    stop_requested: HashSet<String>,
    missing: HashMap<String, String>,
}

impl RuntimeTasks {
    pub fn new(controls: mpsc::UnboundedSender<BackgroundControl>) -> Self {
        Self {
            generation: id(),
            controls,
            close_reason: BackgroundTaskEnd::Lost,
            stop_all: HashSet::new(),
            output_requests: HashMap::new(),
            final_outputs: HashSet::new(),
            continued: HashSet::new(),
            stop_attempts: HashSet::new(),
            stop_requested: HashSet::new(),
            missing: HashMap::new(),
        }
    }
}

pub(super) fn ended(reason: BackgroundTaskEnd, exit_code: Option<i32>) -> BackgroundTaskState {
    BackgroundTaskState::Ended {
        reason,
        exit_code,
        at_ms: now() as u64,
        after_turn: None,
    }
}

pub(super) fn updated(session_id: &str, record: BackgroundTaskRecord) -> EntityUpdate {
    EntityUpdate::BackgroundTaskChanged {
        session_id: session_id.into(),
        record: Box::new(record),
    }
}

impl State {
    pub(super) fn has_background_tasks(&self, session: &str) -> bool {
        self.runtime(session)
            .and_then(|runtime| runtime.attachment.as_ref())
            .is_some_and(|attachment| attachment.live_tasks != 0)
    }

    pub(super) fn waiting_for_background_tasks(&self, session: &str) -> bool {
        self.has_background_tasks(session)
            && self.sessions.get(session).is_some_and(|session| {
                !session.summary.queue.paused && !session.summary.queue.entries.is_empty()
            })
            && self
                .runtime(session)
                .and_then(|runtime| runtime.attachment.as_ref())
                .is_some_and(|attachment| attachment.queue_waits_for_tasks)
    }
}

impl Engine {
    pub fn read_background_tasks(
        &self,
        session_id: &str,
    ) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
        self.read_background_task_headers(session_id, None, None)
    }

    pub fn read_background_tasks_for_item(
        &self,
        session_id: &str,
        item_id: &str,
    ) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
        self.read_background_task_headers(session_id, Some(item_id), None)
    }

    pub fn read_background_tasks_for_task(
        &self,
        session_id: &str,
        task_id: &str,
    ) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
        self.read_background_task_headers(session_id, None, Some(task_id))
    }

    fn read_background_task_headers(
        &self,
        session_id: &str,
        item_id: Option<&str>,
        task_id: Option<&str>,
    ) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            if !state.sessions.contains_key(session_id) {
                return Err(HistoryStore::read_error(
                    session_id,
                    None,
                    HistoryReadErrorCode::SessionNotFound,
                    "Session not found",
                ));
            }
            let mut tasks = match task_id {
                Some(task_id) => store
                    .background_task_record(session_id, task_id)
                    .map(|record| record.into_iter().map(|record| record.task).collect()),
                None => store.background_task_headers(session_id, item_id),
            }
            .map_err(|_| HistoryStore::storage_error(session_id, None))?;
            // Headers saved before compact labels still contain the original command.
            for task in &mut tasks {
                if task.kind == BackgroundTaskKind::Command && task.short_label.is_none() {
                    task.short_label =
                        bytebite_code_provider::command_title::short_label(&task.label, None);
                }
            }
            Ok(BackgroundTasksSnapshot {
                epoch: state.epoch.clone(),
                sequence: state.sequence,
                session_id: session_id.into(),
                tasks,
            })
        })
    }

    pub fn read_background_task_output(
        &self,
        session_id: &str,
        task_id: &str,
    ) -> Result<BackgroundTaskOutput, HistoryReadError> {
        self.read_background_task_output_after(session_id, task_id, None)
            .map(|output| output.expect("output read without a revision"))
    }

    /// The output unless it still has the revision in `seen`. A poll of a
    /// quiet task then reads its header, not up to 256 KiB of saved output.
    pub fn read_background_task_output_after(
        &self,
        session_id: &str,
        task_id: &str,
        seen: Option<&str>,
    ) -> Result<Option<BackgroundTaskOutput>, HistoryReadError> {
        let (record, output) = self.history_read(session_id, |_, store| {
            let storage_error = |_| HistoryStore::storage_error(session_id, None);
            if let Some(seen) = seen
                && let Some(unchanged) = store
                    .background_task_with_output(session_id, task_id, seen)
                    .map_err(storage_error)?
            {
                return Ok((unchanged, None));
            }
            let record = store
                .background_task_record(session_id, task_id)
                .map_err(storage_error)?
                .ok_or_else(|| {
                    HistoryStore::read_error(
                        session_id,
                        Some(task_id),
                        HistoryReadErrorCode::EntityNotFound,
                        "Background task not found",
                    )
                })?;
            Ok((
                NativeTask {
                    task: record.task,
                    generation: record.generation,
                    provider_id: record.provider_id,
                },
                Some(record.output),
            ))
        })?;
        if record.task.output_while_running
            && record.task.state.is_live()
            && let Ok(mut state) = self.0.lock_state()
            && state.store.as_ref().is_some_and(|store| {
                store
                    .task_is_live(session_id, &record.generation, &record.provider_id)
                    .unwrap_or(false)
            })
            && let Some(runtime) = state.runtime_mut(session_id)
            && runtime.shutdown.is_some()
            && let Some(attachment) = runtime.attachment.as_mut()
            && attachment.tasks.generation == record.generation
        {
            let now = Instant::now();
            let last = attachment.tasks.output_requests.get(&record.provider_id);
            if last.is_none_or(|last| now.duration_since(*last) >= Duration::from_secs(1)) {
                attachment
                    .tasks
                    .output_requests
                    .insert(record.provider_id.clone(), now);
                let _ = attachment
                    .tasks
                    .controls
                    .send(BackgroundControl::ReadOutput(record.provider_id));
            }
        }
        Ok(output)
    }

    pub(super) fn ingest_background_task(
        &self,
        session: &str,
        turn: Option<&str>,
        generation: RuntimeGeneration,
        event: BackgroundEvent,
    ) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if state.closing || Self::storage_failed(&state) {
            return;
        }
        let Some(attachment) = state
            .runtime_mut(session)
            .filter(|r| r.generation == generation && r.shutdown.is_some())
            .and_then(|r| r.attachment.as_mut())
        else {
            return;
        };
        let durable_generation = attachment.tasks.generation.clone();
        let mut continuation = false;
        let result = match event {
            BackgroundEvent::FinalOutputSettled { id } => {
                self.release_final_output_pin(&mut state, session, generation, &id);
                return;
            }
            BackgroundEvent::RetireAfterTasks => {
                attachment.stale = true;
                return;
            }
            BackgroundEvent::Observed(task) => {
                attachment.tasks.missing.remove(&task.id);
                observe(&state, session, turn, &durable_generation, task)
                    .map(|update| update.into_iter().collect())
            }
            BackgroundEvent::Roster(tasks) => {
                self.reconcile_roster(&mut state, session, generation, &durable_generation, tasks)
            }
            BackgroundEvent::Ended {
                id,
                exit_code,
                stopped,
                request_continuation,
            } => {
                let user_stopped = attachment.tasks.stop_requested.remove(&id);
                self.change_background_record(&state, session, &durable_generation, &id, |record| {
                    // A roster omission can precede the explicit terminal. Only the
                    // first confirmed exit of an unstopped task can enqueue work.
                    continuation = request_continuation
                        && !stopped
                        && !user_stopped
                        && matches!(
                            record.task.state,
                            BackgroundTaskState::Running
                                | BackgroundTaskState::Ended {
                                    reason: BackgroundTaskEnd::Unknown,
                                    ..
                                }
                        );
                    match &mut record.task.state {
                        BackgroundTaskState::Ended {
                            reason,
                            exit_code: code,
                            ..
                        } if matches!(
                            reason,
                            BackgroundTaskEnd::Stopped | BackgroundTaskEnd::Unknown
                        ) =>
                        {
                            if *reason == BackgroundTaskEnd::Unknown {
                                *reason = BackgroundTaskEnd::Exited;
                            }
                            *code = exit_code;
                        }
                        BackgroundTaskState::Ended { .. } => {}
                        _ => {
                            record.task.state = ended(
                                if stopped
                                    && matches!(
                                        record.task.state,
                                        BackgroundTaskState::Stopping { .. }
                                    )
                                {
                                    BackgroundTaskEnd::Stopped
                                } else {
                                    BackgroundTaskEnd::Exited
                                },
                                exit_code,
                            )
                        }
                    }
                })
            }
            BackgroundEvent::StopConfirmed { id, awaits_output } => {
                attachment.tasks.stop_requested.remove(&id);
                let result = self.change_background_record(
                    &state,
                    session,
                    &durable_generation,
                    &id,
                    |record| {
                        // A running task is confirmed stopped when the stop
                        // of another ended it too: one OpenCode process runs
                        // every child, so stopping one task or the Turn ends
                        // them all (D-76, fifth outside review).
                        if matches!(
                            record.task.state,
                            BackgroundTaskState::Running
                                | BackgroundTaskState::Stopping { .. }
                                | BackgroundTaskState::Ended {
                                    reason: BackgroundTaskEnd::Exited | BackgroundTaskEnd::Unknown,
                                    ..
                                }
                        ) {
                            let code = match record.task.state {
                                BackgroundTaskState::Ended { exit_code, .. } => exit_code,
                                _ => None,
                            };
                            record.task.state = ended(BackgroundTaskEnd::Stopped, code);
                        }
                    },
                );
                if awaits_output && result.as_ref().is_ok_and(|changes| !changes.is_empty()) {
                    self.pin_final_output(&mut state, session, &id, false);
                }
                result
            }
            BackgroundEvent::Output {
                id,
                text,
                replace,
                provider_dropped,
            } => {
                if !replace
                    && provider_dropped == 0
                    && self.add_background_output(
                        &mut state,
                        session,
                        &durable_generation,
                        &id,
                        &text,
                    )
                {
                    return;
                }
                self.change_background_record(&state, session, &durable_generation, &id, |record| {
                    update_output(record, text, replace, provider_dropped);
                })
            }
        };
        let result = result.map(|mut updates| {
            if continuation
                && let Some(EntityUpdate::BackgroundTaskChanged { record, .. }) = updates.first()
                && let Some(queue) = super::provider_continuation::enqueue(&state, session, record)
            {
                updates.push(queue);
            }
            updates
        });
        self.commit_background_updates(&mut state, session, result);
    }

    /// Save and publish more output of a live task without touching the rest of
    /// its record. Returns whether the event is settled, saved or refused.
    fn add_background_output(
        &self,
        state: &mut State,
        session: &str,
        generation: &str,
        provider_id: &str,
        text: &str,
    ) -> bool {
        if text.is_empty() {
            return true;
        }
        // Without either, the ordinary commit reports why nothing is saved.
        let (Some(store), Some(sequence)) = (&state.store, state.sequence.checked_add(1)) else {
            return false;
        };
        let task = match store.append_background_output(
            sequence,
            session,
            generation,
            provider_id,
            text,
        ) {
            Ok(Some(task)) => task,
            Ok(None) => return false,
            Err(error) => {
                self.fail_storage(state, &error);
                return true;
            }
        };
        state.sequence = sequence;
        let origin = task.turn_id.clone().unwrap_or_default();
        self.broadcast_update(
            state,
            EngineUpdate::BackgroundTaskChanged {
                session_id: session.into(),
                task: Box::new(task),
            },
        );
        self.background_writer_observed(state, session, &origin);
        true
    }

    fn change_background_record(
        &self,
        state: &State,
        session: &str,
        generation: &str,
        provider_id: &str,
        change: impl FnOnce(&mut BackgroundTaskRecord),
    ) -> Result<Vec<EntityUpdate>, String> {
        let Some(mut record) = native_record(
            state.store.as_ref().ok_or("History is unavailable")?,
            session,
            generation,
            provider_id,
        )?
        else {
            return Ok(vec![]);
        };
        let before = record.clone();
        change(&mut record);
        if before.task.state.is_live() && !record.task.state.is_live() {
            super::background_task_store::mark_end(
                state.store.as_ref().ok_or("History is unavailable")?,
                &mut record.task,
            )?;
        }
        Ok((record != before)
            .then(|| updated(session, record))
            .into_iter()
            .collect())
    }

    fn reconcile_roster(
        &self,
        state: &mut State,
        session: &str,
        generation: RuntimeGeneration,
        durable_generation: &str,
        tasks: Vec<DescribedTask>,
    ) -> Result<Vec<EntityUpdate>, String> {
        let store = state.store.as_ref().ok_or("History is unavailable")?;
        let live = store.live_background_ids(session, durable_generation)?;
        let mut seen = HashSet::new();
        let mut changes = Vec::new();
        for task in tasks {
            if seen.insert(task.id.clone())
                && let Some(change) = observe(state, session, None, durable_generation, task)?
            {
                changes.push(change);
            }
        }
        let attachment = state
            .runtime_mut(session)
            .and_then(|r| r.attachment.as_mut())
            .expect("generation checked");
        attachment.tasks.missing.retain(|id, _| !seen.contains(id));
        for task in live {
            if seen.contains(&task) || attachment.tasks.missing.contains_key(&task) {
                continue;
            }
            let missing = id();
            attachment
                .tasks
                .missing
                .insert(task.clone(), missing.clone());
            let weak = std::sync::Arc::downgrade(&self.0);
            let session = session.to_owned();
            tokio::spawn(async move {
                tokio::time::sleep(ROSTER_GRACE).await;
                let Some(inner) = weak.upgrade() else { return };
                let engine = Self(inner);
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                let Some(attachment) = state
                    .runtime_mut(&session)
                    .filter(|r| r.generation == generation && r.shutdown.is_some())
                    .and_then(|r| r.attachment.as_mut())
                else {
                    return;
                };
                if attachment.tasks.missing.get(&task) != Some(&missing) {
                    return;
                }
                attachment.tasks.missing.remove(&task);
                let generation = attachment.tasks.generation.clone();
                let result = engine.change_background_record(
                    &state,
                    &session,
                    &generation,
                    &task,
                    |record| {
                        if record.task.state.is_live() {
                            record.task.state = ended(BackgroundTaskEnd::Unknown, None);
                        }
                    },
                );
                engine.commit_background_updates(&mut state, &session, result);
            });
        }
        Ok(changes)
    }

    fn commit_background_updates(
        &self,
        state: &mut State,
        session: &str,
        updates: Result<Vec<EntityUpdate>, String>,
    ) {
        let updates = match updates {
            Ok(updates) if !updates.is_empty() => updates,
            Ok(_) => return,
            Err(error) => return self.fail_storage_read(state, &error),
        };
        let dispatch = updates.iter().any(|update| {
            matches!(update, EntityUpdate::SessionChanged { session } if !session.queue.paused)
        });
        let ended_tasks: Vec<_> = updates
            .iter()
            .filter_map(|update| match update {
                EntityUpdate::BackgroundTaskChanged { record, .. }
                    if !record.task.state.is_live() =>
                {
                    Some((record.task.id.clone(), record.provider_id.clone()))
                }
                _ => None,
            })
            .collect();
        let final_reads: Vec<_> = updates
            .iter()
            .filter_map(|update| match update {
                EntityUpdate::BackgroundTaskChanged { record, .. }
                    if record.task.output_while_running
                        && matches!(
                            record.task.state,
                            BackgroundTaskState::Ended {
                                reason: BackgroundTaskEnd::Exited
                                    | BackgroundTaskEnd::Stopped
                                    | BackgroundTaskEnd::Unknown,
                                ..
                            }
                        )
                        && state.store.as_ref().is_some_and(|store| {
                            store
                                .task_is_live(session, &record.generation, &record.provider_id)
                                .unwrap_or(false)
                        }) =>
                {
                    Some(record.provider_id.clone())
                }
                _ => None,
            })
            .collect();
        let writers: std::collections::HashSet<_> = updates
            .iter()
            .filter_map(|update| match update {
                EntityUpdate::BackgroundTaskChanged { record, .. }
                    if record.task.state.is_live() =>
                {
                    Some(record.task.turn_id.clone().unwrap_or_default())
                }
                _ => None,
            })
            .collect();
        if !self.transition(state, updates, None, true) {
            return;
        }
        for origin in writers {
            self.background_writer_observed(state, session, &origin);
        }
        let running = state
            .store
            .as_ref()
            .expect("task commit requires store")
            .background_task_count(session);
        let running = match running {
            Ok(count) => count,
            Err(error) => return self.fail_storage_read(state, &error.to_string()),
        };
        for task in final_reads {
            self.pin_final_output(state, session, &task, true);
        }
        if let Some(attachment) = state
            .runtime_mut(session)
            .and_then(|r| r.attachment.as_mut())
        {
            for (task, provider_id) in ended_tasks {
                attachment.tasks.output_requests.remove(&provider_id);
                attachment.tasks.stop_attempts.remove(&task);
                attachment.tasks.stop_all.remove(&task);
                attachment.tasks.missing.remove(&provider_id);
            }
            let changed = (attachment.live_tasks == 0) != (running == 0);
            attachment.live_tasks = running as usize;
            if changed {
                self.background_pin_changed(state, session);
                return;
            }
        }
        // The last pending member can either time out or confirm after
        // another member timed out. Both paths must settle the same group.
        if self.maybe_close_after_stop_all(state, session) {
            return;
        }
        if dispatch && !state.runtime_blocks(session) {
            self.schedule_queue(state, session.into());
        }
    }

    fn pin_final_output(&self, state: &mut State, session: &str, task: &str, request: bool) {
        let Some(runtime) = state.runtime_mut(session).filter(|r| r.shutdown.is_some()) else {
            return;
        };
        let generation = runtime.generation;
        let Some(attachment) = runtime.attachment.as_mut() else {
            return;
        };
        if !attachment.tasks.final_outputs.insert(task.to_owned()) {
            return;
        }
        if request {
            let _ = attachment
                .tasks
                .controls
                .send(BackgroundControl::ReadFinalOutput(task.to_owned()));
        }
        let weak = std::sync::Arc::downgrade(&self.0);
        let (session, task) = (session.to_owned(), task.to_owned());
        tokio::spawn(async move {
            tokio::time::sleep(FINAL_OUTPUT_WAIT).await;
            let Some(inner) = weak.upgrade() else { return };
            let engine = Self(inner);
            if let Ok(mut state) = engine.0.lock_state() {
                engine.release_final_output_pin(&mut state, &session, generation, &task);
            }
        });
    }

    fn release_final_output_pin(
        &self,
        state: &mut State,
        session: &str,
        generation: RuntimeGeneration,
        task: &str,
    ) {
        if let Some(runtime) = state
            .runtime_mut(session)
            .filter(|r| r.generation == generation && r.shutdown.is_some())
            && let Some(attachment) = runtime.attachment.as_mut()
            && attachment.tasks.final_outputs.remove(task)
            && attachment.tasks.final_outputs.is_empty()
            && attachment.live_tasks == 0
        {
            self.background_pin_changed(state, session);
        }
    }

    pub(super) fn finish_attachment_tasks(
        &self,
        state: &mut State,
        session: &str,
        reason: BackgroundTaskEnd,
    ) {
        if Self::storage_failed(state) {
            return;
        }
        let Some(store) = state.store.as_ref() else {
            return;
        };
        let changes = finish(store, Some(session), reason);
        self.commit_background_updates(state, session, changes);
    }

    pub(super) fn decide_background_stop(
        &self,
        state: &State,
        session: String,
        task: Option<&str>,
    ) -> Result<Decision, Refused> {
        let stop = |tasks, changes| Decision {
            changes,
            effect: Some(Effect::StopBackgroundTasks {
                session_id: session.clone(),
                tasks,
                all: task.is_none(),
            }),
            ..Default::default()
        };
        let runtime = state
            .runtime(&session)
            .filter(|r| r.shutdown.is_some())
            .ok_or("No live provider runtime for this session")?;
        let attachment = runtime
            .attachment
            .as_ref()
            .ok_or("No live provider attachment")?;
        let store = state.store.as_ref().ok_or("History is unavailable")?;
        let records: Vec<_> = match task {
            Some(task) => store
                .background_task_record(&session, task)
                .map_err(|e| e.to_string())?
                .into_iter()
                .collect(),
            None => live_records(&store.connection, Some(&session))?
                .into_iter()
                .map(|(_, record)| record)
                .collect(),
        };
        if task.is_none()
            && !attachment
                .tasks
                .stop_all
                .is_disjoint(&attachment.tasks.stop_attempts)
        {
            // A second click can race the receipt. Never extend its
            // deadline or silently widen the original scope.
            let scope = &attachment.tasks.stop_all;
            if records.len() != scope.len()
                || records.iter().any(|record| {
                    record.generation != attachment.tasks.generation
                        || !scope.contains(&record.task.id)
                })
            {
                return Err("Background tasks changed. Review the current tasks.".into());
            }
            return Ok(stop(vec![], vec![]));
        }
        let mut tasks = Vec::new();
        let mut changes = Vec::new();
        for mut record in records {
            if record.generation != attachment.tasks.generation
                || !record.task.state.is_live()
                || (task.is_some() && !record.task.state.can_request_stop())
            {
                continue;
            }
            tasks.push(StopTarget {
                id: record.task.id.clone(),
                provider_id: record.provider_id.clone(),
            });
            if record.task.state.can_request_stop() {
                record.task.state = BackgroundTaskState::Stopping { timed_out: false };
                changes.push(updated(&session, record));
            }
        }
        if tasks.is_empty() {
            return Err("No matching running background task".into());
        }
        Ok(stop(tasks, changes))
    }

    pub(super) fn send_background_stops(
        &self,
        state: &mut State,
        session: String,
        tasks: Vec<StopTarget>,
        all: bool,
    ) {
        let Some(runtime) = state.runtime_mut(&session) else {
            return;
        };
        let generation = runtime.generation;
        let Some(attachment) = runtime.attachment.as_mut() else {
            return;
        };
        for StopTarget { id, provider_id } in tasks {
            if all {
                attachment.tasks.stop_all.insert(id.clone());
            } else {
                // An explicit retry after a timeout targets only this task.
                attachment.tasks.stop_all.remove(&id);
            }
            // Promoting a single stop to Stop all reuses its original timer.
            if !attachment.tasks.stop_attempts.insert(id.clone()) {
                continue;
            }
            attachment.tasks.stop_requested.insert(provider_id.clone());
            let _ = attachment
                .tasks
                .controls
                .send(BackgroundControl::Stop(provider_id.clone()));
            let weak = std::sync::Arc::downgrade(&self.0);
            let session = session.clone();
            let deadline = Instant::now() + STOP_TIMEOUT;
            tokio::spawn(async move {
                tokio::time::sleep_until(deadline).await;
                let Some(inner) = weak.upgrade() else { return };
                let engine = Self(inner);
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                let Some(attachment) = state
                    .runtime_mut(&session)
                    .filter(|r| r.generation == generation && r.shutdown.is_some())
                    .and_then(|r| r.attachment.as_mut())
                else {
                    return;
                };
                if !attachment.tasks.stop_attempts.remove(&id) {
                    return;
                }
                let generation = attachment.tasks.generation.clone();
                let result = engine.change_background_record(
                    &state,
                    &session,
                    &generation,
                    &provider_id,
                    |record| {
                        if record.task.id == id
                            && let BackgroundTaskState::Stopping { timed_out } =
                                &mut record.task.state
                        {
                            *timed_out = true;
                        }
                    },
                );
                engine.commit_background_updates(&mut state, &session, result);
            });
        }
    }

    pub(super) fn maybe_close_after_stop_all(&self, state: &mut State, session: &str) -> bool {
        let Some(runtime) = state
            .runtime_mut(session)
            .filter(|r| r.shutdown.is_some() && r.turn.is_none())
        else {
            return false;
        };
        let Some(attachment) = runtime.attachment.as_mut() else {
            return false;
        };
        let tasks = &mut attachment.tasks;
        if tasks.stop_all.is_empty() || !tasks.stop_all.is_disjoint(&tasks.stop_attempts) {
            return false;
        }
        // A Turn may outlive the timeout and start another task. Releasing
        // this attachment would also stop that unreviewed work. Fail closed
        // on a read error, even if the live task count looks unchanged.
        let scope = std::mem::take(&mut tasks.stop_all);
        let Some(headers) = state
            .store
            .as_ref()
            .and_then(|store| store.background_task_headers(session, None).ok())
        else {
            return false;
        };
        let mut live = 0;
        for task in headers.into_iter().filter(|task| task.state.is_live()) {
            if !scope.contains(&task.id)
                || !matches!(
                    task.state,
                    BackgroundTaskState::Stopping { timed_out: true }
                )
            {
                return false;
            }
            live += 1;
        }
        if live != scope.len() {
            return false;
        }
        let Some(attachment) = state
            .runtime_mut(session)
            .and_then(|r| r.attachment.as_mut())
        else {
            return false;
        };
        attachment.tasks.close_reason = BackgroundTaskEnd::Stopped;
        self.close_attachment(state, session);
        true
    }

    pub(super) fn set_waiting_for_background(
        &self,
        state: &mut State,
        session: &str,
        waiting: bool,
    ) {
        if let Some(attachment) = state
            .runtime_mut(session)
            .and_then(|r| r.attachment.as_mut())
            && attachment.queue_waits_for_tasks != waiting
        {
            attachment.queue_waits_for_tasks = waiting;
            self.publish_control(state, session.into(), state.runtime_blocks(session));
        }
    }
}

fn observe(
    state: &State,
    session: &str,
    turn: Option<&str>,
    generation: &str,
    described: DescribedTask,
) -> Result<Option<EntityUpdate>, String> {
    if described.id.is_empty() || described.id.len() > 1024 {
        return Ok(None);
    }
    let store = state.store.as_ref().ok_or("History is unavailable")?;
    // A provider's own subagent is its child entry (GEN-68), wherever its Turn is: the live
    // index knows it by the launching call, so a background child is never a task of its own.
    let child = (described.kind == bytebite_code_contracts::BackgroundTaskKind::Agent)
        .then_some(described.item_reference.as_deref())
        .flatten()
        .and_then(|reference| state.live(session)?.subagents.get(reference))
        .map(|child| (child.turn_id.clone(), child.item_id.clone()));
    let item = match (child, turn.zip(described.item_reference.as_deref())) {
        (Some(link), _) => Some(link),
        (None, Some((turn, reference))) => match store
            .item_by_reference(session, turn, Some(reference))
            .map_err(|e| e.message)?
        {
            None if described.kind == bytebite_code_contracts::BackgroundTaskKind::Agent => store
                .item_by_reference(
                    session,
                    turn,
                    Some(&super::subagents::entry_reference(reference)),
                )
                .map_err(|e| e.message)?,
            found => found,
        }
        .map(|item| (item.turn_id, item.id)),
        (None, None) => None,
    };
    if let Some(mut record) = native_record(
        state.store.as_ref().ok_or("History is unavailable")?,
        session,
        generation,
        &described.id,
    )? {
        if record.task.item_id.is_none()
            && let Some((turn_id, item_id)) = item
        {
            record.task.turn_id = Some(turn_id);
            record.task.item_id = Some(item_id);
            return Ok(Some(updated(session, record)));
        }
        return Ok(None);
    }
    let output = BackgroundTaskOutput {
        tail: String::new(),
        revision: id(),
        dropped_bytes: "0".into(),
    };
    let label = described.label.chars().take(512).collect();
    let record = BackgroundTaskRecord {
        generation: generation.into(),
        provider_id: described.id,
        task: BackgroundTask {
            id: id(),
            turn_id: item.as_ref().map(|(turn_id, _)| turn_id.clone()),
            item_id: item.map(|(_, item_id)| item_id),
            kind: described.kind,
            short_label: (described.kind == BackgroundTaskKind::Command)
                .then(|| bytebite_code_provider::command_title::short_label(&described.label, None))
                .flatten(),
            label,
            started_at_ms: now() as u64,
            state: BackgroundTaskState::Running,
            output_revision: output.revision.clone(),
            output_while_running: described.output_while_running,
        },
        output,
    };
    Ok(Some(updated(session, record)))
}

pub(super) fn update_output(
    record: &mut BackgroundTaskRecord,
    text: String,
    replace: bool,
    provider_dropped: u64,
) {
    let previous = record.output.tail.as_str();
    let already_dropped = record
        .output
        .dropped_bytes
        .parse::<u64>()
        .expect("validated stored byte count");
    let (previous, dropped) = if replace {
        ("", provider_dropped)
    } else if provider_dropped != 0 {
        let dropped = already_dropped
            .saturating_add(previous.len() as u64)
            .saturating_add(provider_dropped);
        ("", dropped)
    } else {
        (previous, already_dropped)
    };
    let bytes = previous.len() + text.len();
    let trim = bytes.saturating_sub(OUTPUT_TAIL_BYTES);
    let (first, second, dropped) = if trim < previous.len() {
        let start = previous.ceil_char_boundary(trim);
        (
            &previous[start..],
            text.as_str(),
            dropped.saturating_add(start as u64),
        )
    } else {
        let start = text.ceil_char_boundary(trim - previous.len());
        (
            "",
            &text[start..],
            dropped.saturating_add((previous.len() + start) as u64),
        )
    };
    let tail = [first, second].concat();
    let dropped_bytes = dropped.to_string();
    if tail != record.output.tail || dropped_bytes != record.output.dropped_bytes {
        record.output = BackgroundTaskOutput {
            tail,
            dropped_bytes,
            revision: id(),
        };
        record.task.output_revision = record.output.revision.clone();
    }
}
