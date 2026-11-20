use super::admission::Obstacle;
use super::{
    Effect, Engine, State, StoreRuntimeRegistry, attachments, directory_identity, id, now,
    provider_checks, setup,
};
use sphyrna_contracts::{
    CommandReceipt, EntityUpdate, Item, ItemKind, ModelSelection, Turn, TurnStatus,
};
use sphyrna_provider::StartRequest;
use std::path::PathBuf;
use std::sync::Arc;

impl Engine {
    pub(super) fn configure_session_model(
        &self,
        state: &State,
        changes: &mut Vec<EntityUpdate>,
        session_id: &str,
        expected_provider_instance: &str,
        expected_catalog_revision: &str,
        selection: ModelSelection,
    ) -> Result<(), String> {
        let session = state.sessions.get(session_id).ok_or("Session not found")?;
        if state
            .providers
            .for_saved_session(&session.summary)
            .is_none()
            || session.summary.provider_instance != expected_provider_instance
            || session.summary.provider != selection.provider
            || state
                .providers
                .descriptor(expected_provider_instance)
                .is_none_or(|descriptor| descriptor.name != selection.provider)
        {
            return Err("The Session's provider instance changed; choose the model again".into());
        }
        let (availability, revision) = provider_checks::session_catalog(state, &session.summary)
            .ok_or("The Session's provider model catalog is unavailable")?;
        if revision != expected_catalog_revision {
            return Err("The provider model catalog changed; choose the model again".into());
        }
        let selection = setup::select(
            availability,
            &session.summary.provider,
            Some(selection.model),
            selection.effort,
        )?;
        if session.summary.next_model_selection.as_ref() != Some(&selection) {
            let mut summary = session.summary.clone();
            summary.next_model_selection = Some(selection);
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        Ok(())
    }

    pub(super) fn send_message(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        text: String,
        attachments: Option<&attachments::LoadAttachments>,
    ) -> Option<Effect> {
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(Obstacle::RecoveryFailed(error.to_string()).refusal());
            return None;
        }
        if text.trim().is_empty() && attachments.is_none() {
            receipt.error = Some("Enter a message".into());
            return None;
        }
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        if let Err(message) = state.admit_while_updating(&session.summary.provider_instance) {
            receipt.error = Some(Obstacle::ProviderUpdating(message).refusal());
            return None;
        }
        if !session.summary.queue.entries.is_empty() {
            receipt.error =
                Some("Resume or remove queued messages before sending another message".into());
            return None;
        }
        let Some(reference) = &session.detail.provider_conversation_reference else {
            receipt.error = Some("This Session cannot be continued because its provider conversation was not confirmed. Start a new session.".into());
            return None;
        };
        if state
            .providers
            .for_saved_session(&session.summary)
            .is_none()
        {
            receipt.error = Some(Obstacle::ProviderInstanceUnavailable.refusal());
            return None;
        }
        if session
            .detail
            .turns
            .last()
            .is_some_and(|t| t.status.is_active())
            || state.has_runtime(&session_id)
            || state.finishing_sessions.contains(&session_id)
        {
            receipt.error = Some("This Session is still working or cleaning up".into());
            return None;
        }
        if !Self::valid_work_modes(
            state,
            &session.detail.provider_instance,
            session.summary.next_work_modes.as_ref(),
        ) {
            receipt.error = Some("The selected work mode is no longer supported".into());
            return None;
        }
        let workspace = PathBuf::from(&session.detail.workspace);
        if !directory_identity::directory_unchanged(&workspace) {
            receipt.error = Some(format!(
                "The Session workspace no longer exists or has changed: {}",
                workspace.display()
            ));
            return None;
        }
        if state.workspace_busy(&session.detail.workspace) {
            receipt.error = Some(Obstacle::WorkspaceBusy.refusal());
            return None;
        }
        let Some(previous) = session.detail.turns.last() else {
            receipt.error = Some("This Session has no Turn to continue.".into());
            return None;
        };
        let selection = session
            .summary
            .next_model_selection
            .as_ref()
            .unwrap_or(&previous.model_selection);
        if session.summary.next_model_selection.is_some()
            && provider_checks::session_catalog(state, &session.summary)
                .is_some_and(|(availability, _)| !selection.matches_catalog(&availability.models))
        {
            receipt.error =
                Some("The selected model or reasoning effort is no longer supported".into());
            return None;
        }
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
            state
                .providers
                .get(&session.detail.provider_instance)
                .and_then(|p| p.work_mode_catalog())
                .map(|c| c.default_modes)
        });
        let turn = Turn {
            automatic_restart_chain: None,
            work_modes: modes.clone(),
            position: turn_position,
            id: turn_id.clone(),
            session_id: session_id.clone(),
            model_selection: selection.clone(),
            resolved_model: None,
            progress: None,
            runtime_mode: modes
                .as_ref()
                .and_then(|m| {
                    state
                        .providers
                        .get(&session.detail.provider_instance)
                        .and_then(|p| p.work_mode_catalog())
                        .and_then(|c| c.label(m))
                })
                .unwrap_or_else(|| previous.runtime_mode.clone()),
            status: TurnStatus::Working,
            error: None,
            failure_detail: None,
            started_at_ms: timestamp,
            settled_at_ms: None,
        };
        let item = Item {
            attachments: attachments.and_then(attachments::LoadAttachments::summaries),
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
        summary.latest_model_selection = selection.clone();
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
                attachments: attachments
                    .map(|attachments| attachments.input.clone())
                    .unwrap_or_default(),
                work_modes: modes,
                workspace,
                text,
                model_selection: selection.clone(),
                conversation_reference: Some(reference.clone()),
                runtime_registry: Some(Arc::new(StoreRuntimeRegistry::new(
                    Arc::downgrade(&self.0),
                    session.detail.provider_instance.clone(),
                ))),
            },
        })
    }
}
