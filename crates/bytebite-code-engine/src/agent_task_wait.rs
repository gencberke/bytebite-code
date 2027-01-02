//! `task_wait` (GEN-69; the owner's answer of 2026-12-08): the parent's
//! agent waits inside its working Turn for the tasks it delegated, as a
//! provider's own subagents hand their result back mid-Turn. The call
//! returns once a watched task ends (with `all`, once every one has) or its
//! child asks a question this caller was not told of yet, or at its deadline,
//! capped at the caller's provider's call length as `wait` is (D-72); the
//! agent calls it again while work runs. A waiting `delegate` holds its call
//! the same way on its one task (`delegate_wait`). Results remain replayable
//! until the agent confirms receipt or reads them by task id. Between
//! its reads it holds an event subscription and a timer, never the engine
//! lock; the caller's Stop, its Turn ending or a dropped connection ends it
//! with nothing acknowledged. While it is open, no result it covers is
//! pushed into the Turn (`delivery_push`): the wait returns it, and a result
//! being pushed is nothing it reports.
use super::agent_calls::{
    RESULT_SLACK, caller_not_active, check_timeout, encoded_size, endpoint_error, invalid,
    wait_seconds, working_turn,
};
use super::agent_credentials::{AcceptedCredential, CallerScope};
use super::agent_task_requests::iter_unanswered;
use super::agent_tasks::PUSHING;
use super::delegated_tasks::{self, DelegatedTask, TaskState};
use super::{Engine, Inner, State, id};
use bytebite_code_contracts::EngineUpdate;
use bytebite_code_contracts::agent_calls::{
    AGENT_RESULT_BYTES, AGENT_WAITED_TASKS, AgentCallFailure, AgentDelegate, AgentTask,
    AgentTaskStatus, AgentTaskWait, TaskWaitCall,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// What the agent does next while a watched task runs.
const NEXT: &str = "Call task_wait again to keep waiting, or end your Turn: a result you have not read comes to you as a message.";

const CONFIRM: &str = "Call task_wait with acknowledge alone, listing the task IDs of received queued or pending results. Unconfirmed results replay.";

/// The room an ended result after the first needs in one reply; one that
/// would get less waits, unread, for the next call.
const RESULT_ROOM: usize = 4 * 1024;

/// Results carried by the active Turn's own prompt are kept at the queue head
/// until the provider confirms work. Automatic discovery need not offer them again.
pub(super) fn active_delivery_entry_id<'a>(state: &'a State, session_id: &str) -> Option<&'a str> {
    let summary = &state.sessions.get(session_id)?.summary;
    let turn = state.runtime_turn(session_id)?;
    let entry = summary.queue.entries.first()?;
    (summary.latest_turn_status.is_active()
        && entry.delegated_task_ids.is_some()
        && entry.delivery_turn_id.as_deref() == Some(&turn.id))
    .then_some(entry.id.as_str())
}

/// The open Requests of delegated children each parent's agent was told
/// of, by `task_wait` or by its notice starting a Turn, by parent Session.
/// A notice pushed into a working Turn tells nothing here: the agent may
/// call `task_wait` before it reads the push, and a wait that kept the
/// Request back would then hold a child that waits for this very agent
/// (seen live on Claude Code: 240 s).
/// Kept in memory only: a restart expires every Request.
#[derive(Default)]
pub(super) struct ReportedRequests(HashMap<String, HashSet<String>>);

impl ReportedRequests {
    pub(super) fn forget_parent(&mut self, parent: &str) {
        self.0.remove(parent);
    }

    /// `parent`'s agent was told of its child's Request `request_id`.
    pub(super) fn report(&mut self, parent: &str, request_id: &str) {
        self.0
            .entry(parent.to_string())
            .or_default()
            .insert(request_id.to_string());
    }

    /// Whether `parent`'s agent was told of the Request `request_id`.
    pub(super) fn told(&self, parent: &str, request_id: &str) -> bool {
        self.0
            .get(parent)
            .is_some_and(|told| told.contains(request_id))
    }
}

/// The `task_wait` calls open now, by call: the parent Session and the
/// tasks it watches, `None` for all of its own. Kept in memory: a restart
/// ends every call.
#[derive(Default)]
pub(super) struct OpenTaskWaits {
    calls: HashMap<String, OpenCall>,
    /// The parents whose last wait only ran out of time: their agents wait
    /// again next, so they count as waiting until they do other work.
    timed_out: HashSet<String>,
}

struct OpenCall {
    parent: String,
    watched: Option<Vec<String>>,
    /// Its first read had nothing to return, so the call holds the agent.
    holding: bool,
}

