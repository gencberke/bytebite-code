//! Plan usage limits as the status bar's Usage popover shows them
//! (`screens/usage-limits-mapping.ts`, `components/usage/usage-limits-wording.ts`).

use std::collections::{BTreeSet, HashMap};

use bytebite_code_contracts::{
    ProviderUsageLimits, Snapshot, UsageLimitsUnavailable, UsageWindowKind,
};

use crate::usage::instances::{Instance, InstanceStatus, instances};

const MINUTE_MS: f64 = 60_000.0;

#[derive(Clone, Debug)]
pub struct UsageView {
    pub(crate) providers: Vec<ProviderUsage>,
    pub(crate) updated_label: Option<String>,
    shows_age: bool,
    next_reset: Option<i64>,
}

#[derive(Clone, Debug)]
pub(crate) struct ProviderUsage {
    pub provider: String,
    pub plan: Option<String>,
    pub windows: Vec<UsageWindow>,
    pub unavailable: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct UsageWindow {
    pub label: String,
    pub left: f64,
    pub lowest: f64,
    pub meters: Vec<UsageMeter>,
}

#[derive(Clone, Debug)]
pub(crate) struct UsageMeter {
    pub label: Option<String>,
    pub awaiting_refresh: bool,
    stale: bool,
    pub left: f64,
    pub reset_label: Option<String>,
    pub elapsed: Option<f64>,
}

struct MeterDraft {
    label: Option<String>,
    bucket: Option<String>,
    awaiting_refresh: bool,
    stale: bool,
    left: f64,
    reset_label: Option<String>,
    elapsed: Option<f64>,
}

struct WindowCard {
    order: u8,
    meters: Vec<MeterDraft>,
}

impl WindowCard {
    // Pool account-wide meters first. With only model limits, each stable
    // bucket pools independently and the tightest pool sets the headline.
    fn pooled_left(&self) -> Option<f64> {
        if let [meter] = self.meters.as_slice() {
            return Some(meter.left);
        }
        let mut buckets: HashMap<Option<&str>, (f64, usize)> = HashMap::new();
        for meter in &self.meters {
            let (sum, count) = buckets.entry(meter.bucket.as_deref()).or_default();
            *sum += meter.left;
            *count += 1;
        }
        if let Some((sum, count)) = buckets.remove(&None) {
            return Some(sum / count as f64);
        }
        buckets
            .into_values()
            .map(|(sum, count)| sum / count as f64)
            .reduce(f64::min)
    }
}

/// The plan limits of the providers ByteBite Code runs (GEN-113), from the
/// engine's usage limits and the snapshot's provider checks/profiles.
pub(crate) fn view(snapshot: &Snapshot, now_ms: f64) -> UsageView {
    let known = instances(snapshot);
    let checks: HashMap<&str, &Instance> = known
        .iter()
        .map(|instance| (instance.id.as_str(), instance))
        .collect();
    let reports: HashMap<&str, &ProviderUsageLimits> = snapshot
        .usage_limits
        .iter()
        .map(|report| (report.provider_instance.as_str(), report))
        .collect();

    // Checks, profiles and reports together, sorted by instance ID, as usageView does.
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    ids.extend(checks.keys().copied());
    ids.extend(reports.keys().copied());

    // Group by provider name, keeping the first provider's place in the sorted ID order.
    let mut by_provider: Vec<(String, Vec<&str>)> = Vec::new();
    for id in ids {
        let provider = checks
            .get(id)
            .map(|instance| instance.provider.clone())
            .or_else(|| reports.get(id).map(|report| report.provider.clone()));
        let Some(provider) = provider else {
            continue;
        };
        if let Some((_, accounts)) = by_provider
            .iter_mut()
            .find(|(name, _)| name.as_str() == provider.as_str())
        {
            accounts.push(id);
        } else {
            by_provider.push((provider, vec![id]));
        }
    }

    let mut incomplete = false;
    let mut shows_age = false;
    let mut next_reset: Option<i64> = None;
    let providers = by_provider
        .into_iter()
        .map(|(provider, accounts)| {
            let several = accounts.len() > 1;
            let mut windows: Vec<(String, WindowCard)> = Vec::new();
            let mut notices: Vec<String> = Vec::new();
            let mut plans: Vec<String> = Vec::new();

            for id in accounts {
                let check = checks.get(id).copied();
                let account = reports.get(id).copied();
                let name = check
                    .map(|instance| instance.name.clone())
                    .unwrap_or_else(|| id.to_owned());

                let Some(account) = account else {
                    if let Some(instance) = check {
                        let label = limit_check_label(&provider, instance.status);
                        push_notice(&mut notices, several, &name, &label, None);
                    }
                    continue;
                };

                if let Some(plan) = account.plan.as_deref().filter(|plan| !plan.is_empty()) {
                    let plan = plan_label(plan);
                    if !plans.contains(&plan) {
                        plans.push(plan);
                    }
                }

                let blocked = check.and_then(|instance| match instance.status {
                    InstanceStatus::Ready
                    | InstanceStatus::Checking
                    | InstanceStatus::Unsupported => None,
                    status => Some(limit_check_label(&provider, status)),
                });
                let problem = account.unavailable.as_ref();
                let failure = blocked.clone().or_else(|| match problem {
                    Some(UsageLimitsUnavailable::Unsupported) => {
                        Some("No plan limits for this account.".to_owned())
                    }
                    Some(UsageLimitsUnavailable::ReadFailed { message }) => Some(message.clone()),
                    None => None,
                });
                let failed_read =
                    matches!(problem, Some(UsageLimitsUnavailable::ReadFailed { .. }));
                if failure.is_some() {
                    if blocked.is_some() || failed_read {
                        incomplete = true;
                    }
                    let age = if account.windows.is_empty() {
                        None
                    } else {
                        usage_updated_label(false, account.checked_at_ms.unwrap_or(0.0), now_ms)
                    };
                    shows_age |= age.is_some();
                    if let Some(failure) = failure.as_deref() {
                        push_notice(&mut notices, several, &name, failure, age);
                    }
                } else if account.reading && account.windows.is_empty() {
                    push_notice(&mut notices, several, &name, reading_limits_label(), None);
                }

                for window in &account.windows {
                    let label = usage_window_label(window.kind, window.window_duration_mins);
                    // Past its reset the window has refilled; the next read brings its
                    // new numbers. Until then it reads full and never as nearly spent.
                    let resets = window.resets_at_ms.filter(|at| *at > now_ms);
                    if let Some(at) = resets {
                        let at = at.ceil() as i64;
                        next_reset = Some(next_reset.map_or(at, |old| old.min(at)));
                    }
                    let expired = window.resets_at_ms.is_some() && resets.is_none();
                    // A failed provider read cannot confirm a new allowance.
                    if expired && failure.is_some() {
                        continue;
                    }
                    let mut parts: Vec<&str> = Vec::new();
                    if several {
                        parts.push(name.as_str());
                    }
                    if let Some(scope) = window.scope.as_deref().filter(|scope| !scope.is_empty()) {
                        parts.push(scope);
                    }
                    let meter_label = if parts.is_empty() {
                        None
                    } else {
                        Some(parts.join(" · "))
                    };
                    let draft = MeterDraft {
                        label: meter_label,
                        bucket: window.scope.as_ref().map(|_| window.id.clone()),
                        awaiting_refresh: expired,
                        stale: failure.is_some(),
                        left: if expired {
                            1.0
                        } else {
                            1.0 - window.used_percent / 100.0
                        },
                        reset_label: resets.map(|at| refill_label(at, now_ms)),
                        elapsed: resets
                            .zip(window.window_duration_mins)
                            .and_then(|(at, mins)| {
                                (mins > 0).then(|| {
                                    (1. - (at - now_ms) / (f64::from(mins) * MINUTE_MS))
                                        .clamp(0., 1.)
                                })
                            }),
                    };
                    if let Some((_, card)) = windows
                        .iter_mut()
                        .find(|(name, _)| name.as_str() == label.as_str())
                    {
                        card.meters.push(draft);
                    } else {
                        windows.push((
                            label,
                            WindowCard {
                                order: kind_order(window.kind),
                                meters: vec![draft],
                            },
                        ));
                    }
                }
            }

            windows.sort_by_key(|(_, card)| card.order);
            let windows = windows
                .into_iter()
                .filter_map(|(label, card)| {
                    let left = card.pooled_left()?;
                    let lowest = card
                        .meters
                        .iter()
                        .map(|meter| meter.left)
                        .reduce(f64::min)?;
                    let count = card.meters.len();
                    let meters = card
                        .meters
                        .iter()
                        .enumerate()
                        .map(|(index, meter)| {
                            let label = if count == 1 {
                                meter.label.clone()
                            } else {
                                let base = meter
                                    .label
                                    .clone()
                                    .unwrap_or_else(|| all_models_label().to_owned());
                                let duplicate =
                                    card.meters.iter().enumerate().any(|(other_index, other)| {
                                        other_index != index
                                            && other.label == meter.label
                                            && other.bucket != meter.bucket
                                    });
                                let label = match (&meter.bucket, duplicate) {
                                    (Some(bucket), true) => format!("{base} · {bucket}"),
                                    _ => base,
                                };
                                Some(label)
                            };
                            UsageMeter {
                                label,
                                awaiting_refresh: meter.awaiting_refresh,
                                stale: meter.stale,
                                left: meter.left,
                                reset_label: meter.reset_label.clone(),
                                elapsed: meter.elapsed,
                            }
                        })
                        .collect();
                    Some(UsageWindow {
                        label,
                        left,
                        lowest,
                        meters,
                    })
                })
                .collect();

            ProviderUsage {
                provider,
                plan: if plans.is_empty() {
                    None
                } else {
                    Some(plans.join(", "))
                },
                windows,
                unavailable: if notices.is_empty() {
                    None
                } else {
                    Some(notices.join(" · "))
                },
            }
        })
        .collect::<Vec<_>>();

    let reading = snapshot.usage_limits.iter().any(|limit| limit.reading);
    let times: Vec<f64> = snapshot
        .usage_limits
        .iter()
        .filter(|limit| !matches!(limit.unavailable, Some(UsageLimitsUnavailable::Unsupported)))
        .filter_map(|limit| limit.checked_at_ms.filter(|at| *at != 0.0))
        .collect();
    let checked = if times.is_empty() {
        0.0
    } else {
        times
            .into_iter()
            .fold(f64::INFINITY, |left, right| left.min(right))
    };
    let updated_label = if incomplete && !reading {
        Some("Refresh incomplete".to_owned())
    } else {
        usage_updated_label(reading, checked, now_ms)
    };

    UsageView {
        providers,
        updated_label,
        shows_age: shows_age || (!incomplete && !reading && checked != 0.),
        next_reset,
    }
}

impl UsageView {
    pub fn at(model: &crate::connection::Model, now: i64) -> Self {
        view(&model.snapshot, now as f64)
    }

