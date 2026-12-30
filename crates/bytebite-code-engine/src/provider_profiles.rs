use super::directory_identity;
use super::folder_reads::FolderReads;
use super::provider_registry::ProviderRegistry;
use super::{Effect, Engine, State, id};
use bytebite_code_contracts::{
    CommandReceipt, EntityUpdate, PROFILE_RETIRED_REASON, ProviderProfile, ProviderProfileConfig,
};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use uuid::Uuid;

pub(super) const SETTING_KEY: &str = "bytebite-code.providerProfiles";
/// The draft's provider is gone and none was chosen in its place.
pub(super) const CHOOSE_PROVIDER: &str = "Choose a provider for the draft";

/// Settings rows only provider commands may read or change.
pub(super) fn owns_setting(key: &str) -> bool {
    [SETTING_KEY, super::provider_removal::SETTING_KEY].contains(&key)
}

#[derive(Default, serde::Deserialize)]
pub(super) struct SavedProfiles {
    #[serde(default)]
    pub history_revisions: BTreeMap<String, String>,
    pub active: Vec<ProviderProfile>,
    pub retired: Vec<ProviderProfile>,
}

// A label edit still advances the optimistic edit revision. Keep the original
// verification revision until the provider instance or executable changes,
// including for imports saved before these revisions were tracked separately.
pub(super) fn history_revisions(
    previous: &[ProviderProfile],
    revisions: &BTreeMap<String, String>,
    active: &[ProviderProfile],
) -> BTreeMap<String, String> {
    active
        .iter()
        .filter_map(|profile| {
            let instance = &profile.provider_instance;
            let old = previous.iter().find(|prior| {
                prior.provider_instance == *instance
                    && prior.executable_path == profile.executable_path
            })?;
            let revision = revisions.get(instance).unwrap_or(&old.revision);
            (revision != &profile.revision).then(|| (instance.clone(), revision.clone()))
        })
        .collect()
}

pub(super) fn decode(
    value: serde_json::Value,
    registry: &ProviderRegistry,
) -> Result<SavedProfiles, String> {
    let saved: SavedProfiles = serde_json::from_value(value)
        .map_err(|error| format!("Invalid saved provider profiles: {error}"))?;
    let mut bindings = HashSet::new();
    for profile in saved.active.iter().chain(&saved.retired) {
        if Uuid::parse_str(&profile.id).is_err()
            || Uuid::parse_str(&profile.provider_instance).is_err()
            || Uuid::parse_str(&profile.revision).is_err()
            || registry.descriptor(&profile.provider_instance).is_some()
            || !bindings.insert(&profile.provider_instance)
            || profile.display_name.trim().is_empty()
            || !Path::new(&profile.config_home).is_absolute()
            || profile
                .executable_path
                .as_ref()
                .is_some_and(|path| !Path::new(path).is_absolute())
        {
            return Err("Invalid saved provider profile identity or path".into());
        }
    }
    let mut active_ids = HashSet::new();
    if saved
        .active
        .iter()
        .any(|profile| !active_ids.insert(&profile.id))
    {
        return Err("Duplicate saved provider profile".into());
    }
    Ok(saved)
}

pub(super) enum ProfileChange {
    Add(ProviderProfileConfig),
    Edit {
        profile_id: String,
        expected_revision: String,
        config: ProviderProfileConfig,
    },
    Remove {
        profile_id: String,
        expected_revision: String,
    },
}

/// The directory the app creates for a new profile added without one (GEN-223): named by the
/// profile id, so renaming keeps it, private to the user, and canonical as the runtime requires.
/// Removing the profile keeps it, since saved Sessions may still name it.
fn owned_home(root: Option<&Path>, profile_id: &str) -> Result<String, String> {
    let root = root.ok_or("Choose an existing provider configuration directory")?;
    let home = root.join(profile_id);
    std::fs::create_dir_all(&home).map_err(|error| {
        format!("Could not create the provider configuration directory: {error}")
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).map_err(
            |error| format!("Could not protect the provider configuration directory: {error}"),
        )?;
    }
    home.into_os_string()
        .into_string()
        .map_err(|_| "The provider configuration directory is not valid text".into())
}

