//! The models a user hid from one provider instance (D-106). The setting keeps
//! what is hidden, so a model the provider adds later shows by itself.
use crate::{ModelInfo, Setting};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use ts_rs::TS;

pub const HIDDEN_MODELS_SETTING_PREFIX: &str = "providers.hiddenModels.";

pub fn hidden_models_setting_key(provider_instance: &str) -> String {
    format!("{HIDDEN_MODELS_SETTING_PREFIX}{provider_instance}")
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HiddenModels {
    /// Hidden one by one, by model id.
    #[serde(default)]
    #[ts(type = "Array<string>")]
    pub models: BTreeSet<String>,
    /// Sources hidden whole, with every model they add later. The empty name
    /// is the one source of a provider that reports none.
    #[serde(default)]
    #[ts(type = "Array<string>")]
    pub sources: BTreeSet<String>,
}

fn source(model: &ModelInfo) -> &str {
    model.source.as_deref().unwrap_or_default()
}

impl HiddenModels {
    /// What `setting` holds. No setting, or an unreadable one, hides nothing.
    pub fn read(setting: Option<&Setting>) -> Self {
        setting
            .and_then(|setting| Self::deserialize(&setting.value).ok())
            .unwrap_or_default()
    }

    pub fn setting(&self, provider_instance: &str) -> Setting {
        Setting {
            key: hidden_models_setting_key(provider_instance),
            value: serde_json::to_value(self).unwrap_or_default(),
        }
    }

    pub fn hides(&self, model: &ModelInfo) -> bool {
        self.sources.contains(source(model)) || self.models.contains(&model.id)
    }

    /// Show or hide the models of `ids` that `listed`, the provider's current
    /// list, holds. A source left without a shown model is hidden whole; one
    /// that shows a model again keeps its other models hidden one by one.
    pub fn set_shown<'a>(
        &mut self,
        listed: &[ModelInfo],
        ids: impl IntoIterator<Item = &'a str>,
        shown: bool,
    ) {
        let ids: HashSet<&str> = ids.into_iter().collect();
        let touched: HashSet<&str> = listed
            .iter()
            .filter(|model| ids.contains(model.id.as_str()))
            .map(source)
            .collect();
        let (mut hidden, mut open) = (Vec::new(), HashSet::new());
        for model in listed
            .iter()
            .filter(|model| touched.contains(source(model)))
        {
            let hide = if ids.contains(model.id.as_str()) {
                !shown
            } else {
                self.hides(model)
            };
            if hide {
                hidden.push(model);
            } else {
                open.insert(source(model));
            }
        }
        for model in listed
            .iter()
            .filter(|model| touched.contains(source(model)))
        {
            self.models.remove(&model.id);
        }
        for name in touched {
            if open.contains(name) {
                self.sources.remove(name);
            } else {
                self.sources.insert(name.to_owned());
            }
        }
        for model in hidden {
            if open.contains(source(model)) {
                self.models.insert(model.id.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str) -> ModelInfo {
        ModelInfo {
            id: id.into(),
            label: id.into(),
            efforts: vec![],
            default_effort: String::new(),
            is_default: false,
            modes: vec![],
            source: id.split_once('/').map(|(source, _)| source.into()),
        }
    }

    #[test]
    fn a_source_hidden_whole_hides_its_new_models_until_one_shows_again() {
        let listed = [model("go/a"), model("go/b"), model("zen/c")];
        let mut hidden = HiddenModels::default();
        hidden.set_shown(&listed, ["go/a"], false);
        assert!(hidden.hides(&listed[0]) && !hidden.hides(&model("go/new")));
        hidden.set_shown(&listed, ["go/b"], false);
        assert!(hidden.hides(&model("go/new")) && !hidden.hides(&listed[2]));
        hidden.set_shown(&listed, ["go/b"], true);
        assert!(hidden.hides(&listed[0]) && !hidden.hides(&listed[1]));
        assert!(!hidden.hides(&model("go/new")));
        hidden.set_shown(&listed, ["go/a"], true);
        assert_eq!(hidden, HiddenModels::default());
    }

    #[test]
    fn a_provider_without_sources_hides_whole_too() {
        let listed = [model("a"), model("b")];
        let mut hidden = HiddenModels::default();
        hidden.set_shown(&listed, ["a", "b"], false);
        assert!(hidden.hides(&model("new")));
        assert_eq!(HiddenModels::read(Some(&hidden.setting("codex"))), hidden);
    }
}
