use super::admission::{AdmissionPath, AdmissionVerdict, CheckedStart, Obstacle};
use super::command_decision::{AfterCommit, Decision, QueuedAdmissions, Refused};
use super::turn_start::{NewTurn, RuntimeModeLabel, StartedTurn};
use super::{
    AdmissionFences, AdmissionResult, Effect, Engine, Inner, PreparedVersion, State,
    StoreRuntimeRegistry, attachments, now, provider_checks, steering,
};
use bytebite_code_contracts::{CommandRefusal, EntityUpdate, SessionWorktreeState, TurnStatus};
use bytebite_code_provider::RuntimeRegistry;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use tokio::sync::watch;

struct QueueKickCompletion(watch::Sender<bool>);

impl Drop for QueueKickCompletion {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

impl Engine {
    /// The queue head remains the durable input until this exact Turn
    /// produces evidence. A crash before this transaction can only replay it.
    pub(super) fn confirm_delivery(
        &self,
        state: &mut State,
        session_id: &str,
        turn_id: &str,
    ) -> bool {
        use super::provider_runtime::DeliveryWindow;
        if let Some(attachment) = state
            .runtime_mut(session_id)
            .and_then(|runtime| runtime.attachment.as_mut())
        {
            match &mut attachment.delivery_window {
                DeliveryWindow::Settings | DeliveryWindow::AwaitingPrompt => return true,
                DeliveryWindow::PossibleWake { work } => {
                    *work = true;
                    return true;
                }
                DeliveryWindow::Open => {}
            }
        }
        if let Some(turn) = state.runtime_turn_mut(session_id)
            && turn.id == turn_id
        {
            turn.confirmed_work = true;
        }
        let Some(session) = state.sessions.get(session_id) else {
            return true;
        };
        let Some(entry) = session.summary.queue.entries.first().filter(|entry| {
            entry.delivery_turn_id.as_deref() == Some(turn_id)
                // Stop holds subsequent inputs. Evidence for this exact
                // delivery still retires the head while the Turn stops.
                && session.summary.latest_turn_status.is_active()
                && session
                    .detail
                    .turns
                    .last()
                    .is_some_and(|turn| turn.id == turn_id)
        }) else {
            return true;
        };
        let tasks = match &entry.delegated_task_ids {
            None => vec![],
            Some(ids) => match super::delegated_tasks::pushed(state, &entry.id, ids) {
                Ok(tasks) => tasks,
                Err(error) => {
                    self.fail_storage_read(state, &error);
                    return false;
                }
            },
        };
        let mut summary = session.summary.clone();
        let notice = summary.queue.entries.remove(0).child_request_id;
        let records = super::history_store::AgentRecords {
            request: None,
            tasks,
        };
        if !self.transition_recording(
            state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            true,
            Some(&records),
        ) {
            return false;
        }
        if let Some(request) = notice {
            state.reported_requests.report(session_id, &request);
        }
        true
    }

