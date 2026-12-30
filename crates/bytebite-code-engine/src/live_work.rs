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
                ) || session.remote_workspace_busy()
                    || summary.pending_requests > 0
                    || summary.pending_questions > 0
                    // A held queue waits for an explicit Resume; any other queue starts next.
                    || (!summary.queue.paused && !summary.queue.entries.is_empty())
                    || self.has_background_tasks(id)
            })
    }
}

impl Engine {
    /// Compare the saved choice under the same lock as closing admission.
    /// An absent setting is distinct from either explicit channel.
    pub fn reserve_idle_restart(&self, channel: Option<&str>) -> bool {
        self.reserve_idle(
            |state| match state.settings.get("bytebite.appUpdateChannel") {
                Some(setting) => channel.is_some() && setting.value.as_str() == channel,
                None => channel.is_none(),
            },
        )
    }

    /// Atomically stop new admissions only when an unattended restart cannot
    /// interrupt work. A refused restart leaves the running engine untouched.
    pub fn reserve_idle_shutdown(&self) -> bool {
        self.reserve_idle(|_| true)
    }

    fn reserve_idle(&self, current: impl FnOnce(&State) -> bool) -> bool {
        let Ok(mut state) = self.0.state.lock() else {
            return false;
        };
        if state.closing
            || !current(&state)
            || Self::storage_failed(&state)
            || state.has_live_work()
            || !state.worktree_launches.is_empty()
            || !state.server_sign_ins.is_empty()
            || !state.branch_switches.is_empty()
            || !state.removing_worktrees.is_empty()
            || state.provider_checks.values().any(|check| {
                check
                    .install
                    .as_ref()
                    .is_some_and(|install| install.running)
                    || check
                        .sign_in
                        .as_ref()
                        .is_some_and(|sign_in| sign_in.running)
            })
            || state.maintenance.jobs.iter().any(|job| !*job.borrow())
        {
            return false;
        }
        state.closing = true;
        self.0.agent_credentials.close();
        true
    }

    /// Called after a clean shutdown, immediately before replacing this process.
    /// LaunchServices may start the new instance before the old one exits.
    pub fn release_history_for_restart(&self) -> bool {
        let Ok(mut state) = self.0.state.lock() else {
            return false;
        };
        if !state.closing || Self::storage_failed(&state) {
            return false;
        }
        state.store.take();
        true
    }

    /// A working Turn, pending Request, running background task, queue about
    /// to start, open remote terminal or file transfer. Completed history
    /// and idle runtimes are not live work.
    pub fn has_live_work(&self) -> bool {
        self.0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .has_live_work()
    }
}
