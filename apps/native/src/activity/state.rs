use std::collections::{HashMap, HashSet};

use bytebite_code_contracts::{
    CompactionTrigger, PROFILE_RETIRED_REASON, PROVIDER_REMOVED_REASON, SessionSummary, Snapshot,
    TurnStatus,
};

/// A Session's sidebar state, as `screens/session-list-mapping.ts` derives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Working,
    #[allow(dead_code)]
    Background,
    NeedsApproval,
    NeedsAnswer,
    Paused,
    Done,
    Failed,
    Limited,
    Error,
    Idle,
}

/// How long a read Session keeps its Done or Failed mark.
pub(crate) const READ_MARK_MS: f64 = 30_000.0;

/// When a read Session's news mark fades: 30 seconds after it was read or
/// finished, whichever came later.
pub fn mark_expires_at(last_activity_at_ms: f64, read_at_ms: Option<f64>) -> f64 {
    last_activity_at_ms.max(read_at_ms.unwrap_or(0.0)) + READ_MARK_MS
}

/// One computer's observed reads, owned by its snapshot stream. A first
/// snapshot never implies a read. Only a transition starts the grace period.
#[derive(Default)]
pub struct ReadTimes(HashMap<String, i64>);

impl ReadTimes {
    pub(crate) fn changed(&mut self, old: &SessionSummary, next: &SessionSummary, now: i64) {
        if next.unread {
            self.forget(&next.id);
        } else if old.unread {
            // Prune before growing, not once per row in a burst.
            if self.0.len() == self.0.capacity() {
                self.0
                    .retain(|_, at| at.saturating_add(READ_MARK_MS as i64) > now);
            }
            self.0.insert(next.id.clone(), now);
        }
    }

    pub(crate) fn forget(&mut self, id: &str) {
        self.0.remove(id);
    }

    pub(crate) fn retain_live(&mut self, now: i64) -> bool {
        self.0
            .retain(|_, at| at.saturating_add(READ_MARK_MS as i64) > now);
        !self.0.is_empty()
    }

    pub(crate) fn take_live(&mut self, now: i64) -> Option<Self> {
        self.retain_live(now).then(|| std::mem::take(self))
    }

    /// A handoff can outlive the incoming snapshot request. Restore only
    /// still-read rows, without carrying a copy of the old overview.
    pub(crate) fn restore(self, next: &Snapshot, now: i64) -> Self {
        let mut restored = Self::default();
        for row in &next.sessions {
            if !row.unread
                && let Some(&at) = self.0.get(&row.id)
                && at.saturating_add(READ_MARK_MS as i64) > now
            {
                restored.0.insert(row.id.clone(), at);
            }
        }
        restored
    }

    pub fn reconcile(&mut self, old: &Snapshot, next: &Snapshot, now: i64) {
        let previous = std::mem::take(&mut self.0);
        if old.epoch != next.epoch {
            return;
        }
        let unread: HashSet<_> = old
            .sessions
            .iter()
            .filter(|s| s.unread)
            .map(|s| &s.id)
            .collect();
        for session in next.sessions.iter().filter(|s| !s.unread) {
            if unread.contains(&session.id) {
                self.0.insert(session.id.clone(), now);
            } else if let Some(&at) = previous.get(&session.id)
                && at.saturating_add(READ_MARK_MS as i64) > now
            {
                self.0.insert(session.id.clone(), at);
            }
        }
    }

    pub fn expiry(&self, session: &SessionSummary, state: SessionState) -> Option<i64> {
        if session.unread || !matches!(state, SessionState::Done | SessionState::Failed) {
            return None;
        }
        let read = self.0.get(&session.id).map(|&ms| ms as f64);
        Some(mark_expires_at(session.last_activity_at_ms, read).ceil() as i64)
    }
}

/// The Turn status the shell shows: an automatic compaction stays silent
/// unless it failed.
pub(crate) fn shell_turn_status(session: &SessionSummary) -> TurnStatus {
    if session
        .latest_turn_compaction
        .is_some_and(CompactionTrigger::is_automatic)
        && session.latest_turn_status != TurnStatus::Failed
    {
        TurnStatus::Completed
    } else {
        session.latest_turn_status
    }
}

/// The state a Session's rows, cards and tabs show, most pressing first.
///
/// `has_background_task` is the snapshot's `background_task_sessions` list.
/// The engine snapshot names Sessions with live tasks without their kinds;
/// like the client's initial snapshot map, it is treated as a running agent
/// (Working) until a roster supplies the task kinds.
pub fn session_state(session: &SessionSummary, has_background_task: bool) -> SessionState {
    if session.pending_requests > 0 {
        return if session.pending_requests > session.pending_questions {
            SessionState::NeedsApproval
        } else {
            SessionState::NeedsAnswer
        };
    }
    if let Some(children) = &session.child_requests {
        if !children.is_empty() {
            return if children
                .iter()
                .any(|child| child.requests > child.questions)
            {
                SessionState::NeedsApproval
            } else {
                SessionState::NeedsAnswer
            };
        }
    }
    let status = shell_turn_status(session);
    if matches!(status, TurnStatus::Working | TurnStatus::Stopping) {
        return SessionState::Working;
    }
    if status == TurnStatus::Failed && session.limit.is_some() {
        return SessionState::Limited;
    }
    if status == TurnStatus::Failed && session.unread {
        return SessionState::Failed;
    }
    if session.queue.paused && !session.queue.entries.is_empty() {
        return SessionState::Paused;
    }
    if status == TurnStatus::Failed {
        return SessionState::Failed;
    }
    if has_background_task
        || session
            .running_delegated_tasks
            .is_some_and(|tasks| tasks > 0)
    {
        return SessionState::Working;
    }
    if let Some(unavailable) = session.continuation_unavailable_reason.as_deref() {
        if unavailable != PROVIDER_REMOVED_REASON && unavailable != PROFILE_RETIRED_REASON {
            return SessionState::Error;
        }
    }
    if status == TurnStatus::Completed {
        SessionState::Done
    } else {
        SessionState::Idle
    }
}

/// How urgently a state needs the user, lowest first (GEN-245): errors and
/// limited or unread failed Turns, then approval Requests, questions and held
/// queues.
pub(crate) fn needs_you_rank(state: SessionState) -> Option<i32> {
    match state {
        SessionState::Error | SessionState::Failed | SessionState::Limited => Some(0),
        SessionState::NeedsApproval => Some(1),
        SessionState::NeedsAnswer => Some(2),
        SessionState::Paused => Some(3),
        _ => None,
    }
}

/// Running work, including agents that outlive their Turn.
pub(crate) fn is_working_state(state: SessionState) -> bool {
    matches!(state, SessionState::Working | SessionState::Background)
}
