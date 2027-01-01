use crate::{
    Mode,
    runtime::{Runtime, SettingResponse},
};
use bytebite_code_contracts::{ModelMode, ModelSelection};
use bytebite_code_provider::ProviderControl;
use serde_json::{Value, json};
use tokio::sync::mpsc;

const ULTRACODE: &str = "Ultracode";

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

/// Whether the selection wants Ultracode, as the setting Claude Code reads.
pub(super) fn ultracode(selection: &ModelSelection) -> bool {
    selection.modes.contains(&ModelMode::Ultracode)
}

fn switch(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

pub(super) struct Applied {
    model: Option<String>,
    effort: Option<String>,
    ultracode: Option<String>,
    permission_mode: Option<String>,
}

impl Applied {
    pub(super) fn launch(selection: &ModelSelection, mode: Mode) -> Self {
        Self {
            model: Some(selection.model.clone()),
            effort: selection.effort.clone(),
            ultracode: Some(switch(ultracode(selection)).into()),
            permission_mode: Some(mode.reported().into()),
        }
    }

    pub(super) fn matches(&self, selection: &ModelSelection, mode: Mode) -> bool {
        self.model_or_mode_matches(selection, mode)
            && selection.effort.is_some()
            && self.effort == selection.effort
            && self.ultracode.as_deref() == Some(switch(ultracode(selection)))
    }

    /// Fields verified against Claude's `system/init` frame (effort and Ultracode are not).
    pub(super) fn model_or_mode_matches(&self, selection: &ModelSelection, mode: Mode) -> bool {
        self.model.as_deref() == Some(&selection.model)
            && self.permission_mode.as_deref() == Some(mode.reported())
    }

    pub(super) async fn apply(
        &mut self,
        runtime: &mut Runtime,
        catalog: &Value,
        selection: &ModelSelection,
        mode: Mode,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    ) -> Result<SettingResponse, String> {
        if self.matches(selection, mode) {
            return Ok(SettingResponse::Ready);
        }
        let resolved = match resolve(catalog, selection) {
            Ok(resolved) => resolved,
            Err(error) => return Ok(SettingResponse::Rejected(error)),
        };
        let effort = selection
            .effort
            .as_deref()
            .expect("selection was validated");
        let permission_mode = mode.reported();
        let ultracode = ultracode(selection);
        for (applied, requested, setting, request, affects_init) in [
            (
                &mut self.model,
                selection.model.as_str(),
                "model",
                json!({"subtype":"set_model","model":resolved}),
                true,
            ),
            (
                &mut self.effort,
                effort,
                "effort",
                json!({"subtype":"apply_flag_settings","settings":{"effortLevel":effort}}),
                false,
            ),
            (
                &mut self.ultracode,
                switch(ultracode),
                ULTRACODE,
                json!({"subtype":"apply_flag_settings","settings":{"ultracode":ultracode}}),
                false,
            ),
            (
                &mut self.permission_mode,
                permission_mode,
                "permission mode",
                json!({"subtype":"set_permission_mode","mode":permission_mode}),
                true,
            ),
        ] {
            if applied.as_deref() == Some(requested) {
                continue;
            }
            // Without a matching success the provider may already have changed
            // this value. A pinned runtime must confirm it again on a later Turn.
            *applied = None;
            if affects_init {
                runtime.tasks.wake_init = None;
            }
            let mut response = runtime
                .acknowledge_setting(setting, requested, request, controls, |_| true)
                .await?;
            // Success means the setting was taken, not that it is in effect.
            if setting == ULTRACODE && matches!(response, SettingResponse::Ready) {
                response = runtime
                    .acknowledge_setting(
                        setting,
                        requested,
                        json!({"subtype":"get_settings"}),
                        controls,
                        |reply| {
                            reply["applied"]["ultracode"].as_bool().unwrap_or(false) == ultracode
                        },
                    )
                    .await?;
            }
            match response {
                SettingResponse::Ready => {
                    *applied = Some(requested.into());
                    // A provisional init buffered before this model or permission
                    // change settled belongs to the superseded settings.
                    if affects_init {
                        runtime.tasks.wake_init = None;
                    }
                }
                end => return Ok(end),
            }
        }
        Ok(SettingResponse::Ready)
    }
}
