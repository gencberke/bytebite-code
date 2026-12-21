//! Resume after a provider usage limit (GEN-72, `docs/specs/limit-recovery.md`).
//!
//! The Session summary saves the limit and its arm; one wall-clock wake per
//! armed Session lives for the current application run and is rebuilt from the
//! summary after every committed change. A claim is one follow-up that is
//! admitted only while the limited Turn is still the latest, so a wake, a
//! click and a restart start at most one continuation.
use super::{Effect, Engine, State, admission::Obstacle, continuation::FollowUp, now};
use bytebite_code_contracts::{
    AUTO_RESUME_LIMITED_SETTING_KEY, Command, CommandReceipt, EntityUpdate, LimitContinuation,
    SessionLimit, TurnLimit, TurnStatus,
};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

/// The continuation's message, as T3 Code words it.
pub(super) const PROMPT: &str = "Continue where you left off.";
/// Why waiting messages hold after a limited Turn.
pub(super) const HOLD_REASON: &str = "Usage limit reached";
/// A wake that found the wall clock before its reset, after a backward step.
const NOT_DUE: &str = "Automatic resume is not due yet.";
/// A reset further past than this is never newly armed.
const MAX_OVERDUE_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
/// The monotonic clock stops while the computer sleeps, so a wake reads the
/// wall clock at least this often.
const WAKE_POLL: Duration = Duration::from_secs(30);

/// A pending automatic claim for one arm.
pub(super) struct Wake {
    ticket: String,
    at: f64,
    task: JoinHandle<()>,
}

impl Drop for Wake {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The reset to arm for a limited Turn, if any: later than the Turn's
/// settlement, so a stale reset cannot loop, and not long past now.
pub(super) fn armable(settled_at_ms: f64, resets_at_ms: Option<f64>, at_ms: f64) -> Option<f64> {
    resets_at_ms.filter(|reset| *reset > settled_at_ms && at_ms - reset <= MAX_OVERDUE_MS)
}

impl State {
    pub(super) fn auto_resume_limited(&self) -> bool {
        self.settings
            .get(AUTO_RESUME_LIMITED_SETTING_KEY)
            .and_then(|setting| setting.value.as_bool())
            == Some(true)
    }

    /// A delegated task settles on failure. An automatic continuation would
    /// run outside the task, beyond the parent's Stop and result delivery.
    pub(super) fn settled_limit(
        &self,
        session_id: &str,
        turn: &bytebite_code_contracts::Turn,
        limit: TurnLimit,
        stopped_by_user: bool,
    ) -> SessionLimit {
        let settled_at_ms = turn.settled_at_ms.unwrap_or_else(now);
        // The provider can keep moving its reset even when it never
        // processes a retry. A later reset alone is not fresh work.
        let stalled = turn
            .limit_continuation
            .as_ref()
            .is_some_and(|previous| previous.automatic)
            && !self
                .runtime_turn(session_id)
                .is_some_and(|runtime| runtime.id == turn.id && runtime.confirmed_work);
        let auto_resume_at_ms = (self.auto_resume_limited()
            && !stalled
            && !stopped_by_user
            && !self.running_tasks.of_child(session_id))
        .then(|| armable(settled_at_ms, limit.resets_at_ms, settled_at_ms))
        .flatten();
        SessionLimit {
            turn_id: turn.id.clone(),
            resets_at_ms: limit.resets_at_ms,
            auto_resume_at_ms,
            obstacle: (stalled && !stopped_by_user)
                .then(|| "The provider reported another limit before confirming work.".into()),
        }
    }

    fn limit_wake_at(&self, session_id: &str) -> Option<f64> {
        if !self.restart_ready
            || self.closing
            || Engine::storage_failed(self)
            || self.deleting_sessions.contains(session_id)
        {
            return None;
        }
        let summary = &self.sessions.get(session_id)?.summary;
        if summary.archive.is_some() {
            return None;
        }
        summary.limit.as_ref()?.auto_resume_at_ms
    }
}

impl Engine {
    /// Make each named Session's wake match its saved arm.
    pub(super) fn sync_limit_wakes<'a>(
        &self,
        state: &mut State,
        session_ids: impl IntoIterator<Item = &'a str>,
    ) {
        for session_id in session_ids {
            let at = state.limit_wake_at(session_id);
            let current = state
                .live(session_id)
                .and_then(|live| live.limit_wake.as_ref())
                .map(|wake| wake.at);
            if current == at {
                continue;
            }
            match at {
                Some(at) => {
                    let wake = self.wake_at(session_id, at);
                    state.live_mut(session_id).limit_wake = Some(wake);
                }
                None => {
                    state.update_live(session_id, |live| live.limit_wake = None);
                }
            }
        }
    }

