//! Provider lifetime and launch authorization across macOS launchd jobs,
//! Linux subreapers and Windows Job Objects.
pub const FRAME_LIMIT: usize = 8 * 1024 * 1024;
pub mod communication;
mod connection_owner;
#[cfg(feature = "editor")]
pub mod editor;
mod executable_search;
mod installed_version;
mod jsonl_transport;
#[cfg(windows)]
mod node_script;
#[cfg(windows)]
mod private_directory;
mod probe;
mod process_policy;
pub mod process_usage;
mod provider_database;
pub mod provider_installation;
mod root_exit;
mod selected_executable;
mod shell_path;
mod sign_in;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod stderr_tail;
#[cfg(windows)]
mod windows;
pub use connection_owner::{holds_connection, running_process};
pub use executable_search::{ExecutableSearch, ProviderExecutable};
pub use jsonl_transport::{
    JsonlReadFailure, JsonlReader, JsonlWriteFailure, PendingLines, RuntimeOutput,
    encode_jsonl_line,
};
#[cfg(windows)]
pub use private_directory::private_directory;
pub use probe::{
    LISTING_OUTPUT_LIMIT, PROBE_OUTPUT_LIMIT, ProbeFailure, ProbeOutput, catalog_probe,
    plugin_command, probe, probe_bounded, usage_probe,
};
pub use process_policy::{ExitGrace, ProcessPolicy};
pub use provider_database::read_provider_database;
pub use root_exit::RootExit;
pub use selected_executable::SelectedExecutable;
pub use shell_path::{prepare_provider_path, provider_path};
pub use sign_in::{SIGN_IN_LIMIT, TERMINAL_SIGN_IN, server_sign_in, sign_in, sign_in_url};

use bytebite_code_provider::RuntimeRegistry;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

impl Job {
    /// Capture progress and the exit status of an owned installer without stdin.
    pub async fn spawn_installer(
        executable: &Path,
        directory: &Path,
        arguments: &[&str],
        registry: Arc<dyn RuntimeRegistry>,
        home_environment: Option<(&str, &Path)>,
        values: &[(&str, &str)],
    ) -> Result<(Self, Input, Output), String> {
        Self::spawn_captured_probe(
            executable,
            directory,
            arguments,
            Some(registry),
            home_environment,
            values,
        )
        .await
    }
}

