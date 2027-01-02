//! `start_session` (GEN-300): an agent starts an independent top-level
//! Session in its own project and workspace folder. It has its own admission
//! with explicit inputs: it never reads or changes the user's draft or
//! selection, and a draft that changes meanwhile does not refuse it. Omitted
//! settings inherit the caller's working Turn and never widen past it. The
//! Session, its first Turn, its creator and the request's receipt commit in
//! one transaction, and only while the caller's Turn that asked still works.
//! `delegate` (GEN-69) starts its child Session through the same path, with
//! the task and the child entry in that transaction (`agent_delegate`).
use super::admission::{AdmissionPath, CheckedStart, Obstacle};
use super::agent_calls::{
    caller_interaction, caller_level, caller_not_active, endpoint_error, invalid, rank, wider,
    working_turn,
};
use super::agent_credentials::{CallerScope, TokenHash};
use super::agent_delegate::{Delegation, delegated_parts};
use super::turn_start::{NewTurn, RuntimeModeLabel, StartedTurn};
use super::{
    AdmissionFences, AdmissionResult, Engine, PreparedVersion, State, StoreRuntimeRegistry,
    hidden_models, id, model_modes, now, session_title,
};
use bytebite_code_contracts::agent_calls::{
    AGENT_MESSAGE_CHARACTERS, AGENT_TITLE_CHARACTERS, AgentAdmissionReason, AgentCallError,
    AgentCallFailure, AgentDelegate, AgentErrorCode, AgentStart, StartSessionCall,
};
use bytebite_code_contracts::{
    EntityUpdate, InteractionMode, MessageQueue, ModelInfo, ModelSelection, PERSISTENT_EFFORT,
    SessionSummary, SessionWorktree, SessionWorktreeState, TurnStatus, WorkModes,
    WorktreeProvenance, automatic_effort,
};
use bytebite_code_provider::Provider;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The most bytes of a `request_id`.
pub(super) const REQUEST_ID_BYTES: usize = 256;

/// Where `task_answer` keeps its receipts among a caller's request ids:
/// `task_answer:` and the Request's id.
pub(super) const TASK_ANSWER_RECEIPTS: &str = "task_answer:";

/// Where a delegated child's Request notice keeps its receipt among its
/// parent's request ids: `child_request:` and the Request's id.
pub(super) const CHILD_REQUEST_RECEIPTS: &str = "child_request:";

/// A `request_id` a caller chose: 1 to [`REQUEST_ID_BYTES`] bytes, outside
/// the keys `task_answer` gives its receipts and those of a child's Request
/// notices, so no tool's receipt can answer for another's call (sixth
/// outside review).
pub(super) fn caller_request_id(request: Option<&str>) -> Result<(), AgentCallFailure> {
    match request {
        Some(request) if request.is_empty() || request.len() > REQUEST_ID_BYTES => Err(invalid(
            format!("`request_id` is 1 to {REQUEST_ID_BYTES} bytes."),
        )),
        Some(request)
            if [TASK_ANSWER_RECEIPTS, CHILD_REQUEST_RECEIPTS]
                .iter()
                .any(|reserved| request.starts_with(reserved)) =>
        {
            Err(invalid(format!(
                "A `request_id` may not start with `{TASK_ANSWER_RECEIPTS}` or `{CHILD_REQUEST_RECEIPTS}`."
            )))
        }
        _ => Ok(()),
    }
}

/// What an agent-started Session's commit answers.
pub(super) enum Started {
    Session(AgentStart),
    Delegated(AgentDelegate),
}

const HIDDEN: &str =
    "The user hid that model, so no new Session starts with it. Name a model from capabilities.";

/// What the entry decided, carried across the version check.
pub(super) struct Plan {
    pub(super) caller_turn: String,
    provider_instance: String,
    provider: Arc<dyn Provider>,
    selection: ModelSelection,
    /// The chosen model as its provider listed it, when it did.
    listed: Option<ModelInfo>,
    modes: Option<WorkModes>,
    project_id: Option<String>,
    workspace: String,
    worktree: Option<Box<SessionWorktree>>,
    pub(super) title: String,
    fences: AdmissionFences,
    /// The provider's configuration folder for the workspace, read off the lock.
    home: Option<PathBuf>,
}

