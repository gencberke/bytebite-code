//! The models the user hid (D-106). Hiding takes a model out of the choices: the
//! pickers, an agent's new Sessions and what the app picks by itself. Work that
//! already names it goes on, so nothing that runs a selection asks here.
use super::State;
use bytebite_code_contracts::{
    HIDDEN_MODELS_SETTING_PREFIX, HiddenModels, ModelInfo, Setting, hidden_models_setting_key,
};
use serde::Deserialize;

pub(super) fn of(state: &State, instance: &str) -> HiddenModels {
    HiddenModels::read(state.settings.get(&hidden_models_setting_key(instance)))
}

/// Whether an id is hidden, also one the provider does not list. The source of
/// that one is not known, so it counts as hidden while any source is.
pub(super) fn hides(hidden: &HiddenModels, listed: &[ModelInfo], id: &str) -> bool {
    match listed.iter().find(|model| model.id == id) {
        Some(model) => hidden.hides(model),
        None => hidden.models.contains(id) || !hidden.sources.is_empty(),
    }
}

pub(super) fn owns_setting(key: &str) -> bool {
    key.starts_with(HIDDEN_MODELS_SETTING_PREFIX)
}

pub(super) fn validate(setting: &Setting) -> Result<(), String> {
    HiddenModels::deserialize(&setting.value)
        .map(|_| ())
        .map_err(|_| "Hidden models require lists of models and sources".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_the_provider_does_not_list_is_hidden_while_any_source_is() {
        let mut hidden = HiddenModels::default();
        assert!(!hides(&hidden, &[], "unlisted"));
        hidden.sources.insert("openrouter".into());
        assert!(hides(&hidden, &[], "unlisted"));
    }
}
