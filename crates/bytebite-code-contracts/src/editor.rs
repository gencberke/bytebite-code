use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const EDITOR_SETTING_KEY: &str = "editor";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum EditorPreference {
    #[default]
    System,
    Vscode,
    Cursor,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditorOpenRequest {
    pub session_id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub column: Option<u32>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditorOpenResult {
    // Whether the launch request asked the editor to move to a position.
    pub position_forwarded: bool,
    pub notice: Option<String>,
}
