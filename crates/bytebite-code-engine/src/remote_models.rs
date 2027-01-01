//! Remote model catalog read and next-turn selection. The host authenticates
//! and checks the read/operate scope before calling here. This module only
//! reads the already known provider catalog and dispatches the canonical
//! ConfigureSessionModel command: it never runs a provider check, changes a
//! provider binding or forwards a raw renderer command.
use super::*;
use bytebite_code_contracts::HiddenModels;

const MAX_MODELS: usize = 48;
const MAX_EFFORTS: usize = 16;
const MAX_TEXT_CHARS: usize = 160;

const ARCHIVED: &str = "Archived sessions are read-only.";
const MODEL_UNAVAILABLE: &str = "The provider model catalog is unavailable.";
pub(super) const MODEL_REFUSED: &str =
    "Choose an available model and reasoning effort for this session.";
const PROVIDER_CHANGED: &str = "The session's provider changed. Reopen the session.";
fn valid_selection(selection: &ModelSelection) -> bool {
    let clean = |value: &str| !value.is_empty() && !value.chars().any(char::is_control);
    clean(&selection.provider)
        && clean(&selection.model)
        && selection.provider.chars().count() <= 256
        && selection.model.chars().count() <= 256
        && selection
            .effort
            .as_ref()
            .is_none_or(|effort| clean(effort) && effort.chars().count() <= 256)
}

fn fitted(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .take(limit)
        .collect()
}

fn folder(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .find(|part| !part.is_empty() && !matches!(*part, "." | "..") && !part.ends_with(':'))
        .unwrap_or("Workspace")
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_TEXT_CHARS)
        .collect()
}

fn label(value: &str) -> String {
    if value.starts_with(['/', '\\']) || value.as_bytes().get(1) == Some(&b':') {
        return folder(value);
    }
    fitted(value, MAX_TEXT_CHARS)
}

fn token(value: &str) -> Option<String> {
    if value.is_empty()
        || value.chars().count() > MAX_TEXT_CHARS
        || value.chars().any(char::is_control)
        || value.starts_with(['/', '\\'])
        || value.as_bytes().get(1) == Some(&b':')
    {
        return None;
    }
    Some(value.to_owned())
}

fn public_selection(selection: &ModelSelection) -> ModelSelection {
    ModelSelection {
        provider: label(&selection.provider),
        model: label(&selection.model),
        effort: selection.effort.as_deref().map(label),
        modes: selection.modes.clone(),
    }
}

fn permission(state: &State, summary: &SessionSummary) -> Option<WorkModeInfo> {
    let catalog = state
        .providers
        .adapter(&summary.provider_instance)?
        .work_mode_catalog()?;
    let modes = summary.next_work_modes.as_ref()?;
    let entry = catalog
        .runtime_modes
        .iter()
        .find(|mode| mode.id == modes.runtime_mode)?;
    let plan = modes.interaction_mode == InteractionMode::Plan;
    Some(WorkModeInfo {
        id: token(&entry.id)?,
        label: label(&catalog.label(modes)?),
        description: if plan {
            "Plan is active. Change execution permissions on the host computer.".into()
        } else {
            format!(
                "{} Change this setting on the host computer.",
                label(&entry.description)
            )
        },
        level: if plan {
            PermissionLevel::ApprovalRequired
        } else {
            entry.level
        },
        warning: !plan && entry.warning,
    })
}

fn selection_block(state: &State, session: &SessionState) -> Option<String> {
    let summary = &session.summary;
    if summary.side_chat_parent_id.is_some()
        || state.closing
        || state.deleting_sessions.contains(&summary.id)
    {
        return Some(MISSING.into());
    }
    if summary.archive.is_some() {
        return Some(ARCHIVED.into());
    }
    if Engine::storage_failed(state) || state.runtime_recovery_error.is_some() {
        return Some(STORAGE.into());
    }
    if state.recovering_worktrees.contains(&summary.id)
        || summary
            .worktree
            .as_ref()
            .is_some_and(|worktree| worktree.state != SessionWorktreeState::Ready)
    {
        return Some(STALE.into());
    }
    let instance = &summary.provider_instance;
    let adapter = state.providers.adapter(instance);
    if adapter.is_none()
        || state.providers.is_retired(instance)
        || state
            .providers
            .descriptor(instance)
            .is_none_or(|descriptor| descriptor.name != summary.provider)
    {
        return Some(PROVIDER_CHANGED.into());
    }
    let Some((availability, _)) = crate::provider_checks::session_catalog(state, summary) else {
        return Some(MODEL_UNAVAILABLE.into());
    };
    if availability.compatibility.refusal().is_some() {
        return Some(MODEL_UNAVAILABLE.into());
    }
    None
}