    pub(super) fn decide_queue_command(
        &self,
        state: &State,
        session_id: String,
        command: bytebite_code_queue::Command,
    ) -> Result<Decision, Refused> {
        let session = state.sessions.get(&session_id).ok_or("Session not found")?;
        if state.deleting_sessions.contains(&session_id) {
            return Err((
                Some(CommandRefusal::SessionDeleting),
                "This session is being deleted",
            )
                .into());
        }
        if session.summary.fork.is_some()
            && session.summary.provider_conversation_reference.is_none()
        {
            return Err((
                Some(CommandRefusal::ForkNotStarted),
                "Wait until the fork has started to queue a message.",
            )
                .into());
        }
        if session.summary.external_origin.is_some() {
            return Err("This import has no confirmed provider connection for queued work".into());
        }
        // A queued message starts only in a ready worktree; one queued while it
        // is created would be stranded if creation failed or stopped (GEN-74).
        if matches!(&command, bytebite_code_queue::Command::Enqueue { .. })
            && session
                .summary
                .worktree
                .as_ref()
                .is_some_and(|worktree| worktree.state != SessionWorktreeState::Ready)
        {
            return Err("Wait until the worktree is created to queue a message".into());
        }
        if matches!(&command, bytebite_code_queue::Command::Enqueue { .. }) {
            state.admit_while_updating(&session.summary.provider_instance)?;
        }
        // The saved binding's folders are checked by the queue head's
        // admission, off the engine lock; a stalled mount must not hold it.
        if state
            .providers
            .is_retired(&session.summary.provider_instance)
            && matches!(
                &command,
                bytebite_code_queue::Command::Enqueue { .. } | bytebite_code_queue::Command::Resume
            )
        {
            return Err((
                Some(CommandRefusal::ProviderInstanceUnavailable),
                "The original provider instance is unavailable",
            )
                .into());
        }
        if let bytebite_code_queue::Command::Remove { entry_id, .. }
        | bytebite_code_queue::Command::Edit { entry_id, .. } = &command
            && steering::pending_queue_message(&session.summary, entry_id)
        {
            return Err((
                Some(CommandRefusal::SteerSettling),
                "Wait for the steering request for this message to settle",
            )
                .into());
        }
        let latest = session.detail.turns.last();
        if let bytebite_code_queue::Command::Remove { entry_id, .. } = &command
            && let Some(turn) = latest.filter(|turn| turn.status.is_active())
            && session.summary.queue.entries.iter().any(|entry| {
                &entry.id == entry_id && entry.delivery_turn_id.as_ref() == Some(&turn.id)
            })
        {
            return Err((
                Some(CommandRefusal::DeliveryStarting),
                "This delivery is already starting",
            )
                .into());
        }
        if let bytebite_code_queue::Command::Enqueue {
            stopping_turn_id: Some(expected),
            ..
        } = &command
            && latest.map(|turn| &turn.id) != Some(expected)
        {
            return Err("The active turn changed. Queue the message again.".into());
        }
        let models = if let Some(next) = &session.summary.next_model_selection {
            if let bytebite_code_queue::Command::Enqueue { selection, .. } = &command
                && selection != next
            {
                return Err("The next model selection changed; queue the message again".into());
            }
            provider_checks::session_catalog(state, &session.summary)
                .map(|(availability, _)| availability.models.as_slice())
        } else {
            state
                .draft
                .as_ref()
                .filter(|draft| {
                    draft.provider_instance == session.summary.provider_instance
                        && draft.provider == session.summary.provider
                })
                .and_then(|draft| draft.availability.as_ref())
                .map(|availability| availability.models.as_slice())
        };
        let enqueue = matches!(&command, bytebite_code_queue::Command::Enqueue { .. });
        let catalog = enqueue
            .then(|| {
                state
                    .providers
                    .adapter(&session.summary.provider_instance)
                    .and_then(|provider| provider.work_mode_catalog())
            })
            .flatten();
        let modes = enqueue
            .then(|| {
                session.summary.next_work_modes.clone().or_else(|| {
                    catalog
                        .as_ref()
                        .map(|catalog| catalog.default_modes.clone())
                })
            })
            .flatten();
        let label = modes
            .as_ref()
            .and_then(|modes| catalog.as_ref().and_then(|catalog| catalog.label(modes)));
        // A paused, removed or edited message must not start from a check begun before.
        let cancelled = match &command {
            bytebite_code_queue::Command::Pause => Some(QueuedAdmissions::All),
            bytebite_code_queue::Command::Remove { entry_id, .. }
            | bytebite_code_queue::Command::Edit { entry_id, .. } => {
                Some(QueuedAdmissions::Entry(entry_id.clone()))
            }
            _ => None,
        };
        let proposal = bytebite_code_queue::decide(
            bytebite_code_queue::Input {
                queue: &session.summary.queue,
                provider: &session.summary.provider,
                models,
                latest_status: latest.map(|turn| turn.status),
                runtime_mode: label
                    .as_deref()
                    .or_else(|| latest.map(|turn| turn.runtime_mode.as_str())),
                work_modes: modes.as_ref(),
            },
            command,
        )?;
        if enqueue
            && state
                .providers
                .adapter(&session.summary.provider_instance)
                .is_some()
            && !Self::valid_work_modes(
                state,
                &session.summary.provider_instance,
                session.summary.next_work_modes.as_ref(),
            )
        {
            return Err("The selected work mode is no longer supported".into());
        }
        let mut summary = session.summary.clone();
        summary.queue = proposal.queue;
        if let Some(timestamp) = proposal.last_activity_at_ms {
            summary.last_activity_at_ms = timestamp;
        }
        Ok(Decision {
            changes: vec![EntityUpdate::SessionChanged { session: summary }],
            after: AfterCommit {
                cancel_admissions: cancelled.map(|which| (session_id.clone(), which)),
                ..Default::default()
            },
            effect: proposal.effect.map(|effect| match effect {
                bytebite_code_queue::Effect::Kick => Effect::KickQueue { session_id },
            }),
            ..Default::default()
        })
    }

