use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How long a plan usage window lasts, as the UI groups it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum UsageWindowKind {
    /// A short rolling window, typically five hours.
    Session,
    Weekly,
    Monthly,
    Other,
}

/// One provider-reported plan usage window. `used_percent` is the share used,
/// 0 to 100; the provider's reset time is epoch milliseconds when it reports one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    /// Stable within a provider instance; partial updates merge by it.
    pub id: String,
    pub kind: UsageWindowKind,
    /// The provider's own name for a narrower bucket, such as a model family.
    pub scope: Option<String>,
    pub used_percent: f64,
    pub resets_at_ms: Option<f64>,
    pub window_duration_mins: Option<u32>,
}

/// Why a provider instance has no usage windows to show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UsageLimitsUnavailable {
    /// The account has no plan limits, for example an API key.
    Unsupported,
    /// The read failed and no earlier windows were kept.
    ReadFailed { message: String },
}

/// What one adapter read reports, before the engine stamps instance and time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageLimitsReport {
    /// The provider's raw plan identifier, such as `plus` or `max`.
    pub plan: Option<String>,
    pub windows: Vec<UsageWindow>,
    pub unavailable: Option<UsageLimitsUnavailable>,
}

/// A provider instance's plan usage limits as the engine last observed them.
/// Not saved: a new application run reads them again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageLimits {
    pub provider_instance: String,
    /// The provider name, as in its check, such as `Codex`.
    pub provider: String,
    /// A read is in flight; earlier windows stay until it settles.
    pub reading: bool,
    /// When the windows were last confirmed, epoch milliseconds.
    pub checked_at_ms: Option<f64>,
    pub plan: Option<String>,
    pub windows: Vec<UsageWindow>,
    pub unavailable: Option<UsageLimitsUnavailable>,
}
