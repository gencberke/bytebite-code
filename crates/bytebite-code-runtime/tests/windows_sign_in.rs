//! Sign-in on Windows, where no shell joins the CLI's two output streams: the
//! owned job writes the CLI's stderr into its stdout pipe. Real processes from
//! the runtime's fixture; every one starts without a window.
#![cfg(windows)]

use bytebite_code_provider::RuntimeRegistry;
use bytebite_code_runtime::{ProcessPolicy, running_process, sign_in};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::oneshot, time::timeout};

/// The bound on every sign-in that is meant to end by itself, and on waiting
/// for a process to be gone.
const LIMIT: Duration = Duration::from_secs(20);
const VARIABLE: &str = "BYTEBITE_CODE_TEST_SIGN_IN_HOME";

fn fixture() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_bytebite-code-owned-process-fixture"))
}

/// The lines `sign_in` reported, as the callback saw them.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);
impl Lines {
    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
    fn pid(&self, name: &str) -> u32 {
        self.all()
            .iter()
            .find_map(|line| line.strip_prefix(name)?.trim().parse().ok())
            .unwrap_or_else(|| panic!("no {name} line in {:?}", self.all()))
    }
}

/// Keeps which records were stored and which removed.
#[derive(Default)]
struct Records {
    stored: Mutex<Vec<String>>,
    removed: Mutex<Vec<String>>,
}
impl RuntimeRegistry for Records {
    fn store(&self, id: &str, _: &str) -> Result<(), String> {
        self.stored.lock().unwrap().push(id.into());
        Ok(())
    }
    fn remove(&self, id: &str) -> Result<(), String> {
        self.removed.lock().unwrap().push(id.into());
        Ok(())
    }
}

/// Wait until no process runs as `pid`, up to `LIMIT`.
async fn gone(pid: u32) -> bool {
    let deadline = Instant::now() + LIMIT;
    while running_process(pid).is_some() {
        if Instant::now() > deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    true
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lines_on_stdout_and_stderr_both_arrive_in_order_without_line_ends() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("sign in home");
    std::fs::create_dir(&home).unwrap();
    let home = home.canonicalize().unwrap();
    let home = Path::new(home.to_str().unwrap().strip_prefix(r"\\?\").unwrap()).to_path_buf();
    let lines = Lines::default();
    let seen = lines.clone();
    let (_cancel, cancelled) = oneshot::channel();
    let result = timeout(
        LIMIT,
        sign_in(
            fixture(),
            &["streams", VARIABLE],
            None,
            Some((VARIABLE, &home)),
            ProcessPolicy::default(),
            LIMIT,
            cancelled,
            move |line| seen.0.lock().unwrap().push(line.into()),
        ),
    )
    .await
    .expect("the sign-in ends by itself");
    assert_eq!(result, Ok(()));
    // The directory variable reaches the CLI, which runs in that directory;
    // the stderr line arrives between the two stdout lines, as written.
    assert_eq!(
        lines.all(),
        [
            format!("out {}", home.display()),
            format!("err {}", home.display()),
            "done".to_string(),
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_sign_in_reports_its_last_line_even_from_stderr() {
    let (_cancel, cancelled) = oneshot::channel();
    let result = timeout(
        LIMIT,
        sign_in(
            fixture(),
            &["fail", "Not signed in: the browser was closed"],
            None,
            None,
            ProcessPolicy::default(),
            LIMIT,
            cancelled,
            |_| {},
        ),
    )
    .await
    .expect("the sign-in ends by itself");
    assert_eq!(result, Err("Not signed in: the browser was closed".into()));
    let (_cancel, cancelled) = oneshot::channel();
    let result = sign_in(
        fixture(),
        &["exit", "3", "first\r\nlast words"],
        None,
        None,
        ProcessPolicy::default(),
        LIMIT,
        cancelled,
        |_| {},
    )
    .await;
    assert_eq!(result, Err("last words".into()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancelled_sign_in_ends_its_whole_job_and_removes_its_record() {
    let records = Arc::new(Records::default());
    let lines = Lines::default();
    let seen = lines.clone();
    let (cancel, cancelled) = oneshot::channel();
    let mut cancel = Some(cancel);
    let result = timeout(
        LIMIT,
        sign_in(
            fixture(),
            &["browser"],
            Some(records.clone()),
            None,
            ProcessPolicy::default(),
            // Longer than the test waits: only the cancel can end it.
            Duration::from_secs(600),
            cancelled,
            move |line| {
                seen.0.lock().unwrap().push(line.into());
                // The address is the last thing it prints before waiting.
                if line.contains("https://")
                    && let Some(cancel) = cancel.take()
                {
                    let _ = cancel.send(());
                }
            },
        ),
    )
    .await
    .expect("the cancel ends the sign-in");
    assert_eq!(result, Err("Sign-in cancelled.".into()));
    assert!(
        lines
            .all()
            .contains(&"visit: https://example.test/sign-in".to_string())
    );
    assert!(gone(lines.pid("root ")).await, "the CLI still runs");
    assert!(
        gone(lines.pid("grandchild ")).await,
        "what it started still runs"
    );
    let stored = records.stored.lock().unwrap().clone();
    assert_eq!(stored.len(), 1);
    assert_eq!(*records.removed.lock().unwrap(), stored);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_in_past_its_limit_ends_its_whole_job() {
    let lines = Lines::default();
    let seen = lines.clone();
    let (_cancel, cancelled) = oneshot::channel();
    let result = timeout(
        LIMIT,
        sign_in(
            fixture(),
            &["browser"],
            None,
            None,
            ProcessPolicy::default(),
            Duration::from_secs(2),
            cancelled,
            move |line| seen.0.lock().unwrap().push(line.into()),
        ),
    )
    .await
    .expect("the limit ends the sign-in");
    assert_eq!(result, Err("The sign-in timed out. Try again.".into()));
    assert!(gone(lines.pid("root ")).await, "the CLI still runs");
    assert!(
        gone(lines.pid("grandchild ")).await,
        "what it started still runs"
    );
}
