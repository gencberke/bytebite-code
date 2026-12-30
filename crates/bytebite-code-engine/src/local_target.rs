//! The local composer observes a Session before the engine admits its command.
//! Stop names a Turn on a runtime. A message also depends on launch choices
//! and on the queue that determined how it should be delivered.
use super::State;
use bytebite_code_contracts::{
    Command, ProviderCheck, ProviderCheckFailure, ProviderProfile, ProviderUpdateState,
    ProviderUpdates, SessionSummary, TurnOverview, TurnStatus,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocalTarget {
    epoch: String,
    action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Action {
    Stop,
    ReceiptOnly,
    ProviderUpdates {
        instance: Option<String>,
        revision: [u8; 32],
    },
    RemoveProvider {
        instance: String,
        reviewed: std::collections::BTreeSet<String>,
    },
    SignIn {
        instance: String,
        revision: Option<String>,
        failure: Option<ProviderCheckFailure>,
        retry: bool,
    },
    Retention {
        key: String,
        previous: Option<u32>,
    },
    Archive {
        session: String,
        observed: u32,
    },
    ArchiveDelegated {
        session: String,
        reviewed: std::collections::BTreeSet<String>,
    },
    CancelArchiveWait {
        session: String,
        observed: u32,
    },
    RestoreArchive {
        session: String,
        observed: u32,
    },
    UndoArchive {
        session: String,
        archived: u32,
    },
    Queue {
        revision: [u8; 32],
    },
    Message {
        status: TurnStatus,
        paused: bool,
        revision: [u8; 32],
    },
}

impl LocalTarget {
    /// A saved local delivery predating target tracking may only recover
    /// a durable receipt. It must never start work on the current Turn.
    pub fn receipt_only() -> Self {
        Self {
            epoch: String::new(),
            action: Action::ReceiptOnly,
        }
    }

    /// A queued dismissal must leave a newer failure visible. Updating
    /// every available CLI must not pick up offers added after the click.
    pub fn provider_updates(
        epoch: &str,
        updates: &ProviderUpdates,
        instance: Option<&str>,
    ) -> Option<Self> {
        let mut selected: Vec<_> = updates
            .entries
            .iter()
            .filter(|entry| match instance {
                Some(id) => entry.provider_instance == id,
                None => {
                    entry.state == ProviderUpdateState::Available && entry.manual_command.is_none()
                }
            })
            .collect();
        if selected.is_empty() {
            return None;
        }
        selected.sort_unstable_by_key(|entry| &entry.provider_instance);
        Some(Self {
            epoch: epoch.into(),
            action: Action::ProviderUpdates {
                instance: instance.map(str::to_owned),
                revision: digest(selected)?,
            },
        })
    }

    /// A pending first send can establish a Session after the user has
    /// reviewed removal. A count alone cannot detect a different Session.
    pub fn remove_provider(
        epoch: &str,
        instance: &str,
        reviewed: std::collections::BTreeSet<String>,
    ) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::RemoveProvider {
                instance: instance.into(),
                reviewed,
            },
        }
    }

    /// A label or executable edit can preserve an instance. A background
    /// check can also finish while a browser request is still queued.
    pub fn sign_in(epoch: &str, check: &ProviderCheck, profile: Option<&ProviderProfile>) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::SignIn {
                instance: check.provider_instance.clone(),
                revision: profile.map(|p| p.revision.clone()),
                failure: check.failure.clone(),
                retry: check.sign_in.is_some(),
            },
        }
    }

    /// A longer period only relaxes an existing policy. When that policy
    /// was turned off meanwhile, enabling it requires a new review.
    pub fn retention(epoch: &str, key: &str, previous: Option<u32>) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::Retention {
                key: key.into(),
                previous,
            },
        }
    }

    /// A second writer must not turn a no-op archive into our Undo offer.
    pub fn archive(epoch: &str, session: &str, observed: u32) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::Archive {
                session: session.into(),
                observed,
            },
        }
    }

    /// A follow-up can replace a task without changing the title, child
    /// Session or number of running tasks shown in an open archive dialog.
    pub fn archive_delegated(
        epoch: &str,
        session: &str,
        reviewed: &[bytebite_code_contracts::RunningDelegatedTask],
    ) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::ArchiveDelegated {
                session: session.into(),
                reviewed: reviewed.iter().map(|task| task.task_id.clone()).collect(),
            },
        }
    }

    pub fn cancel_archive_wait(epoch: &str, session: &str, observed: u32) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::CancelArchiveWait {
                session: session.into(),
                observed,
            },
        }
    }

    pub(super) fn restore_archive(epoch: &str, session: &str, observed: u32) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::RestoreArchive {
                session: session.into(),
                observed,
            },
        }
    }

    pub fn undo_archive(epoch: &str, session: &str, archived: u32) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::UndoArchive {
                session: session.into(),
                archived,
            },
        }
    }

    pub fn stop(epoch: &str) -> Self {
        Self {
            epoch: epoch.into(),
            action: Action::Stop,
        }
    }

    /// Bind queue controls to the complete queue shown by the client.
    /// Editing an entry preserves its id, and Resume can run more than one.
    pub fn queue(epoch: &str, row: &SessionSummary) -> Option<Self> {
        if row.archive.is_some() || (!row.queue.paused && row.queue.entries.is_empty()) {
            return None;
        }
        Some(Self {
            epoch: epoch.into(),
            action: Action::Queue {
                revision: digest((&row.id, &row.provider_instance, &row.queue))?,
            },
        })
    }

    pub fn message(
        epoch: &str,
        row: &SessionSummary,
        latest: Option<&TurnOverview>,
    ) -> Option<Self> {
        if row.archive.is_some() || row.side_chat_expires_at_ms.is_some() {
            return None;
        }
        let turn_id = match latest {
            Some(turn) if turn.session_id == row.id && turn.status == row.latest_turn_status => {
                Some(turn.id.as_str())
            }
            None if row.fork.is_some()
                && row.latest_turn_started_at_ms.is_none()
                && row.latest_turn_status == TurnStatus::Completed =>
            {
                None
            }
            _ => return None,
        };
        Some(Self {
            epoch: epoch.into(),
            action: Action::Message {
                status: row.latest_turn_status,
                paused: row.queue.paused,
                revision: revision(row, turn_id, row.queue.paused)?,
            },
        })
    }

    pub(super) fn current(&self, state: &State, command: &Command) -> bool {
        if state.closing || state.epoch != self.epoch {
            return false;
        }
        if let Action::ProviderUpdates { instance, .. } = &self.action {
            let selected = match command {
                Command::DismissProviderUpdate {
                    provider_instance, ..
                } => Some(provider_instance.as_str()),
                Command::UpdateProviders {
                    provider_instance, ..
                } => provider_instance.as_deref(),
                _ => return false,
            };
            return selected == instance.as_deref()
                && Self::provider_updates(&state.epoch, &state.provider_updates(), selected)
                    .as_ref()
                    == Some(self);
        }
        if let Action::RemoveProvider { instance, reviewed } = &self.action {
            let binding = match command {
                Command::RemoveProvider {
                    provider_instance, ..
                } => Some(provider_instance),
                Command::RemoveProviderProfile { profile_id, .. } => state
                    .providers
                    .active_profiles
                    .iter()
                    .find(|p| &p.id == profile_id)
                    .map(|p| &p.provider_instance),
                _ => None,
            };
            // Archived Sessions are covered by the separate account warning.
            // A listed Session leaving the list does not widen the review.
            return binding == Some(instance)
                && state.sessions.values().all(|row| {
                    let session = &row.summary;
                    &session.provider_instance != instance
                        || session.archive.is_some()
                        || session.side_chat_parent_id.is_some()
                        || reviewed.contains(&session.id)
                });
        }
        if let Action::SignIn {
            instance,
            revision,
            failure,
            retry,
        } = &self.action
        {
            let Command::SignInProvider {
                provider_instance, ..
            } = command
            else {
                return false;
            };
            let Some(check) = state.provider_checks.get(instance) else {
                return false;
            };
            return provider_instance == instance
                && !check.checking
                && !check.sign_in.as_ref().is_some_and(|s| s.running)
                && !check.install.as_ref().is_some_and(|i| i.running)
                && check.failure == *failure
                && check.sign_in.is_some() == *retry
                && state
                    .providers
                    .active_profiles
                    .iter()
                    .find(|p| &p.provider_instance == instance)
                    .map(|p| &p.revision)
                    == revision.as_ref();
        }
        if let Action::Retention { key, previous } = &self.action {
            let Command::SaveSetting { setting, .. } = command else {
                return false;
            };
            if setting.key != *key {
                return false;
            }
            let period = match key.as_str() {
                bytebite_code_contracts::ARCHIVE_RETENTION_SETTING_KEY => {
                    super::session_archive::retention_days
                }
                super::history_output_retention::KEY => super::history_output_retention::period,
                _ => return false,
            };
            return state.settings.get(key).and_then(|s| period(&s.value)) == *previous;
        }
        let Some(session) = command.session_id().and_then(|id| state.sessions.get(id)) else {
            return false;
        };
        let row = &session.summary;
        if row.side_chat_expires_at_ms.is_some() {
            return false;
        }
        // A Session can emit several SessionArchived notifications while
        // still archived. Only an actual transition changes the generation.
        match (&self.action, command) {
            (
                Action::ArchiveDelegated {
                    session: id,
                    reviewed,
                },
                Command::ArchiveWithDelegatedTasks { .. },
            ) => {
                return *id == row.id
                    && row.archive.is_none()
                    && !reviewed.is_empty()
                    && state.running_tasks.matches_review(id, reviewed);
            }
            (
                Action::CancelArchiveWait {
                    session: id,
                    observed,
                },
                Command::CancelArchiveWait { .. },
            ) => {
                return *id == row.id
                    && row.archive.is_none()
                    && session.archive_wait_sequence <= *observed
                    && row.archive_wait.as_ref().is_some_and(|request| {
                        request.state == bytebite_code_contracts::ArchiveWaitState::Waiting
                    })
                    && *observed <= state.sequence;
            }
            (
                Action::Archive {
                    session: id,
                    observed,
                },
                Command::ArchiveSession { .. },
            ) => {
                return *id == row.id
                    && row.archive.is_none()
                    && session.archive_sequence <= *observed
                    && *observed <= state.sequence;
            }
            (
                Action::RestoreArchive {
                    session: id,
                    observed,
                },
                Command::RestoreSession { .. },
            ) => {
                // Entries loaded at startup have revision zero. The epoch
                // keeps that initial observation local to this engine.
                return *id == row.id
                    && row.archive.is_some()
                    && session.archive_sequence <= *observed
                    && *observed <= state.sequence;
            }
            (
                Action::UndoArchive {
                    session: id,
                    archived,
                },
                Command::RestoreSession { .. },
            ) => {
                return *id == row.id
                    && row.archive.is_some()
                    && *archived != 0
                    && session.archive_sequence == *archived;
            }
            _ if row.archive.is_some() => return false,
            _ => {}
        }
        let latest = session.detail.turns.last();
        let turn_id = latest.map(|turn| turn.id.as_str());
        let status = row.latest_turn_status;
        if latest.is_some_and(|turn| turn.status != status || turn.session_id != row.id) {
            return false;
        }
        match (&self.action, command) {
            (
                Action::Stop,
                Command::Interrupt {
                    turn_id: expected, ..
                },
            ) => {
                turn_id == Some(expected.as_str())
                    && (status.is_active() || (!row.queue.paused && !row.queue.entries.is_empty()))
            }
            (
                Action::Queue { .. },
                Command::SteerQueuedMessage { .. }
                | Command::EditQueuedMessage { .. }
                | Command::RemoveQueuedMessage { .. }
                | Command::ResumeQueue { .. }
                | Command::PauseQueue { .. }
                | Command::StopAllBackgroundTasks { .. },
            ) => Self::queue(&state.epoch, row).as_ref() == Some(self),
            (
                Action::Message {
                    status: observed,
                    paused,
                    revision: expected,
                },
                Command::SendMessage { .. }
                | Command::QueueMessage { .. }
                | Command::SteerTurn { .. },
            ) => {
                // A slash command can be queued before the normal steering
                // checks run. Its explicit target is still binding.
                if let Command::SteerTurn {
                    expected_turn_id,
                    expected_provider_instance,
                    ..
                } = command
                    && (Some(expected_turn_id.as_str()) != turn_id
                        || *expected_provider_instance != row.provider_instance)
                {
                    return false;
                }
                // Queue may be stamped as soon as Stop is clicked. Even if
                // completion wins, keep that hold for the same Turn. Only
                // tolerate the pause caused by Stop, never a changed entry.
                let stamped = observed.is_active()
                    && matches!(command,
                    Command::QueueMessage { stopping_turn_id: Some(stop), .. }
                        if Some(stop.as_str()) == turn_id);
                let held_by_stop = stamped
                    && !paused
                    && row.queue.paused
                    && row.queue.pause_reason.as_deref() == Some(bytebite_code_queue::USER_STOP);
                (*observed == status || stamped)
                    && (*paused == row.queue.paused || held_by_stop)
                    && revision(row, turn_id, *paused).as_ref() == Some(expected)
            }
            _ => false,
        }
    }
}

fn revision(row: &SessionSummary, turn_id: Option<&str>, paused: bool) -> Option<[u8; 32]> {
    digest((
        &row.id,
        turn_id,
        &row.provider_instance,
        (&row.workspace, &row.project_id, &row.worktree),
        &row.side_chat_parent_id,
        &row.latest_model_selection,
        &row.next_model_selection,
        &row.next_work_modes,
        &row.queue.entries,
        paused.then_some(&row.queue.pause_reason),
    ))
}

// Stream the contents without copying queued messages into the target or
// allocating a second buffer for their serialized form.
fn digest(value: impl Serialize) -> Option<[u8; 32]> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, &value).ok()?;
    Some(hash.finalize().into())
}
