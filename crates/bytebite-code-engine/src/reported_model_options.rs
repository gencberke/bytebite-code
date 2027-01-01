//! What Sessions reported about the models of a provider instance whose
//! catalog lists no efforts or display labels of its own (OpenCode, GEN-302
//! slice 5). A model offers effort only after a Session reported its values
//! (D-74). The reports are saved per instance under one setting, so they
//! survive a restart, and merged into the instance's model list on every check
//! and as soon as a report arrives. A model the check no longer lists loses
//! what was learned about it.
use super::{Engine, State, draft, model_memory};
use bytebite_code_contracts::{EntityUpdate, ModelInfo, Setting};
use bytebite_code_provider::RuntimeGeneration;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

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
        .and_then(|setting| Reports::deserialize(&setting.value).ok())
        .unwrap_or_default()
}

/// What is saved for `instance`, as stored, without reading the rest.
fn saved<'a>(state: &'a State, instance: &str) -> Option<&'a serde_json::Value> {
    state.settings.get(SETTING_KEY)?.value.get(instance)
}

/// The ids `listed` holds, for lookups that stay linear with thousands of
/// models (a user with many providers, GEN-302).
fn ids(listed: &[ModelInfo]) -> HashSet<&str> {
    listed.iter().map(|model| model.id.as_str()).collect()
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

/// What `report` says of its model's efforts: `Some(Some(_))` to record,
/// `Some(None)` to forget (the model reported none), `None` for nothing.
fn reported_efforts(report: &Report) -> Option<Option<LearnedEfforts>> {
    if !valid_text(&report.model) {
        return None;
    }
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
        Some(default_effort) => Some(Some(LearnedEfforts {
            default_effort: default_effort.clone(),
            efforts,
        })),
        // The model reported no effort: it offers none, whatever was learned
        // before. An effort list without a usable default is not recorded.
        None if report.efforts.is_empty() => Some(None),
        None => None,
    }
}

/// The setting change that records `report`, or `None` when it adds nothing.
/// With `listed`, only models the instance's check lists are recorded.
///
/// A Session reports on every model it sets, usually what is saved already,
/// so the report is first compared with the saved value as stored; the
/// setting is read and written only when something may change.
fn record(
    state: &State,
    instance: &str,
    report: &Report,
    listed: Option<&[ModelInfo]>,
) -> Option<EntityUpdate> {
    let saved = saved(state, instance);
    let efforts = reported_efforts(report).filter(|efforts| {
        let known = saved.and_then(|saved| saved["efforts"].get(&report.model));
        match efforts {
            Some(efforts) => {
                known
                    .and_then(|known| LearnedEfforts::deserialize(known).ok())
                    .as_ref()
                    != Some(efforts)
            }
            None => known.is_some(),
        }
    });
    let saved_labels = saved.and_then(|saved| saved["labels"].as_object());
    let full = saved_labels.is_some_and(|labels| labels.len() >= MAX_LABELS);
    let mut labels: Vec<(&String, &str)> = report
        .labels
        .iter()
        .map(|(id, label)| (id, label.trim()))
        .filter(|(id, label)| {
            let known = saved_labels.and_then(|labels| labels.get(id.as_str()));
            known.and_then(|known| known.as_str()) != Some(*label)
                // Past the bound only a known model's label can change.
                && (known.is_some() || !full)
                && *label != id.as_str()
                && valid_text(id)
                && valid_text(label)
        })
        .collect();
    if efforts.is_none() && labels.is_empty() {
        return None;
    }
    if let Some(listed) = listed {
        let listed = ids(listed);
        labels.retain(|(id, _)| listed.contains(id.as_str()));
        if efforts.is_some() && !listed.contains(report.model.as_str()) {
            return record_labels(state, instance, labels);
        }
    }
    let mut reports = read(state);
    let entry = reports.entry(instance.to_owned()).or_default();
    let mut changed = match efforts {
        Some(Some(efforts)) => {
            entry.efforts.insert(report.model.clone(), efforts.clone()) != Some(efforts)
        }
        Some(None) => entry.efforts.remove(&report.model).is_some(),
        None => false,
    };
    changed |= add_labels(entry, labels);
    if !changed {
        return None;
    }
    change(&reports)
}

/// `record` for a report whose model is not listed: its labels alone.
fn record_labels(
    state: &State,
    instance: &str,
    labels: Vec<(&String, &str)>,
) -> Option<EntityUpdate> {
    if labels.is_empty() {
        return None;
    }
    let mut reports = read(state);
    if !add_labels(reports.entry(instance.to_owned()).or_default(), labels) {
        return None;
    }
    change(&reports)
}

/// Add `labels` within the bound; whether any changed.
fn add_labels(entry: &mut InstanceReports, labels: Vec<(&String, &str)>) -> bool {
    let mut changed = false;
    for (id, label) in labels {
        if entry.labels.get(id).map(String::as_str) == Some(label) {
            continue;
        }
        if entry.labels.contains_key(id) || entry.labels.len() < MAX_LABELS {
            entry.labels.insert(id.clone(), label.to_owned());
            changed = true;
        }
    }
    changed
}

/// `listed` with what Sessions reported: efforts for a model that lists none,
/// a label for a model labelled with its bare id.
pub(super) fn merged(state: &State, instance: &str, listed: &[ModelInfo]) -> Vec<ModelInfo> {
    let Some(learned) =
        saved(state, instance).and_then(|saved| InstanceReports::deserialize(saved).ok())
    else {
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
    let saved = saved(state, instance)?;
    let listed = ids(listed);
    let stale = |field: &str| {
        saved[field]
            .as_object()
            .is_some_and(|known| known.keys().any(|id| !listed.contains(id.as_str())))
    };
    if !stale("efforts") && !stale("labels") {
        return None;
    }
    let mut reports = read(state);
    let entry = reports.get_mut(instance)?;
    entry.efforts.retain(|id, _| listed.contains(id.as_str()));
    entry.labels.retain(|id, _| listed.contains(id.as_str()));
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
        let listed = state.listed_models.get(&instance).map(Vec::as_slice);
        let Some(update) = record(&state, &instance, &report, listed) else {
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
        let Some(listed) = state.listed_models.get(instance) else {
            return;
        };
        let models = merged(state, instance, listed);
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
        // A report can take away the effort the draft holds; the draft then
        // runs at the model's default effort, or none, rather than losing
        // its selection (GEN-302, fourth outside review).
        let effort = effort.filter(|effort| {
            availability
                .models
                .iter()
                .find(|choice| model.as_ref() == Some(&choice.id))
                .is_none_or(|choice| choice.efforts.contains(effort))
        });
        match draft::select(&availability, &setup.provider, model, effort) {
            Ok(mut selection) => {
                draft::keep_modes(state, &availability, &mut selection);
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
