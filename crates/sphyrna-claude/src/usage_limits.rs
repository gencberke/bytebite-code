//! Claude Code plan usage limits: the `get_usage` control request and the
//! streamed `rate_limit_event`, mapped as T3 Code maps them.
use super::*;
use sphyrna_contracts::{UsageLimitsReport, UsageLimitsUnavailable, UsageWindow, UsageWindowKind};

pub(crate) const EVENT_TYPE: &str = "rate_limit_event";
const REQUEST_ID: &str = "sphyrna:usage";
const READ_TIMEOUT: Duration = Duration::from_secs(15);
const FIVE_HOURS: u32 = 5 * 60;
const WEEK: u32 = 7 * 24 * 60;

impl ClaudeProvider {
    pub(crate) async fn usage_limits(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<UsageLimitsReport, String> {
        let path = self.resolve_executable().await?;
        // The same model-free runtime as setup: no prompt is ever written.
        let mut rt = Runtime::spawn(
            &path,
            &workspace,
            &[
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--safe-mode",
                "--strict-mcp-config",
                "--tools",
                "",
                "--no-session-persistence",
                "--permission-mode",
                "manual",
            ],
            registry,
            self.home_environment(),
        )
        .await?;
        let result = async {
            rt.initialize().await?;
            // Skipping behaviors avoids a scan of local transcripts.
            rt.write(&json!({"type":"control_request","request_id":REQUEST_ID,
                "request":{"subtype":"get_usage","skip_behaviors":true}}))
                .await?;
            let response = time::timeout(READ_TIMEOUT, async {
                for _ in 0..1024 {
                    let frame = rt.read().await?;
                    if frame["type"] == "control_response"
                        && frame["response"]["request_id"] == REQUEST_ID
                    {
                        if frame["response"]["subtype"] != "success" {
                            return Err("Claude Code could not read usage.".to_string());
                        }
                        return Ok(frame["response"]["response"].clone());
                    }
                }
                Err("Claude Code sent excessive frames before its usage".into())
            })
            .await
            .map_err(|_| "Claude Code did not answer the usage request.".to_string())??;
            report(&response)
        }
        .await;
        let cleanup = rt.cleanup().await;
        let report = result.map_err(|error| with_cleanup_error(error, &cleanup))?;
        cleanup?;
        Ok(report)
    }
}

pub(crate) fn report(response: &Value) -> Result<UsageLimitsReport, String> {
    let plan = response["subscription_type"].as_str().map(str::to_owned);
    if response["rate_limits_available"] == false {
        return Ok(UsageLimitsReport {
            plan,
            windows: Vec::new(),
            unavailable: Some(UsageLimitsUnavailable::Unsupported),
        });
    }
    let limits = &response["rate_limits"];
    if !limits.is_object() {
        return Err("Claude Code did not report usage limits.".into());
    }
    let mut windows = Vec::new();
    for (id, kind, duration) in [
        ("five_hour", UsageWindowKind::Session, FIVE_HOURS),
        ("seven_day", UsageWindowKind::Weekly, WEEK),
    ] {
        if let Some(window) = read_window(id, kind, None, duration, &limits[id]) {
            windows.push(window);
        }
    }
    for scoped in limits["model_scoped"].as_array().into_iter().flatten() {
        let Some(name) = scoped["display_name"].as_str() else {
            continue;
        };
        let id = format!("seven_day_{}", slug(name));
        if let Some(window) = read_window(&id, UsageWindowKind::Weekly, Some(name), WEEK, scoped) {
            windows.push(window);
        }
    }
    let extra = &limits["extra_usage"];
    if extra["is_enabled"] == true
        && let (Some(used), Some(limit)) = (
            extra["used_credits"].as_f64(),
            extra["monthly_limit"].as_f64(),
        )
        && limit > 0.0
    {
        windows.push(UsageWindow {
            id: "monthly_spend".into(),
            kind: UsageWindowKind::Monthly,
            scope: None,
            used_percent: clamp_percent(used / limit * 100.0),
            resets_at_ms: None,
            window_duration_mins: None,
        });
    }
    Ok(UsageLimitsReport {
        plan,
        windows,
        unavailable: None,
    })
}

/// A probe window: utilization already 0 to 100, reset as an ISO time.
fn read_window(
    id: &str,
    kind: UsageWindowKind,
    scope: Option<&str>,
    duration: u32,
    window: &Value,
) -> Option<UsageWindow> {
    let used = window["utilization"].as_f64()?;
    Some(UsageWindow {
        id: id.into(),
        kind,
        scope: scope.map(str::to_owned),
        used_percent: clamp_percent(used),
        resets_at_ms: window["resets_at"].as_str().and_then(iso_ms),
        window_duration_mins: Some(duration),
    })
}

/// A streamed `rate_limit_event`. Its utilization is a fraction of the window
/// and its reset is epoch seconds. Every tracked window comes in
/// `unifiedWindows`; older releases report only the currently limiting one.
pub(crate) fn update(frame: &Value) -> Option<ProviderEvent> {
    let info = &frame["rate_limit_info"];
    let mut windows = Vec::new();
    for (id, kind, duration) in [
        ("five_hour", UsageWindowKind::Session, FIVE_HOURS),
        ("seven_day", UsageWindowKind::Weekly, WEEK),
    ] {
        let unified = &info["unifiedWindows"][id];
        let reported = if unified.is_object() {
            Some((&unified["utilization"], &unified["resetsAt"]))
        } else if info["rateLimitType"] == id {
            Some((&info["utilization"], &info["resetsAt"]))
        } else {
            None
        };
        let Some((used, resets)) = reported else {
            continue;
        };
        let Some(used) = used.as_f64() else {
            continue;
        };
        windows.push(UsageWindow {
            id: id.into(),
            kind,
            scope: None,
            used_percent: clamp_percent(used * 100.0),
            resets_at_ms: resets
                .as_f64()
                .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
                .map(|seconds| seconds * 1000.0),
            window_duration_mins: Some(duration),
        });
    }
    (!windows.is_empty()).then_some(ProviderEvent::UsageLimitsUpdated {
        plan: None,
        windows,
    })
}

fn slug(name: &str) -> String {
    let mut slug = String::new();
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
        } else if !slug.ends_with('_') && !slug.is_empty() {
            slug.push('_');
        }
    }
    slug.trim_end_matches('_').to_owned()
}

fn iso_ms(value: &str) -> Option<f64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|time| time.timestamp_millis() as f64)
}

fn clamp_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}
