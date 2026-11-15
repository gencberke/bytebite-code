use super::*;

struct QueueKickCompletion(watch::Sender<bool>);

impl Drop for QueueKickCompletion {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

impl Engine {
    pub(super) fn queue_message(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        text: String,
        selection: ModelSelection,
    ) -> Option<Effect> {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        if text.trim().is_empty() {
            receipt.error = Some("Enter a message".into());
            return None;
        }
        if selection.provider != session.detail.provider || selection.model.trim().is_empty() {
            receipt.error = Some("Choose a model for the Session's provider".into());
            return None;
        }
        if state
            .setup
            .as_ref()
            .is_some_and(|setup| setup.provider_instance == session.detail.provider_instance)
            && let Some(setup) = &state.setup
            && setup.provider == selection.provider
            && let Some(availability) = &setup.availability
            && !availability.models.iter().any(|model| {
                model.id == selection.model
                    && selection
                        .effort
                        .as_ref()
                        .is_none_or(|effort| model.efforts.contains(effort))
            })
        {
            receipt.error = Some("Choose a supported model and reasoning effort".into());
            return None;
        }
        let mut summary = session.summary.clone();
        summary.queue.entries.push(QueuedMessage {
            id: id(),
            text,
            model_selection: selection,
            runtime_mode: session
                .detail
                .turns
                .last()
                .expect("Session has a Turn")
                .runtime_mode
                .clone(),
        });
        summary.last_activity_at_ms = now();
        changes.push(EntityUpdate::SessionChanged { session: summary });
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        Some(Effect::KickQueue { session_id })
    }

    pub(super) fn remove_queued_message(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        message_id: String,
    ) -> Option<Effect> {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        let mut summary = session.summary.clone();
        let Some(index) = summary
            .queue
            .entries
            .iter()
            .position(|entry| entry.id == message_id)
        else {
            receipt.error = Some("Queued message not found or already dispatched".into());
            return None;
        };
        summary.queue.entries.remove(index);
        summary.last_activity_at_ms = now();
        changes.push(EntityUpdate::SessionChanged { session: summary });
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        Some(Effect::KickQueue { session_id })
    }

    pub(super) fn pause_queue(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
    ) {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return;
        };
        let mut summary = session.summary.clone();
        summary.queue.paused = true;
        summary.queue.pause_reason = Some("Paused by the user".into());
        changes.push(EntityUpdate::SessionChanged { session: summary });
        receipt.accepted = true;
        receipt.session_id = Some(session_id);
    }