    /// Queue the user's own message, which is new work in its Session.
    pub(super) fn queue_message(
        &self,
        state: &State,
        session_id: String,
        message: bytebite_code_queue::Command,
    ) -> Result<Decision, Refused> {
        let mut decision = self.decide_queue_command(state, session_id.clone(), message)?;
        decision.after.new_work = Some(session_id);
        Ok(decision)
    }

    pub(super) fn publish_queue_waiting_change(
        &self,
        state: &mut State,
        session_id: String,
        was_waiting: bool,
    ) {
        if state
            .sessions
            .get(&session_id)
            .is_some_and(|session| session.summary.queue.entries.is_empty())
            && let Some(attachment) = state
                .runtime_mut(&session_id)
                .and_then(|runtime| runtime.attachment.as_mut())
        {
            attachment.queue_waits_for_tasks = false;
        }
        if state.waiting_for_background_tasks(&session_id) != was_waiting {
            let runtime_present = state.runtime_blocks(&session_id);
            self.publish_control(state, session_id, runtime_present);
        }
    }

    pub(super) fn schedule_queue(&self, state: &mut State, session_id: String) {
        if state.closing {
            return;
        }
        state.queue_kicks.retain(|finished| !*finished.borrow());
        let (completion, finished) = watch::channel(false);
        state.queue_kicks.push(finished);
        let engine = Arc::downgrade(&self.0);
        tokio::task::spawn_blocking(move || {
            let _completion = QueueKickCompletion(completion);
            Self::start_queued(engine, session_id);
        });
    }

