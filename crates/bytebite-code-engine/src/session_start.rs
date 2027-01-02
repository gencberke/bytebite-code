//! The first message of a Session, sent from the draft.

use super::admission::{AdmissionPath, Obstacle};
use super::command_decision::{AfterCommit, Decision, Given, Refused};
use super::turn_start::{NewTurn, RuntimeModeLabel, StartedTurn};
use super::{Engine, State, attachments, continuation, draft, id, now, session_title};
use bytebite_code_contracts::{
    EntityUpdate, MessageQueue, ModelSelection, SessionSummary, TurnStatus,
};
use std::path::{Path, PathBuf};

impl Engine {
    pub(super) fn start_session(
        &self,
        state: &mut State,
        text: String,
        expected_draft_revision: Option<&str>,
        given: Given<'_>,
    ) -> Result<Decision, Refused> {
        let reads = given.reads;
        let provider_instance = state
            .draft
            .as_ref()
            .map(|draft| draft.provider_instance.clone())
            .unwrap_or_else(|| state.providers.primary_id().to_string());
        // A retried first message must not start in a target or provider the
        // renderer never saw; the saved receipt still answers repeats.
        if expected_draft_revision.is_some_and(|expected| {
            state
                .draft
                .as_ref()
                .is_none_or(|draft| draft.work_mode_revision != expected)
        }) {
            return Err(
                "The draft changed before this message was sent. Send it again from the current draft."
                    .into(),
            );
        }
        if let Err(message) = state.admit_while_updating(&provider_instance) {
            return Err(Obstacle::ProviderUpdating(message).refusal().into());
        }
        if let Some(error) = &state.runtime_recovery_error {
            return Err(Obstacle::RecoveryFailed(error.to_string()).refusal().into());
        }
        if text.trim().is_empty() && given.attachments.is_none() && given.skills.is_empty() {
            return Err("Enter a message".into());
        }
        let workspace =
            self.first_session_workspace(state, &text, &mut *given.managed_workspace, reads)?;
        state.admit_during_branch_switch(&workspace)?;
        let at_once = |error| Refused::AtOnce {
            error,
            session_id: None,
        };
        let descriptor = state
            .providers
            .descriptor(&provider_instance)
            .ok_or_else(|| {
                at_once(format!(
                    "Provider instance '{provider_instance}' is unavailable"
                ))
            })?;
        let provider_config_home = match reads.configuration_directory(Path::new(&workspace)) {
            Ok(directory) => directory,
            // The first pass never commits: it starts the provider
            // check, and the pass after it reads beside a managed
            // folder claimed here.
            Err(_) if !given.checked => None,
            Err(error) => return Err(at_once(error)),
        };
        let selection = state
            .draft
            .as_ref()
            .and_then(|s| s.selection.clone())
            .unwrap_or(ModelSelection {
                provider: descriptor.name.clone(),
                model: "Scripted peer".into(),
                effort: None,
                modes: vec![],
            });
        let session_id = given
            .managed_workspace
            .as_ref()
            .map(|workspace| workspace.session_id.clone())
            .unwrap_or_else(id);
        let target = self
            .launch_target(state, reads, &workspace, &session_id)
            .map_err(at_once)?;
        let skills = self
            .skills_in_launch_folder(
                state,
                &provider_instance,
                &descriptor.name,
                &target,
                given.skills,
            )
            .map_err(at_once)?;
        let workspace = target.session_workspace;
        let timestamp = now();
        let title = if !text.trim().is_empty() {
            session_title::fallback(&text)
        } else if let Some(skill) = skills.first() {
            session_title::fallback(&format!("/{}", skill.name))
        } else {
            given
                .attachments
                .as_ref()
                .and_then(|attachments| attachments.metadata.first())
                .map(|attachment| session_title::fallback(&attachment.name))
                .unwrap_or_else(|| "Attachments".into())
        };
        let StartedTurn {
            turn, item, effect, ..
        } = self.start_turn(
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
                model_selection: selection.clone(),
                work_modes: state.draft.as_ref().and_then(|s| s.work_modes.clone()),
                runtime_mode: RuntimeModeLabel::FromWorkModes {
                    fallback: descriptor.runtime_mode,
                },
                provider_instance: provider_instance.clone(),
                workspace: PathBuf::from(&target.admission_workspace),
                text,
                attachment_summaries: given
                    .attachments
                    .as_ref()
                    .and_then(attachments::LoadAttachments::summaries),
                attachment_input: given
                    .attachments
                    .map(|attachments| attachments.input)
                    .unwrap_or_default(),
                skills,
                conversation_reference: None,
                timestamp,
                sender_session_id: None,
            },
        );
        let summary = SessionSummary {
            side_chat_parent_id: None,
            side_chat_expires_at_ms: None,

            remote_fork: None,
            fork: None,
            fork_markers: None,
            earlier_fork_point: None,
            external_origin: None,
            provider_config_home,
            next_model_selection: None,
            steerable_turn_id: None,
            steering_unavailable: None,
            latest_steer: None,
            next_work_modes: turn.work_modes.clone(),
            queue: MessageQueue::default(),
            project_id: state.draft.as_ref().and_then(|s| s.project_id.clone()),
            pinned: false,
            unread: false,
            id: session_id.clone(),
            title,
            workspace,
            provider: descriptor.name,
            provider_instance,
            provider_conversation_reference: None,
            continuation_unavailable_reason: Some(continuation::NOT_CONFIRMED.into()),
            created_at_ms: timestamp,
            last_activity_at_ms: timestamp,
            latest_turn_status: TurnStatus::Working,
            latest_turn_started_at_ms: Some(timestamp),
            latest_turn_compaction: None,
            latest_turn_preview: None,
            latest_model_selection: selection,
            pending_requests: 0,
            pending_questions: 0,
            archive: None,
            restored_at_ms: None,
            limit: None,
            worktree: target.binding.map(Box::new),
            created_by_session_id: None,
            delegated_by: None,
            child_requests: None,
            archive_wait: None,
            prompt_unsent: false,
            running_delegated_tasks: None,
            subagent_wait: None,
        };
        let turn_id = turn.id.clone();
        // The next new Session starts without what this one was given.
        let next_draft = given
            .checked
            .then(|| draft::after_start(state))
            .flatten()
            .map(|draft| EntityUpdate::DraftChanged { draft: Some(draft) });
        let mut changes = vec![
            EntityUpdate::SessionChanged { session: summary },
            EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn,
            },
            EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            },
        ];
        let draft_reset = next_draft.is_some();
        changes.extend(next_draft);
        Ok(Decision {
            session_id: Some(session_id.clone()),
            turn_id: Some(turn_id),
            changes,
            effect: Some(effect),
            start: Some(AdmissionPath::FirstMessage),
            worktree: target.provision,
            after: AfterCommit {
                selection: Some(Some(session_id)),
                draft_reset,
                ..Default::default()
            },
            ..Default::default()
        })
    }
}
