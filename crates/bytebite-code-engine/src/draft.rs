use super::folder_reads::FolderReads;
use super::provider_registry::ProviderRegistry;
use super::{Effect, Engine, State, default_runtime_mode, id, model_memory};
use bytebite_code_contracts::{
    CommandReceipt, DraftState, EntityUpdate, ModelSelection, WorkspaceCheckout,
};
use std::path::Path;

pub(super) struct DraftTarget<'a> {
    pub workspace: String,
    pub project_id: Option<String>,
    /// What the chosen folder resolved to, read before the engine lock.
    pub reads: &'a FolderReads,
}

pub(super) fn checkout_for(workspace: &str) -> Option<WorkspaceCheckout> {
    if workspace.is_empty() {
        return None;
    }
    bytebite_code_checkpoint::read_workspace_checkout(Path::new(workspace))
}

/// The draft a window opens on. The registry's starting instance decides its provider;
/// once every provider was removed it keeps the primary's name and asks for one.
pub(super) fn starting(providers: &ProviderRegistry, workspace: String) -> Option<DraftState> {
    let starting = providers.starting_id();
    let instance = starting
        .clone()
        .unwrap_or_else(|| providers.primary_id().to_owned());
    let provider = providers.registered(&instance)?;
    let descriptor = provider.descriptor();
    if !descriptor.requires_setup {
        return None;
    }
    let modes = provider.work_mode_catalog();
    Some(DraftState {
        work_mode_revision: id(),
        work_modes: modes.as_ref().map(|catalog| catalog.default_modes.clone()),
        checkout: checkout_for(&workspace),
        workspace_choice: None,
        launch_workspace: None,
        worktrees_unavailable: None,
        provider_instance: instance,
        project_id: None,
        workspace,
        provider: descriptor.name,
        checking: false,
        availability: None,
        selection: None,
        error: starting
            .is_none()
            .then(|| super::provider_profiles::CHOOSE_PROVIDER.into()),
        runtime_mode: modes
            .and_then(|catalog| catalog.label(&catalog.default_modes))
            .unwrap_or(descriptor.runtime_mode),
    })
}

/// Hydrates `draft` from the instance's cached or in-flight passive provider check.
/// Returns `true` when no new `Effect::Inspect` should be spawned.
fn apply_cached_check(
    state: &mut State,
    draft: &mut DraftState,
    model: Option<String>,
    effort: Option<String>,
) -> bool {
    let Some(check) = state.provider_checks.get(&draft.provider_instance).cloned() else {
        return false;
    };
    if check.checking {
        // The in-flight check captured the old target's selection. Its answer
        // must revalidate this folder and use the new target's preferences.
        state.draft_generation += 1;
        state.draft_model = model;
        state.draft_effort = effort;
        draft.checking = true;
        draft.availability = None;
        draft.selection = None;
        draft.error = None;
        return true;
    }
    if let Some(availability) = check.availability {
        let (recalled_model, recalled_effort) = model_memory::recall(
            state,
            &draft.provider_instance,
            &availability,
            model,
            effort,
        );
        match select(
            &availability,
            &draft.provider,
            recalled_model,
            recalled_effort,
        ) {
            Ok(selection) => {
                state.draft_model = Some(selection.model.clone());
                state.draft_effort = selection.effort.clone();
                draft.selection = Some(selection);
                draft.error = None;
            }
            Err(error) => {
                draft.selection = None;
                draft.error = Some(error);
            }
        }
        draft.checking = false;
        draft.availability = Some(availability);
        return true;
    }
    if let Some(error) = check.error {
        if error.starts_with("Choose an existing workspace directory:") {
            return false;
        }
        draft.checking = false;
        draft.availability = None;
        draft.selection = None;
        draft.error = Some(error);
        return true;
    }
    false
}

