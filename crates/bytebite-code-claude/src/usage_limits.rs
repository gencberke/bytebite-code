//! Claude Code plan usage limits: the `get_usage` control request and the
//! streamed `rate_limit_event`, mapped as T3 Code maps them.
use super::*;
use bytebite_code_contracts::{
    TurnLimit, UsageLimitsReport, UsageLimitsUnavailable, UsageWindow, UsageWindowKind,
};

pub(crate) const EVENT_TYPE: &str = "rate_limit_event";
const REQUEST_ID: &str = "bytebite-code:usage";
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
        resets_at_ms: window["resets_at"]
            .as_str()
            .and_then(bytebite_code_provider::usage_history::parse_timestamp_ms)
            .map(|ms| ms as f64),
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

/// What one Turn has seen of a usage limit (GEN-72), read as T3 Code reads it:
/// rejected windows from `rate_limit_event` and rate-limited assistant replies.
#[derive(Default)]
pub(crate) struct LimitWatch {
    /// Each rejected window and its reset, epoch milliseconds when reported.
    rejected: std::collections::BTreeMap<String, Option<f64>>,
    /// The latest assistant reply's rate limit: its window and reset when it named them.
    assistant: Option<(Option<String>, Option<f64>)>,
    sign_in_failed: bool,
}

fn overage_allowed(info: &Value) -> bool {
    matches!(
        info["overageStatus"].as_str(),
        Some("allowed" | "allowed_warning")
    ) || info["isUsingOverage"] == true
        || info["overageInUse"] == true
}

fn reset_ms(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .map(|seconds| seconds * 1000.0)
        .filter(|ms| ms.is_finite() && *ms > 0.0 && *ms < 8.64e15)
}

impl LimitWatch {
    pub(crate) fn event(&mut self, frame: &Value) {
        let info = &frame["rate_limit_info"];
        let window = info["rateLimitType"]
            .as_str()
            .unwrap_or("unknown")
            .to_owned();
        if info["status"] == "rejected" && !overage_allowed(info) {
            self.rejected.insert(window, reset_ms(&info["resetsAt"]));
        } else if matches!(info["status"].as_str(), Some("allowed" | "allowed_warning"))
            || overage_allowed(info)
        {
            self.rejected.remove(&window);
        }
    }

    pub(crate) fn assistant(&mut self, frame: &Value) {
        self.sign_in_failed = frame["error"] == "authentication_failed";
        self.assistant = (frame["error"] == "rate_limit").then(|| {
            let info = &frame["api_error_params"]["rate_limit_info"];
            if info["status"] == "rejected" && !overage_allowed(info) {
                (
                    Some(
                        info["rateLimitType"]
                            .as_str()
                            .unwrap_or("unknown")
                            .to_owned(),
                    ),
                    reset_ms(&info["resetsAt"]),
                )
            } else {
                (None, None)
            }
        });
    }

    /// A later steer or user prompt does not inherit a previous rejection.
    pub(crate) fn next_prompt(&mut self) {
        self.sign_in_failed = false;
        self.assistant = None;
    }

    /// Only a matching failed prompt may use its last root assistant's error.
    pub(crate) fn authentication_failed(&self, result: &Value) -> bool {
        self.sign_in_failed
            && result["parent_tool_use_id"].is_null()
            && (result["api_error_status"].is_null() || result["api_error_status"] == 401)
            && (result["terminal_reason"].is_null() || result["terminal_reason"] == "api_error")
    }

    /// The limit of a failed result, if the Turn stopped at one. `received_at_ms`
    /// dates a gateway's "(reset after …)" text.
    pub(crate) fn limit(&self, result: &Value, received_at_ms: f64) -> Option<TurnLimit> {
        let status = result["api_error_status"].as_u64();
        let success = result["subtype"] == "success";
        let reason = result["terminal_reason"].as_str();
        let text = result["result"].as_str().unwrap_or("");
        let seen = !self.rejected.is_empty() || self.assistant.is_some();
        let limited = !self.sign_in_failed
            && seen
            && (!success || status.is_none_or(|status| status == 429))
            && reason.is_none_or(|reason| matches!(reason, "api_error" | "blocking_limit"));
        // A gateway in front of an API key words its 429 and reset in the text.
        let gateway = (success
            && result["is_error"] == true
            && reason == Some("api_error")
            && ((status == Some(503)
                && text.contains("[429]")
                && text.contains("rate_limit_error"))
                || (status == Some(429) && text.starts_with("API Error:"))))
        .then(|| reset_after(text))
        .flatten();
        let api_limit = success && status == Some(429);
        if !limited && !api_limit && gateway.is_none() {
            return None;
        }
        // A reset beyond the representable date range counts as none.
        let gateway = gateway
            .map(|delay| received_at_ms + delay)
            .filter(|reset| *reset < 8.64e15);
        let mut resets: Vec<Option<f64>> = self.rejected.values().copied().collect();
        if let Some((Some(window), reset)) = &self.assistant
            && !self.rejected.contains_key(window)
        {
            resets.push(*reset);
        }
        let windows = (!resets.is_empty())
            .then(|| resets.into_iter().collect::<Option<Vec<_>>>())
            .flatten()
            .and_then(|resets| resets.into_iter().reduce(f64::max));
        Some(TurnLimit {
            resets_at_ms: windows.or(gateway),
        })
    }
}

