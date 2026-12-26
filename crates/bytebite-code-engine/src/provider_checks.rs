use super::directory_identity;
use super::folder_reads::FolderReads;
use super::local_errors::{ErrorProvider, LocalError};
use super::{
    Effect, Engine, FOLDER_READ_ATTEMPTS, RuntimeRecovery, State, StoreRuntimeRegistry, draft, id,
    model_memory, reported_model_options,
};
use bytebite_code_contracts::{
    CommandReceipt, EngineEvent, EngineUpdate, EntityUpdate, ProviderAvailability, ProviderCatalog,
    ProviderCheckFailure, SessionSummary,
};
use bytebite_code_provider::{Provider, RuntimeRegistry};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

/// A check or usage read borrows a workspace or the adapter's kept
/// directory. Only a temporary fallback belongs to this job.
pub(super) struct CheckDirectory {
    pub(super) path: PathBuf,
    temporary: bool,
}

impl CheckDirectory {
    pub(super) async fn resolve(
        provider: Arc<dyn Provider>,
        workspace: Option<PathBuf>,
    ) -> Result<Self, String> {
        if let Some(path) = workspace {
            return Ok(Self {
                path,
                temporary: false,
            });
        }
        tokio::task::spawn_blocking(move || {
            if let Some(directory) = provider.passive_check_directory() {
                return directory.map(|path| Self {
                    path,
                    temporary: false,
                });
            }
            let path = std::env::temp_dir().join(format!("bytebite-code-provider-check-{}", id()));
            std::fs::create_dir(&path)
                .map_err(|error| format!("Could not create provider check directory: {error}"))?;
            Ok(Self {
                path,
                temporary: true,
            })
        })
        .await
        .map_err(|error| format!("Provider check directory failed: {error}"))?
    }

    /// Wait for removal after the provider has released its runtime.
    pub(super) async fn release(self) {
        if self.temporary {
            let _ = tokio::task::spawn_blocking(move || drop(self)).await;
        }
    }
}

