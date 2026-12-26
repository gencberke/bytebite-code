//! The five-minute usage-limits refresh runs only while the UI shows the
//! limits (GEN-229): an explicit refresh reads once, watching starts the
//! interval and unwatching stops it.
use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, ModelInfo, ProviderAvailability, UsageLimitsReport, UsageLimitsUnavailable,
    UsageWindow, UsageWindowKind,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{Provider, ProviderDescriptor, RuntimeRegistry};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
};
use tokio::time::{Duration, advance, sleep};

const INTERVAL: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Default)]
struct Peer {
    reads: Arc<AtomicU32>,
    initially_unsupported: bool,
    expired: bool,
    fail_second: bool,
}

#[async_trait]
impl Provider for Peer {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: Default::default(),
        }
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "codex".into(),
            version: "1.0.0".into(),
            compatibility: Default::default(),
            title_unavailable_reason: None,
            models: vec![ModelInfo {
                id: "test-model".into(),
                label: "Test model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
            }],
        })
    }

    fn reads_usage_limits(&self) -> bool {
        true
    }

    fn retries_unsupported_usage(&self) -> bool {
        self.initially_unsupported
    }

    async fn read_usage_limits(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<UsageLimitsReport, String> {
        let earlier = self.reads.fetch_add(1, SeqCst);
        if earlier == 1 && self.fail_second {
            return Err("Offline".to_owned());
        }
        if earlier == 0 && self.initially_unsupported {
            return Ok(UsageLimitsReport {
                plan: None,
                windows: vec![],
                unavailable: Some(UsageLimitsUnavailable::Unsupported),
            });
        }
        Ok(UsageLimitsReport {
            plan: Some("plus".into()),
            windows: vec![UsageWindow {
                id: "primary".into(),
                kind: UsageWindowKind::Session,
                scope: None,
                used_percent: 10.0,
                resets_at_ms: self.expired.then_some(1.0),
                window_duration_mins: Some(300),
            }],
            unavailable: None,
        })
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_, _, _| async move { Ok(()) },
            ),
        )
    }
}

/// Wait until `reads` reads have run and settled. Spins on the real clock: a
/// paused tokio timer would advance past the provider check's blocking work.
async fn settled(engine: &Engine, peer: &Peer, reads: u32, step: &str) {
    for _ in 0..5_000 {
        let limits = engine.subscribe().snapshot.usage_limits;
        if peer.reads.load(SeqCst) >= reads && limits.iter().all(|limits| !limits.reading) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        tokio::task::yield_now().await;
    }
    let snapshot = engine.subscribe().snapshot;
    assert_eq!(
        peer.reads.load(SeqCst),
        reads,
        "{step}: checks {:?}, limits {:?}",
        snapshot.provider_checks,
        snapshot.usage_limits
    );
}

async fn pass_intervals(count: u32) {
    for _ in 0..count {
        advance(INTERVAL).await;
        sleep(Duration::from_millis(50)).await;
    }
}

async fn watch(engine: &Engine, command_id: &str, watching: bool) {
    let receipt = engine.dispatch(Command::WatchUsageLimits {
        command_id: command_id.into(),
        watching,
    });
    assert!(receipt.accepted, "{:?}", receipt.error);
    // Let a started interval arm its timer before time moves.
    sleep(Duration::from_millis(1)).await;
}

