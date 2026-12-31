use super::admission::Obstacle;
use super::command_decision::{Decision, Refused};
use super::turn_start::{NewTurn, RuntimeModeLabel, StartedTurn};
use super::{Effect, Engine, State, attachments, draft, id, model_memory, now, provider_checks};
use bytebite_code_contracts::{
    CommandReceipt, CompactionTrigger, EntityUpdate, InteractionMode, ModelSelection,
    PermissionLevel, TurnStatus, WorkModes,
};
use std::path::PathBuf;

/// What a follow-up Turn starts from.
pub(super) enum FollowUp<'a> {
    /// A message the user sent, which can trigger on-return compaction.
    UserMessage,
    /// An agent's message starting its own Turn.
    AgentMessage,
    /// The app's compaction of an idle Session before its prompt cache expires.
    IdleCompaction,
    /// The continuation of a limited Turn, which starts ahead of held messages.
    LimitContinuation {
        retry: Option<&'a bytebite_code_contracts::QueuedMessage>,
    },
}

const STILL_WORKING: &str = "This session is still working or cleaning up";

impl Engine {
    pub(super) fn configure_session_model(
        &self,
        state: &State,
        session_id: &str,
        expected_provider_instance: &str,
        expected_catalog_revision: &str,
        selection: ModelSelection,
    ) -> Result<Decision, Refused> {
        let session = state.sessions.get(session_id).ok_or("Session not found")?;
        // In-memory under the engine lock; the next send's admission checks
        // the saved binding's folders.
        if state
            .providers
            .adapter(&session.summary.provider_instance)
            .is_none()
            || session.summary.provider_instance != expected_provider_instance
            || session.summary.provider != selection.provider
            || state
                .providers
                .descriptor(expected_provider_instance)
                .is_none_or(|descriptor| descriptor.name != selection.provider)
        {
            return Err("The session's provider instance changed; choose the model again".into());
        }
        let (availability, revision) = provider_checks::session_catalog(state, &session.summary)
            .ok_or("The session's provider model catalog is unavailable")?;
        if revision != expected_catalog_revision {
            return Err("The provider model catalog changed; choose the model again".into());
        }
        let (model, effort) = model_memory::recall(
            state,
            expected_provider_instance,
            availability,
            Some(selection.model),
            selection.effort,
        );
        let selection = draft::select(availability, &session.summary.provider, model, effort)?;
        let mut changes = vec![];
        model_memory::remember(state, &mut changes, expected_provider_instance, &selection);
        if session.summary.next_model_selection.as_ref() != Some(&selection) {
            let mut summary = session.summary.clone();
            summary.next_model_selection = Some(selection);
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        Ok(Decision {
            changes,
            ..Default::default()
        })
    }

    /// Choose the work modes of a Session's next Turn, or of the draft.
    pub(super) fn configure_work_modes(
        &self,
        state: &State,
        session_id: Option<String>,
        modes: WorkModes,
        expected_provider_instance: &str,
        expected_draft_revision: Option<&str>,
    ) -> Result<Decision, Refused> {
        let session = session_id.as_ref().and_then(|id| state.sessions.get(id));
        let target = match &session_id {
            Some(_) => session
                .filter(|_| expected_draft_revision.is_none())
                .map(|session| session.summary.provider_instance.as_str()),
            None => state
                .draft
                .as_ref()
                .filter(|draft| expected_draft_revision == Some(draft.work_mode_revision.as_str()))
                .map(|draft| draft.provider_instance.as_str()),
        };
        if target != Some(expected_provider_instance) {
            return Err("Work mode target changed; choose the mode again".into());
        }
        let delegated = session.is_some_and(|session| session.summary.delegated_by.is_some());
        let catalog = state
            .providers
            .adapter(expected_provider_instance)
            .and_then(|provider| provider.work_mode_catalog())
            .filter(|catalog| {
                catalog.runtime_modes.iter().any(|mode| {
                    mode.id == modes.runtime_mode
                        && !(delegated && mode.level == PermissionLevel::ApprovalRequired)
                }) && (modes.interaction_mode != InteractionMode::Plan || catalog.supports_plan)
            })
            .ok_or("Unsupported work mode")?;
        let change = if let Some(session) = session {
            let mut summary = session.summary.clone();
            summary.next_work_modes = Some(modes);
            EntityUpdate::SessionChanged { session: summary }
        } else {
            let label = catalog.label(&modes).ok_or("Unsupported work mode")?;
            let mut draft = state.draft.clone();
            if let Some(draft) = &mut draft {
                draft.runtime_mode = label;
                draft.work_mode_revision = id();
                draft.work_modes = Some(modes);
            }
            EntityUpdate::DraftChanged { draft }
        };
        Ok(Decision {
            session_id,
            changes: vec![change],
            ..Default::default()
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_message(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        text: String,
        attachments: Option<&attachments::LoadAttachments>,
        skills: Vec<bytebite_code_contracts::SkillSelection>,
    ) -> Option<Effect> {
        self.send_follow_up(
            state,
            receipt,
            changes,
            session_id,
            text,
            attachments,
            skills,
            FollowUp::UserMessage,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_follow_up(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        mut text: String,
        mut attachments: Option<&attachments::LoadAttachments>,
        mut skills: Vec<bytebite_code_contracts::SkillSelection>,
        kind: FollowUp<'_>,
    ) -> Option<Effect> {
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(Obstacle::RecoveryFailed(error.to_string()).refusal());
            return None;
        }
        if text.trim().is_empty() && attachments.is_none() && skills.is_empty() {
            receipt.error = Some("Enter a message".into());
            return None;
        }
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        if let Some(parent) = &session.summary.side_chat_parent_id
            && (session.summary.side_chat_expires_at_ms.is_some()
                || state.sessions.get(parent).is_none_or(|p| {
                    p.summary.archive.is_some()
                        || state
                            .side_settings(parent)
                            .ok()
                            .is_none_or(|(_, modes)| modes != session.summary.next_work_modes)
                }))
        {
            receipt.error =
                Some("Side chat closed or permissions changed. Open a new Side chat.".into());
            return None;
        }
        if let Err(message) = state.admit_while_updating(&session.summary.provider_instance) {
            receipt.error = Some(Obstacle::ProviderUpdating(message).refusal());
            return None;
        }
        // Startup is still removing the worktree a stopped launch left; once
        // it ends, the binding is `notCreated` and the message makes it again.
        // Asked first: that cleanup also holds the folder against other work.
        if state.recovering_worktrees.contains(&session_id) {
            receipt.error = Some(STILL_WORKING.into());
            return None;
        }
        if let Err(message) = state.admit_during_branch_switch(&session.summary.workspace) {
            receipt.error = Some(message);
            return None;
        }
        if matches!(kind, FollowUp::UserMessage | FollowUp::AgentMessage)
            && !session.summary.queue.entries.is_empty()
        {
            receipt.error =
                Some("Resume or remove queued messages before sending another message".into());
            return None;
        }
        // A new worktree that was not created never reached the provider: its
        // retry opens the provider conversation afresh (GEN-74).
        let mut side_opening = None;
        let reference = match &session.summary.provider_conversation_reference {
            Some(reference) => Some(reference.clone()),
            None if matches!(kind, FollowUp::UserMessage)
                && session
                    .summary
                    .external_origin
                    .as_ref()
                    .is_some_and(|origin| origin.resumable) =>
            {
                session
                    .summary
                    .external_origin
                    .as_ref()
                    .map(|origin| origin.conversation_id.clone())
            }
            None if matches!(kind, FollowUp::UserMessage) && session.summary.fork.is_some() => {
                let fork = session.summary.fork.as_ref().expect("fork lineage");
                if let Err(reason) = state.validate_fork(fork, &session.summary.provider_instance) {
                    receipt.error = Some(reason);
                    return None;
                }
                None
            }
            None if session.summary.side_chat_parent_id.is_some() => {
                // Stop may have preceded provider thread creation, even before restart.
                let prefix = state.store.as_ref().and_then(|store| {
                    store
                        .connection
                        .query_row(
                            "SELECT prefix FROM side_chat_openings WHERE session_id=?1",
                            [&session_id],
                            |row| row.get::<_, String>(0),
                        )
                        .ok()
                });
                if prefix.is_none() {
                    receipt.error =
                        Some("Could not restore Side chat context. Start a new Side chat.".into());
                    return None;
                }
                side_opening = prefix;
                None
            }
            None if Self::not_created(&session.summary).is_some() => None,
            None => {
                receipt.error = Some("This session cannot be continued because its provider conversation was not confirmed. Start a new session.".into());
                return None;
            }
        };
        if state
            .providers
            .adapter(&session.summary.provider_instance)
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
            || state.deleting_sessions.contains(&session_id)
        {
            receipt.error = Some(STILL_WORKING.into());
            return None;
        }
        if !Self::valid_work_modes(
            state,
            &session.summary.provider_instance,
            session.summary.next_work_modes.as_ref(),
        ) {
            receipt.error = Some("The selected work mode is no longer supported".into());
            return None;
        }
        let workspace = PathBuf::from(&session.summary.workspace);
        let previous = session.detail.turns.last();
        if previous.is_none() && session.summary.fork.is_none() {
            receipt.error = Some("This session has no turn to continue.".into());
            return None;
        };
        let selection = session
            .summary
            .next_model_selection
            .as_ref()
            .unwrap_or(&session.summary.latest_model_selection);
        let fallback = || {
            previous.map(|t| t.runtime_mode.clone()).unwrap_or_else(|| {
                state
                    .providers
                    .descriptor(&session.summary.provider_instance)
                    .map(|p| p.runtime_mode)
                    .unwrap_or_default()
            })
        };
        if session.summary.external_origin.is_some()
            && provider_checks::session_catalog(state, &session.summary)
                .is_none_or(|(availability, _)| !selection.matches_catalog(&availability.models))
        {
            receipt.error = Some("Choose an available model before continuing this import".into());
            return None;
        }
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
        let only_text = attachments.is_none() && skills.is_empty();
        // When you return: a stale Session over the floor compacts first and
        // the message waits behind it (GEN-73).
        let compact_first = matches!(kind, FollowUp::UserMessage)
            && reference.is_some()
            && state.compacts_before_message(&session_id, session, &text, only_text, timestamp);
        let waiting = compact_first.then(|| {
            let catalog = state
                .providers
                .adapter(&session.summary.provider_instance)
                .and_then(|provider| provider.work_mode_catalog());
            let modes = session.summary.next_work_modes.clone().or_else(|| {
                catalog
                    .as_ref()
                    .map(|catalog| catalog.default_modes.clone())
            });
            let label = modes
                .as_ref()
                .and_then(|modes| catalog.as_ref().and_then(|catalog| catalog.label(modes)))
                .unwrap_or_else(fallback);
            // Only the waiting message owns these inputs. In particular
            // never copy attachment bodies into the provider's /compact.
            super::compaction::waiting_message(
                std::mem::take(&mut text),
                attachments
                    .take()
                    .and_then(attachments::LoadAttachments::summaries),
                std::mem::take(&mut skills),
                selection.clone(),
                modes,
                label,
            )
        });
        // Keep the original child attribution on a quota retry. The
        // provider prompt may include the result text, the opening must not.
        let retry = match kind {
            FollowUp::LimitContinuation { retry } => retry,
            FollowUp::UserMessage | FollowUp::AgentMessage | FollowUp::IdleCompaction => None,
        };
        let compaction = match kind {
            FollowUp::IdleCompaction => Some(CompactionTrigger::BeforeCacheExpires),
            _ => compact_first.then_some(CompactionTrigger::OnReturn),
        };
        let mut started = self.start_turn(
            state,
            NewTurn {
                child_request: retry.and_then(|entry| entry.child_request.clone()),
                compaction,
                context_before: super::compaction::latest_context(session),
                delegated_task_ids: retry.and_then(|entry| entry.delegated_task_ids.clone()),
                background_task_id: None,
                opening_notice: retry
                    .filter(|entry| entry.delegated_task_ids.is_some())
                    .map(|entry| entry.text.clone()),
                session_id: session_id.clone(),
                turn_position,
                item_position,
                model_selection: selection.clone(),
                work_modes: session.summary.next_work_modes.clone(),
                runtime_mode: RuntimeModeLabel::FromWorkModes {
                    fallback: fallback(),
                },
                provider_instance: session.summary.provider_instance.clone(),
                workspace,
                text,
                attachment_summaries: attachments.and_then(attachments::LoadAttachments::summaries),
                attachment_input: attachments
                    .map(|attachments| attachments.input.clone())
                    .unwrap_or_default(),
                skills,
                conversation_reference: reference,
                timestamp,
                sender_session_id: retry.and_then(|entry| entry.sender_session_id.clone()),
            },
        );
        if let Some(opening) = &side_opening
            && let Effect::Start { request, .. } = &mut started.effect
        {
            request.text.insert_str(0, opening);
        }
        if compaction.is_some() {
            let (turn_id, effect) =
                self.start_automatic_compaction(changes, session, started, waiting);
            receipt.accepted = true;
            receipt.session_id = Some(session_id);
            receipt.turn_id = Some(turn_id);
            return Some(effect);
        }
        let StartedTurn {
            turn,
            item,
            compaction,
            effect,
        } = started;
        let turn_id = turn.id.clone();
        let mut summary = session.summary.clone();
        summary.latest_turn_status = TurnStatus::Working;
        summary.latest_turn_compaction = turn.compaction;
        summary.latest_turn_started_at_ms = Some(turn.started_at_ms);
        // A newer Turn ends any usage limit and its arm (GEN-72).
        summary.limit = None;
        summary.latest_model_selection = selection.clone();
        summary.last_activity_at_ms = timestamp;
        // A direct send passes no waiting entry, so an automatic pause left here holds nothing.
        bytebite_code_queue::clear_stale_pause(&mut summary.queue);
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
        if let Some(item) = compaction {
            changes.push(EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            });
        }
        receipt.accepted = true;
        receipt.session_id = Some(session_id);
        receipt.turn_id = Some(turn_id);
        Some(effect)
    }
}
