//! `send_message` (GEN-301): an agent's message to any Session, its own
//! included. The target's provider receives the literal text as it would
//! the user's; the app records which Session sent it on the Item or queued
//! entry. How the message goes in (steered, a started Turn or queued), the
//! permission ceiling and the commit with its receipt share one hold of the
//! engine lock, so messages to one Session commit in one order and each
//! appears once. A started Turn first makes the version check the user's
//! Send makes, off the lock, and is decided again once it returns. An
//! agent's message never releases a held queue. A Turn the owning parent's
//! agent starts on its own child whose task has settled is a new delegated
//! task on that child Session (GEN-69).
use super::admission::{AdmissionPath, CheckedStart, Obstacle};
use super::agent_calls::{
    caller_interaction, caller_level, caller_not_active, endpoint_error, invalid, permission_level,
    session_not_found, wider, working_turn,
};
use super::agent_credentials::{AcceptedCredential, CallerScope, TokenHash};
use super::agent_delegate::{Delegation, delegated_parts};
use super::agent_session_start::{caller_request_id, provider_unavailable};
use super::continuation::FollowUp;
use super::delegated_tasks::{self, DelegatedTask};
use super::delivery_push::from_child;
use super::history_store::{AgentRecords, AgentRequestRecord};
use super::steering::{SteerInput, SteerTarget, notice_status};
use super::{
    AdmissionFences, AdmissionResult, Effect, Engine, PreparedVersion, State, StoreRuntimeRegistry,
    history_canonical, id, now,
};
use bytebite_code_contracts::agent_calls::{
    AGENT_MESSAGE_CHARACTERS, AGENT_WAIT_MAX_SECONDS, AgentAdmissionReason, AgentCall,
    AgentCallError, AgentCallFailure, AgentDelivery, AgentErrorCode, AgentSend, AgentSendMode,
    AgentStart, SendMessageCall,
};
use bytebite_code_contracts::{
    CommandReceipt, EngineEvent, EngineUpdate, EntityUpdate, InteractionMode, SteerStatus,
    TurnStatus, WorkModes,
};
use bytebite_code_provider::Provider;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::{Receiver, error::RecvError};

/// The `session_id` by which a delegated child names its parent Session,
/// whose id it is never told.
const PARENT: &str = "parent";

/// Why a message waits that background tasks of an older runtime hold.
const BACKGROUND_HOLD: &str = "Waiting for the Session's background tasks to end";

/// How a message goes into its target, decided under the lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Disposition {
    /// Into the target's working Turn, which accepts guidance.
    Steer,
    /// As the first message of a new Turn on the idle target.
    Start,
    /// At the end of the target's queue.
    Queue,
}

/// What a started Turn's entry captured, carried across the version check.
struct Admission {
    caller_turn: String,
    fences: AdmissionFences,
    provider: Arc<dyn Provider>,
    provider_instance: String,
    workspace: PathBuf,
}

/// The parts of a message's commit that differ by disposition.
struct Prepared {
    changes: Vec<EntityUpdate>,
    effect: Option<Effect>,
    reply: AgentSend,
    /// The delegated task a started Turn on the caller's own child opens.
    task: Option<DelegatedTask>,
}

impl Engine {
    /// Commit the message, then, for a steer, wait within the call's bound
    /// for the provider's answer. The subscription comes first so that the
    /// answer cannot pass unseen between the commit and the wait. A steer
    /// into the caller's own Turn is not waited for: its provider may take
    /// it only once this call has returned. Nor is a child's message to the
    /// parent that delegated it.
    pub(super) async fn agent_send_message(
        &self,
        credential: &AcceptedCredential,
        send: SendMessageCall,
    ) -> Result<AgentSend, AgentCallFailure> {
        let events = self.0.updates.subscribe();
        let closing = self.0.agent_credentials.closing();
        let (scope, hash) = (credential.scope.clone(), credential.hash);
        let engine = self.clone();
        let (reply, report) = tokio::task::spawn_blocking(move || {
            let reply = engine.send_now(&scope, &hash, send)?;
            let report = engine.0.lock_state().is_ok_and(|state| {
                from_child(&state, &reply.session_id, &scope.session_id, "", true).is_some()
            });
            Ok::<_, AgentCallFailure>((reply, report))
        })
        .await
        .unwrap_or_else(|_| Err(endpoint_error()))?;
        // A replay reports the steer as it stands now (its first call waited).
        // A child's report to its parent is not waited for either: a
        // provider may read it only at its next step, and the child would
        // stand still until then (34 s measured on Claude Code).
        if reply.replayed || report || reply.session_id == credential.scope.session_id {
            return Ok(reply);
        }
        Ok(self.steer_answer(reply, events, closing).await)
    }