impl OpenTaskWaits {
    /// Whether a wait of `parent` is open.
    #[cfg(test)]
    pub(super) fn open_for(&self, parent: &str) -> bool {
        self.calls.values().any(|call| call.parent == parent)
    }

    /// Whether `parent`'s agent is held by a wait, or about to wait again.
    pub(super) fn holds(&self, parent: &str) -> bool {
        self.timed_out.contains(parent)
            || self
                .calls
                .values()
                .any(|call| call.holding && call.parent == parent)
    }

    /// `parent`'s agent does other work, or its Turn ended.
    pub(super) fn worked(&mut self, parent: &str) {
        self.timed_out.remove(parent);
    }

    /// One read of the call `id`: with no reply it holds the agent.
    fn read(&mut self, id: &str, reply: Option<&AgentTaskWait>) {
        let Some(call) = self.calls.get_mut(id) else {
            return;
        };
        let held = std::mem::replace(&mut call.holding, reply.is_none());
        match reply {
            Some(reply) if reply.timed_out && held => {
                self.timed_out.insert(call.parent.clone());
            }
            Some(reply) if !reply.timed_out => {
                self.timed_out.remove(&call.parent);
            }
            _ => {}
        }
    }

    /// Whether an open wait of `parent` covers any of `tasks`.
    pub(super) fn cover(&self, parent: &str, tasks: &[DelegatedTask]) -> bool {
        self.calls.values().any(|call| {
            call.parent == parent
                && call
                    .watched
                    .as_ref()
                    .is_none_or(|watched| tasks.iter().any(|task| watched.contains(&task.id)))
        })
    }
}

/// A `task_wait` call's place in [`OpenTaskWaits`], from its first read to
/// its end by any path, a dropped call included. Its end offers the
/// parent's Turn the results the wait held back. A waiting `delegate`
/// takes its place in the commit that starts the task ([`WaitHold`]), so
/// no push of that result can come first.
pub(super) struct OpenWait {
    engine: Weak<Inner>,
    id: String,
    /// Set under the engine lock once the call ended, so a first read that
    /// runs after it registers nothing.
    ended: Arc<AtomicBool>,
}

/// A waiting `delegate`'s place, for the commit that starts its task.
pub(super) struct WaitHold {
    id: String,
    ended: Arc<AtomicBool>,
}

impl WaitHold {
    /// Record the waiting `delegate` open on its new task `task_id`.
    pub(super) fn open(self, state: &mut State, parent: &str, task_id: &str) {
        OpenWait::open(
            state,
            self.id,
            &self.ended,
            parent,
            Some(vec![task_id.to_string()]),
        );
    }
}

impl OpenWait {
    /// The place a waiting `delegate`'s commit records open.
    pub(super) fn hold(&self) -> WaitHold {
        WaitHold {
            id: self.id.clone(),
            ended: self.ended.clone(),
        }
    }

    /// Record the call `id` of `parent` open, unless it already ended.
    fn open(
        state: &mut State,
        id: String,
        ended: &AtomicBool,
        parent: &str,
        watched: Option<Vec<String>>,
    ) {
        if !ended.load(Ordering::SeqCst) {
            state.open_task_waits.calls.insert(
                id,
                OpenCall {
                    parent: parent.to_string(),
                    watched,
                    holding: false,
                },
            );
        }
    }
}

impl Drop for OpenWait {
    fn drop(&mut self) {
        let (engine, id, ended) = (self.engine.clone(), self.id.clone(), self.ended.clone());
        // The engine lock is not taken on an async worker.
        let close = move || {
            let Some(inner) = engine.upgrade() else {
                return;
            };
            let engine = Engine(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            ended.store(true, Ordering::SeqCst);
            if let Some(call) = state.open_task_waits.calls.remove(&id) {
                engine.show_subagent_wait(&mut state, &call.parent);
                engine.push_deliveries(&mut state, &call.parent);
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn_blocking(close);
            }
            Err(_) => close(),
        }
    }
}

/// What a waiting call watches: the tasks named (`None`: all of the
/// caller's own), whether it waits for every one to end, and the seconds
/// it asked to hold, at most the caller's cap.
struct Watch {
    ids: Option<Vec<String>>,
    all: bool,
    timeout_seconds: Option<u32>,
}

/// What one read found: the reply once the wait ends, and the children
/// whose Requests can end it.
struct Read {
    reply: Option<AgentTaskWait>,
    children: Vec<String>,
}

impl Engine {
    /// A waiting call's place in [`OpenTaskWaits`], not yet recorded.
    pub(super) fn open_wait(&self) -> OpenWait {
        OpenWait {
            engine: Arc::downgrade(&self.0),
            id: id(),
            ended: Arc::new(AtomicBool::new(false)),
        }
    }

