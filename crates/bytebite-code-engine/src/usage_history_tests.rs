use super::*;
use bytebite_code_provider::usage_history::TranscriptParser;
use chrono::FixedOffset;
use serde_json::{Value, json};
use std::time::Duration;

fn read<Tz: TimeZone>(
    sources: Vec<InstanceSource>,
    cache: &TranscriptCache,
    period: UsagePeriod,
    now_ms: i64,
    zone: &Tz,
) -> UsageHistory {
    read_sources(
        sources,
        cache,
        period,
        Window::new(period, now_ms, zone),
        vec![],
    )
}

/// A minimal transcript format: one JSON object per request.
struct TestTranscript(u64);

impl TranscriptParser for TestTranscript {
    fn line(&mut self, line: &str, records: &mut Vec<UsageRecord>) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            self.0 += 1;
            return;
        };
        let count = |key: &str| value[key].as_u64().unwrap_or(0);
        records.push(UsageRecord {
            native_child: None,
            reported_usd: value["usd"].as_f64(),
            timestamp_ms: value["t"].as_i64().unwrap(),
            model: value["m"].as_str().unwrap().to_owned(),
            session_id: value["s"].as_str().unwrap_or("").to_owned(),
            tokens: UsageTokens {
                input: count("i"),
                cache_read: count("r"),
                cache_write: count("w"),
                cache_write_1h: 0,
                output: count("o"),
                reasoning: 0,
            },
            dedupe_key: value["k"].as_str().map(str::to_owned),
        });
    }
    fn malformed_records(&self) -> u64 {
        self.0
    }
}

/// 2026-11-20T00:00:00Z.
const DAY_START: i64 = 1_795_132_800_000;

fn record(t: i64, model: &str, session: &str, input: u64, output: u64) -> Value {
    json!({"t": t, "m": model, "s": session, "i": input, "o": output})
}

fn write(path: &Path, lines: &[Value], modified_ms: i64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(path, text).unwrap();
    set_modified(path, modified_ms);
}

fn set_modified(path: &Path, modified_ms: i64) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_millis(modified_ms as u64))
        .unwrap();
}

fn source(instance: &str, provider: &str, directory: &Path, shared: bool) -> InstanceSource {
    InstanceSource {
        instance: instance.into(),
        provider: provider.into(),
        source: UsageHistorySource {
            directory: directory.to_path_buf(),
            sessions_shared_across_files: shared,
            parser: || Box::new(TestTranscript(0)),
        },
    }
}

fn utc() -> FixedOffset {
    FixedOffset::east_opt(0).unwrap()
}

fn read_week(sources: Vec<InstanceSource>, cache: &TranscriptCache, now: i64) -> UsageHistory {
    read(sources, cache, UsagePeriod::Past7Days, now, &utc())
}

#[test]
fn day_buckets_follow_the_local_calendar() {
    let root = tempfile::tempdir().unwrap();
    let zone = FixedOffset::east_opt(3 * 3600).unwrap();
    // 01:30 local on 2026-11-20 is 22:30 UTC the day before.
    let local_midnight = DAY_START - 3 * HOUR_MS;
    let now = local_midnight + 90 * 60_000;
    let first_day = local_midnight - 6 * 24 * HOUR_MS;
    write(
        &root.path().join("a.jsonl"),
        &[
            record(local_midnight + 30 * 60_000, "m", "s", 10, 1),
            record(first_day - 1, "m", "s", 1_000, 0),
            record(first_day, "m", "s", 20, 2),
        ],
        now,
    );
    let history = read(
        vec![source("one", "Test", root.path(), false)],
        &TranscriptCache::default(),
        UsagePeriod::Past7Days,
        now,
        &zone,
    );
    assert_eq!(history.bucket_size, UsageBucketSize::Day);
    assert_eq!(history.since_ms, first_day as f64);
    assert_eq!(history.until_ms, (local_midnight + 24 * HOUR_MS) as f64);
    let days: Vec<_> = history
        .buckets
        .iter()
        .map(|bucket| bucket.day.as_str())
        .collect();
    assert_eq!(
        days,
        [
            "2026-11-14",
            "2026-11-15",
            "2026-11-16",
            "2026-11-17",
            "2026-11-18",
            "2026-11-19",
            "2026-11-20"
        ]
    );
    let tokens: Vec<_> = history
        .buckets
        .iter()
        .map(|bucket| bucket.tokens.total_tokens)
        .collect();
    assert_eq!(tokens, [22.0, 0.0, 0.0, 0.0, 0.0, 0.0, 11.0]);
    assert_eq!(history.buckets[6].providers[0].provider, "Test");
    assert_eq!(history.totals.tokens.total_tokens, 33.0);
}