impl Drop for CheckDirectory {
    fn drop(&mut self) {
        if self.temporary {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// Where one provider check runs and which draft it may fill.
struct CheckTarget {
    draft_generation: Option<u64>,
    workspace: Option<PathBuf>,
    model: Option<String>,
    effort: Option<String>,
}

/// A settled check's answer for the draft that waits on it.
struct CheckAnswer {
    draft_generation: Option<u64>,
    result: Result<ProviderAvailability, String>,
    model: Option<String>,
    effort: Option<String>,
}

pub(super) fn session_catalog<'a>(
    state: &'a State,
    session: &SessionSummary,
) -> Option<(&'a ProviderAvailability, &'a str)> {
    let check = state.provider_checks.get(&session.provider_instance)?;
    if check.provider != session.provider || check.checking || check.error.is_some() {
        return None;
    }
    Some((
        check.availability.as_ref()?,
        check.catalog_revision.as_deref()?,
    ))
}

impl Engine {
    /// A real request can be rejected even when the CLI's passive login
    /// check succeeded. Withdraw that check without forcing another prompt,
    /// retrying a login or cancelling work already running in other Sessions.
    pub(super) fn reject_prompt_authentication(
        &self,
        state: &mut State,
        instance: &str,
        generation: u64,
        message: &str,
    ) {
        if state.provider_check_generations.get(instance) != Some(&generation)
            || state.provider_is_updating(instance)
        {
            return;
        }
        let Some(mut check) = state.provider_checks.get(instance).cloned() else {
            return;
        };
        if check.checking || check.error.is_some() {
            return;
        }
        let Some(available) = check.availability.take() else {
            return;
        };
        state
            .maintenance
            .versions_without_catalog
            .insert(instance.into(), available.version);
        check.catalog_revision = None;
        check.failure = Some(ProviderCheckFailure::AuthenticationRejected);
        check.error = Some(message.into());
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        self.stale_attachments(state, false, |id, _| id == instance);
        self.reconcile_checked_installation(state, instance);
        self.recheck_command_catalogs(state, instance);
        if let Some(mut draft) = state.draft.clone().filter(|draft| {
            draft.provider_instance == instance && !draft.checking && draft.availability.is_some()
        }) {
            draft.availability = None;
            draft.selection = None;
            draft.error = Some(message.into());
            self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
        }
    }

    pub(super) fn observe_provider_version(
        &self,
        state: &mut State,
        instance: &str,
        generation: u64,
        version: &str,
    ) {
        if state.provider_is_updating(instance) {
            return;
        }
        if state
            .provider_check_generations
            .get(instance)
            .copied()
            .unwrap_or(0)
            != generation
        {
            return;
        }
        self.stale_attachments(state, false, |id, launched| {
            id == instance && launched.is_some_and(|launched| launched != version)
        });
        let Some(check) = state.provider_checks.get(instance) else {
            return;
        };
        if check.checking {
            state
                .provider_observed_versions
                .insert(instance.into(), (generation, version.into()));
        } else if state
            .installed_version(instance)
            .is_some_and(|checked| checked != version)
        {
            self.start_unchecked_instance(state, instance.into());
        }
    }

    /// Called once by the host on its async runtime after opening the store.
    /// A prior Configure/Retry already counts as the primary's startup check.
    pub fn start_provider_checks(&self) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if state.startup_checks_started || state.closing {
            return;
        }
        state.startup_checks_started = true;
        self.start_update_poller(&mut state);
        if Self::storage_failed(&state) || state.store.is_none() {
            self.fail_unchecked(
                &mut state,
                "History is unavailable; provider checks cannot start",
            );
            return;
        }
        if let Some(recovery) = &state.runtime_recovery_error {
            if matches!(recovery, RuntimeRecovery::Cleaning) {
                let mut events = self.0.updates.subscribe();
                let weak = Arc::downgrade(&self.0);
                state.startup_check_waiter = Some(tokio::spawn(async move {
                    loop {
                        match events.recv().await {
                            Ok(EngineEvent {
                                update: EngineUpdate::RuntimeRecoveryChanged { error },
                                ..
                            }) => {
                                if let Some(inner) = weak.upgrade() {
                                    let engine = Self(inner);
                                    let Ok(mut state) = engine.0.lock_state() else {
                                        return;
                                    };
                                    if state.closing {
                                        return;
                                    }
                                    if let Some(error) = error {
                                        engine.fail_unchecked(&mut state, &error);
                                    } else {
                                        engine.start_unchecked(&mut state);
                                    }
                                }
                                return;
                            }
                            Ok(_) => {}
                            Err(broadcast::error::RecvError::Lagged(_)) => {
                                if let Some(inner) = weak.upgrade() {
                                    let engine = Self(inner);
                                    let Ok(mut state) = engine.0.lock_state() else {
                                        return;
                                    };
                                    if state.closing {
                                        return;
                                    }
                                    match &state.runtime_recovery_error {
                                        None => {
                                            engine.start_unchecked(&mut state);
                                            return;
                                        }
                                        Some(RuntimeRecovery::Failed(error)) => {
                                            let error = error.clone();
                                            engine.fail_unchecked(&mut state, &error);
                                            return;
                                        }
                                        Some(RuntimeRecovery::Cleaning) => {}
                                    }
                                } else {
                                    return;
                                }
                            }
                            Err(broadcast::error::RecvError::Closed) => return,
                        }
                    }
                }));
            } else {
                let error = recovery.to_string();
                self.fail_unchecked(&mut state, &error);
            }
            return;
        }
        self.start_unchecked(&mut state);
    }

    fn fail_unchecked(&self, state: &mut State, error: &str) {
        let checks: Vec<_> = state
            .provider_checks
            .values()
            .filter(|check| check.check_required)
            .cloned()
            .collect();
        for mut check in checks {
            check.checking = false;
            check.availability = None;
            check.catalog_revision = None;
            check.failure = Some(ProviderCheckFailure::Failed);
            check.error = Some(error.into());
            self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        }
        if let Some(mut draft) = state.draft.clone() {
            draft.checking = false;
            draft.availability = None;
            draft.selection = None;
            draft.error = Some(error.into());
            self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
        }
    }

    fn start_unchecked(&self, state: &mut State) {
        if !state.restart_ready {
            for session in state.sessions.values() {
                self.expire_side_chat(&session.summary);
            }
        }
        self.start_restart_continuations(state);
        self.sync_all_limit_wakes(state);
        // Startup recovery has settled and continuations are armed, so the
        // sweep sees the Sessions that still have work.
        self.sweep_inactive(state);
        self.schedule_output_cleanup(state);
        let pending: Vec<_> = state
            .provider_checks
            .values()
            .filter(|check| {
                check.check_required
                    && !state
                        .provider_check_attempted
                        .contains(&check.provider_instance)
            })
            .map(|check| check.provider_instance.clone())
            .collect();
        for instance in pending {
            self.start_unchecked_instance(state, instance);
        }
    }

    pub(super) fn start_unchecked_instance(&self, state: &mut State, instance: String) {
        self.start_unchecked_instance_with(state, instance, true);
    }

    pub(super) fn refresh_instance_from_maintenance(&self, state: &mut State, instance: String) {
        let before = state
            .provider_check_generations
            .get(&instance)
            .copied()
            .unwrap_or_default();
        self.start_unchecked_instance_with(state, instance.clone(), false);
        if let Some(&after) = state.provider_check_generations.get(&instance)
            && after != before
        {
            state
                .maintenance
                .record_maintenance_recheck(instance, after);
        }
    }

    fn start_unchecked_instance_with(
        &self,
        state: &mut State,
        instance: String,
        invalidate_refresh: bool,
    ) {
        if state
            .draft
            .as_ref()
            .is_some_and(|draft| draft.provider_instance == instance)
        {
            let Some(mut draft) = state.draft.clone() else {
                return;
            };
            state.draft_generation += 1;
            let generation = state.draft_generation;
            draft.checking = true;
            draft.availability = None;
            draft.selection = None;
            draft.error = None;
            let folder = draft.workspace.clone();
            self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
            if folder.is_empty() {
                self.inspect_instance_with(
                    state,
                    instance,
                    Some(generation),
                    None,
                    state.draft_model.clone(),
                    state.draft_effort.clone(),
                    invalidate_refresh,
                );
                return;
            }
            // The draft's folder can sit on a stalled mount: resolve it off the
            // lock. The check counts as running from now, and its job is the
            // instance's check job, so an update, a recheck or shutdown stops it.
            let Some(check_generation) =
                self.begin_instance_check(state, &instance, invalidate_refresh)
            else {
                return;
            };
            let weak = Arc::downgrade(&self.0);
            let job_instance = instance.clone();
            let job = tokio::spawn(async move {
                let path = PathBuf::from(&folder);
                let resolved = tokio::task::spawn_blocking(move || {
                    directory_identity::existing_directory(&path)
                })
                .await
                .ok()
                .flatten();
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                let engine = Self(inner);
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                if state.closing
                    || Self::storage_failed(&state)
                    || state.provider_check_generations.get(&instance) != Some(&check_generation)
                {
                    return;
                }
                let target = engine
                    .resolved_draft_target(&mut state, &instance, generation, &folder, resolved);
                // Replaces this job's own entry with the check it starts.
                engine.run_instance_check(&mut state, instance, check_generation, target);
            });
            state.provider_check_jobs.insert(job_instance, job);
        } else {
            self.inspect_instance_with(state, instance, None, None, None, None, invalidate_refresh);
        }
    }

    /// What a startup check whose draft folder has resolved runs against: the
    /// draft's folder while the draft still waits on it, else a neutral folder.
    fn resolved_draft_target(
        &self,
        state: &mut State,
        instance: &str,
        generation: u64,
        folder: &str,
        resolved: Option<PathBuf>,
    ) -> CheckTarget {
        let neutral = CheckTarget {
            draft_generation: None,
            workspace: None,
            model: None,
            effort: None,
        };
        let Some(mut draft) = state.draft.clone().filter(|draft| {
            state.draft_generation == generation
                && draft.provider_instance == instance
                && draft.workspace == folder
        }) else {
            return neutral;
        };
        let Some(workspace) = resolved else {
            draft.checking = false;
            draft.error = Some("Choose an existing workspace directory".into());
            self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
            return neutral;
        };
        CheckTarget {
            draft_generation: Some(generation),
            workspace: Some(workspace),
            model: state.draft_model.clone(),
            effort: state.draft_effort.clone(),
        }
    }

    pub(super) fn recheck_provider(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
        reads: &FolderReads,
    ) -> Option<Effect> {
        if state.installing(&instance) {
            receipt.error = Some("Wait for installation to finish before checking.".into());
            return None;
        }
        if let Err(error) = state.admit_while_updating(&instance) {
            receipt.error = Some(error);
            return None;
        }
        let Some(check) = state.provider_checks.get(&instance) else {
            receipt.error = Some("Provider instance not found".into());
            return None;
        };
        if !check.check_required {
            receipt.error = Some("This provider does not expose a passive check".into());
            return None;
        }
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(error.to_string());
            return None;
        }
        receipt.accepted = true;
        let Some(mut draft) = state
            .draft
            .clone()
            .filter(|draft| draft.provider_instance == instance)
        else {
            return Some(Effect::RecheckSecondary {
                provider_instance: instance,
            });
        };
        let workspace = reads.directory(&draft.workspace);
        if workspace.is_none() && !draft.workspace.is_empty() {
            return Some(Effect::RecheckSecondary {
                provider_instance: instance,
            });
        }
        state.draft_generation += 1;
        draft.checking = true;
        draft.availability = None;
        draft.selection = None;
        draft.error = None;
        changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
        Some(Effect::Inspect {
            generation: state.draft_generation,
            workspace,
            model: state.draft_model.clone(),
            effort: state.draft_effort.clone(),
        })
    }