    /// `task_wait`: check the call, then hold it ([`Self::wait_for_tasks`]).
    pub(super) async fn agent_task_wait(
        &self,
        credential: &AcceptedCredential,
        call: TaskWaitCall,
    ) -> Result<AgentTaskWait, AgentCallFailure> {
        let started = tokio::time::Instant::now();
        check_timeout(call.timeout_seconds)?;
        if let Some(ids) = call.acknowledge {
            if ids.is_empty()
                || ids.len() > AGENT_WAITED_TASKS
                || call.task_ids.is_some()
                || call.timeout_seconds.is_some()
                || call.all
            {
                return Err(invalid(format!(
                    "Use acknowledge alone with 1 to {AGENT_WAITED_TASKS} received task IDs."
                )));
            }
            return self
                .locked(credential, move |engine, state, scope| {
                    working_turn(state, &scope.session_id)?;
                    let mut tasks = vec![];
                    for id in ids {
                        let task = engine.owned_task(state, scope, &id)?;
                        if !state
                            .runtime_turn(&scope.session_id)
                            .is_some_and(|turn| turn.offered_results.contains(&id))
                            && task.delivery != delegated_tasks::DeliveryState::Acknowledged
                        {
                            return Err(invalid(
                                "Confirm only results returned by a wait in this Turn.",
                            ));
                        }
                        if !tasks.iter().any(|known: &DelegatedTask| known.id == id) {
                            tasks.push(task);
                        }
                    }
                    engine.confirm_tasks(state, scope, &mut tasks)?;
                    Ok(AgentTaskWait {
                        tasks: vec![],
                        timed_out: false,
                        running: 0,
                        unread: 0,
                        next: None,
                    })
                })
                .await;
        }
        let ids = match call.task_ids {
            None => None,
            Some(ids) => {
                if ids.is_empty() || ids.len() > AGENT_WAITED_TASKS {
                    return Err(invalid(format!(
                        "Name 1 to {AGENT_WAITED_TASKS} task_ids, or leave them out to wait for all of yours."
                    )));
                }
                let mut unique: Vec<String> = Vec::with_capacity(ids.len());
                for id in ids {
                    if !unique.contains(&id) {
                        unique.push(id);
                    }
                }
                Some(unique)
            }
        };
        let watch = Watch {
            ids,
            all: call.all,
            timeout_seconds: call.timeout_seconds,
        };
        self.wait_for_tasks(credential, self.open_wait(), watch, started)
            .await
    }

    /// A waiting `delegate`: hold the call on its one task as `task_wait`
    /// does from `started`, the call's start. The task's ended state and
    /// result return in the reply, awaiting confirmation; a question its child asks
    /// first returns as `task_wait` reports it; at the cap the task still
    /// runs and its result comes later as any unread one does.
    pub(super) async fn delegate_wait(
        &self,
        credential: &AcceptedCredential,
        mut reply: AgentDelegate,
        open: OpenWait,
        started: tokio::time::Instant,
    ) -> Result<AgentDelegate, AgentCallFailure> {
        let watch = Watch {
            ids: Some(vec![reply.task_id.clone()]),
            all: false,
            timeout_seconds: None,
        };
        let waited = self
            .wait_for_tasks(credential, open, watch, started)
            .await?;
        let task = waited
            .tasks
            .into_iter()
            .find(|task| task.task_id == reply.task_id);
        let ended = |task: &AgentTask| {
            !matches!(
                task.status,
                AgentTaskStatus::Running | AgentTaskStatus::Waiting
            )
        };
        reply.next = match &task {
            // Left out of a read only while its result is being pushed.
            None if waited.running == 0 => Some(PUSHING.into()),
            Some(task) if ended(task) => waited.next,
            Some(task) if !task.requests.is_empty() => task.next.clone(),
            _ => Some(super::agent_delegate::NEXT.into()),
        };
        reply.task = task
            .filter(|task| ended(task) || !task.requests.is_empty())
            .map(Box::new);
        Ok(reply)
    }