    /// A closed icon only changes at resets. Keep the minute deadline stable
    /// across unrelated window updates, even if the view is continuously busy.
    pub fn deadline(&self, now: i64, cards: bool) -> Option<i64> {
        if cards && (self.shows_age || self.next_reset.is_some()) {
            let minute = now.saturating_add(60_000 - now.rem_euclid(60_000));
            Some(self.next_reset.map_or(minute, |reset| minute.min(reset)))
        } else {
            self.next_reset
        }
    }

    // Match the popover's lowest individual balance, not the pooled mean.
    pub fn closest(&self) -> Option<(String, bool)> {
        let (provider, window) = self
            .providers
            .iter()
            .flat_map(|provider| {
                provider
                    .windows
                    .iter()
                    .map(move |window| (provider, window))
            })
            .min_by(|(_, a), (_, b)| a.lowest.total_cmp(&b.lowest))?;
        let meter = window.meters.iter().find(|m| m.left == window.lowest)?;
        let scope = meter
            .label
            .as_ref()
            .map(|name| format!(" · {name} ·"))
            .unwrap_or_default();
        let suffix = if meter.stale {
            " · last known"
        } else if meter.awaiting_refresh {
            " · awaiting refresh"
        } else {
            ""
        };
        Some((
            format!(
                "{} {}{scope} {}% left{suffix}",
                provider.provider,
                window.label.to_lowercase(),
                percent(meter.left)
            ),
            meter.left <= 0.1,
        ))
    }
}

fn push_notice(
    notices: &mut Vec<String>,
    several: bool,
    name: &str,
    detail: &str,
    age: Option<String>,
) {
    let mut parts: Vec<&str> = Vec::new();
    if several && !name.is_empty() {
        parts.push(name);
    }
    if !detail.is_empty() {
        parts.push(detail);
    }
    if let Some(age) = age.as_deref().filter(|age| !age.is_empty()) {
        parts.push(age);
    }
    notices.push(parts.join(" · "));
}

fn kind_order(kind: UsageWindowKind) -> u8 {
    match kind {
        UsageWindowKind::Session => 0,
        UsageWindowKind::Weekly => 1,
        UsageWindowKind::Monthly => 2,
        UsageWindowKind::Other => 3,
    }
}

fn limit_check_label(provider: &str, status: InstanceStatus) -> String {
    match status {
        InstanceStatus::Unchecked => "Provider not checked yet.".into(),
        InstanceStatus::Checking => "Checking provider…".into(),
        InstanceStatus::Ready => "Waiting for plan limits…".into(),
        InstanceStatus::Missing => "CLI not found. Check Settings → Providers.".into(),
        InstanceStatus::SignedOut => {
            if provider == "Antigravity" {
                "Sign in to Antigravity in a terminal.".into()
            } else {
                "Sign in from Settings → Providers.".into()
            }
        }
        InstanceStatus::Incompatible => "Incompatible CLI. Check Settings → Providers.".into(),
        InstanceStatus::Unsupported => "Unsupported CLI. Check Settings → Providers.".into(),
        InstanceStatus::Failed => "Provider check failed. Retry in Settings → Providers.".into(),
    }
}

pub(crate) fn reading_limits_label() -> &'static str {
    "Reading plan limits…"
}