fn model_option(model: &ModelInfo) -> Option<(RemoteModelOption, bool)> {
    let id = token(&model.id)?;
    let mut efforts = Vec::new();
    let mut truncated = false;
    for effort in &model.efforts {
        if efforts.len() >= MAX_EFFORTS {
            truncated = true;
            break;
        }
        let Some(effort) = token(effort) else {
            truncated = true;
            continue;
        };
        if !efforts.contains(&effort) {
            efforts.push(effort);
        }
    }
    let default_effort = (!model.default_effort.is_empty()
        && efforts.contains(&model.default_effort))
    .then(|| model.default_effort.clone());
    Some((
        RemoteModelOption {
            id,
            label: label(&model.label),
            efforts,
            default_effort,
            is_default: model.is_default,
            modes: model.modes.clone(),
        },
        truncated,
    ))
}

impl Engine {
    /// Called under the same admission lock and revision fence as the template.
    pub(crate) fn remote_launch_model(
        state: &State,
        session: &SessionState,
        choice: Option<ModelSelection>,
    ) -> Option<ModelSelection> {
        let summary = &session.summary;
        let Some(choice) = choice else {
            return Some(crate::model_modes::next_session(state, summary));
        };
        let choice = without_modes(choice);
        if selection_block(state, session).is_some()
            || !valid_selection(&choice)
            || choice.provider != summary.provider
        {
            return None;
        }
        let (catalog, _) = crate::provider_checks::session_catalog(state, summary)?;
        choice.matches_catalog(&catalog.models).then_some(choice)
    }

    pub(crate) fn remote_models(&self, session_id: &str) -> Result<Reply, String> {
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        store(&state)?;
        let session = state.sessions.get(session_id).ok_or(MISSING)?;
        if session.summary.side_chat_parent_id.is_some()
            || state.closing
            || state.deleting_sessions.contains(session_id)
        {
            return Err(MISSING.into());
        }
        let revision = super::send::revision(&state, session)?;
        Ok(Reply::Models {
            catalog: Box::new(catalog(
                &state,
                &session.summary,
                revision,
                selection_block(&state, session),
            )),
        })
    }

    pub(super) fn remote_launch_providers(&self, session_id: &str) -> Result<Reply, String> {
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        let session = state.sessions.get(session_id).ok_or(MISSING)?;
        let source = &session.summary;
        let latest = store(&state)?.latest_turn(session_id).map_err(history)?;
        if source.side_chat_parent_id.is_some()
            || Self::remote_template_allowed(&state, source, &latest).is_none()
        {
            return Err(STALE.into());
        }
        let revision = super::send::revision(&state, session)?;
        let mut providers = Vec::new();
        for id in state.providers.instance_ids() {
            let Some(descriptor) = state.providers.descriptor(&id) else {
                continue;
            };
            let current = id == source.provider_instance;
            let name = state
                .providers
                .active_profiles
                .iter()
                .find(|p| p.provider_instance == id)
                .map(|p| label(&p.display_name))
                .unwrap_or_else(|| label(&descriptor.name));
            let models = if current {
                let mut target = source.clone();
                target.next_model_selection =
                    Some(crate::model_modes::next_session(&state, source));
                Some(catalog(
                    &state,
                    &target,
                    revision.clone(),
                    selection_block(&state, session),
                ))
            } else {
                harness(&state, source, &revision, &id)
                    .map(|(target, token)| catalog(&state, &target, token, None))
            };
            providers.push(RemoteHarness {
                name,
                provider: label(&descriptor.name),
                current,
                failure: state
                    .provider_checks
                    .get(&id)
                    .and_then(|check| check.failure.clone()),
                catalog: models,
            });
        }
        Ok(Reply::LaunchProviders {
            revision,
            providers,
        })
    }

    // Resolve only a host-issued choice against the current binding and model list.
    pub(crate) fn remote_harness(
        state: &State,
        session: &SessionState,
        token: &str,
        choice: &ModelSelection,
    ) -> Option<SessionSummary> {
        let revision = super::send::revision(state, session).ok()?;
        let (mut target, _) = state
            .providers
            .instance_ids()
            .iter()
            .filter_map(|id| harness(state, &session.summary, &revision, id))
            .find(|(_, key)| key == token)?;
        let (availability, _) = crate::provider_checks::session_catalog(state, &target)?;
        let choice = without_modes(choice.clone());
        if !valid_selection(&choice)
            || choice.provider != target.provider
            || !choice.matches_catalog(&availability.models)
        {
            return None;
        }
        target.next_model_selection = Some(choice);
        Some(target)
    }
}

/// A remote device has no control for a mode, so a mode it sends is only a copy
/// of the source Session's, which the new Session does not inherit.
fn without_modes(choice: ModelSelection) -> ModelSelection {
    ModelSelection {
        modes: vec![],
        ..choice
    }
}

