//! `task_wait` (GEN-69; the owner's answer of 2026-12-08): the parent's
//! agent waits inside its working Turn for the tasks it delegated, as a
//! provider's own subagents hand their result back mid-Turn. The call
//! returns once a watched task ends or its child asks something this
//! caller was not told of yet, or at its deadline, capped at 50 s as `wait`
//! is (D-72); the agent calls it again while work runs. An ended result it
//! returns is acknowledged as a `task_status` read is, so no delivery Turn
//! repeats it; a result nobody read still comes as a queued message. Between
//! its reads it holds an event subscription and a timer, never the engine
//! lock; the caller's Stop, its Turn ending or a dropped connection ends it
//! with nothing acknowledged.
use super::agent_calls::{
    RESULT_SLACK, caller_not_active, encoded_size, endpoint_error, invalid, working_turn,
};
use super::agent_credentials::{AcceptedCredential, CallerScope};
use super::agent_task_requests::unanswered_ids;
use super::delegated_tasks::{self, TaskState};
use super::{Engine, State};
use sphyrna_contracts::EngineUpdate;
use sphyrna_contracts::agent_calls::{
    AGENT_RESULT_BYTES, AGENT_WAIT_MAX_SECONDS, AGENT_WAITED_TASKS, AgentCallFailure,
    AgentTaskWait, TaskWaitCall,
};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// What the agent does next while a watched task runs.
const NEXT: &str = "Call task_wait again to keep waiting, or end your Turn: a result you have not read comes to you as a message.";

/// The room an ended result after the first needs in one reply; one that
/// would get less waits, unread, for the next call.
const RESULT_ROOM: usize = 4 * 1024;

/// The open Requests of delegated children each parent's agent was told
/// of, by `task_wait` or by its notice starting a Turn, by parent Session.
/// Kept in memory only: a restart expires every Request.
#[derive(Default)]
pub(super) struct ReportedRequests(HashMap<String, HashSet<String>>);

impl ReportedRequests {
    /// `parent`'s agent was told of its child's Request `request_id`.
    pub(super) fn report(&mut self, parent: &str, request_id: &str) {
        self.0
            .entry(parent.to_string())
            .or_default()
            .insert(request_id.to_string());
    }
}

/// What one read found: the reply once the wait ends, and the children
/// whose Requests can end it.
struct Read {
    reply: Option<AgentTaskWait>,
    children: Vec<String>,
}

impl Engine {
    /// `task_wait`: pin the caller's working Turn, then read whenever an
    /// event may have ended a watched task, opened a Request or stopped the
    /// caller, and once more at the deadline.
    pub(super) async fn agent_task_wait(
        &self,
        credential: &AcceptedCredential,
        call: TaskWaitCall,
    ) -> Result<AgentTaskWait, AgentCallFailure> {
        let seconds = call.timeout_seconds.unwrap_or(AGENT_WAIT_MAX_SECONDS);
        if !(1..=AGENT_WAIT_MAX_SECONDS).contains(&seconds) {
            return Err(invalid(format!(
                "`timeout_seconds` is 1 to {AGENT_WAIT_MAX_SECONDS}."
            )));
        }
        let ids = match call.task_ids {
            None => None,
            Some(ids) => {
                let mut unique: Vec<String> = Vec::with_capacity(ids.len());
                for id in ids {
                    if !unique.contains(&id) {
                        unique.push(id);
                    }
                }
                if unique.is_empty() || unique.len() > AGENT_WAITED_TASKS {
                    return Err(invalid(format!(
                        "Name 1 to {AGENT_WAITED_TASKS} task_ids, or leave them out to wait for all of yours."
                    )));
                }
                Some(unique)
            }
        };
        let deadline = tokio::time::Instant::now() + Duration::from_secs(u64::from(seconds));
        // Subscribed before the first read, so no change after it is missed.
        let mut events = self.0.updates.subscribe();
        let watched = ids.clone();
        let (turn_id, mut read) = self
            .locked(credential, move |engine, state, scope| {
                let turn = working_turn(state, &scope.session_id)?.id;
                let read = engine.task_wait_read(state, scope, &turn, watched.as_deref(), false)?;
                Ok((turn, read))
            })
            .await?;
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
            let (turn_id, watched) = (turn_id.clone(), ids.clone());
            read = self
                .locked(credential, move |engine, state, scope| {
                    engine.task_wait_read(state, scope, &turn_id, watched.as_deref(), last)
                })
                .await?;
        }
    }

    /// One read under the lock: nothing while the watched tasks all run
    /// with nothing new to tell, unless `last`; otherwise the reply, whose
    /// ended results are acknowledged and whose Requests are reported, in
    /// this same hold of the lock.
    fn task_wait_read(
        &self,
        state: &mut State,
        scope: &CallerScope,
        turn_id: &str,
        ids: Option<&[String]>,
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
                    Ok(tasks) => tasks,
                    Err(error) => {
                        self.fail_storage_read(state, &error);
                        return Err(endpoint_error());
                    }
                }
            }
        };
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
            unanswered_ids(state, &task.child_session_id)
                .iter()
                .any(|id| !reported.contains(id))
        });
        let found = !ended.is_empty() || !asking.is_empty();
        let still = u32::try_from(asking.len() + quiet.len()).unwrap_or(u32::MAX);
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
        // Ended results first: returning one is its delivery.
        for task in ended {
            if !reply.tasks.is_empty() && room < RESULT_ROOM {
                reply.unread += 1;
                continue;
            }
            let entry = self.task_reply(state, scope, task, room, &reported, None)?;
            room = room.saturating_sub(encoded_size(&entry) + 1);
            reply.tasks.push(entry);
        }
        // Then the running ones, asking first, each with only the Requests
        // this caller was not told of; one that does not fit is counted.
        let mut told = vec![];
        for task in asking.into_iter().chain(quiet) {
            let entry = self.task_reply(state, scope, task, room, &reported, None)?;
            let size = encoded_size(&entry) + 1;
            if size > room {
                continue;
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
        .flat_map(|task| unanswered_ids(state, &task.child))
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
