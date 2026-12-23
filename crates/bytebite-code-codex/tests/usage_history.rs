//! Usage history through the real engine and both adapters: each instance's
//! configuration directory names its native history, read from fixture files.

use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{UsageHistoryQuery, UsagePeriod, UsageSourceState};
use bytebite_code_engine::{Engine, ProviderRegistry};
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

fn iso(ms: u128) -> String {
    let seconds = (ms / 1000) as i64;
    let days = seconds.div_euclid(86_400);
    let (z, rest) = (days + 719_468, seconds.rem_euclid(86_400));
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn write(path: &Path, text: String) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[tokio::test]
async fn usage_history_reads_each_instances_native_history() {
    let root = tempfile::tempdir().unwrap();
    let codex_home = root.path().join("codex-home");
    let claude_home = root.path().join("claude-home");
    let hour_ago = iso(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
        - 3_600_000);
    // A large tool output ends just short of a buffer boundary. The next
    // counter has a split tag and its payload fields come in another order.
    let output = format!(
        r#"{{"timestamp":"{hour_ago}","type":"response_item","payload":{{"type":"function_call_output","output":"token_count {}"}}}}"#,
        "x".repeat(128 * 1024 - 360)
    );
    write(
        &codex_home.join("sessions/2026/11/20/rollout-a.jsonl"),
        [
            format!(r#"{{"timestamp":"{hour_ago}","type":"session_meta","payload":{{"id":"codex-a"}}}}"#),
            format!(r#"{{"timestamp":"{hour_ago}","type":"turn_context","payload":{{"model":"gpt-6.2-sol"}}}}"#),
            output,
            format!(
                r#"{{"timestamp":"{hour_ago}","type":"event_msg","payload":{{"info":{{"total_token_usage":{{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":200,"total_tokens":1200}},"last_token_usage":{{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":200,"total_tokens":1200}}}},"type":"token_count"}}}}"#
            ),
        ]
        .join("\n"),
    );
    let assistant = format!(
        r#"{{"type":"assistant","sessionId":"claude-a","requestId":"req","timestamp":"{hour_ago}","message":{{"id":"msg","model":"claude-opus-5-5","usage":{{"input_tokens":12,"cache_read_input_tokens":3000,"cache_creation_input_tokens":500,"output_tokens":250}}}}}}"#
    );
    write(
        &claude_home.join("projects/-work/session.jsonl"),
        format!("{assistant}\n{assistant}\n"),
    );

    let missing = root.path().join("missing");
    let mut registry = ProviderRegistry::new(
        "codex",
        Arc::new(CodexProvider::new(missing.join("codex")).with_home(codex_home)),
    )
    .unwrap();
    registry
        .register(
            "claude",
            Arc::new(ClaudeProvider::new(missing.join("claude")).with_home(claude_home)),
        )
        .unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let engine = Engine::new_with_registry(workspace, registry);

    let history = engine
        .read_usage_history(UsageHistoryQuery {
            period: UsagePeriod::Past24Hours,
        })
        .unwrap();
    let provider = |name: &str| {
        history
            .providers
            .iter()
            .find(|provider| provider.provider == name)
            .unwrap_or_else(|| panic!("{name} in {:?}", history.providers))
    };
    let codex = provider("Codex");
    assert_eq!(codex.sessions, 1);
    assert_eq!(codex.totals.tokens.input_tokens, 600.0);
    assert_eq!(codex.totals.tokens.cache_read_tokens, 400.0);
    assert!((codex.totals.cost_usd - 0.00324).abs() < 1e-12);
    assert_eq!(codex.sources[0].provider_instances, ["codex"]);
    assert_eq!(codex.sources[0].state, UsageSourceState::Complete);
    let claude = provider("Claude");
    // Two content blocks of one message count once.
    assert_eq!(claude.totals.tokens.total_tokens, 3_762.0);
    assert!((claude.totals.cost_usd - 0.008148).abs() < 1e-12);
    assert_eq!(history.models.len(), 2);
    assert_eq!(history.buckets.len(), 24);
}

#[tokio::test]
async fn claude_child_writes_are_a_deduplicated_subset_with_per_child_idle_gaps() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("profile");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let line = |id: &str, agent: &str, offset: u128, amount: u32| {
        serde_json::json!({
            "type":"assistant","sessionId":"parent","agentId":agent,"isSidechain": !agent.is_empty(),
            "requestId":id,"timestamp":iso(now-3_600_000+offset),
            "message":{"id":id,"model":"claude-opus-5-5","usage":{"cache_creation_input_tokens":amount}}
        }).to_string()
    };
    let after = line("late", "one", 300_000, 450_000);
    write(
        &home.join("projects/work/parent/subagents/one.jsonl"),
        [
            line("before", "one", 0, 100),
            after.clone(),
            after,
            line("warm", "one", 301_000, 5),
        ]
        .join("\n"),
    );
    write(
        &home.join("projects/work/parent/subagents/two.jsonl"),
        line("other", "two", 299_000, 200),
    );
    write(
        &home.join("projects/work/parent.jsonl"),
        line("main", "", 299_900, 500),
    );
    let engine = Engine::new_with_registry(
        root.path().to_owned(),
        ProviderRegistry::new(
            "claude",
            Arc::new(ClaudeProvider::new(root.path().join("missing")).with_home(home)),
        )
        .unwrap(),
    );
    let history = engine
        .read_usage_history(UsageHistoryQuery {
            period: UsagePeriod::Past24Hours,
        })
        .unwrap();
    assert_eq!(history.totals.tokens.cache_write_tokens, 450_805.0);
    let child = history.claude_subagents.unwrap();
    assert_eq!((child.responses, child.resumed_responses), (4, 1));
    assert_eq!(child.cache_write_tokens, 450_305.0);
    assert_eq!(child.resumed_cache_write_tokens, 450_000.0);
    assert_eq!(child.largest_resumed_cache_write_tokens, 450_000.0);
}