#[test]
fn the_past_24_hours_end_at_the_current_minute_in_hourly_buckets() {
    let root = tempfile::tempdir().unwrap();
    let until = DAY_START + 12 * HOUR_MS;
    let now = until + 30_500;
    let since = until - 24 * HOUR_MS;
    write(
        &root.path().join("a.jsonl"),
        &[
            record(since - 1, "m", "s", 1, 0),
            record(since, "m", "s", 2, 0),
            record(until - 1, "m", "s", 4, 0),
            record(until, "m", "s", 8, 0),
        ],
        now,
    );
    let history = read(
        vec![source("one", "Test", root.path(), false)],
        &TranscriptCache::default(),
        UsagePeriod::Past24Hours,
        now,
        &utc(),
    );
    assert_eq!(history.bucket_size, UsageBucketSize::Hour);
    assert_eq!(
        (history.since_ms, history.until_ms),
        (since as f64, until as f64)
    );
    assert_eq!(history.buckets.len(), 24);
    assert_eq!(history.buckets[0].start_ms, since as f64);
    assert_eq!(history.buckets[0].tokens.input_tokens, 2.0);
    assert_eq!(history.buckets[23].tokens.input_tokens, 4.0);
    assert_eq!(history.buckets[0].day, "2026-11-19");
    assert_eq!(history.buckets[23].day, "2026-11-20");
    assert_eq!(history.totals.tokens.input_tokens, 6.0);
}

#[test]
fn copies_of_a_request_count_once() {
    let root = tempfile::tempdir().unwrap();
    let now = DAY_START + HOUR_MS;
    let keyed = |t, key: &str| json!({"t": t, "m": "m", "s": "c1", "i": 100, "o": 1, "k": key});
    // Keyed records: content-block repeats and a resumed transcript's copy.
    write(
        &root.path().join("keyed/one.jsonl"),
        &[keyed(DAY_START, "msg:req"), keyed(DAY_START, "msg:req")],
        now,
    );
    write(
        &root.path().join("keyed/two.jsonl"),
        &[keyed(DAY_START, "msg:req")],
        now,
    );
    // A shared-session provider: a moved rollout leaves a copy in two files,
    // while two equal requests within one file are both real.
    let moved = record(DAY_START + 1, "m", "r1", 7, 0);
    write(
        &root.path().join("shared/2026/a.jsonl"),
        &[moved.clone(), moved.clone()],
        now,
    );
    write(
        &root.path().join("shared/archived/a.jsonl"),
        &[
            moved.clone(),
            moved.clone(),
            record(DAY_START + 2, "m", "r1", 50, 0),
        ],
        now,
    );
    let history = read_week(
        vec![
            source("claude", "Keyed", &root.path().join("keyed"), false),
            source("codex", "Shared", &root.path().join("shared"), true),
        ],
        &TranscriptCache::default(),
        now,
    );
    let input = |name: &str| {
        history
            .providers
            .iter()
            .find(|provider| provider.provider == name)
            .unwrap()
            .totals
            .tokens
            .input_tokens
    };
    assert_eq!(input("Keyed"), 100.0);
    assert_eq!(input("Shared"), 7.0 * 2.0 + 50.0);
}