    fn start_queued(engine: Weak<Inner>, session_id: String) {
        let Some(inner) = engine.upgrade() else {
            return;
        };
        #[cfg(test)]
        {
            let hook = inner.queue_start_hook.lock().unwrap().clone();
            if let Some(hook) = hook {
                hook();
            }
        }
        let (entry_id, fences, workspace, provider_instance, provider, admission) = {
            let Ok(mut state) = inner.lock_state() else {
                return;
            };
            let Some(session) = state.sessions.get(&session_id) else {
                return;
            };
            if state.closing
                || Self::storage_failed(&state)
                || session.summary.side_chat_expires_at_ms.is_some()
                || session.summary.queue.paused
                || session
                    .detail
                    .turns
                    .last()
                    .is_some_and(|turn| turn.status.is_active())
                || state.runtime_blocks(&session_id)
                || state.deleting_sessions.contains(&session_id)
                // The head waits for a branch switch; its end kicks the queue.
                || state
                    .admit_during_branch_switch(&session.summary.workspace)
                    .is_err()
            {
                return;
            }
            let Some(entry) = session.summary.queue.entries.first() else {
                return;
            };
            let entry_id = entry.id.clone();
            if state.admissions.values().any(|admission| {
                !*admission.cancel.borrow()
                    && admission
                        .queued
                        .as_ref()
                        .is_some_and(|(session, head)| session == &session_id && head == &entry_id)
            }) {
                return;
            }
            let provider_instance = session.summary.provider_instance.clone();
            let workspace = PathBuf::from(&session.summary.workspace);
            let obstacle = if let Err(message) = state.admit_while_updating(&provider_instance) {
                Some(Obstacle::ProviderUpdating(message))
            } else if state
                .providers
                .adapter(&session.summary.provider_instance)
                .is_none()
            {
                Some(Obstacle::ProviderInstanceUnavailable)
            } else {
                state
                    .runtime_recovery_error
                    .as_ref()
                    .map(|error| Obstacle::RecoveryFailed(error.to_string()))
            };
            if let Some(obstacle) = obstacle {
                Self(inner.clone()).hold_queue_head(
                    &mut state,
                    &session_id,
                    AdmissionPath::QueueHead.decide(obstacle),
                );
                return;
            }
            let Some(owner) = state.providers.adapter(&session.summary.provider_instance) else {
                return;
            };
            // Older stores may contain an agent message that would be
            // interpreted as a command. Keep it recoverable without starting it.
            let unavailable = if entry.sender_session_id.is_some()
                && owner.is_user_compaction_command(
                    &entry.text,
                    entry.attachments.as_ref().is_none_or(Vec::is_empty)
                        && entry.skills.as_ref().is_none_or(Vec::is_empty),
                ) {
                Some(
                    "Only the user can request compaction. Edit or remove the queued message."
                        .into(),
                )
            } else if entry
                .attachments
                .as_ref()
                .is_some_and(|inputs| !inputs.is_empty())
                && !owner.descriptor().capabilities.attachments
            {
                Some("The original provider cannot send the queued attachments.".into())
            } else {
                None
            };
            if let Some(reason) = unavailable {
                let mut summary = session.summary.clone();
                summary.queue = bytebite_code_queue::paused(&summary.queue, reason);
                Self(inner.clone()).transition(
                    &mut state,
                    vec![EntityUpdate::SessionChanged { session: summary }],
                    None,
                    true,
                );
                return;
            }
            let provider = owner.for_turn();
            let fences = AdmissionFences::capture(&state, &provider_instance);
            let registry: Arc<dyn RuntimeRegistry> = Arc::new(StoreRuntimeRegistry::new(
                engine.clone(),
                provider_instance.clone(),
            ));
            #[cfg(feature = "measure")]
            super::measurement::record_event(
                "send.versionProbe.start",
                None,
                Some(&session_id),
                None,
                Some(serde_json::json!({ "queueEntryId": entry_id })),
            );
            let admission = Self::begin_admission(
                &mut state,
                engine.clone(),
                provider.clone(),
                workspace.clone(),
                Some(registry),
                Some(&session_id),
                Some((session_id.clone(), entry_id.clone())),
            );
            (
                entry_id,
                fences,
                workspace,
                provider_instance,
                provider,
                admission,
            )
        };
        // A slow provider check must not keep the engine's store ownership alive
        // after shutdown. Reacquire the engine only after the check returns.
        drop(inner);
        let (guard, result) = match admission {
            Ok((guard, worker)) => (Some(guard), Self::finish_admission(worker)),
            Err(error) => (None, AdmissionResult::Unavailable(error)),
        };
        #[cfg(feature = "measure")]
        super::measurement::record_event(
            "send.versionProbe.end",
            None,
            Some(&session_id),
            None,
            Some(serde_json::json!({
                "queueEntryId": entry_id,
                "result": result.measured_label(),
            })),
        );
        if let Some(inner) = engine.upgrade() {
            Self(inner).start_queued_prepared(
                session_id,
                entry_id,
                guard.as_ref(),
                PreparedVersion {
                    workspace,
                    model_selection: None,
                    work_modes: None,
                    fences,
                    provider_instance,
                    provider,
                    result,
                    generate_title: true,
                },
            );
        }
        drop(guard);
    }

    /// Apply a queue-head verdict: a wait leaves the queue as it is; a pause
    /// keeps the head and records the reason until Resume. True once a pause
    /// is committed.
    fn hold_queue_head(
        &self,
        state: &mut State,
        session_id: &str,
        verdict: AdmissionVerdict,
    ) -> bool {
        let AdmissionVerdict::Pause(reason) = verdict else {
            return false;
        };
        let Some(session) = state.sessions.get(session_id) else {
            return false;
        };
        let mut summary = session.summary.clone();
        summary.queue = bytebite_code_queue::paused(&summary.queue, reason);
        self.transition(
            state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            true,
        )
    }

