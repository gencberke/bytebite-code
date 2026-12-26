//! `task_status` and `task_cancel` (GEN-69): the parent's agent follows and
//! cancels the delegated tasks it started. They are apart from the Session
//! tools, which work on any Session and stay as they are (owner, 2026-12-07,
//! as T3 Code keeps `task_status` and `task_cancel` apart from its thread
//! tools). Each answers only for a task the calling Session delegated.
//! Reading a settled result acknowledges its delivery, so it never also
//! arrives as a message; cancelling ends a running task with no delivery
//! and stops its child, as the parent's Stop does for each of its tasks.
//! `task_status` also lists the child's open Requests, which `task_answer`
//! answers (`agent_task_requests`).
use super::agent_calls::{
    LABEL_BYTES, LABEL_CHARACTERS, RESULT_SLACK, caller_level, cut, encoded_size, endpoint_error,
    permission_level, wider, working_turn,
};
use super::agent_credentials::CallerScope;
use super::delegated_tasks::{self, DelegatedTask, DeliveryState, TaskState};
use super::{Engine, State};
use bytebite_code_contracts::agent_calls::{
    AGENT_RESULT_BYTES, AgentCallError, AgentCallFailure, AgentErrorCode, AgentTask,
    AgentTaskCancel, AgentTaskDelivery, AgentTaskStatus,
};
use bytebite_code_contracts::{PermissionLevel, Turn};
use std::collections::HashSet;

/// What a task whose result is being pushed into the caller's Turn answers
/// in place of the result (GEN-69, D-79).
pub(super) const PUSHING: &str =
    "Delivery is in progress. If it does not arrive, use task_wait or task_status.";

/// What a running task's child shows now, for a parent that cannot see
/// it: its latest work, as its entry in the parent's chat reports it, and
/// the seconds since anything happened in it. The work is read from the
/// live entry only; an entry no longer in memory reports none.
fn running_signs(state: &State, task: &DelegatedTask) -> (Option<String>, Option<u32>) {
    let activity = state
        .sessions
        .get(&task.parent_session_id)
        .and_then(|parent| {
            parent
                .items
                .get(&task.entry_item_id)
                .and_then(|index| parent.detail.items.get(*index))
        })
        .and_then(|entry| entry.subagent.as_ref()?.progress.as_deref())
        .map(|progress| cut(progress, LABEL_CHARACTERS, LABEL_BYTES).0);
    let idle_seconds = state.sessions.get(&task.child_session_id).map(|child| {
        let idle = (super::now() - child.summary.last_activity_at_ms).max(0.0) / 1000.0;
        idle.min(f64::from(u32::MAX)) as u32
    });
    (activity, idle_seconds)
}

/// Open Requests belong to a running child, whose working Turn is resident.
/// The answer path reloads the latest Turn before checking this again.
pub(super) fn child_is_wider(state: &State, child: &str, caller: Option<PermissionLevel>) -> bool {
    wider(child_level(state, child), caller)
}

pub(super) fn child_level(state: &State, child: &str) -> Option<PermissionLevel> {
    let session = &state.sessions[child];
    permission_level(
        state,
        &session.summary.provider_instance,
        session
            .detail
            .turns
            .last()
            .and_then(|turn| turn.work_modes.as_ref()),
    )
}

impl Engine {
    /// `task_status`: the task and, once it settled, its outcome. A settled
    /// result whose delivery has not started is acknowledged in the same
    /// hold of the lock.
    pub(super) fn task_status(
        &self,
        state: &mut State,
        scope: &CallerScope,
        task_id: &str,
    ) -> Result<AgentTask, AgentCallFailure> {
        let mut task = self.owned_task(state, scope, task_id)?;
        self.confirm_tasks(state, scope, std::slice::from_mut(&mut task))?;
        let next =
            (task.state == TaskState::Running).then(|| super::agent_delegate::NEXT.to_string());
        self.task_reply(
            state,
            scope,
            task,
            AGENT_RESULT_BYTES,
            &HashSet::new(),
            next,
        )
    }