/// Resolve the native CLI home in the same working directory as its process.
pub fn configuration_directory(
    configured: Option<&Path>,
    variable: &str,
    default_folder: &str,
    workspace: &Path,
) -> Option<PathBuf> {
    let path = configured
        .map(Path::to_owned)
        .or_else(|| {
            std::env::var_os(variable)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| std::env::home_dir().map(|home| home.join(default_folder)))?;
    let absolute = workspace.join(path);
    Some(bytebite_code_contracts::path_spelling::canonical(&absolute).unwrap_or(absolute))
}

/// The first error, with a failed job cleanup added after it instead of replacing it.
pub fn with_cleanup_error(error: String, cleanup: &Result<(), String>) -> String {
    match cleanup {
        Ok(()) => error,
        Err(cleanup) => format!("{error}; cleanup also failed: {cleanup}"),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Identity {
    pub pid: u32,
    pub unique_id: u64,
    pub pid_version: u32,
    pub coalition: u64,
}

impl Identity {
    /// The process as the agent endpoint's origin check names it.
    pub fn root_process(&self) -> bytebite_code_provider::RootProcess {
        bytebite_code_provider::RootProcess {
            pid: self.pid,
            unique_id: self.unique_id,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalOutcome {
    Sent,
    AlreadyGone,
}

#[cfg(target_os = "macos")]
#[derive(Serialize, Deserialize)]
struct Bootstrap {
    // Older launchers require "executable" and start it immediately. Keep the
    // two wire formats incompatible so only a gated launcher can use this frame.
    #[serde(rename = "gated_executable")]
    executable: Vec<u8>,
    arguments: Vec<Vec<u8>>,
    environment: Vec<(Vec<u8>, Vec<u8>)>,
    #[serde(default)]
    version_probe: bool,
    #[serde(default)]
    request_input: bool,
}

#[derive(Serialize, Deserialize)]
pub struct VersionStatus {
    pub success: bool,
    pub error: Option<String>,
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Input, Job, Output, app_only_variable, launcher, limit_memory_arenas};

/// Run `work`, which owns a job, on a blocking thread, so its waits,
/// system calls and registry writes hold no async worker. Dropped before
/// the work finishes, this still waits for it, and the job it returns is
/// then cleaned up as any dropped one is.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
async fn off_worker<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let mut working = Working(Some(tokio::task::spawn_blocking(work)));
    let handle = working.0.as_mut().expect("the work just started");
    let finished = handle.await;
    working.0 = None;
    finished.map_err(|error| match error.try_into_panic() {
        Ok(panic) => std::panic::resume_unwind(panic),
        Err(_) => "Provider runtime ownership ended with the app".into(),
    })
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
struct Working<T>(Option<tokio::task::JoinHandle<T>>);

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
impl<T> Drop for Working<T> {
    fn drop(&mut self) {
        let Some(handle) = self.0.take() else { return };
        // Finished, its job is dropped with the handle, as before.
        if handle.is_finished() {
            return;
        }
        match tokio::runtime::Handle::try_current() {
            Ok(runtime)
                if matches!(
                    runtime.runtime_flavor(),
                    tokio::runtime::RuntimeFlavor::MultiThread
                ) =>
            {
                let _ = tokio::task::block_in_place(|| runtime.block_on(handle));
            }
            // A single-threaded runtime cannot wait here without stopping
            // the tasks the work may need, such as the registry's; the
            // work finishes on its own thread.
            _ => {}
        }
    }
}

/// `off_worker` for a step of a launch. A single-threaded runtime, such as
/// a provider admission's, has no shared worker to free, and a step it left
/// on another thread would outlive a cancellation: the step runs in place,
/// so its job is cleaned up before whoever cancelled the launch goes on.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
async fn launch_step<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    match tokio::runtime::Handle::current().runtime_flavor() {
        tokio::runtime::RuntimeFlavor::CurrentThread => Ok(work()),
        _ => off_worker(work).await,
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix {
    use super::*;
    /// Refuse environment values the launcher could not set as given, before
    /// anything launches, and any value that would replace the provider
    /// directory checked at launch.
    pub(super) fn check_launch_values(
        home_environment: Option<(&str, &Path)>,
        values: &[(&str, &str)],
    ) -> Result<(), String> {
        for (key, value) in values {
            if key.is_empty() || key.contains(['=', '\0']) {
                return Err(format!(
                    "Provider launch environment name {key:?} is not usable"
                ));
            }
            if value.contains('\0') {
                return Err(format!(
                    "Provider launch environment value for {key} contains a NUL byte"
                ));
            }
            if home_environment.is_some_and(|(home, _)| home == *key) {
                return Err(format!(
                    "Provider launch environment {key} would replace the provider directory"
                ));
            }
        }
        Ok(())
    }
    pub(super) enum JobMode {
        Protocol,
        Probe,
        Request,
        CapturedProbe,
    }
    impl Job {
        pub async fn spawn(
            executable: &Path,
            workspace: &Path,
            arguments: &[&str],
            registry: Option<Arc<dyn RuntimeRegistry>>,
            home_environment: Option<(&str, &Path)>,
        ) -> Result<(Self, Input, Output), String> {
            Self::spawn_mode(
                executable,
                workspace,
                arguments,
                registry,
                home_environment,
                &[],
                JobMode::Protocol,
                ProcessPolicy::default(),
            )
            .await
        }
        /// Like `spawn`, with a provider's own `policy` for the process.
        pub async fn spawn_with_policy(
            executable: &Path,
            workspace: &Path,
            arguments: &[&str],
            registry: Option<Arc<dyn RuntimeRegistry>>,
            home_environment: Option<(&str, &Path)>,
            policy: ProcessPolicy,
        ) -> Result<(Self, Input, Output), String> {
            Self::spawn_mode(
                executable,
                workspace,
                arguments,
                registry,
                home_environment,
                &[],
                JobMode::Protocol,
                policy,
            )
            .await
        }
        /// Like `spawn`, and also set each of `values` in the child's environment,
        /// after the inherited environment, so a value replaces an inherited one
        /// of the same name. A value is a string, unlike `home_environment`'s
        /// checked directory (GEN-302: `OPENCODE_CONFIG_CONTENT`), and may not
        /// replace it. A name or value the launcher cannot set is refused
        /// before launch.
        pub async fn spawn_with_environment(
            executable: &Path,
            workspace: &Path,
            arguments: &[&str],
            registry: Option<Arc<dyn RuntimeRegistry>>,
            home_environment: Option<(&str, &Path)>,
            values: &[(&str, &str)],
        ) -> Result<(Self, Input, Output), String> {
            Self::spawn_mode(
                executable,
                workspace,
                arguments,
                registry,
                home_environment,
                values,
                JobMode::Protocol,
                ProcessPolicy::default(),
            )
            .await
        }
        /// Run a bounded, noninteractive probe and retain its exit status.
        pub async fn spawn_probe(
            executable: &Path,
            workspace: &Path,
            arguments: &[&str],
            registry: Option<Arc<dyn RuntimeRegistry>>,
            home_environment: Option<(&str, &Path)>,
            policy: ProcessPolicy,
        ) -> Result<(Self, Input, Output), String> {
            Self::spawn_mode(
                executable,
                workspace,
                arguments,
                registry,
                home_environment,
                &[],
                JobMode::Probe,
                policy,
            )
            .await
        }

        /// Run a bounded request with prompt input and retain the child's exit status.
        pub async fn spawn_request(
            executable: &Path,
            workspace: &Path,
            arguments: &[&str],
            registry: Arc<dyn RuntimeRegistry>,
            home_environment: Option<(&str, &Path)>,
            policy: ProcessPolicy,
        ) -> Result<(Self, Input, Output), String> {
            Self::spawn_mode(
                executable,
                workspace,
                arguments,
                Some(registry),
                home_environment,
                &[],
                JobMode::Request,
                policy,
            )
            .await
        }

        pub(super) async fn spawn_captured_probe(
            executable: &Path,
            directory: &Path,
            arguments: &[&str],
            registry: Option<Arc<dyn RuntimeRegistry>>,
            home_environment: Option<(&str, &Path)>,
            values: &[(&str, &str)],
        ) -> Result<(Self, Input, Output), String> {
            Self::spawn_mode(
                executable,
                directory,
                arguments,
                registry,
                home_environment,
                values,
                JobMode::CapturedProbe,
                ProcessPolicy::default(),
            )
            .await
        }

        /// `cleanup` on a blocking thread, so its waits and system calls do
        /// not hold an async worker. The job is moved there and back. A job
        /// with an exit grace first gets that long to end by itself; Drop,
        /// which follows a cancellation, asks it to end at once (`terminate`)
        /// before the kill sweep.
        ///
        /// Dropped before the cleanup finishes, as when Quit aborts the task
        /// awaiting it, this still waits for it, so whoever awaited that task
        /// waits for the process to end rather than leaving it to a thread
        /// the app's exit cuts off (GEN-298, sixth outside review).
        pub async fn cleanup_async(&mut self) -> Result<(), String> {
            if self.cleaned {
                return Ok(());
            }
            let mut job = std::mem::replace(self, Self::released());
            let (job, result) = off_worker(move || {
                if let Some(grace) = job.exit_grace {
                    job.let_exit(grace);
                }
                let result = job.cleanup();
                // The caller can be canceled after this task completes, before taking the Job.
                job.retry_off_worker = result.is_err();
                (job, result)
            })
            .await?;
            *self = job;
            result
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            if self.cleaned {
                return;
            }
            // A job is dropped uncleaned when the work that owned it was
            // cancelled, such as a probe Stop or Quit cut short (GEN-302), or
            // after a failed `cleanup_async`. Its waits, system calls and
            // registry write (the engine lock) never hold an async worker. On
            // the multi-threaded runtime the worker hands its other tasks on
            // while this one cleans up, so whoever awaited the dropping task,
            // Quit included, still waits for the cleanup.
            match tokio::runtime::Handle::try_current() {
                Ok(runtime)
                    if matches!(
                        runtime.runtime_flavor(),
                        tokio::runtime::RuntimeFlavor::MultiThread
                    ) =>
                {
                    let _ = tokio::task::block_in_place(|| self.end_cancelled());
                }
                // A single-threaded runtime cannot hand its tasks on; a failed
                // cleanup's retry then runs on a blocking thread. Its runtime
                // record stays until a cleanup succeeds, so startup recovery
                // still reaps it.
                Ok(runtime) if self.retry_off_worker => {
                    let mut job = std::mem::replace(self, Self::released());
                    job.retry_off_worker = false;
                    runtime.spawn_blocking(move || drop(job));
                }
                _ => {
                    let _ = self.end_cancelled();
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::unix::{JobMode, check_launch_values};
    use super::*;
    use crate::root_exit::platform::{Notice, mac::ExitQueue};
    use crate::stderr_tail::StderrCapture;
    use std::{
        collections::{BTreeMap, BTreeSet},
        ffi::{CStr, OsString},
        fs::OpenOptions,
        io::{self, Read, Write},
        mem::size_of,
        net::Shutdown,
        os::unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::OpenOptionsExt,
            net::UnixStream as BlockingStream,
            process::CommandExt,
        },
        process::{Command, ExitStatus, Stdio},
        time::{Duration, Instant},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{UnixListener, UnixStream},
        time,
    };
    const LAUNCH_READY: u8 = b'R';
    const LAUNCH_AUTHORIZED: u8 = b'A';
    pub type Input = UnixStream;
    pub type Output = UnixStream;
    #[repr(C)]
    #[derive(Default)]
    struct UniqueInfo {
        uuid: [u8; 16],
        unique_id: u64,
        parent_unique_id: u64,
        pid_version: i32,
        original_parent_version: i32,
        reserved: [u64; 2],
    }
    #[repr(C)]
    struct AuditToken {
        values: [u32; 8],
    }
    #[link(name = "proc")]
    unsafe extern "C" {
        fn proc_signal_with_audittoken(token: *const AuditToken, signal: i32) -> i32;
    }
    fn info<T: Default>(pid: u32, flavor: i32) -> Option<T> {
        let mut value = T::default();
        let n = unsafe {
            libc::proc_pidinfo(
                pid as i32,
                flavor,
                0,
                (&mut value as *mut T).cast(),
                size_of::<T>() as i32,
            )
        };
        if n == size_of::<T>() as i32 {
            Some(value)
        } else {
            None
        }
    }
    pub(super) fn identity(pid: u32) -> Option<Identity> {
        let before = info::<UniqueInfo>(pid, 17)?;
        let coal = info::<[u64; 5]>(pid, 20)?;
        let unique = info::<UniqueInfo>(pid, 17)?;
        // A PID may exit/exec between queries. Never combine one process's
        // coalition with a replacement process's signal identity.
        if before.unique_id != unique.unique_id || before.pid_version != unique.pid_version {
            return None;
        }
        Some(Identity {
            pid,
            unique_id: unique.unique_id,
            pid_version: unique.pid_version as u32,
            coalition: coal[0],
        })
    }
    fn signal(identity: &Identity, signal: i32) -> io::Result<SignalOutcome> {
        let mut token = AuditToken { values: [0; 8] };
        token.values[5] = identity.pid;
        token.values[7] = identity.pid_version;
        let result = unsafe { proc_signal_with_audittoken(&token, signal) };
        if result == 0 {
            Ok(SignalOutcome::Sent)
        } else {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::ESRCH) {
                Ok(SignalOutcome::AlreadyGone)
            } else {
                Err(error)
            }
        }
    }
    fn members(coalition: u64) -> io::Result<Vec<Identity>> {
        let bytes = unsafe { libc::proc_listpids(1, 0, std::ptr::null_mut(), 0) };
        if bytes <= 0 {
            return Err(io::Error::last_os_error());
        }
        let mut pids = vec![0i32; bytes as usize / size_of::<i32>() + 1024];
        let count = unsafe {
            libc::proc_listpids(
                1,
                0,
                pids.as_mut_ptr().cast(),
                (pids.len() * size_of::<i32>()) as i32,
            )
        };
        if count <= 0 {
            return Err(io::Error::last_os_error());
        }
        if count as usize >= pids.len() * size_of::<i32>() {
            return Err(io::Error::other(
                "Process list changed beyond the allocated snapshot",
            ));
        }
        let mut owned = vec![];
        for pid in pids[..count as usize / size_of::<i32>()]
            .iter()
            .filter(|pid| **pid > 0)
        {
            let pid = *pid as u32;
            if info::<[u64; 5]>(pid, 20).is_none_or(|c| c[0] != coalition) {
                continue;
            }
            match identity(pid) {
                Some(id) if id.coalition == coalition => owned.push(id),
                Some(_) => {}
                None => {
                    let gone = unsafe { libc::kill(pid as i32, 0) } != 0
                        && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
                    if !gone {
                        return Err(io::Error::other(
                            "Owned process identity changed during inspection",
                        ));
                    }
                }
            }
        }
        Ok(owned)
    }
    /// A killed process leaves the search while the kernel still takes it down,
    /// longer on a busy Mac. Whoever waits for the cleanup, Quit included, finds
    /// it gone; it runs nothing any more, so the deadline is no error here.
    fn await_reaped(killed: &BTreeSet<u32>, deadline: Instant) {
        // SAFETY: signal 0 only asks whether the process exists.
        let exists = |pid: &u32| unsafe { libc::kill(*pid as i32, 0) } == 0;
        while killed.iter().any(exists) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    /// Kill every member until a search finds none. Only a member that outlives
    /// the deadline or a search that keeps failing is an error: a refused
    /// signal does not matter once the process it was for is gone.
    fn end_members(
        mut members: impl FnMut() -> Result<Vec<Identity>, String>,
        mut signal: impl FnMut(&Identity, i32) -> io::Result<SignalOutcome>,
        observer: &mut dyn FnMut(&Identity, i32, SignalOutcome),
    ) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut killed = BTreeSet::new();
        loop {
            let owned = match members() {
                Ok(owned) => owned,
                Err(e) => {
                    if Instant::now() >= deadline {
                        return Err(e);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
            };
            if owned.is_empty() {
                await_reaped(&killed, deadline);
                return Ok(());
            }
            killed.extend(owned.iter().map(|process| process.pid));
            let mut refused = None;
            // Stop every current member before killing; newly forked members retain the
            // same kernel coalition and are caught on the next pass, even after reparenting.
            for sent in [libc::SIGSTOP, libc::SIGKILL] {
                for process in &owned {
                    match signal(process, sent) {
                        Ok(outcome) => observer(process, sent, outcome),
                        Err(e) => refused = Some(e),
                    }
                }
            }
            if Instant::now() >= deadline {
                let error = "Owned Provider work did not exit before the cleanup deadline";
                return Err(match refused {
                    Some(refused) => format!("{error}: {refused}"),
                    None => error.into(),
                });
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    /// Only the sole member of a fresh launchd job may arm a PTY watchdog.
    /// The parent must be launchd. A normal CLI invocation in Terminal or the
    /// desktop's own coalition must never obtain a coalition-wide kill switch.
    pub fn remote_pty_watchdog() -> io::Result<impl FnOnce() + Send + 'static> {
        let pid = std::process::id();
        let root = identity(pid).ok_or_else(|| io::Error::other("Missing PTY identity"))?;
        // SAFETY: getppid has no inputs or side effects.
        if unsafe { libc::getppid() } != 1
            || root.coalition == 0
            || !matches!(members(root.coalition)?.as_slice(), [only] if only.pid == pid)
        {
            return Err(io::Error::other("Expected a private terminal job"));
        }
        Ok(move || {
            // On host socket EOF the normal Job owner may no longer exist.
            // Signal by kernel audit token, including reparented descendants.
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if let Ok(mut owned) = members(root.coalition) {
                    owned.retain(|member| member.pid != pid);
                    if owned.is_empty() {
                        break;
                    }
                    for member in &owned {
                        let _ = signal(member, libc::SIGSTOP);
                    }
                    for member in &owned {
                        let _ = signal(member, libc::SIGKILL);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        })
    }

    fn xml(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }
    /// Run launchctl for at most 2 seconds; `None` when it was still running.
    fn launchctl_status(arguments: &[&str]) -> io::Result<Option<ExitStatus>> {
        let mut child = Command::new("/bin/launchctl")
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(2);
        let exit = ExitQueue::new(child.id());
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(Some(status));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
            match &exit {
                Ok(exit) if exit.exited_within(left) => return child.wait().map(Some),
                Ok(_) => {}
                // It exited before it could be watched, or cannot be watched.
                Err(_) => std::thread::sleep(left.min(Duration::from_millis(5))),
            }
        }
    }
    fn launchctl(arguments: &[&str]) -> Result<(), String> {
        match launchctl_status(arguments) {
            Ok(Some(status)) if status.success() => Ok(()),
            Ok(Some(status)) => Err(format!(
                "Provider runtime ownership command failed: {status}"
            )),
            Ok(None) => Err("Provider runtime ownership command timed out".into()),
            Err(e) => Err(format!("Could not start Provider runtime ownership: {e}")),
        }
    }
    #[derive(Serialize, Deserialize)]
    struct Token {
        boot_session: String,
        directory: PathBuf,
        target: String,
        root: Option<Identity>,
    }
    fn boot() -> Result<String, String> {
        let mut value = [0u8; 64];
        let mut size = value.len();
        let status = unsafe {
            libc::sysctlbyname(
                c"kern.bootsessionuuid".as_ptr(),
                value.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 || size == 0 || size > value.len() {
            return Err(format!(
                "Could not identify this boot: {}",
                io::Error::last_os_error()
            ));
        }
        let value = std::str::from_utf8(&value[..size])
            .map_err(|e| e.to_string())?
            .trim_end_matches('\0');
        if value.len() != 36 || !value.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return Err("Invalid boot session identity".into());
        }
        Ok(value.into())
    }
    fn target_missing(target: &str) -> Result<bool, String> {
        match launchctl_status(&["print", target]) {
            Ok(Some(status)) if status.success() => Ok(false),
            Ok(Some(status)) if status.code() == Some(113) => Ok(true),
            Ok(Some(status)) => Err(format!(
                "Could not inspect Provider runtime ownership: {status}"
            )),
            Ok(None) => Err("Provider runtime ownership inspection timed out".into()),
            Err(e) => Err(e.to_string()),
        }
    }
    /// Remove the job from launchd, where it stays registered after its
    /// process exits. Only a refused removal asks whether it is there at all.
    fn remove_target(target: &str) -> Result<(), String> {
        launchctl(&["bootout", target]).or_else(|refused| match target_missing(target)? {
            true => Ok(()),
            false => Err(refused),
        })
    }
    pub struct Job {
        pub root: Identity,
        directory: PathBuf,
        target: String,
        started: bool,
        pub(super) cleaned: bool,
        boot: String,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        stderr: Option<StderrCapture>,
        /// `cleanup_async` failed, so Drop on a single-threaded runtime
        /// retries on a blocking thread.
        pub(super) retry_off_worker: bool,
        /// How long `cleanup_async` lets the process end by itself (GEN-298).
        pub(super) exit_grace: Option<ExitGrace>,
    }
    /// A job launchd is starting, and where its launcher connects.
    struct Registered {
        job: Job,
        input: UnixListener,
        output: UnixListener,
        stderr: Option<UnixListener>,
    }
    impl Job {
        fn record(&self) -> Result<(), String> {
            if let Some(registry) = &self.registry {
                let token = Token {
                    boot_session: self.boot.clone(),
                    directory: self.directory.clone(),
                    target: self.target.clone(),
                    root: (self.root.coalition != 0).then(|| self.root.clone()),
                };
                registry.store(
                    &self.target,
                    &serde_json::to_string(&token).map_err(|e| e.to_string())?,
                )?;
            }
            Ok(())
        }
        pub fn reap(token: &str) -> Result<(), String> {
            Self::reap_with_observer(token, &mut |_, _, _| {})
        }
        pub fn reap_with_observer(
            token: &str,
            observer: &mut dyn FnMut(&Identity, i32, SignalOutcome),
        ) -> Result<(), String> {
            let token: Token = serde_json::from_str(token)
                .map_err(|e| format!("Invalid owned runtime record: {e}"))?;
            let current_boot = boot()?;
            if token.boot_session != current_boot {
                return Ok(());
            }
            let name = token
                .directory
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid owned runtime directory")?;
            let expected = format!("gui/{}/dev.bytebite.code.runtime.{name}", unsafe {
                libc::geteuid()
            });
            if !name.starts_with("bytebite-code-runtime-")
                || !token.directory.is_absolute()
                || token.target != expected
            {
                return Err("Invalid owned runtime identity".into());
            }
            let mut job = Self {
                root: token.root.unwrap_or(Identity {
                    pid: 0,
                    unique_id: 0,
                    pid_version: 0,
                    coalition: 0,
                }),
                directory: token.directory,
                target: token.target,
                started: true,
                cleaned: false,
                boot: current_boot,
                registry: None,
                stderr: None,
                retry_off_worker: false,
                exit_grace: None,
            };
            job.cleanup_with_observer(observer)
        }
        /// Record a private job and register its launcher with launchd.
        /// Blocks on the registry and on launchctl.
        fn register(
            workspace: &Path,
            registry: Option<Arc<dyn RuntimeRegistry>>,
            exit_grace: Option<ExitGrace>,
            capture_stderr: bool,
        ) -> Result<Registered, String> {
            let current = std::env::current_exe().map_err(|e| e.to_string())?;
            let parent = current.parent().ok_or("Missing application directory")?;
            let launcher = [
                parent.join("bytebite-code-launcher"),
                parent.join("../bytebite-code-launcher"),
            ]
            .into_iter()
            .find(|p| p.is_file())
            .ok_or(
                "Provider runtime launcher is missing. Build the application runtime and retry.",
            )?
            .canonicalize()
            .map_err(|e| e.to_string())?;
            let mut template = std::env::temp_dir()
                .join("bytebite-code-runtime-XXXXXX")
                .as_os_str()
                .as_bytes()
                .to_vec();
            template.push(0);
            let created = unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) };
            if created.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            let directory = PathBuf::from(OsString::from_vec(
                unsafe { CStr::from_ptr(created) }.to_bytes().to_vec(),
            ));
            let label = format!(
                "dev.bytebite.code.runtime.{}",
                directory.file_name().unwrap().to_string_lossy()
            );
            let target = format!("gui/{}/{}", unsafe { libc::geteuid() }, label);
            let mut job = Self {
                root: Identity {
                    pid: 0,
                    unique_id: 0,
                    pid_version: 0,
                    coalition: 0,
                },
                directory,
                target,
                started: false,
                cleaned: false,
                boot: boot()?,
                registry,
                stderr: None,
                retry_off_worker: false,
                exit_grace,
            };
            // Persist the unique job before registration.
            job.record()?;
            let input_listener = UnixListener::bind(job.directory.join("stdin.sock"))
                .map_err(|e| format!("Could not bind private Provider transport: {e}"))?;
            let output_listener = UnixListener::bind(job.directory.join("stdout.sock"))
                .map_err(|e| format!("Could not bind private Provider transport: {e}"))?;
            let stderr_listener = capture_stderr
                .then(|| UnixListener::bind(job.directory.join("stderr.sock")))
                .transpose()
                .map_err(|e| format!("Could not bind private Provider stderr: {e}"))?;
            let stderr_arg = if stderr_listener.is_some() {
                "<string>capture-stderr</string>"
            } else {
                ""
            };
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\"><plist version=\"1.0\"><dict><key>Label</key><string>{}</string><key>ProgramArguments</key><array><string>{}</string><string>{}</string>{stderr_arg}</array><key>WorkingDirectory</key><string>{}</string><key>RunAtLoad</key><true/><key>StandardErrorPath</key><string>/dev/null</string></dict></plist>",
                xml(&label),
                xml(&launcher.to_string_lossy()),
                xml(&job.directory.to_string_lossy()),
                xml(&workspace.to_string_lossy())
            );
            let path = job.directory.join("job.plist");
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&path)
                .and_then(|mut file| file.write_all(plist.as_bytes()))
                .map_err(|e| e.to_string())?;
            // The unique label and private directory are allocated before registration;
            // Drop also removes a job whose registration was interrupted by cancellation.
            job.started = true;
            launchctl(&[
                "bootstrap",
                &format!("gui/{}", unsafe { libc::geteuid() }),
                path.to_str().ok_or("Invalid runtime path")?,
            ])?;
            Ok(Registered {
                job,
                input: input_listener,
                output: output_listener,
                stderr: stderr_listener,
            })
        }
        #[allow(clippy::too_many_arguments)]
        pub(super) async fn spawn_mode(
            executable: &Path,
            workspace: &Path,
            arguments: &[&str],
            registry: Option<Arc<dyn RuntimeRegistry>>,
            home_environment: Option<(&str, &Path)>,
            values: &[(&str, &str)],
            mode: JobMode,
            policy: ProcessPolicy,
        ) -> Result<(Self, Input, Output), String> {
            check_launch_values(home_environment, values)?;
            let path_environment = provider_path().await;
            let own = identity(std::process::id())
                .ok_or("Provider runtime ownership is unavailable on this macOS version")?;
            // A probe's or installer's child reads no input, so closing
            // ours asks it nothing: it is asked to end at once instead
            // (GEN-298, sixth outside review).
            let exit_grace = policy.exit_grace.map(|grace| match mode {
                JobMode::Protocol | JobMode::Request => grace,
                JobMode::Probe | JobMode::CapturedProbe => ExitGrace {
                    after_input_closed: Duration::ZERO,
                    ..grace
                },
            });
            let capture_stderr = matches!(mode, JobMode::Protocol | JobMode::CapturedProbe);
            let directory = workspace.to_owned();
            let Registered {
                mut job,
                input: input_listener,
                output: output_listener,
                stderr: stderr_listener,
            } = launch_step(move || {
                Self::register(&directory, registry, exit_grace, capture_stderr)
            })
            .await??;
            let ((mut input, _), (mut output, _), stderr) =
                time::timeout(Duration::from_secs(5), async {
                    let accept_stderr = async {
                        match &stderr_listener {
                            Some(listener) => {
                                listener.accept().await.map(|(socket, _)| Some(socket))
                            }
                            None => Ok(None),
                        }
                    };
                    tokio::try_join!(
                        input_listener.accept(),
                        output_listener.accept(),
                        accept_stderr
                    )
                })
                .await
                // The launcher starts in the workspace; macOS can hold it there
                // behind a folder-access prompt (GEN-157).
                .map_err(|_| {
                    "Provider runtime launcher did not connect. macOS may be asking for access to this folder: allow it and send again.".to_string()
                })?
                .map_err(|e| e.to_string())?;
            let peer = input.peer_cred().map_err(|e| e.to_string())?;
            let output_peer = output.peer_cred().map_err(|e| e.to_string())?;
            let stderr_peer = stderr
                .as_ref()
                .map(UnixStream::peer_cred)
                .transpose()
                .map_err(|e| e.to_string())?;
            if peer.uid() != unsafe { libc::geteuid() }
                || output_peer.uid() != peer.uid()
                || output_peer.pid() != peer.pid()
                || stderr_peer.is_some_and(|stderr_peer| {
                    stderr_peer.uid() != peer.uid() || stderr_peer.pid() != peer.pid()
                })
            {
                return Err("Provider runtime transport has a different owner".into());
            }
            let root = peer
                .pid()
                .and_then(|pid| identity(pid as u32))
                .ok_or("Provider runtime kernel identity is unavailable")?;
            if root.coalition == 0 || root.coalition == own.coalition {
                return Err("Provider runtime did not receive isolated kernel ownership".into());
            }
            job.root = root;
            job.stderr = stderr.map(StderrCapture::start);
            // Send the child environment through the existing private socket, not the job plist.
            let mut environment: BTreeMap<_, _> = std::env::vars_os()
                .filter(|(name, _)| {
                    !policy
                        .withheld_environment
                        .is_some_and(|withheld| withheld(name))
                })
                .collect();
            if let Some(path) = path_environment {
                environment.insert("PATH".into(), path);
            }
            if let Some((key, home)) = home_environment {
                // Recheck the configured path immediately before authorizing the launcher.
                if !bytebite_code_contracts::path_spelling::canonical(home)
                    .is_ok_and(|resolved| resolved == home && resolved.is_dir())
                {
                    return Err("The configured provider directory is missing or has changed. Restore it and retry.".into());
                }
                environment.insert(key.into(), home.as_os_str().to_owned());
            }
            for (key, value) in values {
                environment.insert((*key).into(), (*value).into());
            }
            let bootstrap = Bootstrap {
                executable: executable.as_os_str().as_bytes().to_vec(),
                arguments: arguments.iter().map(|a| a.as_bytes().to_vec()).collect(),
                environment: environment
                    .into_iter()
                    .map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec()))
                    .collect(),
                version_probe: !matches!(mode, JobMode::Protocol),
                request_input: matches!(mode, JobMode::Request),
            };
            let bytes = serde_json::to_vec(&bootstrap).map_err(|e| e.to_string())?;
            if bytes.len() > crate::FRAME_LIMIT {
                return Err("Provider runtime launch data exceeds 8 MiB".into());
            }
            let ready = time::timeout(Duration::from_secs(1), async {
                input.write_u32(bytes.len() as u32).await?;
                input.write_all(&bytes).await?;
                let ready = output.read_u8().await?;
                input.writable().await?;
                Ok::<_, io::Error>(ready)
            })
            .await
            .map_err(|_| "Provider runtime launch pipe timed out".to_string())?
            .map_err(|e| e.to_string())?;
            if ready != LAUNCH_READY {
                return Err("Provider runtime launcher did not acknowledge its launch data".into());
            }
            let (job, input) = launch_step(move || {
                // The kernel identity is durable before the provider can run.
                job.record()?;
                // All data and descriptors are ready. This single nonblocking byte
                // is the irrevocable start decision, serialized with engine refusal.
                let mut start = || match input.try_write(&[LAUNCH_AUTHORIZED]) {
                    Ok(1) => Ok(()),
                    Ok(_) => Err("Provider runtime launch pipe closed before authorization".into()),
                    Err(error) => Err(format!("Could not authorize Provider runtime: {error}")),
                };
                match &job.registry {
                    Some(registry) => registry.authorize_start(&mut start)?,
                    None => start()?,
                }
                Ok::<_, String>((job, input))
            })
            .await??;
            Ok((job, input, output))
        }
        pub fn members(&self) -> Result<Vec<Identity>, String> {
            members(self.root.coalition)
                .map_err(|e| format!("Could not inspect owned Provider work: {e}"))
        }
        pub fn version_status(&self) -> Result<VersionStatus, String> {
            let bytes = std::fs::read(self.directory.join("version-status.json"))
                .map_err(|error| format!("Could not read Provider version exit status: {error}"))?;
            serde_json::from_slice(&bytes)
                .map_err(|error| format!("Invalid Provider version exit status: {error}"))
        }
        pub fn root_exited(&self) -> bool {
            info::<UniqueInfo>(self.root.pid, 17)
                .is_none_or(|id| id.unique_id != self.root.unique_id)
        }
        /// Told when the root exits. Taken once per runtime and kept.
        pub fn root_exit(&self) -> RootExit {
            let (pid, unique_id) = (self.root.pid, self.root.unique_id);
            RootExit::new(
                || Notice::new(ExitQueue::new(pid)?),
                move || info::<UniqueInfo>(pid, 17).is_none_or(|id| id.unique_id != unique_id),
            )
        }
        /// Replace the exit grace the job was launched with, such as when its
        /// provider learns the process is busy and closing its input would
        /// not end it. `None` ends it with the kill sweep at once.
        pub fn set_exit_grace(&mut self, grace: Option<ExitGrace>) {
            self.exit_grace = grace;
        }
        pub fn latest_stderr_line(&self) -> Option<String> {
            self.stderr.as_ref()?.latest()
        }
        pub async fn failure_detail(&mut self) -> Option<String> {
            self.stderr.take()?.finish().await
        }
        pub fn cleanup(&mut self) -> Result<(), String> {
            self.cleanup_with_observer(&mut |_, _, _| {})
        }
        /// An already cleaned job that owns nothing; it stands in while the
        /// real job is cleaned on a blocking thread.
        pub(super) fn released() -> Self {
            Self {
                root: Identity {
                    pid: 0,
                    unique_id: 0,
                    pid_version: 0,
                    coalition: 0,
                },
                directory: PathBuf::new(),
                target: String::new(),
                started: false,
                cleaned: true,
                boot: String::new(),
                registry: None,
                stderr: None,
                retry_off_worker: false,
                exit_grace: None,
            }
        }
        /// Let the job end by itself within its exit grace: wait for the root
        /// to exit, its input already closed by the caller, then `terminate`.
        /// The kill sweep that follows ends whatever is left (GEN-298).
        pub(super) fn let_exit(&self, grace: ExitGrace) {
            if self.root.coalition == 0 {
                return;
            }
            let deadline = Instant::now() + grace.after_input_closed;
            let exit = ExitQueue::new(self.root.pid);
            while !self.root_exited() {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    self.terminate(grace.after_terminate);
                    return;
                }
                match &exit {
                    Ok(exit) if exit.exited_within(left) => return,
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(left.min(EXIT_POLL)),
                }
            }
        }
        /// Send SIGTERM to every process of the job and wait up to `limit`
        /// for all of them to exit. Only the processes signalled are watched,
        /// one kernel query each, and the job is searched again for any it
        /// started meanwhile once they are gone: searching it means asking
        /// about every process on the Mac, about 250 µs with 760 of them
        /// (GEN-298, sixth outside review).
        fn terminate(&self, limit: Duration) {
            if self.root.coalition == 0 {
                return;
            }
            let deadline = Instant::now() + limit;
            // A process that execs or exits mid-search fails one search; the
            // next one decides.
            let mut watched = loop {
                match self.members() {
                    Ok(owned) => break owned,
                    Err(_) if Instant::now() < deadline => std::thread::sleep(EXIT_POLL),
                    Err(_) => return,
                }
            };
            for process in &watched {
                let _ = signal(process, libc::SIGTERM);
            }
            loop {
                watched.retain(|process| {
                    info::<UniqueInfo>(process.pid, 17)
                        .is_some_and(|id| id.unique_id == process.unique_id)
                });
                if watched.is_empty() {
                    match self.members() {
                        Ok(owned) if owned.is_empty() => return,
                        Ok(owned) => watched = owned,
                        Err(_) => {}
                    }
                }
                if Instant::now() >= deadline {
                    return;
                }
                std::thread::sleep(EXIT_POLL);
            }
        }
        fn cleanup_with_observer(
            &mut self,
            observer: &mut dyn FnMut(&Identity, i32, SignalOutcome),
        ) -> Result<(), String> {
            if self.cleaned {
                return Ok(());
            }
            let mut error = None;
            if self.root.coalition != 0 {
                error = end_members(|| self.members(), signal, observer).err();
            }
            if self.started
                && let Err(e) = remove_target(&self.target)
            {
                error.get_or_insert(e);
            }
            if let Some(error) = error {
                return Err(error);
            }
            if let Some(registry) = &self.registry {
                registry.remove(&self.target)?;
            }
            self.stderr.take();
            self.cleaned = true;
            let _ = std::fs::remove_dir_all(&self.directory);
            Ok(())
        }
    }
    impl Job {
        /// End a job whose work was cancelled. One with an exit grace, a
        /// Claude process's, is asked to end first, as a busy one is, since
        /// closing its input would not end it: the kill sweep at once could
        /// cut a login renewal short (GEN-298, sixth outside review).
        pub(super) fn end_cancelled(&mut self) -> Result<(), String> {
            if let Some(grace) = self.exit_grace {
                self.terminate(grace.after_terminate);
            }
            self.cleanup()
        }
    }
    /// How often a job's processes are checked while it ends by itself.
    const EXIT_POLL: Duration = Duration::from_millis(10);
    pub fn launcher() -> Result<(), String> {
        let mut arguments = std::env::args_os().skip(1);
        let directory = PathBuf::from(
            arguments
                .next()
                .ok_or("Missing private runtime directory")?,
        );
        let mut input =
            BlockingStream::connect(directory.join("stdin.sock")).map_err(|e| e.to_string())?;
        let mut output =
            BlockingStream::connect(directory.join("stdout.sock")).map_err(|e| e.to_string())?;
        let stderr = arguments
            .next()
            .filter(|value| value == "capture-stderr")
            .map(|_| {
                let stream = BlockingStream::connect(directory.join("stderr.sock"))?;
                stream.shutdown(Shutdown::Read)?;
                Ok::<std::os::fd::OwnedFd, io::Error>(stream.into())
            })
            .transpose()
            .map_err(|e| e.to_string())?;
        let bootstrap = read_bootstrap(&mut input)?;
        output.shutdown(Shutdown::Read).map_err(|e| e.to_string())?;
        // Read exactly the launch frame and its subsequent authorization byte
        // so no following JSONL bytes are consumed.
        // Separate sockets preserve independent stdin closure and stdout draining.
        let mut command = Command::new(OsString::from_vec(bootstrap.executable));
        command
            .args(bootstrap.arguments.into_iter().map(OsString::from_vec))
            .env_clear()
            .envs(
                bootstrap
                    .environment
                    .into_iter()
                    .map(|(k, v)| (OsString::from_vec(k), OsString::from_vec(v))),
            )
            .stderr(stderr.map_or_else(Stdio::null, Stdio::from));
        let stdin = if !bootstrap.version_probe || bootstrap.request_input {
            let child_input: std::os::fd::OwnedFd =
                input.try_clone().map_err(|e| e.to_string())?.into();
            Stdio::from(child_input)
        } else {
            Stdio::null()
        };
        let child_output: std::os::fd::OwnedFd =
            output.try_clone().map_err(|e| e.to_string())?.into();
        command.stdin(stdin).stdout(Stdio::from(child_output));
        // No child executable runs until the host has granted authorization.
        output
            .write_all(&[LAUNCH_READY])
            .map_err(|e| e.to_string())?;
        let mut authorization = [0];
        input
            .read_exact(&mut authorization)
            .map_err(|e| e.to_string())?;
        if authorization != [LAUNCH_AUTHORIZED] {
            return Err("Provider runtime launcher received invalid authorization".into());
        }
        drop(input);
        if bootstrap.version_probe {
            // Keep one copy open until the status file is durable enough to read.
            // The provider and every descendant remain in this launchd coalition.
            let status = match command.spawn() {
                Ok(mut child) => match child.wait() {
                    Ok(status) => VersionStatus {
                        success: status.success(),
                        error: None,
                    },
                    Err(error) => VersionStatus {
                        success: false,
                        error: Some(error.to_string()),
                    },
                },
                Err(error) => VersionStatus {
                    success: false,
                    error: Some(error.to_string()),
                },
            };
            let bytes = serde_json::to_vec(&status).map_err(|e| e.to_string())?;
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(directory.join("version-status.json"))
                .and_then(|mut file| file.write_all(&bytes))
                .map_err(|e| e.to_string())?;
            drop(output);
            return Ok(());
        }
        drop(output);
        let error = command.exec();
        Err(format!("Could not execute Provider: {error}"))
    }
    fn read_bootstrap(input: &mut BlockingStream) -> Result<Bootstrap, String> {
        if let Err(error) = input.shutdown(Shutdown::Write)
            && error.raw_os_error() != Some(libc::ENOTCONN)
        {
            return Err(error.to_string());
        }
        let mut length = [0; 4];
        input.read_exact(&mut length).map_err(|e| e.to_string())?;
        let length = u32::from_be_bytes(length) as usize;
        if length > crate::FRAME_LIMIT {
            return Err("Runtime launch data is oversized".into());
        }
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn reads_probe_bootstrap_after_host_closes_input() {
            let (mut host, mut launcher) = BlockingStream::pair().unwrap();
            let bootstrap = Bootstrap {
                executable: b"/usr/bin/true".to_vec(),
                arguments: vec![b"--version".to_vec()],
                environment: Vec::new(),
                version_probe: true,
                request_input: false,
            };
            let frame = serde_json::to_vec(&bootstrap).unwrap();
            #[derive(Deserialize)]
            struct LegacyBootstrap {
                #[serde(rename = "executable")]
                _executable: Vec<u8>,
            }
            assert!(serde_json::from_slice::<LegacyBootstrap>(&frame).is_err());
            let mut legacy_frame = serde_json::to_value(&bootstrap).unwrap();
            let fields = legacy_frame.as_object_mut().unwrap();
            let executable = fields.remove("gated_executable").unwrap();
            fields.insert("executable".into(), executable);
            assert!(serde_json::from_value::<Bootstrap>(legacy_frame).is_err());
            host.write_all(&(frame.len() as u32).to_be_bytes()).unwrap();
            host.write_all(&frame).unwrap();
            drop(host);
            let received = read_bootstrap(&mut launcher).unwrap();
            assert_eq!(received.executable, bootstrap.executable);
            assert_eq!(received.arguments, bootstrap.arguments);
            assert!(received.version_probe);
        }

        #[derive(Default)]
        struct LaunchRegistry {
            refuse: bool,
            owned: std::sync::Mutex<std::collections::HashSet<String>>,
        }

        impl RuntimeRegistry for LaunchRegistry {
            fn store(&self, id: &str, _: &str) -> Result<(), String> {
                self.owned.lock().unwrap().insert(id.into());
                Ok(())
            }

            fn remove(&self, id: &str) -> Result<(), String> {
                self.owned.lock().unwrap().remove(id);
                Ok(())
            }

            fn authorize_start(
                &self,
                start: &mut dyn FnMut() -> Result<(), String>,
            ) -> Result<(), String> {
                assert_eq!(self.owned.lock().unwrap().len(), 1);
                if self.refuse {
                    Err("fixture refused authorization".into())
                } else {
                    start()
                }
            }
        }

        #[tokio::test]
        async fn an_installer_child_requires_authorization_after_recording_the_launcher() {
            use tokio::io::AsyncReadExt;

            let workspace = tempfile::tempdir().unwrap();
            let marker = workspace.path().join("started");
            let args = [
                "-c",
                "printf ran > \"$1\"",
                "fixture",
                marker.to_str().unwrap(),
            ];
            let executable = Path::new("/bin/sh");
            let refused_registry = Arc::new(LaunchRegistry {
                refuse: true,
                ..Default::default()
            });
            let refusal = Job::spawn_installer(
                executable,
                workspace.path(),
                &args,
                refused_registry.clone(),
                None,
                &[],
            )
            .await;
            match refusal {
                Err(error) => assert_eq!(error, "fixture refused authorization"),
                Ok((mut job, input, mut output)) => {
                    drop(input);
                    time::timeout(Duration::from_secs(5), output.read_to_end(&mut Vec::new()))
                        .await
                        .unwrap()
                        .unwrap();
                    job.cleanup_async().await.unwrap();
                    panic!(
                        "launcher admitted an unauthorized child (marker: {})",
                        marker.exists()
                    );
                }
            }
            assert!(!marker.exists());
            assert!(refused_registry.owned.lock().unwrap().is_empty());

            let registry = Arc::new(LaunchRegistry::default());
            let (mut job, input, mut output) = Job::spawn_installer(
                executable,
                workspace.path(),
                &args,
                registry.clone(),
                None,
                &[],
            )
            .await
            .unwrap();
            drop(input);
            time::timeout(Duration::from_secs(5), output.read_to_end(&mut Vec::new()))
                .await
                .unwrap()
                .unwrap();
            assert!(job.version_status().unwrap().success);
            assert_eq!(std::fs::read(marker).unwrap(), b"ran");
            job.cleanup_async().await.unwrap();
            assert!(registry.owned.lock().unwrap().is_empty());
        }

        struct ChildGuard(std::process::Child);
        impl Drop for ChildGuard {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        #[test]
        fn signal_reports_kernel_acceptance_and_already_gone() {
            let mut owned = ChildGuard(Command::new("/bin/sleep").arg("120").spawn().unwrap());
            let mut unrelated = ChildGuard(Command::new("/bin/sleep").arg("120").spawn().unwrap());
            let owned_identity = identity(owned.0.id()).expect("child identity");
            assert_eq!(
                signal(&owned_identity, libc::SIGKILL).unwrap(),
                SignalOutcome::Sent
            );
            owned.0.wait().unwrap();
            assert_eq!(
                signal(&owned_identity, libc::SIGKILL).unwrap(),
                SignalOutcome::AlreadyGone
            );
            assert!(unrelated.0.try_wait().unwrap().is_none());
        }

        /// The first registry write fails after the owned work is gone. A retry can finish.
        #[derive(Default)]
        struct FailsFirstRemoval {
            removals: std::sync::Mutex<Vec<std::thread::ThreadId>>,
            retried: tokio::sync::Notify,
        }
        impl RuntimeRegistry for FailsFirstRemoval {
            fn store(&self, _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn remove(&self, _: &str) -> Result<(), String> {
                let mut removals = self.removals.lock().unwrap();
                removals.push(std::thread::current().id());
                if removals.len() == 1 {
                    return Err("fixture removal failure".into());
                }
                self.retried.notify_one();
                Ok(())
            }
        }

        fn job_with_failing_cleanup() -> (Job, Arc<FailsFirstRemoval>) {
            let registry = Arc::new(FailsFirstRemoval::default());
            let mut job = Job::released();
            job.cleaned = false;
            job.target = "dev.bytebite.code.runtime.fixture".into();
            job.registry = Some(registry.clone());
            (job, registry)
        }

        async fn assert_cleanup_retried_off_worker(registry: &FailsFirstRemoval) {
            time::timeout(Duration::from_secs(5), registry.retried.notified())
                .await
                .expect("the owned runtime was removed on retry");
            let worker = std::thread::current().id();
            let removals = registry.removals.lock().unwrap();
            assert_eq!(removals.len(), 2);
            assert!(removals.iter().all(|thread| *thread != worker));
        }

        #[tokio::test]
        async fn a_failed_async_cleanup_is_not_retried_on_the_async_worker() {
            let (mut job, registry) = job_with_failing_cleanup();
            assert!(job.cleanup_async().await.is_err());
            drop(job);
            assert_cleanup_retried_off_worker(&registry).await;
        }

        #[tokio::test]
        async fn canceling_cleanup_with_a_ready_error_retries_off_the_async_worker() {
            use std::task::{Context, Wake, Waker};

            struct CleanupReady(tokio::sync::Notify);
            impl Wake for CleanupReady {
                fn wake(self: Arc<Self>) {
                    self.0.notify_one();
                }
            }

            let (mut job, registry) = job_with_failing_cleanup();
            let mut cleanup = Box::pin(job.cleanup_async());
            let ready = Arc::new(CleanupReady(tokio::sync::Notify::new()));
            let waker = Waker::from(ready.clone());
            {
                // Hold the first removal until the caller is waiting for the blocking task.
                let _hold = registry.removals.lock().unwrap();
                assert!(
                    cleanup
                        .as_mut()
                        .poll(&mut Context::from_waker(&waker))
                        .is_pending()
                );
            }
            time::timeout(Duration::from_secs(5), ready.0.notified())
                .await
                .expect("the blocking task returned its failed cleanup");
            // Cancel on the async worker without taking the ready Job from its JoinHandle.
            drop(cleanup);
            assert_cleanup_retried_off_worker(&registry).await;
        }

        /// Counts removals, the last step of a cleanup.
        #[derive(Default)]
        struct CountsRemovals(std::sync::atomic::AtomicUsize);
        impl RuntimeRegistry for CountsRemovals {
            fn store(&self, _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn remove(&self, _: &str) -> Result<(), String> {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }
        }

        /// A Job dropped uncleaned, in every place the app drops one, cleans
        /// up before the drop returns and never panics: on an async worker
        /// (a cancelled read or a Quit that cut it), on a blocking thread, in a
        /// `block_on` of the app's runtime, on the provider admission thread's
        /// single-threaded runtime, and outside any runtime. `block_in_place`
        /// panics only when the current runtime is single-threaded, so a wrong
        /// flavor check fails here.
        #[test]
        fn an_uncleaned_job_cleans_up_wherever_it_is_dropped() {
            let job = || {
                let registry = Arc::new(CountsRemovals::default());
                let mut job = Job::released();
                job.cleaned = false;
                job.target = "dev.bytebite.code.runtime.fixture".into();
                job.registry = Some(registry.clone());
                (job, registry)
            };
            let removed =
                |registry: &CountsRemovals| registry.0.load(std::sync::atomic::Ordering::SeqCst);
            let threaded = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .build()
                .unwrap();
            let (on_worker, registry) = job();
            threaded
                .block_on(threaded.spawn(async move {
                    drop(on_worker);
                    assert_eq!(removed(&registry), 1, "on an async worker");
                }))
                .unwrap();
            let (on_blocking, registry) = job();
            threaded
                .block_on(threaded.spawn_blocking(move || {
                    drop(on_blocking);
                    assert_eq!(removed(&registry), 1, "on a blocking thread");
                }))
                .unwrap();
            let (in_block_on, registry) = job();
            let handle = threaded.handle().clone();
            std::thread::spawn(move || handle.block_on(async move { drop(in_block_on) }))
                .join()
                .unwrap();
            assert_eq!(removed(&registry), 1, "in a block_on of the app's runtime");
            let single = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            let (on_single, registry) = job();
            single.block_on(async move { drop(on_single) });
            assert_eq!(removed(&registry), 1, "on a single-threaded runtime");
            let (outside, registry) = job();
            drop(outside);
            assert_eq!(removed(&registry), 1, "outside any runtime");
        }

        /// A registry whose removal, the engine lock in the app, waits until
        /// another task on the runtime answers it.
        #[derive(Default)]
        struct RemovalWaitsForTheRuntime {
            removing: tokio::sync::Notify,
            answered: (std::sync::Mutex<bool>, std::sync::Condvar),
            /// Whether the answer came while the removal waited.
            answered_in_time: std::sync::Mutex<Option<bool>>,
        }
        impl RuntimeRegistry for RemovalWaitsForTheRuntime {
            fn store(&self, _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn remove(&self, _: &str) -> Result<(), String> {
                self.removing.notify_one();
                let (answered, signal) = &self.answered;
                let (answered, _) = signal
                    .wait_timeout_while(
                        answered.lock().unwrap(),
                        Duration::from_secs(5),
                        |answered| !*answered,
                    )
                    .unwrap();
                *self.answered_in_time.lock().unwrap() = Some(*answered);
                Ok(())
            }
        }

        /// Stop or Quit drops a provider's opening while its probe still
        /// reads (OpenCode's `debug config`, GEN-302). The probe's process is
        /// cleaned up before the dropping task goes on, so Quit still waits
        /// for it, and the cleanup holds no async worker: the runtime's only
        /// worker keeps running other tasks meanwhile.
        #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
        async fn a_probe_dropped_mid_read_is_cleaned_up_without_holding_the_worker() {
            let workspace = tempfile::tempdir().unwrap();
            let marker = workspace.path().join("pid");
            let registry = Arc::new(RemovalWaitsForTheRuntime::default());
            let answering = registry.clone();
            tokio::spawn(async move {
                answering.removing.notified().await;
                let (answered, signal) = &answering.answered;
                *answered.lock().unwrap() = true;
                signal.notify_all();
            });
            let probing = registry.clone();
            let probe_marker = marker.clone();
            let workspace_path = workspace.path().to_owned();
            // The probe is dropped on the runtime's worker, as the engine's
            // attachment task drops an opening.
            let pid = tokio::spawn(async move {
                let script = format!("echo $$ > '{}'; exec sleep 30", probe_marker.display());
                let arguments = ["-c", script.as_str()];
                let mut probe = Box::pin(crate::probe_bounded(
                    Path::new("/bin/sh"),
                    &workspace_path,
                    &arguments,
                    Some(probing as Arc<dyn RuntimeRegistry>),
                    None,
                    crate::PROBE_OUTPUT_LIMIT,
                    crate::ProcessPolicy::default(),
                    |_| "probe failed".to_owned(),
                    |_| Ok(()),
                ));
                let started = async {
                    while !std::fs::read_to_string(&probe_marker)
                        .is_ok_and(|pid| pid.ends_with('\n'))
                    {
                        time::sleep(Duration::from_millis(10)).await;
                    }
                };
                tokio::select! {
                    _ = &mut probe => panic!("the probe ended before it was dropped"),
                    _ = time::timeout(Duration::from_secs(10), started) => {}
                }
                let pid: libc::pid_t = std::fs::read_to_string(&probe_marker)
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap();
                drop(probe);
                pid
            })
            .await
            .unwrap();
            assert_eq!(
                *registry.answered_in_time.lock().unwrap(),
                Some(true),
                "the cleanup held the runtime's only worker"
            );
            // Cleaned up before the dropping task went on.
            assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "the probe still runs");
        }

        /// A process that ignores its closed input and SIGTERM, writing its
        /// shell's pid to `pid` once it runs.
        async fn stubborn_job(workspace: &Path, grace: ExitGrace) -> (Job, libc::pid_t) {
            let marker = workspace.join("pid");
            let script = format!(
                "trap '' TERM; echo $$ > '{}'; exec sleep 30",
                marker.display()
            );
            let (job, input, output) = Job::spawn_with_policy(
                Path::new("/bin/sh"),
                workspace,
                &["-c", &script],
                None,
                None,
                crate::ProcessPolicy {
                    withheld_environment: None,
                    exit_grace: Some(grace),
                },
            )
            .await
            .unwrap();
            drop(input);
            drop(output);
            let pid = time::timeout(Duration::from_secs(5), async {
                loop {
                    if let Ok(pid) = std::fs::read_to_string(&marker)
                        && pid.ends_with('\n')
                    {
                        break pid.trim().parse().unwrap();
                    }
                    time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("the job started");
            (job, pid)
        }

        /// Quit aborts a slash menu read still cleaning up after its grace.
        /// Awaiting the aborted task still waits for its process to end, so
        /// the app never exits with it alive (GEN-298, sixth outside review).
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn an_aborted_cleanup_still_ends_its_process_before_the_task_does() {
            let workspace = tempfile::tempdir().unwrap();
            let grace = ExitGrace {
                after_input_closed: Duration::from_millis(600),
                after_terminate: Duration::from_millis(300),
            };
            let (mut job, pid) = stubborn_job(workspace.path(), grace).await;
            let cleaning = tokio::spawn(async move {
                let _ = job.cleanup_async().await;
            });
            time::sleep(Duration::from_millis(100)).await;
            cleaning.abort();
            let _ = cleaning.await;
            assert_eq!(
                unsafe { libc::kill(pid, 0) },
                -1,
                "the process outlived its task"
            );
        }

        /// Cancelled work with an exit grace, such as a Claude check aborted
        /// at Quit, is asked to end with SIGTERM before the kill sweep
        /// (GEN-298, sixth outside review).
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_dropped_job_with_an_exit_grace_is_asked_to_end_first() {
            let workspace = tempfile::tempdir().unwrap();
            let marker = workspace.path().join("terminated");
            let script = format!(
                "trap 'echo term > \"{}\"; exit 0' TERM; while :; do sleep 0.05; done",
                marker.display()
            );
            let (job, input, output) = Job::spawn_with_policy(
                Path::new("/bin/sh"),
                workspace.path(),
                &["-c", &script],
                None,
                None,
                crate::ProcessPolicy {
                    withheld_environment: None,
                    exit_grace: Some(ExitGrace {
                        after_input_closed: Duration::from_secs(3),
                        after_terminate: Duration::from_secs(2),
                    }),
                },
            )
            .await
            .unwrap();
            time::sleep(Duration::from_millis(300)).await;
            drop(job);
            drop((input, output));
            assert_eq!(
                std::fs::read_to_string(&marker).ok().as_deref(),
                Some("term\n"),
                "the job was killed without being asked to end"
            );
        }

        /// A probe's child reads no input, so a probe that fails, here by
        /// printing too much, is not given the wait for its closed input
        /// before it is asked to end (GEN-298, sixth outside review).
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_failed_probe_is_not_left_its_input_wait() {
            let workspace = tempfile::tempdir().unwrap();
            let started = Instant::now();
            let result = crate::probe_bounded(
                Path::new("/bin/sh"),
                workspace.path(),
                &["-c", "head -c 70000 /dev/zero; exec sleep 30"],
                None,
                None,
                crate::PROBE_OUTPUT_LIMIT,
                crate::ProcessPolicy {
                    withheld_environment: None,
                    exit_grace: Some(ExitGrace {
                        after_input_closed: Duration::from_secs(3),
                        after_terminate: Duration::from_secs(2),
                    }),
                },
                |_| "probe failed".to_owned(),
                |_| Ok(()),
            )
            .await;
            assert_eq!(result, Err("probe failed".to_owned()));
            let took = started.elapsed();
            assert!(took < Duration::from_secs(2), "took {took:?}");
        }

        /// A root that ends while a descendant keeps its output open is told
        /// at once, to every wait and also to one started afterwards, and its
        /// identity is gone by then.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn the_root_exit_is_told_while_a_descendant_holds_the_output() {
            let workspace = tempfile::tempdir().unwrap();
            for _ in 0..10 {
                let (mut job, input, output) = Job::spawn(
                    Path::new("/bin/sh"),
                    workspace.path(),
                    // In a group of its own: launchd ends the root's group with it.
                    &["-c", "set -m; sleep 30 & read line"],
                    None,
                    None,
                )
                .await
                .unwrap();
                let exit = job.root_exit();
                let waiting = tokio::spawn({
                    let exit = exit.clone();
                    async move { exit.wait().await }
                });
                // A wait dropped and started again loses nothing.
                for _ in 0..3 {
                    assert!(
                        time::timeout(Duration::from_millis(5), exit.wait())
                            .await
                            .is_err()
                    );
                }
                drop(input);
                time::timeout(Duration::from_millis(1500), exit.wait())
                    .await
                    .expect("the exit was told");
                assert!(job.root_exited(), "told before the process was gone");
                time::timeout(Duration::from_millis(1500), waiting)
                    .await
                    .expect("every wait is told")
                    .unwrap();
                time::timeout(Duration::from_millis(500), exit.wait())
                    .await
                    .expect("a later wait is told at once");
                time::timeout(Duration::from_millis(500), job.root_exit().wait())
                    .await
                    .expect("a registration after the exit is told");
                assert!(!job.members().unwrap().is_empty(), "the descendant lives");
                drop(output);
                job.cleanup_async().await.unwrap();
            }
        }

        /// A signal refused for a process that is gone on the next search does
        /// not fail the cleanup; a process that stays does, with the reason.
        #[test]
        fn a_refused_signal_fails_the_cleanup_only_while_its_process_lives() {
            let process = Identity {
                pid: 999_999_999,
                unique_id: 1,
                pid_version: 0,
                coalition: 1,
            };
            let refuse = |_: &Identity, _: i32| Err(io::Error::from_raw_os_error(libc::EPERM));
            let mut searches = 0;
            let gone = end_members(
                || {
                    searches += 1;
                    Ok(if searches == 1 {
                        vec![process.clone()]
                    } else {
                        vec![]
                    })
                },
                refuse,
                &mut |_, _, _| {},
            );
            assert_eq!(gone, Ok(()));
            let stays = end_members(|| Ok(vec![process.clone()]), refuse, &mut |_, _, _| {});
            let error = stays.unwrap_err();
            assert!(error.contains("cleanup deadline"), "{error}");
            assert!(error.contains("not permitted"), "{error}");
        }

        /// Holds each record and the authorization, as a busy engine lock does.
        struct SlowRegistry;
        impl RuntimeRegistry for SlowRegistry {
            fn store(&self, _: &str, _: &str) -> Result<(), String> {
                std::thread::sleep(Duration::from_millis(150));
                Ok(())
            }
            fn remove(&self, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn authorize_start(
                &self,
                start: &mut dyn FnMut() -> Result<(), String>,
            ) -> Result<(), String> {
                std::thread::sleep(Duration::from_millis(150));
                start()
            }
        }

        /// Opening a provider holds no async worker: what another Session
        /// streams meanwhile keeps moving on the runtime's only one.
        #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
        async fn a_start_does_not_hold_the_worker() {
            let workspace = tempfile::tempdir().unwrap();
            let folder = workspace.path().to_owned();
            let longest = Arc::new(std::sync::Mutex::new(Duration::ZERO));
            let measured = longest.clone();
            let ticking = tokio::spawn(async move {
                let mut last = Instant::now();
                loop {
                    time::sleep(Duration::from_millis(5)).await;
                    let mut longest = measured.lock().unwrap();
                    *longest = longest.max(last.elapsed());
                    last = Instant::now();
                }
            });
            // On the worker itself, as the engine opens one.
            tokio::spawn(async move {
                let (mut job, input, output) = Job::spawn(
                    Path::new("/bin/cat"),
                    &folder,
                    &[],
                    Some(Arc::new(SlowRegistry)),
                    None,
                )
                .await
                .unwrap();
                drop((input, output));
                job.cleanup_async().await.unwrap();
            })
            .await
            .unwrap();
            ticking.abort();
            let longest = *longest.lock().unwrap();
            assert!(
                longest < Duration::from_millis(100),
                "the worker stood still for {longest:?}"
            );
        }

        /// Keeps the records of the jobs that exist, storing each slowly.
        #[derive(Default)]
        struct SlowRecords(std::sync::Mutex<BTreeSet<String>>);
        impl RuntimeRegistry for SlowRecords {
            fn store(&self, id: &str, _: &str) -> Result<(), String> {
                self.0.lock().unwrap().insert(id.into());
                std::thread::sleep(Duration::from_millis(150));
                Ok(())
            }
            fn remove(&self, id: &str) -> Result<(), String> {
                self.0.lock().unwrap().remove(id);
                Ok(())
            }
        }

        /// Quit waits for a cancelled admission's thread and nothing else, so
        /// the job of a version probe cancelled while it starts must be gone
        /// when that thread ends.
        #[test]
        fn a_start_cancelled_on_an_admission_thread_leaves_no_job_behind() {
            let workspace = tempfile::tempdir().unwrap();
            let records = Arc::new(SlowRecords::default());
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                tokio::select! {
                    biased;
                    _ = time::sleep(Duration::from_millis(50)) => {}
                    _ = Job::spawn_probe(
                        Path::new("/bin/cat"),
                        workspace.path(),
                        &[],
                        Some(records.clone()),
                        None,
                        ProcessPolicy::default(),
                    ) => panic!("the start was not cancelled"),
                }
            });
            runtime.shutdown_background();
            assert_eq!(*records.0.lock().unwrap(), BTreeSet::new());
        }

        #[tokio::test]
        async fn an_unusable_launch_value_is_refused_before_launch() {
            let workspace = tempfile::tempdir().unwrap();
            let marker = workspace.path().join("started");
            let home = workspace.path().canonicalize().unwrap();
            let args = [
                "-c",
                "printf ran > \"$1\"",
                "fixture",
                marker.to_str().unwrap(),
            ];
            for (home_environment, values) in [
                (None, &[("", "x")][..]),
                (None, &[("A=B", "x")]),
                (None, &[("A\0B", "x")]),
                (None, &[("A", "x\0y")]),
                // A value must not replace the provider directory checked at launch.
                (
                    Some(("PROVIDER_HOME", home.as_path())),
                    &[("PROVIDER_HOME", "/tmp")],
                ),
            ] {
                let launch = Job::spawn_with_environment(
                    Path::new("/bin/sh"),
                    workspace.path(),
                    &args,
                    None,
                    home_environment,
                    values,
                )
                .await;
                let refusal = match launch {
                    Err(error) => error,
                    Ok((mut job, input, mut output)) => {
                        use tokio::io::AsyncReadExt;
                        drop(input);
                        let _ = time::timeout(
                            Duration::from_secs(5),
                            output.read_to_end(&mut Vec::new()),
                        )
                        .await;
                        job.cleanup_async().await.unwrap();
                        panic!("{values:?} was launched");
                    }
                };
                assert!(
                    refusal.starts_with("Provider launch environment"),
                    "{values:?}: {refusal}"
                );
                assert!(!marker.exists());
            }
        }
    }
}
#[cfg(target_os = "macos")]
pub use mac::{Input, Job, Output};
#[cfg(target_os = "macos")]
pub use mac::{launcher, remote_pty_watchdog};
#[cfg(windows)]
pub use windows::{Input, Job, Output, launcher};

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod unsupported {
    use super::*;
    // Never constructed. Callers close a runtime's input by dropping it, so the
    // stand-in is a writer that also has a destructor.
    pub type Input = tokio::io::DuplexStream;
    pub type Output = tokio::io::Empty;
    pub struct Job {
        pub root: Identity,
    }
    impl Job {
        pub async fn spawn(
            _: &Path,
            _: &Path,
            _: &[&str],
            _: Option<Arc<dyn RuntimeRegistry>>,
            _: Option<(&str, &Path)>,
        ) -> Result<(Self, Input, Output), String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub async fn spawn_with_policy(
            _: &Path,
            _: &Path,
            _: &[&str],
            _: Option<Arc<dyn RuntimeRegistry>>,
            _: Option<(&str, &Path)>,
            _: ProcessPolicy,
        ) -> Result<(Self, Input, Output), String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub async fn spawn_with_environment(
            _: &Path,
            _: &Path,
            _: &[&str],
            _: Option<Arc<dyn RuntimeRegistry>>,
            _: Option<(&str, &Path)>,
            _: &[(&str, &str)],
        ) -> Result<(Self, Input, Output), String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub async fn spawn_probe(
            _: &Path,
            _: &Path,
            _: &[&str],
            _: Option<Arc<dyn RuntimeRegistry>>,
            _: Option<(&str, &Path)>,
            _: ProcessPolicy,
        ) -> Result<(Self, Input, Output), String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub async fn spawn_request(
            _: &Path,
            _: &Path,
            _: &[&str],
            _: Arc<dyn RuntimeRegistry>,
            _: Option<(&str, &Path)>,
            _: ProcessPolicy,
        ) -> Result<(Self, Input, Output), String> {
            Err("Provider runtime ownership is only supported on macOS".into())
        }
        pub(super) async fn spawn_captured_probe(
            _: &Path,
            _: &Path,
            _: &[&str],
            _: Option<Arc<dyn RuntimeRegistry>>,
            _: Option<(&str, &Path)>,
            _: &[(&str, &str)],
        ) -> Result<(Self, Input, Output), String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub fn version_status(&self) -> Result<VersionStatus, String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub fn reap(_: &str) -> Result<(), String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub fn reap_with_observer(
            _: &str,
            _: &mut dyn FnMut(&Identity, i32, SignalOutcome),
        ) -> Result<(), String> {
            Err("Provider runtime ownership is currently supported only on macOS".into())
        }
        pub fn members(&self) -> Result<Vec<Identity>, String> {
            Ok(vec![])
        }
        pub fn root_exited(&self) -> bool {
            true
        }
        pub fn root_exit(&self) -> RootExit {
            RootExit::new(|| Err(std::io::ErrorKind::Unsupported.into()), || true)
        }
        pub fn set_exit_grace(&mut self, _: Option<ExitGrace>) {}
        pub fn latest_stderr_line(&self) -> Option<String> {
            None
        }
        pub async fn failure_detail(&mut self) -> Option<String> {
            None
        }
        pub fn cleanup(&mut self) -> Result<(), String> {
            Ok(())
        }
        pub async fn cleanup_async(&mut self) -> Result<(), String> {
            self.cleanup()
        }
    }
    pub fn launcher() -> Result<(), String> {
        Err("Provider runtime ownership is currently supported only on macOS".into())
    }
}
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub use unsupported::launcher;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub use unsupported::{Input, Job, Output};

/// Pass private input on stdin and collect bounded stdout after an owned
/// one-shot process has exited. Stderr uses the launcher's discarded stream.
#[allow(clippy::too_many_arguments)]
pub async fn request(
    executable: &Path,
    workspace: &Path,
    arguments: &[&str],
    registry: Arc<dyn RuntimeRegistry>,
    home_environment: Option<(&str, &Path)>,
    policy: ProcessPolicy,
    prompt: &str,
    output_limit: u64,
) -> Result<Vec<u8>, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let (mut job, mut input, output) = Job::spawn_request(
        executable,
        workspace,
        arguments,
        registry,
        home_environment,
        policy,
    )
    .await?;
    let result = async {
        let mut bytes = Vec::new();
        let send = async move {
            input.write_all(prompt.as_bytes()).await?;
            input.shutdown().await
        };
        let mut output = output.take(output_limit.saturating_add(1));
        tokio::try_join!(send, output.read_to_end(&mut bytes))
            .map_err(|error| format!("Could not exchange one-shot provider output: {error}"))?;
        if bytes.len() as u64 > output_limit {
            return Err("Provider response exceeds the output limit".into());
        }
        let status = job.version_status()?;
        if !status.success || status.error.is_some() {
            return Err("Provider could not complete generation".into());
        }
        Ok(bytes)
    }
    .await;
    let cleanup = job.cleanup_async().await;
    let bytes = result.map_err(|error| with_cleanup_error(error, &cleanup))?;
    cleanup.map(|()| bytes)
}