    /// Hold a waiting call: pin the caller's working Turn, then read
    /// whenever an event may have ended a watched task, opened a Request or
    /// stopped the caller, and once more at the deadline, `started` plus
    /// the caller's cap or less.
    async fn wait_for_tasks(
        &self,
        credential: &AcceptedCredential,
        open: OpenWait,
        watch: Watch,
        started: tokio::time::Instant,
    ) -> Result<AgentTaskWait, AgentCallFailure> {
        let Watch {
            ids,
            all,
            timeout_seconds,
        } = watch;
        // Subscribed before the first read, so no change after it is missed.
        let mut events = self.0.waited.subscribe();
        let watched = ids.clone();
        let (wait_id, ended) = (open.id.clone(), open.ended.clone());
        let held_id = open.id.clone();
        let (turn_id, seconds, mut read) = self
            .locked(credential, move |engine, state, scope| {
                let turn = working_turn(state, &scope.session_id)?.id;
                // Read once: the cap of the provider the call came from.
                let seconds = wait_seconds(state, scope, timeout_seconds);
                OpenWait::open(
                    state,
                    wait_id.clone(),
                    &ended,
                    &scope.session_id,
                    watched.clone(),
                );
                let read =
                    engine.task_wait_read(state, scope, &turn, watched.as_deref(), all, false)?;
                engine.note_wait_read(state, &scope.session_id, &wait_id, &read);
                Ok((turn, seconds, read))
            })
            .await?;
        let deadline = started + Duration::from_secs(u64::from(seconds));
        let caller = credential.scope.session_id.clone();
        loop {
            if let Some(reply) = read.reply.take() {
                return Ok(reply);
            }
            let last = tokio::select! {
                event = events.recv() => match event {
                    Ok(event) if !wakes(&event.update, &caller, &read.children) => continue,
                    Err(RecvError::Closed) => return Err(endpoint_error()),
                    Ok(_) | Err(RecvError::Lagged(_)) => false,
                },
                () = tokio::time::sleep_until(deadline) => true,
            };
            let (turn_id, watched, wait_id) = (turn_id.clone(), ids.clone(), held_id.clone());
            read = self
                .locked(credential, move |engine, state, scope| {
                    let read = engine.task_wait_read(
                        state,
                        scope,
                        &turn_id,
                        watched.as_deref(),
                        all,
                        last,
                    )?;
                    engine.note_wait_read(state, &scope.session_id, &wait_id, &read);
                    Ok(read)
                })
                .await?;
        }
    }

    /// Show in the parent's chat whether the call holds its agent after this read.
    fn note_wait_read(&self, state: &mut State, parent: &str, wait_id: &str, read: &Read) {
        state.open_task_waits.read(wait_id, read.reply.as_ref());
        self.show_subagent_wait(state, parent);
    }

