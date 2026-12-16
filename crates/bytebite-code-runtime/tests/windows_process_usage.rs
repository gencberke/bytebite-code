//! Platform seam 2 on Windows: CPU time and memory of the processes of the
//! jobs this process owns, read on real processes. Every process here starts
//! without a window.
#![cfg(windows)]

use bytebite_code_provider::RuntimeRegistry;
use bytebite_code_runtime::{
    Job,
    process_usage::{
        AppProcesses, ProcessReading, app_processes, power_state, read_owned, recorded_coalition,
    },
    running_process,
};
use std::{
    collections::HashSet,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    time::timeout,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// The bound on every wait for a process, a line or a reading.
const LIMIT: Duration = Duration::from_secs(10);

fn fixture() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_bytebite-code-owned-process-fixture"))
}

/// Now, in the units of a process's creation time: 100 ns since 1601.
fn now_ticks() -> u64 {
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    UNIX_EPOCH_TICKS + (since.as_nanos() / 100) as u64
}

fn reading_of(readings: &[ProcessReading], pid: u32) -> Option<ProcessReading> {
    readings.iter().copied().find(|reading| reading.pid == pid)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_processes_of_an_owned_job_are_read_and_nothing_else() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (mut job, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["busy"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    let said = timeout(LIMIT, lines.next_line()).await.unwrap().unwrap();
    assert_eq!(said.as_deref(), Some("busy"));
    let coalition = job.root.coalition;
    // The engine learns the coalition from the stored record.
    let token = records.0.lock().unwrap().clone().expect("the record");
    assert_eq!(recorded_coalition(&token), Some(coalition));
    let owned = HashSet::from([coalition]);
    // A process of this user outside every owned job.
    let foreign = Foreign(
        Command::new(fixture())
            .arg("park")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );

    let first = read_owned(&owned, None).unwrap();
    assert_eq!(first.unread, 0, "{first:?}");
    // The provider and the console host Windows gives a process started
    // without a window, both members of the job; nothing else.
    let members: HashSet<u32> = job.members().unwrap().iter().map(|m| m.pid).collect();
    let read: HashSet<u32> = first.readings.iter().map(|r| r.pid).collect();
    assert_eq!(read, members, "{first:?}");
    assert!(first.readings.iter().all(|r| r.coalition == coalition));
    let reading = reading_of(&first.readings, job.root.pid).expect("the provider is read");
    assert_eq!(reading.unique_id, job.root.unique_id);
    assert_eq!(reading.coalition, coalition);
    assert_eq!(reading.pid_version, 0);
    assert!(reading.footprint > 0, "{reading:?}");
    assert!(reading.footprint < 1 << 30, "{reading:?}");
    assert!(reading_of(&first.readings, foreign.0.id()).is_none());

    // A busy process's CPU time grows with the time it runs, and never
    // faster: one busy thread, with room for the clock's coarser steps. The
    // lower bound ties the reading to wall time: half a second of CPU within
    // `BUSY_LIMIT`, a fortieth of what one busy thread spends then. That
    // leaves the busy child room to be starved by other work (it inherits
    // this process's priority, idle under the checks' load), and still fails
    // a reading a hundred times too low, which would need 50 seconds.
    const BUSY_LIMIT: Duration = Duration::from_secs(20);
    let deadline = Instant::now() + BUSY_LIMIT;
    let later = loop {
        let pass = read_owned(&owned, None).unwrap();
        let later = reading_of(&pass.readings, job.root.pid).expect("still read");
        if later.cpu_ns >= reading.cpu_ns + 500_000_000 {
            break later;
        }
        assert!(
            Instant::now() < deadline,
            "{} ns of CPU in {BUSY_LIMIT:?} of a busy loop",
            later.cpu_ns - reading.cpu_ns
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let lifetime_ns = (now_ticks() - later.unique_id) * 100;
    assert!(
        later.cpu_ns <= lifetime_ns + 100_000_000,
        "{} ns of CPU in {lifetime_ns} ns",
        later.cpu_ns
    );

    // A coalition this process owns no job for reads as nothing.
    let unknown = read_owned(&HashSet::from([coalition ^ 1]), None).unwrap();
    assert!(
        unknown.readings.is_empty() && unknown.unread == 0,
        "{unknown:?}"
    );

    // Once the job has ended, it reads as nothing.
    drop(input);
    job.cleanup_async().await.unwrap();
    let ended = read_owned(&owned, None).unwrap();
    assert!(ended.readings.is_empty() && ended.unread == 0, "{ended:?}");
    drop(foreign);
}

/// Keeps the last record stored.
#[derive(Default)]
struct Records(Mutex<Option<String>>);
impl RuntimeRegistry for Records {
    fn store(&self, _: &str, token: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(token.into());
        Ok(())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// A process outside every job, ended when the test ends either way.
struct Foreign(std::process::Child);
impl Drop for Foreign {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_app_is_read_as_its_own_process_outside_every_job() {
    let own = std::process::id();
    assert_eq!(app_processes(), AppProcesses::Process(own));
    let pass = read_owned(&HashSet::new(), Some(own)).unwrap();
    assert_eq!(pass.unread, 0);
    let [reading] = pass.readings[..] else {
        panic!("one reading: {pass:?}")
    };
    assert_eq!(reading.pid, own);
    assert_eq!(
        reading.unique_id,
        running_process(own).unwrap().unique_id,
        "named by its creation time"
    );
    assert_eq!(reading.coalition, 0, "no job's id");
    // Its CPU time can still read 0: Windows counts it in clock ticks.
    assert!(reading.footprint > 0, "{reading:?}");
    // The power state is read without failing; its value is the machine's.
    let _ = power_state();
}
