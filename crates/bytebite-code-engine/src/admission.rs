//! Whether new work may start. A direct send, a restart continuation and the
//! head of the queue name the same obstacles with the same words; only what
//! each path does with an obstacle differs, and that is decided here.

use super::command_decision::{Decision, Refused};
use super::local_errors::{ErrorProvider, LocalError};
use super::{
    AdmissionFences, AdmissionResult, Effect, Engine, PreparedVersion, State, limit_recovery, now,
};
use bytebite_code_contracts::{EntityUpdate, TurnStatus};

/// Where new work comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AdmissionPath {
    /// A first message; its Session exists only once it is admitted.
    FirstMessage,
    /// A message sent directly to an existing Session.
    FollowUp,
    /// Continuing an interrupted Turn after a restart.
    RestartContinuation,
    /// The head of a Session's message queue.
    QueueHead,
    /// Continuing a Turn stopped by a usage limit (GEN-72); refused like a
    /// restart continuation.
    LimitContinuation,
    /// The app's own compaction of an idle Session (GEN-73); a refusal skips
    /// this idle spell.
    IdleCompaction,
    /// An agent's `start_session` (GEN-300), or the Turn an agent's
    /// `send_message` starts (GEN-301): refused like a first message, but
    /// with explicit settings, so the user's draft never fences it.
    AgentStart,
}

/// Something that keeps new work from starting now.
#[derive(Debug)]
pub(super) enum Obstacle {
    /// The provider kind is updating; carries the one updating refusal.
    ProviderUpdating(String),
    UpdatedDuringCheck,
    ProviderInstanceUnavailable,
    RecoveryFailed(String),
    SetupChanged,
    ProfileChanged,
    /// Direct paths only: the work mode the message was checked with changed.
    WorkModeChanged,
    /// Direct paths only: the model the message was checked with changed.
    ModelSelectionChanged,
    /// Direct paths only: the provider lost attachment support during the check.
    AttachmentsUnsupported,
    CheckCancelled,
    SavedTargetUnavailable(String),
    /// The version check could not run or finish.
    CheckUnavailable(String),
    /// The version check ran and failed.
    CheckFailed(String),
    /// The checked version is known to be broken or unsupported.
    Incompatible(String),
}

/// What a path does with an obstacle.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AdmissionVerdict {
    /// The queue head stays in place, unpaused, and starts on a later kick.
    Wait,
    /// The queue pauses with this reason and keeps its head until Resume.
    Pause(String),
    /// The direct command is refused with this error; nothing is created.
    Refuse(String),
    /// The follow-up is accepted as a failed Turn with this error, keeping
    /// the user's message, and no provider work starts.
    FailTurn(String),
}

/// What a direct send captured before the version check and builds now.
/// The queue head's entry fixes these, so it passes the default.
#[derive(Default)]
pub(super) struct DraftChanges {
    pub(super) work_modes: bool,
    pub(super) model_selection: bool,
    pub(super) attachments_unsupported: bool,
}

/// One version check, seen again under the lock once it has returned.
pub(super) struct CheckedStart<'a> {
    pub(super) path: AdmissionPath,
    pub(super) fences: &'a AdmissionFences,
    /// The instance the check ran against and the one the work now targets.
    pub(super) checked_instance: &'a str,
    pub(super) provider_instance: &'a str,
    pub(super) result: &'a AdmissionResult,
    pub(super) draft: DraftChanges,
}

impl Obstacle {
    /// The obstacle's sentence, the same on every path.
    pub(super) fn sentence(&self) -> String {
        match self {
            Self::ProviderUpdating(message)
            | Self::SavedTargetUnavailable(message)
            | Self::RecoveryFailed(message)
            | Self::Incompatible(message) => message.clone(),
            Self::UpdatedDuringCheck => {
                "The provider was updated while this message was preparing. Send again.".into()
            }
            Self::ProviderInstanceUnavailable => {
                "The original provider instance is unavailable".into()
            }
            Self::SetupChanged => "Provider setup changed while checking its version.".into(),
            Self::ProfileChanged => "Provider profile changed while checking its version.".into(),
            Self::WorkModeChanged => "Work mode changed while checking the provider.".into(),
            Self::ModelSelectionChanged => {
                "Model selection changed while checking the provider.".into()
            }
            Self::AttachmentsUnsupported => "This provider cannot send attachments.".into(),
            Self::CheckCancelled => "Provider version check cancelled".into(),
            Self::CheckUnavailable(error) | Self::CheckFailed(error) => {
                format!("Provider version check failed: {error}")
            }
        }
    }