fn validated_profile(
    mut config: ProviderProfileConfig,
    active: &[ProviderProfile],
    previous: Option<&ProviderProfile>,
    owned_root: Option<&Path>,
    reads: &FolderReads,
) -> Result<ProviderProfile, String> {
    let name = config.display_name.trim();
    if name.is_empty() {
        return Err("Enter a provider profile name".into());
    }
    if active.iter().any(|profile| {
        previous.is_none_or(|previous| profile.id != previous.id)
            && profile.display_name.eq_ignore_ascii_case(name)
    }) {
        return Err("A provider profile already uses that name".into());
    }
    let profile_id = previous
        .map(|profile| profile.id.clone())
        .unwrap_or_else(id);
    let owned = previous.is_none() && config.config_home.trim().is_empty();
    if owned {
        config.config_home = owned_home(owned_root, &profile_id)?;
    }
    let home = Path::new(&config.config_home);
    if !home.is_absolute() {
        return Err("Choose an absolute provider configuration directory".into());
    }
    // A chosen folder was read before the lock; the app's own folder sits
    // beside the store, which the lock already writes.
    let canonical = if owned {
        directory_identity::existing_directory(home)
    } else {
        reads.directory(home)
    };
    let canonical = canonical
        .and_then(|path| path.into_os_string().into_string().ok())
        .ok_or("Choose an existing provider configuration directory")?;
    let executable_path = config
        .executable_path
        .filter(|path| !path.trim().is_empty());
    if executable_path
        .as_ref()
        .is_some_and(|path| !Path::new(path).is_absolute())
    {
        return Err("Choose an absolute provider executable path".into());
    }
    let provider_instance = previous
        .filter(|profile| profile.driver == config.driver && profile.config_home == canonical)
        .map(|profile| profile.provider_instance.clone())
        .unwrap_or_else(id);
    Ok(ProviderProfile {
        // The add receipt already carries the new UUID. Use it for the
        // initial revision too, so a client can distinguish creation from
        // a later edit even when both arrive in its first snapshot.
        revision: previous.map_or_else(|| profile_id.clone(), |_| id()),
        id: profile_id,
        provider_instance,
        driver: config.driver,
        display_name: name.into(),
        config_home: canonical,
        executable_path,
    })
}

impl Engine {
    pub(super) fn change_provider_profile(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        change: ProfileChange,
        reads: &FolderReads,
    ) -> Option<Effect> {
        let proposal = self.propose_provider_profile(state, changes, change, reads);
        match proposal {
            Ok((profile_id, effect)) => {
                receipt.accepted = true;
                receipt.provider_profile_id = Some(profile_id);
                effect
            }
            Err(error) => {
                receipt.error = Some(error);
                None
            }
        }
    }

