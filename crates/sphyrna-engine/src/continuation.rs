use super::*;

impl Engine {
    pub(super) fn version_blocked(state: &State) -> bool {
        state
            .setup
            .as_ref()
            .and_then(|s| s.untested_version.as_ref())
            .is_some_and(|version| !state.acknowledged_versions.contains(version))
    }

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
        let Some(reference) = &session.detail.provider_conversation_reference else {
            receipt.error = Some("This Session cannot be continued because its provider conversation was not confirmed. Start a new session.".into());
            return None;
        };
        if session.detail.provider_instance != "default" {
            receipt.error = Some("The original provider instance is unavailable".into());
            return None;
        }
        if session
            .detail
            .turns
            .last()
            .is_some_and(|t| t.status.is_active())
            || state.runtimes.contains_key(&session_id)
        {
            receipt.error = Some("This Session is still working or cleaning up".into());
            return None;
        }
        if Self::version_blocked(state) {
            receipt.error =
                Some("Acknowledge the untested provider version before starting work".into());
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
        if state
            .active_workspaces
            .contains_key(&session.detail.workspace)
        {
            receipt.error = Some(format!(
                "A Turn is already active in {}",
                session.detail.workspace
            ));
            return None;
        }
        let previous = session.detail.turns.last().expect("Session has a Turn");
        let timestamp = now();
        let turn_id = id();
        let turn = Turn {
            position: session.detail.turns.len() as u32,
            id: turn_id.clone(),
            session_id: session_id.clone(),
            model_selection: previous.model_selection.clone(),
            runtime_mode: previous.runtime_mode.clone(),
            status: TurnStatus::Working,
            error: None,
            started_at_ms: timestamp,
            settled_at_ms: None,
        };
        let item = Item {
            position: session.detail.items.len() as u32,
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
            request: StartRequest {
                workspace,
                text,
                model_selection: previous.model_selection.clone(),
                conversation_reference: Some(reference.clone()),
                acknowledged_versions: state.acknowledged_versions.iter().cloned().collect(),
                runtime_registry: Some(Arc::new(StoreRuntimeRegistry::new(Arc::downgrade(
                    &self.0,
                )))),
            },
        })
    }
}