    pub(super) fn inspect(
        &self,
        state: &mut State,
        generation: u64,
        workspace: Option<PathBuf>,
        model: Option<String>,
        effort: Option<String>,
    ) {
        let Some(instance) = state
            .draft
            .as_ref()
            .map(|draft| draft.provider_instance.clone())
        else {
            return;
        };
        self.inspect_instance(state, instance, Some(generation), workspace, model, effort);
    }

    pub(super) fn inspect_instance(
        &self,
        state: &mut State,
        instance: String,
        draft_generation: Option<u64>,
        workspace: Option<PathBuf>,
        model: Option<String>,
        effort: Option<String>,
    ) {
        self.inspect_instance_with(
            state,
            instance,
            draft_generation,
            workspace,
            model,
            effort,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn inspect_instance_with(
        &self,
        state: &mut State,
        instance: String,
        draft_generation: Option<u64>,
        workspace: Option<PathBuf>,
        model: Option<String>,
        effort: Option<String>,
        invalidate_refresh: bool,
    ) {
        if let Some(generation) = self.begin_instance_check(state, &instance, invalidate_refresh) {
            let target = CheckTarget {
                draft_generation,
                workspace,
                model,
                effort,
            };
            self.run_instance_check(state, instance, generation, target);
        }
    }

    /// Marks the instance as checking and fences earlier checks; `None` while an
    /// update defers it.
    fn begin_instance_check(
        &self,
        state: &mut State,
        instance: &str,
        invalidate_refresh: bool,
    ) -> Option<u64> {
        if state.installing(instance) || state.defer_provider_inspection(instance) {
            return None;
        }
        if invalidate_refresh {
            self.invalidate_release_refresh(state);
        }
        state.cancel_provider_check(instance);
        state.provider_check_attempted.insert(instance.to_owned());
        let generation = state
            .provider_check_generations
            .entry(instance.to_owned())
            .or_default();
        *generation += 1;
        let generation = *generation;
        state.provider_observed_versions.remove(instance);
        state.maintenance.versions_without_catalog.remove(instance);
        let mut check = state.provider_checks.get(instance).cloned()?;
        check.install = None;
        check.checking = true;
        check.availability = None;
        check.catalog_revision = None;
        check.failure = None;
        check.error = None;
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        Some(generation)
    }

    fn run_instance_check(
        &self,
        state: &mut State,
        instance: String,
        generation: u64,
        target: CheckTarget,
    ) {
        let CheckTarget {
            draft_generation,
            workspace,
            model,
            effort,
        } = target;
        let Some(provider) = state.providers.adapter(&instance) else {
            self.fail_changed_profile_folder(state, &instance, draft_generation);
            return;
        };
        // The profile folder is read by the job, outside the engine lock.
        let folder = state.providers.profile_folder(&instance);
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), instance.clone()));
        let job_instance = instance.clone();
        let job = tokio::spawn(async move {
            if !folder.unchanged().await {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                let engine = Self(inner);
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                if !state.closing
                    && !Self::storage_failed(&state)
                    && state.provider_check_generations.get(&job_instance) == Some(&generation)
                {
                    engine.fail_changed_profile_folder(&mut state, &job_instance, draft_generation);
                }
                return;
            }
            let mut installed = None;
            let mut result = match CheckDirectory::resolve(provider.clone(), workspace).await {
                Ok(directory) => {
                    let result = provider
                        .inspect_with_version(
                            directory.path.clone(),
                            Some(registry),
                            &mut installed,
                        )
                        .await;
                    directory.release().await;
                    result
                }
                Err(error) => Err(error.into()),
            };
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let current = |state: &State| {
                !state.closing
                    && !Self::storage_failed(state)
                    && state.provider_check_generations.get(&job_instance) == Some(&generation)
            };
            let (answer, mut folder) = {
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                if !current(&state) {
                    return;
                }
                let checked_version = result
                    .as_ref()
                    .ok()
                    .map(|availability| &availability.version)
                    .or(installed.as_ref());
                if let Some(version) = checked_version
                    && state
                        .provider_observed_versions
                        .get(&job_instance)
                        .is_some_and(|(observed_generation, observed)| {
                            *observed_generation == generation && observed != version
                        })
                {
                    installed = None;
                    result = Err("Provider version changed during the check; retry".into());
                }
                // What Sessions reported joins the listed models; a model the
                // listing dropped loses it (GEN-302 slice 5).
                if let Ok(availability) = &mut result
                    && availability.compatibility.refusal().is_none()
                {
                    state
                        .listed_models
                        .insert(job_instance.clone(), availability.models.clone());
                    if let Some(update) =
                        reported_model_options::prune(&state, &job_instance, &availability.models)
                    {
                        engine.transition(&mut state, vec![update], None, true);
                    }
                    availability.models =
                        reported_model_options::merged(&state, &job_instance, &availability.models);
                }
                if let Ok(availability) = &result {
                    engine.stale_attachments(&mut state, false, |instance, launched| {
                        instance == job_instance
                            && launched.is_some_and(|version| version != availability.version)
                    });
                }
                let Some(mut check) = state.provider_checks.get(&job_instance).cloned() else {
                    return;
                };
                check.checking = false;
                match &result {
                    Ok(availability) => {
                        if availability.compatibility.refusal().is_none() {
                            check.last_successful_catalog = Some(ProviderCatalog {
                                version: availability.version.clone(),
                                models: availability.models.clone(),
                            });
                            check.catalog_revision = Some(id());
                        }
                        check.capabilities.dashboard_generation = provider
                            .supports_dashboard(&availability.version)
                            .then_some(true);
                        check.availability = Some(availability.clone());
                    }
                    Err(error) => {
                        let provider = ErrorProvider::from_name(&check.provider);
                        engine.record_local_error(
                            if error.failure == ProviderCheckFailure::SignedOut {
                                LocalError::ProviderSignedOut(provider)
                            } else {
                                LocalError::ProviderCheck(provider)
                            },
                        );
                        check.failure = Some(error.failure.clone());
                        check.error = Some(error.message.clone());
                    }
                }
                engine.publish(&mut state, EntityUpdate::ProviderCheckChanged { check });
                if result.is_err()
                    && let Some(version) = installed
                {
                    state
                        .maintenance
                        .versions_without_catalog
                        .insert(job_instance.clone(), version);
                }
                engine.reconcile_checked_installation(&mut state, &job_instance);
                engine.probe_installation(&mut state, &job_instance);
                if result.is_ok() {
                    engine.read_usage_limits(
                        &mut state,
                        &job_instance,
                        bytebite_code_provider::diagnostics::Operation::LimitsCheck,
                    );
                }
                engine.recheck_command_catalogs(&mut state, &job_instance);
                let answer = CheckAnswer {
                    draft_generation,
                    result: result.map_err(|error| error.message),
                    model,
                    effort,
                };
                let folder = engine.answer_draft(&mut state, &job_instance, &answer, None);
                (answer, folder)
            };
            // A waiting draft's folder is read off the lock. Once the check has
            // settled, only a new check can make a draft wait again, so this
            // reads at most once more after the draft moves.
            for _ in 0..FOLDER_READ_ATTEMPTS {
                let Some(path) = folder.take() else {
                    return;
                };
                let read = PathBuf::from(&path);
                let exists = tokio::task::spawn_blocking(move || {
                    directory_identity::existing_directory(&read).is_some()
                })
                .await
                .unwrap_or(false);
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                if !current(&state) {
                    return;
                }
                folder =
                    engine.answer_draft(&mut state, &job_instance, &answer, Some((&path, exists)));
            }
        });
        state.provider_check_jobs.insert(instance, job);
    }
}

