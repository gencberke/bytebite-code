//! Token use from Claude Code transcripts under `<CLAUDE_CONFIG_DIR>/projects`,
//! read as T3 Code's `claudeUsage.ts` reads them. Claude Code writes one line
//! per assistant content block and each repeats the message's whole `usage`,
//! so every record carries the message and request ids as its dedupe key.
use bytebite_code_provider::usage_history::{
    TranscriptParser, UsageHistorySource, UsageRecord, UsageTokens, parse_timestamp_ms, token_count,
};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

/// Claude Code's model for local placeholders that never reached the API.
const SYNTHETIC_MODEL: &str = "<synthetic>";

pub(crate) fn source(configuration_directory: &Path) -> UsageHistorySource {
    UsageHistorySource {
        directory: configuration_directory.join("projects"),
        sessions_shared_across_files: false,
        parser: || Box::new(ClaudeTranscript::default()),
    }
}

#[derive(Default)]
struct ClaudeTranscript {
    malformed: u64,
}

impl TranscriptParser for ClaudeTranscript {
    fn line(&mut self, line: &str, records: &mut Vec<UsageRecord>) {
        if !line.contains("\"usage\"") {
            return;
        }
        if let Ok(value) = serde_json::from_str::<Record>(line) {
            read_record(value, records, &mut self.malformed);
        }
    }
    fn malformed_records(&self) -> u64 {
        self.malformed
    }
}

fn tokens(usage: &Value) -> Option<UsageTokens> {
    // `cache_creation` splits the write by how long it is kept; older lines
    // carry only the total, which is then priced as five-minute writes.
    let split =
        |key: &str| token_count(usage.get("cache_creation").and_then(|split| split.get(key)));
    let one_hour = split("ephemeral_1h_input_tokens")?;
    let cache_write = token_count(usage.get("cache_creation_input_tokens"))?
        .max(split("ephemeral_5m_input_tokens")?.checked_add(one_hour)?);
    let counts = UsageTokens {
        input: token_count(usage.get("input_tokens"))?,
        cache_read: token_count(usage.get("cache_read_input_tokens"))?,
        cache_write,
        cache_write_1h: one_hour,
        output: token_count(usage.get("output_tokens"))?,
        // Anthropic folds thinking into output and does not break it out.
        reasoning: 0,
    };
    u64::try_from(counts.total()).ok().map(|_| counts)
}

// Skip message content, including potentially large tool arguments. Keep
// the flexible usage fields and optional IDs tolerant of non-string values.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(rename = "type")]
    kind: String,
    timestamp: String,
    #[serde(default)]
    session_id: Value,
    #[serde(default)]
    agent_id: Value,
    #[serde(default)]
    is_sidechain: Value,
    #[serde(default)]
    request_id: Value,
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    id: Value,
    model: String,
    usage: Value,
}

