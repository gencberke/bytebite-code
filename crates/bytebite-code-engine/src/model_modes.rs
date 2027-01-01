//! What a new Session starts with. A mode, and Codex's Persistent, spend more
//! of the allowance, so they stay in the Session where the user chose them
//! (D-106).
use super::{State, provider_checks::session_catalog};
use bytebite_code_contracts::{
    ModelInfo, ModelSelection, PERSISTENT_EFFORT, SessionSummary, automatic_effort,
};

/// `selection` as another Session starts with it. `listed` is the model in its
/// provider's list, when that is known.
pub(super) fn for_new_session(
    selection: &ModelSelection,
    listed: Option<&ModelInfo>,
) -> ModelSelection {
    let effort = match selection.effort.as_deref() {
        Some(PERSISTENT_EFFORT) => Some(
            listed
                .and_then(|model| automatic_effort(Some(&model.default_effort), &model.efforts))
                // Every Codex model that runs on by itself also offers this.
                .unwrap_or("medium")
                .to_owned(),
        ),
        _ => selection.effort.clone(),
    };
    ModelSelection {
        effort,
        modes: vec![],
        ..selection.clone()
    }
}

/// What another Session made from `source` starts with.
pub(super) fn next_session(state: &State, source: &SessionSummary) -> ModelSelection {
    let selection = source
        .next_model_selection
        .as_ref()
        .unwrap_or(&source.latest_model_selection);
    let listed = session_catalog(state, source)
        .and_then(|(catalog, _)| catalog.models.iter().find(|m| m.id == selection.model));
    for_new_session(selection, listed)
}
