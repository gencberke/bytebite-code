//! A Turn the provider stopped because the account's usage allowance ran out,
//! and its resume ([limit recovery](../../../docs/specs/limit-recovery.md), GEN-72).
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Turns on arming every new eligible limit failure. Off when absent.
pub const AUTO_RESUME_LIMITED_SETTING_KEY: &str = "general.autoResumeLimited";

/// The limit an adapter reported for a failed Turn. The reset is the provider's
/// own instant in epoch milliseconds, absent when it reported none it could use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnLimit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resets_at_ms: Option<f64>,
}

/// On a continuation Turn: the limited Turn it continues and whether it
/// started by itself at the reset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LimitContinuation {
    pub turn_id: String,
    pub automatic: bool,
}

/// On a Session summary while its latest Turn has a limit failure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionLimit {
    pub turn_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resets_at_ms: Option<f64>,
    /// Present while armed: the Session continues once at this instant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub auto_resume_at_ms: Option<f64>,
    /// Why the last automatic attempt was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub obstacle: Option<String>,
}