    /// Runs on a blocking thread: a started Turn's version check in between
    /// holds no lock.
    fn send_now(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        mut send: SendMessageCall,
    ) -> Result<AgentSend, AgentCallFailure> {
        if send.message.trim().is_empty() {
            return Err(invalid("Give the message some text."));
        }
        if send.message.chars().count() > AGENT_MESSAGE_CHARACTERS {
            return Err(invalid(format!(
                "A message is at most {AGENT_MESSAGE_CHARACTERS} characters."
            )));
        }
        caller_request_id(send.request_id.as_deref())?;
        let mode = send.mode.unwrap_or_default();
        // Hashed before the lock: a message can be up to the endpoint's 1 MiB.
        let digest = send.request_id.as_ref().map(|_| digest(&send, mode));
        let (admission, guard, worker) =
            {
                let mut state = self.0.lock_state().map_err(|_| endpoint_error())?;
                self.check_caller(&state, scope, hash)?;
                let caller_turn = fence(&state, scope)?;
                if let Some(replay) =
                    self.replay_message(&mut state, scope, &send, digest.as_deref())?
                {
                    return Ok(replay);
                }
                if send.session_id == PARENT {
                    send.session_id = parent_of(&state, scope)?;
                }
                let disposition = self.disposition(&mut state, scope, &send.session_id, mode)?;
                // Only a user can request manual compaction. Reject before saving
                // an entry: some providers interpret the literal text themselves.
                let instance = &state.sessions[&send.session_id].summary.provider_instance;
                if state.providers.adapter(instance).is_some_and(|provider| {
                    provider.is_user_compaction_command(&send.message, true)
                }) {
                    return Err(invalid("Only the user can request compaction."));
                }
                if disposition != Disposition::Start {
                    return self.commit_message(&mut state, scope, &send, digest, disposition);
                }
                // A Turn started on the caller's own settled child is a task.
                if settled_child_of(&state, scope, &send.session_id) {
                    self.check_delegation_limits(&mut state, scope)?;
                }
                let session = &state.sessions[&send.session_id];
                let provider_instance = session.summary.provider_instance.clone();
                let workspace = PathBuf::from(&session.detail.workspace);
                let Some(provider) = state
                    .providers
                    .adapter(&provider_instance)
                    .map(|adapter| adapter.for_turn())
                else {
                    return Err(provider_unavailable(
                        "That Session's provider instance is gone; only the user can continue it.",
                    ));
                };
                let fences = AdmissionFences::capture(&state, &provider_instance);
                let registry = Arc::new(StoreRuntimeRegistry::new(
                    Arc::downgrade(&self.0),
                    provider_instance.clone(),
                ));
                let admission = Self::begin_admission(
                    &mut state,
                    Arc::downgrade(&self.0),
                    provider.clone(),
                    workspace.clone(),
                    Some(registry),
                    Some(&send.session_id),
                    None,
                );
                let (guard, worker) = match admission {
                    Ok((guard, worker)) => (Some(guard), Ok(worker)),
                    Err(error) => (None, Err(error)),
                };
                (
                    Admission {
                        caller_turn,
                        fences,
                        provider,
                        provider_instance,
                        workspace,
                    },
                    guard,
                    worker,
                )
            };
        let result = match worker {
            Ok(worker) => Self::finish_admission(worker),
            Err(error) => AdmissionResult::Unavailable(error),
        };
        let reply = self.send_checked(scope, hash, &send, digest, mode, admission, result);
        // The admission's entry is removed under the lock, so only now.
        drop(guard);
        reply
    }

    /// The second hold of the lock, once a started Turn's version check has
    /// returned: the caller, its Turn and the target are read again, and the
    /// message goes in as the target now allows.
    #[allow(clippy::too_many_arguments)]
    fn send_checked(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        send: &SendMessageCall,
        digest: Option<String>,
        mode: AgentSendMode,
        admission: Admission,
        result: AdmissionResult,
    ) -> Result<AgentSend, AgentCallFailure> {
        let mut state = self.0.lock_state().map_err(|_| endpoint_error())?;
        if self.check_caller(&state, scope, hash).is_err()
            || fence(&state, scope).ok().as_ref() != Some(&admission.caller_turn)
        {
            return Err(caller_not_active());
        }
        if let Some(replay) = self.replay_message(&mut state, scope, send, digest.as_deref())? {
            return Ok(replay);
        }
        match self.disposition(&mut state, scope, &send.session_id, mode)? {
            Disposition::Start => {
                self.commit_started(&mut state, scope, send, digest, admission, result)
            }
            other => self.commit_message(&mut state, scope, send, digest, other),
        }
    }