    /// One read under the lock: nothing while the watched tasks all run
    /// with nothing new to tell (with `all`, while any runs and none asks),
    /// unless `last`. Building a reply cannot acknowledge it, even if
    /// the caller disconnects while this blocking read finishes.
    fn task_wait_read(
        &self,
        state: &mut State,
        scope: &CallerScope,
        turn_id: &str,
        ids: Option<&[String]>,
        all: bool,
        last: bool,
    ) -> Result<Read, AgentCallFailure> {
        // The caller's Stop, or its Turn ending, ends the wait unanswered.
        if working_turn(state, &scope.session_id)?.id != turn_id {
            return Err(caller_not_active());
        }
        let tasks = match ids {
            Some(ids) => ids
                .iter()
                .map(|id| self.owned_task(state, scope, id))
                .collect::<Result<Vec<_>, _>>()?,
            None => {
                let found = match state.store.as_ref() {
                    Some(store) => {
                        delegated_tasks::unread_of_parent(&store.connection, &scope.session_id)
                    }
                    None => return Err(endpoint_error()),
                };
                match found {
                    Ok(mut tasks) => {
                        if let Some(entry_id) = active_delivery_entry_id(state, &scope.session_id) {
                            tasks
                                .retain(|task| task.delivery_entry_id.as_deref() != Some(entry_id));
                        }
                        tasks
                    }
                    Err(error) => {
                        self.fail_storage_read(state, &error);
                        return Err(endpoint_error());
                    }
                }
            }
        };
        // A result being pushed into this Turn is nothing to report.
        let tasks: Vec<_> = tasks
            .into_iter()
            .filter(|task| !delegated_tasks::being_pushed(state, task))
            .collect();
        let children = tasks
            .iter()
            .map(|task| task.child_session_id.clone())
            .collect();
        let reported = state
            .reported_requests
            .0
            .get(&scope.session_id)
            .cloned()
            .unwrap_or_default();
        let (ended, running): (Vec<_>, Vec<_>) = tasks
            .into_iter()
            .partition(|task| task.state != TaskState::Running);
        let (asking, quiet): (Vec<_>, Vec<_>) = running.into_iter().partition(|task| {
            // Permission cards wait for the user. Returning the tool call early
            // would prompt the parent model solely to review a permission.
            iter_unanswered(state, &task.child_session_id)
                .any(|request| request.question.is_some() && !reported.contains(&request.id))
        });
        let still = u32::try_from(asking.len() + quiet.len()).unwrap_or(u32::MAX);
        // With `all`, an ended result waits, unread, for the rest.
        let found = !asking.is_empty() || (!all && !ended.is_empty());
        if !found && still > 0 && !last {
            return Ok(Read {
                reply: None,
                children,
            });
        }
        let mut reply = AgentTaskWait {
            tasks: vec![],
            timed_out: !found && still > 0,
            running: still,
            unread: 0,
            next: (still > 0).then(|| NEXT.to_string()),
        };
        let mut room = AGENT_RESULT_BYTES
            .saturating_sub(encoded_size(&reply))
            .saturating_sub(RESULT_SLACK);
        // Reserve room for the receipt instructions before fitting results.
        if !ended.is_empty() {
            room = room.saturating_sub(CONFIRM.len() + 16);
        }
        let mut offered = vec![];
        for task in ended {
            if reply.tasks.len() >= AGENT_WAITED_TASKS
                || (!reply.tasks.is_empty() && room < RESULT_ROOM)
            {
                reply.unread += 1;
                continue;
            }
            let entry = self.task_reply(state, scope, task, room, &reported, None)?;
            if matches!(
                entry.delivery,
                bytebite_code_contracts::agent_calls::AgentTaskDelivery::Pending
                    | bytebite_code_contracts::agent_calls::AgentTaskDelivery::Queued
            ) {
                offered.push(entry.task_id.clone());
            }
            room = room.saturating_sub(encoded_size(&entry) + 1);
            reply.tasks.push(entry);
        }
        // Then the running ones, asking first, each with only the Requests
        // this caller was not told of; one that does not fit is counted.
        let mut told = vec![];
        let mut recover_question = false;
        for (task, asking) in asking
            .into_iter()
            .map(|task| (task, true))
            .chain(quiet.into_iter().map(|task| (task, false)))
        {
            let open_question = reply.timed_out
                && !reported.is_empty()
                && iter_unanswered(state, &task.child_session_id)
                    .any(|request| request.question.is_some() && reported.contains(&request.id));
            let entry = self.task_reply(state, scope, task, room, &reported, None)?;
            let size = encoded_size(&entry) + 1;
            if size > room || (asking && entry.requests.is_empty()) {
                continue;
            }
            // A disconnected caller may have missed the first reply. Keep
            // once-per-Turn reporting, but point back to the open question.
            if reply.timed_out && entry.open_requests > 0 && entry.requests.is_empty() {
                recover_question |= open_question;
            }
            room -= size;
            told.extend(
                entry
                    .requests
                    .iter()
                    .map(|request| request.request_id.clone()),
            );
            reply.tasks.push(entry);
        }
        if recover_question {
            reply.next = Some(
                "Call task_status with a waiting task ID to read an open question again.".into(),
            );
        }
        if let Some(hint) = super::agent_task_requests::request_hint(
            reply.tasks.iter().flat_map(|task| &task.requests),
        ) {
            reply.next = Some(hint.into());
        }
        if !offered.is_empty() {
            let turn = state
                .runtime_turn_mut(&scope.session_id)
                .ok_or_else(caller_not_active)?;
            turn.offered_results.extend(offered);
            reply.next = Some(CONFIRM.into());
        }
        if !told.is_empty() {
            report_requests(state, &scope.session_id, told);
        }
        Ok(Read {
            reply: Some(reply),
            children,
        })
    }
}

/// Record that `parent`'s agent was told of these Requests, keeping only
/// those still open in a child of a task it runs.
fn report_requests(state: &mut State, parent: &str, told: Vec<String>) {
    let open: HashSet<String> = state
        .running_tasks
        .delegated_by(parent)
        .flat_map(|task| iter_unanswered(state, &task.child))
        .map(|request| request.id.clone())
        .collect();
    let reported = state
        .reported_requests
        .0
        .entry(parent.to_string())
        .or_default();
    reported.extend(told);
    reported.retain(|id| open.contains(id));
}

/// Whether an engine event can end a wait: any change of the caller's
/// Session (a task settling, a child's Request counted on it, its own Turn
/// stopping), or a watched child's Request changing or the child going.
fn wakes(update: &EngineUpdate, caller: &str, children: &[String]) -> bool {
    match update {
        EngineUpdate::SessionChanged { session } => session.id == caller,
        EngineUpdate::TurnChanged { session_id, .. } => session_id == caller,
        EngineUpdate::SessionRemoved { session_id }
        | EngineUpdate::RequestChanged { session_id, .. } => {
            session_id == caller || children.contains(session_id)
        }
        _ => false,
    }
}