fn read_record(record: Record, records: &mut Vec<UsageRecord>, malformed: &mut u64) {
    let message = record.message;
    let usage = &message.usage;
    if record.kind != "assistant" || !usage.is_object() {
        return;
    }
    let Some(timestamp_ms) = parse_timestamp_ms(&record.timestamp) else {
        return;
    };
    let model = message.model;
    if model.is_empty() || model == SYNTHETIC_MODEL {
        return;
    }
    let message_id = message.id.as_str();
    let request_id = record.request_id.as_str();
    let dedupe_key = (message_id.is_some() || request_id.is_some()).then(|| {
        format!(
            "{}:{}",
            message_id.unwrap_or_default(),
            request_id.unwrap_or_default()
        )
    });
    let session_id = record.session_id.as_str().unwrap_or_default().to_owned();
    // Top-level usage is the executor's alone. Advisor calls run on another
    // model at its own rates and appear only in `iterations`.
    let advisors = usage
        .get("iterations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, iteration)| {
            iteration.get("type").and_then(Value::as_str) == Some("advisor_message")
        })
        .filter_map(|(index, iteration)| {
            let model = iteration.get("model").and_then(Value::as_str)?;
            if model.is_empty() || model == SYNTHETIC_MODEL {
                return None;
            }
            let Some(tokens) = tokens(iteration) else {
                *malformed += 1;
                return None;
            };
            Some(UsageRecord {
                native_child: None,
                reported_usd: None,
                timestamp_ms,
                model: model.to_owned(),
                session_id: session_id.clone(),
                tokens,
                dedupe_key: dedupe_key
                    .as_ref()
                    .map(|key| format!("{key}:advisor:{index}")),
            })
        })
        .collect::<Vec<_>>();
    let Some(tokens) = tokens(usage) else {
        *malformed += 1;
        records.extend(advisors);
        return;
    };
    records.push(UsageRecord {
        native_child: record
            .agent_id
            .as_str()
            .filter(|id| record.is_sidechain == true && !id.is_empty() && !session_id.is_empty())
            .map(Into::into),
        reported_usd: None,
        timestamp_ms,
        model,
        session_id,
        tokens,
        dedupe_key,
    });
    records.extend(advisors);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_usage_is_counted_instead_of_billed() {
        let mut parser = (source(Path::new("/claude")).parser)();
        let mut records = Vec::new();
        for usage in [
            serde_json::json!({"input_tokens":3.7}),
            serde_json::json!({"input_tokens":-1}),
            serde_json::json!({"input_tokens":1e20,"output_tokens":1}),
            serde_json::json!({"input_tokens":u64::MAX,"output_tokens":1}),
            serde_json::json!({"cache_creation":{"ephemeral_1h_input_tokens":u64::MAX,"ephemeral_5m_input_tokens":1}}),
        ] {
            let line = serde_json::json!({"type":"assistant","timestamp":"2026-11-20T10:15:30Z","message":{"model":"model","usage":usage}});
            parser.line(&line.to_string(), &mut records);
        }
        assert!(records.is_empty());
        assert_eq!(parser.malformed_records(), 5);
    }

    #[test]
    fn a_transcript_reads_each_content_block_with_its_message_key() {
        let mut parser = (source(Path::new("/claude")).parser)();
        let mut records = Vec::new();
        for line in include_str!("../tests/fixtures/usage-history/claude-session.jsonl").lines() {
            parser.line(line, &mut records);
        }
        let summary: Vec<_> = records
            .iter()
            .map(|record| {
                (
                    record.model.as_str(),
                    record.dedupe_key.as_deref(),
                    record.tokens,
                )
            })
            .collect();
        let executor = UsageTokens {
            input: 12,
            cache_read: 3_000,
            cache_write: 500,
            output: 250,
            ..Default::default()
        };
        let advisor = UsageTokens {
            input: 40,
            output: 20,
            ..Default::default()
        };
        assert_eq!(
            summary,
            vec![
                // Two content blocks of one message: the engine keeps the first.
                ("claude-opus-5-5", Some("msg_1:req_1"), executor),
                ("claude-opus-5-5", Some("msg_1:req_1"), executor),
                // A message with an advisor call bills the advisor under its own model.
                (
                    "claude-haiku-5-5",
                    Some("msg_2:req_2"),
                    UsageTokens {
                        input: 5,
                        output: 7,
                        ..Default::default()
                    }
                ),
                ("claude-fable-5-2", Some("msg_2:req_2:advisor:0"), advisor),
                // Cache writes split by lifetime keep the full write and its one-hour part.
                (
                    "claude-opus-5-5",
                    Some("msg_4:req_4"),
                    UsageTokens {
                        input: 3,
                        cache_write: 1_200,
                        cache_write_1h: 1_000,
                        output: 9,
                        ..Default::default()
                    }
                ),
            ]
        );
        assert!(
            records
                .iter()
                .all(|record| record.session_id == "claude-session-1")
        );
        assert_eq!(records[0].timestamp_ms, 1_795_169_730_000);
    }
}