    /// How every direct path refuses this obstacle: its sentence, plus the
    /// next step after a change during the check, since a direct send has no
    /// Resume. Obstacles found before the version check use this directly.
    pub(super) fn refusal(self) -> String {
        let sentence = self.sentence();
        match self {
            Self::SetupChanged
            | Self::ProfileChanged
            | Self::WorkModeChanged
            | Self::ModelSelectionChanged => format!("{sentence} Send the message again."),
            _ => sentence,
        }
    }
}

impl AdmissionPath {
    /// The one admission rule: what this path does with an obstacle.
    ///
    /// - The queue head waits, unpaused, while its provider updates (or the
    ///   update changed it, or its check was cancelled by Pause, removal or
    ///   shutdown); every other obstacle pauses it with the obstacle's sentence.
    /// - A direct path is refused with the same sentence. A change during the
    ///   check adds the next step, since the composer has no Resume.
    /// - A failed version check on an explicit follow-up keeps the message as
    ///   a failed Turn (as T3 Code does); a first message and a restart
    ///   continuation are refused instead.
    pub(super) fn decide(self, obstacle: Obstacle) -> AdmissionVerdict {
        match (self, obstacle) {
            (
                Self::QueueHead,
                Obstacle::ProviderUpdating(_)
                | Obstacle::UpdatedDuringCheck
                | Obstacle::CheckCancelled,
            ) => AdmissionVerdict::Wait,
            (Self::QueueHead, obstacle) => AdmissionVerdict::Pause(obstacle.sentence()),
            (Self::FollowUp, obstacle @ Obstacle::CheckFailed(_)) => {
                AdmissionVerdict::FailTurn(format!(
                    "{} This turn may exist only in ByteBite Code history.",
                    obstacle.sentence()
                ))
            }
            (_, obstacle) => AdmissionVerdict::Refuse(obstacle.refusal()),
        }
    }
}

impl State {
    /// The first obstacle once a version check has returned, in one order for
    /// every path. A direct path rebuilds its command first, so the updating
    /// gate and recovery state are already clear for it here.
    pub(super) fn obstacle_after_check(&self, start: &CheckedStart) -> Option<Obstacle> {
        let CheckedStart {
            path,
            fences,
            checked_instance,
            provider_instance,
            result,
            draft,
        } = start;
        if let Err(message) = self.admit_while_updating(provider_instance) {
            return Some(Obstacle::ProviderUpdating(message));
        }
        if fences.update_changed(self, provider_instance) {
            return Some(Obstacle::UpdatedDuringCheck);
        }
        if draft.work_modes {
            return Some(Obstacle::WorkModeChanged);
        }
        if draft.model_selection {
            return Some(Obstacle::ModelSelectionChanged);
        }
        if fences.binding_changed(self, provider_instance) {
            return Some(Obstacle::ProfileChanged);
        }
        // The draft's setup belongs to a first message, and to other work only
        // when it targets the draft's provider instance.
        if checked_instance != provider_instance
            || (*path != AdmissionPath::AgentStart
                && (*path == AdmissionPath::FirstMessage
                    || self
                        .draft
                        .as_ref()
                        .is_some_and(|draft| draft.provider_instance == *provider_instance))
                && fences.draft_changed(self))
        {
            return Some(Obstacle::SetupChanged);
        }
        if let Some(error) = &self.runtime_recovery_error {
            return Some(Obstacle::RecoveryFailed(error.to_string()));
        }
        if draft.attachments_unsupported {
            return Some(Obstacle::AttachmentsUnsupported);
        }
        match result {
            AdmissionResult::SavedTargetUnavailable(reason) => {
                Some(Obstacle::SavedTargetUnavailable(reason.clone()))
            }
            AdmissionResult::Cancelled => Some(Obstacle::CheckCancelled),
            AdmissionResult::Unavailable(error) => Some(Obstacle::CheckUnavailable(error.clone())),
            AdmissionResult::Completed(Err(error)) => Some(Obstacle::CheckFailed(error.clone())),
            AdmissionResult::Completed(Ok(Some(version))) => version
                .compatibility
                .refusal()
                .map(|message| Obstacle::Incompatible(message.into())),
            AdmissionResult::Completed(Ok(None)) => None,
        }
    }
}

