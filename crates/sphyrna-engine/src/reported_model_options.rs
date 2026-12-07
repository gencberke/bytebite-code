//! What Sessions reported about the models of a provider instance whose
//! catalog lists no efforts or display labels of its own (OpenCode, GEN-302
//! slice 5). A model offers effort only after a Session reported its values
//! (D-74). The reports are saved per instance under one setting, so they
//! survive a restart, and merged into the instance's model list on every check
//! and as soon as a report arrives. A model the check no longer lists loses
//! what was learned about it.
use super::{Engine, State, draft, model_memory};
use sphyrna_contracts::{EntityUpdate, ModelInfo, Setting};
use sphyrna_provider::RuntimeGeneration;
use std::collections::BTreeMap;

pub(super) const SETTING_KEY: &str = "bytebite-code.reportedModelOptions";

/// Bounds on what one report may add, so a misbehaving agent cannot grow the
/// saved setting without limit.
const MAX_EFFORTS: usize = 16;
const MAX_LABELS: usize = 2048;
const MAX_TEXT: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct LearnedEfforts {
    efforts: Vec<String>,
    default_effort: String,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct InstanceReports {
    /// By model id.
    #[serde(default)]
    efforts: BTreeMap<String, LearnedEfforts>,
    /// Display labels by model id.
    #[serde(default)]
    labels: BTreeMap<String, String>,
}

type Reports = BTreeMap<String, InstanceReports>;

/// One Session's report about one model (`ProviderEvent::ModelOptionsReported`).
pub(super) struct Report {
    pub model: String,
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
    pub labels: BTreeMap<String, String>,
}

fn read(state: &State) -> Reports {
    state
        .settings
        .get(SETTING_KEY)
        .and_then(|setting| serde_json::from_value(setting.value.clone()).ok())
        .unwrap_or_default()
}

fn change(reports: &Reports) -> Option<EntityUpdate> {
    let value = serde_json::to_value(reports).ok()?;
    Some(EntityUpdate::SettingChanged {
        setting: Setting {
            key: SETTING_KEY.into(),
            value,
        },
    })
}

fn valid_text(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= MAX_TEXT && !text.chars().any(char::is_control)
}

/// The setting change that records `report`, or `None` when it adds nothing.
/// With `listed`, only models the instance's check lists are recorded.
fn record(
    state: &State,
    instance: &str,
    report: &Report,
    listed: Option<&[ModelInfo]>,
) -> Option<EntityUpdate> {
    let is_listed =
        |id: &str| listed.is_none_or(|models| models.iter().any(|model| model.id == id));
    let mut reports = read(state);
    let entry = reports.entry(instance.to_owned()).or_default();
    let before = entry.clone();
    if valid_text(&report.model) && is_listed(&report.model) {
        let mut efforts: Vec<String> = Vec::new();
        for effort in &report.efforts {
            if valid_text(effort) && !efforts.contains(effort) && efforts.len() < MAX_EFFORTS {
                efforts.push(effort.clone());
            }
        }
        match report
            .default_effort
            .as_ref()
            .filter(|default| efforts.contains(default))
        {
            Some(default_effort) => {
                entry.efforts.insert(
                    report.model.clone(),
                    LearnedEfforts {
                        default_effort: default_effort.clone(),
                        efforts,
                    },
                );
            }
            // The model reported no effort: it offers none, whatever was
            // learned before. An effort list without a usable default is not
            // recorded.
            None if report.efforts.is_empty() => {
                entry.efforts.remove(&report.model);
            }
            None => {}
        }
    }
    for (id, label) in &report.labels {
        let label = label.trim();
        if valid_text(id)
            && valid_text(label)
            && label != id
            && is_listed(id)
            && (entry.labels.contains_key(id) || entry.labels.len() < MAX_LABELS)
        {
            entry.labels.insert(id.clone(), label.to_owned());
        }
    }
    if *entry == before {
        return None;
    }
    change(&reports)
}

/// `listed` with what Sessions reported: efforts for a model that lists none,
/// a label for a model labelled with its bare id.
pub(super) fn merged(state: &State, instance: &str, listed: &[ModelInfo]) -> Vec<ModelInfo> {
    let reports = read(state);
    let Some(learned) = reports.get(instance) else {
        return listed.to_vec();
    };
    listed
        .iter()
        .map(|model| {
            let mut model = model.clone();
            if model.efforts.is_empty()
                && let Some(efforts) = learned.efforts.get(&model.id)
            {
                model.efforts = efforts.efforts.clone();
                model.default_effort = efforts.default_effort.clone();
            }
            if model.label == model.id
                && let Some(label) = learned.labels.get(&model.id)
            {
                model.label = label.clone();
            }
            model
        })
        .collect()
}

/// The setting change that forgets what was learned about models `listed` no
/// longer holds, or `None` when nothing is forgotten.
pub(super) fn prune(state: &State, instance: &str, listed: &[ModelInfo]) -> Option<EntityUpdate> {
    let mut reports = read(state);
    let entry = reports.get_mut(instance)?;
    let before = entry.clone();
    let is_listed = |id: &String| listed.iter().any(|model| &model.id == id);
    entry.efforts.retain(|id, _| is_listed(id));
    entry.labels.retain(|id, _| is_listed(id));
    if *entry == before {
        return None;
    }
    if entry.efforts.is_empty() && entry.labels.is_empty() {
        reports.remove(instance);
    }
    change(&reports)
}

impl Engine {
    /// A Session reported a model's options: record them for its provider
    /// instance and show them at once in that instance's model list and draft.
    pub(super) fn ingest_model_options(
        &self,
        session_id: &str,
        generation: Option<RuntimeGeneration>,
        report: Report,
    ) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if state.closing || Self::storage_failed(&state) {
            return;
        }
        // Only the Session's current runtime speaks for its instance.
        if let Some(generation) = generation
            && !state
                .runtime(session_id)
                .is_some_and(|runtime| runtime.generation == generation)
        {
            return;
        }
        let Some(instance) = state
            .sessions
            .get(session_id)
            .map(|session| session.summary.provider_instance.clone())
        else {
            return;
        };
        let listed = state.listed_models.get(&instance).cloned();
        let Some(update) = record(&state, &instance, &report, listed.as_deref()) else {
            return;
        };
        if !self.transition(&mut state, vec![update], None, true) {
            return;
        }
        self.show_learned_models(&mut state, &instance);
    }

    /// Merge the recorded reports into the instance's settled check and the
    /// draft that shows it, without a new check.
    fn show_learned_models(&self, state: &mut State, instance: &str) {
        let Some(listed) = state.listed_models.get(instance).cloned() else {
            return;
        };
        let models = merged(state, instance, &listed);
        let Some(mut check) = state.provider_checks.get(instance).cloned() else {
            return;
        };
        let settled = !check.checking && check.error.is_none();
        let Some(availability) = check
            .availability
            .as_mut()
            .filter(|availability| settled && availability.models != models)
        else {
            return;
        };
        availability.models = models.clone();
        let availability = availability.clone();
        if let Some(catalog) = check
            .last_successful_catalog
            .as_mut()
            .filter(|catalog| catalog.version == availability.version)
        {
            catalog.models = models;
        }
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        let Some(mut setup) = state.draft.clone().filter(|setup| {
            setup.provider_instance == instance && !setup.checking && setup.availability.is_some()
        }) else {
            return;
        };
        let (model, effort) = match &setup.selection {
            Some(selection) => (Some(selection.model.clone()), selection.effort.clone()),
            None => (None, None),
        };
        let (model, effort) = model_memory::recall(state, instance, &availability, model, effort);
        match draft::select(&availability, &setup.provider, model, effort) {
            Ok(selection) => {
                state.draft_model = Some(selection.model.clone());
                state.draft_effort = selection.effort.clone();
                setup.selection = Some(selection);
                setup.error = None;
            }
            Err(error) => {
                setup.selection = None;
                setup.error = Some(error);
            }
        }
        setup.availability = Some(availability);
        self.publish(state, EntityUpdate::DraftChanged { draft: Some(setup) });
    }
}