    /// The first receipt of this caller's `request_id`, with a steer's
    /// status as it stands now.
    fn replay_message(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: Option<&str>,
    ) -> Result<Option<AgentSend>, AgentCallFailure> {
        let saved: Option<AgentSend> =
            self.saved_receipt(state, scope, send.request_id.as_deref(), digest)?;
        Ok(saved.map(|mut receipt| {
            receipt.replayed = true;
            if receipt.delivery == AgentDelivery::Steered {
                let _ = steer_status(state, &mut receipt);
            }
            receipt
        }))
    }

    /// How the message goes in, and whether the caller may send it there:
    /// the target's permission level and interaction mode for that work may
    /// not be wider than the caller's, unless the target is the parent that
    /// delegated the caller.
    fn disposition(
        &self,
        state: &mut State,
        scope: &CallerScope,
        target: &str,
        mode: AgentSendMode,
    ) -> Result<Disposition, AgentCallFailure> {
        if !state.sessions.contains_key(target) || state.deleting_sessions.contains(target) {
            return Err(session_not_found(target));
        }
        if state.archived(target) {
            return Err(AgentCallError::new(
                AgentErrorCode::SessionArchived,
                "That Session is archived and takes no messages. The user can restore it.",
            )
            .into());
        }
        if self.load_latest_turn(state, target).is_err() {
            return Err(endpoint_error());
        }
        let session = &state.sessions[target];
        let latest = session.detail.turns.last();
        let steerable = accepts_guidance(state, target);
        let idle = latest.is_none_or(|turn| !turn.status.is_active());
        let queue = &session.summary.queue;
        let held = bytebite_code_queue::without_stale_pause(queue).paused;
        let can_start = idle && queue.entries.is_empty() && !held;
        let disposition = match mode {
            AgentSendMode::Steer if steerable => Disposition::Steer,
            AgentSendMode::Steer => {
                return Err(AgentCallError::new(
                    AgentErrorCode::NotSteerable,
                    "That Session has no working Turn that accepts guidance now. \
                     Send with mode auto or queue instead.",
                )
                .into());
            }
            // With nothing ahead of it, Queue would start this Turn right
            // away. Admit it as the parent's new task so the same limits,
            // result delivery and Stop apply as for Auto.
            AgentSendMode::Queue if can_start && settled_child_of(state, scope, target) => {
                Disposition::Start
            }
            AgentSendMode::Auto if steerable => Disposition::Steer,
            AgentSendMode::Auto if can_start => Disposition::Start,
            AgentSendMode::Auto | AgentSendMode::Queue => Disposition::Queue,
        };
        // The modes the message works in: the working Turn's for a steer,
        // otherwise those the target's next Turn starts with.
        let instance = &session.summary.provider_instance;
        let catalog = state
            .providers
            .adapter(instance)
            .and_then(|adapter| adapter.work_mode_catalog());
        let target_modes: Option<WorkModes> = match disposition {
            Disposition::Steer => latest.and_then(|turn| turn.work_modes.clone()),
            _ => session.summary.next_work_modes.clone(),
        }
        .or_else(|| catalog.map(|catalog| catalog.default_modes));
        let caller = state
            .sessions
            .get(&scope.session_id)
            .and_then(|caller| caller.detail.turns.last());
        let caller_modes = caller.and_then(|turn| turn.work_modes.as_ref());
        let caller_plan = caller_interaction(state, &scope.provider_instance, caller_modes)
            == InteractionMode::Plan;
        let target_plan = target_modes
            .as_ref()
            .is_some_and(|modes| modes.interaction_mode == InteractionMode::Plan);
        // A delegated child reports to the parent that delegated it whatever
        // their levels (owner, 2026-12-08): the parent takes its result the
        // same way, and the message goes in marked as the task's, not as
        // work the user sent.
        let report = parent_of(state, scope).is_ok_and(|parent| parent == target);
        if !report
            && (wider(
                permission_level(state, instance, target_modes.as_ref()),
                caller_level(state, &scope.provider_instance, caller_modes),
            ) || (caller_plan && !target_plan))
        {
            return Err(AgentCallError::new(
                AgentErrorCode::PermissionEscalationDenied,
                "That Session would work at a wider permission level or interaction mode than \
                 yours; only the user can send it work.",
            )
            .into());
        }
        Ok(disposition)
    }

