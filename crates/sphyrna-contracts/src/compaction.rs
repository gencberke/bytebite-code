//! Compaction of a Session's provider context: the provider replaces its
//! context with a summary, the saved history stays
//! ([compaction](../../../docs/specs/idle-compaction.md), GEN-73).
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// When an idle Session compacts automatically. No value, or one that does
/// not decode, means When you return.
pub const IDLE_COMPACTION_SETTING_KEY: &str = "general.idleCompaction";

/// Below this much reported context nothing compacts automatically (T3 Code).
pub const COMPACTION_FLOOR_TOKENS: u32 = 200_000;

/// What started a compaction Turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CompactionTrigger {
    /// The user's own `/compact`.
    Manual,
    /// The app, before the user's message to a stale Session.
    OnReturn,
    /// The app, shortly before Claude's prompt cache expires.
    BeforeCacheExpires,
}

impl CompactionTrigger {
    pub fn is_automatic(self) -> bool {
        self != Self::Manual
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CompactionState {
    Running,
    Completed,
    Failed,
    Stopped,
}

/// The compaction Item of a compaction Turn: a notice whose state and tokens
/// the provider's reports settle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Compaction {
    pub trigger: CompactionTrigger,
    pub state: CompactionState,
    /// The context before and after, when both are known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tokens_before: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tokens_after: Option<u32>,
    /// The provider's reason, on a failed compaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure: Option<String>,
    /// The provider's own output behind Details, on a failed compaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure_detail: Option<String>,
    /// Stopped because the user sent a queued message now.
    #[serde(default)]
    pub skipped_for_queued: bool,
}

impl Compaction {
    pub fn running(trigger: CompactionTrigger) -> Self {
        Self {
            trigger,
            state: CompactionState::Running,
            tokens_before: None,
            tokens_after: None,
            failure: None,
            failure_detail: None,
            skipped_for_queued: false,
        }
    }
}

/// The saved idle compaction mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum IdleCompaction {
    /// Before the next message to a stale Session.
    #[default]
    OnReturn,
    /// Shortly before Claude's prompt cache expires. Until that trigger is
    /// built it behaves as `onReturn` on every provider.
    BeforeCacheExpires,
    /// Only the user's own `/compact`.
    Off,
}

impl IdleCompaction {
    /// The saved setting's value; anything else is `onReturn`.
    pub fn from_setting(value: Option<&serde_json::Value>) -> Self {
        match value.and_then(serde_json::Value::as_str) {
            Some("beforeCacheExpires") => Self::BeforeCacheExpires,
            Some("off") => Self::Off,
            _ => Self::OnReturn,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_unknown_or_missing_mode_reads_as_when_you_return() {
        assert_eq!(IdleCompaction::from_setting(None), IdleCompaction::OnReturn);
        assert_eq!(
            IdleCompaction::from_setting(Some(&json!(true))),
            IdleCompaction::OnReturn
        );
        assert_eq!(
            IdleCompaction::from_setting(Some(&json!("off"))),
            IdleCompaction::Off
        );
        assert_eq!(
            IdleCompaction::from_setting(Some(&json!("beforeCacheExpires"))),
            IdleCompaction::BeforeCacheExpires
        );
    }
}
