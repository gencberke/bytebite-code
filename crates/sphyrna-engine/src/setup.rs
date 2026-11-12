use super::*;
pub(super) struct DraftTarget {
    pub workspace: String,
    pub project_id: Option<String>,
}
impl Engine {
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
        if state.setup.is_none() {
            receipt.error = Some("This provider does not require setup".into());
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
        let path = match std::fs::canonicalize(&target) {
            Ok(path) if path.is_dir() => path,
            _ => {
                let error = format!("Choose an existing workspace directory: {target}");
                self.invalid_target(state, changes, target, project_id, error.clone());
                receipt.error = Some(error);
                return None;
            }
        };
        let mut setup = state.setup.clone().unwrap();
        let workspace = path.to_string_lossy().to_string();
        setup.project_id = project_id;
        if workspace == setup.workspace
            && model.is_some()
            && !setup.checking
            && let Some(availability) = setup.availability.as_ref()
        {
            let selected = select(availability, &setup.provider, model, effort);
            match selected {
                Ok(selection) => {
                    setup.selection = Some(selection);
                    receipt.accepted = true;
                }
                Err(e) => receipt.error = Some(e),
            }
            changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
            return None;
        }
        state.setup_generation += 1;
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
        state.setup_generation += 1;
        if let Some(job) = state.setup_job.take() {
            job.abort();
        }
        let mut setup = state.setup.clone().unwrap();
        setup.workspace = workspace;
        setup.project_id = project_id;
        setup.checking = false;
        setup.availability = None;
        setup.selection = None;
        setup.error = Some(error);
        changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
    }
    pub(super) fn inspect(
        &self,
        state: &mut State,
        generation: u64,
        path: PathBuf,
        model: Option<String>,
        effort: Option<String>,
    ) {
        if let Some(job) = state.setup_job.take() {
            job.abort();
        }
        let weak = Arc::downgrade(&self.0);
        let provider = self.0.provider.clone();
        let registry: Arc<dyn RuntimeRegistry> = Arc::new(StoreRuntimeRegistry::new(weak.clone()));
        state.setup_job = Some(tokio::spawn(async move {
            let result = provider.inspect(path, Some(registry)).await;
            if let Some(inner) = weak.upgrade() {
                let mut state = inner.state.lock().unwrap();
                if state.closing
                    || Engine::storage_failed(&state)
                    || state.setup_generation != generation
                {
                    return;
                }
                let acknowledged_versions = state.acknowledged_versions.clone();
                let setup = state.setup.as_mut().unwrap();
                setup.checking = false;
                match result {
                    Ok(availability) => {
                        setup.untested_version =
                            (!availability.tested).then(|| availability.version.clone());
                        setup.acknowledged_version = acknowledged_versions
                            .contains(&availability.version)
                            .then(|| availability.version.clone());
                        match select(&availability, &setup.provider, model, effort) {
                            Ok(selection) => setup.selection = Some(selection),
                            Err(error) => setup.error = Some(error),
                        }
                        setup.availability = Some(availability);
                    }
                    Err(error) => setup.error = Some(error),
                }
                let setup = state.setup.clone();
                Engine(inner.clone()).publish(&mut state, EntityUpdate::DraftChanged { setup });
            }
        }));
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
        let Some(index) = session.requests.get(&request_id) else {
            receipt.error = Some("Request not found".into());
            return None;
        };
        let mut request = session.detail.requests[*index].clone();
        let turn = &session.detail.turns[session.turns[&request.turn_id]];
        if turn.status != TurnStatus::Working {
            receipt.error = Some("This Turn no longer accepts answers".into());
            return None;
        }
        if request.status != RequestStatus::Pending || request.selected_option.is_some() {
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

fn select(
    availability: &sphyrna_contracts::ProviderAvailability,
    provider: &str,
    model: Option<String>,
    effort: Option<String>,
) -> Result<ModelSelection, String> {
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
