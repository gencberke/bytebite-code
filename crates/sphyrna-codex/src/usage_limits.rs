//! Codex plan usage limits: `account/rateLimits/read` and the
//! `account/rateLimits/updated` notification, mapped as T3 Code maps them.
use super::*;
use sphyrna_contracts::{UsageLimitsReport, UsageLimitsUnavailable, UsageWindow, UsageWindowKind};

pub(crate) const UPDATED_METHOD: &str = "account/rateLimits/updated";
/// T3 Code gives the usage read three seconds inside its provider probe.
const READ_TIMEOUT: Duration = Duration::from_secs(3);
const FIVE_HOURS: u32 = 5 * 60;
const WEEK: u32 = 7 * 24 * 60;
const MONTH: u32 = 30 * 24 * 60;

impl CodexProvider {
    pub(crate) async fn usage_limits(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<UsageLimitsReport, String> {
        let executable = self.resolve_executable().await?;
        let mut runtime = Runtime::spawn(
            &executable,
            &workspace,
            self.trace_output(),
            registry,
            "workspace-write",
            "on-request",
            self.home_environment(),
        )
        .await?;
        let result = async {
            runtime.initialize(false).await?;
            let account = runtime
                .rpc(
                    "sphyrna:usage-account",
                    "account/read",
                    json!({"refreshToken":false}),
                )
                .await?;
            let account = &account["account"];
            if account.is_null() {
                return Err("Codex is not signed in".to_string());
            }
            if account["type"] == "apiKey" {
                return Ok(UsageLimitsReport {
                    plan: None,
                    windows: Vec::new(),
                    unavailable: Some(UsageLimitsUnavailable::Unsupported),
                });
            }
            let read = tokio::time::timeout(
                READ_TIMEOUT,
                runtime.rpc(
                    "sphyrna:usage",
                    "account/rateLimits/read",
                    json!({"excludeResetCreditDetails":true}),
                ),
            )
            .await
            .map_err(|_| "Codex did not answer the usage request.".to_string())?
            .map_err(|_| "Codex could not read usage.".to_string())?;
            Ok(report(&read, account["planType"].as_str()))
        }
        .await;
        let cleanup = runtime.shutdown().await;
        let report = result.map_err(|error| runtime_job::with_cleanup_error(error, &cleanup))?;
        cleanup?;
        Ok(report)
    }
}

/// The `codex` bucket of a usage read: `rateLimitsByLimitId.codex` when present,
/// else the single-bucket view, unless that names another metered limit.
fn codex_snapshot(read: &Value) -> Option<&Value> {
    read["rateLimitsByLimitId"]
        .get("codex")
        .filter(|snapshot| snapshot.is_object())
        .or_else(|| Some(&read["rateLimits"]).filter(|snapshot| is_codex(snapshot)))
}

fn is_codex(snapshot: &Value) -> bool {
    snapshot.is_object()
        && snapshot["limitId"]
            .as_str()
            .is_none_or(|limit| limit == "codex")
}

fn plan(snapshot: &Value, account_plan: Option<&str>) -> Option<String> {
    snapshot["planType"]
        .as_str()
        .filter(|plan| *plan != "unknown")
        .or(account_plan.filter(|plan| *plan != "unknown"))
        .map(str::to_owned)
}

pub(crate) fn report(read: &Value, account_plan: Option<&str>) -> UsageLimitsReport {
    let Some(snapshot) = codex_snapshot(read) else {
        return UsageLimitsReport {
            plan: account_plan.map(str::to_owned),
            windows: Vec::new(),
            unavailable: None,
        };
    };
    let plan = plan(snapshot, account_plan);
    UsageLimitsReport {
        windows: windows(snapshot, plan.as_deref()),
        plan,
        unavailable: None,
    }
}

/// A sparse `account/rateLimits/updated` notification. Absent windows and
/// absent plan leave what the engine already holds.
pub(crate) fn update(params: &Value) -> Option<ProviderEvent> {
    let snapshot = &params["rateLimits"];
    if !is_codex(snapshot) {
        return None;
    }
    let plan = plan(snapshot, None);
    let windows = windows(snapshot, plan.as_deref());
    (plan.is_some() || !windows.is_empty())
        .then_some(ProviderEvent::UsageLimitsUpdated { plan, windows })
}

fn windows(snapshot: &Value, plan: Option<&str>) -> Vec<UsageWindow> {
    // Free and Go plans have a monthly primary window instead of five hours.
    let monthly_primary = matches!(plan, Some("free" | "go"));
    let mut windows = Vec::new();
    for (id, fallback) in [
        ("primary", if monthly_primary { MONTH } else { FIVE_HOURS }),
        ("secondary", WEEK),
    ] {
        let window = &snapshot[id];
        let Some(used) = window["usedPercent"].as_f64() else {
            continue;
        };
        let duration = window["windowDurationMins"]
            .as_u64()
            .and_then(|minutes| u32::try_from(minutes).ok())
            .unwrap_or(fallback);
        windows.push(UsageWindow {
            id: id.into(),
            kind: kind(duration),
            scope: None,
            used_percent: clamp_percent(used),
            resets_at_ms: epoch_seconds_ms(&window["resetsAt"]),
            window_duration_mins: Some(duration),
        });
    }
    let individual = &snapshot["individualLimit"];
    if let Some(remaining) = individual["remainingPercent"].as_f64() {
        windows.push(UsageWindow {
            id: "individual".into(),
            kind: UsageWindowKind::Monthly,
            scope: None,
            used_percent: clamp_percent(100.0 - remaining),
            resets_at_ms: epoch_seconds_ms(&individual["resetsAt"]),
            window_duration_mins: None,
        });
    }
    windows
}

fn kind(duration_mins: u32) -> UsageWindowKind {
    if duration_mins >= MONTH {
        UsageWindowKind::Monthly
    } else if duration_mins >= WEEK {
        UsageWindowKind::Weekly
    } else {
        UsageWindowKind::Session
    }
}

fn clamp_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

fn epoch_seconds_ms(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .map(|seconds| seconds * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_usage_read_prefers_the_codex_bucket_and_falls_back_to_the_account_plan() {
        let read = json!({
            "rateLimits": {"limitId":"other","primary":{"usedPercent":99}},
            "rateLimitsByLimitId": {"codex": {
                "limitId":"codex","planType":"unknown",
                "primary":{"usedPercent":42,"windowDurationMins":300,"resetsAt":1_700_000_000},
                "secondary":{"usedPercent":130,"windowDurationMins":null,"resetsAt":null}
            }}
        });
        let report = report(&read, Some("plus"));
        assert_eq!(report.plan.as_deref(), Some("plus"));
        assert_eq!(
            report.windows,
            vec![
                UsageWindow {
                    id: "primary".into(),
                    kind: UsageWindowKind::Session,
                    scope: None,
                    used_percent: 42.0,
                    resets_at_ms: Some(1_700_000_000_000.0),
                    window_duration_mins: Some(300),
                },
                UsageWindow {
                    id: "secondary".into(),
                    kind: UsageWindowKind::Weekly,
                    scope: None,
                    used_percent: 100.0,
                    resets_at_ms: None,
                    window_duration_mins: Some(WEEK),
                },
            ]
        );
    }

    #[test]
    fn a_free_plan_primary_window_is_monthly_and_a_spend_limit_counts_as_used() {
        let read = json!({"rateLimits": {
            "planType":"free","primary":{"usedPercent":10},
            "individualLimit":{"limit":"20","used":"15","remainingPercent":25,"resetsAt":1}
        }});
        let report = report(&read, None);
        let kinds: Vec<_> = report
            .windows
            .iter()
            .map(|w| (w.id.as_str(), w.kind, w.used_percent))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("primary", UsageWindowKind::Monthly, 10.0),
                ("individual", UsageWindowKind::Monthly, 75.0),
            ]
        );
    }

    #[test]
    fn an_update_for_another_metered_limit_is_ignored() {
        assert!(
            update(&json!({"rateLimits":{"limitId":"gpt-image","primary":{"usedPercent":5}}}))
                .is_none()
        );
        assert!(
            update(&json!({"rateLimits":{"limitId":null,"primary":null,"secondary":null}}))
                .is_none()
        );
    }
}
