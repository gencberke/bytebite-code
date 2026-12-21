//! Platform seam 1 on Windows: owned provider processes in a Job Object,
//! checked on real processes. Every process here starts without a window.
#![cfg(windows)]

use bytebite_code_provider::RuntimeRegistry;
use bytebite_code_runtime::{ExitGrace, Identity, Job, ProcessPolicy, SignalOutcome};
use std::{
    collections::HashMap,
    io::BufRead,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    time::timeout,
};
use windows_sys::Win32::{
    Foundation::{FILETIME, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    Security::{
        ACL, ACL_REVISION, DACL_SECURITY_INFORMATION, InitializeAcl, InitializeSecurityDescriptor,
        SECURITY_DESCRIPTOR, SetKernelObjectSecurity, SetSecurityDescriptorDacl,
    },
    Storage::FileSystem::WRITE_DAC,
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        },
        Threading::{
            CREATE_NO_WINDOW, GetExitCodeProcess, GetProcessTimes, OpenProcess, OpenThread,
            PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            QueryFullProcessImageNameW, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME,
            WaitForSingleObject,
        },
    },
};

/// The bound on every wait for a process or a line.
const LIMIT: Duration = Duration::from_secs(10);
/// How long the gate test holds a start. A running fixture writes its marker
/// within milliseconds, so a provider that ran before authorization is seen.
const HOLD: Duration = Duration::from_secs(1);
/// The exit code a terminated job member gets.
const TERMINATED: u32 = 1;

fn fixture() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_bytebite-code-owned-process-fixture"))
}

fn no_window(command: &mut Command) -> &mut Command {
    command.creation_flags(CREATE_NO_WINDOW)
}

/// A process watched by handle, so its PID cannot be reused while watched.
struct Watched {
    handle: OwnedHandle,
    created: u64,
}
impl Watched {
    /// The running process `pid`, if it was created at `created` when given.
    fn open(pid: u32, created: Option<u64>) -> Option<Self> {
        // SAFETY: plain call; a null result is checked.
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if raw.is_null() {
            return None;
        }
        // SAFETY: a non-null result is a new handle that nothing else owns.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut created_at = FILETIME::default();
        let (mut ended, mut kernel, mut user) = (created_at, created_at, created_at);
        // SAFETY: `handle` is live with query access; each pointer is a FILETIME.
        let read = unsafe {
            GetProcessTimes(
                handle.as_raw_handle(),
                &mut created_at,
                &mut ended,
                &mut kernel,
                &mut user,
            )
        };
        assert_ne!(read, 0, "creation time of {pid}");
        let watched = Self {
            created: (u64::from(created_at.dwHighDateTime) << 32)
                | u64::from(created_at.dwLowDateTime),
            handle,
        };
        (!watched.exited_within(Duration::ZERO) && created.is_none_or(|c| c == watched.created))
            .then_some(watched)
    }
    fn exited_within(&self, limit: Duration) -> bool {
        // SAFETY: `handle` is live with the synchronize right.
        let waited =
            unsafe { WaitForSingleObject(self.handle.as_raw_handle(), limit.as_millis() as u32) };
        waited == WAIT_OBJECT_0
    }
    fn exit_code(&self) -> u32 {
        let mut code = 0;
        // SAFETY: `handle` is live with query access; `code` is a valid place.
        assert_ne!(
            unsafe { GetExitCodeProcess(self.handle.as_raw_handle(), &mut code) },
            0
        );
        code
    }
}

/// The suspend count of each thread of the process `pid`, read without
/// changing it: each thread is suspended once more and resumed again, and
/// both calls report the count it had before.
fn suspend_counts(pid: u32) -> Vec<u32> {
    // SAFETY: plain call; the result is checked.
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    assert_ne!(raw, INVALID_HANDLE_VALUE, "a thread snapshot");
    // SAFETY: a valid result is a new handle that nothing else owns.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut counts = vec![];
    // SAFETY: `snapshot` is live; `entry` is a sized THREADENTRY32.
    let mut listed = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
    while listed {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: plain call; a null result is checked.
            let raw = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            assert!(!raw.is_null(), "open thread {}", entry.th32ThreadID);
            // SAFETY: a non-null result is a new handle that nothing else owns.
            let thread = unsafe { OwnedHandle::from_raw_handle(raw) };
            // SAFETY: `thread` is live with the suspend-resume right; the
            // resume undoes the suspend just made.
            let before = unsafe { SuspendThread(thread.as_raw_handle()) };
            assert_ne!(before, u32::MAX, "suspend thread {}", entry.th32ThreadID);
            // SAFETY: as above.
            unsafe { ResumeThread(thread.as_raw_handle()) };
            counts.push(before);
        }
        // SAFETY: as for `Thread32First`.
        listed = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
    }
    counts
}