#[test]
fn instances_sharing_a_directory_count_once() {
    let root = tempfile::tempdir().unwrap();
    let now = DAY_START + HOUR_MS;
    write(
        &root.path().join("a.jsonl"),
        &[record(DAY_START, "m", "s", 5, 0)],
        now,
    );
    let history = read_week(
        vec![
            source("codex", "Codex", root.path(), true),
            source("codex-work", "Codex", root.path(), true),
        ],
        &TranscriptCache::default(),
        now,
    );
    assert_eq!(history.totals.tokens.input_tokens, 5.0);
    let provider = &history.providers[0];
    assert_eq!(provider.sources.len(), 1);
    assert_eq!(
        provider.sources[0].provider_instances,
        ["codex", "codex-work"]
    );
    assert_eq!(provider.sessions, 1);
}

#[test]
fn reopening_legacy_antigravity_usage_corrects_thoughts_only_once() {
    use crate::history_index::stored_progress;
    use bytebite_code_contracts::TurnProgress;
    #[derive(serde::Deserialize, serde::Serialize)]
    struct Header {
        #[serde(with = "stored_progress")]
        progress: Option<TurnProgress>,
    }
    let mut header: Header = serde_json::from_value(json!({
        "progress":{"usage":{"source":"antigravityPromptResult","scope":"mainAgent",
            "coverage":"complete","counts":{"inputTokens":11133,"outputTokens":92,
                "reasoningOutputTokens":30}}}
    }))
    .unwrap();
    for _ in 0..2 {
        let counts = header.progress.as_ref().unwrap().usage.unwrap().counts;
        assert_eq!(counts.output_tokens, Some(62));
        assert_eq!(counts.reasoning_output_tokens, Some(30));
        header = serde_json::from_str(&serde_json::to_string(&header).unwrap()).unwrap();
    }
}

#[test]
fn native_request_prices_distinguish_estimates_reports_free_and_unknown() {
    let root = tempfile::tempdir().unwrap();
    let now = DAY_START + HOUR_MS;
    write(
        &root.path().join("a.jsonl"),
        &[
            json!({"t":DAY_START,"m":"gemini-4-neon","i":100,"r":400,"o":70,"k":"request"}),
            json!({"t":DAY_START,"m":"gemini-4-neon","i":100,"r":400,"o":70,"k":"request"}),
            json!({"t":DAY_START,"m":"opencode-go/hy4-flash","i":100,"r":450,"o":70}),
            json!({"t":DAY_START,"m":"gpt-5","i":10,"o":5,"usd":0.25}),
            json!({"t":DAY_START,"m":"explicit-free","i":10,"o":5,"usd":0.0}),
            json!({"t":DAY_START,"m":"unknown","i":10,"o":5}),
        ],
        now,
    );
    let report = read_week(
        vec![source("open", "OpenCode", root.path(), false)],
        &TranscriptCache::default(),
        now,
    );
    assert_eq!(report.totals.tokens.total_tokens, 1235.0);
    assert_eq!(report.totals.unpriced_tokens, 15.0);
    assert_eq!(report.totals.cost_by_type.reported_usd, Some(0.25));
    let cost = |id: &str| {
        report
            .models
            .iter()
            .find(|m| m.model == id)
            .unwrap()
            .cost_usd
    };
    assert_eq!(cost("explicit-free"), Some(0.0));
    assert_eq!(cost("unknown"), None);
    assert_eq!(cost("gpt-5"), Some(0.25));
    assert!((report.totals.cost_usd - (0.25 + 0.00141 + 0.00002802)).abs() < 1e-12);
    assert_eq!(report.totals.cost_usd, report.buckets[6].cost_usd);
}

