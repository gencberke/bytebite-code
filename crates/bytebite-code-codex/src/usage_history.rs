//! Token use from Codex rollouts under `<CODEX_HOME>/sessions`, read as T3 Code's
//! `codexUsage.ts` reads them. `token_count` events carry no model, so the
//! model is carried from the latest `turn_context`. Cumulative counters
//! validate each request delta; older events without them fall back to
//! dropping consecutive repeats.
use bytebite_code_provider::usage_history::{
    TranscriptParser, UsageHistorySource, UsageRecord, UsageTokens, parse_timestamp_ms,
};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

/// Lines that can change usage or the state usage depends on.
const MARKERS: [&str; 4] = [
    "\"token_count\"",
    "\"token_usage_record\"",
    "\"turn_context\"",
    "\"session_meta\"",
];

/// Forks copy and restamp parent history in a burst (0-40 ms gaps); genuine
/// child usage follows a model turn several seconds later.
const FORK_COPY_MAX_GAP_MS: i64 = 1_000;

pub(crate) fn source(configuration_directory: &Path) -> UsageHistorySource {
    UsageHistorySource {
        directory: configuration_directory.join("sessions"),
        // A rollout that moved after it was read leaves a copy in both places.
        sessions_shared_across_files: true,
        parser: || Box::new(CodexTranscript::default()),
    }
}

/// Codex's counter fields, in this order: input (cache inclusive), cached
/// input, cache write input, output, reasoning output, total.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counters([u64; 6]);

const INPUT: usize = 0;
const CACHED: usize = 1;
const CACHE_WRITE: usize = 2;
const OUTPUT: usize = 3;
const REASONING: usize = 4;
const TOTAL: usize = 5;

impl Counters {
    fn read(value: Option<&Value>) -> Option<Self> {
        let object = value?.as_object()?;
        let field = |key: &str, default: Option<u64>| match object.get(key) {
            None => default,
            Some(value) => value.as_u64(),
        };
        let input = field("input_tokens", None)?;
        let output = field("output_tokens", None)?;
        Self::valid([
            input,
            field("cached_input_tokens", Some(0))?,
            field("cache_write_input_tokens", Some(0))?,
            output,
            field("reasoning_output_tokens", Some(0))?,
            field("total_tokens", input.checked_add(output))?,
        ])
    }

    fn valid(values: [u64; 6]) -> Option<Self> {
        (values[CACHED].checked_add(values[CACHE_WRITE])? <= values[INPUT]
            && values[REASONING] <= values[OUTPUT]
            && values[TOTAL] >= values[INPUT].checked_add(values[OUTPUT])?)
        .then_some(Self(values))
    }

    fn plus(previous: Option<Self>, last: Self) -> Option<Self> {
        let base = previous.unwrap_or_default().0;
        let mut values = [0; 6];
        for (index, value) in values.iter_mut().enumerate() {
            *value = base[index].checked_add(last.0[index])?;
        }
        Self::valid(values)
    }

    fn minus(self, other: Self) -> Option<Self> {
        let mut values = [0; 6];
        for (index, value) in values.iter_mut().enumerate() {
            *value = self.0[index].checked_sub(other.0[index])?;
        }
        Self::valid(values)
    }

    fn requests(&self) -> u64 {
        self.0[INPUT] + self.0[OUTPUT]
    }

    fn tokens(&self) -> UsageTokens {
        UsageTokens {
            // Codex reports `input_tokens` inclusive of the cached portion.
            input: self.0[INPUT] - self.0[CACHED] - self.0[CACHE_WRITE],
            cache_read: self.0[CACHED],
            cache_write: self.0[CACHE_WRITE],
            cache_write_1h: 0,
            output: self.0[OUTPUT],
            reasoning: self.0[REASONING],
        }
    }
}

/// A `token_usage_record` since the last cumulative snapshot. What it is billed
/// as is fixed when it is read.
#[derive(Clone, Debug)]
struct Unreported {
    timestamp_ms: i64,
    model: String,
    usage: Counters,
}

