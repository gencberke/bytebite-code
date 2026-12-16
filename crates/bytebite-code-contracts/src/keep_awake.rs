//! Keep awake: the status bar control that keeps the Mac from idle sleep
//! ([resource usage and Keep awake](../../../docs/specs/resource-usage-and-keep-awake.md), GEN-44).
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The saved mode. No value, or one that does not decode, means `off`.
pub const KEEP_AWAKE_SETTING_KEY: &str = "general.keepAwake";

/// On: always awake. Agent: awake while a Session is working. Off: normal sleep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum KeepAwakeMode {
    On,
    Agent,
    #[default]
    Off,
}

impl KeepAwakeMode {
    /// The saved setting's value: `"on"`, `"agent"` or `"off"`; anything else is `off`.
    pub fn from_setting(value: Option<&serde_json::Value>) -> Self {
        match value.and_then(serde_json::Value::as_str) {
            Some("on") => Self::On,
            Some("agent") => Self::Agent,
            _ => Self::Off,
        }
    }
}

/// Whether the host holds macOS's sleep assertion: acquired, not needed, or
/// refused by the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum KeepAwakeState {
    Held,
    Inactive,
    Failed,
}

/// What the host reports to the window. `revision` grows with each change, so
/// a window ignores a read older than an event it already has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeepAwakeStatus {
    pub revision: u32,
    pub mode: KeepAwakeMode,
    pub state: KeepAwakeState,
    /// The system's reason, with `failed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
}