#[test]
fn known_models_are_priced_and_unknown_models_count_unpriced() {
    let root = tempfile::tempdir().unwrap();
    let now = DAY_START + HOUR_MS;
    write(
        &root.path().join("a.jsonl"),
        &[
            json!({"t": DAY_START, "m": "claude-opus-5-5", "s": "a", "i": 1_000_000, "r": 1_000_000, "w": 1_000_000, "o": 1_000_000}),
            json!({"t": DAY_START - HOUR_MS, "m": "opus", "s": "b", "i": 10, "o": 5}),
        ],
        now,
    );
    let history = read_week(
        vec![source("claude", "Claude", root.path(), false)],
        &TranscriptCache::default(),
        now,
    );
    let totals = history.totals;
    assert_eq!(
        totals.cost_by_type,
        UsageCostSplit {
            reported_usd: None,
            input_usd: 4.0,
            cache_read_usd: 0.2,
            cache_write_usd: 5.0,
            output_usd: 20.0,
        }
    );
    assert!((totals.cost_usd - 29.2).abs() < 1e-9);
    assert!((totals.cache_savings_usd - 3.8).abs() < 1e-9);
    assert_eq!(totals.unpriced_tokens, 15.0);
    assert_eq!(totals.tokens.total_tokens, 4_000_015.0);
    let models: Vec<_> = history
        .models
        .iter()
        .map(|model| (model.model.as_str(), model.cost_usd.is_some()))
        .collect();
    assert_eq!(models, [("claude-opus-5-5", true), ("opus", false)]);
    assert_eq!(history.providers[0].sessions, 2);
    assert!((history.buckets[6].cost_usd - 29.2).abs() < 1e-9);
    let unpriced = serde_json::to_value(&history.buckets[5].providers[0]).unwrap();
    assert_eq!(unpriced["tokens"]["totalTokens"], 15.0);
    assert_eq!(unpriced["costUsd"], serde_json::Value::Null);
}

#[test]
fn an_unchanged_transcript_is_not_read_again() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("a.jsonl");
    let now = DAY_START + HOUR_MS;
    let modified = DAY_START + 60_000;
    write(&path, &[record(DAY_START, "m", "s", 111, 0)], modified);
    let cache = TranscriptCache::default();
    let input = |cache: &TranscriptCache| {
        read_week(vec![source("one", "Test", root.path(), false)], cache, now)
            .totals
            .tokens
            .input_tokens
    };
    assert_eq!(input(&cache), 111.0);
    // Same size and modification time: the parsed records are reused.
    write(&path, &[record(DAY_START, "m", "s", 999, 0)], modified);
    assert_eq!(input(&cache), 111.0);
    // A new modification time reads the file again.
    set_modified(&path, modified + 1_000);
    assert_eq!(input(&cache), 999.0);
    // A deleted transcript is forgotten.
    std::fs::remove_file(&path).unwrap();
    assert_eq!(input(&cache), 0.0);
    assert!(cache.0.lock().unwrap().files.is_empty());
}

/// Carries the model from an earlier line, as Codex rollouts do, and counts the lines it reads.
struct CarriedModel(String);
static CARRIED_LINES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl TranscriptParser for CarriedModel {
    fn line(&mut self, line: &str, records: &mut Vec<UsageRecord>) {
        CARRIED_LINES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Ok(mut value) = serde_json::from_str::<Value>(line) else {
            return;
        };
        if value["t"].is_null() {
            self.0 = value["m"].as_str().unwrap().to_owned();
            return;
        }
        value["m"] = json!(self.0);
        TestTranscript(0).line(&value.to_string(), records);
    }
}