impl Engine {
    pub(super) fn select_provider(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
        reads: &FolderReads,
    ) -> Option<Effect> {
        let Some(descriptor) = state.providers.descriptor(&instance) else {
            receipt.error = Some("Provider instance not found".into());
            return None;
        };
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(error.to_string());
            return None;
        }
        if state
            .draft
            .as_ref()
            .is_some_and(|draft| draft.provider_instance == instance)
        {
            receipt.accepted = true;
            return None;
        }
        state.draft_generation += 1;
        state.draft_model = None;
        state.draft_effort = None;
        let previous = state.draft.as_ref();
        let workspace = previous
            .map(|s| s.workspace.clone())
            .unwrap_or_else(|| self.0.fixture_workspace.to_string_lossy().into_owned());
        let project_id = previous.and_then(|s| s.project_id.clone());
        let path = reads.directory(&workspace);
        // The workspace choice survives a provider change.
        let workspace_choice = previous.and_then(|s| s.workspace_choice.clone());
        let launch_workspace = previous.and_then(|s| s.launch_workspace.clone());
        let checkout = reads.checkout(&workspace);
        let mut draft = DraftState {
            work_mode_revision: id(),
            work_modes: None,
            checkout,
            workspace_choice,
            launch_workspace,
            worktrees_unavailable: None,
            provider_instance: instance.clone(),
            project_id,
            workspace,
            provider: descriptor.name,
            checking: false,
            availability: None,
            selection: None,
            error: None,
            runtime_mode: descriptor.runtime_mode,
        };
        default_runtime_mode::start(&mut draft, &state.providers, &state.settings);
        receipt.accepted = true;
        if !descriptor.requires_setup {
            changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
            return None;
        }
        if apply_cached_check(state, &mut draft, None, None) {
            changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
            return None;
        }
        draft.checking = true;
        changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
        Some(Effect::Inspect {
            generation: state.draft_generation,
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
        target: DraftTarget<'_>,
        model: Option<String>,
        effort: Option<String>,
    ) -> Option<Effect> {
        let DraftTarget {
            workspace,
            project_id,
            reads,
        } = target;
        let Some(current_draft) = &state.draft else {
            receipt.error = Some("This provider does not require setup".into());
            return None;
        };
        if state
            .providers
            .descriptor(&current_draft.provider_instance)
            .is_none()
        {
            receipt.error = Some(super::provider_profiles::CHOOSE_PROVIDER.into());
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
            match reads.directory(&target) {
                Some(path) => Some(path),
                None => {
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
        let Some(mut draft) = state.draft.clone() else {
            receipt.error = Some("This provider does not use a draft setup".into());
            return None;
        };
        let workspace = path
            .as_deref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target_changed = workspace != draft.workspace || project_id != draft.project_id;
        if target_changed {
            draft.work_mode_revision = id();
            // Another Project or folder starts again from its checkout (GEN-74).
            draft.workspace_choice = None;
            draft.launch_workspace = None;
        }
        draft.project_id = project_id;
        draft.workspace = workspace;
        draft.checkout = reads.checkout(&draft.workspace);

        let cached_availability = draft.availability.clone().or_else(|| {
            state
                .provider_checks
                .get(&draft.provider_instance)
                .filter(|check| !check.checking && check.error.is_none())
                .and_then(|check| check.availability.clone())
        });
        if model.is_some()
            && !draft.checking
            && let Some(availability) = cached_availability
        {
            let (model, effort) = model_memory::recall(
                state,
                &draft.provider_instance,
                &availability,
                model,
                effort,
            );
            let selected = select(&availability, &draft.provider, model, effort);
            match selected {
                Ok(selection) => {
                    // A model that comes with another Project or folder is its default or a
                    // suggestion, not a choice the user made for this provider.
                    if !target_changed {
                        model_memory::remember(
                            state,
                            changes,
                            &draft.provider_instance,
                            &selection,
                        );
                    }
                    state.draft_model = Some(selection.model.clone());
                    state.draft_effort = selection.effort.clone();
                    draft.selection = Some(selection);
                    draft.availability = Some(availability);
                    draft.error = None;
                    receipt.accepted = true;
                }
                Err(e) => receipt.error = Some(e),
            }
            changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
            return None;
        }

        // Switching projects/workspaces reuses the cached provider check so composer changes
        // never re-spawn the provider CLI. An explicit no-model Configure on the same target
        // still acts as a manual refresh.
        if target_changed || state.installing(&draft.provider_instance) {
            let preserved_model = model.clone().or_else(|| {
                draft
                    .selection
                    .as_ref()
                    .map(|selection| selection.model.clone())
            });
            let preserved_effort = effort.clone().or_else(|| {
                if model.is_none() {
                    draft
                        .selection
                        .as_ref()
                        .and_then(|selection| selection.effort.clone())
                } else {
                    None
                }
            });
            if apply_cached_check(state, &mut draft, preserved_model, preserved_effort) {
                receipt.accepted = true;
                changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
                return None;
            }
        }

        state.draft_generation += 1;
        state.draft_model = model.clone();
        state.draft_effort = effort.clone();
        let generation = state.draft_generation;
        draft.checking = true;
        draft.selection = None;
        draft.availability = None;
        draft.error = None;
        receipt.accepted = true;
        changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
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
        let Some(mut draft) = state.draft.clone() else {
            return;
        };
        state.draft_generation += 1;
        let instance = draft.provider_instance.clone();
        *state
            .provider_check_generations
            .entry(instance.clone())
            .or_default() += 1;
        state.cancel_provider_check(&instance);
        if !state.installing(&instance)
            && let Some(mut check) = state.provider_checks.get(&instance).cloned()
        {
            check.checking = false;
            check.availability = None;
            check.catalog_revision = None;
            check.failure = Some(bytebite_code_contracts::ProviderCheckFailure::InvalidWorkspace);
            check.error = Some(error.clone());
            changes.push(EntityUpdate::ProviderCheckChanged { check });
        }
        if workspace != draft.workspace || project_id != draft.project_id {
            draft.work_mode_revision = id();
        }
        draft.workspace = workspace;
        draft.project_id = project_id;
        draft.checkout = None;
        draft.workspace_choice = None;
        draft.launch_workspace = None;
        draft.checking = false;
        draft.availability = None;
        draft.selection = None;
        draft.error = Some(error);
        changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
    }
}

pub(super) fn select(
    availability: &bytebite_code_contracts::ProviderAvailability,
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
    // A model that offers no effort runs without one (OpenCode's, until a
    // Session reports its efforts); an effort named for it is refused.
    let effort = match effort {
        None if choice.efforts.is_empty() => None,
        effort => Some(effort.unwrap_or_else(|| choice.default_effort.clone())),
    };
    if effort
        .as_ref()
        .is_some_and(|effort| !choice.efforts.contains(effort))
    {
        return Err("Choose a supported reasoning effort".into());
    }
    Ok(ModelSelection {
        provider: provider.into(),
        model: choice.id.clone(),
        effort,
    })
}
