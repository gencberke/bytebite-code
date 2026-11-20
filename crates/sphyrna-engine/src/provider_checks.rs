use super::*;

/// A neutral directory lets startup inspect a provider before a workspace exists.
/// It is owned by this check and is removed after its provider runtime is reaped.
struct CheckDirectory(PathBuf);

impl CheckDirectory {
    fn create() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("sphyrna-provider-check-{}", id()));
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

fn target(setup: &SetupState) -> Option<PathBuf> {
    if setup.workspace.is_empty() {
        return None;
    }
    std::fs::canonicalize(&setup.workspace)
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

pub(super) fn note_version(
    state: &mut State,
    instance: &str,
    generation: u64,
    version: &str,
) -> Option<EntityUpdate> {
    if state
        .provider_check_generations
        .get(instance)
        .copied()
        .unwrap_or(0)
        != generation
    {
        return None;
    }
    let mut check = state.provider_checks.get(instance)?.clone();
    if check.checking {
        state
            .provider_observed_versions
            .insert(instance.into(), (generation, version.into()));
    }
    if check
        .availability
        .as_ref()
        .is_none_or(|availability| availability.version == version)
    {
        return None;
    }
    check.availability = None;
    check.catalog_revision = None;
    check.error = Some("Provider version changed; recheck is required".into());
    Some(EntityUpdate::ProviderCheckChanged { check })
}

impl Engine {
    /// Called once by the host on its async runtime after opening the store.
    /// A prior Configure/Retry already counts as the primary's startup check.
    pub fn start_provider_checks(&self) {
        let mut state = self.0.state.lock().unwrap();
        if state.startup_checks_started || state.closing {
            return;
        }
        state.startup_checks_started = true;
        if Self::storage_failed(&state) || state.store.is_none() {
            self.fail_unchecked(
                &mut state,
                "History is unavailable; provider checks cannot start",
            );
            return;
        }
        if let Some(error) = state.runtime_recovery_error.clone() {
            if error.starts_with("Cleaning up work from the previous application run") {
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
                                    let mut state = engine.0.state.lock().unwrap();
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
                                    let mut state = engine.0.state.lock().unwrap();
                                    if state.closing {
                                        return;
                                    }
                                    match state.runtime_recovery_error.clone() {
                                        None => { engine.start_unchecked(&mut state); return; }
                                        Some(error) if !error.starts_with("Cleaning up work from the previous application run") => {
                                            engine.fail_unchecked(&mut state, &error); return;
                                        }
                                        _ => {}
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
        if let Some(mut setup) = state.setup.clone() {
            setup.checking = false;
            setup.availability = None;
            setup.selection = None;
            setup.error = Some(error.into());
            self.publish(state, EntityUpdate::DraftChanged { setup: Some(setup) });
        }
    }

    fn start_unchecked(&self, state: &mut State) {
        self.start_restart_continuations(state);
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
            .setup
            .as_ref()
            .is_some_and(|setup| setup.provider_instance == instance)
        {
            state.setup_generation += 1;
            let generation = state.setup_generation;
            let mut setup = state.setup.clone().expect("primary requires setup");
            let workspace = target(&setup);
            if workspace.is_none() && !setup.workspace.is_empty() {
                setup.checking = false;
                setup.untested_version = None;
                setup.acknowledged_version = None;
                setup.availability = None;
                setup.selection = None;
                setup.error = Some("Choose an existing workspace directory".into());
                self.publish(state, EntityUpdate::DraftChanged { setup: Some(setup) });
                self.inspect_instance(state, instance, None, None, None, None);
                return;
            }
            setup.checking = true;
            setup.untested_version = None;
            setup.acknowledged_version = None;
            setup.availability = None;
            setup.selection = None;
            setup.error = None;
            self.publish(state, EntityUpdate::DraftChanged { setup: Some(setup) });
            self.inspect_instance(
                state,
                instance,
                Some(generation),
                workspace,
                state.setup_model.clone(),
                state.setup_effort.clone(),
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
        let Some(check) = state.provider_checks.get(&instance) else {
            receipt.error = Some("Provider instance not found".into());
            return None;
        };
        if !check.check_required {
            receipt.error = Some("This provider does not expose a passive check".into());
            return None;
        }
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(error.clone());
            return None;
        }
        receipt.accepted = true;
        if state
            .setup
            .as_ref()
            .is_none_or(|setup| setup.provider_instance != instance)
        {
            return Some(Effect::RecheckSecondary {
                provider_instance: instance,
            });
        }
        let mut setup = state.setup.clone().expect("primary requires setup");
        let workspace = target(&setup);
        if workspace.is_none() && !setup.workspace.is_empty() {
            return Some(Effect::RecheckSecondary {
                provider_instance: instance,
            });
        }
        state.setup_generation += 1;
        setup.checking = true;
        setup.untested_version = None;
        setup.acknowledged_version = None;
        setup.availability = None;
        setup.selection = None;
        setup.error = None;
        changes.push(EntityUpdate::DraftChanged { setup: Some(setup) });
        Some(Effect::Inspect {
            generation: state.setup_generation,
            workspace,
            model: state.setup_model.clone(),
            effort: state.setup_effort.clone(),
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
        self.inspect_instance(
            state,
            state
                .setup
                .as_ref()
                .expect("setup exists")
                .provider_instance
                .clone(),
            Some(generation),
            workspace,
            model,
            effort,
        );
    }

    pub(super) fn inspect_instance(
        &self,
        state: &mut State,
        instance: String,
        setup_generation: Option<u64>,
        workspace: Option<PathBuf>,
        model: Option<String>,
        effort: Option<String>,
    ) {
        state.cancel_provider_check(&instance);
        state.provider_check_attempted.insert(instance.clone());
        let generation = state
            .provider_check_generations
            .entry(instance.clone())
            .or_default();
        *generation += 1;
        let generation = *generation;
        state.provider_observed_versions.remove(&instance);
        let mut check = state.provider_checks[&instance].clone();
        check.checking = true;
        check.availability = None;
        check.catalog_revision = None;
        check.error = None;
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        let Some(provider) = state.providers.get(&instance) else {
            let error = "The provider configuration directory no longer exists or has changed";
            let mut check = state.provider_checks[&instance].clone();
            check.checking = false;
            check.error = Some(error.into());
            self.publish(state, EntityUpdate::ProviderCheckChanged { check });
            if setup_generation.is_some_and(|generation| generation == state.setup_generation)
                && let Some(mut setup) = state
                    .setup
                    .clone()
                    .filter(|s| s.provider_instance == instance)
            {
                setup.checking = false;
                setup.availability = None;
                setup.selection = None;
                setup.error = Some(error.into());
                self.publish(state, EntityUpdate::DraftChanged { setup: Some(setup) });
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
            let mut result = match neutral.as_ref() {
                Some(Err(error)) => Err(error.clone()),
                Some(Ok(directory)) => provider.inspect(directory.0.clone(), Some(registry)).await,
                None => provider.inspect(workspace.unwrap(), Some(registry)).await,
            };
            // The directory is dropped only after inspect has returned and released its runtime.
            drop(neutral);
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let mut state = engine.0.state.lock().unwrap();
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
            let mut check = state.provider_checks[&job_instance].clone();
            check.checking = false;
            match &result {
                Ok(availability) => {
                    check.last_successful_catalog = Some(ProviderCatalog {
                        version: availability.version.clone(),
                        models: availability.models.clone(),
                    });
                    check.availability = Some(availability.clone());
                    check.catalog_revision = Some(id());
                }
                Err(error) => {
                    engine.record_local_error(LocalError::ProviderCheck(ErrorProvider::from_name(
                        &check.provider,
                    )));
                    check.error = Some(error.clone());
                }
            }
            engine.publish(&mut state, EntityUpdate::ProviderCheckChanged { check });
            if setup_generation.is_some_and(|expected| state.setup_generation == expected)
                && state
                    .setup
                    .as_ref()
                    .is_some_and(|setup| setup.provider_instance == job_instance)
            {
                let acknowledged_versions = state.acknowledged(&job_instance);
                let mut setup = state.setup.clone().expect("primary requires setup");
                setup.checking = false;
                match result {
                    Ok(availability) => {
                        setup.untested_version =
                            (!availability.tested).then(|| availability.version.clone());
                        setup.acknowledged_version = acknowledged_versions
                            .contains(&availability.version)
                            .then(|| availability.version.clone());
                        match setup::select(&availability, &setup.provider, model, effort) {
                            Ok(selection) => {
                                state.setup_model = Some(selection.model.clone());
                                state.setup_effort = selection.effort.clone();
                                setup.selection = Some(selection);
                            }
                            Err(error) => setup.error = Some(error),
                        }
                        setup.availability = Some(availability);
                    }
                    Err(error) => {
                        setup.untested_version = None;
                        setup.acknowledged_version = None;
                        setup.error = Some(error);
                    }
                }
                engine.publish(
                    &mut state,
                    EntityUpdate::DraftChanged { setup: Some(setup) },
                );
            } else if setup_generation.is_none()
                && state
                    .setup
                    .as_ref()
                    .is_some_and(|setup| setup.provider_instance == job_instance)
                && let Ok(availability) = &result
                && let Some(mut setup) = state.setup.clone()
            {
                // The neutral check can update the version warning, but it does
                // not validate the typed workspace or select a model for it.
                setup.untested_version =
                    (!availability.tested).then(|| availability.version.clone());
                setup.acknowledged_version = state
                    .version_acknowledged(&job_instance, &availability.version)
                    .then(|| availability.version.clone());
                engine.publish(
                    &mut state,
                    EntityUpdate::DraftChanged { setup: Some(setup) },
                );
            }
        });
        state.provider_check_jobs.insert(instance, job);
    }
}