#[test]
fn a_growing_transcript_reads_only_what_was_appended() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("a.jsonl");
    let cache = TranscriptCache::default();
    let now = DAY_START + HOUR_MS;
    let request = |input| json!({"t": DAY_START, "s": "s", "i": input});
    let append = |text: &str, modified_ms| {
        use std::io::Write;
        let mut file = std::fs::File::options().append(true).open(&path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        drop(file);
        set_modified(&path, modified_ms);
    };
    // The report's input tokens by model, and how many lines the scan read.
    let scan = || {
        CARRIED_LINES.store(0, std::sync::atomic::Ordering::Relaxed);
        let mut sources = vec![source("one", "Test", root.path(), false)];
        sources[0].source.parser = || Box::new(CarriedModel(String::new()));
        let models: Vec<_> = read_week(sources, &cache, now)
            .models
            .into_iter()
            .map(|model| (model.model, model.tokens.input_tokens))
            .collect();
        let read = CARRIED_LINES.load(std::sync::atomic::Ordering::Relaxed);
        (models, read)
    };
    let used = |model: &str, input: f64| vec![(model.to_owned(), input)];

    write(&path, &[json!({"m": "first"}), request(1), request(2)], now);
    assert_eq!(scan(), (used("first", 3.0), 3));
    append(&format!("{}\n", request(4)), now + 1);
    assert_eq!(scan(), (used("first", 7.0), 1));

    // A line still being written is read again once it is complete.
    let unfinished = request(8).to_string();
    let (start, end) = unfinished.split_at(10);
    append(start, now + 2);
    assert_eq!(scan(), (used("first", 7.0), 1));
    append(&format!("{end}\n"), now + 3);
    assert_eq!(scan(), (used("first", 15.0), 5));

    // A longer file with other contents is not a continuation.
    let rewritten: Vec<_> = std::iter::once(json!({"m": "second"}))
        .chain((0..9).map(|_| request(1)))
        .collect();
    write(&path, &rewritten, now + 4);
    assert_eq!(scan(), (used("second", 9.0), 10));

    // A line completed after the file was measured is left whole for the next read.
    append(start, now + 5);
    let measured = std::fs::metadata(&path).unwrap();
    append(&format!("{end}\n"), now + 6);
    let mut reading = source("one", "Test", root.path(), false).source;
    reading.parser = || Box::new(CarriedModel(String::new()));
    let transcript = read_transcript(&path, &reading, &measured, None).unwrap();
    assert_eq!(transcript.records.len(), 9);
    assert!(transcript.resume.is_none());
}

#[tokio::test(start_paused = true)]
async fn parsed_transcripts_are_released_some_minutes_after_the_last_read() {
    let root = tempfile::tempdir().unwrap();
    let now = DAY_START + HOUR_MS;
    write(
        &root.path().join("a.jsonl"),
        &[record(DAY_START, "m", "s", 5, 0)],
        now,
    );
    let cache = TranscriptCache::default();
    let read = || {
        cache.used(&mut cache.0.lock().unwrap());
        read_week(vec![source("one", "Test", root.path(), false)], &cache, now)
    };
    let kept = || !cache.0.lock().unwrap().files.is_empty();
    let first = read();
    tokio::time::sleep(KEPT - Duration::from_secs(1)).await;
    read();
    tokio::time::sleep(KEPT - Duration::from_secs(1)).await;
    assert!(kept(), "a later read keeps it");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!kept());
    let again = read();
    assert_eq!(again.totals.tokens, first.totals.tokens);
    tokio::time::sleep(KEPT + Duration::from_secs(1)).await;
    assert!(!kept(), "and it is released again");
}

#[test]
fn files_last_written_before_the_period_are_not_read() {
    let root = tempfile::tempdir().unwrap();
    let now = DAY_START + HOUR_MS;
    write(
        &root.path().join("old.jsonl"),
        &[record(DAY_START, "m", "s", 5, 0)],
        DAY_START - 8 * 24 * HOUR_MS,
    );
    let cache = TranscriptCache::default();
    let history = read_week(vec![source("one", "Test", root.path(), false)], &cache, now);
    assert_eq!(history.totals.tokens.input_tokens, 0.0);
    assert_eq!(history.providers[0].sources[0].files, 0);
    assert!(cache.0.lock().unwrap().files.is_empty());
}

