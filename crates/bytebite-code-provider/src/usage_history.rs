//! Token use read from a provider's native session history on this machine.
//! An adapter knows where its provider keeps that history and how one line of
//! it reads; the engine lists, caches, deduplicates, prices and totals it.
use std::path::PathBuf;

/// Token counts of one model request. `input` excludes cache reads and cache
/// writes; `reasoning` is part of `output`, never added to it again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UsageTokens {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// The part of `cache_write` cached for an hour rather than five minutes,
    /// which Anthropic bills at a higher rate. Zero when not reported.
    pub cache_write_1h: u64,
    pub output: u64,
    pub reasoning: u64,
}

impl UsageTokens {
    /// Every billed token: input, cache read, cache write and output.
    pub fn total(&self) -> u64 {
        self.input + self.cache_read + self.cache_write + self.output
    }
}

/// One model request's token use, as a transcript reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageRecord {
    /// Provider-native child identity within this conversation. Used only
    /// to attribute consecutive replies during the local history scan.
    pub native_child: Option<Box<str>>,
    /// A request price supplied by the provider. Zero requires explicit free usage.
    pub reported_usd: Option<f64>,
    /// When the provider recorded the request, epoch milliseconds.
    pub timestamp_ms: i64,
    pub model: String,
    /// The provider's own conversation id; empty when the transcript has none.
    pub session_id: String,
    pub tokens: UsageTokens,
    /// Records with the same key are copies of one request; the first read counts.
    pub dedupe_key: Option<String>,
}

/// A provider-owned SQLite history. Only usage metadata crosses this boundary.
pub struct UsageDatabaseSource {
    pub directory: PathBuf,
    /// One named store or one .db per conversation.
    pub file: Option<&'static str>,
    pub read: fn(&std::path::Path, i64, i64) -> Result<DatabaseUsage, String>,
}

#[derive(Default)]
pub struct DatabaseUsage {
    pub records: Vec<UsageRecord>,
    pub malformed: u32,
}

/// Reads one transcript file line by line. A parser lives for one file and
/// may carry state from earlier lines, such as the current model.
pub trait TranscriptParser: Send {
    /// True only when an unambiguous prefix already rules out a usage
    /// record. The buffer can stop anywhere or extend past the current line.
    fn skip_line(&self, _prefix: &[u8]) -> bool {
        false
    }
    fn line(&mut self, line: &str, records: &mut Vec<UsageRecord>);
    /// Usage lines that could not be read or did not add up.
    fn malformed_records(&self) -> u64 {
        0
    }
}

/// Where a provider instance keeps its session history and how it reads.
#[derive(Clone, Debug)]
pub struct UsageHistorySource {
    /// Transcripts are the `.jsonl` files anywhere below this directory.
    pub directory: PathBuf,
    /// A session's records can appear in more than one file, as when a rollout
    /// moved after it was read; the engine then drops copies by content.
    pub sessions_shared_across_files: bool,
    pub parser: fn() -> Box<dyn TranscriptParser>,
}

/// An epoch-millisecond timestamp from an RFC 3339 string with a `Z` or
/// numeric offset, as both providers write them.
pub fn parse_timestamp_ms(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|time| time.timestamp_millis())
}

/// A non-negative whole token count, or zero for anything else.
pub fn token_count(value: Option<&serde_json::Value>) -> u64 {
    value
        .and_then(serde_json::Value::as_f64)
        .filter(|count| count.is_finite() && *count > 0.0)
        .map_or(0, |count| count.trunc() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_read_as_epoch_milliseconds() {
        assert_eq!(parse_timestamp_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_timestamp_ms("2026-11-20T10:15:30.250Z"),
            Some(1_795_169_730_250)
        );
        assert_eq!(
            parse_timestamp_ms("2026-11-20T13:15:30.250123+03:00"),
            Some(1_795_169_730_250)
        );
        assert_eq!(parse_timestamp_ms("2026-11-20"), None);
        assert_eq!(parse_timestamp_ms("2026-13-20T10:15:30Z"), None);
        assert_eq!(parse_timestamp_ms("not a time at all, really"), None);
    }

    #[test]
    fn usage_timestamps_reject_impossible_dates_and_offsets() {
        assert_eq!(
            parse_timestamp_ms("2024-02-29t01:00:00.125678+01:00"),
            Some(1_709_164_800_125)
        );
        for value in [
            "2026-02-29T00:00:00Z",
            "2026-02-31T00:00:00Z",
            "2026-11-20T10:15:30+01:60",
            "2026-11-20T10:15:30-24:00",
        ] {
            assert_eq!(parse_timestamp_ms(value), None, "{value}");
        }
    }
}