/// The delay in "(reset after 1h 2m 3s)", in milliseconds.
fn reset_after(text: &str) -> Option<f64> {
    let start = text.find("(reset after ")? + "(reset after ".len();
    let inner = &text[start..start + text[start..].find(')')?];
    let mut seconds = 0.0;
    for part in inner.split_whitespace() {
        let (number, unit) = part.split_at(part.find(|c: char| !c.is_ascii_digit())?);
        let number: f64 = number.parse().ok()?;
        seconds += number
            * match unit {
                "h" => 3600.0,
                "m" => 60.0,
                "s" => 1.0,
                _ => return None,
            };
    }
    (seconds > 0.0).then_some(seconds * 1000.0)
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

fn clamp_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rejected(window: &str, resets_at: Value) -> Value {
        json!({"type":"rate_limit_event","rate_limit_info":{
            "status":"rejected","rateLimitType":window,"resetsAt":resets_at}})
    }

    fn api_error(status: u64, text: &str) -> Value {
        json!({"type":"result","subtype":"success","is_error":true,
            "terminal_reason":"api_error","api_error_status":status,"result":text})
    }

    #[test]
    fn rejected_windows_give_the_latest_reset_when_each_reports_one() {
        let mut watch = LimitWatch::default();
        watch.event(&rejected("five_hour", json!(1_700_000_000)));
        watch.event(&rejected("seven_day", json!(1_700_100_000)));
        let result = api_error(429, "API Error: 429");
        assert_eq!(
            watch.limit(&result, 0.0),
            Some(TurnLimit {
                resets_at_ms: Some(1_700_100_000_000.0)
            })
        );
        watch.event(&rejected("opus", Value::Null));
        assert_eq!(
            watch.limit(&result, 0.0),
            Some(TurnLimit { resets_at_ms: None })
        );
    }

    #[test]
    fn allowed_overage_and_a_cleared_window_are_not_limits() {
        let mut watch = LimitWatch::default();
        watch.event(
            &json!({"rate_limit_info":{"status":"rejected","rateLimitType":"five_hour",
            "resetsAt":1,"overageStatus":"allowed"}}),
        );
        let failure = json!({"type":"result","subtype":"error_during_execution","is_error":true});
        assert_eq!(watch.limit(&failure, 0.0), None);
        watch.event(&rejected("five_hour", json!(1)));
        watch.event(&json!({"rate_limit_info":{"status":"allowed","rateLimitType":"five_hour"}}));
        assert_eq!(watch.limit(&failure, 0.0), None);
    }

    #[test]
    fn a_rate_limited_reply_counts_unless_the_sign_in_failed() {
        let mut watch = LimitWatch::default();
        watch.assistant(&json!({"type":"assistant","error":"rate_limit",
            "api_error_params":{"rate_limit_info":{"status":"rejected",
                "rateLimitType":"five_hour","resetsAt":1_700_000_000}}}));
        let failure = json!({"type":"result","subtype":"success","is_error":true,
            "terminal_reason":"blocking_limit"});
        assert_eq!(
            watch.limit(&failure, 0.0),
            Some(TurnLimit {
                resets_at_ms: Some(1_700_000_000_000.0)
            })
        );
        // A failed sign-in rules out a limit even with a rejected window still seen.
        let mut signed_out = LimitWatch::default();
        signed_out.event(&rejected("five_hour", json!(1_700_000_000)));
        assert!(signed_out.limit(&failure, 0.0).is_some());
        signed_out.assistant(&json!({"type":"assistant","error":"authentication_failed"}));
        assert_eq!(signed_out.limit(&failure, 0.0), None);
    }

    #[test]
    fn overload_context_and_other_errors_are_not_limits() {
        let watch = LimitWatch::default();
        assert_eq!(
            watch.limit(&api_error(529, "API Error: 529 overloaded"), 0.0),
            None
        );
        let context = json!({"type":"result","subtype":"success","is_error":true,
            "terminal_reason":"prompt_too_long"});
        assert_eq!(watch.limit(&context, 0.0), None);
        let mut seen = LimitWatch::default();
        seen.event(&rejected("five_hour", json!(1)));
        // A non-limit API status in a success envelope is not this limit.
        assert_eq!(seen.limit(&api_error(500, "API Error: 500"), 0.0), None);
    }

    #[test]
    fn a_gateway_429_resets_after_its_stated_delay() {
        let watch = LimitWatch::default();
        let result = api_error(
            429,
            "API Error: 429 {\"type\":\"error\"} (reset after 1h 2m 3s)",
        );
        assert_eq!(
            watch.limit(&result, 1_000.0),
            Some(TurnLimit {
                resets_at_ms: Some(1_000.0 + 3_723_000.0)
            })
        );
        // A delay beyond the representable date range leaves the reset unknown.
        let far = api_error(
            429,
            "API Error: 429 {\"type\":\"error\"} (reset after 9999999999h)",
        );
        assert_eq!(
            watch.limit(&far, 1_000.0),
            Some(TurnLimit { resets_at_ms: None })
        );
    }
}