    /// A steer or a queued entry: no version check, so it commits in the
    /// hold of the lock that chose it.
    fn commit_message(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: Option<String>,
        disposition: Disposition,
    ) -> Result<AgentSend, AgentCallFailure> {
        let prepared = match disposition {
            Disposition::Steer => self.steered(state, scope, send)?,
            _ => self.queued(state, scope, send)?,
        };
        self.commit(state, scope, send, digest, prepared, None)
    }

    fn steered(
        &self,
        state: &State,
        scope: &CallerScope,
        send: &SendMessageCall,
    ) -> Result<Prepared, AgentCallFailure> {
        let session = &state.sessions[&send.session_id];
        let Some(turn) = session.detail.turns.last() else {
            return Err(endpoint_error());
        };
        if let Err(message) = state.admit_while_updating(&session.summary.provider_instance) {
            return Err(self.refusal(
                Obstacle::ProviderUpdating(message),
                &session.summary.provider,
            ));
        }
        let mut receipt = command_receipt(&send.session_id);
        let mut changes = vec![];
        let effect = self.steer(
            state,
            &mut receipt,
            &mut changes,
            SteerTarget {
                session_id: send.session_id.clone(),
                turn_id: turn.id.clone(),
                provider_instance: session.summary.provider_instance.clone(),
            },
            child_message(state, scope, send),
        );
        if !receipt.accepted {
            // Chosen as steerable under this hold of the lock, so only a
            // limit of the history itself refuses it here.
            return Err(AgentCallError::new(
                AgentErrorCode::NotSteerable,
                receipt
                    .error
                    .unwrap_or_else(|| "That Turn does not accept guidance now.".into()),
            )
            .into());
        }
        let message_id = attribute_item(&mut changes, &scope.session_id)?;
        Ok(Prepared {
            changes,
            effect,
            reply: AgentSend {
                session_id: send.session_id.clone(),
                message_id,
                delivery: AgentDelivery::Steered,
                turn_id: Some(turn.id.clone()),
                steer: Some(SteerStatus::Submitting),
                steer_reason: None,
                held: None,
                task_id: None,
                replayed: false,
            },
            task: None,
        })
    }

    /// The message at the end of the target's queue with the target's next
    /// model selection and work modes, as the user's queued message takes
    /// them. A held queue stays held.
    fn queued(
        &self,
        state: &State,
        scope: &CallerScope,
        send: &SendMessageCall,
    ) -> Result<Prepared, AgentCallFailure> {
        let session = &state.sessions[&send.session_id];
        let instance = &session.summary.provider_instance;
        if let Err(message) = state.admit_while_updating(instance) {
            return Err(self.refusal(
                Obstacle::ProviderUpdating(message),
                &session.summary.provider,
            ));
        }
        // On an idle Session nothing would start the entry: it is refused
        // as a started Turn would be, rather than queued to be held.
        if !session.summary.latest_turn_status.is_active()
            && let Some(refusal) = self.cannot_run(state, &send.session_id)
        {
            return Err(refusal);
        }
        if state.providers.is_retired(instance) {
            return Err(provider_unavailable(
                "That Session's provider instance is gone; only the user can continue it.",
            ));
        }
        let Some(selection) = session.summary.next_model_selection.clone().or_else(|| {
            session
                .detail
                .turns
                .last()
                .map(|turn| turn.model_selection.clone())
        }) else {
            return Err(endpoint_error());
        };
        let entry_id = id();
        let mut receipt = command_receipt(&send.session_id);
        let mut changes = vec![];
        let effect = self.decide_queue_command(
            state,
            &mut receipt,
            &mut changes,
            send.session_id.clone(),
            bytebite_code_queue::Command::Enqueue {
                stopping_turn_id: None,
                attachments: None,
                skills: vec![],
                entry_id: entry_id.clone(),
                text: send.message.clone(),
                selection,
                timestamp: now(),
            },
        );
        if !receipt.accepted {
            // A worktree still being made, or a model or work mode the
            // provider no longer offers.
            let error = receipt.error.unwrap_or_default();
            let reason = if session.summary.worktree.is_some() && error.contains("worktree") {
                AgentAdmissionReason::WorkspaceUnavailable
            } else {
                AgentAdmissionReason::ProviderChanged
            };
            return Err(not_admitted(error, reason));
        }
        let mut held = None;
        for change in &mut changes {
            if let EntityUpdate::SessionChanged { session } = change
                && session.id == send.session_id
            {
                for entry in &mut session.queue.entries {
                    if entry.id == entry_id {
                        entry.sender_session_id = Some(scope.session_id.clone());
                    }
                }
                if session.queue.paused {
                    held = session.queue.pause_reason.clone().or(Some(String::new()));
                }
            }
        }
        Ok(Prepared {
            changes,
            effect,
            reply: AgentSend {
                session_id: send.session_id.clone(),
                message_id: entry_id,
                delivery: AgentDelivery::Queued,
                turn_id: None,
                steer: None,
                steer_reason: None,
                held,
                task_id: None,
                replayed: false,
            },
            task: None,
        })
    }

