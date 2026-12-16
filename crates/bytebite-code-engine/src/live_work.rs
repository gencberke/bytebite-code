//! Whether stopping the engine now would interrupt work the user started
//! (window-close-and-quit spec). The host asks before a window close that
//! would shut the engine down.
use super::{Engine, State};
use bytebite_code_contracts::TurnStatus;

impl State {
    fn has_live_work(&self) -> bool {
        // A first message still being admitted has no Session yet.
        !self.admissions.is_empty()
            || self.sessions.iter().any(|(id, session)| {
                let summary = &session.summary;
                matches!(
                    summary.latest_turn_status,
                    TurnStatus::Working | TurnStatus::Stopping
                ) || summary.pending_requests > 0
                    || summary.pending_questions > 0
                    // A held queue waits for an explicit Resume; any other queue starts next.
                    || (!summary.queue.paused && !summary.queue.entries.is_empty())
                    || self.has_background_tasks(id)
            })
    }
}

impl Engine {
    /// A working Turn, a pending Request, a running background task or a
    /// queue about to start. Completed history and idle runtimes are not live work.
    pub fn has_live_work(&self) -> bool {
        self.0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .has_live_work()
    }
}
