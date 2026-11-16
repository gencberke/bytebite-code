use super::*;

impl Engine {
    pub(super) fn send_message(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        text: String,
    ) -> Option<Effect> {
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(error.clone());
            return None;
        }
        if text.trim().is_empty() {
            receipt.error = Some("Enter a message".into());
            return None;
        }
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        if !session.summary.queue.entries.is_empty() {
            receipt.error =
                Some("Resume or remove queued messages before sending another message".into());
            return None;
        }
        let Some(reference) = &session.detail.provider_conversation_reference else {
            receipt.error = Some("This Session cannot be continued because its provider conversation was not confirmed. Start a new session.".into());
            return None;
        };
        if self
            .0
            .providers
            .get(&session.detail.provider_instance)
            .is_none()
        {
            receipt.error = Some("The original provider instance is unavailable".into());
            return None;
        }
        if session
            .detail
            .turns
            .last()
            .is_some_and(|t| t.status.is_active())
            || state.runtimes.contains_key(&session_id)
            || state.finishing_sessions.contains(&session_id)
        {
            receipt.error = Some("This Session is still working or cleaning up".into());
            return None;
        }
        if !self.valid_work_modes(
            &session.detail.provider_instance,
            session.summary.next_work_modes.as_ref(),
        ) {
            receipt.error = Some("The selected work mode is no longer supported".into());
            return None;
        }
        let workspace = PathBuf::from(&session.detail.workspace);
        if !workspace.is_dir()
            || std::fs::canonicalize(&workspace).ok().as_ref() != Some(&workspace)
        {
            receipt.error = Some(format!(
                "The Session workspace no longer exists or has changed: {}",
                workspace.display()
            ));
            return None;
        }
        if state.workspace_busy(&session.detail.workspace) {
            receipt.error = Some(format!(
                "A Turn is already active in {}",
                session.detail.workspace
            ));
            return None;
        }
        let previous = session.detail.turns.last().expect("Session has a Turn");
        let (Ok(turn_position), Ok(item_position)) = (
            u32::try_from(session.next_turn),
            u32::try_from(session.next_item),
        ) else {
            receipt.error = Some("History position limit reached".into());
            return None;
        };
        let timestamp = now();
        let turn_id = id();
        let modes = session.summary.next_work_modes.clone().or_else(|| {
            self.0
                .providers
                .get(&session.detail.provider_instance)
                .and_then(|p| p.work_mode_catalog())
                .map(|c| c.default_modes)
        });
        let turn = Turn {
            work_modes: modes.clone(),
            position: turn_position,
            id: turn_id.clone(),
            session_id: session_id.clone(),
            model_selection: previous.model_selection.clone(),
            resolved_model: None,
            runtime_mode: modes
                .as_ref()
                .and_then(|m| {
                    self.0
                        .providers
                        .get(&session.detail.provider_instance)
                        .and_then(|p| p.work_mode_catalog())
                        .and_then(|c| c.label(m))
                })
                .unwrap_or_else(|| previous.runtime_mode.clone()),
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
            text: text.clone(),
            created_at_ms: timestamp,
            provider_reference: None,
            work: None,
        };
        let mut summary = session.summary.clone();
        summary.latest_turn_status = TurnStatus::Working;
        summary.latest_model_selection = previous.model_selection.clone();
        summary.last_activity_at_ms = timestamp;
        changes.extend([
            EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn,
            },
            EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            },
            EntityUpdate::SessionChanged { session: summary },
        ]);
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        receipt.turn_id = Some(turn_id.clone());
        Some(Effect::Start {
            session_id,
            turn_id,
            provider_instance: session.detail.provider_instance.clone(),
            request: StartRequest {
                work_modes: modes,
                workspace,
                text,
                model_selection: previous.model_selection.clone(),
                conversation_reference: Some(reference.clone()),
                acknowledged_versions: state.acknowledged(&session.detail.provider_instance),
                runtime_registry: Some(Arc::new(StoreRuntimeRegistry::new(
                    Arc::downgrade(&self.0),
                    session.detail.provider_instance.clone(),
                ))),
            },
        })
    }
}
