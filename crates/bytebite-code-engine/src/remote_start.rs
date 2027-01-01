//! The host supplies the binding, folder and work modes. An approved
//! model choice belongs to the new Session only, never to the template.
use super::*;
use crate::remote_agent::SendFence;
use bytebite_code_contracts::{CommandReceipt, ModelSelection, RemoteTemplate};

impl Engine {
    pub(crate) fn remote_template(state: &State, s: &SessionSummary) -> Option<RemoteTemplate> {
        let provider = state.providers.adapter(&s.provider_instance)?;
        let descriptor = provider.descriptor();
        let selection = s
            .next_model_selection
            .as_ref()
            .unwrap_or(&s.latest_model_selection);
        if s.archive.is_some()
            || state.closing
            || state.deleting_sessions.contains(&s.id)
            || state.recovering_worktrees.contains(&s.id)
            || s.worktree
                .as_ref()
                .is_some_and(|w| w.state != SessionWorktreeState::Ready)
            || s.project_id
                .as_ref()
                .is_some_and(|p| !state.projects.contains_key(p))
            || !Path::new(&s.workspace).is_absolute()
            || descriptor.name != s.provider
            || selection.provider != s.provider
            || !Self::valid_work_modes(state, &s.provider_instance, s.next_work_modes.as_ref())
            || state.admit_while_updating(&s.provider_instance).is_err()
            || state.admit_during_branch_switch(&s.workspace).is_err()
            || state.runtime_recovery_error.is_some()
            || Self::storage_failed(state)
        {
            return None;
        }
        if descriptor.requires_setup {
            let (availability, _) = crate::provider_checks::session_catalog(state, s)?;
            if !selection.matches_catalog(&availability.models) {
                return None;
            }
        }
        // Never substitute a provider's default for an unknown permission.
        let mode = match provider.work_mode_catalog() {
            Some(catalog) => catalog.label(s.next_work_modes.as_ref()?)?,
            None => descriptor.runtime_mode,
        };
        if [&descriptor.name, &selection.model, &mode]
            .iter()
            .any(|label| {
                label.trim().is_empty() || label.len() > 256 || Path::new(label).is_absolute()
            })
        {
            return None;
        }
        Some(RemoteTemplate {
            folder: Path::new(&s.workspace).file_name()?.to_str()?.to_owned(),
            provider: descriptor.name,
            model: selection.model.clone(),
            mode,
        })
    }

    pub(crate) fn remote_template_allowed(
        state: &State,
        s: &SessionSummary,
        latest: &bytebite_code_contracts::TurnOverview,
    ) -> Option<RemoteTemplate> {
        let modes = &s.next_work_modes;
        let mut previous = latest.work_modes.clone();
        if let Some(old) = &mut previous
            && !Self::valid_work_modes(state, &s.provider_instance, Some(old))
        {
            let provider = state.providers.adapter(&s.provider_instance)?;
            old.runtime_mode = provider.historical_mode_ceiling(&old.runtime_mode)?.into();
            if !Self::valid_work_modes(state, &s.provider_instance, Some(old)) {
                return None;
            }
        }
        // A provider upgrade can silently substitute new defaults on startup.
        // Do not turn that fallback into a more powerful independent Session.
        if wider(
            caller_level(state, &s.provider_instance, modes.as_ref()),
            caller_level(state, &s.provider_instance, previous.as_ref()),
        ) || (caller_interaction(state, &s.provider_instance, previous.as_ref())
            == InteractionMode::Plan
            && caller_interaction(state, &s.provider_instance, modes.as_ref())
                != InteractionMode::Plan)
        {
            return None;
        }
        Self::remote_template(state, s)
    }

    pub(crate) fn remote_start(
        &self,
        source: &str,
        command: &str,
        text: String,
        selection: Option<ModelSelection>,
        attachment_ids: &[String],
        fence: &SendFence<'_>,
    ) -> bool {
        self.start_from_template(source, command, text, selection, attachment_ids, fence)
            .is_some()
    }

