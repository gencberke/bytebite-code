//! Measurement builds record where time goes inside the engine (GEN-62).
//!
//! Without the `measure` feature the engine lock is the plain standard mutex and
//! nothing here is compiled. With it, every lock records wait (call to acquired)
//! and hold (acquired to release) per call site, every history commit records its
//! duration, and low-frequency events go to `$BYTEBITE_CODE_MEASURE_DIR/events.jsonl`.
//! No product behavior reads these numbers.

#[cfg(not(feature = "measure"))]
pub(crate) type EngineLock<T> = std::sync::Mutex<T>;

#[cfg(all(test, not(feature = "measure")))]
#[test]
fn ordinary_builds_lock_the_plain_standard_mutex() {
    use std::any::TypeId;
    assert_eq!(
        TypeId::of::<EngineLock<u8>>(),
        TypeId::of::<std::sync::Mutex<u8>>()
    );
}

#[cfg(feature = "measure")]
pub use crate::measurement_store::{StoreSpec, StoreSummary, generate_store};
#[cfg(feature = "measure")]
pub use recording::{
    Aggregates, DurationSummary, LockSummary, command_received, finish, record_event, take,
};
#[cfg(feature = "measure")]
pub(crate) use recording::{CommitTimer, EngineLock, TurnObserver, command_kind};

