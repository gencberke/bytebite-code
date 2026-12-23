use super::history_store::AgentRecords;
use super::local_errors::{ErrorProvider, LocalError};
use super::{Engine, State, StoreRuntimeRegistry, draft, id};
use bytebite_code_contracts::{
    EntityUpdate, ModelSelection, ProviderAvailability, Setting, TITLE_MODEL_SETTING_KEY,
    TitleModelSelection,
};
use bytebite_code_provider::diagnostics::{Operation, Phase};
use bytebite_code_provider::title::{TIMEOUT, TitleRequest};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::task::JoinHandle;

pub(super) struct TitleWorkspace(pub(super) PathBuf);

impl TitleWorkspace {
    pub(super) fn create() -> Result<Self, String> {
        let temporary_root =
            bytebite_code_contracts::path_spelling::canonical(std::env::temp_dir())
                .map_err(|error| error.to_string())?;
        let path = temporary_root.join(format!("bytebite-code-title-{}", id()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut directory = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            directory.mode(0o700);
        }
        directory.create(&path).map_err(|error| error.to_string())?;
        Ok(Self(path))
    }
}

impl Drop for TitleWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn fallback(text: &str) -> String {
    text.chars().take(64).collect()
}

pub(super) enum Generation {
    Title,
    Dashboard,
}

pub(super) fn generation_choice(
    state: &State,
    selection: TitleModelSelection,
    purpose: Generation,
) -> Result<(ModelSelection, &ProviderAvailability), String> {
    let check = state
        .provider_checks
        .get(&selection.provider_instance)
        .filter(|check| {
            !check.checking && check.error.is_none() && check.catalog_revision.is_some()
        })
        .ok_or("The provider's model catalog is unavailable")?;
    match purpose {
        Generation::Title if check.capabilities.title_generation != Some(true) => {
            return Err("This provider does not support title generation".into());
        }
        Generation::Dashboard if check.capabilities.dashboard_generation != Some(true) => {
            return Err("This provider does not support Dashboard".into());
        }
        _ => {}
    }
    let availability = check
        .availability
        .as_ref()
        .ok_or("Generation requires a checked provider model catalog")?;
    if let Some(reason) = &availability.title_unavailable_reason {
        return Err(reason.clone());
    }
    let selection = draft::select(
        availability,
        &check.provider,
        Some(selection.model),
        selection.effort,
    )?;
    Ok((selection, availability))
}

pub(super) fn validate_title_setting(state: &State, setting: &Setting) -> Result<(), String> {
    let selection: TitleModelSelection = serde_json::from_value(setting.value.clone())
        .map_err(|_| "Choose a provider, model, and reasoning effort for titles")?;
    if selection.provider_instance.trim().is_empty() || selection.model.trim().is_empty() {
        return Err("Choose a provider and model for titles".into());
    }
    generation_choice(state, selection, Generation::Title).map(|_| ())
}

impl Engine {
    pub(super) fn schedule_title(
        &self,
        state: &mut State,
        session_id: String,
        first_message: String,
    ) {
        let Some(title_model) = state.settings.get(TITLE_MODEL_SETTING_KEY) else {
            return;
        };
        let Ok(selection) =
            serde_json::from_value::<TitleModelSelection>(title_model.value.clone())
        else {
            return;
        };
        let binding = selection.provider_instance.clone();
        if state.provider_is_updating(&binding) {
            return;
        }
        let Ok((selection, availability)) = generation_choice(state, selection, Generation::Title)
        else {
            return;
        };
        let Some(provider) = state.providers.adapter(&binding) else {
            return;
        };
        // The profile folder is checked by the job, off the engine lock.
        let folder = state.providers.profile_folder(&binding);
        let provider = provider.for_turn();
        let error_provider = ErrorProvider::from_name(&selection.provider);
        let expected_version = availability.version.clone();
        let expected_executable = availability.executable.clone();
        let engine = Arc::downgrade(&self.0);
        let target = session_id.clone();
        let activity = self.activity(&selection.provider, Operation::Title, Phase::Started);
        let job = tokio::spawn(async move {
            // A changed profile folder skips the title, as it always has.
            let folder_unchanged = folder.unchanged().await;
            let result = tokio::time::timeout(TIMEOUT, async {
                if !folder_unchanged {
                    return Err(String::new());
                }
                let workspace = TitleWorkspace::create()?;
                let runtime_registry = Arc::new(StoreRuntimeRegistry::new(engine.clone(), binding));
                provider
                    .generate_title(TitleRequest {
                        activity: activity.clone(),
                        workspace: workspace.0.clone(),
                        first_message,
                        selection,
                        expected_version,
                        expected_executable,
                        runtime_registry,
                    })
                    .await
            })
            .await;
            if let Some(inner) = engine.upgrade() {
                let engine = Self(inner);
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                let Some(job) = state
                    .update_live(&target, |live| live.title_job.take())
                    .flatten()
                else {
                    return;
                };
                state.retain_finished_title_job(job);
                if state.closing || Self::storage_failed(&state) || !folder_unchanged {
                    return;
                }
                let Ok(Ok(title)) = result else {
                    if let Some(activity) = &activity {
                        activity.record(Phase::Failed);
                    }
                    engine.record_local_error(LocalError::TitleGeneration(error_provider));
                    return;
                };
                let title = title.trim();
                if title.is_empty()
                    || title.chars().count() > 64
                    || title.chars().any(char::is_control)
                {
                    if let Some(activity) = &activity {
                        activity.record(Phase::Failed);
                    }
                    engine.record_local_error(LocalError::TitleGeneration(error_provider));
                    return;
                }
                if let Some(activity) = &activity {
                    activity.record(Phase::Succeeded);
                }
                let Some(session) = state.sessions.get(&target) else {
                    return;
                };
                if session.summary.title != title {
                    let mut summary = session.summary.clone();
                    summary.title = title.into();
                    // A delegated child titled here was given no title by its
                    // delegate call: its task and its line take this one.
                    let task = match summary
                        .delegated_by
                        .as_ref()
                        .map(|lineage| Engine::retitled_task(&state, &lineage.task_id, title))
                    {
                        Some(Err(error)) => {
                            engine.fail_storage_read(&mut state, &error);
                            return;
                        }
                        Some(Ok(task)) => task,
                        None => None,
                    };
                    let mut changes = vec![EntityUpdate::SessionChanged { session: summary }];
                    let tasks = match task {
                        Some((task, entry)) => {
                            changes.extend(entry);
                            vec![task]
                        }
                        None => vec![],
                    };
                    let records = AgentRecords {
                        request: None,
                        tasks,
                    };
                    let agent = (!records.tasks.is_empty()).then_some(&records);
                    engine.transition_recording(&mut state, changes, None, true, agent);
                }
            }
        });
        state.live_mut(&session_id).title_job.replace(job);
    }
}

impl State {
    pub(super) fn retain_finished_title_job(&mut self, job: JoinHandle<()>) {
        self.finishing_title_jobs.retain(|job| !job.is_finished());
        self.finishing_title_jobs.push(job);
    }

    pub(super) fn cancel_title(&mut self, session_id: &str) {
        if let Some(job) = self
            .update_live(session_id, |live| live.title_job.take())
            .flatten()
        {
            job.abort();
            self.retain_finished_title_job(job);
        }
    }
}