impl Engine {
    /// Decide an obstacle for a path, recording a failed version check in the
    /// local error log whichever path met it.
    pub(super) fn decide_admission(
        &self,
        path: AdmissionPath,
        obstacle: Obstacle,
        provider: &str,
    ) -> AdmissionVerdict {
        if matches!(
            obstacle,
            Obstacle::CheckUnavailable(_) | Obstacle::CheckFailed(_)
        ) {
            self.record_local_error(LocalError::ProviderAdmission(ErrorProvider::from_name(
                provider,
            )));
        }
        path.decide(obstacle)
    }
    /// Hold a decided start against its finished version check: it starts, is
    /// refused, is kept as a failed Turn, or joins the queue behind background
    /// work that pins a runtime it cannot reuse.
    pub(super) fn admit_checked(
        &self,
        state: &State,
        mut decision: Decision,
        checked: &PreparedVersion,
        attachments: bool,
    ) -> Result<Decision, Refused> {
        let (
            Some(path),
            Some(Effect::Start {
                session_id,
                turn_id,
                launch,
                request,
            }),
        ) = (decision.start, &decision.effect)
        else {
            return Ok(decision);
        };
        let obstacle = (path != AdmissionPath::FirstMessage
            && launch.workspace != checked.workspace)
            .then(|| {
                Obstacle::SavedTargetUnavailable(format!(
                    "The session workspace no longer exists or has changed: {}",
                    launch.workspace.display()
                ))
            })
            .or_else(|| {
                state.obstacle_after_check(&CheckedStart {
                    path,
                    fences: &checked.fences,
                    checked_instance: &checked.provider_instance,
                    provider_instance: &launch.provider_instance,
                    result: &checked.result,
                    draft: DraftChanges {
                        work_modes: checked.work_modes != request.work_modes,
                        model_selection: checked.model_selection.as_ref()
                            != Some(&request.model_selection),
                        attachments_unsupported: (attachments || !request.attachments.is_empty())
                            && !checked.provider.descriptor().capabilities.attachments,
                    },
                })
            });
        match obstacle.map(|obstacle| {
            self.decide_admission(path, obstacle, &request.model_selection.provider)
        }) {
            None => {}
            Some(AdmissionVerdict::Refuse(error) | AdmissionVerdict::Pause(error)) => {
                return Err(error.into());
            }
            // Accepted as a failed Turn: the message stays, no provider work starts.
            Some(AdmissionVerdict::FailTurn(error)) => {
                state.fail_start(&mut decision.changes, session_id, turn_id, &error);
                decision.effect = None;
                return Ok(decision);
            }
            Some(AdmissionVerdict::Wait) => {
                return Err("The provider is not ready. Send the message again.".into());
            }
        }
        if !matches!(
            path,
            AdmissionPath::FollowUp | AdmissionPath::LimitContinuation
        ) || !self.must_wait_for_background(state, session_id, launch, checked)
        {
            return Ok(decision);
        }
        // Preserve the runtime that still owns live tasks or their final output.
        // Both manual and automatic claims go through the normal refusal path.
        let Some(message) = decision.queue_instead.take() else {
            return Err(limit_recovery::BACKGROUND_WAIT.into());
        };
        if state.is_side_chat(session_id) {
            return Err(Refused::AtOnce {
                error: "Wait for background work or stop it before sending.".into(),
                session_id: None,
            });
        }
        let session_id = session_id.clone();
        let mut queued = self.queue_message(state, session_id.clone(), message)?;
        queued.effect = Some(Effect::HoldQueueForTasks { session_id });
        Ok(queued)
    }
}

impl State {
    /// Turn a decided follow-up, which always carries its Turn and its Session,
    /// into one that failed before its provider ran.
    fn fail_start(
        &self,
        changes: &mut [EntityUpdate],
        session_id: &str,
        turn_id: &str,
        error: &str,
    ) {
        let timestamp = now();
        for change in changes {
            match change {
                EntityUpdate::TurnChanged { turn, .. } if turn.id == turn_id => {
                    turn.status = TurnStatus::Failed;
                    turn.error = Some(error.into());
                    turn.settled_at_ms = Some(timestamp);
                }
                EntityUpdate::SessionChanged { session } if session.id == session_id => {
                    session.latest_turn_status = TurnStatus::Failed;
                    session.last_activity_at_ms = timestamp;
                    session.queue = bytebite_code_queue::hold_waiting(
                        &session.queue,
                        "The previous turn did not complete normally",
                    );
                    session.unread |= self.selected_session.as_deref() != Some(session_id);
                }
                _ => {}
            }
        }
    }
}
