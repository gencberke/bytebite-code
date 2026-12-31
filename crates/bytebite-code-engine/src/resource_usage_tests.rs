//! RU1 and RU2 of the resource usage spec (GEN-44): attribution and baselines on
//! fixed readings, and the sampler on this machine's real processes.
use super::*;
use {
    async_trait::async_trait,
    bytebite_code_contracts::{Command, EngineEvent},
    bytebite_code_provider::{Provider, ProviderRuntime, RuntimeLaunch, protocol::ProviderEvent},
    tokio::sync::{broadcast, mpsc},
};

fn reading(pid: u32, coalition: u64, cpu_ns: u64, footprint: u64) -> ProcessReading {
    ProcessReading {
        pid,
        unique_id: pid as u64 * 1000,
        pid_version: 1,
        coalition,
        cpu_ns,
        footprint,
    }
}

fn session(id: &str) -> ResourceRowSession {
    ResourceRowSession {
        session_id: id.into(),
        title: format!("{id} title"),
    }
}

/// The app's coalition 1, a Claude Session's runtime in 10, a Codex runtime two
/// Sessions share in 20, and a provider check in 30.
fn plan() -> Plan {
    Plan {
        pace: None,
        app: AppProcesses::Coalition(1),
        coalitions: HashSet::from([1, 10, 20, 30]),
        rows: vec![
            RowPlan {
                provider_instance: "claude".into(),
                provider: "Claude".into(),
                shared: false,
                sessions: vec![session("a")],
                coalitions: vec![10],
            },
            RowPlan {
                provider_instance: "default".into(),
                provider: "Codex".into(),
                shared: true,
                sessions: vec![session("b"), session("c")],
                coalitions: vec![20],
            },
        ],
    }
}

fn pass(readings: Vec<ProcessReading>, unread: u32) -> std::io::Result<ProcessPass> {
    Ok(ProcessPass { readings, unread })
}

const MB: u64 = 1 << 20;
const SECOND: u64 = 1_000_000_000;

#[test]
fn each_process_counts_once_a_shared_runtime_is_one_row_and_a_check_counts_in_the_total() {
    let readings = vec![
        reading(100, 1, 0, 100 * MB),  // the app
        reading(200, 10, 0, 300 * MB), // Claude's runtime
        reading(201, 10, 0, 20 * MB),  // a command it started
        reading(300, 20, 0, 500 * MB), // the shared Codex runtime
        reading(400, 30, 0, 50 * MB),  // a provider check
    ];
    let sample = sample(
        &plan(),
        pass(readings, 0),
        &mut Baselines::default(),
        Instant::now(),
        1,
        1,
        0.0,
    );
    let total = sample.total.expect("a total");
    assert_eq!(total.memory_bytes, (970 * MB) as f64);
    let rows: Vec<_> = sample
        .rows
        .iter()
        .map(|row| (row.shared, row.sessions.len(), row.figures.memory_bytes))
        .collect();
    assert_eq!(
        rows,
        [(false, 1, (320 * MB) as f64), (true, 2, (500 * MB) as f64)],
        "the Session's row includes the command it started; the shared row names both"
    );
    let rows_sum: f64 = sample.rows.iter().map(|row| row.figures.memory_bytes).sum();
    assert!(rows_sum <= total.memory_bytes);
    assert!(sample.window_counted);
    assert_eq!(sample.coverage, ResourceCoverage::Complete);
}

#[test]
fn cpu_waits_for_a_second_reading_of_the_same_process_and_a_long_gap_starts_again() {
    let mut baselines = Baselines::default();
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    let take = |baselines: &mut Baselines, readings, seconds| {
        sample(
            &plan(),
            pass(readings, 0),
            baselines,
            at(seconds),
            1,
            1,
            0.0,
        )
    };

    let first = take(&mut baselines, vec![reading(200, 10, 0, MB)], 0);
    assert_eq!(
        first.total.as_ref().unwrap().cpu_percent,
        None,
        "never 0% for lack of a baseline"
    );
    assert_eq!(first.rows[0].figures.cpu_percent, None);
    assert_eq!(
        first.total.unwrap().memory_bytes,
        MB as f64,
        "memory at once"
    );

    // Half a second of CPU in one second, and a new child with no baseline yet.
    let second = take(
        &mut baselines,
        vec![
            reading(200, 10, SECOND / 2, MB),
            reading(201, 10, SECOND, MB),
        ],
        1,
    );
    assert_eq!(second.rows[0].figures.cpu_percent, Some(50.0));
    assert_eq!(
        second.rows[1].figures.cpu_percent, None,
        "a row with no process has no CPU"
    );

    // The PID is reused by another process: the old baseline gives it nothing.
    let mut reused = reading(200, 10, SECOND, MB);
    reused.unique_id = 7;
    let third = take(
        &mut baselines,
        vec![reused, reading(201, 10, 2 * SECOND, MB)],
        2,
    );
    assert_eq!(
        third.rows[0].figures.cpu_percent,
        Some(100.0),
        "only the child's second is measured"
    );

    // A gap over 30 s, as across sleep, is discarded; the next interval measures again.
    let after_sleep = take(&mut baselines, vec![reading(201, 10, 40 * SECOND, MB)], 40);
    assert_eq!(after_sleep.rows[0].figures.cpu_percent, None);
    let next = take(&mut baselines, vec![reading(201, 10, 41 * SECOND, MB)], 41);
    assert_eq!(next.rows[0].figures.cpu_percent, Some(100.0));
}

