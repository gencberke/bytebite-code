use super::local_errors::{ErrorProvider, LocalError};
use super::{
    Effect, Engine, RuntimeRecovery, State, StoreRuntimeRegistry, draft, id, model_memory,
};
use sphyrna_contracts::{
    CommandReceipt, DraftState, EngineEvent, EngineUpdate, EntityUpdate, ProviderAvailability,
    ProviderCatalog, SessionSummary,
};
use sphyrna_provider::RuntimeRegistry;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

/// A neutral directory lets startup inspect a provider before a workspace exists.
/// It is owned by this check and is removed after its provider runtime is reaped.
pub(super) struct CheckDirectory(pub(super) PathBuf);

impl CheckDirectory {
    pub(super) fn create() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("bytebite-code-provider-check-{}", id()));
        std::fs::create_dir(&path)
            .map_err(|error| format!("Could not create provider check directory: {error}"))?;
        Ok(Self(path))
    }
}

impl Drop for CheckDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn target(draft: &DraftState) -> Option<PathBuf> {
    if draft.workspace.is_empty() {
        return None;
    }
    std::fs::canonicalize(&draft.workspace)
        .ok()
        .filter(|path| path.is_dir())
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
        } else if check
            .availability
            .as_ref()
            .is_some_and(|availability| availability.version != version)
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
        self.start_restart_continuations(state);
        // Startup recovery has settled and continuations are armed, so the
        // sweep sees the Sessions that still have work.
        self.sweep_inactive(state);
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
            let workspace = target(&draft);
            if workspace.is_none() && !draft.workspace.is_empty() {
                draft.checking = false;
                draft.availability = None;
                draft.selection = None;
                draft.error = Some("Choose an existing workspace directory".into());
                self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
                self.inspect_instance(state, instance, None, None, None, None);
                return;
            }
            draft.checking = true;
            draft.availability = None;
            draft.selection = None;
            draft.error = None;
            self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
            self.inspect_instance(
                state,
                instance,
                Some(generation),
                workspace,
                state.draft_model.clone(),
                state.draft_effort.clone(),
            );
        } else {
            self.inspect_instance(state, instance, None, None, None, None);
        }
    }

    pub(super) fn recheck_provider(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
    ) -> Option<Effect> {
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
        let workspace = target(&draft);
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
        if state.defer_provider_inspection(&instance) {
            return;
        }
        state.cancel_provider_check(&instance);
        state.provider_check_attempted.insert(instance.clone());
        let generation = state
            .provider_check_generations
            .entry(instance.clone())
            .or_default();
        *generation += 1;
        let generation = *generation;
        state.provider_observed_versions.remove(&instance);
        let Some(mut check) = state.provider_checks.get(&instance).cloned() else {
            return;
        };
        check.checking = true;
        check.availability = None;
        check.catalog_revision = None;
        check.error = None;
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        let Some(provider) = state.providers.get(&instance) else {
            self.stale_attachments(state, true, |id, _| id == instance);
            let error = "The provider configuration directory no longer exists or has changed";
            if let Some(mut check) = state.provider_checks.get(&instance).cloned() {
                check.checking = false;
                check.error = Some(error.into());
                self.publish(state, EntityUpdate::ProviderCheckChanged { check });
            }
            if draft_generation.is_some_and(|generation| generation == state.draft_generation)
                && let Some(mut draft) = state
                    .draft
                    .clone()
                    .filter(|s| s.provider_instance == instance)
            {
                draft.checking = false;
                draft.availability = None;
                draft.selection = None;
                draft.error = Some(error.into());
                self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
            }
            return;
        };
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), instance.clone()));
        let job_instance = instance.clone();
        let job = tokio::spawn(async move {
            let neutral = if workspace.is_none() {
                Some(CheckDirectory::create())
            } else {
                None
            };
            let mut result = match (neutral.as_ref(), workspace) {
                (Some(Err(error)), _) => Err(error.clone()),
                (Some(Ok(directory)), _) => {
                    provider.inspect(directory.0.clone(), Some(registry)).await
                }
                (None, Some(workspace)) => provider.inspect(workspace, Some(registry)).await,
                (None, None) => Err("Provider check has no directory".into()),
            };
            // The directory is dropped only after inspect has returned and released its runtime.
            drop(neutral);
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if state.closing
                || Self::storage_failed(&state)
                || state.provider_check_generations.get(&job_instance) != Some(&generation)
            {
                return;
            }
            if let Ok(availability) = &result
                && state
                    .provider_observed_versions
                    .get(&job_instance)
                    .is_some_and(|(observed_generation, observed)| {
                        *observed_generation == generation && *observed != availability.version
                    })
            {
                result = Err("Provider version changed during the check; retry".into());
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
                    check.availability = Some(availability.clone());
                }
                Err(error) => {
                    engine.record_local_error(LocalError::ProviderCheck(ErrorProvider::from_name(
                        &check.provider,
                    )));
                    check.error = Some(error.clone());
                }
            }
            engine.publish(&mut state, EntityUpdate::ProviderCheckChanged { check });
            if let Ok(availability) = &result {
                engine.reconcile_update_notice(&mut state, &job_instance, &availability.version);
            }
            engine.probe_installation(&mut state, &job_instance);
            if result.is_ok() {
                engine.read_usage_limits(&mut state, &job_instance, true);
            }
            let draft_matches = match draft_generation {
                Some(expected) => state.draft_generation == expected,
                None => state.draft.as_ref().is_some_and(|draft| {
                    draft.provider_instance == job_instance
                        && draft.checking
                        && (draft.workspace.is_empty() || target(draft).is_some())
                }),
            };
            if draft_matches
                && let Some(mut draft) = state
                    .draft
                    .clone()
                    .filter(|draft| draft.provider_instance == job_instance)
            {
                draft.checking = false;
                match result {
                    Ok(availability) => {
                        let (model, effort) = model_memory::recall(
                            &state,
                            &job_instance,
                            &availability,
                            model,
                            effort,
                        );
                        match draft::select(&availability, &draft.provider, model, effort) {
                            Ok(selection) => {
                                state.draft_model = Some(selection.model.clone());
                                state.draft_effort = selection.effort.clone();
                                draft.selection = Some(selection);
                            }
                            Err(error) => draft.error = Some(error),
                        }
                        draft.availability = Some(availability);
                    }
                    Err(error) => {
                        draft.error = Some(error);
                    }
                }
                engine.publish(
                    &mut state,
                    EntityUpdate::DraftChanged { draft: Some(draft) },
                );
            }
        });
        state.provider_check_jobs.insert(instance, job);
    }
}