    /// Why the target could not run a new Turn now, as the user's Send
    /// would find: recovery pending, a worktree not made or still cleaned
    /// up, or a provider conversation never confirmed.
    pub(super) fn cannot_run(&self, state: &State, target: &str) -> Option<AgentCallFailure> {
        let session = &state.sessions[target];
        if let Some(error) = &state.runtime_recovery_error {
            return Some(self.refusal(
                Obstacle::RecoveryFailed(error.to_string()),
                &session.summary.provider,
            ));
        }
        if Self::not_created(&session.summary).is_some() {
            return Some(not_admitted(
                "That Session's worktree was not created; the user's next message makes it.".into(),
                AgentAdmissionReason::WorkspaceUnavailable,
            ));
        }
        if state.recovering_worktrees.contains(target) {
            return Some(not_admitted(
                "That Session is still cleaning up its worktree.".into(),
                AgentAdmissionReason::WorkspaceUnavailable,
            ));
        }
        if session.detail.provider_conversation_reference.is_none() {
            return Some(not_admitted(
                "That Session's provider conversation was never confirmed, so it cannot be \
                 continued."
                    .into(),
                AgentAdmissionReason::ConversationUnavailable,
            ));
        }
        None
    }

    /// A Turn the message starts on the idle target, through the checks the
    /// user's Send makes. Any obstacle is `not_admitted` and commits nothing.
    fn commit_started(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: Option<String>,
        admission: Admission,
        result: AdmissionResult,
    ) -> Result<AgentSend, AgentCallFailure> {
        let session = &state.sessions[&send.session_id];
        let provider = session.summary.provider.clone();
        if let Some(refusal) = self.cannot_run(state, &send.session_id) {
            return Err(refusal);
        }
        let mut receipt = command_receipt(&send.session_id);
        let mut changes = vec![];
        let effect = self.send_follow_up(
            state,
            &mut receipt,
            &mut changes,
            send.session_id.clone(),
            send.message.clone(),
            None,
            vec![],
            FollowUp::AgentMessage,
        );
        let Some(mut effect) = effect.filter(|_| receipt.accepted) else {
            let error = receipt.error.unwrap_or_default();
            let obstacle = match state.admit_while_updating(&admission.provider_instance) {
                Err(message) => Obstacle::ProviderUpdating(message),
                Ok(()) => match state.admit_during_branch_switch(&session.summary.workspace) {
                    Err(message) => Obstacle::SavedTargetUnavailable(message),
                    // The target's next model or work mode is no longer offered.
                    Ok(()) => {
                        return Err(not_admitted(error, AgentAdmissionReason::ProviderChanged));
                    }
                },
            };
            return Err(self.refusal(obstacle, &provider));
        };
        // A child's message to its parent opens the Turn as written and
        // reaches the provider as the app's text naming its task (D-79).
        if let Effect::Start { request, .. } = &mut effect
            && !request.compaction
            && let Some(text) = from_child(
                state,
                &send.session_id,
                &scope.session_id,
                &send.message,
                false,
            )
        {
            request.text = text;
        }
        let Effect::Start {
            launch, request, ..
        } = &effect
        else {
            return Err(endpoint_error());
        };
        let obstacle = state
            .obstacle_after_check(&CheckedStart {
                path: AdmissionPath::AgentStart,
                fences: &admission.fences,
                checked_instance: &admission.provider_instance,
                provider_instance: &launch.provider_instance,
                result: &result,
                draft: Default::default(),
            })
            .or_else(|| {
                (launch.workspace != admission.workspace).then(|| {
                    Obstacle::SavedTargetUnavailable(
                        "The Session workspace no longer exists or has changed".into(),
                    )
                })
            });
        if let Some(obstacle) = obstacle {
            return Err(self.refusal(obstacle, &provider));
        }
        let prepared = PreparedVersion {
            workspace: admission.workspace,
            model_selection: Some(request.model_selection.clone()),
            work_modes: request.work_modes.clone(),
            provider: admission.provider,
            provider_instance: admission.provider_instance,
            fences: admission.fences,
            result,
            generate_title: true,
        };
        // Background tasks of an older runtime keep it, as for the user's
        // Send: the message waits in the queue until they end.
        if self.must_wait_for_background(state, &send.session_id, launch, &prepared) {
            let mut queued = self.queued(state, scope, send)?;
            queued.reply.held = queued
                .reply
                .held
                .or_else(|| Some(BACKGROUND_HOLD.to_string()));
            queued.effect = Some(Effect::HoldQueueForTasks {
                session_id: send.session_id.clone(),
            });
            return self.commit(state, scope, send, digest, queued, None);
        }
        let turn_id = match &effect {
            Effect::Start { turn_id, .. } => turn_id.clone(),
            _ => return Err(endpoint_error()),
        };
        let message_id = attribute_item(&mut changes, &scope.session_id)?;
        let task = if settled_child_of(state, scope, &send.session_id) {
            self.check_delegation_limits(state, scope)?;
            Some(self.follow_up_task(state, scope, send, &admission.caller_turn, &mut changes)?)
        } else {
            None
        };
        let started = Prepared {
            changes,
            effect: Some(effect),
            reply: AgentSend {
                session_id: send.session_id.clone(),
                message_id,
                delivery: AgentDelivery::Started,
                turn_id: Some(turn_id),
                steer: None,
                steer_reason: None,
                held: None,
                task_id: task.as_ref().map(|task| task.id.clone()),
                replayed: false,
            },
            task,
        };
        self.commit(state, scope, send, digest, started, Some(prepared))
    }

