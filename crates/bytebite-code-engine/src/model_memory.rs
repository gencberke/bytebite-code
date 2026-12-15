use super::State;
use bytebite_code_contracts::{EntityUpdate, ModelSelection, ProviderAvailability, Setting};
use std::collections::BTreeMap;

/// The model and effort the user last chose, so a new draft starts where they left off: per
/// provider instance the last model, and per model the last effort. Only an explicit choice is
/// remembered; a recalled value that the catalog no longer offers falls back to its default.
pub(super) const SETTING_KEY: &str = "bytebite-code.modelMemory";

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct InstanceMemory {
    model: String,
    efforts: BTreeMap<String, String>,
}

type Memory = BTreeMap<String, InstanceMemory>;

fn read(state: &State) -> Memory {
    state
        .settings
        .get(SETTING_KEY)
        .and_then(|setting| serde_json::from_value(setting.value.clone()).ok())
        .unwrap_or_default()
}

/// Fills a missing model with the instance's last model and a missing effort with the last
/// effort used with the chosen model, when the catalog still offers them. Without a usable
/// model it falls back to the catalog's default model, as `draft::select` would.
pub(super) fn recall(
    state: &State,
    instance: &str,
    availability: &ProviderAvailability,
    model: Option<String>,
    effort: Option<String>,
) -> (Option<String>, Option<String>) {
    let memory = read(state);
    let Some(remembered) = memory.get(instance) else {
        return (model, effort);
    };
    let offered = |id: &str| availability.models.iter().find(|choice| choice.id == id);
    let model = model
        .or_else(|| offered(&remembered.model).map(|choice| choice.id.clone()))
        .or_else(|| {
            availability
                .models
                .iter()
                .find(|choice| choice.is_default)
                .or_else(|| availability.models.first())
                .map(|choice| choice.id.clone())
        });
    let effort = effort.or_else(|| {
        let model = model.as_ref()?;
        let choice = offered(model)?;
        remembered
            .efforts
            .get(model)
            .filter(|effort| choice.efforts.contains(effort))
            .cloned()
    });
    (model, effort)
}

/// Records an explicit choice as the instance's last model and that model's last effort.
pub(super) fn remember(
    state: &State,
    changes: &mut Vec<EntityUpdate>,
    instance: &str,
    selection: &ModelSelection,
) {
    let mut memory = read(state);
    let entry = memory.entry(instance.to_owned()).or_default();
    let before = entry.clone();
    entry.model = selection.model.clone();
    if let Some(effort) = &selection.effort {
        entry
            .efforts
            .insert(selection.model.clone(), effort.clone());
    }
    if *entry == before {
        return;
    }
    let Ok(value) = serde_json::to_value(&memory) else {
        return;
    };
    changes.push(EntityUpdate::SettingChanged {
        setting: Setting {
            key: SETTING_KEY.into(),
            value,
        },
    });
}
