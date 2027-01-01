//! What a command family decides under the engine lock: the outcome its receipt
//! names, what is committed with it, and what follows that commit.

use super::admission::AdmissionPath;
use super::attachments::{self, ImageCopies, LoadAttachments};
use super::delegated_tasks::DelegatedTask;
use super::draft::DraftTarget;
use super::folder_reads::FolderReads;
use super::managed_workspace::ManagedWorkspace;
use super::organization::{ProjectChange, SessionChange};
use super::provider_profiles::ProfileChange;
use super::provider_setup::Setup;
use super::restart_continuation::Attempt;
use super::session_worktrees::ProvisionPlan;
use super::steering::{SteerInput, SteerTarget};
use super::{Effect, Engine, State, id, now};
use bytebite_code_contracts::{
    ArchiveBlocker, ArchiveReason, Command, CommandReceipt, CommandRefusal, EntityUpdate,
    IdleCompaction, SessionWorktree, SkillSelection,
};
use bytebite_code_provider::diagnostics::Operation;
use bytebite_code_queue::Command as QueueCommand;

/// What a decision is given besides the locked state.
pub(super) struct Given<'a> {
    pub reads: &'a FolderReads,
    pub images: &'a ImageCopies,
    /// The message's prepared attachments and resolved Skills.
    pub attachments: Option<LoadAttachments>,
    pub skills: Vec<SkillSelection>,
    /// The provider's version check has run: only then can a start commit.
    pub checked: bool,
    /// The timer an automatic continuation comes from; a user's has none.
    pub ticket: Option<&'a str>,
    /// A paired client owns its navigation independently of the host window.
    pub keep_selection: bool,
    pub managed_workspace: &'a mut Option<ManagedWorkspace>,
}