#[test]
fn unread_processes_make_it_partial_and_a_failed_pass_shows_no_figures() {
    let partial = sample(
        &plan(),
        pass(vec![reading(100, 1, 0, MB)], 2),
        &mut Baselines::default(),
        Instant::now(),
        1,
        1,
        0.0,
    );
    assert_eq!(partial.coverage, ResourceCoverage::Partial { unread: 2 });

    let failed = sample(
        &plan(),
        Err(std::io::Error::other("listing refused")),
        &mut Baselines::default(),
        Instant::now(),
        1,
        2,
        0.0,
    );
    assert_eq!(
        failed.total, None,
        "earlier figures are not shown as current"
    );
    assert!(failed.rows.is_empty());
    assert_eq!(
        failed.error.as_deref(),
        Some("The process list could not be read: listing refused")
    );

    let mut started_from_a_terminal = plan();
    started_from_a_terminal.app = AppProcesses::Process(100);
    let sample = sample(
        &started_from_a_terminal,
        pass(vec![], 0),
        &mut Baselines::default(),
        Instant::now(),
        1,
        1,
        0.0,
    );
    assert!(!sample.window_counted);
}

#[test]
fn sampling_paces_itself_by_power() {
    assert_eq!(interval(PowerState::Plugged), Duration::from_secs(1));
    assert_eq!(interval(PowerState::Battery), Duration::from_secs(5));
    assert_eq!(interval(PowerState::Constrained), Duration::from_secs(15));
}

/// A provider that is never asked to run: the sampler needs only the engine.
#[derive(Clone)]
struct Idle;

#[async_trait]
impl Provider for Idle {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    async fn open_runtime(
        &self,
        _: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        Err("not used".into())
    }
}

/// Samples every 200 ms, whatever the power source, so the cases do not wait on it.
fn pace(engine: &Engine) {
    engine.0.lock_state().unwrap().resource_usage.pace = Some(Duration::from_millis(200));
}

fn watch(engine: &Engine, watching: bool) {
    let receipt = engine.dispatch(Command::WatchResourceUsage {
        command_id: format!("watch-{watching}-{}", uuid::Uuid::new_v4()),
        watching,
    });
    assert!(receipt.accepted, "{receipt:?}");
}