#[test]
fn usage_reports_missing_unreadable_and_partial_sources_separately() {
    let root = tempfile::tempdir().unwrap();
    let now = DAY_START + HOUR_MS;
    let present = root.path().join("present");
    write(
        &present.join("a.jsonl"),
        &[record(DAY_START, "m", "s", 5, 0)],
        now,
    );
    std::fs::write(present.join("b.jsonl"), "{\"t\": oops\n").unwrap();
    set_modified(&present.join("b.jsonl"), now);
    // A path that exists but cannot be listed, even for a privileged test user.
    let blocked = root.path().join("blocked");
    std::fs::write(&blocked, "").unwrap();
    let history = read_week(
        vec![
            source("one", "Present", &present, false),
            source("two", "Absent", &root.path().join("absent"), false),
            source("three", "Blocked", &blocked, false),
        ],
        &TranscriptCache::default(),
        now,
    );
    let state = |name: &str| {
        history
            .providers
            .iter()
            .find(|provider| provider.provider == name)
            .unwrap()
            .sources[0]
            .state
            .clone()
    };
    assert_eq!(state("Absent"), UsageSourceState::Missing);
    assert!(matches!(
        state("Blocked"),
        UsageSourceState::Unreadable { .. }
    ));
    assert_eq!(
        state("Present"),
        UsageSourceState::Partial {
            unreadable_files: 0,
            malformed_records: 1,
        }
    );
    assert_eq!(history.totals.tokens.input_tokens, 5.0);
}

#[test]
fn the_same_files_follow_a_moving_window_and_new_instance_list() {
    let root = tempfile::tempdir().unwrap();
    let cache = TranscriptCache::default();
    let end = DAY_START + HOUR_MS;
    write(
        &root.path().join("a.jsonl"),
        &[record(end, "m", "s", 11, 0)],
        end,
    );
    let scan = |name: &str, now| {
        read(
            vec![source(name, "Test", root.path(), false)],
            &cache,
            UsagePeriod::Past24Hours,
            now,
            &utc(),
        )
    };
    assert_eq!(scan("one", end).totals.tokens.input_tokens, 0.0);
    assert_eq!(scan("one", end + 60_000).totals.tokens.input_tokens, 11.0);
    let renamed = scan("two", end + 60_000);
    assert_eq!(renamed.providers[0].sources[0].provider_instances, ["two"]);
    assert_eq!(renamed.totals.tokens.input_tokens, 11.0);
}