    pub(super) fn sync_all_limit_wakes(&self, state: &mut State) {
        let ids: Vec<String> = state
            .sessions
            .values()
            .filter(|session| session.summary.limit.is_some())
            .map(|session| session.summary.id.clone())
            .collect();
        self.sync_limit_wakes(state, ids.iter().map(String::as_str));
    }

    fn wake_at(&self, session_id: &str, at: f64) -> Wake {
        let ticket = super::id();
        let token = ticket.clone();
        let session = session_id.to_owned();
        let engine = Arc::downgrade(&self.0);
        let task = tokio::spawn(async move {
            loop {
                let left = at - now();
                if left <= 0.0 {
                    break;
                }
                tokio::time::sleep(WAKE_POLL.min(Duration::from_millis(left.ceil() as u64))).await;
            }
            let _ = tokio::task::spawn_blocking(move || {
                let Some(inner) = engine.upgrade() else {
                    return;
                };
                let engine = Self(inner);
                let turn_id = engine.0.lock_state().ok().and_then(|state| {
                    state
                        .sessions
                        .get(&session)
                        .and_then(|session| session.summary.limit.as_ref())
                        .map(|limit| limit.turn_id.clone())
                });
                if let Some(turn_id) = turn_id {
                    // Admission and provider I/O happen on the ordinary dispatch path.
                    engine.dispatch_prepared(
                        Command::ResumeLimitedTurn {
                            command_id: token.clone(),
                            session_id: session,
                            turn_id,
                        },
                        None,
                        None,
                        Some(token),
                    );
                }
            })
            .await;
        });
        Wake { ticket, at, task }
    }

    /// Resume at reset, or Cancel.
    pub(super) fn set_limit_auto_resume(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        target: (&str, &str),
        enabled: bool,
    ) {
        let (session_id, turn_id) = target;
        let Some(session) = state.sessions.get(session_id) else {
            receipt.error = Some("Session not found".into());
            return;
        };
        let (Some(limit), Some(latest)) = (
            session
                .summary
                .limit
                .as_ref()
                .filter(|limit| limit.turn_id == turn_id),
            session
                .detail
                .turns
                .last()
                .filter(|turn| turn.id == turn_id),
        ) else {
            receipt.error = Some("This turn is no longer stopped by a usage limit.".into());
            return;
        };
        let auto_resume_at_ms = if enabled {
            let settled = latest.settled_at_ms.unwrap_or(latest.started_at_ms);
            let Some(at) = armable(settled, limit.resets_at_ms, now()) else {
                receipt.error = Some(
                    if limit.resets_at_ms.is_some() {
                        "The reported reset time cannot be used to resume automatically."
                    } else {
                        "The provider did not report when this limit resets."
                    }
                    .into(),
                );
                return;
            };
            Some(at)
        } else {
            None
        };
        receipt.accepted = true;
        receipt.turn_id = Some(turn_id.into());
        if limit.auto_resume_at_ms == auto_resume_at_ms && limit.obstacle.is_none() {
            return;
        }
        let mut summary = session.summary.clone();
        summary.limit = Some(Box::new(SessionLimit {
            auto_resume_at_ms,
            obstacle: None,
            ..limit.as_ref().clone()
        }));
        changes.push(EntityUpdate::SessionChanged { session: summary });
    }