#[tokio::test(start_paused = true)]
async fn the_refresh_interval_runs_only_while_the_limits_are_watched() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let peer = Peer::default();
    let engine = Engine::open(
        bytebite_code_contracts::path_spelling::canonical(workspace.path()).unwrap(),
        Arc::new(peer.clone()),
        store.path().into(),
    );
    engine.start_provider_checks();
    // The successful check reads once.
    settled(&engine, &peer, 1, "check").await;

    // An explicit refresh reads once more and starts no interval.
    let refresh = engine.dispatch(Command::RefreshUsageLimits {
        command_id: "refresh".into(),
        provider_instance: None,
    });
    assert!(refresh.accepted, "{:?}", refresh.error);
    settled(&engine, &peer, 2, "explicit refresh").await;
    pass_intervals(3).await;
    settled(&engine, &peer, 2, "no interval after refresh").await;

    // While something shows the limits, each interval reads again.
    watch(&engine, "open-popover", true).await;
    pass_intervals(1).await;
    settled(&engine, &peer, 3, "first watched interval").await;
    pass_intervals(1).await;
    settled(&engine, &peer, 4, "second watched interval").await;

    // Once nothing shows them, the interval stops.
    watch(&engine, "close-popover", false).await;
    pass_intervals(3).await;
    settled(&engine, &peer, 4, "after unwatching").await;

    // Watching again resumes it.
    watch(&engine, "open-usage-page", true).await;
    pass_intervals(1).await;
    settled(&engine, &peer, 5, "watching again").await;
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn only_a_requested_refresh_retries_an_unsupported_allowance() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let peer = Peer {
        initially_unsupported: true,
        ..Peer::default()
    };
    let engine = Engine::open(
        workspace.path().canonicalize().unwrap(),
        Arc::new(peer.clone()),
        store.path().into(),
    );
    engine.start_provider_checks();
    settled(&engine, &peer, 1, "check").await;
    assert!(
        engine
            .dispatch(Command::OpenUsageLimits {
                command_id: "first-view".into()
            })
            .accepted
    );
    settled(&engine, &peer, 1, "the recent unsupported result is shared").await;
    watch(&engine, "open", true).await;
    pass_intervals(2).await;
    assert!(!engine.subscribe().snapshot.usage_limits[0].reading);
    assert_eq!(peer.reads.load(SeqCst), 1);
    let refresh = engine.dispatch(Command::RefreshUsageLimits {
        command_id: "refresh".into(),
        provider_instance: None,
    });
    assert!(refresh.accepted);
    settled(&engine, &peer, 2, "explicit refresh").await;
    assert_eq!(
        engine.subscribe().snapshot.usage_limits[0].unavailable,
        None
    );
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_failed_refresh_keeps_the_previous_reading_and_reports_its_age_until_recovery() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let peer = Peer {
        fail_second: true,
        ..Peer::default()
    };
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(peer.clone()),
        store.path().into(),
    );
    engine.start_provider_checks();
    settled(&engine, &peer, 1, "initial").await;
    let old = engine.subscribe().snapshot.usage_limits.remove(0);
    watch(&engine, "open", true).await;
    pass_intervals(1).await;
    settled(&engine, &peer, 2, "offline").await;
    let last = engine.subscribe().snapshot.usage_limits.remove(0);
    assert_eq!(old.windows, last.windows);
    assert_eq!(old.checked_at_ms, last.checked_at_ms);
    assert!(matches!(
        last.unavailable,
        Some(UsageLimitsUnavailable::ReadFailed { .. })
    ));
    pass_intervals(1).await;
    settled(&engine, &peer, 3, "online").await;
    assert_eq!(
        engine.subscribe().snapshot.usage_limits[0].unavailable,
        None
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn history_counts_only_complete_local_prompt_reports_without_guessing_prices() {
    use bytebite_code_contracts::{UsageHistoryQuery, UsagePeriod};
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(Peer::default()),
        store.path().into(),
    );
    let db = rusqlite::Connection::open(store.path().join("history.sqlite3")).unwrap();
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        - 120_000;
    let insert = |id: i64, provider: &str, source: &str, coverage: &str, at: i64| {
        let header = serde_json::json!({
            "settledAtMs":at, "modelProvider":{"preview":provider}, "modelId":{"preview":"alias"},
            "resolvedModel":"claude-opus-5-5", "progress":{"usage":{
                "source":source, "scope":"mainAgent", "coverage":coverage,
                "counts":{"inputTokens":500,"outputTokens":if provider == "Antigravity" {120} else {70},"cachedInputTokens":400,
                    "cacheCreationInputTokens":30,"reasoningOutputTokens":50}
            }}
        });
        db.execute("INSERT INTO paging_turns(id,session_id,position,status,header) VALUES(?1,?2,?1,'completed',?3)",
                   rusqlite::params![id,provider,header.to_string()]).unwrap();
    };
    let read = || {
        engine
            .read_usage_history(UsageHistoryQuery {
                period: UsagePeriod::Past24Hours,
            })
            .unwrap()
    };
    assert_eq!(read().totals.tokens.total_tokens, 0.);
    insert(
        1,
        "Antigravity",
        "antigravityPromptResult",
        "complete",
        time,
    );
    insert(2, "Antigravity", "antigravityPromptResult", "partial", time);
    insert(3, "Codex", "codexThreadCounters", "complete", time);
    insert(4, "Claude", "claudeResult", "complete", time);
    insert(
        5,
        "OpenCode",
        "openCodePromptResult",
        "complete",
        time - 2 * 86_400_000,
    );
    assert_eq!(read().totals.tokens.total_tokens, 570.);
    insert(6, "OpenCode", "openCodePromptResult", "complete", time);
    insert(7, "OpenCode", "openCodePromptResult", "complete", time);
    let report = read();
    assert_eq!(report.providers.len(), 2);
    assert_eq!(report.providers[1].sessions, 1);
    assert_eq!(
        serde_json::to_value(&report.providers[0]).unwrap()["skippedPromptTurns"],
        1
    );
    assert!(serde_json::to_value(&report.providers[1]).unwrap()["skippedPromptTurns"].is_null());
    assert_eq!(report.totals.tokens.total_tokens, 1710.);
    assert_eq!(report.totals.tokens.input_tokens, 210.);
    assert_eq!(report.totals.unpriced_tokens, 1710.);
    assert!(
        report
            .models
            .iter()
            .all(|m| m.cost_usd.is_none() && m.model == "claude-opus-5-5")
    );
    assert_eq!(read().totals, report.totals);
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn automatic_opens_reuse_only_fresh_successes_and_manual_refresh_always_reads() {
    let root = tempfile::tempdir().unwrap();
    let peer = Peer {
        fail_second: true,
        ..Peer::default()
    };
    let registry =
        bytebite_code_engine::ProviderRegistry::new("default", Arc::new(peer.clone())).unwrap();
    let engine = Engine::open_with_managed_workspaces(
        root.path().canonicalize().unwrap(),
        registry,
        root.path().join("store"),
    );
    engine.start_provider_checks();
    settled(&engine, &peer, 1, "check").await;
    let open = |id: &str| {
        assert!(
            engine
                .dispatch(Command::OpenUsageLimits {
                    command_id: id.into()
                })
                .accepted
        );
    };
    open("status-bar");
    open("settings");
    settled(&engine, &peer, 1, "two views share the check").await;
    assert!(
        engine
            .dispatch(Command::RefreshUsageLimits {
                command_id: "manual".into(),
                provider_instance: None
            })
            .accepted
    );
    settled(&engine, &peer, 2, "manual still reads").await;
    open("recover");
    open("overlapping-view");
    settled(&engine, &peer, 3, "a failure cannot certify freshness").await;
    advance(Duration::from_secs(60)).await;
    open("expired");
    settled(&engine, &peer, 4, "freshness expired").await;
    engine.shutdown().await;
    let raw = std::fs::read_to_string(
        engine
            .provider_log_directory()
            .unwrap()
            .join("events.jsonl"),
    )
    .unwrap();
    let events: Vec<serde_json::Value> = raw
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let count = |op: &str, phase: &str| {
        events
            .iter()
            .filter(|row| {
                let event = &row["event"]["activity"];
                event["operation"] == op && event["phase"] == phase
            })
            .count()
    };
    assert_eq!(count("limitsOpen", "joined"), 1);
    assert_eq!(count("limitsOpen", "reused"), 2);
    assert_eq!(count("limitsOpen", "attempted"), 2);
    assert_eq!(count("limitsManual", "failed"), 1);
    assert!(
        events.iter().any(|row| {
            let r = &row["event"]["limitReading"];
            r["source"] == "check" && r["kind"] == "session" && r["usedPercentTenths"] == 100
        }),
        "limit readings should be persisted in diagnostics: {raw}"
    );
    assert!(!raw.contains("Offline") && !raw.contains("status-bar"));
}

#[tokio::test(start_paused = true)]
async fn a_window_already_reset_at_completion_cannot_certify_freshness() {
    let root = tempfile::tempdir().unwrap();
    let peer = Peer {
        expired: true,
        ..Peer::default()
    };
    let engine = Engine::open(
        root.path().canonicalize().unwrap(),
        Arc::new(peer.clone()),
        root.path().join("store"),
    );
    engine.start_provider_checks();
    settled(&engine, &peer, 1, "check").await;
    assert!(
        engine
            .dispatch(Command::OpenUsageLimits {
                command_id: "first-view".into()
            })
            .accepted
    );
    settled(&engine, &peer, 2, "a reset needs a new read").await;
    engine.shutdown().await;
}

#[derive(Clone, Copy, PartialEq)]
enum ReadOutcome {
    Updated,
    Identical,
    Unsupported,
}

#[tokio::test]
async fn streamed_values_keep_full_read_resets_and_model_scoped_windows() {
    race_read(ReadOutcome::Updated).await;
}

#[tokio::test]
async fn an_identical_merged_read_certifies_freshness() {
    race_read(ReadOutcome::Identical).await;
}

#[tokio::test]
async fn unsupported_during_a_turn_keeps_the_stream_and_untouched_windows() {
    race_read(ReadOutcome::Unsupported).await;
}

async fn race_read(outcome: ReadOutcome) {
    #[derive(Clone)]
    struct RacingPeer {
        outcome: ReadOutcome,
        dashboard_started: Arc<tokio::sync::Notify>,
        reads: Arc<AtomicU32>,
        second_started: Arc<tokio::sync::Notify>,
        release_second: Arc<tokio::sync::Notify>,
        release_turn: Arc<tokio::sync::Notify>,
        emit_stream: Arc<
            std::sync::Mutex<
                Option<
                    tokio::sync::mpsc::UnboundedSender<
                        bytebite_code_provider::protocol::ProviderEvent,
                    >,
                >,
            >,
        >,
    }

    #[async_trait]
    impl Provider for RacingPeer {
        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                name: "Claude".into(),
                requires_setup: true,
                runtime_mode: "test".into(),
                capabilities: bytebite_code_contracts::ProviderCapabilities {
                    dashboard_generation: Some(true),
                    ..Default::default()
                },
            }
        }
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(self.clone())
        }
        async fn inspect(
            &self,
            _: PathBuf,
            _: Option<Arc<dyn RuntimeRegistry>>,
        ) -> Result<ProviderAvailability, String> {
            Ok(ProviderAvailability {
                executable: "claude".into(),
                version: "2.1.358".into(),
                compatibility: Default::default(),
                title_unavailable_reason: None,
                models: vec![ModelInfo {
                    id: "sonnet".into(),
                    label: "Sonnet".into(),
                    efforts: vec!["medium".into()],
                    default_effort: "medium".into(),
                    is_default: true,
                }],
            })
        }
        fn reads_usage_limits(&self) -> bool {
            true
        }
        fn supports_dashboard(&self, _: &str) -> bool {
            true
        }
        async fn read_usage_limits(
            &self,
            _: PathBuf,
            _: Option<Arc<dyn RuntimeRegistry>>,
        ) -> Result<UsageLimitsReport, String> {
            let n = self.reads.fetch_add(1, SeqCst);
            if n > 0 {
                self.second_started.notify_one();
                self.release_second.notified().await;
                if self.outcome == ReadOutcome::Unsupported {
                    return Ok(UsageLimitsReport {
                        plan: None,
                        windows: vec![],
                        unavailable: Some(UsageLimitsUnavailable::Unsupported),
                    });
                }
            }
            let updated = n > 0 && self.outcome == ReadOutcome::Updated;
            Ok(UsageLimitsReport {
                plan: Some("max".into()),
                windows: vec![
                    UsageWindow {
                        id: "five_hour".into(),
                        kind: UsageWindowKind::Session,
                        scope: None,
                        used_percent: if updated { 32.0 } else { 30.0 },
                        resets_at_ms: updated.then_some(9_000_000_000_000.0),
                        window_duration_mins: Some(300),
                    },
                    UsageWindow {
                        id: "seven_day".into(),
                        kind: UsageWindowKind::Weekly,
                        scope: None,
                        used_percent: if updated { 17.0 } else { 15.0 },
                        resets_at_ms: Some(9_000_100_000_000.0),
                        window_duration_mins: Some(10080),
                    },
                    UsageWindow {
                        id: "seven_day_sonnet".into(),
                        kind: UsageWindowKind::Weekly,
                        scope: Some("Sonnet".into()),
                        used_percent: if updated { 73.0 } else { 45.0 },
                        resets_at_ms: Some(9_000_100_000_000.0),
                        window_duration_mins: Some(10080),
                    },
                ],
                unavailable: None,
            })
        }
        async fn open_runtime(
            &self,
            launch: bytebite_code_provider::RuntimeLaunch,
            events: &tokio::sync::mpsc::UnboundedSender<
                bytebite_code_provider::protocol::ProviderEvent,
            >,
        ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
            *self.emit_stream.lock().unwrap() = Some(events.clone());
            let release_turn = self.release_turn.clone();
            Ok(
                bytebite_code_provider_test_support::execution::scripted_runtime(
                    launch,
                    move |_, _, _| {
                        let release_turn = release_turn.clone();
                        async move {
                            release_turn.notified().await;
                            Ok(())
                        }
                    },
                ),
            )
        }
        async fn dashboard(
            &self,
            request: bytebite_code_provider::title::TitleRequest,
            _: Option<&str>,
        ) -> Result<(bytebite_code_contracts::DashboardReply, Option<String>), String> {
            if let Some(activity) = &request.activity {
                activity.record(bytebite_code_provider::diagnostics::Phase::Attempted);
            }
            if request.first_message.contains("WAIT_FOR_STOP") {
                self.dashboard_started.notify_one();
                return std::future::pending().await;
            }
            Ok((
                bytebite_code_contracts::DashboardReply {
                    answer: "ok".into(),
                    draft: String::new(),
                    recaps: vec![],
                    suggestions: vec![],
                    used_notes: vec![],
                },
                None,
            ))
        }
    }

    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().canonicalize().unwrap();
    let peer = RacingPeer {
        outcome,
        dashboard_started: Default::default(),
        reads: Arc::new(AtomicU32::new(0)),
        second_started: Arc::new(tokio::sync::Notify::new()),
        release_second: Arc::new(tokio::sync::Notify::new()),
        release_turn: Arc::new(tokio::sync::Notify::new()),
        emit_stream: Arc::new(std::sync::Mutex::new(None)),
    };
    let registry =
        bytebite_code_engine::ProviderRegistry::new("default", Arc::new(peer.clone())).unwrap();
    let engine =
        Engine::open_with_managed_workspaces(workspace.clone(), registry, workspace.join("store"));
    engine.start_provider_checks();
    for _ in 0..500 {
        if engine
            .subscribe()
            .snapshot
            .usage_limits
            .iter()
            .any(|l| !l.reading && l.windows.len() == 3)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // Start a session so we have an active event sender to inject a streamed partial update.
    assert!(
        engine
            .dispatch(Command::StartSession {
                command_id: "start".into(),
                text: "hi".into(),
                expected_draft_revision: None,
            })
            .accepted
    );
    for _ in 0..500 {
        if peer.emit_stream.lock().unwrap().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // Trigger full read #2 and hold it in flight while a partial stream update arrives.
    assert!(
        engine
            .dispatch(Command::RefreshUsageLimits {
                command_id: "manual-race".into(),
                provider_instance: None,
            })
            .accepted
    );
    peer.second_started.notified().await;
    peer.emit_stream
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .send(
            bytebite_code_provider::protocol::ProviderEvent::UsageLimitsUpdated {
                plan: None,
                windows: vec![UsageWindow {
                    id: "five_hour".into(),
                    kind: UsageWindowKind::Session,
                    scope: None,
                    used_percent: 33.0,
                    resets_at_ms: None,
                    window_duration_mins: Some(300),
                }],
            },
        )
        .unwrap();
    for _ in 0..500 {
        let five = engine
            .subscribe()
            .snapshot
            .usage_limits
            .into_iter()
            .flat_map(|l| l.windows)
            .find(|w| w.id == "five_hour");
        if five.is_some_and(|w| w.used_percent == 33.0) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let streamed = engine.subscribe().snapshot.usage_limits.remove(0);
    assert!(streamed.reading);
    assert!(streamed.windows.iter().any(|w| w.used_percent == 33.0));
    peer.release_second.notify_one();
    peer.release_turn.notify_one();
    for _ in 0..500 {
        if engine
            .subscribe()
            .snapshot
            .usage_limits
            .iter()
            .any(|l| !l.reading)
        {
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    let limits = engine.subscribe().snapshot.usage_limits;
    assert!(!limits[0].reading);
    if outcome == ReadOutcome::Unsupported {
        assert_eq!(limits[0].windows, streamed.windows);
        assert_eq!(limits[0].plan, streamed.plan);
        assert_eq!(limits[0].unavailable, streamed.unavailable);
        assert_eq!(limits[0].checked_at_ms, streamed.checked_at_ms);
        engine.shutdown().await;
        return;
    }
    if outcome == ReadOutcome::Identical {
        assert_eq!(limits[0].windows, streamed.windows);
        assert!(
            engine
                .dispatch(Command::OpenUsageLimits {
                    command_id: "reopen".into()
                })
                .accepted
        );
        assert!(!engine.subscribe().snapshot.usage_limits[0].reading);
        engine.shutdown().await;
        assert_eq!(peer.reads.load(SeqCst), 2);
        let raw = std::fs::read_to_string(
            engine
                .provider_log_directory()
                .unwrap()
                .join("events.jsonl"),
        )
        .unwrap();
        assert!(raw.lines().any(|line| {
            let record: serde_json::Value = serde_json::from_str(line).unwrap();
            let activity = &record["event"]["activity"];
            activity["operation"] == "limitsOpen" && activity["phase"] == "reused"
        }));
        return;
    }
    assert_eq!(
        limits[0]
            .windows
            .iter()
            .find(|w| w.id == "five_hour")
            .unwrap()
            .resets_at_ms,
        Some(9_000_000_000_000.0)
    );
    let by_id = |id: &str| {
        limits
            .iter()
            .flat_map(|l| &l.windows)
            .find(|w| w.id == id)
            .map(|w| w.used_percent)
    };
    assert_eq!(
        by_id("five_hour"),
        Some(33.0),
        "newer streamed five_hour must win"
    );
    assert_eq!(
        by_id("seven_day"),
        Some(17.0),
        "untouched seven_day from full read must apply"
    );
    assert_eq!(
        by_id("seven_day_sonnet"),
        Some(73.0),
        "untouched model_scoped Sonnet from full read must apply"
    );

    // Also verify Dashboard records content-free activity diagnostics.
    let query = |id: &str, secret: &str| bytebite_code_contracts::DashboardQuery {
        request_id: id.into(),
        previous_request_id: None,
        selection: bytebite_code_contracts::TitleModelSelection {
            provider_instance: "default".into(),
            model: "sonnet".into(),
            effort: Some("medium".into()),
        },
        input: serde_json::json!({"task":"recap","secret":secret}).to_string(),
    };
    let reply = engine
        .dashboard_request(query("dash-1", "SHOULD_NOT_LOG"))
        .await
        .unwrap();
    assert_eq!(reply.answer, "ok");
    let (stopped, ()) = tokio::join!(
        engine.dashboard_request(query("stop", "WAIT_FOR_STOP")),
        async {
            peer.dashboard_started.notified().await;
            engine.cancel_dashboard_request("stop").unwrap();
        }
    );
    assert_eq!(stopped.unwrap_err(), "Dashboard request stopped.");
    let (timeout, ()) = tokio::join!(
        engine.dashboard_request(query("timeout", "WAIT_FOR_STOP")),
        async {
            peer.dashboard_started.notified().await;
            tokio::time::pause();
            advance(Duration::from_secs(76)).await;
        }
    );
    tokio::time::resume();
    assert_eq!(timeout.unwrap_err(), "Dashboard request timed out.");

    engine.shutdown().await;
    let raw = std::fs::read_to_string(
        engine
            .provider_log_directory()
            .unwrap()
            .join("events.jsonl"),
    )
    .unwrap();
    let events: Vec<serde_json::Value> = raw
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(events.iter().any(|r| {
        r["event"]["limitReading"]["source"] == "stream"
            && r["event"]["limitReading"]["usedPercentTenths"] == 330
    }));
    assert!(events.iter().any(|r| {
        r["event"]["limitReading"]["source"] == "manual"
            && r["event"]["limitReading"]["scoped"] == true
            && r["event"]["limitReading"]["usedPercentTenths"] == 730
    }));
    let phases: Vec<_> = events
        .iter()
        .map(|r| &r["event"]["activity"])
        .filter(|a| a["operation"] == "dashboardRecap")
        .map(|a| a["phase"].as_str().unwrap())
        .collect();
    assert_eq!(
        phases,
        [
            "started",
            "attempted",
            "succeeded",
            "started",
            "attempted",
            "cancelled",
            "started",
            "attempted",
            "failed"
        ]
    );
    assert!(!raw.contains("SHOULD_NOT_LOG"));
}