#[tokio::test]
async fn usage_reads_do_not_contend_with_the_engine_for_the_store_writer() {
    use bytebite_code_contracts::{Command, Setting};
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        root.path().to_owned(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            root.path().join("unused"),
        )),
        root.path().join("store"),
    );
    let header = json!({
        "modelProvider":{"preview":"OpenCode"}, "modelId":{"preview":"local"},
        "settledAtMs": now() - 120_000.0,
        "progress":{"usage":{"source":"openCodePromptResult","scope":"mainAgent",
            "coverage":"complete","counts":{"inputTokens":40,"outputTokens":2}}}
    })
    .to_string();
    let session = engine
        .dispatch(Command::StartSession {
            command_id: "usage-session".into(),
            text: "usage".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    {
        let mut state = engine.0.lock_state().unwrap();
        let mut saved = state.sessions[&session].summary.clone();
        let mut unrelated = saved.clone();
        unrelated.id = "other".into();
        state.sessions.insert(
            unrelated.id.clone(),
            crate::session_state::SessionState::new(unrelated),
        );
        saved.provider = "OpenCode".into();
        let mut inactive = saved.clone();
        inactive.id = "inactive".into();
        inactive.last_activity_at_ms = now() - 48.0 * 3_600_000.0;
        state.sessions.insert(
            inactive.id.clone(),
            crate::session_state::SessionState::new(inactive),
        );
        saved.archive = Some(bytebite_code_contracts::SessionArchive {
            archived_at_ms: now(),
            reason: bytebite_code_contracts::ArchiveReason::Manual,
        });
        saved.id = "saved".into();
        state.sessions.insert(
            saved.id.clone(),
            crate::session_state::SessionState::new(saved),
        );
        let db = &state.store.as_ref().unwrap().connection;
        // Hold exclusive ownership between commits. A second reader would
        // contend with this same engine instead of yielding to its writes.
        db.execute_batch("PRAGMA locking_mode=EXCLUSIVE;").unwrap();
        db.execute(
            "WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<10001)
             INSERT INTO paging_turns(id,session_id,position,status,header)
             SELECT 'usage-'||i,'saved',i,'completed',?1 FROM ids",
            [&header],
        )
        .unwrap();
        // Neither an unrelated provider nor an inactive session should
        // require parsing any header, even a damaged one mentioning OpenCode.
        db.execute(
            "INSERT INTO paging_turns(id,session_id,position,status,header)
             VALUES ('unrelated','other',1,'completed','invalid OpenCode header'),
                    ('old','inactive',1,'completed','invalid OpenCode header')",
            [],
        )
        .unwrap();
    }
    let reader = engine.clone();
    let read = std::thread::spawn(move || {
        reader.read_usage_history(UsageHistoryQuery {
            period: UsagePeriod::Past24Hours,
        })
    });
    for i in 0..32 {
        let receipt = engine.dispatch(Command::SaveSetting {
            command_id: format!("save-{i}"),
            setting: Setting {
                key: "concurrent".into(),
                value: json!(i),
            },
        });
        assert!(receipt.accepted, "{receipt:?}");
    }
    let report = read.join().unwrap().unwrap();
    assert_eq!(report.totals.tokens.total_tokens, 10001. * 42.);
    assert!(engine.snapshot().storage.unwrap().error.is_none());
    engine.shutdown().await;
}

#[test]
fn several_large_requests_do_not_wrap_the_usage_report() {
    let mut tally = Tally::default();
    for _ in 0..2 {
        tally.add(
            &UsageTokens {
                input: u64::MAX,
                ..Default::default()
            },
            None,
        );
    }
    let totals = tally.totals();
    assert_eq!(totals.tokens.total_tokens, 2.0 * u64::MAX as f64);
    assert_eq!(totals.unpriced_tokens, totals.tokens.total_tokens);
}

#[tokio::test]
async fn warm_usage_history_reuses_prompt_reports_without_rescanning_turn_headers() {
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        root.path().to_owned(),
        Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
            root.path().join("unused"),
        )),
        root.path().join("store"),
    );
    let header = json!({
        "modelProvider":{"preview":"OpenCode"}, "modelId":{"preview":"local"},
        "settledAtMs": now() - 120_000.0,
        "progress":{"usage":{"source":"openCodePromptResult","scope":"mainAgent",
            "coverage":"complete","counts":{"inputTokens":40,"outputTokens":2}}}
    })
    .to_string();
    {
        let state = engine.0.lock_state().unwrap();
        state
            .store
            .as_ref()
            .unwrap()
            .connection
            .execute(
                "INSERT INTO paging_turns(id,session_id,position,status,header)
                 VALUES ('usage-1','saved',1,'completed',?1)",
                [&header],
            )
            .unwrap();
    }
    let prompt_scans = || {
        let state = engine.0.lock_state().unwrap();
        let cache = state.usage_history.clone();
        cache.0.lock().unwrap().prompt_scans
    };
    let query = || UsageHistoryQuery {
        period: UsagePeriod::Past7Days,
    };
    let first = engine.read_usage_history(query()).unwrap();
    assert_eq!(first.totals.tokens.total_tokens, 42.0);
    assert_eq!(prompt_scans(), 1);
    let second = engine.read_usage_history(query()).unwrap();
    assert_eq!(second.totals.tokens.total_tokens, 42.0);
    assert_eq!(
        prompt_scans(),
        1,
        "a warm report must not query and parse Antigravity/OpenCode headers again"
    );
    {
        let state = engine.0.lock_state().unwrap();
        state
            .store
            .as_ref()
            .unwrap()
            .connection
            .execute(
                "INSERT INTO paging_turns(id,session_id,position,status,header)
                 VALUES ('usage-2','saved-two',1,'completed',?1)",
                [&header],
            )
            .unwrap();
    }
    let third = engine.read_usage_history(query()).unwrap();
    assert_eq!(third.totals.tokens.total_tokens, 84.0);
    assert_eq!(
        prompt_scans(),
        2,
        "a changed history store must refresh prompt reports"
    );
    engine.shutdown().await;
}