/// An accepted command.
#[derive(Default)]
pub(super) struct Decision {
    pub project_id: Option<String>,
    pub provider_profile_id: Option<String>,
    /// The Session the receipt names; `None` keeps the one the command names.
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub changes: Vec<EntityUpdate>,
    /// Nothing durable happened and a repeat is harmless, so no receipt is
    /// saved: it would cost a synced write and belong to no Session, which
    /// is what removes receipts.
    pub unsaved: bool,
    /// Delegated tasks the same transaction cancels or disposes.
    pub tasks: Vec<DelegatedTask>,
    pub effect: Option<Effect>,
    /// Where the work of a `Start` effect comes from, for its admission.
    pub start: Option<AdmissionPath>,
    /// What joins the queue if background work keeps a follow-up from starting.
    pub queue_instead: Option<QueueCommand>,
    /// A new worktree a first message or a retry waits for (GEN-74).
    pub worktree: Option<ProvisionPlan>,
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
    /// The draft's modes and effort were given to the Session it started.
    pub draft_reset: bool,
    /// The Session this command archived; one already archived is not named.
    pub archived: Option<String>,
    /// The children whose tasks were cancelled with that archive.
    pub stop_children: Vec<String>,
    /// The Session whose request to archive once its tasks end was dropped.
    pub archive_wait_cancelled: Option<String>,
    pub restored: bool,
    /// The continuation this command claimed, which a refusal settles too.
    pub claim: Option<Claim>,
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

/// A continuation of a Session's interrupted or limited Turn.
pub(super) enum Claim {
    Restart(String),
    Limit(String),
}

impl Claim {
    pub(super) fn of(command: &Command) -> Option<Self> {
        match command {
            Command::ContinueInterruptedTurn { session_id, .. } => {
                Some(Self::Restart(session_id.clone()))
            }
            Command::ResumeLimitedTurn { session_id, .. } => Some(Self::Limit(session_id.clone())),
            _ => None,
        }
    }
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
        refusal: Option<CommandRefusal>,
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
            refusal: None,
            archive_blocker: None,
            changes: vec![],
        }
    }
}
/// A refusal a caller acts on, with its sentence.
impl From<(Option<CommandRefusal>, &str)> for Refused {
    fn from((refusal, error): (Option<CommandRefusal>, &str)) -> Self {
        Self::Recorded {
            error: error.into(),
            refusal,
            archive_blocker: None,
            changes: vec![],
        }
    }
}
impl From<&str> for Refused {
    fn from(error: &str) -> Self {
        Self::from((None, error))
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
    /// The family that owns the command decides it. Nothing is committed here.
    pub(super) fn decide(
        &self,
        state: &mut State,
        command: Command,
        given: Given<'_>,
    ) -> Result<Decision, Refused> {
        let reads = given.reads;
        match command {
            Command::AddProject { folder, .. } => self.add_project(state, folder, false, reads),
            Command::PromoteFolder { folder, .. } => self.add_project(state, folder, true, reads),
            Command::RenameProject {
                project_id, name, ..
            } => self.change_project(state, project_id, ProjectChange::Rename(name)),
            Command::PinProject {
                project_id, pinned, ..
            } => self.change_project(state, project_id, ProjectChange::Pin(pinned)),
            Command::MoveProject {
                project_id,
                position,
                ..
            } => self.change_project(state, project_id, ProjectChange::Move(position)),
            Command::RemoveProject { project_id, .. } => self.remove_project(state, project_id),

            Command::OpenUsageLimits { .. } => self
                .refresh_usage_limits(state, None, Operation::LimitsOpen)
                .map(|decision| Decision {
                    unsaved: true,
                    ..decision
                }),
            Command::RefreshUsageLimits {
                provider_instance, ..
            } => self.refresh_usage_limits(state, provider_instance, Operation::LimitsManual),
            Command::WatchUsageLimits { watching, .. } => {
                self.watch_usage_limits(state, watching);
                Ok(Decision {
                    unsaved: true,
                    ..Default::default()
                })
            }
            Command::WatchResourceUsage { watching, .. } => {
                self.watch_resource_usage(state, watching);
                Ok(Decision {
                    unsaved: true,
                    ..Default::default()
                })
            }
            Command::RecheckProvider {
                provider_instance, ..
            } => self.recheck_provider(state, provider_instance, reads),
            Command::InstallProvider {
                provider_instance, ..
            } => self.accept_setup(state, provider_instance, Setup::Install, reads),
            Command::SignInProvider {
                provider_instance,
                email,
                ..
            } => self.accept_setup(state, provider_instance, Setup::SignIn(email), reads),
            Command::CancelProviderSignIn {
                provider_instance, ..
            } => Ok(self.cancel_setup(state, &provider_instance, false)),
            Command::CancelProviderInstall {
                provider_instance, ..
            } => Ok(self.cancel_setup(state, &provider_instance, true)),
            Command::RefreshProviderUpdates { .. } => Ok(Decision {
                effect: Some(Effect::RefreshProviderUpdates),
                ..Default::default()
            }),
            Command::UpdateProviders {
                provider_instance, ..
            } => self.accept_updates(state, provider_instance.as_deref()),
            Command::DismissProviderUpdate {
                provider_instance, ..
            } => self.accept_dismissal(state, provider_instance),
            Command::SetProviderUpdateChecks { enabled, .. } => {
                Ok(self.set_update_checks(state, enabled))
            }
            Command::AddProviderProfile { config, .. } => {
                self.change_provider_profile(state, ProfileChange::Add(config), reads)
            }
            Command::EditProviderProfile {
                profile_id,
                expected_revision,
                config,
                ..
            } => {
                let change = ProfileChange::Edit {
                    profile_id,
                    expected_revision,
                    config,
                };
                self.change_provider_profile(state, change, reads)
            }
            Command::RemoveProviderProfile {
                profile_id,
                expected_revision,
                ..
            } => {
                let change = ProfileChange::Remove {
                    profile_id,
                    expected_revision,
                };
                self.change_provider_profile(state, change, reads)
            }
            Command::RemoveProvider {
                provider_instance, ..
            } => self.remove_provider(state, provider_instance),
            Command::RestoreProvider {
                provider_instance, ..
            } => self.restore_provider(state, provider_instance),
            Command::SaveSetting { setting, .. } => state.save_setting(setting),
            Command::ClearSetting { key, .. } => state.clear_setting(key),

            Command::SelectProvider {
                provider_instance, ..
            } => self.select_provider(state, provider_instance, reads),
            Command::ConfigureSessionModel {
                session_id,
                expected_provider_instance,
                expected_catalog_revision,
                model_selection,
                ..
            } => self.configure_session_model(
                state,
                &session_id,
                &expected_provider_instance,
                &expected_catalog_revision,
                model_selection,
            ),
            Command::ConfigureWorkModes {
                session_id,
                modes,
                expected_provider_instance,
                expected_draft_revision,
                ..
            } => self.configure_work_modes(
                state,
                session_id,
                modes,
                &expected_provider_instance,
                expected_draft_revision.as_deref(),
            ),
            Command::ChooseDraftWorkspace {
                choice,
                expected_draft_revision,
                ..
            } => self.choose_draft_workspace(state, reads, choice, &expected_draft_revision),
            Command::Configure {
                workspace,
                model,
                effort,
                modes,
                provider_instance,
                project_id,
                ..
            } => {
                let target = DraftTarget {
                    workspace,
                    project_id,
                    provider_instance,
                    reads,
                };
                self.configure(state, target, model, effort, modes)
            }

            Command::RenameSession {
                session_id, title, ..
            } => self.change_session(state, session_id, SessionChange::Rename(title)),
            Command::PinSession {
                session_id, pinned, ..
            } => self.change_session(state, session_id, SessionChange::Pin(pinned)),
            Command::MarkSession {
                session_id, unread, ..
            } => self.change_session(state, session_id, SessionChange::Unread(unread)),
            Command::SelectSession { session_id, .. } => self.select_session(state, session_id),
            Command::DeleteSession {
                session_id,
                remove_worktree,
                ..
            } => self.delete_session(state, session_id, remove_worktree),
            Command::ArchiveSession { session_id, .. } => {
                self.archive_session(state, &session_id, ArchiveReason::Manual)
            }
            Command::ArchiveWithDelegatedTasks {
                session_id, tasks, ..
            } => self.archive_with_delegated_tasks(state, &session_id, tasks),
            Command::CancelArchiveWait { session_id, .. } => {
                self.cancel_archive_wait(state, &session_id)
            }
            Command::RestoreSession { session_id, .. } => self.restore_session(state, &session_id),
            Command::SetInactivityArchive { days, .. } => self.set_inactivity_archive(state, days),

            Command::QueueMessage {
                stopping_turn_id,
                session_id,
                text,
                model_selection,
                ..
            } => {
                let message = QueueCommand::Enqueue {
                    stopping_turn_id,
                    attachments: given
                        .attachments
                        .as_ref()
                        .and_then(LoadAttachments::summaries),
                    skills: given.skills,
                    entry_id: id(),
                    text,
                    selection: model_selection,
                    timestamp: now(),
                };
                self.queue_message(state, session_id, message)
            }
            Command::RemoveQueuedMessage {
                session_id,
                message_id,
                ..
            } => {
                let command = QueueCommand::Remove {
                    entry_id: message_id,
                    timestamp: now(),
                };
                self.decide_queue_command(state, session_id, command)
            }
            Command::EditQueuedMessage {
                session_id,
                message_id,
                text,
                attachment_ids,
                skills,
                ..
            } => {
                let attachments =
                    attachments::edited(state, &session_id, &message_id, &attachment_ids)?;
                let command = QueueCommand::Edit {
                    entry_id: message_id,
                    text,
                    attachments,
                    skills,
                    timestamp: now(),
                };
                self.decide_queue_command(state, session_id, command)
            }
            Command::PauseQueue { session_id, .. } => {
                self.decide_queue_command(state, session_id, QueueCommand::Pause)
            }
            Command::ResumeQueue { session_id, .. } => {
                self.decide_queue_command(state, session_id, QueueCommand::Resume)
            }
            Command::SteerTurn {
                command_id,
                session_id,
                expected_turn_id,
                expected_provider_instance,
                text,
                ..
            } => {
                let target = SteerTarget {
                    session_id,
                    turn_id: expected_turn_id,
                    provider_instance: expected_provider_instance,
                };
                let input = SteerInput::Draft(text, given.attachments, given.skills);
                self.steer(state, command_id, target, input)
            }
            Command::SteerQueuedMessage {
                command_id,
                session_id,
                expected_turn_id,
                expected_provider_instance,
                message_id,
            } => {
                let target = SteerTarget {
                    session_id,
                    turn_id: expected_turn_id,
                    provider_instance: expected_provider_instance,
                };
                let input = SteerInput::Queued(message_id, given.images);
                self.steer(state, command_id, target, input)
            }

            Command::StartSideChat {
                session_id, text, ..
            } => self.start_side_chat(state, &session_id, text, given.checked),
            Command::SetSideChatClosed {
                session_id, closed, ..
            } => state.set_side_chat_closed(&session_id, closed),
            Command::CreateFork {
                session_id,
                turn_id,
                ..
            } => state.create_fork(&session_id, turn_id.as_deref(), given.keep_selection),
            Command::CompactIdleSession {
                session_id,
                turn_id,
                ..
            } => {
                let target = (session_id.as_str(), turn_id.as_str());
                self.compact_idle_session(state, target, given.ticket, given.checked)
            }

            Command::AnswerRequest {
                session_id,
                request_id,
                option_id,
                ..
            } => self.answer(state, session_id, request_id, option_id),
            Command::AnswerQuestion {
                session_id,
                request_id,
                answers,
                ..
            } => self.answer_question(state, session_id, request_id, answers),
            Command::StopBackgroundTask {
                session_id,
                task_id,
                ..
            } => self.decide_background_stop(state, session_id, Some(&task_id)),
            Command::StopAllBackgroundTasks { session_id, .. } => {
                self.decide_background_stop(state, session_id, None)
            }
            Command::Interrupt {
                session_id,
                turn_id,
                ..
            } => self.interrupt(state, session_id, turn_id),

            Command::StartSession {
                text,
                expected_draft_revision,
                ..
            } => self.start_session(state, text, expected_draft_revision.as_deref(), given),
            Command::SendMessage {
                session_id, text, ..
            } => self.send_message(state, session_id, text, given),
            Command::SubmitAttachedMessage { .. } => {
                Err("Attached message was not prepared".into())
            }
            Command::ContinueInterruptedTurn {
                command_id,
                session_id,
                turn_id,
            } => {
                let attempt = Attempt {
                    command_id: &command_id,
                    session_id: &session_id,
                    turn_id: &turn_id,
                    ticket: given.ticket,
                    prepared: given.checked,
                };
                self.prepare_restart(state, attempt)
            }
            Command::CancelRestartContinuation {
                session_id,
                turn_id,
                ..
            } => self.cancel_restart(state, session_id, turn_id),
            Command::ResumeLimitedTurn {
                session_id,
                turn_id,
                ..
            } => self.claim_limit(state, (&session_id, &turn_id), given.ticket),
            Command::SetLimitAutoResume {
                session_id,
                turn_id,
                enabled,
                ..
            } => self.set_limit_auto_resume(state, (&session_id, &turn_id), enabled),
        }
    }

    /// Run a committed command's follow-ups in the same hold of the lock.
    pub(super) fn after_commit(
        &self,
        state: &mut State,
        after: AfterCommit,
        before: &FollowedSettings,
        receipt: &CommandReceipt,
        ticket: Option<&str>,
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
        if after.draft_reset {
            state.draft_modes.clear();
            state.draft_effort = state
                .draft
                .as_ref()
                .and_then(|draft| draft.selection.as_ref()?.effort.clone());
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
        match &after.claim {
            Some(Claim::Restart(session)) => self.finish_restart(state, session, receipt, ticket),
            Some(Claim::Limit(session)) => self.finish_limit_claim(state, session, receipt, ticket),
            None => {}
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
