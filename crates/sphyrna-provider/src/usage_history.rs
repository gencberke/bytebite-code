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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageRecord {
    /// When the provider recorded the request, epoch milliseconds.
    pub timestamp_ms: i64,
    pub model: String,
    /// The provider's own conversation id; empty when the transcript has none.
    pub session_id: String,
    pub tokens: UsageTokens,
    /// Records with the same key are copies of one request; the first read counts.
    pub dedupe_key: Option<String>,
}

/// Reads one transcript file line by line. A parser lives for one file and
/// may carry state from earlier lines, such as the current model.
pub trait TranscriptParser: Send {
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
    let bytes = value.as_bytes();
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let text = value.get(range)?;
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse().ok())?
    };
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[13] != b':' {
        return None;
    }
    if !matches!(bytes[10], b'T' | b't' | b' ') || bytes[16] != b':' {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    if second > 60 {
        return None;
    }
    let mut index = 19;
    let mut millis = 0;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        let digits = &value[start..index];
        if digits.is_empty() {
            return None;
        }
        let padded = format!("{:0<3}", &digits[..digits.len().min(3)]);
        millis = padded.parse::<i64>().ok()?;
    }
    let offset_minutes = match bytes.get(index)? {
        b'Z' | b'z' if index + 1 == bytes.len() => 0,
        sign @ (b'+' | b'-') if index + 6 == bytes.len() && bytes[index + 3] == b':' => {
            let minutes = number(index + 1..index + 3)? * 60 + number(index + 4..index + 6)?;
            if *sign == b'+' { minutes } else { -minutes }
        }
        _ => return None,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1_000 + millis)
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
}
