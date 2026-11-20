use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The settings key for the conversation's display detail preferences.
pub const SESSION_VIEW_SETTING_KEY: &str = "sessionView";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ReasoningDetail {
    Hidden,
    #[default]
    Folded,
    Open,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ToolDetail {
    #[default]
    Folded,
    Open,
}

/// How much of the agent's work shows in the timeline before a row is opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionViewPreferences {
    pub reasoning: ReasoningDetail,
    pub tool_calls: ToolDetail,
    pub command_output: ToolDetail,
}

impl SessionViewPreferences {
    /// Reads a saved value, keeping defaults for fields that are absent or invalid.
    pub fn from_setting(value: Option<&Value>) -> Self {
        let Some(Value::Object(fields)) = value else {
            return Self::default();
        };
        Self {
            reasoning: fields
                .get("reasoning")
                .and_then(|value| ReasoningDetail::deserialize(value).ok())
                .unwrap_or_default(),
            tool_calls: fields
                .get("toolCalls")
                .and_then(|value| ToolDetail::deserialize(value).ok())
                .unwrap_or_default(),
            command_output: fields
                .get("commandOutput")
                .and_then(|value| ToolDetail::deserialize(value).ok())
                .unwrap_or_default(),
        }
    }
}
