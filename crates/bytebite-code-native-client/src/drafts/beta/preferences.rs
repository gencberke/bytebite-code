//! Keep only persistent WebView preferences. Activity filters are device-local,
//! sidebar choices belong to one pairing. Never copy credentials, sessionStorage,
//! page startup guards, engine settings or arbitrary WebView keys.
use super::{LOCAL, error, storage};
use rusqlite::{Transaction, params};
use serde_json::Value;

fn object(value: &Value, allowed: &[&str], valid: impl Fn(&str, &Value) -> bool) -> bool {
    value.as_object().is_some_and(|fields| {
        fields
            .iter()
            .all(|(key, value)| allowed.contains(&key.as_str()) && valid(key, value))
    })
}

fn sidebar(value: &Value) -> bool {
    object(
        value,
        &["view", "activityGrouping", "activityOrder", "cards"],
        |key, v| match key {
            "view" => matches!(v.as_str(), Some("activity" | "projects")),
            "activityOrder" => matches!(v.as_str(), Some("attention" | "last-activity")),
            "activityGrouping" => object(v, &["attention", "lastActivity"], |_, v| v.is_boolean()),
            "cards" => object(
                v,
                &["layout", "harness", "computerNames"],
                |key, v| match key {
                    "layout" => {
                        matches!(v.as_str(), Some("reply" | "details" | "title" | "compact"))
                    }
                    "harness" => matches!(v.as_str(), Some("start" | "end")),
                    _ => matches!(v.as_str(), Some("others" | "every")),
                },
            ),
            _ => false,
        },
    )
}

fn filters(value: &Value) -> bool {
    value.as_object().is_some_and(|o| o.len() == 1)
        && object(
            &value["filters"],
            &[
                "environment",
                "status",
                "project",
                "provider",
                "read",
                "worktree",
                "date",
            ],
            |field, list| {
                list.as_array().is_some_and(|values| {
                    values.iter().all(|v| {
                        v.as_str().is_some_and(|s| {
                            !s.is_empty()
                                && (field != "date" || matches!(s, "today" | "week" | "month"))
                        })
                    })
                })
            },
        )
}

fn origin(raw: &str) -> bool {
    reqwest::Url::parse(raw).is_ok_and(|url| {
        url.origin().ascii_serialization() == raw
            && (url.scheme() == "https"
                || (url.scheme() == "http"
                    && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))))
    })
}

pub(super) fn write(tx: &Transaction<'_>, items: &storage::Items) -> Result<usize, String> {
    let mut count = 0;
    for (name, raw) in items {
        let mut address = (LOCAL, name.as_str());
        let parsed = || {
            storage::limit_items(raw)?;
            serde_json::from_str::<Value>(raw).map_err(|_| "Invalid beta preference.".to_string())
        };
        let number =
            |min: f64, max: f64| raw.parse::<f64>().is_ok_and(|v| (min..=max).contains(&v));
        let valid = match name.as_str() {
            "bytebite.appUpdateChannel" => matches!(raw.as_str(), "stable" | "beta"),
            "bytebite.lastProject" | "bytebite.draftProject" => {
                !raw.is_empty() && !raw.contains('\0')
            }
            "bytebite.foldedGroups" => {
                storage::records::<Option<String>>(raw)?;
                true
            }
            "bytebite.activityFilters" => filters(&parsed()?),
            "bytebite-code.audio-volume" => number(0., 1.),
            "sphyrna.windowLayout.v1.collapsed" => matches!(raw.as_str(), "true" | "false"),
            "sphyrna.windowLayout.v1.sidebar" => number(220., 500.),
            "sphyrna.windowLayout.v1.workspace" => number(320., 900.),
            "bytebite.remoteClientOrigin" => origin(raw),
            _ if name.starts_with("bytebite.projectModel.") => {
                let model = parsed()?;
                name.len() > "bytebite.projectModel.".len()
                    && !name.contains('\0')
                    && model["instance"].is_string()
                    && model["model"].is_string()
                    && object(&model, &["instance", "model"], |_, v| v.is_string())
            }
            _ if name.starts_with("bytebite.remote.sidebar.") => {
                let scope = &name["bytebite.remote.sidebar.".len()..];
                // stage_profile has already checked the canonical tuple against live grants.
                address = (scope, "sidebar");
                sidebar(&parsed()?)
            }
            _ => continue,
        };
        if !valid {
            return Err(format!("Invalid beta preference: {name}"));
        }
        count += tx
            .execute(
                "INSERT INTO beta_preferences_v1(scope,name,value) VALUES(?,?,?)",
                params![address.0, address.1, raw],
            )
            .map_err(error)?;
    }
    Ok(count)
}
