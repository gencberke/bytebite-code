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

/// The default order is implicit. Only overrides belong in general.sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectSort {
    #[default]
    Created,
    Activity,
    Name,
}

impl ProjectSort {
    pub fn read(sidebar: Option<&Value>, key: &str) -> Self {
        match sidebar
            .and_then(|s| s.get("projectSort"))
            .and_then(|v| v.get(key))
            .and_then(Value::as_str)
        {
            Some("activity") => Self::Activity,
            Some("name") => Self::Name,
            _ => Self::Created,
        }
    }

    pub fn set(self, sidebar: &mut Value, key: &str) {
        if !sidebar.is_object() {
            *sidebar = serde_json::json!({});
        }
        let Some(settings) = sidebar.as_object_mut() else {
            return;
        };
        let mut sorts = settings.remove("projectSort").unwrap_or_default();
        if !sorts.is_object() {
            sorts = serde_json::json!({});
        }
        if let Some(map) = sorts.as_object_mut() {
            map.retain(|k, v| k != key && matches!(v.as_str(), Some("activity" | "name")));
            if self != Self::Created {
                map.insert(
                    key.to_owned(),
                    Value::from(if self == Self::Activity {
                        "activity"
                    } else {
                        "name"
                    }),
                );
            }
            if !map.is_empty() {
                settings.insert("projectSort".into(), sorts);
            }
        }
    }
}