    fn start_from_template(
        &self,
        source: &str,
        command: &str,
        text: String,
        selection: Option<ModelSelection>,
        attachment_ids: &[String],
        fence: &SendFence<'_>,
    ) -> Option<()> {
        let (mut plan, providers, (_guard, worker)) = {
            let mut state = self.0.lock_state().ok()?;
            if !fence.current(&state) {
                return None;
            }
            let session = state.sessions.get(source)?;
            let latest = state.store.as_ref()?.latest_turn(source).ok()?;
            Self::remote_template_allowed(&state, &session.summary, &latest)?;
            let target;
            let (s, selection) = if let Some(token) = fence.harness {
                let choice = selection?;
                target = Self::remote_harness(&state, session, token, &choice)?;
                (&target, choice)
            } else {
                (
                    &session.summary,
                    Self::remote_launch_model(&state, session, selection)?,
                )
            };
            let provider = state.providers.adapter(&s.provider_instance)?;
            if provider
                .message_refusal(&text, attachment_ids.is_empty())
                .is_some()
                || provider.is_user_compaction_command(&text, attachment_ids.is_empty())
            {
                return None;
            }
            let modes = s.next_work_modes.clone();
            let plan = Plan {
                caller_turn: latest.id,
                provider_instance: s.provider_instance.clone(),
                provider: provider.for_turn(),
                selection,
                // The user's own choice runs, hidden meanwhile or not.
                listed: None,
                modes,
                project_id: s.project_id.clone(),
                workspace: s.workspace.clone(),
                worktree: s.worktree.as_ref().map(|w| {
                    Box::new(SessionWorktree {
                        provenance: WorktreeProvenance::Reused,
                        ..(**w).clone()
                    })
                }),
                title: session_title::fallback(&text),
                fences: AdmissionFences::capture(&state, &s.provider_instance),
                home: s.provider_config_home.clone(),
            };
            let registry = Arc::new(StoreRuntimeRegistry::new(
                Arc::downgrade(&self.0),
                plan.provider_instance.clone(),
            ));
            // A saved target checks its canonical folder and provider home
            // before and after the version probe, outside the state lock.
            let admission = Self::begin_admission(
                &mut state,
                Arc::downgrade(&self.0),
                plan.provider.clone(),
                PathBuf::from(&plan.workspace),
                Some(registry),
                Some(source),
                None,
            )
            .ok()?;
            (plan, state.providers.clone(), admission)
        };
        let result = Self::finish_admission(worker);
        if fence.harness.is_some() {
            plan.home = providers
                .get(&plan.provider_instance)?
                .configuration_directory(Path::new(&plan.workspace));
        }
        let files = self.launch_attachments(attachment_ids, &text)?;
        let mut state = self.0.lock_state().ok()?;
        let latest = state.store.as_ref()?.latest_turn(source).ok()?;
        if !fence.current(&state)
            || (!files.metadata.is_empty() && !plan.provider.descriptor().capabilities.attachments)
            || latest.id != plan.caller_turn
            || state
                .obstacle_after_check(&CheckedStart {
                    path: AdmissionPath::AgentStart,
                    fences: &plan.fences,
                    checked_instance: &plan.provider_instance,
                    provider_instance: &plan.provider_instance,
                    result: &result,
                    draft: Default::default(),
                })
                .is_some()
        {
            return None;
        }
        let session = state.sessions.get(source)?;
        Self::remote_template_allowed(&state, &session.summary, &latest)?;
        if let Some(token) = fence.harness {
            Self::remote_harness(&state, session, token, &plan.selection)?;
        }
        let (session, started, _) = self
            .independent_session(&state, &plan, text, None, None, Some(files))
            .ok()?;
        let session_id = session.id.clone();
        let receipt = CommandReceipt {
            command_id: command.into(),
            accepted: true,
            session_id: Some(session_id.clone()),
            turn_id: Some(started.turn.id.clone()),
            project_id: session.project_id.clone(),
            provider_profile_id: None,
            error: None,
            archive_blocker: None,
            refusal: None,
        };
        let changes = vec![
            EntityUpdate::SessionChanged { session },
            EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn: started.turn,
            },
            EntityUpdate::ItemChanged {
                session_id,
                item: started.item,
            },
        ];
        if !fence.current(&state) || !self.transition(&mut state, changes, Some(&receipt), true) {
            return None;
        }
        self.launch_independent(&mut state, plan, result, started.effect, true);
        Some(())
    }
}