    /// The delegated task of the Turn `changes` starts on the caller's own
    /// child, whose earlier task has settled: its child entry in the
    /// caller's working Turn joins the changes and the child's lineage
    /// names it. The child keeps its conversation, so the message is the
    /// whole brief; the role and workspace are the earlier task's.
    fn follow_up_task(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        caller_turn: &str,
        changes: &mut Vec<EntityUpdate>,
    ) -> Result<DelegatedTask, AgentCallFailure> {
        let child = &state.sessions[&send.session_id];
        let Some(turn) = changes.iter().find_map(|change| match change {
            EntityUpdate::TurnChanged { turn, .. } => Some(turn),
            _ => None,
        }) else {
            return Err(endpoint_error());
        };
        let started = AgentStart {
            session_id: send.session_id.clone(),
            turn_id: turn.id.clone(),
            provider_instance: child.summary.provider_instance.clone(),
            provider: child.summary.provider.clone(),
            model: turn.model_selection.model.clone(),
            effort: turn.model_selection.effort.clone(),
            runtime_mode: turn
                .work_modes
                .as_ref()
                .map(|modes| modes.runtime_mode.clone()),
            interaction_mode: turn.work_modes.as_ref().map(|modes| modes.interaction_mode),
            replayed: false,
        };
        let earlier = match child
            .summary
            .delegated_by
            .as_ref()
            .zip(state.store.as_ref())
            .map(|(lineage, store)| delegated_tasks::by_id(&store.connection, &lineage.task_id))
        {
            Some(Ok(earlier)) => earlier,
            Some(Err(error)) => {
                self.fail_storage_read(state, &error);
                return Err(endpoint_error());
            }
            None => None,
        };
        let child = &state.sessions[&send.session_id];
        let (lineage, entry, task, _) = delegated_parts(
            state,
            scope,
            caller_turn,
            &child.summary.title,
            Delegation::follow_up(&send.message, earlier.as_ref()),
            &started,
            turn.started_at_ms,
        )?;
        let Some(summary) = changes.iter_mut().find_map(|change| match change {
            EntityUpdate::SessionChanged { session } if session.id == send.session_id => {
                Some(session)
            }
            _ => None,
        }) else {
            return Err(endpoint_error());
        };
        summary.delegated_by = Some(lineage);
        changes.push(entry);
        Ok(task)
    }