    /// Start the one continuation of a limited Turn: by the user's Resume, or by
    /// its wake when `ticket` names the current one.
    pub(super) fn claim_limit(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        target: (&str, &str),
        ticket: Option<&str>,
    ) -> Option<Effect> {
        let (session_id, turn_id) = target;
        let Some(session) = state.sessions.get(session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        let limited = session
            .summary
            .limit
            .as_ref()
            .filter(|limit| limit.turn_id == turn_id)
            .filter(|_| {
                session.detail.turns.last().is_some_and(|turn| {
                    turn.id == turn_id && turn.status == TurnStatus::Failed && turn.limit.is_some()
                })
            });
        let Some(limit) = limited else {
            receipt.error = Some("This turn is no longer stopped by a usage limit.".into());
            return None;
        };
        if let Some(ticket) = ticket {
            let scheduled = state
                .live(session_id)
                .and_then(|live| live.limit_wake.as_ref())
                .is_some_and(|wake| wake.ticket == ticket);
            if !scheduled || limit.auto_resume_at_ms.is_none() {
                receipt.error = Some("Automatic resume is no longer scheduled.".into());
                return None;
            }
            if limit.auto_resume_at_ms.is_some_and(|at| at > now()) {
                receipt.error = Some(NOT_DUE.into());
                return None;
            }
        }
        if session.summary.pending_requests > 0 || session.summary.pending_questions > 0 {
            receipt.error = Some("Answer the waiting request first.".into());
            return None;
        }
        // A limit before provider work left the original input owed.
        // Retry its exact input with the same child line in history.
        let attempt = session
            .summary
            .queue
            .entries
            .first()
            .filter(|entry| entry.delivery_turn_id.as_deref() == Some(turn_id));
        let prompt = match attempt {
            Some(entry) => match &entry.delegated_task_ids {
                Some(ids) => {
                    match super::delegated_tasks::start_delivery(state, &entry.id, ids, true) {
                        Ok((text, _)) => Some(text),
                        Err(error) => {
                            receipt.error = Some(error);
                            return None;
                        }
                    }
                }
                None => Some(entry.text.clone()),
            },
            None => None,
        };
        let effect = self.send_follow_up(
            state,
            receipt,
            changes,
            session_id.into(),
            prompt.unwrap_or_else(|| PROMPT.into()),
            None,
            Vec::new(),
            FollowUp::LimitContinuation { retry: attempt },
        )?;
        for change in changes.iter_mut() {
            if let EntityUpdate::SessionChanged { session } = change
                && attempt.is_some()
                && let Some(entry) = session.queue.entries.first_mut()
            {
                entry.delivery_turn_id.clone_from(&receipt.turn_id);
            }
            match change {
                EntityUpdate::TurnChanged { turn, .. } => {
                    turn.limit_continuation = Some(LimitContinuation {
                        turn_id: turn_id.into(),
                        automatic: ticket.is_some(),
                    });
                }
                // The user's Resume also releases what the limit held; a
                // continuation that starts by itself leaves it held.
                EntityUpdate::SessionChanged { session }
                    if ticket.is_none()
                        && session.queue.pause_reason.as_deref()
                            != Some(bytebite_code_queue::USER_PAUSE) =>
                {
                    session.queue.paused = false;
                    session.queue.pause_reason = None;
                }
                _ => {}
            }
        }
        Some(effect)
    }

    /// After an automatic claim was refused: keep the arm through shutdown,
    /// deletion, a provider update and a clock step, otherwise clear it and
    /// show why. A stale wake changes nothing.
    pub(super) fn finish_limit_claim(
        &self,
        state: &mut State,
        session_id: &str,
        receipt: &CommandReceipt,
        ticket: Option<&str>,
    ) {
        let Some(ticket) = ticket else {
            return;
        };
        let current = state
            .live(session_id)
            .and_then(|live| live.limit_wake.as_ref())
            .is_some_and(|wake| wake.ticket == ticket);
        if receipt.accepted || !current {
            return;
        }
        state.update_live(session_id, |live| live.limit_wake = None);
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        // The next run, or a deletion that fails, syncs the saved arm again.
        if state.closing || state.deleting_sessions.contains(session_id) {
            return;
        }
        if state.provider_is_updating(&session.summary.provider_instance) {
            // The update's end syncs every arm again, which wakes this one at once.
            return;
        }
        let error = receipt.error.as_deref();
        if error == Some(NOT_DUE) || error == Some(Obstacle::UpdatedDuringCheck.sentence().as_str())
        {
            // Wait for the reset again, or retry on the updated provider.
            self.sync_limit_wakes(state, [session_id]);
            return;
        }
        let Some(limit) = session.summary.limit.clone() else {
            return;
        };
        let mut summary = session.summary.clone();
        summary.limit = Some(Box::new(SessionLimit {
            auto_resume_at_ms: None,
            obstacle: receipt.error.clone(),
            ..*limit
        }));
        self.transition(
            state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            true,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_arms_only_after_settlement_and_within_a_day_of_now() {
        let settled = 1_000_000.0;
        assert_eq!(armable(settled, None, settled), None);
        assert_eq!(armable(settled, Some(settled), settled), None);
        assert_eq!(armable(settled, Some(settled - 1.0), settled), None);
        assert_eq!(
            armable(settled, Some(settled + 5.0), settled),
            Some(settled + 5.0)
        );
        let reset = settled + 5.0;
        assert_eq!(
            armable(settled, Some(reset), reset + MAX_OVERDUE_MS),
            Some(reset)
        );
        assert_eq!(
            armable(settled, Some(reset), reset + MAX_OVERDUE_MS + 1.0),
            None
        );
    }
}
