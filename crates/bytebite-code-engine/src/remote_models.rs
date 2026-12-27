//! Remote model catalog read and next-turn selection. The host authenticates
//! and checks the read/operate scope before calling here. This module only
//! reads the already known provider catalog and dispatches the canonical
//! ConfigureSessionModel command: it never runs a provider check, changes a
//! provider binding or forwards a raw renderer command.
use super::*;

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
            return Some(
                summary
                    .next_model_selection
                    .as_ref()
                    .unwrap_or(&summary.latest_model_selection)
                    .clone(),
            );
        };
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
        let selection = session
            .summary
            .next_model_selection
            .as_ref()
            .unwrap_or(&session.summary.latest_model_selection);
        let mut models = Vec::new();
        let mut truncated = false;
        if let Some((availability, _)) =
            crate::provider_checks::session_catalog(&state, &session.summary)
        {
            let mut ordered: Vec<&ModelInfo> = availability.models.iter().collect();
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
        }
        let reason = selection_block(&state, session);
        let editable = reason.is_none();
        Ok(Reply::Models {
            catalog: Box::new(RemoteModelCatalog {
                session_id: session.summary.id.clone(),
                provider: label(&session.summary.provider),
                revision,
                selection: public_selection(selection),
                permission: permission(&state, &session.summary),
                supports_attachments: Some(
                    state
                        .providers
                        .descriptor(&session.summary.provider_instance)
                        .is_some_and(|provider| provider.capabilities.attachments),
                ),
                models,
                editable,
                reason,
                truncated,
            }),
        })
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