pub(crate) fn no_provider_limits_label() -> &'static str {
    "No provider has reported plan limits yet."
}

pub(crate) fn awaiting_refresh_label() -> &'static str {
    "Awaiting refresh"
}

pub(crate) fn all_models_label() -> &'static str {
    "All models"
}

pub(crate) fn plan_label(plan: &str) -> String {
    let mut chars = plan.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// A share from 0 to 1 as a whole percentage.
pub(crate) fn percent(share: f64) -> i64 {
    (share.clamp(0.0, 1.0) * 100.0).round() as i64
}

/// How long until `at_ms`, compactly: "3d 9h", "1h 38m", "12m".
pub(crate) fn refill_label(at_ms: f64, now_ms: f64) -> String {
    let minutes = ((at_ms - now_ms) / MINUTE_MS).ceil().max(0.0) as i64;
    let days = minutes / 1440;
    let hours = (minutes % 1440) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {}m", minutes % 60)
    } else {
        format!("{minutes}m")
    }
}

/// A plan window by its kind, or by its length when the provider gives no kind.
pub(crate) fn usage_window_label(kind: UsageWindowKind, duration_mins: Option<u32>) -> String {
    match kind {
        UsageWindowKind::Session => "Session".into(),
        UsageWindowKind::Weekly => "Weekly".into(),
        UsageWindowKind::Monthly => "Monthly".into(),
        UsageWindowKind::Other => match duration_mins.filter(|minutes| *minutes > 0) {
            None => "Limit".into(),
            Some(minutes) if minutes % 1440 == 0 => format!("{}-day", minutes / 1440),
            Some(minutes) if minutes % 60 == 0 => format!("{}-hour", minutes / 60),
            Some(minutes) => format!("{minutes}-minute"),
        },
    }
}