    pub(super) fn resume_queue(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
    ) -> Option<Effect> {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        if session
            .detail
            .turns
            .last()
            .is_some_and(|turn| turn.status == TurnStatus::Stopping)
        {
            receipt.error = Some("Wait for Stop to settle before resuming the queue".into());
            return None;
        }
        let mut summary = session.summary.clone();
        summary.queue.paused = false;
        summary.queue.pause_reason = None;
        changes.push(EntityUpdate::SessionChanged { session: summary });
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        Some(Effect::KickQueue { session_id })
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
        let (entry_id, generation, check_generation, provider_instance, provider, admission) = {
            let mut state = inner.state.lock().unwrap();
            let Some(session) = state.sessions.get(&session_id) else {
                return;
            };
            if state.closing
                || Self::storage_failed(&state)
                || session.summary.queue.paused
                || session
                    .detail
                    .turns
                    .last()
                    .is_some_and(|turn| turn.status.is_active())
                || state.runtimes.contains_key(&session_id)
                || state.finishing_sessions.contains(&session_id)
            {
                return;
            }
            let Some(entry) = session.summary.queue.entries.first() else {
                return;
            };
            let entry_id = entry.id.clone();
            let provider_instance = session.detail.provider_instance.clone();
            let workspace = PathBuf::from(&session.detail.workspace);
            let Some(owner) = inner.providers.get(&provider_instance) else {
                let mut summary = session.summary.clone();
                summary.queue.paused = true;
                summary.queue.pause_reason =
                    Some("The original provider instance is unavailable".into());
                Self(inner.clone()).transition(
                    &mut state,
                    vec![EntityUpdate::SessionChanged { session: summary }],
                    None,
                    true,
                );
                return;
            };
            let unavailable = if let Some(error) = &state.runtime_recovery_error {
                Some(error.clone())
            } else if !workspace.is_dir()
                || std::fs::canonicalize(&workspace).ok().as_ref() != Some(&workspace)
            {
                Some("The Session workspace no longer exists or has changed".into())
            } else {
                None
            };
            if let Some(reason) = unavailable {
                let mut summary = session.summary.clone();
                summary.queue.paused = true;
                summary.queue.pause_reason = Some(reason);
                Self(inner.clone()).transition(
                    &mut state,
                    vec![EntityUpdate::SessionChanged { session: summary }],
                    None,
                    true,
                );
                return;
            }
            let provider = owner.for_turn();
            let generation = state.setup_generation;
            let check_generation = state
                .provider_check_generations
                .get(&provider_instance)
                .copied()
                .unwrap_or(0);
            let registry: Arc<dyn RuntimeRegistry> = Arc::new(StoreRuntimeRegistry::new(
                engine.clone(),
                provider_instance.clone(),
            ));
            let admission = Self::begin_admission(
                &mut state,
                engine.clone(),
                provider.clone(),
                workspace,
                Some(registry),
                Some((session_id.clone(), entry_id.clone())),
            );
            (
                entry_id,
                generation,
                check_generation,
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
        if let Some(inner) = engine.upgrade() {
            Self(inner).start_queued_prepared(
                session_id,
                entry_id,
                PreparedVersion {
                    generation,
                    check_generation,
                    provider_instance,
                    provider,
                    result,
                },
            );
        }
        drop(guard);
    }

    fn start_queued_prepared(
        &self,
        session_id: String,
        entry_id: String,
        prepared: PreparedVersion,
    ) {
        let PreparedVersion {
            generation,
            check_generation,
            provider_instance,
            provider,
            result,
        } = prepared;
        let result = match result {
            AdmissionResult::Completed(result) => result,
            AdmissionResult::Unavailable(error) => Err(error),
            AdmissionResult::Cancelled => return,
        };
        let mut state = self.0.state.lock().unwrap();
        let Some(session) = state.sessions.get(&session_id) else {
            return;
        };
        if state.closing
            || Self::storage_failed(&state)
            || session.summary.queue.paused
            || state.runtimes.contains_key(&session_id)
            || state.finishing_sessions.contains(&session_id)
            || session.detail.provider_instance != provider_instance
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
        let workspace = PathBuf::from(&session.detail.workspace);
        let refusal = if state
            .setup
            .as_ref()
            .is_some_and(|setup| setup.provider_instance == provider_instance)
            && generation != state.setup_generation
        {
            Some("Provider setup changed while checking its version".into())
        } else if let Some(error) = &state.runtime_recovery_error {
            Some(error.clone())
        } else if let Err(error) = &result {
            Some(format!("Provider version check failed: {error}"))
        } else if let Ok(Some(version)) = &result
            && !version.tested
            && !state.version_acknowledged(&provider_instance, &version.version)
        {
            Some("Acknowledge the untested provider version before resuming".into())
        } else if self.0.providers.get(&provider_instance).is_none() {
            Some("The original provider instance is unavailable".into())
        } else if session.detail.provider_conversation_reference.is_none() {
            Some("The provider conversation was not confirmed".into())
        } else if !workspace.is_dir()
            || std::fs::canonicalize(&workspace).ok().as_ref() != Some(&workspace)
        {
            Some("The Session workspace no longer exists or has changed".into())
        } else if state.workspace_busy(&session.detail.workspace) {
            Some("Another Turn is active or cleaning up in this workspace".into())
        } else {
            None
        };
        if let Some(reason) = refusal {
            let mut summary = session.summary.clone();
            summary.queue.paused = true;
            summary.queue.pause_reason = Some(reason);
            let mut changes = vec![EntityUpdate::SessionChanged { session: summary }];
            if let Ok(Some(version)) = &result
                && let Some(update) = provider_checks::note_version(
                    &mut state,
                    &provider_instance,
                    check_generation,
                    &version.version,
                )
            {
                changes.push(update);
            }
            if state
                .setup
                .as_ref()
                .is_some_and(|setup| setup.provider_instance == provider_instance)
                && generation == state.setup_generation
                && let Ok(Some(version)) = &result
                && let Some(mut setup) = state.setup.clone()
            {
                if setup
                    .availability
                    .as_ref()
                    .is_some_and(|availability| availability.version != version.version)
                {
                    setup.availability = None;
                    setup.selection = None;
                    setup.error = Some("Provider version changed; recheck is required".into());
                }
                setup.untested_version = (!version.tested).then(|| version.version.clone());
                setup.acknowledged_version = state
                    .version_acknowledged(&provider_instance, &version.version)
                    .then(|| version.version.clone());
                changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
            }
            self.transition(&mut state, changes, None, true);
            return;
        }
        let mut summary = session.summary.clone();
        let entry = summary.queue.entries.remove(0);
        let (Ok(turn_position), Ok(item_position)) = (
            u32::try_from(session.next_turn),
            u32::try_from(session.next_item),
        ) else {
            let mut summary = session.summary.clone();
            summary.queue.paused = true;
            summary.queue.pause_reason = Some("History position limit reached".into());
            self.transition(
                &mut state,
                vec![EntityUpdate::SessionChanged { session: summary }],
                None,
                true,
            );
            return;
        };
        let reference = session
            .detail
            .provider_conversation_reference
            .clone()
            .unwrap();
        let timestamp = now();
        let turn_id = id();
        let turn = Turn {
            position: turn_position,
            id: turn_id.clone(),
            session_id: session_id.clone(),
            model_selection: entry.model_selection.clone(),
            resolved_model: None,
            runtime_mode: entry.runtime_mode,
            status: TurnStatus::Working,
            error: None,
            started_at_ms: timestamp,
            settled_at_ms: None,
        };
        let item = Item {
            position: item_position,
            completed: true,
            id: id(),
            session_id: session_id.clone(),
            turn_id: turn_id.clone(),
            kind: ItemKind::UserMessage,
            text: entry.text.clone(),
            created_at_ms: timestamp,
            provider_reference: None,
            work: None,
        };
        summary.latest_turn_status = TurnStatus::Working;
        summary.latest_model_selection = entry.model_selection.clone();
        summary.last_activity_at_ms = timestamp;
        let request = StartRequest {
            workspace,
            text: entry.text,
            model_selection: entry.model_selection,
            conversation_reference: Some(reference),
            acknowledged_versions: state.acknowledged(&provider_instance),
            runtime_registry: Some(Arc::new(StoreRuntimeRegistry::new(
                Arc::downgrade(&self.0),
                provider_instance.clone(),
            ))),
        };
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
        if let Ok(Some(version)) = &result
            && let Some(update) = provider_checks::note_version(
                &mut state,
                &provider_instance,
                check_generation,
                &version.version,
            )
        {
            changes.push(update);
        }
        if state
            .setup
            .as_ref()
            .is_some_and(|setup| setup.provider_instance == provider_instance)
            && generation == state.setup_generation
            && let Ok(Some(version)) = &result
            && let Some(mut setup) = state.setup.clone()
            && setup
                .availability
                .as_ref()
                .is_some_and(|availability| availability.version != version.version)
        {
            setup.availability = None;
            setup.selection = None;
            setup.error = Some("Provider version changed; recheck is required".into());
            setup.untested_version = (!version.tested).then(|| version.version.clone());
            setup.acknowledged_version = state
                .version_acknowledged(&provider_instance, &version.version)
                .then(|| version.version.clone());
            changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
        }
        if self.transition(&mut state, changes, None, true) {
            self.execute(
                &mut state,
                Effect::Start {
                    session_id,
                    turn_id,
                    provider_instance: provider_instance.clone(),
                    request,
                },
                Some(PreparedVersion {
                    provider,
                    provider_instance,
                    generation,
                    check_generation,
                    result: AdmissionResult::Completed(result),
                }),
            );
        }
    }
}