#[path = "remote_start.rs"]
mod remote_start;

impl Engine {
    /// Runs on a blocking thread: the version check in between holds no lock.
    pub(super) fn agent_start_session(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        start: StartSessionCall,
    ) -> Result<AgentStart, AgentCallFailure> {
        if start.message.trim().is_empty() {
            return Err(invalid("Give the new Session a message to start with."));
        }
        if start.message.chars().count() > AGENT_MESSAGE_CHARACTERS {
            return Err(invalid(format!(
                "A message is at most {AGENT_MESSAGE_CHARACTERS} characters."
            )));
        }
        caller_request_id(start.request_id.as_deref())?;
        if let Some(title) = &start.title
            && (title.trim().is_empty() || title.chars().count() > AGENT_TITLE_CHARACTERS)
        {
            return Err(invalid(format!(
                "Leave `title` out or give it 1 to {AGENT_TITLE_CHARACTERS} characters."
            )));
        }
        // Hashed before the lock: a message can be up to the endpoint's 1 MiB.
        let digest = digest(&start);
        match self.start_agent_session(scope, hash, start, digest, None)? {
            Started::Session(reply) => Ok(reply),
            Started::Delegated(_) => Err(endpoint_error()),
        }
    }

    /// An agent-started Session: an independent one, or a delegated task's
    /// child when `delegation` is given. `start` carries the settings and
    /// the title; the first message is the delegation's brief if any.
    pub(super) fn start_agent_session(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        start: StartSessionCall,
        digest: String,
        delegation: Option<Delegation>,
    ) -> Result<Started, AgentCallFailure> {
        let delegated = delegation.is_some();
        let (mut plan, admission) = {
            let mut state = self.0.lock_state().map_err(|_| endpoint_error())?;
            self.check_caller(&state, scope, hash)?;
            if state.is_side_chat(&scope.session_id) {
                return Err(invalid("Side chat cannot start additional Sessions."));
            }
            let caller_turn = working_turn(&state, &scope.session_id)?;
            let request_id = start.request_id.as_deref();
            if let Some(replay) = self.replay(&mut state, scope, request_id, &digest, delegated)? {
                return Ok(replay);
            }
            if delegated {
                self.check_delegation_limits(&mut state, scope)?;
            }
            let plan = plan(&state, scope, caller_turn, &start, delegated)?;
            let obstacle = state
                .admit_while_updating(&plan.provider_instance)
                .err()
                .map(Obstacle::ProviderUpdating)
                .or_else(|| {
                    state
                        .runtime_recovery_error
                        .as_ref()
                        .map(|error| Obstacle::RecoveryFailed(error.to_string()))
                })
                .or_else(|| {
                    state
                        .admit_during_branch_switch(&plan.workspace)
                        .err()
                        .map(Obstacle::SavedTargetUnavailable)
                });
            if let Some(obstacle) = obstacle {
                return Err(self.refusal(obstacle, &plan.selection.provider));
            }
            let registry = Arc::new(StoreRuntimeRegistry::new(
                Arc::downgrade(&self.0),
                plan.provider_instance.clone(),
            ));
            let admission = Self::begin_admission(
                &mut state,
                Arc::downgrade(&self.0),
                plan.provider.clone(),
                PathBuf::from(&plan.workspace),
                Some(registry),
                None,
                None,
            );
            (plan, admission)
        };
        // Off the lock: the adapter's folder read and the version check.
        plan.home = plan
            .provider
            .configuration_directory(Path::new(&plan.workspace));
        let (guard, result) = match admission {
            Ok((guard, worker)) => (Some(guard), Self::finish_admission(worker)),
            Err(error) => (None, AdmissionResult::Unavailable(error)),
        };
        let reply = self.commit_start(scope, hash, start, digest, plan, result, delegation);
        // The admission's entry is removed under the lock, so only now.
        drop(guard);
        reply
    }