/// When the limits were last read, or that a read is running.
pub(crate) fn usage_updated_label(
    reading: bool,
    checked_at_ms: f64,
    now_ms: f64,
) -> Option<String> {
    if reading {
        return Some("Updating".into());
    }
    if checked_at_ms == 0.0 {
        return None;
    }
    if now_ms - checked_at_ms < MINUTE_MS {
        Some("Updated just now".into())
    } else {
        Some(format!(
            "Updated {} ago",
            refill_label(now_ms, checked_at_ms)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn parse_snapshot(usage_limits: Value) -> Snapshot {
        serde_json::from_value(json!({
            "epoch": "test",
            "sequence": 1,
            "projects": [],
            "sessions": [],
            "providerUpdates": { "checksEnabled": false, "entries": [] },
            "usageLimits": usage_limits
        }))
        .unwrap()
    }

    #[test]
    fn a_reset_between_minute_ticks_changes_the_icon_and_cards_without_a_new_read() {
        let snapshot = parse_snapshot(json!([{
            "provider":"Claude","providerInstance":"personal","reading":false,"checkedAtMs":9000,
            "windows":[{"id":"short","kind":"session","usedPercent":99,"resetsAtMs":62000,"windowDurationMins":300}]
        }]));
        let before = view(&snapshot, 59_000.);
        assert_eq!(before.deadline(59_000, true), Some(60_000));
        assert_eq!(before.deadline(59_000, false), Some(62_000));
        assert_eq!(
            before.closest(),
            Some(("Claude session 1% left".into(), true))
        );
        let open = view(&snapshot, 60_000.);
        assert_eq!(open.deadline(60_000, true), Some(62_000));
        let reset = view(&snapshot, 62_000.);
        assert_eq!(
            reset.closest(),
            Some(("Claude session 100% left · awaiting refresh".into(), false))
        );
        let meter = &reset.providers[0].windows[0].meters[0];
        assert!(meter.reset_label.is_none() && meter.elapsed.is_none());
        assert_eq!(reset.updated_label, before.updated_label);
        assert_eq!(reset.deadline(62_000, false), None);
        let mut failed = snapshot;
        failed.usage_limits[0].unavailable = Some(UsageLimitsUnavailable::ReadFailed {
            message: "Read failed".into(),
        });
        assert_eq!(
            view(&failed, 60_000.).closest(),
            Some(("Claude session 1% left · last known".into(), true))
        );
        assert_eq!(view(&failed, 62_000.).closest(), None);
    }

    #[test]
    fn account_pool_and_lowest_model_balance_stay_distinct() {
        let snapshot = parse_snapshot(json!([
            { "provider": "Claude", "providerInstance": "personal", "reading": false,
              "windows": [
                { "id": "week", "kind": "weekly", "usedPercent": 62 },
                { "id": "opus", "kind": "weekly", "scope": "Opus", "usedPercent": 95 },
                { "id": "a", "kind": "session", "scope": "Family", "usedPercent": 80 },
                { "id": "b", "kind": "session", "scope": "Family", "usedPercent": 40 }
              ] },
            { "provider": "Claude", "providerInstance": "work", "reading": false,
              "windows": [
                { "id": "week", "kind": "weekly", "usedPercent": 99, "resetsAtMs": 1000 },
                { "id": "a", "kind": "session", "scope": "Family", "usedPercent": 20 }
              ] }
        ]));
        let usage = view(&snapshot, 1000.);
        let windows = &usage.providers[0].windows;
        let week = windows.iter().find(|w| w.label == "Weekly").unwrap();
        // The reset account is full. Opus still signals a warning separately.
        assert_eq!(percent(week.left), 69);
        assert_eq!(percent(week.lowest), 5);
        let session = windows.iter().find(|w| w.label == "Session").unwrap();
        // Same display name, two distinct pools. Averages are 50% and 60%.
        assert_eq!(percent(session.left), 50);
        assert_eq!(percent(session.lowest), 20);
    }

    #[test]
    fn windows_follow_kind_order_and_missing_or_failed_reads_stay_honest() {
        let now = 1_000_000.;
        let snapshot = parse_snapshot(json!([
            { "provider": "Zeta", "providerInstance": "z", "reading": false,
              "windows": [
                { "id": "m", "kind": "monthly", "usedPercent": 90 },
                { "id": "s", "kind": "session", "usedPercent": 50,
                  "resetsAtMs": now + 60_000., "windowDurationMins": 10 },
                { "id": "w", "kind": "weekly", "usedPercent": 25,
                  "resetsAtMs": now + 60_000., "windowDurationMins": 0 },
                { "id": "o", "kind": "other", "usedPercent": 150 }
              ] },
            { "provider": "Alpha", "providerInstance": "a", "reading": false,
              "checkedAtMs": now - 120_000.,
              "unavailable": { "kind": "readFailed", "message": "Read failed" },
              "windows": [
                { "id": "expired", "kind": "session", "usedPercent": 99, "resetsAtMs": now },
                { "id": "live", "kind": "weekly", "usedPercent": 40 }
              ] }
        ]));
        let usage = view(&snapshot, now);
        assert_eq!(usage.updated_label.as_deref(), Some("Refresh incomplete"));
        let names: Vec<&str> = usage
            .providers
            .iter()
            .map(|p| p.provider.as_str())
            .collect();
        assert_eq!(names, ["Alpha", "Zeta"]);
        let alpha = &usage.providers[0];
        assert_eq!(
            alpha.unavailable.as_deref(),
            Some("Read failed · Updated 2m ago")
        );
        assert_eq!(alpha.windows.len(), 1);
        assert_eq!(alpha.windows[0].label, "Weekly");
        assert_eq!(alpha.windows[0].meters[0].left, 0.6);

        let zeta = &usage.providers[1];
        let labels: Vec<&str> = zeta.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["Session", "Weekly", "Monthly", "Limit"]);
        let session = &zeta.windows[0];
        assert_eq!(session.left, 0.5);
        assert_eq!(session.meters[0].reset_label.as_deref(), Some("1m"));
        assert!((session.meters[0].elapsed.unwrap() - 0.9).abs() < 1e-9);
        let weekly = &zeta.windows[1];
        assert_eq!(weekly.left, 0.75);
        assert_eq!(weekly.meters[0].elapsed, None);
        let other = &zeta.windows[3];
        assert_eq!(other.left, -0.5);
        assert_eq!(percent(other.left), 0);
        assert_eq!(other.meters[0].awaiting_refresh, false);
        assert_eq!(other.meters[0].elapsed, None);
        assert_eq!(other.meters[0].reset_label, None);

        let reading = parse_snapshot(json!([
            { "provider": "Beta", "providerInstance": "b", "reading": true, "windows": [] }
        ]));
        let reading = view(&reading, now);
        assert_eq!(reading.updated_label.as_deref(), Some("Updating"));
        assert_eq!(
            reading.providers[0].unavailable.as_deref(),
            Some("Reading plan limits…")
        );
        assert!(reading.providers[0].windows.is_empty());
    }

    #[test]
    fn duplicate_scope_labels_keep_independent_buckets_apart() {
        let snapshot = parse_snapshot(json!([
            { "provider": "Claude", "providerInstance": "solo", "reading": false,
              "windows": [
                { "id": "a", "kind": "session", "scope": "Family", "usedPercent": 80 },
                { "id": "b", "kind": "session", "scope": "Family", "usedPercent": 40 }
              ] }
        ]));
        let usage = view(&snapshot, 1000.);
        let window = &usage.providers[0].windows[0];
        assert_eq!(window.meters[0].label.as_deref(), Some("Family · a"));
        assert_eq!(window.meters[1].label.as_deref(), Some("Family · b"));
        assert!((window.left - 0.2).abs() < 1e-9);
        assert!((window.lowest - 0.2).abs() < 1e-9);
    }
}