#[derive(Default)]
struct CodexTranscript {
    model: String,
    session_id: String,
    saw_session_meta: bool,
    last_signature: Option<Counters>,
    last_cumulative: Option<Counters>,
    sequence_start: Option<(i64, Counters)>,
    unreported: Option<Vec<Unreported>>,
    malformed: u64,
    suppressing_fork_copies: bool,
    fork_copy_anchor_ms: i64,
}

impl TranscriptParser for CodexTranscript {
    fn skip_line(&self, prefix: &[u8]) -> bool {
        // Canonical rollout rows put both tags before potentially megabytes
        // of output or media. Any other order, whitespace, escape, incomplete
        // tag or new schema still takes the normal parser.
        let Some(rest) = prefix.strip_prefix(br#"{"timestamp":""#) else {
            return false;
        };
        let Some(end) = rest
            .iter()
            .take(40)
            .position(|b| !matches!(b, b'0'..=b'9' | b'-' | b'T' | b'Z' | b':' | b'.' | b'+'))
        else {
            return false;
        };
        let row = &rest[end..];
        let Some(kind) = row
            .strip_prefix(br#"","type":"response_item","payload":{"type":""#)
            .or_else(|| row.strip_prefix(br#"","type":"event_msg","payload":{"type":""#))
        else {
            return false;
        };
        let Some(end) = kind
            .iter()
            .take(80)
            .position(|b| !matches!(b, b'a'..=b'z' | b'_'))
        else {
            return false;
        };
        kind[end] == b'"' && &kind[..end] != b"token_count"
    }
    fn line(&mut self, line: &str, records: &mut Vec<UsageRecord>) {
        if !MARKERS.iter().any(|marker| line.contains(marker)) {
            return;
        }
        if let Ok(row) = serde_json::from_str::<RolloutRow>(line) {
            self.record(&row, records);
        }
    }

    fn malformed_records(&self) -> u64 {
        self.malformed
    }
}

// Instructions, tools and rate-limit tables can be larger than the
// counters by orders of magnitude. Deserialize only the fields we consume.
#[derive(Deserialize)]
struct RolloutRow {
    #[serde(default, rename = "type")]
    kind: Value,
    #[serde(default)]
    timestamp: Value,
    payload: RolloutPayload,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RolloutPayload {
    #[serde(rename = "type")]
    kind: Value,
    id: Value,
    session_id: Value,
    forked_from_id: Value,
    source: Value,
    model: Value,
    usage: Value,
    info: Value,
}

fn is_forked_session_meta(payload: &RolloutPayload) -> bool {
    payload.forked_from_id.is_string()
        || payload
            .source
            .pointer("/subagent/thread_spawn/parent_thread_id")
            .is_some_and(Value::is_string)
}

impl CodexTranscript {
    fn rebase(&mut self, cumulative: Counters) {
        self.last_cumulative = Some(cumulative);
        self.unreported = None;
        if cumulative.requests() == 0 {
            self.sequence_start = None;
        }
    }

    /// The first usage line past a fork's copied burst ends suppression for
    /// the rest of the rollout; copied history is already counted in the parent.
    fn is_fork_copy(&mut self, timestamp_ms: i64) -> bool {
        if !self.suppressing_fork_copies {
            return false;
        }
        if timestamp_ms - self.fork_copy_anchor_ms < FORK_COPY_MAX_GAP_MS {
            self.fork_copy_anchor_ms = timestamp_ms;
            return true;
        }
        self.suppressing_fork_copies = false;
        self.last_signature = None;
        false
    }

    fn emit(&self, timestamp_ms: i64, model: &str, usage: Counters) -> UsageRecord {
        UsageRecord {
            native_child: None,
            reported_usd: None,
            timestamp_ms,
            model: model.to_owned(),
            session_id: self.session_id.clone(),
            tokens: usage.tokens(),
            dedupe_key: None,
        }
    }

    fn record(&mut self, record: &RolloutRow, records: &mut Vec<UsageRecord>) {
        let payload = &record.payload;
        let timestamp = || record.timestamp.as_str().and_then(parse_timestamp_ms);
        match record.kind.as_str() {
            Some("session_meta") => {
                // Only the first meta names this session; copied ancestor metas would misattribute.
                if self.saw_session_meta {
                    return;
                }
                self.saw_session_meta = true;
                if let Some(id) = payload.id.as_str().or_else(|| payload.session_id.as_str()) {
                    self.session_id = id.to_owned();
                }
                if let Some(at) = timestamp()
                    && is_forked_session_meta(payload)
                {
                    self.suppressing_fork_copies = true;
                    self.fork_copy_anchor_ms = at;
                }
                return;
            }
            Some("turn_context") => {
                if let Some(model) = payload.model.as_str() {
                    self.model = model.to_owned();
                }
                return;
            }
            Some("token_usage_record") => {
                // Several may sit between two snapshots; they only explain a gap in the counters.
                let (Some(at), Some(usage)) = (timestamp(), Counters::read(Some(&payload.usage)))
                else {
                    return;
                };
                if self.model.is_empty() || self.is_fork_copy(at) {
                    return;
                }
                let model = self.model.clone();
                self.unreported.get_or_insert_default().push(Unreported {
                    timestamp_ms: at,
                    model,
                    usage,
                });
                return;
            }
            _ => {}
        }
        if payload.kind.as_str() != Some("token_count") {
            return;
        }
        let Some(info) = payload.info.as_object() else {
            return;
        };
        // Codex may re-emit these counters once the model or time is known.
        let Some(at) = timestamp() else { return };
        if self.model.is_empty() {
            return;
        }
        let last = Counters::read(info.get("last_token_usage"));
        let raw_cumulative = info
            .get("total_token_usage")
            .filter(|value| !value.is_null());
        let has_cumulative = raw_cumulative.is_some();
        let cumulative = raw_cumulative.and_then(|value| Counters::read(Some(value)));

        if self.is_fork_copy(at) {
            // Already counted in the parent, but it sets the child's baseline.
            if let Some(cumulative) = cumulative {
                self.rebase(cumulative);
            } else if !has_cumulative
                && let Some(last) = last
                && Some(last) != self.last_signature
            {
                self.last_cumulative = Counters::plus(self.last_cumulative, last);
            }
            self.last_signature = last;
            return;
        }

        let previous = self.last_cumulative;
        let pending = cumulative.and_then(|_| self.unreported.take());
        // A valid snapshot stays the next baseline even when its paired request is malformed.
        if let Some(cumulative) = cumulative {
            self.rebase(cumulative);
        }
        let Some(last) = last.filter(|_| !has_cumulative || cumulative.is_some()) else {
            self.malformed += 1;
            return;
        };
        // Zero-request counters report context size, not a request.
        if last.requests() == 0 {
            self.last_signature = None;
            return;
        }
        if cumulative.is_some() && previous.is_some() && cumulative == previous {
            return;
        }
        if last.0[TOTAL] != last.0[INPUT] + last.0[OUTPUT] {
            self.malformed += 1;
            return;
        }

        let mut unreported = Vec::new();
        if let Some(cumulative) = cumulative {
            // A session resumed in a new Codex process restarts its counters at this request.
            let restarted = cumulative == last;
            // Only the same event is a replay; a later request can restart with equal counters.
            if restarted && self.sequence_start == Some((at, last)) {
                self.last_cumulative = previous;
                return;
            }
            // Forks and continuations can inherit totals; bill only the latest request.
            let reconciled = match previous {
                None => cumulative.minus(last).is_some(),
                Some(previous) => cumulative.minus(previous) == Some(last),
            };
            if !restarted && !reconciled {
                match bridge(previous, cumulative, last, pending) {
                    Some(bridged) => unreported = bridged,
                    None => {
                        self.malformed += 1;
                        return;
                    }
                }
            }
            if restarted {
                self.sequence_start = Some((at, last));
            }
        } else {
            if Some(last) == self.last_signature {
                return;
            }
            // Advance expected totals so a later cumulative re-emission is stale.
            match Counters::plus(previous, last) {
                Some(advanced) => self.last_cumulative = Some(advanced),
                None => {
                    self.malformed += 1;
                    return;
                }
            }
        }
        self.last_signature = Some(last);
        for request in unreported {
            records.push(self.emit(request.timestamp_ms, &request.model, request.usage));
        }
        records.push(self.emit(at, &self.model, last));
    }
}

/// An interrupted Turn can end before a snapshot reports its last request.
/// Bill those requests only when the records since the previous snapshot
/// explain the whole gap; `last` is the final one.
fn bridge(
    previous: Option<Counters>,
    cumulative: Counters,
    last: Counters,
    pending: Option<Vec<Unreported>>,
) -> Option<Vec<Unreported>> {
    let (previous, mut pending) = (previous?, pending?);
    let explained = (0..6).all(|index| {
        let gap = i128::from(cumulative.0[index]) - i128::from(previous.0[index]);
        gap == pending
            .iter()
            .map(|request| i128::from(request.usage.0[index]))
            .sum::<i128>()
    });
    if !explained {
        return None;
    }
    let final_request = pending.last_mut()?;
    final_request.usage = final_request.usage.minus(last)?;
    pending.retain(|request| request.usage.requests() > 0);
    Some(pending)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> (Vec<UsageRecord>, u64) {
        let mut parser = (source(Path::new("/codex")).parser)();
        let mut records = Vec::new();
        for line in text.lines() {
            parser.line(line, &mut records);
        }
        (records, parser.malformed_records())
    }

    fn tokens(input: u64, cache_read: u64, output: u64, reasoning: u64) -> UsageTokens {
        UsageTokens {
            input,
            cache_read,
            cache_write: 0,
            cache_write_1h: 0,
            output,
            reasoning,
        }
    }

    #[test]
    fn overflowing_usage_cannot_wrap_a_request_or_a_running_total() {
        let row = |usage: Value| {
            serde_json::json!({"timestamp":"2026-11-20T10:15:30Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":usage}}}).to_string()
        };
        let rows = [
            r#"{"type":"turn_context","payload":{"model":"model"}}"#.into(),
            row(serde_json::json!({"input_tokens":u64::MAX,"output_tokens":1,"total_tokens":1})),
            row(
                serde_json::json!({"input_tokens":3,"output_tokens":1,"cached_input_tokens":u64::MAX,"cache_write_input_tokens":1}),
            ),
            row(serde_json::json!({"input_tokens":3,"output_tokens":1})),
            row(serde_json::json!({"input_tokens":u64::MAX,"output_tokens":0})),
        ];
        let (records, malformed) = parse(&rows.join("\n"));
        assert_eq!(malformed, 3);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].tokens.total(), 4);
    }