/// The next sample within `limit`, or `None`.
async fn next_sample(
    events: &mut broadcast::Receiver<EngineEvent>,
    limit: Duration,
) -> Option<ResourceUsageSample> {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .ok()?
            .ok()?;
        if let EngineUpdate::ResourceUsageChanged { sample } = event.update {
            return Some(*sample);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_samples_unwatched_and_each_watch_starts_a_generation_without_cpu() {
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::new(workspace.path().into(), Arc::new(Idle));
    pace(&engine);
    let mut events = engine.subscribe().events;
    assert!(
        next_sample(&mut events, Duration::from_millis(600))
            .await
            .is_none(),
        "nothing samples before a watch"
    );

    watch(&engine, true);
    let first = next_sample(&mut events, Duration::from_secs(2))
        .await
        .expect("a sample at once");
    let total = first.total.clone().expect("this test's own process");
    assert!(total.memory_bytes > 0.0);
    assert_eq!(
        total.cpu_percent, None,
        "the first sample has memory and no CPU"
    );
    assert!(
        !first.window_counted,
        "a test is not an app launchd started"
    );
    assert_eq!(first.sequence, 1);
    let second = next_sample(&mut events, Duration::from_secs(2))
        .await
        .expect("a second sample");
    assert_eq!((second.generation, second.sequence), (first.generation, 2));
    assert!(
        second.total.unwrap().cpu_percent.is_some(),
        "the second has CPU"
    );

    watch(&engine, false);
    // A sample already read when the watch ended may still arrive; then nothing.
    let _ = next_sample(&mut events, Duration::from_millis(200)).await;
    assert!(
        next_sample(&mut events, Duration::from_millis(800))
            .await
            .is_none(),
        "nothing samples once unwatched"
    );

    watch(&engine, true);
    let again = next_sample(&mut events, Duration::from_secs(2))
        .await
        .unwrap();
    assert_eq!(
        (again.generation, again.sequence),
        (first.generation + 1, 1)
    );
    assert_eq!(
        again.total.unwrap().cpu_percent,
        None,
        "a new watch starts new baselines"
    );
    watch(&engine, false);
}

/// RU1 on real processes: a scripted Claude runtime in its own launchd coalition is its
/// Session's row while it lives, and has none once released.
// Starts scripted Claude through a POSIX shell script with mode bits and the Claude
// adapter, a macOS-only dev-dependency; Windows needs a native scripted peer (W3).
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_claude_sessions_runtime_is_its_row_until_it_is_released() {
    use bytebite_code_claude::ClaudeProvider;
    use bytebite_code_contracts::TurnStatus;
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    let root = tempfile::tempdir().unwrap();
    let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
    let peer = std::path::PathBuf::from(
        std::env::var_os("BYTEBITE_CODE_TEST_CLAUDE").expect("stage scripted Claude first"),
    );
    let executable = root.path().join("claude");
    fs::write(
        &executable,
        format!(
            "#!/bin/sh\nexport BYTEBITE_CODE_CLAUDE_CONTROL_DIR={}\nexport BYTEBITE_CODE_CLAUDE_SCENARIO=resume\nexec {} \"$@\"\n",
            quote(root.path()),
            quote(&peer),
        ),
    )
    .unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    let engine = Engine::new(
        root.path().into(),
        Arc::new(ClaudeProvider::new(executable)),
    );
    pace(&engine);
    engine.start_provider_checks();
    async fn until(step: &str, done: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(
                std::time::Instant::now() < deadline,
                "scripted Claude: {step}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    until("checked", || {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| !draft.checking && draft.selection.is_some())
    })
    .await;
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = receipt.session_id.expect("a Session");
    until("completed", || {
        engine.read_session_control(&session).is_ok_and(|control| {
            control
                .latest_turn
                .is_some_and(|turn| turn.status == TurnStatus::Completed)
        })
    })
    .await;

    let mut events = engine.subscribe().events;
    watch(&engine, true);
    let sample = next_sample(&mut events, Duration::from_secs(3))
        .await
        .unwrap();
    let row = sample
        .rows
        .iter()
        .find(|row| {
            row.sessions
                .first()
                .is_some_and(|s| s.session_id == session)
        })
        .unwrap_or_else(|| panic!("the quiet runtime still has its row: {sample:?}"));
    assert_eq!((row.provider.as_str(), row.shared), ("Claude", false));
    assert!(row.figures.memory_bytes > 0.0);
    assert!(row.figures.memory_bytes <= sample.total.unwrap().memory_bytes);

    // Release the quiet runtime as its idle expiry does.
    {
        let mut state = engine.0.lock_state().unwrap();
        engine.close_attachment(&mut state, &session);
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let sample = next_sample(&mut events, Duration::from_secs(3))
            .await
            .unwrap();
        if sample.rows.is_empty() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "a released runtime keeps a row: {sample:?}"
        );
    }
    watch(&engine, false);
}

/// Watching changes nothing durable. A receipt for it would be a synced
/// write each time a readout is shown or hidden, kept forever.
#[tokio::test]
async fn watching_a_readout_saves_no_receipt() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = folder.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let engine = Engine::open(workspace, Arc::new(Idle), folder.path().join("state"));
    let receipts = || {
        let state = engine.0.lock_state().unwrap();
        state
            .store
            .as_ref()
            .unwrap()
            .connection
            .query_row("SELECT count(*) FROM receipts", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
    };
    let before = receipts();
    for watching in [true, false] {
        watch(&engine, watching);
        let limits = engine.dispatch(Command::WatchUsageLimits {
            command_id: format!("limits-{watching}"),
            watching,
        });
        assert!(limits.accepted, "{limits:?}");
    }
    let opened = engine.dispatch(Command::OpenUsageLimits {
        command_id: "open".into(),
    });
    assert!(opened.accepted, "{opened:?}");
    assert_eq!(receipts(), before);
    engine.shutdown().await;
}
