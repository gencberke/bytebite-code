use crate::{Mode, runtime::Runtime};
use serde_json::{Value, json};
use sphyrna_contracts::ModelSelection;
use sphyrna_provider::{ProviderControl, execution::FollowupSettings};
use tokio::sync::mpsc;

pub(super) fn resolve<'a>(
    catalog: &'a Value,
    selection: &ModelSelection,
) -> Result<&'a str, String> {
    let selected = catalog
        .as_array()
        .and_then(|models| {
            models
                .iter()
                .find(|model| model["value"] == selection.model)
        })
        .ok_or("Selected Claude model is unavailable")?;
    let resolved = selected["resolvedModel"]
        .as_str()
        .ok_or("Claude model has no resolved id")?;
    let effort = selection
        .effort
        .as_deref()
        .ok_or("Claude requires an explicit effort")?;
    if !selected["supportedEffortLevels"]
        .as_array()
        .is_some_and(|levels| levels.iter().any(|level| level.as_str() == Some(effort)))
    {
        return Err("Selected Claude effort is unavailable".into());
    }
    Ok(resolved)
}

pub(super) struct Applied {
    model: Option<String>,
    effort: Option<String>,
    permission_mode: Option<String>,
}

impl Applied {
    pub(super) fn launch(selection: &ModelSelection, mode: Mode) -> Self {
        Self {
            model: Some(selection.model.clone()),
            effort: selection.effort.clone(),
            permission_mode: Some(mode.reported().into()),
        }
    }

    pub(super) fn matches(&self, selection: &ModelSelection, mode: Mode) -> bool {
        self.model.as_deref() == Some(&selection.model)
            && selection.effort.is_some()
            && self.effort == selection.effort
            && self.permission_mode.as_deref() == Some(mode.reported())
    }

    pub(super) async fn apply(
        &mut self,
        runtime: &mut Runtime,
        catalog: &Value,
        selection: &ModelSelection,
        mode: Mode,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    ) -> Result<FollowupSettings, String> {
        if self.matches(selection, mode) {
            return Ok(FollowupSettings::Ready);
        }
        let resolved = match resolve(catalog, selection) {
            Ok(resolved) => resolved,
            Err(error) => return Ok(FollowupSettings::Rejected(error)),
        };
        let effort = selection
            .effort
            .as_deref()
            .expect("selection was validated");
        let permission_mode = mode.reported();
        runtime.discard_before_prompt().await?;
        for (applied, requested, setting, request) in [
            (
                &mut self.model,
                selection.model.as_str(),
                "model",
                json!({"subtype":"set_model","model":resolved}),
            ),
            (
                &mut self.effort,
                effort,
                "effort",
                json!({"subtype":"apply_flag_settings","settings":{"effortLevel":effort}}),
            ),
            (
                &mut self.permission_mode,
                permission_mode,
                "permission mode",
                json!({"subtype":"set_permission_mode","mode":permission_mode}),
            ),
        ] {
            if applied.as_deref() == Some(requested) {
                continue;
            }
            // Without a matching success the provider may already have changed
            // this value. A pinned runtime must confirm it again on a later Turn.
            *applied = None;
            match runtime
                .acknowledge_setting(setting, requested, request, controls)
                .await?
            {
                FollowupSettings::Ready => *applied = Some(requested.into()),
                end => return Ok(end),
            }
        }
        Ok(FollowupSettings::Ready)
    }
}