fn running(identity: &Identity) -> bool {
    Watched::open(identity.pid, Some(identity.unique_id)).is_some()
}

fn root_of(token: &str) -> Identity {
    let record: serde_json::Value = serde_json::from_str(token).unwrap();
    serde_json::from_value(record["root"].clone()).unwrap()
}

fn job_of(token: &str) -> String {
    let record: serde_json::Value = serde_json::from_str(token).unwrap();
    record["job"].as_str().unwrap().to_owned()
}

/// A registry that keeps records in memory; it may fail one removal.
#[derive(Default)]
struct Records {
    stored: Mutex<HashMap<String, String>>,
    fail_next_removal: Mutex<bool>,
}
impl Records {
    fn token(&self) -> String {
        let stored = self.stored.lock().unwrap();
        assert_eq!(stored.len(), 1, "one record");
        stored.values().next().unwrap().clone()
    }
    fn is_empty(&self) -> bool {
        self.stored.lock().unwrap().is_empty()
    }
}
impl RuntimeRegistry for Records {
    fn store(&self, id: &str, token: &str) -> Result<(), String> {
        self.stored.lock().unwrap().insert(id.into(), token.into());
        Ok(())
    }
    fn remove(&self, id: &str) -> Result<(), String> {
        if std::mem::take(&mut *self.fail_next_removal.lock().unwrap()) {
            return Err("fixture removal failure".into());
        }
        self.stored.lock().unwrap().remove(id);
        Ok(())
    }
    fn authorize_start(&self, start: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        assert_eq!(
            self.stored.lock().unwrap().len(),
            1,
            "recorded before its start"
        );
        start()
    }
}

/// Holds each start for `HOLD` and records whether the provider ran meanwhile.
struct Gate {
    records: Records,
    marker: PathBuf,
    refuse: bool,
    /// The recorded root, open while it was held, whether it wrote its
    /// marker, and its threads' suspend counts at the end of the hold.
    held: Mutex<Option<(Watched, bool, Vec<u32>)>>,
}
impl RuntimeRegistry for Gate {
    fn store(&self, id: &str, token: &str) -> Result<(), String> {
        self.records.store(id, token)
    }
    fn remove(&self, id: &str) -> Result<(), String> {
        self.records.remove(id)
    }
    fn authorize_start(&self, start: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        let root = root_of(&self.records.token());
        let process = Watched::open(root.pid, Some(root.unique_id))
            .expect("the recorded process exists before its start");
        let deadline = Instant::now() + HOLD;
        let mut ran = false;
        while Instant::now() < deadline && !ran {
            ran = self.marker.exists();
            std::thread::sleep(Duration::from_millis(10));
        }
        // Unlike the marker, this does not depend on how fast the provider
        // starts: a held provider is one thread, still suspended once.
        let counts = suspend_counts(root.pid);
        *self.held.lock().unwrap() = Some((process, ran, counts));
        if self.refuse {
            Err("fixture refused the start".into())
        } else {
            start()
        }
    }
}

