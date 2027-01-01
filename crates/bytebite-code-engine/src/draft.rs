use super::command_decision::{Decision, Refused};
use super::folder_reads::FolderReads;
use super::provider_registry::ProviderRegistry;
use super::{
    Effect, Engine, State, default_runtime_mode, hidden_models, id, model_memory, model_modes,
};
use bytebite_code_contracts::{
    DraftState, EntityUpdate, ModelMode, ModelSelection, ProviderAvailability,
    ProviderCheckFailure, WorkspaceCheckout, automatic_effort,
};
use std::path::Path;

pub(super) struct DraftTarget<'a> {
    pub workspace: String,
    pub project_id: Option<String>,
    /// Another provider for the draft; `None` keeps its own.
    pub provider_instance: Option<String>,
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
            Ok(mut selection) => {
                keep_modes(state, &availability, &mut selection);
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
        if check.failure == Some(ProviderCheckFailure::InvalidWorkspace) {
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
        instance: String,
        reads: &FolderReads,
    ) -> Result<Decision, Refused> {
        let descriptor = state
            .providers
            .descriptor(&instance)
            .ok_or("Provider instance not found")?;
        if let Some(error) = &state.runtime_recovery_error {
            return Err(error.to_string().into());
        }
        if state
            .draft
            .as_ref()
            .is_some_and(|draft| draft.provider_instance == instance)
        {
            return Ok(Decision::default());
        }
        state.draft_generation += 1;
        state.draft_model = None;
        state.draft_effort = None;
        state.draft_modes.clear();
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
        let mut effect = None;
        if descriptor.requires_setup && !apply_cached_check(state, &mut draft, None, None) {
            draft.checking = true;
            effect = Some(Effect::Inspect {
                generation: state.draft_generation,
                workspace: path,
                model: None,
                effort: None,
            });
        }
        Ok(Decision {
            changes: vec![EntityUpdate::DraftChanged { draft: Some(draft) }],
            effect,
            ..Default::default()
        })
    }

    pub(super) fn configure(
        &self,
        state: &mut State,
        target: DraftTarget<'_>,
        model: Option<String>,
        effort: Option<String>,
        modes: Vec<ModelMode>,
    ) -> Result<Decision, Refused> {
        let DraftTarget {
            workspace,
            project_id,
            provider_instance,
            reads,
        } = target;
        if let Some(error) = &state.runtime_recovery_error {
            return Err(error.to_string().into());
        }
        let Some(current_draft) = &state.draft else {
            return Err("This provider does not require setup".into());
        };
        let moved_to =
            provider_instance.filter(|instance| *instance != current_draft.provider_instance);
        let instance = moved_to
            .as_ref()
            .unwrap_or(&current_draft.provider_instance);
        let Some(descriptor) = state.providers.descriptor(instance) else {
            return Err(super::provider_profiles::CHOOSE_PROVIDER.into());
        };
        if moved_to.is_some() && !descriptor.requires_setup {
            return Err("This provider does not require setup".into());
        }
        let target = if let Some(project_id) = &project_id {
            match state.projects.get(project_id) {
                Some(project) => project.root.clone(),
                None => {
                    return Err("Project not found".into());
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
                    let changes = self.invalid_target(state, target, project_id, error.clone());
                    return Err(Refused::Recorded {
                        error,
                        refusal: None,
                        archive_blocker: None,
                        changes,
                    });
                }
            }
        };
        if project_id.is_none() && path.is_some() && self.requires_managed_workspace() {
            return Err("Choose a Project or use a managed workspace".into());
        }
        let Some(mut draft) = state.draft.clone() else {
            return Err("This provider does not use a draft setup".into());
        };
        let workspace = path
            .as_deref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(instance) = &moved_to {
            draft.provider_instance = instance.clone();
            draft.provider = descriptor.name;
            draft.runtime_mode = descriptor.runtime_mode;
            draft.work_mode_revision = id();
            draft.work_modes = None;
            draft.checking = false;
            draft.availability = None;
            draft.selection = None;
            draft.error = None;
            default_runtime_mode::start(&mut draft, &state.providers, &state.settings);
        }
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
        let mut changes = vec![];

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
            let selected = select(&availability, &draft.provider, model, effort)
                .and_then(|selection| with_modes(selection, modes, &availability));
            let refusal = match selected {
                Ok(selection) => {
                    // A model that comes with another Project or folder is its default or a
                    // suggestion, not a choice the user made for this provider.
                    if !target_changed {
                        model_memory::remember(
                            state,
                            &mut changes,
                            &draft.provider_instance,
                            &selection,
                        );
                    }
                    state.draft_model = Some(selection.model.clone());
                    state.draft_effort = selection.effort.clone();
                    state.draft_modes = selection.modes.clone();
                    if moved_to.is_some() {
                        // A check of the provider it left must not fill this draft.
                        state.draft_generation += 1;
                    }
                    draft.selection = Some(selection);
                    draft.availability = Some(availability);
                    draft.error = None;
                    None
                }
                // The draft stays with the provider it has.
                Err(error) if moved_to.is_some() => return Err(error.into()),
                Err(error) => Some(error),
            };
            changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
            return match refusal {
                None => Ok(Decision {
                    changes,
                    ..Default::default()
                }),
                Some(error) => Err(Refused::Recorded {
                    error,
                    refusal: None,
                    archive_blocker: None,
                    changes,
                }),
            };
        }

        // Switching projects/workspaces reuses the cached provider check so composer changes
        // never re-spawn the provider CLI. An explicit no-model Configure on the same target
        // still acts as a manual refresh.
        if moved_to.is_some() {
            state.draft_generation += 1;
        }
        if model.is_some() || moved_to.is_some() {
            state.draft_model = model.clone();
            state.draft_modes = modes;
        }
        if target_changed || moved_to.is_some() || state.installing(&draft.provider_instance) {
            // A model that was hidden since does not come along to another place.
            let kept = draft.selection.as_ref().filter(|selection| {
                let hidden = hidden_models::of(state, &draft.provider_instance);
                let listed = draft.availability.as_ref().map(|a| a.models.as_slice());
                model.is_none()
                    && !hidden_models::hides(&hidden, listed.unwrap_or_default(), &selection.model)
            });
            let preserved_model = model
                .clone()
                .or_else(|| kept.map(|selection| selection.model.clone()));
            let preserved_effort = effort
                .clone()
                .or_else(|| kept.and_then(|selection| selection.effort.clone()));
            if apply_cached_check(state, &mut draft, preserved_model, preserved_effort) {
                return Ok(Decision {
                    changes: vec![EntityUpdate::DraftChanged { draft: Some(draft) }],
                    ..Default::default()
                });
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
        Ok(Decision {
            changes: vec![EntityUpdate::DraftChanged { draft: Some(draft) }],
            effect: Some(Effect::Inspect {
                generation,
                workspace: path,
                model,
                effort,
            }),
            ..Default::default()
        })
    }

    fn invalid_target(
        &self,
        state: &mut State,
        workspace: String,
        project_id: Option<String>,
        error: String,
    ) -> Vec<EntityUpdate> {
        let Some(mut draft) = state.draft.clone() else {
            return vec![];
        };
        let mut changes = vec![];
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
            check.failure = Some(ProviderCheckFailure::InvalidWorkspace);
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
        changes
    }
}

/// The draft once its message started a Session, when it must change: modes and
/// Persistent belong to that Session alone. `AfterCommit::draft_reset` follows it.
pub(super) fn after_start(state: &State) -> Option<DraftState> {
    let mut draft = state.draft.clone()?;
    let selection = draft.selection.as_mut()?;
    let listed = draft
        .availability
        .as_ref()
        .and_then(|availability| availability.models.iter().find(|m| m.id == selection.model));
    let next = model_modes::for_new_session(selection, listed);
    if *selection == next {
        return None;
    }
    *selection = next;
    Some(draft)
}

/// `selection` with the modes chosen for it, each of which its model must offer.
pub(super) fn with_modes(
    mut selection: ModelSelection,
    modes: Vec<ModelMode>,
    availability: &ProviderAvailability,
) -> Result<ModelSelection, String> {
    selection.modes = modes;
    if !selection.matches_catalog(&availability.models) {
        return Err("Choose a mode this model offers".into());
    }
    Ok(selection)
}

/// The draft's modes stay on while its model stays and still offers them. A
/// mode spends more, so it never follows the draft to another model.
pub(super) fn keep_modes(
    state: &mut State,
    availability: &ProviderAvailability,
    selection: &mut ModelSelection,
) {
    let offered = availability
        .models
        .iter()
        .find(|model| model.id == selection.model && state.draft_model.as_ref() == Some(&model.id))
        .map(|model| model.modes.as_slice())
        .unwrap_or_default();
    state.draft_modes.retain(|mode| offered.contains(mode));
    selection.modes = state.draft_modes.clone();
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
        Some(effort) => Some(effort),
        None => Some(
            automatic_effort(Some(&choice.default_effort), &choice.efforts)
                .ok_or("Choose a reasoning effort for this model")?
                .to_owned(),
        ),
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
        modes: vec![],
    })
}
