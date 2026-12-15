use super::{ProviderRegistry, State, id};
use bytebite_code_contracts::{
    DraftState, EntityUpdate, InteractionMode, PermissionLevel, QueuedMessage, SessionSummary,
    Setting, WorkModeCatalog, WorkModes,
};
use std::collections::BTreeMap;

/// The permissions a new draft starts with (GEN-222), one global value on T3 Code's ladder:
/// `"approval-required"`, `"auto-accept-edits"` or `"full-access"`. Each provider starts in the
/// runtime mode its catalog places at that level (D-60 keeps the modes themselves provider-native);
/// a provider without a mode at that level, or no value at all, starts in the catalog's default.
pub(super) const SETTING_KEY: &str = "general.defaultRuntimeMode";

/// Refuses anything but one of the three permission levels.
pub(super) fn validate(setting: &Setting) -> Result<(), String> {
    level(setting).map(|_| ()).ok_or_else(|| {
        "Default permissions require approval-required, auto-accept-edits or full-access".into()
    })
}

/// The stored level, or `None` for a value that is not one, such as the earlier per-provider
/// object, which therefore reads as no choice.
fn level(setting: &Setting) -> Option<PermissionLevel> {
    serde_json::from_value(setting.value.clone()).ok()
}

/// The work modes a new draft for this instance starts with, or `None` for a provider without
/// work modes. Always the default interaction mode: Plan is not offered as a starting point (D-60).
pub(super) fn start_modes(
    providers: &ProviderRegistry,
    settings: &BTreeMap<String, Setting>,
    instance: &str,
) -> Option<WorkModes> {
    let catalog = providers.adapter(instance)?.work_mode_catalog()?;
    let chosen = settings.get(SETTING_KEY).and_then(level).and_then(|level| {
        catalog
            .runtime_modes
            .iter()
            .find(|mode| mode.level == level)
            .map(|mode| mode.id.clone())
    });
    Some(match chosen {
        Some(runtime_mode) => WorkModes {
            runtime_mode,
            interaction_mode: InteractionMode::Default,
        },
        None => catalog.default_modes,
    })
}

/// A stored Session's next modes and its queued messages' modes, read again against what its
/// provider offers now: modes it no longer offers become its default modes, with their label.
/// OpenCode offered Manual, Accept edits and Plan until it kept only Full access (D-76), so a
/// Session saved in one of them continues in Full access instead of refusing every message.
pub(super) fn offered(providers: &ProviderRegistry, summary: &mut SessionSummary) {
    let Some(catalog) = providers
        .adapter(&summary.provider_instance)
        .and_then(|provider| provider.work_mode_catalog())
    else {
        return;
    };
    if summary
        .next_work_modes
        .as_ref()
        .is_some_and(|modes| !offers(&catalog, modes))
    {
        summary.next_work_modes = Some(catalog.default_modes.clone());
    }
    for entry in &mut summary.queue.entries {
        offered_by(&catalog, entry);
    }
}

/// A queued entry the engine adds itself, read against what its provider offers now as
/// `offered` reads a stored queue, so the queue never holds it as a mode no longer supported.
pub(super) fn offered_entry(
    providers: &ProviderRegistry,
    instance: &str,
    entry: &mut QueuedMessage,
) {
    if let Some(catalog) = providers
        .adapter(instance)
        .and_then(|provider| provider.work_mode_catalog())
    {
        offered_by(&catalog, entry);
    }
}

fn offers(catalog: &WorkModeCatalog, modes: &WorkModes) -> bool {
    catalog
        .runtime_modes
        .iter()
        .any(|mode| mode.id == modes.runtime_mode)
        && (modes.interaction_mode != InteractionMode::Plan || catalog.supports_plan)
}

fn offered_by(catalog: &WorkModeCatalog, entry: &mut QueuedMessage) {
    if entry
        .work_modes
        .as_ref()
        .is_some_and(|modes| !offers(catalog, modes))
    {
        entry.work_modes = Some(catalog.default_modes.clone());
        if let Some(label) = catalog.label(&catalog.default_modes) {
            entry.runtime_mode = label;
        }
    }
}

/// Puts a draft in its starting modes, with the label the composer shows for them.
pub(super) fn start(
    draft: &mut DraftState,
    providers: &ProviderRegistry,
    settings: &BTreeMap<String, Setting>,
) {
    let instance = draft.provider_instance.clone();
    let modes = start_modes(providers, settings, &instance);
    // Runs under the engine lock: the adapter, never the folder-checking `get` (GEN-157).
    if let Some(label) = providers
        .adapter(&instance)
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
