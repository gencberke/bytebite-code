use super::*;
pub(super) struct DraftTarget {
    pub workspace: String,
    pub project_id: Option<String>,
}
impl Engine {
    pub(super) fn select_provider(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
    ) -> Option<Effect> {
        let Some(descriptor) = state.providers.descriptor(&instance) else {
            receipt.error = Some("Provider instance not found".into());
            return None;
        };
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(error.clone());
            return None;
        }
        if state
            .setup
            .as_ref()
            .is_some_and(|setup| setup.provider_instance == instance)
        {
            receipt.accepted = true;
            return None;
        }
        state.setup_generation += 1;
        state.setup_model = None;
        state.setup_effort = None;
        let previous = state.setup.as_ref();
        let workspace = previous
            .map(|s| s.workspace.clone())
            .unwrap_or_else(|| self.0.fixture_workspace.to_string_lossy().into_owned());
        let project_id = previous.and_then(|s| s.project_id.clone());
        let path = std::fs::canonicalize(&workspace)
            .ok()
            .filter(|path| path.is_dir());
        let setup = SetupState {
            work_mode_revision: id(),
            work_modes: state
                .providers
                .get(&instance)
                .and_then(|p| p.work_mode_catalog())
                .map(|c| c.default_modes),
            provider_instance: instance.clone(),
            project_id,
            workspace,
            provider: descriptor.name,
            checking: descriptor.requires_setup,
            availability: None,
            selection: None,
            error: None,
            runtime_mode: state
                .providers
                .get(&instance)
                .and_then(|p| p.work_mode_catalog())
                .and_then(|c| c.label(&c.default_modes))
                .unwrap_or(descriptor.runtime_mode),
        };
        receipt.accepted = true;
        changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
        descriptor.requires_setup.then_some(Effect::Inspect {
            generation: state.setup_generation,
            workspace: path,
            model: None,
            effort: None,
        })
    }
    pub(super) fn configure(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        target: DraftTarget,
        model: Option<String>,
        effort: Option<String>,
    ) -> Option<Effect> {
        let DraftTarget {
            workspace,
            project_id,
        } = target;
        let Some(current_setup) = &state.setup else {
            receipt.error = Some("This provider does not require setup".into());
            return None;
        };
        if state
            .providers
            .descriptor(&current_setup.provider_instance)
            .is_none()
        {
            receipt.error = Some("Choose a provider for the draft".into());
            return None;
        }
        let target = if let Some(project_id) = &project_id {
            match state.projects.get(project_id) {
                Some(project) => project.root.clone(),
                None => {
                    receipt.error = Some("Project not found".into());
                    return None;
                }
            }
        } else {
            workspace
        };
        let managed =
            project_id.is_none() && target.is_empty() && self.0.managed_workspace_root.is_some();
        let path = if managed {
            None
        } else {
            match std::fs::canonicalize(&target) {
                Ok(path) if path.is_dir() => Some(path),
                _ => {
                    let error = format!("Choose an existing workspace directory: {target}");
                    self.invalid_target(state, changes, target, project_id, error.clone());
                    receipt.error = Some(error);
                    return None;
                }
            }
        };
        if project_id.is_none() && path.is_some() && self.requires_managed_workspace() {
            receipt.error = Some("Choose a Project or use a managed workspace".into());
            return None;
        }
        let Some(mut setup) = state.setup.clone() else {
            receipt.error = Some("This provider does not use a draft setup".into());
            return None;
        };
        let workspace = path
            .as_deref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        if workspace != setup.workspace || project_id != setup.project_id {
            setup.work_mode_revision = id();
        }
        setup.project_id = project_id;
        if workspace == setup.workspace
            && model.is_some()
            && !setup.checking
            && let Some(availability) = setup.availability.as_ref()
        {
            let selected = select(availability, &setup.provider, model, effort);
            match selected {
                Ok(selection) => {
                    state.setup_model = Some(selection.model.clone());
                    state.setup_effort = selection.effort.clone();
                    setup.selection = Some(selection);
                    receipt.accepted = true;
                }
                Err(e) => receipt.error = Some(e),
            }
            changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
            return None;
        }
        state.setup_generation += 1;
        state.setup_model = model.clone();
        state.setup_effort = effort.clone();
        let generation = state.setup_generation;
        setup.workspace = workspace;
        setup.checking = true;
        setup.selection = None;
        setup.availability = None;
        setup.error = None;
        receipt.accepted = true;
        changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
        Some(Effect::Inspect {
            generation,
            workspace: path,
            model,
            effort,
        })
    }
    fn invalid_target(
        &self,
        state: &mut State,
        changes: &mut Vec<EntityUpdate>,
        workspace: String,
        project_id: Option<String>,
        error: String,
    ) {
        let Some(mut setup) = state.setup.clone() else {
            return;
        };
        state.setup_generation += 1;
        let instance = setup.provider_instance.clone();
        *state
            .provider_check_generations
            .entry(instance.clone())
            .or_default() += 1;
        state.cancel_provider_check(&instance);
        if let Some(mut check) = state.provider_checks.get(&instance).cloned() {
            check.checking = false;
            check.availability = None;
            check.catalog_revision = None;
            check.error = Some(error.clone());
            changes.push(EntityUpdate::ProviderCheckChanged { check });
        }
        if workspace != setup.workspace || project_id != setup.project_id {
            setup.work_mode_revision = id();
        }
        setup.workspace = workspace;
        setup.project_id = project_id;
        setup.checking = false;
        setup.availability = None;
        setup.selection = None;
        setup.error = Some(error);
        changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
    }
    pub(super) fn answer(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        request_id: String,
        option_id: String,
    ) -> Option<Effect> {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        let Some(mut request) = session
            .requests
            .get(&request_id)
            .and_then(|index| session.detail.requests.get(*index))
            .cloned()
        else {
            receipt.error = Some("Request not found".into());
            return None;
        };
        let Some(turn) = session
            .turns
            .get(&request.turn_id)
            .and_then(|index| session.detail.turns.get(*index))
        else {
            receipt.error = Some("This Turn no longer accepts answers".into());
            return None;
        };
        if turn.status != TurnStatus::Working {
            receipt.error = Some("This Turn no longer accepts answers".into());
            return None;
        }
        if request.question.is_some()
            || request.status != RequestStatus::Pending
            || request.selected_option.is_some()
        {
            receipt.error = Some("Request is no longer answerable or already submitting".into());
            return None;
        }
        if !request.options.iter().any(|o| o.id == option_id) {
            receipt.error = Some("Invalid approval choice".into());
            return None;
        }
        if !state.runtimes.contains_key(&session_id) {
            receipt.error = Some("Provider response path is gone".into());
            return None;
        }
        let permit = ResponsePermit::default();
        let control = ProviderControl::Answer {
            reference: request.provider_reference.clone(),
            option_id: option_id.clone(),
            permit: permit.clone(),
        };
        request.selected_option = Some(option_id);
        changes.push(EntityUpdate::RequestChanged {
            session_id: session_id.clone(),
            request,
        });
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        receipt.turn_id = Some(turn.id.clone());
        Some(Effect::Answer {
            session_id,
            request_id,
            control,
            permit,
        })
    }
}

pub(super) fn select(
    availability: &sphyrna_contracts::ProviderAvailability,
    provider: &str,
    model: Option<String>,
    effort: Option<String>,
) -> Result<ModelSelection, String> {
    if let Some(message) = availability.compatibility.refusal() {
        return Err(message.into());
    }
    let choice = match model {
        Some(ref id) => availability.models.iter().find(|m| &m.id == id),
        None => availability
            .models
            .iter()
            .find(|m| m.is_default)
            .or_else(|| availability.models.first()),
    }
    .ok_or_else(|| format!("Choose an available {provider} model"))?;
    let effort = effort.unwrap_or_else(|| choice.default_effort.clone());
    if !choice.efforts.contains(&effort) {
        return Err("Choose a supported reasoning effort".into());
    }
    Ok(ModelSelection {
        provider: provider.into(),
        model: choice.id.clone(),
        effort: Some(effort),
    })
}
