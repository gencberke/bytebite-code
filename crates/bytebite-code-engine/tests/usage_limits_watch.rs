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
        if self.reads.fetch_add(1, SeqCst) == 0 && self.initially_unsupported {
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
                resets_at_ms: None,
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
        workspace.path().canonicalize().unwrap(),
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
