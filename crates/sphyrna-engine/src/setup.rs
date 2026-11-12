use super::*;
impl Engine {
    pub(super) fn configure(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        workspace: String,
        model: Option<String>,
        effort: Option<String>,
    ) {
        if state.snapshot.setup.is_none() {
            receipt.error = Some("This provider does not require setup".into());
            return;
        }
        if !state.snapshot.sessions.is_empty() {
            receipt.error = Some("Setup cannot change after the first message".into());
            return;
        }
        let path = match std::fs::canonicalize(&workspace) {
            Ok(path) if path.is_dir() => path,
            _ => {
                receipt.error = Some("Choose an existing workspace directory".into());
                return;
            }
        };
        let setup = state.snapshot.setup.as_mut().unwrap();
        let workspace = path.to_string_lossy().to_string();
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
                    self.publish(state);
                }
                Err(e) => receipt.error = Some(e),
            }
            return;
        }
        state.setup_generation += 1;
        let generation = state.setup_generation;
        if let Some(job) = state.setup_job.take() {
            job.abort();
        }
        setup.workspace = workspace;
        setup.checking = true;
        setup.selection = None;
        setup.availability = None;
        setup.error = None;
        receipt.accepted = true;
        self.publish(state);
        let weak = Arc::downgrade(&self.0);
        let provider = self.0.provider.clone();
        state.setup_job = Some(tokio::spawn(async move {
            let result = provider.inspect(path).await;
            if let Some(inner) = weak.upgrade() {
                let mut state = inner.state.lock().unwrap();
                if state.closing || state.setup_generation != generation {
                    return;
                }
                let setup = state.snapshot.setup.as_mut().unwrap();
                setup.checking = false;
                match result {
                    Ok(availability) => {
                        match select(&availability, &setup.provider, model, effort) {
                            Ok(selection) => setup.selection = Some(selection),
                            Err(error) => setup.error = Some(error),
                        }
                        setup.availability = Some(availability);
                    }
                    Err(error) => setup.error = Some(error),
                }
                Engine(inner.clone()).publish(&mut state);
            }
        }));
    }
    pub(super) fn answer(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        session_id: String,
        request_id: String,
        option_id: String,
    ) {
        let Some(session) = state
            .snapshot
            .sessions
            .first_mut()
            .filter(|s| s.id == session_id)
        else {
            receipt.error = Some("Session not found".into());
            return;
        };
        if session.turns[0].status != TurnStatus::Working {
            receipt.error = Some("This Turn no longer accepts answers".into());
            return;
        }
        let Some(request) = session.requests.iter_mut().find(|r| r.id == request_id) else {
            receipt.error = Some("Request not found".into());
            return;
        };
        if request.status != RequestStatus::Pending || request.selected_option.is_some() {
            receipt.error = Some("Request is no longer answerable or already submitting".into());
            return;
        }
        if !request.options.iter().any(|o| o.id == option_id) {
            receipt.error = Some("Invalid approval choice".into());
            return;
        }
        let Some(runtime) = state.runtimes.last() else {
            receipt.error = Some("Provider response path is gone".into());
            return;
        };
        let permit = ResponsePermit::default();
        let control = ProviderControl::Answer {
            reference: request.provider_reference.clone(),
            option_id: option_id.clone(),
            permit: permit.clone(),
        };
        request.selected_option = Some(option_id);
        state.response_permits.insert(request_id, permit);
        receipt.accepted = true;
        receipt.session_id = Some(session_id);
        receipt.turn_id = Some(session.turns[0].id.clone());
        // The accepted selection disables competing answers before provider I/O starts.
        if runtime.controls.send(control).is_err() {
            request.status = RequestStatus::Expired;
            request.uncertain = true;
        }
        self.publish(state);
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
    .ok_or("Choose an available Codex model")?;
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
