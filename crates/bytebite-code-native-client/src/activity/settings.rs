use bytebite_code_contracts::SettingsSnapshot;
use serde_json::Value;

/// How Activity divides its Sessions (GEN-400).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivityGrouping {
    /// Lift actionable Sessions into Needs you above Working.
    pub attention: bool,
    /// Divide the remaining Sessions by local day instead of listing Recent.
    pub last_activity: bool,
}

impl Default for ActivityGrouping {
    fn default() -> Self {
        Self {
            attention: true,
            last_activity: true,
        }
    }
}

pub const SIDEBAR_SETTING_KEY: &str = "general.sidebar";

/// The Activity grouping saved in `general.sidebar`.
///
/// Unreadable values default both flags on. The legacy single `activityOrder`
/// choice is read only when no `activityGrouping` object is present.
pub fn sidebar_grouping(settings: &SettingsSnapshot) -> ActivityGrouping {
    grouping_for(
        settings
            .settings
            .iter()
            .find(|setting| setting.key == SIDEBAR_SETTING_KEY)
            .map(|setting| &setting.value),
    )
}

pub fn grouping_for(value: Option<&Value>) -> ActivityGrouping {
    let default = ActivityGrouping::default();
    let Some(stored) = value.and_then(Value::as_object) else {
        return default;
    };
    if let Some(Value::Object(grouping)) = stored.get("activityGrouping") {
        return ActivityGrouping {
            attention: grouping
                .get("attention")
                .and_then(Value::as_bool)
                .unwrap_or(default.attention),
            last_activity: grouping
                .get("lastActivity")
                .and_then(Value::as_bool)
                .unwrap_or(default.last_activity),
        };
    }
    match stored.get("activityOrder").and_then(Value::as_str) {
        Some("attention") => ActivityGrouping {
            attention: true,
            last_activity: false,
        },
        Some("last-activity") => ActivityGrouping {
            attention: false,
            last_activity: true,
        },
        _ => default,
    }
}
