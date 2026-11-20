use super::*;

struct QueueKickCompletion(watch::Sender<bool>);

impl Drop for QueueKickCompletion {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

impl Engine {
    pub(super) fn decide_queue_command(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        command: sphyrna_queue::Command,
    ) -> Option<Effect> {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        if (state
            .providers
            .is_retired(&session.summary.provider_instance)
            || (session.summary.provider_config_home.is_some()
                && state
                    .providers
                    .for_saved_session(&session.summary)
                    .is_none()))
            && matches!(
                &command,
                sphyrna_queue::Command::Enqueue { .. } | sphyrna_queue::Command::Resume
            )
        {
            receipt.error = Some("The original provider instance is unavailable".into());
            return None;
        }
        if let sphyrna_queue::Command::Remove { entry_id, .. } = &command
            && steering::pending_queue_message(&session.summary, entry_id)
        {
            receipt.error = Some("Wait for the steering request for this message to settle".into());
            return None;
        }
        let latest = session.detail.turns.last();
        let models = if let Some(next) = &session.summary.next_model_selection {
            if let sphyrna_queue::Command::Enqueue { selection, .. } = &command
                && selection != next
            {
                receipt.error =
                    Some("The next model selection changed; queue the message again".into());
                return None;
            }
            provider_checks::session_catalog(state, &session.summary)
                .map(|(availability, _)| availability.models.as_slice())
        } else {
            state
                .setup
                .as_ref()
                .filter(|setup| {
                    setup.provider_instance == session.detail.provider_instance
                        && setup.provider == session.detail.provider
                })
                .and_then(|setup| setup.availability.as_ref())
                .map(|availability| availability.models.as_slice())
        };
        let enqueue = matches!(&command, sphyrna_queue::Command::Enqueue { .. });
        let catalog = enqueue
            .then(|| {
                state
                    .providers
                    .get(&session.detail.provider_instance)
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
        let proposal = match sphyrna_queue::decide(
            sphyrna_queue::Input {
                queue: &session.summary.queue,
                provider: &session.detail.provider,
                models,
                latest_status: latest.map(|turn| turn.status),
                runtime_mode: label
                    .as_deref()
                    .or_else(|| latest.map(|turn| turn.runtime_mode.as_str())),
                work_modes: modes.as_ref(),
            },
            command,
        ) {
            Ok(proposal) => proposal,
            Err(error) => {
                receipt.error = Some(error.into());
                return None;
            }
        };
        if enqueue
            && state
                .providers
                .get(&session.detail.provider_instance)
                .is_some()
            && !Self::valid_work_modes(
                state,
                &session.detail.provider_instance,
                session.summary.next_work_modes.as_ref(),
            )
        {
            receipt.error = Some("The selected work mode is no longer supported".into());
            return None;
        }
        let mut summary = session.summary.clone();
        summary.queue = proposal.queue;
        if let Some(timestamp) = proposal.last_activity_at_ms {
            summary.last_activity_at_ms = timestamp;
        }
        changes.push(EntityUpdate::SessionChanged { session: summary });
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        proposal.effect.map(|effect| match effect {
            sphyrna_queue::Effect::Kick => Effect::KickQueue { session_id },
        })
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
        let (
            entry_id,
            generation,
            check_generation,
            binding_revision,
            provider_instance,
            provider,
            admission,
        ) = {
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
            let Some(owner) = state.providers.for_saved_session(&session.summary) else {
                let mut summary = session.summary.clone();
                summary.queue = sphyrna_queue::paused(
                    &summary.queue,
                    "The original provider instance is unavailable".into(),
                );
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
            } else if entry
                .attachments
                .as_ref()
                .is_some_and(|inputs| !inputs.is_empty())
                && !owner.descriptor().capabilities.attachments
            {
                Some("The original provider cannot send the queued attachments.".into())
            } else if !workspace.is_dir()
                || std::fs::canonicalize(&workspace).ok().as_ref() != Some(&workspace)
            {
                Some("The Session workspace no longer exists or has changed".into())
            } else {
                None
            };
            if let Some(reason) = unavailable {
                let mut summary = session.summary.clone();
                summary.queue = sphyrna_queue::paused(&summary.queue, reason);
                Self(inner.clone()).transition(
                    &mut state,
                    vec![EntityUpdate::SessionChanged { session: summary }],
                    None,
                    true,
                );
                return;
            }
            let provider = owner.for_turn();
            let binding_revision = state
                .providers
                .binding_revision(&provider_instance)
                .map(str::to_owned);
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
                binding_revision,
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
                    model_selection: None,
                    binding_revision,
                    work_modes: None,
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
            binding_revision,
            generation,
            check_generation,
            provider_instance,
            provider,
            result,
            ..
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
        let head = &session.summary.queue.entries[0];
        let attached = if let Some(expected) = &head.attachments {
            if !provider.descriptor().capabilities.attachments {
                Err("The original provider cannot send the queued attachments.".into())
            } else {
                attachments::load(
                    &state,
                    Some(&session_id),
                    Some(&entry_id),
                    &expected
                        .iter()
                        .map(|attachment| attachment.id.clone())
                        .collect::<Vec<_>>(),
                    &head.text,
                )
                .and_then(|loaded| {
                    if loaded.metadata == *expected {
                        Ok(loaded.input)
                    } else {
                        Err("The queued attachment metadata changed.".into())
                    }
                })
            }
        } else {
            Ok(vec![])
        };
        let refusal = if state
            .setup
            .as_ref()
            .is_some_and(|setup| setup.provider_instance == provider_instance)
            && generation != state.setup_generation
        {
            Some("Provider setup changed while checking its version".into())
        } else if binding_revision.as_deref()
            != state.providers.binding_revision(&provider_instance)
        {
            Some("Provider profile changed while checking its version".into())
        } else if let Some(error) = &state.runtime_recovery_error {
            Some(error.clone())
        } else if let Err(error) = &result {
            self.record_local_error(LocalError::ProviderAdmission(ErrorProvider::from_name(
                &session.summary.provider,
            )));
            Some(format!("Provider version check failed: {error}"))
        } else if let Ok(Some(version)) = &result
            && !version.tested
            && !state.version_acknowledged(&provider_instance, &version.version)
        {
            Some("Acknowledge the untested provider version before resuming".into())
        } else if state
            .providers
            .for_saved_session(&session.summary)
            .is_none()
        {
            Some("The original provider instance is unavailable".into())
        } else if !Self::valid_work_modes(
            &state,
            &provider_instance,
            session
                .summary
                .queue
                .entries
                .first()
                .and_then(|entry| entry.work_modes.as_ref()),
        ) {
            Some("The queued work mode is no longer supported".into())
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
        if let Some(reason) = refusal.or_else(|| attached.as_ref().err().cloned()) {
            let mut summary = session.summary.clone();
            summary.queue = sphyrna_queue::paused(&summary.queue, reason);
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
        let (queue, entry, turn_position, item_position) = match sphyrna_queue::prepare_dispatch(
            &session.summary.queue,
            session.next_turn,
            session.next_item,
        ) {
            sphyrna_queue::Dispatch::Pause(queue) => {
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
            sphyrna_queue::Dispatch::Start {
                queue,
                message,
                turn_position,
                item_position,
            } => (queue, *message, turn_position, item_position),
        };
        let mut summary = session.summary.clone();
        summary.queue = queue;
        let reference = session
            .detail
            .provider_conversation_reference
            .clone()
            .unwrap();
        let timestamp = now();
        let turn_id = id();
        let modes = entry.work_modes.clone().or_else(|| {
            state
                .providers
                .get(&provider_instance)
                .and_then(|p| p.work_mode_catalog())
                .map(|c| c.default_modes)
        });
        let turn = Turn {
            automatic_restart_chain: None,
            work_modes: modes.clone(),
            position: turn_position,
            id: turn_id.clone(),
            session_id: session_id.clone(),
            model_selection: entry.model_selection.clone(),
            resolved_model: None,
            progress: None,
            runtime_mode: entry.runtime_mode,
            status: TurnStatus::Working,
            error: None,
            started_at_ms: timestamp,
            settled_at_ms: None,
        };
        let item = Item {
            attachments: entry.attachments.clone(),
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
            attachments: attached.expect("attachment refusal was handled"),
            work_modes: modes,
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
                    model_selection: None,
                    binding_revision,
                    work_modes: None,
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