impl Engine {
    fn fail_changed_profile_folder(
        &self,
        state: &mut State,
        instance: &str,
        draft_generation: Option<u64>,
    ) {
        self.stale_attachments(state, true, |id, _| id == instance);
        let error = "The provider configuration directory no longer exists or has changed";
        if let Some(mut check) = state.provider_checks.get(instance).cloned() {
            check.checking = false;
            check.failure = Some(ProviderCheckFailure::Failed);
            check.error = Some(error.into());
            self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        }
        self.reconcile_checked_installation(state, instance);
        self.recheck_command_catalogs(state, instance);
        // The draft of the check's generation, or one that switched to this
        // instance while the check ran and waits on it.
        if let Some(mut draft) = state.draft.clone().filter(|draft| {
            draft.provider_instance == instance
                && (draft_generation == Some(state.draft_generation) || draft.checking)
        }) {
            draft.checking = false;
            draft.availability = None;
            draft.selection = None;
            draft.error = Some(error.into());
            self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
        }
    }

    /// Answers the draft a settled check fills: the draft of the check's
    /// generation, or a draft of this instance that waits on the check after
    /// switching to the instance or moving folders while it ran. A waiting
    /// draft in a folder takes the answer only while that folder exists, so
    /// this returns the folder to read when `read` does not answer for it.
    fn answer_draft(
        &self,
        state: &mut State,
        instance: &str,
        answer: &CheckAnswer,
        read: Option<(&str, bool)>,
    ) -> Option<String> {
        let mut draft = state
            .draft
            .clone()
            .filter(|draft| draft.provider_instance == instance)?;
        let target_changed = answer.draft_generation != Some(state.draft_generation);
        if target_changed {
            if !draft.checking {
                return None;
            }
            if !draft.workspace.is_empty() {
                match read {
                    Some((folder, true)) if folder == draft.workspace => {}
                    Some((folder, false)) if folder == draft.workspace => {
                        draft.checking = false;
                        draft.error = Some("Choose an existing workspace directory".into());
                        self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
                        return None;
                    }
                    _ => return Some(draft.workspace),
                }
            }
        }
        draft.checking = false;
        match &answer.result {
            Ok(availability) => {
                let (requested_model, requested_effort) = if target_changed {
                    (state.draft_model.clone(), state.draft_effort.clone())
                } else {
                    (answer.model.clone(), answer.effort.clone())
                };
                let (model, effort) = model_memory::recall(
                    state,
                    instance,
                    availability,
                    requested_model,
                    requested_effort,
                );
                match draft::select(availability, &draft.provider, model, effort) {
                    Ok(selection) => {
                        state.draft_model = Some(selection.model.clone());
                        state.draft_effort = selection.effort.clone();
                        draft.selection = Some(selection);
                    }
                    Err(error) => draft.error = Some(error),
                }
                draft.availability = Some(availability.clone());
            }
            Err(error) => draft.error = Some(error.clone()),
        }
        self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
        None
    }
}
