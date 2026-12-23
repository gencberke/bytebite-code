use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The period a usage history read covers, ending now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum UsagePeriod {
    /// The 24 hours before the current minute, in hourly buckets.
    Past24Hours,
    /// Today and the six days before it, in local-day buckets.
    Past7Days,
    Past30Days,
    Past90Days,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageHistoryQuery {
    pub period: UsagePeriod,
}

/// How long one series bucket is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum UsageBucketSize {
    Hour,
    Day,
}

/// Token counts by type. `input_tokens` excludes cache reads and cache writes;
/// `reasoning_tokens` is the part of `output_tokens` the provider reports as
/// reasoning (zero when it does not break it out). `total_tokens` is input,
/// cache read, cache write and output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageTokenTotals {
    pub input_tokens: f64,
    pub cache_read_tokens: f64,
    pub cache_write_tokens: f64,
    pub output_tokens: f64,
    pub reasoning_tokens: f64,
    pub total_tokens: f64,
}

/// Estimated API-equivalent cost by token type, in US dollars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageCostSplit {
    /// Unsplit provider amounts, including an explicitly free request at zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reported_usd: Option<f64>,
    pub input_usd: f64,
    pub cache_read_usd: f64,
    pub cache_write_usd: f64,
    pub output_usd: f64,
}

/// Totals for one scope. `cost_usd` covers priced models only; tokens of
/// models without a known price are in `unpriced_tokens` as well as `tokens`.
/// `cache_savings_usd` is what cache reads would have cost at the input rate
/// minus what they cost at the cache-read rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub tokens: UsageTokenTotals,
    pub cost_usd: f64,
    pub cost_by_type: UsageCostSplit,
    pub cache_savings_usd: f64,
    pub unpriced_tokens: f64,
}

/// Whether one history directory was read completely.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UsageSourceState {
    Complete,
    /// The directory does not exist on this machine.
    Missing,
    /// Some files or usage lines could not be read; totals may be low.
    Partial {
        unreadable_files: u32,
        malformed_records: u32,
    },
    /// The directory exists but could not be listed.
    Unreadable {
        message: String,
    },
}

/// One native history directory and the provider instances that use it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageSource {
    pub directory: String,
    pub provider_instances: Vec<String>,
    pub state: UsageSourceState,
    /// Transcript files touched in the period.
    pub files: u32,
}

/// One provider's share of the period, across its instances.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageProviderHistory {
    /// Settled local Turns excluded because a complete prompt report was unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skipped_prompt_turns: Option<u32>,
    /// The provider name, as in its check, such as `Codex`.
    pub provider: String,
    /// Distinct provider sessions with usage in the period.
    pub sessions: u32,
    pub totals: UsageTotals,
    pub sources: Vec<UsageSource>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageBucketProvider {
    pub provider: String,
    pub tokens: UsageTokenTotals,
    /// Null if this provider had no priced usage in this bucket.
    pub cost_usd: Option<f64>,
}

/// One series point. Every bucket of the period is present, empty or not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageHistoryBucket {
    /// Bucket start, epoch milliseconds: the hour, or local midnight.
    pub start_ms: f64,
    /// The local calendar day of the bucket start, `YYYY-MM-DD`.
    pub day: String,
    pub tokens: UsageTokenTotals,
    pub cost_usd: f64,
    /// Providers with usage in this bucket, by name.
    pub providers: Vec<UsageBucketProvider>,
}

/// One model's use. `cost_usd` and `cost_by_type` are absent when the model
/// has no known price.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageModelHistory {
    pub provider: String,
    /// The model id as the provider recorded it.
    pub model: String,
    pub sessions: u32,
    pub tokens: UsageTokenTotals,
    pub cost_usd: Option<f64>,
    pub cost_by_type: Option<UsageCostSplit>,
    pub cache_savings_usd: f64,
}

/// Subset of Claude history. A gap is an observation, not evidence of a
/// cache miss or a charge. No agent or conversation identifiers leave the engine.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeSubagentUsage {
    pub responses: u32,
    pub cache_write_tokens: f64,
    pub resumed_responses: u32,
    pub resumed_cache_write_tokens: f64,
    pub largest_resumed_cache_write_tokens: f64,
}

/// Token use and estimated API-equivalent cost read from provider session
/// history on this machine. Costs are estimates from public list prices,
/// never a bill.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageHistory {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claude_subagents: Option<ClaudeSubagentUsage>,
    pub period: UsagePeriod,
    /// The period covers `since_ms` up to, not including, `until_ms`.
    pub since_ms: f64,
    pub until_ms: f64,
    pub bucket_size: UsageBucketSize,
    pub scanned_at_ms: f64,
    pub totals: UsageTotals,
    pub providers: Vec<UsageProviderHistory>,
    pub buckets: Vec<UsageHistoryBucket>,
    /// Ordered by cost, then tokens, highest first.
    pub models: Vec<UsageModelHistory>,
}