    /// The first receipt of this caller's `request_id`, or a conflict when
    /// it came with other input.
    fn replay(
        &self,
        state: &mut State,
        scope: &CallerScope,
        request_id: Option<&str>,
        digest: &str,
        delegated: bool,
    ) -> Result<Option<Started>, AgentCallFailure> {
        Ok(if delegated {
            let saved: Option<AgentDelegate> =
                self.saved_receipt(state, scope, request_id, digest)?;
            saved.map(|receipt| {
                Started::Delegated(AgentDelegate {
                    replayed: true,
                    ..receipt
                })
            })
        } else {
            let saved: Option<AgentStart> = self.saved_receipt(state, scope, request_id, digest)?;
            saved.map(|receipt| {
                Started::Session(AgentStart {
                    replayed: true,
                    ..receipt
                })
            })
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_start(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        start: StartSessionCall,
        digest: String,
        plan: Plan,
        result: AdmissionResult,
        mut delegation: Option<Delegation>,
    ) -> Result<Started, AgentCallFailure> {
        let mut state = self.0.lock_state().map_err(|_| endpoint_error())?;
        // The Turn fence: the caller's attachment and the very Turn that asked
        // must still be live and working now.
        let fenced = self.check_caller(&state, scope, hash).is_ok()
            && working_turn(&state, &scope.session_id)
                .is_ok_and(|turn| turn.id == plan.caller_turn);
        if !fenced {
            return Err(caller_not_active());
        }
        let request_id = start.request_id.as_deref();
        if let Some(replay) =
            self.replay(&mut state, scope, request_id, &digest, delegation.is_some())?
        {
            return Ok(replay);
        }
        // The user may have hidden the model during the version check.
        let hidden = hidden_models::of(&state, &plan.provider_instance);
        // A new provider check may have emptied the list, so its entry is kept.
        if hidden_models::hides(&hidden, plan.listed.as_slice(), &plan.selection.model) {
            return Err(model_unavailable(HIDDEN));
        }
        // Another task may have started in the tree during the version check.
        if delegation.is_some() {
            self.check_delegation_limits(&mut state, scope)?;
        }
        let instance = plan.provider_instance.clone();
        let obstacle = state
            .obstacle_after_check(&CheckedStart {
                path: AdmissionPath::AgentStart,
                fences: &plan.fences,
                checked_instance: &instance,
                provider_instance: &instance,
                result: &result,
                draft: Default::default(),
            })
            .or_else(|| {
                state
                    .admit_during_branch_switch(&plan.workspace)
                    .err()
                    .map(Obstacle::SavedTargetUnavailable)
            });
        if let Some(obstacle) = obstacle {
            return Err(self.refusal(obstacle, &plan.selection.provider));
        }
        let message = delegation.as_ref().map_or_else(
            || start.message.clone(),
            |delegation| delegation.prompt.clone(),
        );
        let (mut summary, started, reply) = self.independent_session(
            &state,
            &plan,
            message,
            Some(&scope.session_id),
            delegation.as_ref().map(|_| scope.session_id.clone()),
            None,
        )?;
        let StartedTurn {
            turn, item, effect, ..
        } = started;
        let session_id = summary.id.clone();
        let timestamp = summary.created_at_ms;
        let mut changes = vec![];
        let mut tasks = vec![];
        let hold = delegation
            .as_mut()
            .and_then(|delegation| delegation.hold.take());
        let (payload, reply) = match delegation {
            None => (
                serde_json::to_string(&reply).map_err(|_| endpoint_error())?,
                Started::Session(reply),
            ),
            Some(delegation) => {
                let (lineage, entry, task, delegated) = delegated_parts(
                    &state,
                    scope,
                    &plan.caller_turn,
                    &plan.title,
                    delegation,
                    &reply,
                    timestamp,
                )?;
                summary.delegated_by = Some(lineage);
                changes.push(entry);
                tasks.push(task);
                (
                    serde_json::to_string(&delegated).map_err(|_| endpoint_error())?,
                    Started::Delegated(delegated),
                )
            }
        };
        changes.splice(
            0..0,
            [
                EntityUpdate::SessionChanged { session: summary },
                EntityUpdate::TurnChanged {
                    session_id: session_id.clone(),
                    turn,
                },
                EntityUpdate::ItemChanged {
                    session_id: session_id.clone(),
                    item,
                },
            ],
        );
        self.commit_agent_mutation(
            &mut state,
            scope,
            start.request_id.as_deref(),
            digest,
            payload,
            changes,
            tasks,
        )?;
        if let (Some(hold), Started::Delegated(delegated)) = (hold, &reply) {
            hold.open(&mut state, &scope.session_id, &delegated.task_id);
        }
        self.launch_independent(&mut state, plan, result, effect, start.title.is_none());
        Ok(reply)
    }

    fn launch_independent(
        &self,
        state: &mut State,
        plan: Plan,
        result: AdmissionResult,
        effect: super::Effect,
        generate_title: bool,
    ) {
        let instance = plan.provider_instance;
        let observed = match &result {
            AdmissionResult::Completed(Ok(Some(version))) => Some(version.version.clone()),
            _ => None,
        };
        let check_generation = plan.fences.check_generation;
        self.execute(
            state,
            effect,
            Some(PreparedVersion {
                workspace: PathBuf::from(&plan.workspace),
                model_selection: Some(plan.selection),
                work_modes: plan.modes,
                provider: plan.provider,
                provider_instance: instance.clone(),
                fences: plan.fences,
                result,
                // A title the agent chose is kept: none is generated for it.
                generate_title,
            }),
        );
        if let Some(version) = observed {
            self.observe_provider_version(state, &instance, check_generation, &version);
        }
    }

    /// Construct independent work without reading or modifying the draft.
    /// Only agents have a creator; only delegated tasks have a sender.
    fn independent_session(
        &self,
        state: &State,
        plan: &Plan,
        text: String,
        creator: Option<&str>,
        sender: Option<String>,
        files: Option<crate::attachments::LoadAttachments>,
    ) -> Result<(SessionSummary, StartedTurn, AgentStart), AgentCallFailure> {
        let instance = plan.provider_instance.clone();
        let Some(descriptor) = state.providers.descriptor(&instance) else {
            return Err(provider_unavailable(
                "That provider instance is gone. Call capabilities for the available ones.",
            ));
        };
        let session_id = id();
        let timestamp = now();
        let started = self.start_turn(
            state,
            NewTurn {
                child_request: None,
                compaction: None,
                context_before: None,
                delegated_task_ids: None,
                background_task_id: None,
                opening_notice: None,
                session_id: session_id.clone(),
                turn_position: 0,
                item_position: 0,
                model_selection: plan.selection.clone(),
                work_modes: plan.modes.clone(),
                runtime_mode: RuntimeModeLabel::FromWorkModes {
                    fallback: descriptor.runtime_mode,
                },
                provider_instance: instance.clone(),
                workspace: PathBuf::from(&plan.workspace),
                text,
                attachment_summaries: files.as_ref().and_then(|f| f.summaries()),
                attachment_input: files.map_or_else(Vec::new, |f| f.input),
                skills: vec![],
                conversation_reference: None,
                timestamp,
                // A delegated task's brief is the parent's agent's message, so the child's
                // notifications can tell the user's own messages from it (GEN-69).
                sender_session_id: sender,
            },
        );
        let turn = &started.turn;
        let reply = AgentStart {
            session_id: session_id.clone(),
            turn_id: turn.id.clone(),
            provider_instance: instance.clone(),
            provider: descriptor.name.clone(),
            model: plan.selection.model.clone(),
            effort: plan.selection.effort.clone(),
            runtime_mode: turn
                .work_modes
                .as_ref()
                .map(|modes| modes.runtime_mode.clone()),
            interaction_mode: turn.work_modes.as_ref().map(|modes| modes.interaction_mode),
            replayed: false,
        };
        let summary = SessionSummary {
            side_chat_parent_id: None,
            side_chat_expires_at_ms: None,
            remote_fork: None,
            fork: None,
            fork_markers: None,
            earlier_fork_point: None,
            external_origin: None,
            provider_config_home: plan.home.clone(),
            next_model_selection: None,
            steerable_turn_id: None,
            steering_unavailable: None,
            latest_steer: None,
            next_work_modes: turn.work_modes.clone(),
            queue: MessageQueue::default(),
            project_id: plan.project_id.clone(),
            pinned: false,
            unread: false,
            id: session_id.clone(),
            title: plan.title.clone(),
            workspace: plan.workspace.clone(),
            provider: descriptor.name,
            provider_instance: instance.clone(),
            provider_conversation_reference: None,
            continuation_unavailable_reason: Some(super::continuation::NOT_CONFIRMED.into()),
            created_at_ms: timestamp,
            last_activity_at_ms: timestamp,
            latest_turn_status: TurnStatus::Working,
            latest_turn_started_at_ms: Some(timestamp),
            latest_turn_compaction: None,
            latest_turn_preview: None,
            latest_model_selection: plan.selection.clone(),
            pending_requests: 0,
            pending_questions: 0,
            archive: None,
            restored_at_ms: None,
            limit: None,
            worktree: plan.worktree.clone(),
            created_by_session_id: creator.map(Into::into),
            delegated_by: None,
            child_requests: None,
            archive_wait: None,
            prompt_unsent: false,
            running_delegated_tasks: None,
            subagent_wait: None,
        };
        Ok((summary, started, reply))
    }

    /// The refusal for an obstacle the user's first message would meet, or
    /// the user's message to an existing Session (`send_message`).
    pub(super) fn refusal(&self, obstacle: Obstacle, provider: &str) -> AgentCallFailure {
        let reason = match &obstacle {
            Obstacle::ProviderInstanceUnavailable => {
                return provider_unavailable(
                    "That provider instance is gone. Call capabilities for the available ones.",
                );
            }
            Obstacle::ProviderUpdating(_) => AgentAdmissionReason::ProviderUpdating,
            Obstacle::UpdatedDuringCheck
            | Obstacle::SetupChanged
            | Obstacle::ProfileChanged
            | Obstacle::WorkModeChanged
            | Obstacle::ModelSelectionChanged
            | Obstacle::AttachmentsUnsupported => AgentAdmissionReason::ProviderChanged,
            Obstacle::RecoveryFailed(_) => AgentAdmissionReason::RecoveryPending,
            Obstacle::CheckCancelled | Obstacle::CheckUnavailable(_) | Obstacle::CheckFailed(_) => {
                AgentAdmissionReason::VersionCheckFailed
            }
            Obstacle::Incompatible(_) => AgentAdmissionReason::ProviderIncompatible,
            Obstacle::SavedTargetUnavailable(_) => AgentAdmissionReason::WorkspaceUnavailable,
        };
        let message = match self.decide_admission(AdmissionPath::AgentStart, obstacle, provider) {
            super::admission::AdmissionVerdict::Refuse(message)
            | super::admission::AdmissionVerdict::Pause(message)
            | super::admission::AdmissionVerdict::FailTurn(message) => message,
            super::admission::AdmissionVerdict::Wait => "The provider is not ready.".into(),
        };
        AgentCallFailure::Refused(AgentCallError {
            code: AgentErrorCode::NotAdmitted,
            message: format!("{message} Nothing was started; try again later."),
            retryable: false,
            reason: Some(reason),
        })
    }
}

/// The new Session's settings from the input and the caller's working Turn.
fn plan(
    state: &State,
    scope: &CallerScope,
    caller_turn: bytebite_code_contracts::Turn,
    start: &StartSessionCall,
    delegated: bool,
) -> Result<Plan, AgentCallFailure> {
    let caller = &state
        .sessions
        .get(&scope.session_id)
        .ok_or_else(caller_not_active)?
        .summary;
    let instance = start
        .provider_instance
        .clone()
        .unwrap_or_else(|| caller.provider_instance.clone());
    let same_instance = instance == caller.provider_instance;
    let (Some(provider), Some(descriptor)) = (
        state.providers.adapter(&instance),
        state.providers.descriptor(&instance),
    ) else {
        return Err(provider_unavailable(
            "There is no such provider instance. Call capabilities for the available ones.",
        ));
    };
    if provider.is_user_compaction_command(&start.message, true) {
        return Err(invalid("Only the user can request compaction."));
    }
    // A recheck clears the catalog it replaces, so while one runs there is
    // nothing to choose from: the user's first message waits for it too.
    let check = state.provider_checks.get(&instance);
    let models: &[ModelInfo] = match check {
        Some(check) if check.checking => {
            return Err(provider_unavailable(
                "The app is checking that provider. Try again in a moment, or call \
                 capabilities for the available providers.",
            ));
        }
        Some(check) if check.availability.is_some() && check.error.is_none() => check
            .availability
            .as_ref()
            .map_or(&[][..], |availability| &availability.models),
        _ => {
            return Err(provider_unavailable(format!(
                "{} Call capabilities for the available providers.",
                check
                    .and_then(|check| check.error.clone())
                    .unwrap_or_else(|| "That provider has not passed its check.".into())
            )));
        }
    };
    let hidden = hidden_models::of(state, &instance);
    let inherited = &caller_turn.model_selection;
    let (model, info) = match &start.model {
        Some(model) => match models.iter().find(|info| &info.id == model) {
            Some(info) if hidden.hides(info) => return Err(model_unavailable(HIDDEN)),
            Some(info) => (model.clone(), Some(info)),
            None => {
                return Err(model_unavailable(
                    "That model is not offered there. Call capabilities for the available models.",
                ));
            }
        },
        None if same_instance && hidden_models::hides(&hidden, models, &inherited.model) => {
            return Err(model_unavailable(HIDDEN));
        }
        None if same_instance => (
            inherited.model.clone(),
            models.iter().find(|info| info.id == inherited.model),
        ),
        None => match models.iter().find(|info| !hidden.hides(info)) {
            Some(info) => (info.id.clone(), Some(info)),
            None => {
                return Err(provider_unavailable(
                    "That provider offers no models. Call capabilities for the available ones.",
                ));
            }
        },
    };
    let inherited = &model_modes::for_new_session(inherited, info);
    let effort = effort(info, inherited, start.effort.as_ref())?;
    // A caller in Plan has the narrowest ceiling, so its Session starts in
    // Plan at the narrowest runtime mode the target offers.
    let caller_level = caller_level(
        state,
        &caller.provider_instance,
        caller_turn.work_modes.as_ref(),
    );
    let interaction_mode = caller_interaction(
        state,
        &caller.provider_instance,
        caller_turn.work_modes.as_ref(),
    );
    let escalation = |message: &str| -> AgentCallFailure {
        AgentCallError::new(AgentErrorCode::PermissionEscalationDenied, message).into()
    };
    let allowed_mode = |level| {
        !wider(Some(level), caller_level)
            && !(delegated && level == bytebite_code_contracts::PermissionLevel::ApprovalRequired)
    };
    let modes = match provider.work_mode_catalog() {
        None if start.permission_level.is_some() => {
            return Err(invalid(
                "That provider has no permission levels; leave `permission_level` out.",
            ));
        }
        None if wider(None, caller_level) || interaction_mode == InteractionMode::Plan => {
            return Err(escalation(
                "That provider cannot be held to your permission level or Plan.",
            ));
        }
        None => None,
        Some(catalog) => {
            let runtime_mode = match &start.permission_level {
                Some(asked) => {
                    let mode = catalog
                        .runtime_modes
                        .iter()
                        .find(|mode| &mode.id == asked)
                        .ok_or_else(|| {
                            invalid(
                                "That permission level is not offered there. Call capabilities for the provider's levels.",
                            )
                        })?;
                    if !allowed_mode(mode.level) {
                        return Err(escalation(
                            "Choose a permission no wider than yours. Delegated tasks cannot use Ask.",
                        ));
                    }
                    mode.id.clone()
                }
                None => {
                    let own = caller_turn
                        .work_modes
                        .as_ref()
                        .map(|modes| modes.runtime_mode.as_str());
                    let allowed = || {
                        catalog
                            .runtime_modes
                            .iter()
                            .filter(|mode| allowed_mode(mode.level))
                    };
                    // The caller's own mode where offered, else the broadest
                    // one no wider than it.
                    allowed()
                        .find(|mode| same_instance && Some(mode.id.as_str()) == own)
                        .or_else(|| allowed().max_by_key(|mode| rank(mode.level)))
                        .map(|mode| mode.id.clone())
                        .ok_or_else(|| {
                            escalation(
                                "No compatible permission mode. Choose a provider with Read only for restricted tasks.",
                            )
                        })?
                }
            };
            if interaction_mode == InteractionMode::Plan && !catalog.supports_plan {
                return Err(escalation(
                    "You work in Plan and that provider has no Plan; choose a provider that does.",
                ));
            }
            Some(WorkModes {
                runtime_mode,
                interaction_mode,
            })
        }
    };
    // A Session in a ready linked worktree shares it; the new Session did not make it.
    let worktree = caller
        .worktree
        .as_ref()
        .filter(|binding| binding.state == SessionWorktreeState::Ready)
        .map(|binding| {
            Box::new(SessionWorktree {
                provenance: WorktreeProvenance::Reused,
                ..(**binding).clone()
            })
        });
    Ok(Plan {
        caller_turn: caller_turn.id,
        fences: AdmissionFences::capture(state, &instance),
        home: None,
        provider_instance: instance,
        provider: provider.for_turn(),
        selection: ModelSelection {
            provider: descriptor.name,
            model,
            effort,
            modes: vec![],
        },
        listed: info.cloned(),
        modes,
        project_id: caller.project_id.clone(),
        workspace: caller.workspace.clone(),
        worktree,
        title: start
            .title
            .as_ref()
            .map(|title| title.trim().to_string())
            .unwrap_or_else(|| session_title::fallback(&start.message)),
    })
}

/// The new Session's effort, resolved as the user's own selection is
/// (`draft::select`), so the target never receives an effort it cannot run:
/// Claude Code and Antigravity fail a Turn without one. An explicit effort
/// must be one the model offers; an inherited one it does not offer steps
/// to the model's default. A model that offers no effort (OpenCode's until
/// a Session reports them) runs without one. A model missing from the
/// catalog (only the caller's own, inherited) lists no efforts, so only the
/// effort the caller's Turn already runs it with is known to work.
fn effort(
    info: Option<&ModelInfo>,
    inherited: &ModelSelection,
    asked: Option<&String>,
) -> Result<Option<String>, AgentCallFailure> {
    if asked.is_some_and(|asked| asked == PERSISTENT_EFFORT) {
        return Err(model_unavailable(
            "Only the user can choose the persistent effort. Name another from capabilities.",
        ));
    }
    let Some(info) = info else {
        return match asked {
            Some(asked) if Some(asked) != inherited.effort.as_ref() => Err(model_unavailable(
                "Your model is not in the provider's catalog, so only your own effort is known \
                 to work with it. Leave `effort` out, or name a model from capabilities.",
            )),
            _ => Ok(inherited.effort.clone()),
        };
    };
    let offered = |effort: &String| info.efforts.contains(effort);
    let effort = match asked {
        Some(asked) => Some(asked.clone()),
        // As `draft::select`: a model that offers no effort runs without one.
        None if info.efforts.is_empty() => return Ok(None),
        None => inherited.effort.clone().filter(offered).or_else(|| {
            automatic_effort(Some(&info.default_effort), &info.efforts).map(str::to_owned)
        }),
    };
    match effort {
        Some(effort) if offered(&effort) => Ok(Some(effort)),
        _ if info.efforts.is_empty() => Err(model_unavailable(
            "That model offers no effort; leave `effort` out.",
        )),
        _ => Err(model_unavailable(format!(
            "That model offers the efforts {}.",
            agent_efforts(info).join(", ")
        ))),
    }
}

/// The efforts an agent may name: Persistent runs on by itself for as long as
/// it finds work, so only the user chooses it.
pub(super) fn agent_efforts(model: &ModelInfo) -> Vec<String> {
    let mut efforts = model.efforts.clone();
    efforts.retain(|effort| effort != PERSISTENT_EFFORT);
    efforts
}

/// The digest of everything but the `request_id` itself, which tells a
/// retry of the same call from new work under the same id.
fn digest(start: &StartSessionCall) -> String {
    let input = StartSessionCall {
        request_id: None,
        ..start.clone()
    };
    let encoded = serde_json::to_vec(&input).unwrap_or_default();
    Sha256::digest(&encoded)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn provider_unavailable(message: impl Into<String>) -> AgentCallFailure {
    AgentCallError::new(AgentErrorCode::ProviderUnavailable, message).into()
}

fn model_unavailable(message: impl Into<String>) -> AgentCallFailure {
    AgentCallError::new(AgentErrorCode::ModelUnavailable, message).into()
}