    pub(super) fn confirm_tasks(
        &self,
        state: &mut State,
        scope: &CallerScope,
        tasks: &mut [DelegatedTask],
    ) -> Result<(), AgentCallFailure> {
        match self.acknowledge_deliveries(state, &scope.session_id, tasks) {
            Ok(true) => Ok(()),
            Ok(false) => Err(endpoint_error()),
            Err(error) => {
                self.fail_storage_read(state, &error);
                Err(endpoint_error())
            }
        }
    }

    /// Build a bounded reply without changing delivery state.
    pub(super) fn task_reply(
        &self,
        state: &mut State,
        scope: &CallerScope,
        task: DelegatedTask,
        room: usize,
        shown: &HashSet<String>,
        next: Option<String>,
    ) -> Result<AgentTask, AgentCallFailure> {
        let pushing = delegated_tasks::being_pushed(state, &task);
        // A Request whose answer is submitting is not the caller's to
        // answer: it counts neither for `waiting` nor in `open_requests`,
        // as `requests` leaves it out (sixth outside review).
        let open_requests = if task.state == TaskState::Running {
            super::agent_task_requests::unanswered_requests(state, &task.child_session_id)
        } else {
            0
        };
        let mut reply = AgentTask {
            task_id: task.id.clone(),
            session_id: task.child_session_id.clone(),
            title: cut(&task.title, LABEL_CHARACTERS, LABEL_BYTES).0,
            status: match task.state {
                TaskState::Running if open_requests > 0 => AgentTaskStatus::Waiting,
                state => status(state),
            },
            open_requests,
            requests: vec![],
            failure: task
                .failure
                .as_deref()
                .map(|failure| cut(failure, LABEL_CHARACTERS, LABEL_BYTES).0),
            result: None,
            result_truncated: false,
            delivery: delivery(task.delivery),
            activity: None,
            idle_seconds: None,
            next: if pushing { Some(PUSHING.into()) } else { next },
        };
        if task.state == TaskState::Running {
            (reply.activity, reply.idle_seconds) = running_signs(state, &task);
        }
        // A running task has no result yet, so its Requests take the room
        // a settled one's result would.
        if open_requests > 0 {
            let room = room
                .saturating_sub(encoded_size(&reply))
                .saturating_sub(RESULT_SLACK);
            reply.requests = super::agent_task_requests::open_requests(
                state,
                scope,
                &task.child_session_id,
                room,
                shown,
            );
            if let Some(hint) = super::agent_task_requests::request_hint(reply.requests.iter()) {
                reply.next = Some(hint.into());
            }
        }
        if let Some(result) = task.result.as_ref().filter(|_| !pushing) {
            let direct = task.result_truncated || room == AGENT_RESULT_BYTES;
            let capacity = room.saturating_sub(encoded_size(&reply));
            // A result its parent asks for comes whole, as a provider's own
            // subagent's does: the reply's room bounds it, not the 4,000
            // characters of a read message (D-79).
            let (mut text, truncated) =
                cut(result, usize::MAX, capacity.saturating_sub(RESULT_SLACK));
            reply.result_truncated = truncated || task.result_truncated;
            if reply.result_truncated {
                let deleted = !state.sessions.contains_key(&task.child_session_id);
                let pointer = if deleted && truncated && room < AGENT_RESULT_BYTES {
                    "Use task_status with task_id for the retained excerpt of the deleted child Session.".into()
                } else if direct && deleted {
                    "The child Session was deleted. Only this retained excerpt is available.".into()
                } else if direct {
                    task.result_lookup()
                } else {
                    "Use task_status with task_id for this result alone.".into()
                };
                // A message pointer includes both IDs. Reserve its actual JSON size.
                let reserved = encoded_size(&pointer) + 16;
                if reserved > RESULT_SLACK {
                    text = cut(result, usize::MAX, capacity.saturating_sub(reserved)).0;
                }
                reply.next = Some(pointer);
            }
            reply.result = Some(text);
        }
        Ok(reply)
    }

