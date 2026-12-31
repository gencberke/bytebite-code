//! The user's Stop: what it ends in its Turn and what it holds behind it.

use super::command_decision::{AfterCommit, Decision, QueuedAdmissions, Refused};
use super::{Effect, Engine, State, close_requests, now};
use bytebite_code_contracts::{EntityUpdate, RequestStatus, TurnStatus};
use rusqlite::params;

impl Engine {
    pub(super) fn interrupt(
        &self,
        state: &mut State,
        session_id: String,
        turn_id: String,
    ) -> Result<Decision, Refused> {
        let session = state.sessions.get(&session_id).ok_or("Session not found")?;
        let mut decision = Decision {
            turn_id: Some(turn_id.clone()),
            after: AfterCommit {
                disarm_restart: Some(session_id.clone()),
                cancel_admissions: Some((session_id.clone(), QueuedAdmissions::AllIfHeld)),
                ..Default::default()
            },
            ..Default::default()
        };
        let Some(turn) = session
            .turns
            .get(&turn_id)
            .and_then(|index| session.detail.turns.get(*index))
        else {
            let exists = state
                .store
                .as_ref()
                .ok_or("History is unavailable".to_string())
                .and_then(|store| {
                    store
                        .connection
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM paging_turns WHERE session_id=?1 AND id=?2)",
                            params![session_id, turn_id],
                            |row| row.get::<_, bool>(0),
                        )
                        .map_err(|error| error.to_string())
                });
            return match exists {
                Ok(true) => Ok(decision),
                Ok(false) => Err("Turn not found".into()),
                Err(error) => {
                    self.fail_storage_read(state, &error);
                    Err(Refused::AtOnce {
                        error: "History is unavailable; no command was accepted".into(),
                        session_id: Some(session_id),
                    })
                }
            };
        };
        let mut summary = session.summary.clone();
        if turn.status == TurnStatus::Working {
            // Before Stop is recorded, so no answer or steer
            // write begins once Stop is accepted.
            if let Some(live) = state.live(&session_id) {
                live.revoke_writes();
            }
            let mut turn = turn.clone();
            turn.status = TurnStatus::Stopping;
            decision.changes.push(EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn,
            });
            close_requests(
                session,
                &turn_id,
                RequestStatus::Cancelled,
                &mut decision.changes,
            );
            summary.latest_turn_status = TurnStatus::Stopping;
            summary.steerable_turn_id = None;
            summary.steering_unavailable = None;
            summary.pending_requests = 0;
            summary.pending_questions = 0;
            // A Stop disposes the delegated task results
            // owed to this Session that have not started,
            // and clears its children's Request notices
            // (GEN-69); the commit records the disposal.
            summary.queue.entries.retain(|entry| {
                entry.delivery_turn_id.as_deref() == Some(&turn_id)
                    || (entry.delegated_task_ids.is_none() && entry.child_request_id.is_none())
            });
            summary.last_activity_at_ms = now();
            decision.after.stopped_parent = Some(session_id.clone());
            decision.effect = Some(Effect::Interrupt { session_id });
        } else if session
            .detail
            .turns
            .last()
            .is_none_or(|latest| latest.id != turn_id)
            || summary.queue.paused
            || summary.queue.entries.is_empty()
        {
            return Ok(decision);
        }
        summary.queue =
            bytebite_code_queue::hold_waiting(&summary.queue, bytebite_code_queue::USER_STOP);
        decision
            .changes
            .push(EntityUpdate::SessionChanged { session: summary });
        Ok(decision)
    }
}
