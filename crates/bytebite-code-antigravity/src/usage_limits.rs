//! Antigravity plan usage limits: the account's quota groups as `agy usage
//! --json` prints them, mapped as T3 Code maps the same groups.
use bytebite_code_contracts::{UsageLimitsReport, UsageWindow, UsageWindowKind};
use bytebite_code_provider::{RuntimeRegistry, usage_history::parse_timestamp_ms};
use bytebite_code_runtime::ProbeFailure;
use serde_json::Value;
use std::{
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

const FIVE_HOURS: u32 = 5 * 60;
const WEEK: u32 = 7 * 24 * 60;
/// How far an unstarted window's reset may fall from one whole window after
/// the read, as in T3 Code.
const UNSTARTED_TOLERANCE_MS: f64 = 60_000.0;
const NOT_READ: &str = "Antigravity could not read usage.";

fn failure(failure: ProbeFailure) -> String {
    match failure {
        ProbeFailure::Start(error) | ProbeFailure::Read(error) | ProbeFailure::Cleanup(error) => {
            error
        }
        ProbeFailure::Oversized | ProbeFailure::Launch(_) => NOT_READ.into(),
        ProbeFailure::TimedOut => "Antigravity did not answer the usage request.".into(),
    }
}

/// `agy usage --json` asks the signed-in account for its quota. It opens no
/// conversation, sends no model request and starts no login.
pub(crate) async fn read(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<UsageLimitsReport, String> {
    let requested_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_millis() as f64);
    bytebite_code_runtime::probe(
        executable,
        workspace,
        &["usage", "--json"],
        registry,
        None,
        failure,
        |output| {
            let printed = output
                .success
                .then(|| serde_json::from_slice::<Value>(&output.bytes).ok())
                .flatten()
                .ok_or(NOT_READ)?;
            report(&printed, requested_at_ms)
        },
    )
    .await
}

/// The model family a quota group covers: the group's own name without the
/// word every group ends in ("Gemini Models" reads "Gemini").
fn family(group: &Value, id: &str) -> Option<String> {
    let name = group["name"].as_str().unwrap_or_default().trim();
    let family = name
        .rsplit_once(' ')
        .filter(|(_, last)| last.eq_ignore_ascii_case("models"))
        .map_or(name, |(family, _)| family.trim_end());
    // Argon can share a group with Gemini while having its own allowance.
    // Keep a more specific group name when the CLI provides one.
    if id.starts_with("gemini-argon-")
        && (family.is_empty() || family.eq_ignore_ascii_case("gemini"))
    {
        return Some("Gemini Argon".into());
    }
    if id.starts_with("gemini-") && family.is_empty() {
        return Some("Gemini".into());
    }
    (!family.is_empty()).then(|| family.to_owned())
}

/// One window per enabled bucket that reports what is left. A later bucket
/// with the same id replaces an earlier one.
pub(crate) fn report(printed: &Value, requested_at_ms: f64) -> Result<UsageLimitsReport, String> {
    if printed["status"] != "SUCCESS" {
        return Err(NOT_READ.into());
    }
    let groups = printed["command"]["data"]["groups"]
        .as_array()
        .ok_or(NOT_READ)?;
    let mut windows: Vec<UsageWindow> = Vec::new();
    for group in groups {
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            let (Some(id), Some(remaining)) = (
                bucket["id"].as_str().filter(|id| !id.is_empty()),
                bucket["remaining_fraction"]
                    .as_f64()
                    .filter(|fraction| fraction.is_finite()),
            ) else {
                continue;
            };
            if bucket["disabled"] == true {
                continue;
            }
            let (kind, duration) = match bucket["window"].as_str() {
                Some("5h") => (UsageWindowKind::Session, Some(FIVE_HOURS)),
                Some("weekly") => (UsageWindowKind::Weekly, Some(WEEK)),
                _ => (UsageWindowKind::Other, None),
            };
            let resets_at_ms = bucket["reset_time"]
                .as_str()
                .and_then(parse_timestamp_ms)
                .map(|ms| ms as f64)
                // A window nothing was spent from has not started: its reset
                // is one whole window after each read, so it names no time.
                .filter(|resets| {
                    let unstarted = remaining == 1.0
                        && bucket["description"].is_null()
                        && duration.is_some_and(|minutes| {
                            let whole = requested_at_ms + f64::from(minutes) * 60_000.0;
                            (resets - whole).abs() <= UNSTARTED_TOLERANCE_MS
                        });
                    !unstarted
                });
            windows.retain(|window| window.id != id);
            windows.push(UsageWindow {
                id: id.into(),
                kind,
                scope: family(group, id),
                used_percent: (1.0 - remaining.clamp(0.0, 1.0)) * 100.0,
                resets_at_ms,
                window_duration_mins: duration,
            });
        }
    }
    if windows.is_empty() {
        return Err("Antigravity did not return usable quota information.".into());
    }
    Ok(UsageLimitsReport {
        plan: None,
        windows,
        unavailable: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 2026-12-14T10:00:00Z.
    const READ_AT: f64 = 1_797_242_400_000.0;

    fn printed(groups: Value) -> Value {
        json!({"status":"SUCCESS","num_turns":0,"command":{"name":"usage","data":{"groups":groups}}})
    }

    #[test]
    fn an_unstarted_window_names_no_reset_and_a_spent_one_keeps_its_own() {
        // As agy 1.5.30 printed them: the untouched five hours end one whole
        // window after the read, a few seconds later on every read.
        let report = report(
            &printed(json!([{"name":"Gemini Models","buckets":[
                {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.75,
                 "description":"You have used some of your weekly limit.",
                 "reset_time":"2026-12-20T00:01:59Z"},
                {"id":"gemini-5h","window":"5h","remaining_fraction":1,
                 "reset_time":"2026-12-14T15:00:04Z"},
                {"id":"gemini-argon-5h","window":"5h","remaining_fraction":1,
                 "reset_time":"2026-12-14T13:00:00Z"},
                {"id":"gemini-off","window":"5h","remaining_fraction":0.5,"disabled":true},
                {"id":"gemini-unreported","window":"5h"}
            ]}])),
            READ_AT,
        )
        .unwrap();
        let read: Vec<_> = report
            .windows
            .iter()
            .map(|window| (window.id.as_str(), window.used_percent, window.resets_at_ms))
            .collect();
        assert_eq!(
            read,
            vec![
                ("gemini-weekly", 25.0, Some(1_797_724_919_000.0)),
                ("gemini-5h", 0.0, None),
                // Full, but its reset is not a whole window away: it runs.
                ("gemini-argon-5h", 0.0, Some(1_797_253_200_000.0)),
            ]
        );
        assert_eq!(report.windows[0].scope.as_deref(), Some("Gemini"));
    }

    #[test]
    fn argon_is_a_separate_allowance_even_inside_the_gemini_group() {
        let report = report(
            &printed(json!([
                {"name":"Gemini Models","buckets":[
                    {"id":"gemini-5h","window":"5h","remaining_fraction":0},
                    {"id":"gemini-argon-5h","window":"5h","remaining_fraction":1}
                ]},
                {"name":"Gemini 4 Argon Models","buckets":[
                    {"id":"gemini-argon-wtu-weekly","window":"weekly","remaining_fraction":0.5}
                ]},
                {"buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":1}]}
            ])),
            READ_AT,
        )
        .unwrap();
        assert_eq!(report.windows[0].scope.as_deref(), Some("Gemini"));
        assert_eq!(report.windows[1].scope.as_deref(), Some("Gemini Argon"));
        assert_eq!(report.windows[2].scope.as_deref(), Some("Gemini 4 Argon"));
        assert_eq!(report.windows[3].scope.as_deref(), Some("Gemini"));
    }

    #[test]
    fn a_reply_without_usable_quota_is_a_failed_read() {
        assert!(report(&printed(json!([])), READ_AT).is_err());
        assert!(
            report(
                &json!({"status":"ERROR","response":"not signed in"}),
                READ_AT
            )
            .is_err()
        );
        assert!(report(&json!({"status":"SUCCESS"}), READ_AT).is_err());
    }
}