    /// `task_cancel`: a running task ends cancelled, its result kept and
    /// not delivered, and its child is stopped (T3 `task_cancel`). It needs
    /// the caller's working Turn, and a child working wider than the caller
    /// is the user's to stop. A settled task keeps its state and result.
    pub(super) fn task_cancel(
        &self,
        state: &mut State,
        scope: &CallerScope,
        task_id: &str,
    ) -> Result<AgentTaskCancel, AgentCallFailure> {
        let caller_turn = working_turn(state, &scope.session_id)?;
        let task = self.owned_task(state, scope, task_id)?;
        if task.state != TaskState::Running {
            return Ok(AgentTaskCancel {
                task_id: task.id,
                status: status(task.state),
            });
        }
        if self.child_wider_than_caller(state, scope, &caller_turn, &task.child_session_id)? {
            return Err(AgentCallError::new(
                AgentErrorCode::PermissionEscalationDenied,
                "That task's Session works at a wider permission level than yours; only the user can stop it.",
            )
            .into());
        }
        // A cancellation the store refused is the call's failure, not a
        // task still running.
        if !self.cancel_task(state, task) {
            return Err(endpoint_error());
        }
        let task = self.owned_task(state, scope, task_id)?;
        Ok(AgentTaskCancel {
            task_id: task.id,
            status: status(task.state),
        })
    }

    /// Whether a task's child works at a wider permission level than the
    /// caller's Turn allows, a caller in Plan counting as the narrowest:
    /// cancelling it or answering its Requests is then the user's.
    pub(super) fn child_wider_than_caller(
        &self,
        state: &mut State,
        scope: &CallerScope,
        caller_turn: &Turn,
        child: &str,
    ) -> Result<bool, AgentCallFailure> {
        if !state.sessions.contains_key(child) {
            return Ok(false);
        }
        if self.load_latest_turn(state, child).is_err() {
            return Err(endpoint_error());
        }
        let caller = caller_level(
            state,
            &scope.provider_instance,
            caller_turn.work_modes.as_ref(),
        );
        Ok(child_is_wider(state, child, caller))
    }

    /// The task `task_id` if the calling Session delegated it.
    pub(super) fn owned_task(
        &self,
        state: &mut State,
        scope: &CallerScope,
        task_id: &str,
    ) -> Result<DelegatedTask, AgentCallFailure> {
        let found = match state.store.as_ref() {
            Some(store) => delegated_tasks::by_id(&store.connection, task_id),
            None => return Err(endpoint_error()),
        };
        match found {
            Ok(Some(task)) if task.parent_session_id == scope.session_id => Ok(task),
            Ok(_) => Err(AgentCallError::new(
                AgentErrorCode::TaskNotFound,
                "You delegated no task with that id. Use the task_id returned by delegate or a follow-up send_message.",
            )
            .into()),
            Err(error) => {
                self.fail_storage_read(state, &error);
                Err(endpoint_error())
            }
        }
    }
}

fn status(state: TaskState) -> AgentTaskStatus {
    match state {
        TaskState::Running => AgentTaskStatus::Running,
        TaskState::Completed => AgentTaskStatus::Completed,
        TaskState::Failed => AgentTaskStatus::Failed,
        TaskState::Interrupted => AgentTaskStatus::Interrupted,
        TaskState::Cancelled => AgentTaskStatus::Cancelled,
    }
}

fn delivery(delivery: DeliveryState) -> AgentTaskDelivery {
    match delivery {
        DeliveryState::Pending => AgentTaskDelivery::Pending,
        DeliveryState::Queued => AgentTaskDelivery::Queued,
        DeliveryState::Delivered => AgentTaskDelivery::Delivered,
        DeliveryState::Acknowledged => AgentTaskDelivery::Acknowledged,
        DeliveryState::Disposed => AgentTaskDelivery::Disposed,
    }
}