    /// The message's changes and its receipt in one transaction, then its
    /// effect: the steer sent, the queue kicked or the Turn started.
    fn commit(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: Option<String>,
        prepared: Prepared,
        version: Option<PreparedVersion>,
    ) -> Result<AgentSend, AgentCallFailure> {
        let Prepared {
            changes,
            effect,
            reply,
            task,
        } = prepared;
        let payload = serde_json::to_string(&reply).map_err(|_| endpoint_error())?;
        let record =
            send.request_id
                .as_deref()
                .zip(digest.as_deref())
                .map(|(request_id, digest)| AgentRequestRecord {
                    caller_session_id: &scope.session_id,
                    request_id,
                    input_digest: digest,
                    payload: &payload,
                });
        let records = AgentRecords {
            request: record,
            tasks: task.into_iter().collect(),
        };
        if !self.transition_recording(state, changes, None, true, Some(&records)) {
            return Err(endpoint_error());
        }
        // A new message ends any offer to continue an interrupted Turn, as
        // the user's Send and queued message do.
        if reply.delivery != AgentDelivery::Steered {
            self.remove_restart(state, &send.session_id);
        }
        let observed = match version.as_ref().map(|version| &version.result) {
            Some(AdmissionResult::Completed(Ok(Some(checked)))) => {
                version.as_ref().map(|version| {
                    (
                        version.provider_instance.clone(),
                        version.fences.check_generation,
                        checked.version.clone(),
                    )
                })
            }
            _ => None,
        };
        if let Some(effect) = effect {
            self.execute(state, effect, version);
        }
        if let Some((instance, generation, version)) = observed {
            self.observe_provider_version(state, &instance, generation, &version);
        }
        Ok(reply)
    }

    /// A steer still submitting when the call committed: wait for the
    /// provider's answer, within the bound every waiting call has, and no
    /// longer than the app runs. The target's summary in each event names
    /// its latest steer, so most events are decided without the lock; it is
    /// taken, on a blocking thread, only when a later steer has replaced
    /// this one, the target went away, or events were missed.
    pub(super) async fn steer_answer(
        &self,
        mut reply: AgentSend,
        mut events: Receiver<EngineEvent>,
        mut closing: tokio::sync::watch::Receiver<bool>,
    ) -> AgentSend {
        let deadline =
            tokio::time::Instant::now() + Duration::from_secs(u64::from(AGENT_WAIT_MAX_SECONDS));
        while reply.steer == Some(SteerStatus::Submitting) {
            tokio::select! {
                event = events.recv() => match event {
                    Ok(event) => match answer_in(&event.update, &reply) {
                        Answer::Unrelated => continue,
                        Answer::Settled(status, reason) => {
                            reply.steer = Some(status);
                            reply.steer_reason = reason;
                            break;
                        }
                        Answer::Read => {}
                    },
                    Err(RecvError::Closed) => break,
                    Err(RecvError::Lagged(_)) => {}
                },
                _ = closing.wait_for(|closing| *closing) => break,
                _ = tokio::time::sleep_until(deadline) => break,
            }
            let engine = self.clone();
            let read = reply.clone();
            match tokio::task::spawn_blocking(move || {
                let state = engine.0.lock_state().ok().filter(|state| !state.closing)?;
                let mut read = read;
                steer_status(&state, &mut read).map(|done| (read, done))
            })
            .await
            {
                Ok(Some((read, done))) => {
                    reply = read;
                    if done {
                        break;
                    }
                }
                // The target is gone, the app is closing or the engine
                // failed: report what is known.
                _ => break,
            }
        }
        reply
    }
}

/// Every message needs the caller's working Turn, at entry and at commit,
/// also one to the caller's own Session (decided by the lead on 2026-12-07,
/// departing from T3 Code, which checks the live caller only for another
/// thread): a runtime and its credential outlive the Turn, so an idle
/// Session's leftover process could otherwise start work the user stopped.
/// The Session that delegated the caller's task, for a message addressed
/// to [`PARENT`].
fn parent_of(state: &State, scope: &CallerScope) -> Result<String, AgentCallFailure> {
    state
        .sessions
        .get(&scope.session_id)
        .and_then(|session| session.summary.delegated_by.as_ref())
        .map(|lineage| lineage.parent_session_id.clone())
        .ok_or_else(|| {
            invalid("Only a delegated task's Session has a parent. Give the Session's id.")
        })
}

/// The steer a message goes in as. One a child sends the parent that
/// delegated it is the app's text for the provider, naming the task it
/// comes from (D-79); any other is the literal text, as the user's steer is.
fn child_message(state: &State, scope: &CallerScope, send: &SendMessageCall) -> SteerInput {
    let text = send.message.clone();
    match from_child(state, &send.session_id, &scope.session_id, &text, true) {
        Some(provider_text) => SteerInput::ChildMessage {
            text,
            provider_text,
        },
        None => SteerInput::Draft(text, vec![]),
    }
}

/// Whether `target` is the caller's own delegated child with no task
/// running: a Turn the caller's message starts there is a new task.
fn settled_child_of(state: &State, scope: &CallerScope, target: &str) -> bool {
    state.sessions.get(target).is_some_and(|session| {
        session
            .summary
            .delegated_by
            .as_ref()
            .is_some_and(|lineage| lineage.parent_session_id == scope.session_id)
    }) && !state.running_tasks.of_child(target)
}