/// Fails to store, keeping the record it was given.
#[derive(Default)]
struct FailingStore(Mutex<Option<String>>);
impl RuntimeRegistry for FailingStore {
    fn store(&self, _: &str, token: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(token.into());
        Err("fixture store failure".into())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn refusal(
    result: Result<
        (
            Job,
            bytebite_code_runtime::Input,
            bytebite_code_runtime::Output,
        ),
        String,
    >,
) -> String {
    match result {
        Err(error) => error,
        Ok(_) => panic!("the launch was not refused"),
    }
}

/// Ends a process started outside any job when the test ends.
struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn line(
    lines: &mut tokio::io::Lines<BufReader<bytebite_code_runtime::Output>>,
) -> Option<String> {
    timeout(LIMIT, lines.next_line())
        .await
        .expect("a line within the limit")
        .unwrap()
}

fn grace(after_input_closed: Duration) -> ProcessPolicy {
    ProcessPolicy {
        withheld_environment: None,
        exit_grace: Some(ExitGrace {
            after_input_closed,
            after_terminate: Duration::from_secs(30),
        }),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_line_round_trips_and_closing_input_ends_the_provider() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (mut job, mut input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["echo"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    input.write_all(b"hello \"quoted\" line\n").await.unwrap();
    assert_eq!(
        line(&mut lines).await.as_deref(),
        Some("echo:hello \"quoted\" line")
    );
    let root = Watched::open(job.root.pid, Some(job.root.unique_id)).expect("the root runs");
    input.shutdown().await.unwrap();
    assert_eq!(
        line(&mut lines).await,
        None,
        "the provider saw its input end"
    );
    assert!(root.exited_within(LIMIT));
    assert_eq!(root.exit_code(), 0, "it ended by itself");
    assert!(job.root_exited());
    job.cleanup_async().await.unwrap();
    assert!(records.is_empty(), "the record goes with confirmed cleanup");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_and_a_probe_run_as_owned_jobs() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let reply = bytebite_code_runtime::request(
        fixture(),
        workspace.path(),
        &["echo"],
        records.clone(),
        None,
        ProcessPolicy::default(),
        "one\ntwo\n",
        1024,
    )
    .await
    .unwrap();
    assert_eq!(reply, b"echo:one\necho:two\n");
    assert!(records.is_empty());
    assert_eq!(
        probe_exit(workspace.path(), "0").await,
        (true, b"fixture 1.2.3".to_vec())
    );
    assert_eq!(
        probe_exit(workspace.path(), "3").await,
        (false, b"fixture 1.2.3".to_vec())
    );
}

/// What a probe of the fixture exiting with `code` reports.
async fn probe_exit(workspace: &Path, code: &str) -> (bool, Vec<u8>) {
    let arguments = ["exit", code, "fixture 1.2.3"];
    bytebite_code_runtime::probe(
        fixture(),
        workspace,
        &arguments,
        None,
        None,
        |_| "probe failed".into(),
        |output| Ok((output.success, output.bytes)),
    )
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_record_is_committed_before_the_provider_runs() {
    let workspace = tempfile::tempdir().unwrap();
    let marker = workspace.path().join("ran");
    let gate = Arc::new(Gate {
        records: Records::default(),
        marker: marker.clone(),
        refuse: false,
        held: Mutex::new(None),
    });
    let (mut job, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["echo", marker.to_str().unwrap()],
        Some(gate.clone()),
        None,
    )
    .await
    .unwrap();
    let (held, ran, suspended) = gate
        .held
        .lock()
        .unwrap()
        .take()
        .expect("the start was held");
    assert_eq!(suspended, [1], "the provider was not held suspended");
    assert!(!ran, "the provider ran before its start was authorized");
    assert_eq!(held.created, job.root.unique_id);
    // Released, it runs.
    let deadline = Instant::now() + LIMIT;
    while !marker.exists() {
        assert!(Instant::now() < deadline, "the provider never ran");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop((input, output));
    job.cleanup_async().await.unwrap();
    assert!(gate.records.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_start_or_a_failed_record_leaves_no_process() {
    let workspace = tempfile::tempdir().unwrap();
    let marker = workspace.path().join("ran");
    let gate = Arc::new(Gate {
        records: Records::default(),
        marker: marker.clone(),
        refuse: true,
        held: Mutex::new(None),
    });
    let arguments = ["echo", marker.to_str().unwrap()];
    let refused = refusal(
        Job::spawn(
            fixture(),
            workspace.path(),
            &arguments,
            Some(gate.clone()),
            None,
        )
        .await,
    );
    assert_eq!(refused, "fixture refused the start");
    let (held, ran, suspended) = gate
        .held
        .lock()
        .unwrap()
        .take()
        .expect("the start was held");
    assert_eq!(
        suspended,
        [1],
        "the refused provider was not held suspended"
    );
    assert!(!ran);
    assert!(
        held.exited_within(Duration::ZERO),
        "gone when the launch returned"
    );
    assert_eq!(held.exit_code(), TERMINATED);
    assert!(!marker.exists());
    assert!(gate.records.is_empty(), "its record was removed");

    let failing = Arc::new(FailingStore::default());
    let failed = refusal(
        Job::spawn(
            fixture(),
            workspace.path(),
            &arguments,
            Some(failing.clone()),
            None,
        )
        .await,
    );
    assert_eq!(failed, "fixture store failure");
    let root = root_of(failing.0.lock().unwrap().as_deref().unwrap());
    assert_ne!(root.unique_id, 0);
    assert!(!running(&root), "gone when the launch returned");
    assert!(!marker.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grandchild_is_a_member_and_ends_with_cleanup() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (mut job, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["tree"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    let pid: u32 = line(&mut lines)
        .await
        .and_then(|line| line.strip_prefix("grandchild ")?.parse().ok())
        .expect("the grandchild's pid");
    let grandchild = Watched::open(pid, None).expect("the grandchild runs");
    let root = Watched::open(job.root.pid, Some(job.root.unique_id)).expect("the root runs");
    let members = job.members().unwrap();
    assert!(
        members
            .iter()
            .any(|m| m.pid == job.root.pid && m.unique_id == job.root.unique_id)
    );
    assert!(
        members
            .iter()
            .any(|m| m.pid == pid && m.unique_id == grandchild.created)
    );
    assert!(
        members
            .iter()
            .all(|m| m.coalition == job.root.coalition && m.pid_version == 0)
    );
    // The coalition names the job, not its root's creation time.
    assert_ne!(job.root.coalition, job.root.unique_id);
    assert_ne!(job.root.coalition, 0);
    // The root exits once its input ends; the grandchild it leaves is still owned.
    drop(input);
    assert!(root.exited_within(LIMIT));
    assert!(job.root_exited());
    assert!(!grandchild.exited_within(Duration::ZERO));
    assert!(job.members().unwrap().iter().any(|m| m.pid == pid));
    job.cleanup_async().await.unwrap();
    assert!(
        grandchild.exited_within(Duration::ZERO),
        "ended before cleanup returned"
    );
    assert_eq!(grandchild.exit_code(), TERMINATED);
    assert!(records.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cleanup_after_the_provider_already_exited() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (mut job, input, mut output) = Job::spawn_probe(
        fixture(),
        workspace.path(),
        &["exit", "0", "done"],
        Some(records.clone()),
        None,
        ProcessPolicy::default(),
    )
    .await
    .unwrap();
    drop(input);
    let mut bytes = Vec::new();
    timeout(LIMIT, output.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bytes, b"done");
    let status = job.version_status().unwrap();
    assert!(status.success && status.error.is_none());
    assert!(job.root_exited());
    job.cleanup_async().await.unwrap();
    assert!(records.is_empty());
    job.cleanup_async().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_provider_that_ignores_its_closed_input_is_ended_after_its_grace() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let after_input_closed = Duration::from_millis(400);
    let (mut job, input, output) = Job::spawn_with_policy(
        fixture(),
        workspace.path(),
        &["stubborn"],
        Some(records.clone()),
        None,
        grace(after_input_closed),
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    assert_eq!(line(&mut lines).await.as_deref(), Some("ready"));
    let root = Watched::open(job.root.pid, Some(job.root.unique_id)).unwrap();
    drop(input);
    let started = Instant::now();
    job.cleanup_async().await.unwrap();
    let took = started.elapsed();
    assert!(
        took >= after_input_closed,
        "ended before its grace: {took:?}"
    );
    // No request to end exists on Windows, so `after_terminate` is not waited.
    assert!(took < Duration::from_secs(10), "took {took:?}");
    assert!(root.exited_within(Duration::ZERO));
    assert_eq!(root.exit_code(), TERMINATED);
    assert!(records.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_provider_that_ends_with_its_input_is_not_terminated() {
    let workspace = tempfile::tempdir().unwrap();
    let (mut job, input, output) = Job::spawn_with_policy(
        fixture(),
        workspace.path(),
        &["echo"],
        None,
        None,
        grace(LIMIT),
    )
    .await
    .unwrap();
    let root = Watched::open(job.root.pid, Some(job.root.unique_id)).unwrap();
    drop(input);
    let started = Instant::now();
    job.cleanup_async().await.unwrap();
    assert!(started.elapsed() < LIMIT);
    assert_eq!(root.exit_code(), 0, "it ended by itself within its grace");
    drop(output);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_record_removal_is_reported_and_the_record_kept() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (mut job, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["stubborn"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    assert_eq!(line(&mut lines).await.as_deref(), Some("ready"));
    let root = job.root.clone();
    *records.fail_next_removal.lock().unwrap() = true;
    assert_eq!(
        job.cleanup_async().await,
        Err("fixture removal failure".into())
    );
    assert!(
        !running(&root),
        "the work ended even though its record stays"
    );
    assert!(
        !records.is_empty(),
        "the record stays until removal succeeds"
    );
    job.cleanup_async().await.unwrap();
    assert!(records.is_empty());
    drop(input);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reaping_a_record_ends_a_job_that_is_still_alive() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (mut job, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["tree"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    let pid: u32 = line(&mut lines)
        .await
        .and_then(|line| line.strip_prefix("grandchild ")?.parse().ok())
        .unwrap();
    let grandchild = Watched::open(pid, None).unwrap();
    let root = Watched::open(job.root.pid, Some(job.root.unique_id)).unwrap();
    let mut observed = vec![];
    let mut coalitions = vec![];
    Job::reap_with_observer(&records.token(), &mut |identity, signal, outcome| {
        observed.push((identity.pid, signal, outcome));
        coalitions.push(identity.coalition);
    })
    .unwrap();
    assert!(
        coalitions.iter().all(|c| *c == job.root.coalition),
        "reaping finds the job's coalition again from its record"
    );
    assert!(root.exited_within(Duration::ZERO) && grandchild.exited_within(Duration::ZERO));
    for ended in [job.root.pid, pid] {
        assert!(
            observed.contains(&(ended, 9, SignalOutcome::Sent)),
            "{observed:?}"
        );
    }
    job.cleanup_async().await.unwrap();
    drop(input);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reaping_never_touches_a_process_outside_the_recorded_job() {
    let workspace = tempfile::tempdir().unwrap();
    let unrelated = ChildGuard(
        no_window(&mut Command::new(fixture()))
            .arg("park")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let stranger = Watched::open(unrelated.0.id(), None).unwrap();
    // A job of ours that exists, and the name of one that no longer does.
    let records = Arc::new(Records::default());
    let (mut live, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["echo"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let live_name = job_of(&records.token());
    let ended = Arc::new(Records::default());
    let (mut gone, gone_input, gone_output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["echo"],
        Some(ended.clone()),
        None,
    )
    .await
    .unwrap();
    let gone_name = job_of(&ended.token());
    drop((gone_input, gone_output));
    gone.cleanup_async().await.unwrap();
    let record = |job: &str, unique_id: u64| {
        serde_json::json!({"job": job, "root": {
            "pid": unrelated.0.id(), "unique_id": unique_id, "pid_version": 0, "coalition": unique_id
        }})
        .to_string()
    };
    // The stranger's PID with another creation time, or with its own: its
    // job does not exist, so nothing is ended.
    Job::reap(&record(&gone_name, stranger.created + 1)).unwrap();
    Job::reap(&record(&gone_name, stranger.created)).unwrap();
    // A record that names a live job of ours with a root not in it is not
    // that job's record: refused, and nothing is ended.
    assert_eq!(
        Job::reap(&record(&live_name, stranger.created)),
        Err("Invalid owned runtime identity".into())
    );
    assert!(!stranger.exited_within(Duration::ZERO));
    assert!(running(&live.root));
    drop((input, output));
    live.cleanup_async().await.unwrap();
}

#[test]
fn records_that_cannot_be_read_are_refused_without_touching_anything() {
    for (token, refusal) in [
        ("not a record", "Invalid owned runtime record"),
        (
            r#"{"boot_session":"b","directory":"C:\\d","target":"gui/501/dev.bytebite.code.runtime.x","root":null}"#,
            "Invalid owned runtime record",
        ),
        (
            r#"{"job":"Global\\Other","root":null}"#,
            "Invalid owned runtime identity",
        ),
        (
            r#"{"job":"Local\\ByteBiteCode.Runtime.1.2.zz","root":null}"#,
            "Invalid owned runtime identity",
        ),
    ] {
        let error = Job::reap(token).unwrap_err();
        assert!(error.starts_with(refusal), "{token}: {error}");
    }
}

/// Killing the process that owns a job, as a crash of the app would, ends
/// the provider and its grandchild; startup recovery then finds nothing.
#[test]
fn nothing_outlives_the_process_that_owns_the_job() {
    let workspace = tempfile::tempdir().unwrap();
    let mut owner = ChildGuard(
        no_window(&mut Command::new(fixture()))
            .arg("own")
            .current_dir(workspace.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let stdout = owner.0.stdout.take().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let next = || receiver.recv_timeout(LIMIT).expect("the owner reports");
    let token = next()
        .strip_prefix("record ")
        .expect("the record")
        .to_owned();
    let root_line = next();
    let mut root = root_line
        .strip_prefix("root ")
        .expect("the root")
        .split(' ');
    let (pid, created): (u32, u64) = (
        root.next().unwrap().parse().unwrap(),
        root.next().unwrap().parse().unwrap(),
    );
    let grandchild: u32 = next()
        .strip_prefix("grandchild ")
        .and_then(|pid| pid.parse().ok())
        .expect("the grandchild");
    let root = Watched::open(pid, Some(created)).expect("the provider runs");
    let grandchild = Watched::open(grandchild, None).expect("the grandchild runs");
    owner.0.kill().unwrap();
    owner.0.wait().unwrap();
    assert!(root.exited_within(LIMIT), "the provider outlived its owner");
    assert!(
        grandchild.exited_within(LIMIT),
        "the grandchild outlived its owner"
    );
    Job::reap(&token).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_job_ends_its_processes() {
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (job, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["tree"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    let pid: u32 = line(&mut lines)
        .await
        .and_then(|line| line.strip_prefix("grandchild ")?.parse().ok())
        .unwrap();
    let grandchild = Watched::open(pid, None).unwrap();
    let root = Watched::open(job.root.pid, Some(job.root.unique_id)).unwrap();
    drop(job);
    assert!(root.exited_within(Duration::ZERO) && grandchild.exited_within(Duration::ZERO));
    assert!(records.is_empty());
    drop(input);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn arguments_and_environment_reach_the_provider_as_given() {
    let workspace = tempfile::tempdir().unwrap();
    let given = [
        "plain",
        "two words",
        "quote\"inside",
        "trailing\\",
        "back\\\\\"slash",
        "",
        "tab\there",
        "ünïcode",
    ];
    let read = |job: Job, mut output: bytebite_code_runtime::Output| async move {
        let mut job = job;
        let mut bytes = Vec::new();
        timeout(LIMIT, output.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        job.cleanup_async().await.unwrap();
        String::from_utf8(bytes).unwrap()
    };
    let arguments: Vec<&str> = std::iter::once("args").chain(given).collect();
    let (job, _, output) = Job::spawn_probe(
        fixture(),
        workspace.path(),
        &arguments,
        None,
        None,
        ProcessPolicy::default(),
    )
    .await
    .unwrap();
    let received: Vec<String> = serde_json::from_str(&read(job, output).await).unwrap();
    assert_eq!(received, given);

    // A value replaces an inherited variable whatever the case of its name.
    let (job, input, output) = Job::spawn_with_environment(
        fixture(),
        workspace.path(),
        &["env", "PATH"],
        None,
        None,
        &[("path", "C:\\custom bin")],
    )
    .await
    .unwrap();
    drop(input);
    let found: Vec<(String, String)> = serde_json::from_str(&read(job, output).await).unwrap();
    assert_eq!(found, [("path".to_owned(), "C:\\custom bin".to_owned())]);

    // A withheld variable is left out whatever the case of its name: the
    // policy is asked in upper case about `windir`, which Windows sets in
    // lower case.
    assert!(
        std::env::vars_os().any(|(name, _)| name == "windir"),
        "the test needs the inherited variable `windir`"
    );
    let (job, _, output) = Job::spawn_probe(
        fixture(),
        workspace.path(),
        &["env", "windir"],
        None,
        None,
        ProcessPolicy {
            withheld_environment: Some(|name| name == "WINDIR"),
            exit_grace: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(read(job, output).await, "[]");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scripts_relative_paths_and_unusable_values_are_refused_before_launch() {
    let workspace = tempfile::tempdir().unwrap();
    let marker = workspace.path().join("ran");
    let script = workspace.path().join("provider.CMD");
    std::fs::write(&script, format!("@echo ran > \"{}\"\r\n", marker.display())).unwrap();
    let refused = refusal(Job::spawn(&script, workspace.path(), &[], None, None).await);
    assert!(refused.contains("batch script"), "{refused}");
    let refused =
        refusal(Job::spawn(Path::new("fixture.exe"), workspace.path(), &[], None, None).await);
    assert!(refused.contains("not a full path"), "{refused}");
    let home = workspace.path().canonicalize().unwrap();
    let refused = refusal(
        Job::spawn_with_environment(
            fixture(),
            workspace.path(),
            &["echo", marker.to_str().unwrap()],
            None,
            Some(("CLAUDE_CONFIG_DIR", home.as_path())),
            &[("claude_config_dir", "C:\\elsewhere")],
        )
        .await,
    );
    assert!(
        refused.starts_with("Provider launch environment"),
        "{refused}"
    );
    assert!(!marker.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_last_stderr_line_explains_a_failure() {
    let workspace = tempfile::tempdir().unwrap();
    let (mut job, input, mut output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["fail", "Error: fixture failed"],
        None,
        None,
    )
    .await
    .unwrap();
    drop(input);
    timeout(LIMIT, output.read_to_end(&mut Vec::new()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        job.failure_detail().await.as_deref(),
        Some("Error: fixture failed")
    );
    job.cleanup_async().await.unwrap();
}

/// Whether `path` is spelled in the verbatim form (`\\?\C:\…`).
fn verbatim(path: &str) -> bool {
    path.starts_with(r"\\?\")
}

/// The engine hands in canonical, verbatim paths; the provider gets the
/// plain spelling of the same folders as its working folder and its home.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_provider_gets_plain_paths_for_canonical_folders() {
    let folder = tempfile::tempdir().unwrap();
    let canonical = folder.path().canonicalize().unwrap();
    assert!(verbatim(&canonical.to_string_lossy()));
    let home = Some(("BYTEBITE_TEST_HOME", canonical.as_path()));
    let read = |job: Job, mut output: bytebite_code_runtime::Output| async move {
        let mut job = job;
        let mut bytes = Vec::new();
        timeout(LIMIT, output.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        job.cleanup_async().await.unwrap();
        String::from_utf8(bytes).unwrap()
    };
    let probe = |arguments: &'static [&'static str]| {
        Job::spawn_probe(
            fixture(),
            &canonical,
            arguments,
            None,
            home,
            ProcessPolicy::default(),
        )
    };
    let (job, _, output) = probe(&["cwd"]).await.unwrap();
    let working = read(job, output).await;
    assert!(!verbatim(&working), "working folder {working}");
    assert_eq!(Path::new(&working).canonicalize().unwrap(), canonical);

    let (job, _, output) = probe(&["env", "BYTEBITE_TEST_HOME"]).await.unwrap();
    let found: Vec<(String, String)> = serde_json::from_str(&read(job, output).await).unwrap();
    let [(_, home)] = &found[..] else {
        panic!("one home variable: {found:?}")
    };
    assert!(!verbatim(home), "home {home}");
    assert_eq!(Path::new(home).canonicalize().unwrap(), canonical);

    // The plain spelling of the same folder is accepted as well.
    let plain = PathBuf::from(&working);
    let (job, _, output) = Job::spawn_probe(
        fixture(),
        &plain,
        &["env", "BYTEBITE_TEST_HOME"],
        None,
        Some(("BYTEBITE_TEST_HOME", plain.as_path())),
        ProcessPolicy::default(),
    )
    .await
    .unwrap();
    let found: Vec<(String, String)> = serde_json::from_str(&read(job, output).await).unwrap();
    assert_eq!(found, [("BYTEBITE_TEST_HOME".to_owned(), working)]);
}

/// Elevated runners can bypass the empty DACL. Drop that privilege in
/// this test executable so the access-denied branch is actually exercised.
fn disable_debug_privilege() {
    use windows_sys::Win32::{
        Security::{
            AdjustTokenPrivileges, LookupPrivilegeValueW, SE_DEBUG_NAME, TOKEN_ADJUST_PRIVILEGES,
            TOKEN_PRIVILEGES,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    let mut privileges = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        ..Default::default()
    };
    let mut raw = std::ptr::null_mut();
    // SAFETY: the buffers live through each call. The token is a new owned
    // handle on success. Zero attributes disable only the named privilege.
    unsafe {
        assert_ne!(
            LookupPrivilegeValueW(
                std::ptr::null(),
                SE_DEBUG_NAME,
                &mut privileges.Privileges[0].Luid
            ),
            0
        );
        assert_ne!(
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut raw),
            0
        );
        let token = OwnedHandle::from_raw_handle(raw);
        assert_ne!(
            AdjustTokenPrivileges(
                token.as_raw_handle(),
                0,
                &privileges,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut()
            ),
            0
        );
    }
}

/// Take every access right away from the running process `pid`, as a
/// sandboxed child that locks itself down does; handles opened before keep
/// theirs.
fn seal(pid: u32) {
    // SAFETY: plain call; a null result is checked.
    let raw = unsafe { OpenProcess(WRITE_DAC, 0, pid) };
    assert!(!raw.is_null(), "open {pid} to seal it");
    // SAFETY: a non-null result is a new handle that nothing else owns.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut acl = ACL::default();
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let pointer = (&mut descriptor as *mut SECURITY_DESCRIPTOR).cast();
    // SAFETY: `acl` and `descriptor` are valid, sized values that outlive
    // every call; the empty ACL grants nothing; `process` has WRITE_DAC.
    unsafe {
        assert_ne!(
            InitializeAcl(&mut acl, size_of::<ACL>() as u32, ACL_REVISION),
            0
        );
        // 1 is SECURITY_DESCRIPTOR_REVISION.
        assert_ne!(InitializeSecurityDescriptor(pointer, 1), 0);
        assert_ne!(SetSecurityDescriptorDacl(pointer, 1, &acl, 0), 0);
        assert_ne!(
            SetKernelObjectSecurity(process.as_raw_handle(), DACL_SECURITY_INFORMATION, pointer),
            0
        );
    }
}

/// A member nobody may open is left out of `members` without failing it,
/// and cleanup still ends it and reports success only once the job no
/// longer lists it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_member_that_cannot_be_opened_is_skipped_and_still_ended() {
    disable_debug_privilege();
    let workspace = tempfile::tempdir().unwrap();
    let records = Arc::new(Records::default());
    let (mut job, input, output) = Job::spawn(
        fixture(),
        workspace.path(),
        &["tree"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    let pid: u32 = line(&mut lines)
        .await
        .and_then(|line| line.strip_prefix("grandchild ")?.parse().ok())
        .expect("the grandchild's pid");
    let grandchild = Watched::open(pid, None).expect("the grandchild runs");
    seal(pid);
    assert!(
        Watched::open(pid, None).is_none(),
        "the sealed grandchild can still be opened; is the test elevated?"
    );
    let members = job.members().expect("one sealed member fails no list");
    assert!(members.iter().any(|m| m.pid == job.root.pid));
    assert!(members.iter().all(|m| m.pid != pid), "{members:?}");
    job.cleanup_async().await.unwrap();
    assert!(
        grandchild.exited_within(LIMIT),
        "the sealed member outlived cleanup"
    );
    assert_eq!(grandchild.exit_code(), TERMINATED);
    assert!(records.is_empty());
    drop(input);
}

/// The path of the program the running process `watched` was started from.
fn image(watched: &Watched) -> PathBuf {
    let mut name = vec![0u16; 32_768];
    let mut size = name.len() as u32;
    // SAFETY: `handle` is live with limited query access; `name` holds
    // `size` units.
    let read = unsafe {
        QueryFullProcessImageNameW(
            watched.handle.as_raw_handle(),
            PROCESS_NAME_WIN32,
            name.as_mut_ptr(),
            &mut size,
        )
    };
    assert_ne!(read, 0, "the image name");
    PathBuf::from(String::from_utf16(&name[..size as usize]).unwrap())
}

/// A provider installed by npm as a Node script is started as `node.exe` on
/// the script, as npm's shim starts it, never through the shim. The fixture,
/// copied in as the `node.exe` beside the shim's folder, stands in for Node:
/// it gets the script first and the provider's arguments after it in order,
/// it is the job's root, and what it starts is owned and ends with the job.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_script_runs_as_node_on_the_script_and_is_owned() {
    let root = tempfile::tempdir().unwrap();
    let prefix = root.path().join("npm prefix");
    let script = prefix.join("node_modules\\@scope\\provider\\bin\\provider.js");
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, "#!/usr/bin/env node\n").unwrap();
    let node = prefix.join("node.exe");
    std::fs::copy(fixture(), &node).unwrap();
    let workspace = tempfile::tempdir().unwrap();

    let given = ["two words", "quote\"inside", "", "trailing\\"];
    let arguments: Vec<&str> = std::iter::once("argv").chain(given).collect();
    let (mut job, _, mut output) = Job::spawn_probe(
        &script,
        workspace.path(),
        &arguments,
        None,
        None,
        ProcessPolicy::default(),
    )
    .await
    .unwrap();
    let mut bytes = Vec::new();
    timeout(LIMIT, output.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert!(job.version_status().unwrap().success);
    job.cleanup_async().await.unwrap();
    let received: Vec<String> = serde_json::from_slice(&bytes).unwrap();
    let expected: Vec<&str> = [script.to_str().unwrap()]
        .into_iter()
        .chain(arguments.iter().copied())
        .collect();
    assert_eq!(received, expected);

    let records = Arc::new(Records::default());
    let (mut job, input, output) = Job::spawn(
        &script,
        workspace.path(),
        &["tree"],
        Some(records.clone()),
        None,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    let pid: u32 = line(&mut lines)
        .await
        .and_then(|line| line.strip_prefix("grandchild ")?.parse().ok())
        .expect("the grandchild's pid");
    let started = Watched::open(job.root.pid, Some(job.root.unique_id)).expect("the root runs");
    assert_eq!(
        image(&started).canonicalize().unwrap(),
        node.canonicalize().unwrap(),
        "Node is the job's root"
    );
    let grandchild = Watched::open(pid, None).expect("the grandchild runs");
    assert!(job.members().unwrap().iter().any(|m| m.pid == pid));
    drop(input);
    assert!(started.exited_within(LIMIT));
    assert!(!grandchild.exited_within(Duration::ZERO));
    job.cleanup_async().await.unwrap();
    assert!(grandchild.exited_within(Duration::ZERO), "owned by the job");
    assert!(records.is_empty());
}