    fn start_queued_prepared(
        &self,
        session_id: String,
        entry_id: String,
        guard: Option<&super::AdmissionGuard>,
        prepared: PreparedVersion,
    ) {
        let PreparedVersion {
            fences,
            provider_instance,
            provider,
            result,
            ..
        } = &prepared;
        let images = self.queued_images(&session_id, &entry_id);
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if let Some(admission) = guard.and_then(|guard| state.admissions.get_mut(&guard.id)) {
            // A later kick may retry a waiting head after this verdict.
            admission.queued = None;
            if *admission.cancel.borrow() {
                return;
            }
        }
        let Some(session) = state.sessions.get(&session_id) else {
            return;
        };
        if state.closing
            || Self::storage_failed(&state)
            || session.summary.queue.paused
            || state.runtime_blocks(&session_id)
            || state.deleting_sessions.contains(&session_id)
            || session.summary.provider_instance != *provider_instance
            || state
                .admit_during_branch_switch(&session.summary.workspace)
                .is_err()
            || session
                .detail
                .turns
                .last()
                .is_some_and(|turn| turn.status.is_active())
            || session
                .summary
                .queue
                .entries
                .first()
                .is_none_or(|entry| entry.id != entry_id)
        {
            return;
        }
        // A child's Request notice starts only while its Request is open
        // and its task runs; otherwise it leaves and the next entry goes.
        if !super::child_request_notices::still_open(
            &state,
            &session_id,
            &session.summary.queue.entries[0],
        ) {
            self.drop_stale_notices(&mut state, &session_id);
            return;
        }
        let workspace = PathBuf::from(&session.summary.workspace);
        if workspace != prepared.workspace {
            self.hold_queue_head(
                &mut state,
                &session_id,
                AdmissionVerdict::Pause(
                    "The session workspace no longer exists or has changed".into(),
                ),
            );
            return;
        }
        let head = &session.summary.queue.entries[0];
        let mut delivering = vec![];
        let background = head.background_task_id.is_some();
        let prompt = match (
            head.background_task_id.as_deref(),
            head.delegated_task_ids.as_deref(),
        ) {
            (Some(id), _) => super::provider_continuation::queued_prompt(&state, &session_id, id),
            (None, Some(tasks)) => super::delegated_tasks::start_delivery(
                &state,
                &entry_id,
                tasks,
                head.possible_repeat == Some(true),
            )
            .map(|(prompt, tasks)| {
                delivering = tasks;
                prompt
            }),
            (None, None) => Ok(String::new()),
        };
        let continuation = match prompt {
            Ok(prompt) if background || !delivering.is_empty() => Some(prompt),
            Ok(_) => None,
            Err(reason) => {
                self.hold_queue_head(&mut state, &session_id, AdmissionVerdict::Pause(reason));
                return;
            }
        };
        let attached = if let Some(expected) = &head.attachments {
            if !provider.descriptor().capabilities.attachments {
                Err("The original provider cannot send the queued attachments.".into())
            } else {
                attachments::load_queued(
                    &state,
                    &session_id,
                    &entry_id,
                    expected,
                    &head.text,
                    &images,
                )
                .map(|loaded| loaded.input)
            }
        } else {
            Ok(vec![])
        };
        // A head with Skills resolves them in its own catalog; without a list
        // yet (after a restart) it starts the read and waits: the settled read,
        // or a catalog that turns out unreadable, kicks it again.
        let skills = match head.skills.as_deref() {
            None => Ok(Vec::new()),
            Some(skills) => {
                match state.resolve_skills(provider_instance, &session.summary.workspace, skills) {
                    super::command_catalog::SkillResolution::Ready(skills) => Ok(skills),
                    super::command_catalog::SkillResolution::Refused(reason) => Err(reason),
                    super::command_catalog::SkillResolution::Loading => {
                        let (instance, folder) =
                            (provider_instance.clone(), session.summary.workspace.clone());
                        self.ensure_command_catalog(&mut state, &instance, &folder);
                        return;
                    }
                }
            }
        };
        let obstacle = state
            .obstacle_after_check(&CheckedStart {
                path: AdmissionPath::QueueHead,
                fences,
                checked_instance: provider_instance,
                provider_instance,
                result,
                draft: Default::default(),
            })
            .or_else(|| {
                state
                    .providers
                    .adapter(&session.summary.provider_instance)
                    .is_none()
                    .then_some(Obstacle::ProviderInstanceUnavailable)
            });
        // An update that settled during the check already kicked the queue;
        // the head retries on the new version.
        let retry = matches!(obstacle, Some(Obstacle::UpdatedDuringCheck))
            && state.admit_while_updating(provider_instance).is_ok();
        let verdict = if let Some(obstacle) = obstacle {
            Some(self.decide_admission(
                AdmissionPath::QueueHead,
                obstacle,
                &session.summary.provider,
            ))
        } else {
            // Obstacles only a queued head meets, in the words of its pause.
            // Older versions could queue an agent's follow-up on a delegated
            // Session in Ask. A restart must not bypass today's admission rule.
            let delegated_ask = session.summary.delegated_by.is_some() && {
                session.summary.queue.entries.first().is_some_and(|entry| {
                    entry.sender_session_id.as_deref().is_some_and(|sender| {
                        // A child reporting to this Session is not assigning it new work.
                        state
                            .sessions
                            .get(sender)
                            .and_then(|s| s.summary.delegated_by.as_ref())
                            .is_none_or(|lineage| lineage.parent_session_id != session_id)
                    }) && super::agent_calls::permission_level(
                        &state,
                        provider_instance,
                        entry.work_modes.as_ref(),
                    ) == Some(bytebite_code_contracts::PermissionLevel::ApprovalRequired)
                })
            };
            let queued = if delegated_ask {
                Some("This delegated message uses Ask. Remove it and delegate again with a supported permission.".into())
            } else if !Self::valid_work_modes(
                &state,
                provider_instance,
                session
                    .summary
                    .queue
                    .entries
                    .first()
                    .and_then(|entry| entry.work_modes.as_ref()),
            ) {
                Some("The queued work mode is no longer supported".to_string())
            } else if session.summary.provider_conversation_reference.is_none() {
                Some("The provider conversation was not confirmed".into())
            } else {
                None
            };
            queued
                .or_else(|| attached.as_ref().err().cloned())
                .or_else(|| skills.as_ref().err().cloned())
                .map(AdmissionVerdict::Pause)
        };
        match verdict {
            None => {}
            Some(AdmissionVerdict::Wait) => {
                if retry {
                    self.schedule_queue(&mut state, session_id);
                }
                return;
            }
            Some(AdmissionVerdict::Pause(reason)) => {
                if self.hold_queue_head(&mut state, &session_id, AdmissionVerdict::Pause(reason))
                    && let AdmissionResult::Completed(Ok(Some(version))) = result
                {
                    self.observe_provider_version(
                        &mut state,
                        provider_instance,
                        fences.check_generation,
                        &version.version,
                    );
                }
                return;
            }
            // AdmissionPath::decide never refuses the queue head; were it to,
            // the head stays in place rather than panicking under the lock.
            Some(AdmissionVerdict::Refuse(_) | AdmissionVerdict::FailTurn(_)) => return,
        }
        // Without an obstacle the check completed and found no refusal.
        let AdmissionResult::Completed(result) = result else {
            return;
        };
        let Some(session) = state.sessions.get(&session_id) else {
            return;
        };
        let (queue, entry, turn_position, item_position) =
            match bytebite_code_queue::prepare_dispatch(
                &session.summary.queue,
                session.next_turn,
                session.next_item,
            ) {
                bytebite_code_queue::Dispatch::Pause(queue) => {
                    let mut summary = session.summary.clone();
                    summary.queue = queue;
                    self.transition(
                        &mut state,
                        vec![EntityUpdate::SessionChanged { session: summary }],
                        None,
                        true,
                    );
                    return;
                }
                bytebite_code_queue::Dispatch::Start {
                    queue,
                    message,
                    turn_position,
                    item_position,
                } => (queue, *message, turn_position, item_position),
            };
        let mut summary = session.summary.clone();
        summary.queue = queue;
        // The refusal above already requires a confirmed conversation.
        let Some(reference) = session.summary.provider_conversation_reference.clone() else {
            return;
        };
        let timestamp = now();
        let context_before = super::compaction::latest_context(session);
        // Keep the input durable through the gap between commit and prompt.
        let notice = entry.child_request_id.is_some();
        let attempt = (notice || !delivering.is_empty()).then(|| entry.clone());
        // A message a delegated child sent its parent reaches the provider
        // as the app's text naming its task (D-79); the Turn opens with
        // the message as written.
        let StartedTurn {
            turn,
            item,
            compaction,
            effect: mut start,
        } = self.start_turn(
            &state,
            NewTurn {
                compaction: None,
                context_before,
                background_task_id: entry.background_task_id,
                delegated_task_ids: (!delivering.is_empty()).then_some(delivering),
                session_id: session_id.clone(),
                turn_position,
                item_position,
                model_selection: entry.model_selection.clone(),
                work_modes: entry.work_modes,
                runtime_mode: RuntimeModeLabel::Chosen(entry.runtime_mode),
                provider_instance: provider_instance.clone(),
                workspace,
                opening_notice: continuation.as_ref().map(|_| entry.text.clone()),
                text: continuation.unwrap_or(entry.text),
                attachment_summaries: entry.attachments,
                // An attachment refusal returned above.
                attachment_input: attached.unwrap_or_default(),
                // So did a Skill refusal.
                skills: skills.unwrap_or_default(),
                conversation_reference: Some(reference),
                timestamp,
                sender_session_id: entry.sender_session_id,
                child_request: entry.child_request,
            },
        );
        if let Effect::Start { request, .. } = &mut start
            && !request.compaction
            && !notice
            && item.kind == bytebite_code_contracts::ItemKind::UserMessage
            && let Some(sender) = &item.sender_session_id
            && let Some(text) = super::delivery_push::from_child(
                &state,
                &session_id,
                sender,
                &item.text,
                &item.id,
                false,
            )
        {
            request.text = text;
        }
        if let Some(mut attempt) = attempt {
            attempt.delivery_turn_id = Some(turn.id.clone());
            if attempt.delegated_task_ids.is_some() {
                // Keep later settlements separate. A crash can no longer
                // distinguish a missed send from a lost confirmation.
                attempt.possible_repeat = Some(true);
            }
            summary.queue.entries.insert(0, attempt);
        }
        summary.latest_turn_status = TurnStatus::Working;
        summary.latest_turn_compaction = turn.compaction;
        summary.latest_turn_started_at_ms = Some(turn.started_at_ms);
        summary.limit = None;
        summary.latest_model_selection = entry.model_selection;
        summary.last_activity_at_ms = timestamp;
        let mut changes = vec![
            EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn,
            },
            EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            },
            EntityUpdate::SessionChanged { session: summary },
        ];
        if let Some(item) = compaction {
            changes.push(EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            });
        }
        if let Effect::Start { launch, .. } = &start
            && self.must_wait_for_background(&state, &session_id, launch, &prepared)
        {
            self.set_waiting_for_background(&mut state, &session_id, true);
            return;
        }
        if self.transition(&mut state, changes, None, true) {
            let observed_version = result
                .as_ref()
                .ok()
                .and_then(Option::as_ref)
                .map(|version| version.version.clone());
            let check_generation = fences.check_generation;
            let provider_instance = provider_instance.clone();
            self.execute(&mut state, start, Some(prepared));
            if let Some(version) = observed_version {
                self.observe_provider_version(
                    &mut state,
                    &provider_instance,
                    check_generation,
                    &version,
                );
            }
        }
    }
}