    fn propose_provider_profile(
        &self,
        state: &State,
        changes: &mut Vec<EntityUpdate>,
        change: ProfileChange,
        reads: &FolderReads,
    ) -> Result<(String, Option<Effect>), String> {
        if !state.providers.supports_named_profiles() {
            return Err("Named provider profiles are unavailable".into());
        }
        let mut active = state.providers.active_profiles.clone();
        let mut retired = state.providers.retired_profiles.clone();
        let (target, config) = match change {
            ProfileChange::Add(config) => (None, Some(config)),
            ProfileChange::Edit {
                profile_id,
                expected_revision,
                config,
            } => (Some((profile_id, expected_revision)), Some(config)),
            ProfileChange::Remove {
                profile_id,
                expected_revision,
            } => (Some((profile_id, expected_revision)), None),
        };
        let index = if let Some((profile_id, expected_revision)) = target {
            let index = active
                .iter()
                .position(|profile| profile.id == profile_id)
                .ok_or("Provider profile not found")?;
            if active[index].revision != expected_revision {
                return Err("Provider profile changed; reload it and try again".into());
            }
            if state
                .setup_jobs
                .contains_key(&active[index].provider_instance)
            {
                return Err(
                    "Finish or cancel installation or sign-in before editing or removing this account.".into(),
                );
            }
            Some(index)
        } else {
            None
        };
        let previous = index.map(|index| active.remove(index));
        // Check the incoming driver too. Adding a profile or switching drivers
        // would otherwise bypass the accepted update's list of installations.
        if let Some(next) = &config
            && previous
                .as_ref()
                .is_none_or(|prior| prior.driver != next.driver)
            && state.driver_is_updating(next.driver)
        {
            return Err(
                "Wait for the provider update to finish before changing its installation.".into(),
            );
        }
        let profile = config
            .map(|config| {
                validated_profile(
                    config,
                    &active,
                    previous.as_ref(),
                    self.0.provider_home_root.as_deref(),
                    reads,
                )
            })
            .transpose()?;
        if let (Some(old), Some(new)) = (&previous, &profile)
            && old.provider_instance == new.provider_instance
            && old.display_name == new.display_name
            && old.executable_path == new.executable_path
        {
            return Ok((old.id.clone(), None));
        }
        if let Some(prior) = &previous
            && state.provider_is_updating(&prior.provider_instance)
            && profile.as_ref().is_none_or(|next| {
                next.provider_instance != prior.provider_instance
                    || next.executable_path != prior.executable_path
            })
        {
            return Err(
                "Wait for the provider update to finish before changing its installation.".into(),
            );
        }
        let profile_id = profile
            .as_ref()
            .or(previous.as_ref())
            .ok_or("Provider profile not found")?
            .id
            .clone();
        let launch_changed = previous.as_ref().is_some_and(|prior| {
            profile.as_ref().is_none_or(|next| {
                prior.provider_instance != next.provider_instance
                    || prior.executable_path != next.executable_path
            })
        });
        let prior_binding = previous
            .as_ref()
            .map(|prior| prior.provider_instance.clone());
        let next_binding = profile
            .as_ref()
            .map(|profile| profile.provider_instance.clone());
        if prior_binding != next_binding
            && let Some(previous) = previous
        {
            for session in state
                .sessions
                .values()
                .filter(|session| session.summary.provider_instance == previous.provider_instance)
            {
                let mut summary = session.summary.clone();
                summary.continuation_unavailable_reason = Some(PROFILE_RETIRED_REASON.into());
                if !summary.queue.entries.is_empty() {
                    summary.queue =
                        bytebite_code_queue::paused(&summary.queue, PROFILE_RETIRED_REASON.into());
                }
                changes.push(EntityUpdate::SessionChanged { session: summary });
            }
            retired.push(previous);
        }
        if let Some(profile) = profile {
            active.insert(index.unwrap_or(active.len()), profile);
        }
        changes.insert(
            0,
            EntityUpdate::ProviderProfilesChanged {
                profiles: active,
                retired,
            },
        );
        Ok((
            profile_id,
            Some(Effect::RefreshProviderProfile {
                previous: prior_binding,
                current: next_binding,
                launch_changed,
            }),
        ))
    }

    pub(super) fn refresh_provider_profile(
        &self,
        state: &mut State,
        previous: Option<String>,
        current: Option<String>,
        launch_changed: bool,
    ) {
        self.invalidate_release_refresh(state);
        if let Some(previous) = &previous {
            if launch_changed {
                self.stale_attachments(state, true, |instance, _| instance == previous);
            }
            // A label-only edit keeps the update bound to the same installation.
            if Some(previous) != current.as_ref() || !state.provider_is_updating(previous) {
                self.forget_installation(state, previous);
            }
            state.cancel_provider_check(previous);
            self.forget_usage_limits(state, previous);
            self.forget_command_catalogs(state, previous);
            *state
                .provider_check_generations
                .entry(previous.clone())
                .or_default() += 1;
            state.provider_observed_versions.remove(previous);
            state.provider_check_attempted.remove(previous);
            if Some(previous) != current.as_ref() {
                self.publish(
                    state,
                    EntityUpdate::ProviderCheckRemoved {
                        provider_instance: previous.clone(),
                    },
                );
                for session in state
                    .sessions
                    .values()
                    .filter(|session| session.summary.provider_instance == *previous)
                {
                    Self::cancel_queued_admissions(state, &session.summary.id, None);
                }
                if let Some(mut draft) = state
                    .draft
                    .clone()
                    .filter(|draft| draft.provider_instance == *previous)
                {
                    state.draft_generation += 1;
                    draft.work_mode_revision = id();
                    draft.checking = false;
                    draft.availability = None;
                    draft.selection = None;
                    draft.error = Some(CHOOSE_PROVIDER.into());
                    self.publish(state, EntityUpdate::DraftChanged { draft: Some(draft) });
                }
            }
        }
        if let Some(current) = current
            && let Some(mut check) = state.providers.check(&current)
        {
            check.error = state
                .runtime_recovery_error
                .as_ref()
                .map(ToString::to_string);
            check.failure = check
                .error
                .as_ref()
                .map(|_| bytebite_code_contracts::ProviderCheckFailure::Failed);
            let should_check = check.check_required && check.error.is_none();
            self.publish(state, EntityUpdate::ProviderCheckChanged { check });
            if should_check {
                self.start_unchecked_instance(state, current);
            }
        }
    }
}