#[cfg(feature = "measure")]
mod recording {
    use bytebite_code_contracts::Command;
    use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
    use serde::Serialize;
    use std::{
        collections::{BTreeMap, HashMap},
        fs::OpenOptions,
        io::Write,
        mem::ManuallyDrop,
        ops::{Deref, DerefMut},
        panic::Location,
        path::PathBuf,
        sync::{
            LazyLock, LockResult, Mutex, MutexGuard, OnceLock, PoisonError,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    /// Samples kept per lock site and for commits; later samples still count
    /// toward `count` and `max` but are left out of percentiles and counted in
    /// `dropped`.
    const KEPT_SAMPLES: usize = 200_000;

    /// The engine state lock. Each `lock()` call site is identified by its
    /// source location, so existing call sites need no edits.
    pub(crate) struct EngineLock<T>(Mutex<T>);

    pub(crate) struct EngineGuard<'a, T> {
        guard: ManuallyDrop<MutexGuard<'a, T>>,
        site: &'static Location<'static>,
        wait: Duration,
        acquired: Instant,
    }

    impl<T> EngineLock<T> {
        pub(crate) fn new(value: T) -> Self {
            Self(Mutex::new(value))
        }

        pub(crate) fn is_poisoned(&self) -> bool {
            self.0.is_poisoned()
        }

        #[track_caller]
        pub(crate) fn lock(&self) -> LockResult<EngineGuard<'_, T>> {
            let site = Location::caller();
            let requested = Instant::now();
            let result = self.0.lock();
            let acquired = Instant::now();
            let wrap = |guard| EngineGuard {
                guard: ManuallyDrop::new(guard),
                site,
                wait: acquired - requested,
                acquired,
            };
            match result {
                Ok(guard) => Ok(wrap(guard)),
                Err(poisoned) => Err(PoisonError::new(wrap(poisoned.into_inner()))),
            }
        }

        /// Only a taken lock is recorded; a busy one is the caller's `None`
        /// with nothing waited or held.
        #[track_caller]
        pub(crate) fn try_lock(&self) -> Option<EngineGuard<'_, T>> {
            let site = Location::caller();
            let requested = Instant::now();
            let guard = self.0.try_lock().ok()?;
            let acquired = Instant::now();
            Some(EngineGuard {
                guard: ManuallyDrop::new(guard),
                site,
                wait: acquired - requested,
                acquired,
            })
        }
    }

    impl<T> Deref for EngineGuard<'_, T> {
        type Target = T;
        fn deref(&self) -> &T {
            &self.guard
        }
    }

    impl<T> DerefMut for EngineGuard<'_, T> {
        fn deref_mut(&mut self) -> &mut T {
            &mut self.guard
        }
    }

    impl<T> Drop for EngineGuard<'_, T> {
        fn drop(&mut self) {
            let hold = self.acquired.elapsed();
            // Release the engine lock before recording, so the bookkeeping is
            // neither part of the hold time nor done under the engine lock.
            // SAFETY: the guard is dropped exactly once, here.
            unsafe { ManuallyDrop::drop(&mut self.guard) };
            recorder().lock(self.site, self.wait, hold);
        }
    }

    /// Times one history commit from creation to drop.
    pub(crate) struct CommitTimer(Instant);

    impl CommitTimer {
        pub(crate) fn start() -> Self {
            Self(Instant::now())
        }
    }

    impl Drop for CommitTimer {
        fn drop(&mut self) {
            let elapsed = self.0.elapsed();
            recorder().commit(elapsed);
        }
    }

    #[derive(Default)]
    struct Samples {
        count: u64,
        max: u64,
        kept: Vec<u64>,
    }

    impl Samples {
        fn add(&mut self, value: Duration, dropped: &mut u64) {
            let nanos = u64::try_from(value.as_nanos()).unwrap_or(u64::MAX);
            self.count += 1;
            self.max = self.max.max(nanos);
            if self.kept.len() < KEPT_SAMPLES {
                self.kept.push(nanos);
            } else {
                *dropped += 1;
            }
        }
    }

    #[derive(Default)]
    struct Site {
        wait: Samples,
        hold: Samples,
    }

    #[derive(Default)]
    struct Recorder {
        sites: HashMap<&'static Location<'static>, Site>,
        commits: Samples,
        dropped: u64,
    }

    struct Shared(Mutex<Recorder>);

    impl Shared {
        fn guard(&self) -> MutexGuard<'_, Recorder> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }
        fn lock(&self, site: &'static Location<'static>, wait: Duration, hold: Duration) {
            let mut recorder = self.guard();
            let recorder = &mut *recorder;
            let entry = recorder.sites.entry(site).or_default();
            // Wait and hold are recorded together, so one drop counter covers both.
            let mut ignored = 0;
            entry.wait.add(wait, &mut ignored);
            entry.hold.add(hold, &mut recorder.dropped);
        }
        fn commit(&self, elapsed: Duration) {
            let mut recorder = self.guard();
            let recorder = &mut *recorder;
            recorder.commits.add(elapsed, &mut recorder.dropped);
        }
    }

    fn recorder() -> &'static Shared {
        static RECORDER: LazyLock<Shared> =
            LazyLock::new(|| Shared(Mutex::new(Recorder::default())));
        &RECORDER
    }

    /// Percentiles in microseconds over the kept samples; `count` and `max`
    /// cover every observation.
    #[derive(Clone, Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct LockSummary {
        pub count: u64,
        pub wait_p50_us: f64,
        pub wait_p99_us: f64,
        pub wait_max_us: f64,
        pub hold_p50_us: f64,
        pub hold_p99_us: f64,
        pub hold_max_us: f64,
    }

    #[derive(Clone, Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct DurationSummary {
        pub count: u64,
        pub p50_us: f64,
        pub p99_us: f64,
        pub max_us: f64,
    }

    /// Everything recorded since the previous `take`.
    #[derive(Clone, Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Aggregates {
        /// Keyed by `file:line` of the `lock()` call.
        pub lock: BTreeMap<String, LockSummary>,
        pub lock_all: LockSummary,
        pub commit: DurationSummary,
        pub dropped: u64,
    }

    fn micros(nanos: u64) -> f64 {
        nanos as f64 / 1000.0
    }

    /// Nearest-rank percentile of sorted samples.
    fn percentile(sorted: &[u64], fraction: f64) -> f64 {
        if sorted.is_empty() {
            return 0.0;
        }
        let rank = (fraction * sorted.len() as f64).ceil() as usize;
        micros(sorted[rank.clamp(1, sorted.len()) - 1])
    }

    fn lock_summary(
        count: u64,
        mut wait: Vec<u64>,
        mut hold: Vec<u64>,
        maxima: (u64, u64),
    ) -> LockSummary {
        wait.sort_unstable();
        hold.sort_unstable();
        LockSummary {
            count,
            wait_p50_us: percentile(&wait, 0.50),
            wait_p99_us: percentile(&wait, 0.99),
            wait_max_us: micros(maxima.0),
            hold_p50_us: percentile(&hold, 0.50),
            hold_p99_us: percentile(&hold, 0.99),
            hold_max_us: micros(maxima.1),
        }
    }

    /// Return and reset the lock and commit aggregates.
    pub fn take() -> Aggregates {
        let recorder = std::mem::take(&mut *recorder().guard());
        let mut by_line: BTreeMap<String, Site> = BTreeMap::new();
        for (site, samples) in recorder.sites {
            let merged = by_line
                .entry(format!("{}:{}", site.file(), site.line()))
                .or_default();
            for (into, from) in [
                (&mut merged.wait, samples.wait),
                (&mut merged.hold, samples.hold),
            ] {
                into.count += from.count;
                into.max = into.max.max(from.max);
                into.kept.extend(from.kept);
            }
        }
        let mut all = Site::default();
        let mut lock = BTreeMap::new();
        for (key, site) in by_line {
            all.wait.count += site.wait.count;
            all.wait.max = all.wait.max.max(site.wait.max);
            all.hold.max = all.hold.max.max(site.hold.max);
            all.wait.kept.extend_from_slice(&site.wait.kept);
            all.hold.kept.extend_from_slice(&site.hold.kept);
            lock.insert(
                key,
                lock_summary(
                    site.wait.count,
                    site.wait.kept,
                    site.hold.kept,
                    (site.wait.max, site.hold.max),
                ),
            );
        }
        let mut commits = recorder.commits.kept;
        commits.sort_unstable();
        Aggregates {
            lock,
            lock_all: lock_summary(
                all.wait.count,
                all.wait.kept,
                all.hold.kept,
                (all.wait.max, all.hold.max),
            ),
            commit: DurationSummary {
                count: recorder.commits.count,
                p50_us: percentile(&commits, 0.50),
                p99_us: percentile(&commits, 0.99),
                max_us: micros(recorder.commits.max),
            },
            dropped: recorder.dropped,
        }
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct EventLine {
        at: f64,
        event: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        command_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<serde_json::Value>,
    }

    enum Message {
        Event(EventLine),
        Flush(mpsc::Sender<()>),
    }

    fn directory() -> Option<PathBuf> {
        std::env::var_os("BYTEBITE_CODE_MEASURE_DIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    }

    /// Events are serialized and written on their own thread, never by the
    /// caller, which may hold the engine lock.
    fn writer() -> Option<&'static mpsc::Sender<Message>> {
        static WRITER: OnceLock<Option<mpsc::Sender<Message>>> = OnceLock::new();
        WRITER
            .get_or_init(|| {
                let directory = directory()?;
                std::fs::create_dir_all(&directory).ok()?;
                let mut file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(directory.join("events.jsonl"))
                    .ok()?;
                let (sender, receiver) = mpsc::channel();
                std::thread::Builder::new()
                    .name("bytebite-code-measure".into())
                    .spawn(move || {
                        for message in receiver {
                            match message {
                                Message::Event(line) => {
                                    if let Ok(mut bytes) = serde_json::to_vec(&line) {
                                        bytes.push(b'\n');
                                        // One write per line keeps lines whole beside
                                        // other appenders (the Codex adapter).
                                        let _ = file.write_all(&bytes);
                                    }
                                }
                                Message::Flush(done) => {
                                    let _ = file.flush();
                                    let _ = done.send(());
                                }
                            }
                        }
                    })
                    .ok()?;
                Some(sender)
            })
            .as_ref()
    }

    fn epoch_ms() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
            .unwrap_or_default()
    }

    /// Append one event line, stamped now in milliseconds since the UNIX epoch.
    /// Does nothing unless `BYTEBITE_CODE_MEASURE_DIR` is set.
    pub fn record_event(
        event: &'static str,
        command_id: Option<&str>,
        session_id: Option<&str>,
        turn_id: Option<&str>,
        detail: Option<serde_json::Value>,
    ) {
        let at = epoch_ms();
        if let Some(writer) = writer() {
            let _ = writer.send(Message::Event(EventLine {
                at,
                event,
                command_id: command_id.map(str::to_owned),
                session_id: session_id.map(str::to_owned),
                turn_id: turn_id.map(str::to_owned),
                detail,
            }));
        }
    }

    pub(crate) fn command_kind(command: &Command) -> String {
        serde_json::to_value(command)
            .ok()
            .and_then(|value| value.get("kind")?.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// The host's dispatch entry for a command.
    pub fn command_received(command: &Command) {
        record_event(
            "command.received",
            Some(command.id()),
            None,
            None,
            Some(serde_json::json!({ "kind": command_kind(command) })),
        );
    }

    /// Write the aggregates since the last `take` to `aggregates.json` and wait
    /// for queued events to reach the file.
    pub fn finish() {
        let Some(directory) = directory() else {
            return;
        };
        if let Some(writer) = writer() {
            let (done, wait) = mpsc::channel();
            if writer.send(Message::Flush(done)).is_ok() {
                let _ = wait.recv_timeout(Duration::from_secs(2));
            }
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&take()) {
            let _ = std::fs::create_dir_all(&directory);
            let _ = std::fs::write(directory.join("aggregates.json"), bytes);
        }
    }

    /// Watches one Turn's provider events in the order they are ingested.
    pub(crate) struct TurnObserver<'a> {
        session_id: &'a str,
        turn_id: &'a str,
        output_seen: AtomicBool,
    }

    impl<'a> TurnObserver<'a> {
        pub(crate) fn new(
            session_id: &'a str,
            turn_id: &'a str,
            workspace: &std::path::Path,
        ) -> Self {
            record_event(
                "send.provider.started",
                None,
                Some(session_id),
                Some(turn_id),
                Some(serde_json::json!({ "workspace": workspace })),
            );
            Self {
                session_id,
                turn_id,
                output_seen: AtomicBool::new(false),
            }
        }

        fn emit(&self, event: &'static str, detail: serde_json::Value) {
            record_event(
                event,
                None,
                Some(self.session_id),
                Some(self.turn_id),
                Some(detail),
            );
        }

        pub(crate) fn observe(&self, event: &ProviderEvent) {
            let output = match event {
                ProviderEvent::Text { .. } => Some("text"),
                ProviderEvent::TextCompleted { .. } => Some("textCompleted"),
                ProviderEvent::ItemDelta { .. } => Some("itemDelta"),
                ProviderEvent::OutputDelta { .. } => Some("outputDelta"),
                ProviderEvent::ItemUpdated { .. } => Some("itemUpdated"),
                ProviderEvent::Approval { .. } => Some("approval"),
                ProviderEvent::Question { .. } => Some("question"),
                _ => None,
            };
            if let Some(kind) = output
                && !self.output_seen.swap(true, Ordering::Relaxed)
            {
                self.emit(
                    "send.provider.firstOutput",
                    serde_json::json!({ "providerEvent": kind }),
                );
            }
            match event {
                ProviderEvent::Terminal { outcome } => {
                    let outcome = match outcome {
                        Outcome::Completed => "completed",
                        Outcome::Interrupted => "interrupted",
                        Outcome::Failed { .. } => "failed",
                    };
                    if outcome == "interrupted" {
                        self.emit("turn.stop.providerConfirmed", serde_json::json!({}));
                    }
                    self.emit("turn.terminal", serde_json::json!({ "outcome": outcome }));
                }
                ProviderEvent::ResponseSubmitted { reference } => self.emit(
                    "request.answer.submitted",
                    serde_json::json!({ "reference": reference }),
                ),
                ProviderEvent::RequestResolved { reference } => self.emit(
                    "request.answer.providerConfirmed",
                    serde_json::json!({ "reference": reference }),
                ),
                _ => {}
            }
        }
    }
}