    #[test]
    fn a_rollout_bills_each_request_once_under_the_current_model() {
        let (records, malformed) = parse(include_str!(
            "../tests/fixtures/usage-history/codex-rollout.jsonl"
        ));
        let summary: Vec<_> = records
            .iter()
            .map(|record| (record.timestamp_ms, record.model.as_str(), record.tokens))
            .collect();
        assert_eq!(
            summary,
            vec![
                // Request 1: 1000 input of which 400 cached.
                (1_795_169_730_000, "gpt-6.2-sol", tokens(600, 400, 200, 50)),
                // Request 2 follows a model switch; the re-emitted counters and
                // the context-size event in between bill nothing.
                (1_795_169_790_000, "gpt-6.1-terra", tokens(300, 200, 100, 0)),
                // A legacy event without cumulative counters, then its repeat.
                (1_795_169_850_000, "gpt-6.1-terra", tokens(50, 0, 10, 0)),
            ]
        );
        assert!(
            records
                .iter()
                .all(|record| record.session_id == "codex-session-1")
        );
        // One request whose total does not add up.
        assert_eq!(malformed, 1);
    }

    #[test]
    fn a_forks_copied_burst_is_not_billed_again() {
        let (records, _) = parse(include_str!(
            "../tests/fixtures/usage-history/codex-fork.jsonl"
        ));
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].session_id, "codex-child");
        assert_eq!(records[0].tokens, tokens(80, 20, 30, 0));
    }

    #[test]
    fn records_before_a_snapshot_explain_an_interrupted_turn() {
        let (records, malformed) = parse(include_str!(
            "../tests/fixtures/usage-history/codex-interrupted.jsonl"
        ));
        assert_eq!(malformed, 0);
        let billed: Vec<_> = records.iter().map(|record| record.tokens).collect();
        assert_eq!(
            billed,
            vec![
                tokens(100, 0, 10, 0),
                tokens(200, 0, 20, 0),
                tokens(300, 0, 30, 0)
            ]
        );
    }
}