fn fence(state: &State, scope: &CallerScope) -> Result<String, AgentCallFailure> {
    working_turn(state, &scope.session_id).map(|turn| turn.id)
}

/// Whether the target's working Turn takes guidance now: the provider said
/// so for this Turn, its runtime holds it, and no other steer waits for an
/// answer.
fn accepts_guidance(state: &State, target: &str) -> bool {
    let Some(session) = state.sessions.get(target) else {
        return false;
    };
    let Some(turn) = session.detail.turns.last() else {
        return false;
    };
    turn.status == TurnStatus::Working
        && session.summary.steerable_turn_id.as_deref() == Some(turn.id.as_str())
        && state
            .runtime_turn(target)
            .is_some_and(|running| running.id == turn.id)
        && session
            .summary
            .latest_steer
            .as_ref()
            .is_none_or(|steer| steer.turn_id != turn.id || steer.status != SteerStatus::Submitting)
}

/// The steer's status as the target records it now, and whether that is
/// final; `None` once the target no longer exists. A Session holds only its
/// latest steer, and a later steer is accepted only once this one settled,
/// so a steer the latest no longer names is settled: its notice keeps the
/// outcome, though not a refusal's reason.
fn steer_status(state: &State, reply: &mut AgentSend) -> Option<bool> {
    let session = state.sessions.get(&reply.session_id)?;
    if let Some(steer) = session
        .summary
        .latest_steer
        .as_ref()
        .filter(|steer| steer.item_id == reply.message_id)
    {
        reply.steer = Some(steer.status);
        reply.steer_reason = steer.reason.clone();
        return Some(steer.status != SteerStatus::Submitting);
    }
    let noticed = state
        .store
        .as_ref()
        .and_then(|store| history_canonical::item(&store.connection, &reply.message_id).ok())
        .and_then(|item| notice_status(&item.text));
    if let Some(status) = noticed {
        reply.steer = Some(status);
        reply.steer_reason = None;
    }
    Some(true)
}

/// What an engine event says about a steer's answer.
enum Answer {
    Unrelated,
    /// The target's latest steer is this one, settled.
    Settled(SteerStatus, Option<String>),
    /// Read the target again: a later steer replaced this one, the target
    /// went away or was archived.
    Read,
}

fn answer_in(update: &EngineUpdate, reply: &AgentSend) -> Answer {
    match update {
        EngineUpdate::SessionChanged { session } if session.id == reply.session_id => match session
            .latest_steer
            .as_ref()
            .filter(|steer| steer.item_id == reply.message_id)
        {
            Some(steer) if steer.status == SteerStatus::Submitting => Answer::Unrelated,
            Some(steer) => Answer::Settled(steer.status, steer.reason.clone()),
            None => Answer::Read,
        },
        EngineUpdate::SessionArchived { session_id }
        | EngineUpdate::SessionRemoved { session_id }
            if *session_id == reply.session_id =>
        {
            Answer::Read
        }
        _ => Answer::Unrelated,
    }
}

/// Name the sender on the one Item the message created, and return its id.
fn attribute_item(changes: &mut [EntityUpdate], sender: &str) -> Result<String, AgentCallFailure> {
    changes
        .iter_mut()
        .find_map(|change| match change {
            EntityUpdate::ItemChanged { item, .. } => {
                item.sender_session_id = Some(sender.to_string());
                Some(item.id.clone())
            }
            _ => None,
        })
        .ok_or_else(endpoint_error)
}

/// A receipt the engine's own commands fill; it is not saved.
fn command_receipt(session_id: &str) -> CommandReceipt {
    CommandReceipt {
        provider_profile_id: None,
        project_id: None,
        command_id: format!("agent-message-{}", id()),
        accepted: false,
        session_id: Some(session_id.to_string()),
        turn_id: None,
        error: None,
        archive_blocker: None,
    }
}

fn not_admitted(message: String, reason: AgentAdmissionReason) -> AgentCallFailure {
    AgentCallFailure::Refused(AgentCallError {
        code: AgentErrorCode::NotAdmitted,
        message: format!("{message} Nothing was sent; try again later."),
        retryable: false,
        reason: Some(reason),
    })
}

/// The digest of the call with its tool name and every argument but the
/// `request_id`, the mode as resolved, so `auto` and an omitted mode match.
fn digest(send: &SendMessageCall, mode: AgentSendMode) -> String {
    let call = AgentCall::SendMessage(SendMessageCall {
        request_id: None,
        mode: Some(mode),
        ..send.clone()
    });
    let encoded = serde_json::to_vec(&call).unwrap_or_default();
    Sha256::digest(&encoded)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
