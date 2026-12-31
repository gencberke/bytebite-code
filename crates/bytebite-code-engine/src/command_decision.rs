//! What a command family decides under the engine lock: the outcome its receipt
//! names, what is committed with it, and what follows that commit.

use super::delegated_tasks::DelegatedTask;
use super::{Effect, Engine, State};
use bytebite_code_contracts::{ArchiveBlocker, EntityUpdate, IdleCompaction, SessionWorktree};

/// An accepted command.
#[derive(Default)]
pub(super) struct Decision {
    pub project_id: Option<String>,
    pub provider_profile_id: Option<String>,
    /// The Session the receipt names; `None` keeps the one the command names.
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub changes: Vec<EntityUpdate>,
    /// Delegated tasks the same transaction cancels or disposes.
    pub tasks: Vec<DelegatedTask>,
    pub effect: Option<Effect>,
    /// What a new Side chat's provider reads before its first message, saved
    /// with it until a provider thread holds it.
    pub opening: Option<String>,
    pub after: AfterCommit,
}

/// What follows the commit, in the order `Engine::after_commit` runs it.
#[derive(Default)]
pub(super) struct AfterCommit {
    /// The Session marked unread by hand.
    pub marked_unread: Option<String>,
    /// The Side chat this command closed.
    pub expire_side_chat: Option<String>,
    pub selection: Option<Option<String>>,
    /// The Session this command archived; one already archived is not named.
    pub archived: Option<String>,
    /// The children whose tasks were cancelled with that archive.
    pub stop_children: Vec<String>,
    /// The Session whose request to archive once its tasks end was dropped.
    pub archive_wait_cancelled: Option<String>,
    pub restored: bool,
    /// The Session new work was given to.
    pub new_work: Option<String>,
    /// The Session whose scheduled continuation this command ended.
    pub disarm_restart: Option<String>,
    pub cancel_title: Option<String>,
    pub cancel_admissions: Option<(String, QueuedAdmissions)>,
    /// The Session whose working Turn was stopped: the Stop reaches the tasks
    /// it delegated (GEN-69).
    pub stopped_parent: Option<String>,
    pub remove_worktree: Option<(String, SessionWorktree)>,
}

/// Which queued messages of a Session no longer start from the check they wait for.
pub(super) enum QueuedAdmissions {
    All,
    /// All of them, when the commit left the queue held.
    AllIfHeld,
    Entry(String),
}

/// A refused command.
pub(super) enum Refused {
    /// The receipt is saved, and the refusal settles what the command had claimed.
    Recorded {
        error: String,
        archive_blocker: Option<ArchiveBlocker>,
        /// What the refusal itself changed, such as a draft whose folder is gone.
        changes: Vec<EntityUpdate>,
    },
    /// Answered at once: nothing is saved and nothing else runs.
    AtOnce {
        error: String,
        session_id: Option<String>,
    },
}

impl Refused {
    pub(super) fn error(self) -> String {
        match self {
            Self::Recorded { error, .. } | Self::AtOnce { error, .. } => error,
        }
    }
}
impl From<String> for Refused {
    fn from(error: String) -> Self {
        Self::Recorded {
            error,
            archive_blocker: None,
            changes: vec![],
        }
    }
}
impl From<&str> for Refused {
    fn from(error: &str) -> Self {
        Self::from(error.to_owned())
    }
}

/// The settings whose change has a follow-up. More than one command changes
/// them, so they are compared around the commit instead of named by a command.
pub(super) struct FollowedSettings {
    idle_compaction: IdleCompaction,
    auto_continue: bool,
    update_checks: bool,
    output_days: Option<u32>,
    inactivity_archive_days: Option<u32>,
    archive_retention_days: Option<u32>,
}

impl State {
    pub(super) fn followed_settings(&self) -> FollowedSettings {
        FollowedSettings {
            idle_compaction: self.idle_compaction(),
            auto_continue: self.auto_continue(),
            update_checks: self.update_checks_enabled(),
            output_days: self.output_days(),
            inactivity_archive_days: self.inactivity_archive_days(),
            archive_retention_days: self.archive_retention_days(),
        }
    }
}

impl Engine {
    /// Run a committed command's follow-ups in the same hold of the lock.
    pub(super) fn after_commit(
        &self,
        state: &mut State,
        after: AfterCommit,
        before: &FollowedSettings,
    ) {
        if let Some(session_id) = &after.marked_unread
            && let Some(session) = state.sessions.get_mut(session_id)
        {
            session.unread_generation = session.unread_generation.wrapping_add(1);
        }
        if let Some(session) = after
            .expire_side_chat
            .as_ref()
            .and_then(|session_id| state.sessions.get(session_id))
        {
            self.expire_side_chat(&session.summary);
        }
        if let Some(selected) = after.selection {
            if selected != state.selected_session
                && let Some(id) = selected.as_deref()
            {
                state.search.opened(id);
            }
            state.selected_session = selected;
        }
        if state.idle_compaction() != before.idle_compaction {
            self.sync_all_compaction_wakes(state);
        }
        if state.auto_continue() != before.auto_continue {
            self.restart_setting_changed(state);
        }
        if state.update_checks_enabled() != before.update_checks {
            self.update_checks_changed(state);
        }
        if let Some(session_id) = &after.archived {
            // An archive fulfils a request to archive once the tasks end.
            state.archive_after_tasks.remove(session_id);
            for child in &after.stop_children {
                self.stop_child(state, child);
            }
            self.after_archive(state, session_id);
        }
        if let Some(session_id) = &after.archive_wait_cancelled {
            self.queue_owed_deliveries(state, session_id);
        }
        if state.output_days() != before.output_days {
            self.schedule_output_cleanup(state);
        }
        if state.inactivity_archive_days() != before.inactivity_archive_days
            || state.archive_retention_days() != before.archive_retention_days
            || after.restored
        {
            self.sweep_inactive(state);
        }
        if let Some(session_id) = &after.new_work {
            self.remove_restart(state, session_id);
            // New work in the Session ends a request to archive it.
            self.end_archive_request(state, session_id);
        }
        if let Some(session_id) = &after.disarm_restart {
            self.disarm_restart(state, session_id);
        }
        if let Some(session_id) = &after.cancel_title {
            state.cancel_title(session_id);
        }
        if let Some((session_id, which)) = &after.cancel_admissions {
            let (cancel, entry) = match which {
                QueuedAdmissions::All => (true, None),
                QueuedAdmissions::AllIfHeld => {
                    let session = state.sessions.get(session_id);
                    let held = session.is_some_and(|session| session.summary.queue.paused);
                    (held, None)
                }
                QueuedAdmissions::Entry(entry_id) => (true, Some(entry_id.as_str())),
            };
            if cancel {
                Self::cancel_queued_admissions(state, session_id, entry);
            }
        }
        // In the Stop's own hold of the lock, so no delegated descendant
        // starts or settles work in between.
        if let Some(parent) = &after.stopped_parent {
            self.stop_delegated_tasks(state, parent);
        }
        if let Some((session_id, binding)) = after.remove_worktree {
            self.remove_deleted_worktree(state, &session_id, binding);
        }
    }
}