// Project an independent draft. Neither the source Session nor the desktop draft changes.
fn harness(
    state: &State,
    source: &SessionSummary,
    revision: &str,
    id: &str,
) -> Option<(SessionSummary, String)> {
    use crate::agent_calls::{permission_level, rank};
    if id == source.provider_instance || state.providers.is_retired(id) {
        return None;
    }
    let adapter = state.providers.adapter(id)?;
    let modes = adapter.work_mode_catalog()?;
    let ceiling = permission_level(
        state,
        &source.provider_instance,
        source.next_work_modes.as_ref(),
    )?;
    let interaction_mode = source.next_work_modes.as_ref()?.interaction_mode;
    if interaction_mode == InteractionMode::Plan && !modes.supports_plan {
        return None;
    }
    let preferred =
        crate::default_runtime_mode::start_modes(&state.providers, &state.settings, id)?;
    let preferred = modes
        .runtime_modes
        .iter()
        .find(|m| m.id == preferred.runtime_mode)?;
    let limit = rank(ceiling).min(rank(preferred.level));
    let mode = modes
        .runtime_modes
        .iter()
        .filter(|m| rank(m.level) <= limit)
        .max_by_key(|m| rank(m.level))?;
    let mut target = source.clone();
    target.provider_instance = id.into();
    target.provider = adapter.descriptor().name;
    target.next_work_modes = Some(WorkModes {
        runtime_mode: mode.id.clone(),
        interaction_mode,
    });
    let (available, version) = crate::provider_checks::session_catalog(state, &target)?;
    // What the user hides changes the offer, never the identity of one already chosen.
    let starting = |hidden: &HiddenModels| {
        let (model, effort) =
            crate::model_memory::recall_shown(state, id, available, hidden, None, None);
        crate::draft::select(available, &target.provider, model, effort).ok()
    };
    let offered = starting(&crate::hidden_models::of(state, id))?;
    let identity = starting(&HiddenModels::default());
    target.next_model_selection = Some(offered);
    let template = Engine::remote_template(state, &target)?;
    let token = digest((
        revision,
        id,
        state.providers.binding_revision(id),
        version,
        &target.next_work_modes,
        &identity,
        template,
    ))
    .ok()?;
    Some((target, token))
}

fn catalog(
    state: &State,
    summary: &SessionSummary,
    revision: String,
    reason: Option<String>,
) -> RemoteModelCatalog {
    let selection = summary
        .next_model_selection
        .as_ref()
        .unwrap_or(&summary.latest_model_selection);
    let mut models = Vec::new();
    let mut hidden_models = Vec::new();
    let mut truncated = false;
    if let Some((availability, _)) = crate::provider_checks::session_catalog(state, summary) {
        let hidden = crate::hidden_models::of(state, &summary.provider_instance);
        let mut ordered: Vec<&ModelInfo> = availability
            .models
            .iter()
            .filter(|model| model.id == selection.model || !hidden.hides(model))
            .collect();
        // Keep the current model visible even when a provider lists more
        // models than a bounded remote reply carries.
        ordered.sort_by_key(|model| {
            if model.id == selection.model {
                0
            } else if model.is_default {
                1
            } else {
                2
            }
        });
        for model in ordered {
            if models.len() >= MAX_MODELS {
                truncated = true;
                break;
            }
            match model_option(model) {
                Some((option, omitted)) => {
                    truncated |= omitted;
                    models.push(option);
                }
                None => truncated = true,
            }
        }
        hidden_models.extend(
            availability
                .models
                .iter()
                .filter(|model| model.id != selection.model && hidden.hides(model))
                .filter_map(|model| Some(model_option(model)?.0))
                .take(MAX_MODELS),
        );
    }

    let editable = reason.is_none();
    RemoteModelCatalog {
        session_id: summary.id.clone(),
        provider: label(&summary.provider),
        revision,
        selection: public_selection(selection),
        permission: permission(state, summary),
        hidden_models,
        supports_attachments: Some(
            state
                .providers
                .descriptor(&summary.provider_instance)
                .is_some_and(|provider| provider.capabilities.attachments),
        ),
        models,
        editable,
        reason,
        truncated,
    }
}

pub(super) fn plan_model(
    state: &State,
    session: &SessionState,
    revision: &str,
    selection: &ModelSelection,
    command_id: String,
) -> Result<Command, String> {
    let summary = &session.summary;
    if !valid_selection(selection) || selection.provider != summary.provider {
        return Err(MODEL_REFUSED.into());
    }
    if super::send::revision(state, session)? != revision {
        return Err(STALE.into());
    }
    if let Some(reason) = selection_block(state, session) {
        return Err(reason);
    }
    let (_, catalog_revision) =
        crate::provider_checks::session_catalog(state, summary).ok_or(MODEL_UNAVAILABLE)?;
    Ok(Command::ConfigureSessionModel {
        command_id,
        session_id: summary.id.clone(),
        expected_provider_instance: summary.provider_instance.clone(),
        expected_catalog_revision: catalog_revision.to_owned(),
        model_selection: selection.clone(),
    })
}
