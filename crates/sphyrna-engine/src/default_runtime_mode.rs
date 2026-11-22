use super::{ProviderRegistry, State, id};
use sphyrna_contracts::{DraftState, EntityUpdate, InteractionMode, Setting, WorkModes};
use std::collections::BTreeMap;

/// The runtime mode (permissions) a new draft starts with, per provider (GEN-222): `{ "Codex": "full-access" }`.
/// Keyed by the provider's name, so every instance of a provider shares it, and valued with that
/// provider's own runtime mode id (D-60 keeps modes provider-native). A provider without a value,
/// or with an id its catalog does not offer, starts in the catalog's default, as before.
pub(super) const SETTING_KEY: &str = "general.defaultRuntimeMode";

/// Refuses a value that is not an object of mode ids; an unknown provider or id is kept, since a
/// provider that is not installed now may be later, and simply starts in its default meanwhile.
pub(super) fn validate(setting: &Setting) -> Result<(), String> {
    match setting.value.as_object() {
        Some(modes) if modes.values().all(|mode| mode.is_string()) => Ok(()),
        _ => Err("Default permissions require a runtime mode id per provider".into()),
    }
}

/// The work modes a new draft for this instance starts with, or `None` for a provider without
/// work modes. Always the default interaction mode: Plan is not offered as a starting point (D-60).
pub(super) fn start_modes(
    providers: &ProviderRegistry,
    settings: &BTreeMap<String, Setting>,
    instance: &str,
) -> Option<WorkModes> {
    let catalog = providers.get(instance)?.work_mode_catalog()?;
    let provider = providers.descriptor(instance)?.name;
    let chosen = settings
        .get(SETTING_KEY)
        .and_then(|setting| setting.value.get(&provider)?.as_str().map(str::to_owned))
        .filter(|id| catalog.runtime_modes.iter().any(|mode| &mode.id == id));
    Some(match chosen {
        Some(runtime_mode) => WorkModes {
            runtime_mode,
            interaction_mode: InteractionMode::Default,
        },
        None => catalog.default_modes,
    })
}

/// Puts a draft in its starting modes, with the label the composer shows for them.
pub(super) fn start(
    draft: &mut DraftState,
    providers: &ProviderRegistry,
    settings: &BTreeMap<String, Setting>,
) {
    let instance = draft.provider_instance.clone();
    let modes = start_modes(providers, settings, &instance);
    if let Some(label) = providers
        .get(&instance)
        .and_then(|provider| provider.work_mode_catalog())
        .zip(modes.as_ref())
        .and_then(|(catalog, modes)| catalog.label(modes))
    {
        draft.runtime_mode = label;
    }
    draft.work_modes = modes;
}

/// A changed default also moves the open draft while it still sits in the previous default, as
/// T3 Code's draft follows the setting until the user picks a mode in the composer. A mode the
/// user chose in the draft stays.
pub(super) fn follow(state: &State, changes: &mut Vec<EntityUpdate>, next: Option<&Setting>) {
    let Some(draft) = &state.draft else { return };
    let before = start_modes(&state.providers, &state.settings, &draft.provider_instance);
    if draft.work_modes != before {
        return;
    }
    let mut settings = state.settings.clone();
    match next {
        Some(setting) => settings.insert(SETTING_KEY.into(), setting.clone()),
        None => settings.remove(SETTING_KEY),
    };
    let mut draft = draft.clone();
    start(&mut draft, &state.providers, &settings);
    if draft.work_modes == before {
        return;
    }
    draft.work_mode_revision = id();
    changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
}
