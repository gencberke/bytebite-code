//! Windows runtime ownership (platform seam 1): each owned runtime is one Job
//! Object. The provider is created suspended and already inside its job, its
//! ownership record is committed, and only then is it allowed to run.
//!
//! What holds, and how it differs from macOS:
//!
//! - Every descendant is owned. The job allows no breakaway, so a process the
//!   provider starts lands in the same job. Work the provider asks an outside
//!   broker to start (WMI, a COM server, a service) is not its descendant.
//!   A browser the provider opens through the shell (`ShellExecuteEx`, as a
//!   sign-in does) is usually created by the provider's own process, so it
//!   joins the job and is ended with it, unless an already running browser
//!   takes the hand-off. That is a known limit of this implementation and an
//!   open question for sign-in, not solved here.
//! - Nothing outlives a crash. The job ends every member when its last handle
//!   closes (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), and the app creates the
//!   only handle. The job is named so `reap` can find it at the next start.
//!   The name's random part is not a control: any process of the same user,
//!   the provider included, can enumerate named objects, open the job, change
//!   its limits, and so keep it and its members alive past a crash of the
//!   app. The job is not a trust boundary against the provider; it bounds the
//!   lifetime of a cooperating one. `reap` at the next start ends a job still
//!   alive.
//! - An identity survives PID reuse: a process is its PID with its creation
//!   time. `Identity::unique_id` is the creation time in 100 ns units since
//!   1601, `pid_version` is always 0 (Windows has no such number), and
//!   `coalition` is the job's id: 64 of the random bits of the job's name, as
//!   Windows numbers no job. It is the same for every member, unique to the
//!   job, and found again from the record.
//! - A job is asked to end before it is ended only through its input:
//!   `cleanup_async` waits `ExitGrace::after_input_closed` for the root to
//!   exit by itself and then terminates the whole job. Windows has no request
//!   to end for a process without a window (no SIGTERM), so
//!   `ExitGrace::after_terminate` is not used, and a job dropped uncleaned is
//!   terminated at once even when it has an exit grace.
//! - Transport: the provider's stdin, stdout and stderr are pipes whose far
//!   end only it holds; it inherits exactly those three handles.
//! - Only a native executable is started, never `cmd.exe` or a batch file. A
//!   provider installed as a Node script is started as `node.exe` on that
//!   script, as npm's shim would start it: Node is the root, and what the
//!   script starts is its descendant on the same three handles.
//! - A live process locks its working folder: the workspace cannot be renamed
//!   or deleted while a runtime works in it.
//! - Paths reach the provider in their plain spelling (`C:\…`), never in the
//!   verbatim form (`\\?\C:\…`) `canonicalize` gives, which many programs
//!   cannot take as their own working folder or home (`path_spelling`).
use super::*;
use crate::stderr_tail::StderrCapture;
use sphyrna_contracts::path_spelling;
use std::{
    collections::{BTreeMap, hash_map::RandomState},
    ffi::{OsStr, OsString, c_void},
    hash::BuildHasher,
    io,
    marker::PhantomData,
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    pin::Pin,
    ptr::{null, null_mut},
    sync::{
        Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll},
    time::{Duration, Instant},
};
use tokio::{
    io::AsyncWrite,
    net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA,
        FILETIME, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, HANDLE_FLAG_INHERIT,
        INVALID_HANDLE_VALUE, SetHandleInformation, WAIT_OBJECT_0,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FILE_WRITE_ATTRIBUTES, OPEN_EXISTING,
    },
    System::{
        JobObjects::{
            CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
            JobObjectExtendedLimitInformation, OpenJobObjectW, QueryInformationJobObject,
            SetInformationJobObject, TerminateJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
            DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
            GetProcessTimes, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
            OpenProcess, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
            PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW,
            UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
};

/// `JOB_OBJECT_QUERY` and `JOB_OBJECT_TERMINATE`, the job rights `reap` needs.
const JOB_QUERY_AND_TERMINATE: u32 = 0x0004 | 0x0008;
/// Every job this crate creates is named `Local\ByteBiteCode.Runtime.` then
/// the app's PID, a counter and 32 random hexadecimal digits, dot-separated.
const JOB_NAME_PREFIX: &str = "Local\\ByteBiteCode.Runtime.";
/// The exit code of a process the cleanup ended.
const TERMINATED_EXIT_CODE: u32 = 1;
/// What the reap observer is told was sent: the whole job was terminated,
/// the counterpart of SIGKILL.
const TERMINATED_SIGNAL: i32 = 9;
/// How long cleanup waits for the job to report no running process.
const CLEANUP_LIMIT: Duration = Duration::from_secs(2);
/// How long `version_status` waits for a root whose output already ended.
const STATUS_LIMIT: Duration = Duration::from_secs(2);
/// How often cleanup checks whether the terminated job is empty.
const EXIT_POLL: Duration = Duration::from_millis(5);
/// The longest command line `CreateProcessW` accepts, its NUL included.
const COMMAND_LINE_LIMIT: usize = 32_767;

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// The provider's stdin. Shutting it down closes the pipe, which the
/// provider reads as the end of its input; so does dropping it.
#[derive(Debug)]
pub struct Input(Option<NamedPipeServer>);
/// The provider's stdout.
pub type Output = NamedPipeServer;

impl AsyncWrite for Input {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        match &mut self.get_mut().0 {
            Some(pipe) => Pin::new(pipe).poll_write(context, bytes),
            None => Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        match &mut self.get_mut().0 {
            Some(pipe) => Pin::new(pipe).poll_flush(context),
            None => Poll::Ready(Ok(())),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let input = self.get_mut();
        if let Some(pipe) = &mut input.0 {
            std::task::ready!(Pin::new(pipe).poll_flush(context))?;
        }
        // A write still in flight completes before the pipe closes: dropping
        // the pipe cancels only its reads.
        input.0 = None;
        Poll::Ready(Ok(()))
    }
}

/// The durable record of one job. Its fields differ from the macOS record,
/// so a record of the other platform is refused as invalid.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Token {
    job: String,
    root: Option<Identity>,
}

enum JobMode {
    Protocol,
    Probe,
    /// A probe whose stderr is its stdout pipe, so both read as one stream.
    JoinedProbe,
    Request,
    Installer,
}

pub struct Job {
    pub root: Identity,
    /// The job's name, also the id of its record in the registry.
    name: String,
    /// `None` once cleaned up, or for a reaped record whose job was gone.
    /// Shared only with a reading of the job's resource use, for its length.
    job: Option<Arc<OwnedHandle>>,
    /// The root process. Holding it keeps its PID from being reused.
    process: Option<OwnedHandle>,
    cleaned: bool,
    registry: Option<Arc<dyn RuntimeRegistry>>,
    stderr: Option<StderrCapture>,
    /// `cleanup_async` failed, so Drop on a single-threaded runtime
    /// retries on a blocking thread.
    retry_off_worker: bool,
    /// How long `cleanup_async` lets the root end by itself (GEN-298).
    exit_grace: Option<ExitGrace>,
}

fn no_identity() -> Identity {
    Identity {
        pid: 0,
        unique_id: 0,
        pid_version: 0,
        coalition: 0,
    }
}

impl Job {
    fn record(&self) -> Result<(), String> {
        if let Some(registry) = &self.registry {
            let token = Token {
                job: self.name.clone(),
                root: Some(self.root.clone()),
            };
            registry.store(
                &self.name,
                &serde_json::to_string(&token).map_err(|e| e.to_string())?,
            )?;
        }
        Ok(())
    }
    pub fn reap(token: &str) -> Result<(), String> {
        Self::reap_with_observer(token, &mut |_, _, _| {})
    }
    /// End what a record names, if its job still exists. The job is found by
    /// its name, never by a PID, so a process that reuses a recorded PID is
    /// never touched. A job that no longer exists was ended by the kernel
    /// when its last handle closed.
    pub fn reap_with_observer(
        token: &str,
        observer: &mut dyn FnMut(&Identity, i32, SignalOutcome),
    ) -> Result<(), String> {
        let token: Token = serde_json::from_str(token)
            .map_err(|e| format!("Invalid owned runtime record: {e}"))?;
        if !valid_job_name(&token.job) {
            return Err("Invalid owned runtime identity".into());
        }
        let name = wide(OsStr::new(&token.job));
        // SAFETY: `name` is NUL-terminated and outlives the call.
        let raw = unsafe { OpenJobObjectW(JOB_QUERY_AND_TERMINATE, 0, name.as_ptr()) };
        if raw.is_null() {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) {
                Ok(())
            } else {
                Err(format!("Could not inspect owned Provider work: {error}"))
            };
        }
        // SAFETY: a non-null result is a new handle that nothing else owns.
        let job = unsafe { OwnedHandle::from_raw_handle(raw) };
        // A still running process with the recorded identity must be in the
        // named job; otherwise the name is not this record's job.
        if let Some(root) = &token.root
            && let Ok(Some(process)) = open_process(root.pid)
            && !exited(&process)
            && creation_time(&process).is_ok_and(|created| created == root.unique_id)
            && !in_job(&process, &job).map_err(|e| e.to_string())?
        {
            return Err("Invalid owned runtime identity".into());
        }
        let mut job = Self {
            root: token.root.unwrap_or_else(no_identity),
            name: token.job,
            job: Some(Arc::new(job)),
            process: None,
            cleaned: false,
            registry: None,
            stderr: None,
            retry_off_worker: false,
            exit_grace: None,
        };
        job.cleanup_with_observer(observer)
    }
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
    /// Like `spawn`, and also set each of `values` in the child's
    /// environment after the inherited environment; names compare without
    /// case. A value may not replace `home_environment`'s checked directory.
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
    /// Like `spawn_probe`, with the child's stderr written into the same pipe
    /// as its stdout, in the order it writes them. This takes the place of the
    /// `exec "$0" "$@" 2>&1` shell line macOS uses, since no shell is started
    /// here.
    pub(crate) async fn spawn_joined_probe(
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
            JobMode::JoinedProbe,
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
    /// Capture progress and the exit status of an owned installer without stdin.
    pub async fn spawn_installer(
        executable: &Path,
        directory: &Path,
        arguments: &[&str],
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Result<(Self, Input, Output), String> {
        Self::spawn_mode(
            executable,
            directory,
            arguments,
            Some(registry),
            None,
            &[],
            JobMode::Installer,
            ProcessPolicy::default(),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn spawn_mode(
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
        let (program, script) = program(executable, path_environment.as_deref())?;
        check_executable(&program)?;
        let arguments: Vec<&str> = script
            .iter()
            .map(String::as_str)
            .chain(arguments.iter().copied())
            .collect();
        let command_line = command_line(&program, &arguments)?;
        let directory = wide_path(
            &path_spelling::plain(workspace.to_path_buf()),
            "working folder",
        )?;
        let environment = environment_block(
            policy.withheld_environment,
            path_environment,
            home_environment,
            values,
        )?;
        let transport = |e: io::Error| format!("Could not open private Provider transport: {e}");
        // The pipes are connected before the provider exists, so nothing
        // but this process and the provider can hold either end.
        let input = matches!(mode, JobMode::Protocol | JobMode::Request)
            .then(|| Pipe::create(Direction::ToProvider))
            .transpose()
            .map_err(transport)?;
        let output = Pipe::create(Direction::FromProvider).map_err(transport)?;
        let stderr = matches!(mode, JobMode::Protocol | JobMode::Installer)
            .then(|| Pipe::create(Direction::FromProvider))
            .transpose()
            .map_err(transport)?;
        for pipe in input.iter().chain([&output]).chain(stderr.iter()) {
            pipe.server.connect().await.map_err(transport)?;
        }
        let (input_server, child_input) = match input {
            Some(pipe) => (Some(pipe.server), pipe.client),
            None => (None, null_device(false).map_err(transport)?),
        };
        let (output_server, child_output) = (output.server, output.client);
        let (stderr_server, child_error) = match stderr {
            Some(pipe) => (Some(pipe.server), pipe.client),
            // A second handle to the same pipe end: the child inherits each
            // handle once, and both of its streams write into one pipe.
            None if matches!(mode, JobMode::JoinedProbe) => {
                (None, child_output.try_clone().map_err(transport)?)
            }
            None => (None, null_device(true).map_err(transport)?),
        };
        let name = job_name();
        let job_handle = create_job(&name)?;
        let launch = create_suspended(
            &program,
            command_line,
            &environment,
            &directory,
            &job_handle,
            [&child_input, &child_output, &child_error],
        )
        .map_err(|e| format!("Could not start {}: {e}", program.display()))?;
        // The provider has its own copies; ours would keep its input open
        // and its output from ending.
        drop((child_input, child_output, child_error));
        let created = creation_time(&launch.process);
        let mut job = Self {
            root: Identity {
                pid: launch.pid,
                ..no_identity()
            },
            name,
            job: Some(Arc::new(job_handle)),
            process: Some(launch.process),
            cleaned: false,
            registry,
            stderr: None,
            retry_off_worker: false,
            // A probe's or installer's child reads no input, so closing ours
            // asks it nothing: it is ended at once instead (GEN-298).
            exit_grace: policy.exit_grace.map(|grace| match mode {
                JobMode::Protocol | JobMode::Request => grace,
                JobMode::Probe | JobMode::JoinedProbe | JobMode::Installer => ExitGrace {
                    after_input_closed: Duration::ZERO,
                    ..grace
                },
            }),
        };
        // From here every early return drops `job`, which terminates the
        // still suspended provider and removes its record.
        let created =
            created.map_err(|e| format!("Provider runtime kernel identity is unavailable: {e}"))?;
        job.root = Identity {
            pid: launch.pid,
            unique_id: created,
            pid_version: 0,
            coalition: job_coalition(&job.name),
        };
        if let Some(handle) = &job.job {
            register_owned_job(job.root.coalition, handle);
        }
        job.record()?;
        job.stderr = stderr_server.map(StderrCapture::start);
        let thread = launch.thread;
        // The irrevocable start decision, serialized with engine refusal.
        let mut start = || resume(&thread);
        match &job.registry {
            Some(registry) => registry.authorize_start(&mut start)?,
            None => start()?,
        }
        Ok((job, Input(input_server), output_server))
    }
    pub fn members(&self) -> Result<Vec<Identity>, String> {
        let Some(job) = &self.job else {
            return Ok(vec![]);
        };
        members(job, job_coalition(&self.name))
            .map_err(|e| format!("Could not inspect owned Provider work: {e}"))
    }
    /// How the root exited. Its output has ended by now, and its exit
    /// follows within moments; a root still running after `STATUS_LIMIT`
    /// has no status yet. On a multi-threaded runtime the wait leaves the
    /// async worker it runs on; otherwise it waits on the calling thread.
    pub fn version_status(&self) -> Result<VersionStatus, String> {
        let process = self
            .process
            .as_ref()
            .ok_or("Could not read Provider version exit status: no process")?;
        let exited = match tokio::runtime::Handle::try_current() {
            Ok(runtime)
                if matches!(
                    runtime.runtime_flavor(),
                    tokio::runtime::RuntimeFlavor::MultiThread
                ) =>
            {
                tokio::task::block_in_place(|| wait(process, STATUS_LIMIT))
            }
            _ => wait(process, STATUS_LIMIT),
        };
        if !exited {
            return Err(
                "Could not read Provider version exit status: the process is still running".into(),
            );
        }
        let mut code = 0u32;
        // SAFETY: `process` is a live process handle with query access and
        // `code` is a valid place for the result.
        if unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) } == 0 {
            return Err(format!(
                "Could not read Provider version exit status: {}",
                io::Error::last_os_error()
            ));
        }
        Ok(VersionStatus {
            success: code == 0,
            error: None,
        })
    }
    pub fn root_exited(&self) -> bool {
        self.process
            .as_ref()
            .is_none_or(|process| wait(process, Duration::ZERO))
    }
    /// Replace the exit grace the job was launched with. `None` ends it at
    /// once.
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
    /// `cleanup` on a blocking thread, so its waits do not hold an async
    /// worker. The job is moved there and back. A job with an exit grace
    /// first gets `after_input_closed` to end by itself.
    ///
    /// Dropped before the cleanup finishes, as when Quit aborts the task
    /// awaiting it, this still waits for it (GEN-298).
    pub async fn cleanup_async(&mut self) -> Result<(), String> {
        if self.cleaned {
            return Ok(());
        }
        let mut job = std::mem::replace(self, Self::released());
        let mut cleaning = Cleaning(Some(tokio::task::spawn_blocking(move || {
            if let Some(grace) = job.exit_grace {
                job.let_exit(grace);
            }
            let result = job.cleanup();
            // The caller can be canceled after this task completes, before taking the Job.
            job.retry_off_worker = result.is_err();
            (job, result)
        })));
        let handle = cleaning.0.as_mut().expect("the cleanup just started");
        let finished = handle.await;
        cleaning.0 = None;
        let (job, result) =
            finished.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()));
        *self = job;
        result
    }
    /// An already cleaned job that owns nothing; it stands in while the
    /// real job is cleaned on a blocking thread.
    fn released() -> Self {
        Self {
            root: no_identity(),
            name: String::new(),
            job: None,
            process: None,
            cleaned: true,
            registry: None,
            stderr: None,
            retry_off_worker: false,
            exit_grace: None,
        }
    }
    /// Let the root end by itself within the grace, its input already
    /// closed by the caller. The job is terminated afterwards either way;
    /// `after_terminate` has no counterpart here (see the module comment).
    fn let_exit(&self, grace: ExitGrace) {
        if let Some(process) = &self.process {
            wait(process, grace.after_input_closed);
        }
    }
    fn cleanup_with_observer(
        &mut self,
        observer: &mut dyn FnMut(&Identity, i32, SignalOutcome),
    ) -> Result<(), String> {
        if self.cleaned {
            return Ok(());
        }
        if let Some(job) = &self.job {
            if let Ok(owned) = members(job, job_coalition(&self.name)) {
                for process in &owned {
                    observer(process, TERMINATED_SIGNAL, SignalOutcome::Sent);
                }
            }
            end_job(job)?;
        }
        if let Some(registry) = &self.registry {
            registry.remove(&self.name)?;
        }
        self.stderr.take();
        self.cleaned = true;
        self.job = None;
        Ok(())
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if self.cleaned {
            return;
        }
        // As on macOS: a job is dropped uncleaned when the work that owned it
        // was cancelled, or after a failed `cleanup_async`. Its waits and
        // registry write never hold an async worker. Should the cleanup
        // fail, closing the job handle below still ends every member, and
        // the record stays for the next start.
        match tokio::runtime::Handle::try_current() {
            Ok(runtime)
                if matches!(
                    runtime.runtime_flavor(),
                    tokio::runtime::RuntimeFlavor::MultiThread
                ) =>
            {
                let _ = tokio::task::block_in_place(|| self.cleanup());
            }
            Ok(runtime) if self.retry_off_worker => {
                let mut job = std::mem::replace(self, Self::released());
                job.retry_off_worker = false;
                runtime.spawn_blocking(move || drop(job));
            }
            _ => {
                let _ = self.cleanup();
            }
        }
    }
}
/// A job's cleanup moved to a blocking thread, which a dropped
/// `cleanup_async` waits for.
struct Cleaning(Option<tokio::task::JoinHandle<(Job, Result<(), String>)>>);
impl Drop for Cleaning {
    fn drop(&mut self) {
        let Some(handle) = self.0.take() else { return };
        if handle.is_finished() {
            return;
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current()
            && matches!(
                runtime.runtime_flavor(),
                tokio::runtime::RuntimeFlavor::MultiThread
            )
        {
            let _ = tokio::task::block_in_place(|| runtime.block_on(handle));
        }
        // A single-threaded runtime cannot wait here without stopping the
        // tasks the cleanup may need; the cleanup finishes on its own thread.
    }
}

pub fn launcher() -> Result<(), String> {
    Err("Windows starts providers without bytebite-code-launcher".into())
}

/// Refuse environment values that cannot be set as given, before anything
/// launches, and any value that would replace the provider directory
/// checked at launch. Windows compares variable names without case.
fn check_launch_values(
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
        if home_environment.is_some_and(|(home, _)| {
            variable_key(OsStr::new(home)) == variable_key(OsStr::new(key))
        }) {
            return Err(format!(
                "Provider launch environment {key} would replace the provider directory"
            ));
        }
    }
    Ok(())
}

/// What is started for `executable`: the executable itself, or, for a Node
/// script, `node.exe` with the script's plain path as its first argument, as
/// npm's shim starts it (`node_script`). `node.exe` is looked up in `path`,
/// the PATH the provider gets. Node is then the job's root and the provider
/// its child, owned like any descendant, on the same standard handles.
fn program(executable: &Path, path: Option<&OsStr>) -> Result<(PathBuf, Option<String>), String> {
    if !crate::node_script::is_script(executable) {
        return Ok((executable.to_path_buf(), None));
    }
    check_name(executable)?;
    let script = path_spelling::plain(executable.to_path_buf());
    let path: Vec<PathBuf> = path
        .map(|path| std::env::split_paths(path).collect())
        .unwrap_or_default();
    let node = crate::node_script::node_for_script(&script, &path).ok_or_else(|| {
        format!(
            "{} is a Node script and Node.js was not found beside its npm shim or in PATH. \
             Install Node.js and retry.",
            script.display()
        )
    })?;
    let script = script
        .into_os_string()
        .into_string()
        .map_err(|_| "The provider script path is not valid text".to_string())?;
    Ok((node, Some(script)))
}

/// A file the provider start names must be a full path, as Win32 reads it: a
/// NUL would cut the name short, Win32 drops a final dot or space, so
/// `tool.cmd.` would run `tool.cmd`, and a bare name would be looked up in
/// the app's own folder and the current folder first.
fn check_name(executable: &Path) -> Result<(), String> {
    let name = executable.as_os_str().encode_wide().collect::<Vec<u16>>();
    if name.contains(&0) {
        return Err("The provider executable path contains a NUL character".into());
    }
    if !executable.is_absolute() {
        return Err(format!(
            "Provider executable {} is not a full path",
            executable.display()
        ));
    }
    let altered = name
        .last()
        .is_some_and(|last| b". \\/".map(u16::from).contains(last));
    if altered {
        return Err(format!(
            "Provider executable {} ends in a character Windows drops from a file name",
            executable.display()
        ));
    }
    Ok(())
}

/// Only a native executable named by its full path is started. `CreateProcessW`
/// runs a batch file through `cmd.exe`, which reparses its arguments, so
/// anything but `.exe` is refused rather than run. The check is an allow-list
/// on the name as Win32 will read it (`check_name`).
fn check_executable(executable: &Path) -> Result<(), String> {
    check_name(executable)?;
    let extension = executable.extension().and_then(OsStr::to_str);
    if extension.is_some_and(|extension| extension.eq_ignore_ascii_case("exe")) {
        return Ok(());
    }
    if extension.is_some_and(|extension| {
        extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
    }) {
        return Err(format!(
            "{} is a batch script, which Windows can only run through cmd.exe. Use the provider's own executable.",
            executable.display()
        ));
    }
    Err(format!(
        "Provider executable {} is not a Windows executable (.exe)",
        executable.display()
    ))
}

/// A NUL-terminated UTF-16 copy of `value`.
fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain([0]).collect()
}

fn wide_path(path: &Path, what: &str) -> Result<Vec<u16>, String> {
    if path.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err(format!("The provider {what} contains a NUL character"));
    }
    Ok(wide(path.as_os_str()))
}

/// The command line `CommandLineToArgvW` and the C runtime split back into
/// exactly `executable` and `arguments`; no shell sees it.
fn command_line(executable: &Path, arguments: &[&str]) -> Result<Vec<u16>, String> {
    let mut line: Vec<u16> = Vec::new();
    // The program name ends at its closing quote; Windows paths contain none.
    line.push(u16::from(b'"'));
    line.extend(executable.as_os_str().encode_wide());
    line.push(u16::from(b'"'));
    for argument in arguments {
        if argument.contains('\0') {
            return Err("A provider launch argument contains a NUL byte".into());
        }
        line.push(u16::from(b' '));
        append_argument(&mut line, argument);
    }
    if line.len() >= COMMAND_LINE_LIMIT {
        return Err("Provider launch arguments exceed the Windows command-line limit".into());
    }
    line.push(0);
    Ok(line)
}

/// Quote one argument: backslashes are literal except before a quote, where
/// they and the quote are escaped, and before the closing quote.
fn append_argument(line: &mut Vec<u16>, argument: &str) {
    let quoted = argument.is_empty() || argument.contains([' ', '\t', '\n', '\x0b', '"']);
    if !quoted {
        line.extend(argument.encode_utf16());
        return;
    }
    let backslash = u16::from(b'\\');
    let quote = u16::from(b'"');
    line.push(quote);
    let mut backslashes = 0;
    for unit in argument.encode_utf16() {
        if unit == backslash {
            backslashes += 1;
        } else {
            if unit == quote {
                line.extend(std::iter::repeat_n(backslash, backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(unit);
    }
    line.extend(std::iter::repeat_n(backslash, backslashes));
    line.push(quote);
}

/// A variable name as Windows compares it: without case.
fn variable_key(name: &OsStr) -> Vec<u16> {
    name.encode_wide()
        .map(|unit| {
            char::from_u32(unit.into())
                .and_then(|character| {
                    let mut upper = character.to_uppercase();
                    match (upper.next(), upper.next()) {
                        (Some(single), None) => u16::try_from(u32::from(single)).ok(),
                        _ => None,
                    }
                })
                .unwrap_or(unit)
        })
        .collect()
}

/// The child's environment block: the app's environment without what the
/// policy withheld, then the provider PATH, the checked provider directory
/// and the given values, each replacing a variable of the same name in any
/// case. Sorted by name without case, as `CreateProcessW` expects.
///
/// Names have no case on Windows, so the policy is asked about each
/// inherited name in upper case: a policy written for `CLAUDECODE` also
/// withholds `claudecode`.
fn environment_block(
    withheld: Option<fn(&OsStr) -> bool>,
    path_environment: Option<OsString>,
    home_environment: Option<(&str, &Path)>,
    values: &[(&str, &str)],
) -> Result<Vec<u16>, String> {
    use std::os::windows::ffi::OsStringExt;
    let mut environment: BTreeMap<Vec<u16>, (OsString, OsString)> = BTreeMap::new();
    let mut set = |name: OsString, value: OsString| {
        environment.insert(variable_key(&name), (name, value));
    };
    for (name, value) in std::env::vars_os() {
        let upper = OsString::from_wide(&variable_key(&name));
        if !withheld.is_some_and(|withheld| withheld(&upper)) {
            set(name, value);
        }
    }
    if let Some(path) = path_environment {
        set("PATH".into(), path);
    }
    if let Some((key, home)) = home_environment {
        set(key.into(), provider_directory(home)?.into_os_string());
    }
    for (key, value) in values {
        set((*key).into(), (*value).into());
    }
    let mut block: Vec<u16> = Vec::new();
    for (name, value) in environment.values() {
        block.extend(name.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// The configured provider directory, rechecked immediately before the
/// launch: it must still be a folder that is its own canonical path, given in
/// the verbatim spelling `canonicalize` returns or in the plain one. The
/// provider gets the plain spelling (see `path_spelling::plain`).
fn provider_directory(home: &Path) -> Result<PathBuf, String> {
    if home.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err("The configured provider directory contains a NUL character".into());
    }
    path_spelling::canonical(home)
        .ok()
        .filter(|resolved| resolved.is_dir())
        .filter(|plain| plain == home || plain.canonicalize().is_ok_and(|again| again == home))
        .ok_or_else(|| {
            "The configured provider directory is missing or has changed. Restore it and retry."
                .into()
        })
}

/// A name nobody else can predict: the app's PID, a counter, and 128 bits
/// keyed by the process's random hashing seed.
fn unpredictable_name(prefix: &str) -> String {
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let seed = RandomState::new();
    format!(
        "{prefix}{pid}.{sequence}.{:016x}{:016x}",
        seed.hash_one((pid, sequence, 0u8)),
        seed.hash_one((pid, sequence, 1u8))
    )
}

fn job_name() -> String {
    unpredictable_name(JOB_NAME_PREFIX)
}

/// The jobs this process owns by their coalition, so resource use can find
/// a job from the number the engine keeps (platform seam 2). Only a weak
/// reference is kept: the `Job` alone keeps its job alive, and closing its
/// handle still ends every member.
static OWNED_JOBS: Mutex<BTreeMap<u64, Weak<OwnedHandle>>> = Mutex::new(BTreeMap::new());

fn owned_jobs() -> std::sync::MutexGuard<'static, BTreeMap<u64, Weak<OwnedHandle>>> {
    // The map holds no invariant a panic could break halfway.
    let mut jobs = OWNED_JOBS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    jobs.retain(|_, job| job.strong_count() > 0);
    jobs
}

fn register_owned_job(coalition: u64, job: &Arc<OwnedHandle>) {
    owned_jobs().insert(coalition, Arc::downgrade(job));
}

/// The live job with this coalition, if this process owns it. Holding the
/// result keeps the job's handle open for as long as it is held, so a
/// reading drops it at once.
pub(crate) fn owned_job(coalition: u64) -> Option<Arc<OwnedHandle>> {
    owned_jobs().get(&coalition)?.upgrade()
}

/// The job's id, reported as `Identity::coalition`: the last 64 random bits
/// of its name, so it is unique to the job and found again from the record.
/// Never 0, which a record without a known coalition reports.
fn job_coalition(name: &str) -> u64 {
    let digits = name.rsplit('.').next().unwrap_or_default();
    let last = digits
        .get(digits.len().saturating_sub(16)..)
        .unwrap_or_default();
    u64::from_str_radix(last, 16).unwrap_or_default().max(1)
}

/// Only a name this crate could have created is opened by `reap`.
fn valid_job_name(name: &str) -> bool {
    name.strip_prefix(JOB_NAME_PREFIX).is_some_and(|rest| {
        !rest.is_empty()
            && rest.len() <= 96
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'.')
    })
}

fn create_job(name: &str) -> Result<OwnedHandle, String> {
    let wide_name = wide(OsStr::new(name));
    // SAFETY: `wide_name` is NUL-terminated and outlives the call; null
    // attributes give a handle no child inherits.
    let raw = unsafe { CreateJobObjectW(null(), wide_name.as_ptr()) };
    if raw.is_null() {
        return Err(format!(
            "Could not create Provider runtime ownership: {}",
            io::Error::last_os_error()
        ));
    }
    // SAFETY: no call since `CreateJobObjectW` has changed the last error.
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: a non-null result is a new handle that nothing else owns.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    if existed {
        return Err("Provider runtime ownership name is already in use".into());
    }
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // No breakaway flag: nothing the provider starts can leave the job. A
    // crashing member ends without an error dialog nobody asked for.
    limits.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    // SAFETY: `limits` is a valid value of the class named, of the size given.
    let set = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast::<c_void>(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if set == 0 {
        return Err(format!(
            "Could not create Provider runtime ownership: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(job)
}

#[derive(Clone, Copy)]
enum Direction {
    ToProvider,
    FromProvider,
}

/// One stream: our overlapped end, and the provider's synchronous end, which
/// it alone receives.
struct Pipe {
    server: NamedPipeServer,
    client: OwnedHandle,
}
impl Pipe {
    fn create(direction: Direction) -> io::Result<Self> {
        let name = unpredictable_name("\\\\.\\pipe\\bytebite-code-runtime-");
        let ours_reads = matches!(direction, Direction::FromProvider);
        // The first and only instance of an unpredictable name: should
        // another process connect before ours, our open fails, not the
        // isolation.
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .max_instances(1)
            .pipe_mode(PipeMode::Byte)
            .access_inbound(ours_reads)
            .access_outbound(!ours_reads)
            .create(&name)?;
        // The provider may adjust its end, as libuv does for stdio pipes.
        let access = if ours_reads {
            GENERIC_WRITE | FILE_READ_ATTRIBUTES
        } else {
            GENERIC_READ | FILE_WRITE_ATTRIBUTES
        };
        let wide_name = wide(OsStr::new(&name));
        // SAFETY: `wide_name` is NUL-terminated and outlives the call; null
        // attributes give a handle no child inherits until it is listed.
        let raw = unsafe {
            CreateFileW(
                wide_name.as_ptr(),
                access,
                0,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        Ok(Self {
            server,
            client: owned(raw)?,
        })
    }
}

/// The `NUL` device for a stream the provider does not get.
fn null_device(write: bool) -> io::Result<OwnedHandle> {
    let name = wide(OsStr::new("NUL"));
    let access = if write { GENERIC_WRITE } else { GENERIC_READ };
    // SAFETY: `name` is NUL-terminated and outlives the call.
    let raw = unsafe {
        CreateFileW(
            name.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    owned(raw)
}

/// Own the result of a call that returns `INVALID_HANDLE_VALUE` or null on
/// failure; call it straight after, before the last error changes.
fn owned(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a valid result is a new handle that nothing else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// A suspended provider, already in its job.
struct Launch {
    process: OwnedHandle,
    thread: OwnedHandle,
    pid: u32,
}

/// A process-and-thread attribute list, deleted when dropped. It points into
/// the values given to `set`, which the lifetime keeps alive.
struct AttributeList<'a> {
    buffer: Vec<usize>,
    values: PhantomData<&'a [HANDLE]>,
}
impl<'a> AttributeList<'a> {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: with a null list the call only reports the size it needs.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: `buffer` is pointer-aligned and at least `size` bytes long.
        if unsafe {
            InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), count, 0, &mut size)
        } == 0
        {
            // Not initialized, so not deleted: the buffer is simply freed.
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            buffer,
            values: PhantomData,
        })
    }
    fn as_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.buffer.as_mut_ptr().cast()
    }
    fn set(&mut self, attribute: u32, values: &'a [HANDLE]) -> io::Result<()> {
        // SAFETY: the list is initialized; `values` outlives the list by its
        // lifetime, and its size in bytes is given.
        let set = unsafe {
            UpdateProcThreadAttribute(
                self.as_ptr(),
                0,
                attribute as usize,
                values.as_ptr().cast(),
                std::mem::size_of_val(values),
                null_mut(),
                null(),
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
impl Drop for AttributeList<'_> {
    fn drop(&mut self) {
        // SAFETY: the list was initialized in `new` and is deleted once.
        unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
    }
}

/// The handles the provider inherits, inheritable only while it is created.
/// Another thread that starts a process with handle inheritance during this
/// window (as `std::process::Command` does) can inherit them too. A leaked
/// copy of the provider's stdin end lets that process read the provider's
/// input, taking bytes meant for the provider; a leaked copy of its stdout
/// or stderr end keeps that stream from ending for us after the provider
/// exits, until that process exits too. One process constructor for the
/// whole app that lists its handles (platform seam 6) closes this window.
struct Inheritable<'a>(&'a [&'a OwnedHandle]);
impl<'a> Inheritable<'a> {
    fn set(handles: &'a [&'a OwnedHandle]) -> io::Result<Self> {
        let inheritable = Self(handles);
        for handle in handles {
            // SAFETY: `handle` is a live handle owned by the caller.
            if unsafe {
                SetHandleInformation(
                    handle.as_raw_handle(),
                    HANDLE_FLAG_INHERIT,
                    HANDLE_FLAG_INHERIT,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(inheritable)
    }
}
impl Drop for Inheritable<'_> {
    fn drop(&mut self) {
        for handle in self.0 {
            // SAFETY: `handle` is a live handle owned by the caller.
            unsafe { SetHandleInformation(handle.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) };
        }
    }
}

/// Create the provider suspended, inside `job`, without a console window,
/// inheriting exactly its three standard handles.
fn create_suspended(
    executable: &Path,
    mut command_line: Vec<u16>,
    environment: &[u16],
    directory: &[u16],
    job: &OwnedHandle,
    stdio: [&OwnedHandle; 3],
) -> io::Result<Launch> {
    let application = wide(executable.as_os_str());
    let inherited: [HANDLE; 3] = stdio.map(|handle| handle.as_raw_handle());
    let jobs: [HANDLE; 1] = [job.as_raw_handle()];
    let mut attributes = AttributeList::new(2)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = inherited[0];
    startup.StartupInfo.hStdOutput = inherited[1];
    startup.StartupInfo.hStdError = inherited[2];
    startup.lpAttributeList = attributes.as_ptr();
    let mut information = PROCESS_INFORMATION::default();
    let failure = {
        let _inheritable = Inheritable::set(&stdio)?;
        // SAFETY: every string is NUL-terminated (the environment block
        // doubly) and outlives the call; `command_line` is writable as the
        // call requires; `startup` is a complete STARTUPINFOEXW whose list
        // and handles stay alive until the call returns; `information`
        // receives the result.
        let created = unsafe {
            CreateProcessW(
                application.as_ptr(),
                command_line.as_mut_ptr(),
                null(),
                null(),
                1,
                CREATE_SUSPENDED
                    | CREATE_NO_WINDOW
                    | CREATE_UNICODE_ENVIRONMENT
                    | EXTENDED_STARTUPINFO_PRESENT,
                environment.as_ptr().cast(),
                directory.as_ptr(),
                (&startup as *const STARTUPINFOEXW).cast::<STARTUPINFOW>(),
                &mut information,
            )
        };
        // Read before `_inheritable` resets the flags and the last error.
        (created == 0).then(io::Error::last_os_error)
    };
    if let Some(error) = failure {
        return Err(error);
    }
    // SAFETY: on success both handles are new and owned by nothing else.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(information.hProcess),
            OwnedHandle::from_raw_handle(information.hThread),
        )
    };
    Ok(Launch {
        process,
        thread,
        pid: information.dwProcessId,
    })
}

/// Let the suspended provider run. It was suspended exactly once.
fn resume(thread: &OwnedHandle) -> Result<(), String> {
    // SAFETY: `thread` is the provider's initial thread handle, with the
    // suspend-resume right `CreateProcessW` grants.
    let previous = unsafe { ResumeThread(thread.as_raw_handle()) };
    match previous {
        1 => Ok(()),
        u32::MAX => Err(format!(
            "Could not authorize Provider runtime: {}",
            io::Error::last_os_error()
        )),
        _ => Err("Provider runtime was not held before authorization".into()),
    }
}

/// Wait up to `limit` for `process` to exit; whether it has.
pub(crate) fn wait(process: &OwnedHandle, limit: Duration) -> bool {
    // Never `u32::MAX`, which waits forever.
    let milliseconds = limit.as_millis().min(u128::from(u32::MAX - 1)) as u32;
    // SAFETY: `process` is a live process handle with the synchronize right.
    unsafe { WaitForSingleObject(process.as_raw_handle(), milliseconds) == WAIT_OBJECT_0 }
}

pub(crate) fn exited(process: &OwnedHandle) -> bool {
    wait(process, Duration::ZERO)
}

pub(crate) fn creation_time(process: &OwnedHandle) -> io::Result<u64> {
    let mut created = FILETIME::default();
    let mut ended = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `process` is a live handle with query access; each pointer is
    // a valid FILETIME.
    if unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut created,
            &mut ended,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

/// The process `pid` with query and wait rights, or `None` when no process
/// has that PID now.
pub(crate) fn open_process(pid: u32) -> io::Result<Option<OwnedHandle>> {
    // SAFETY: plain call; a null result is checked.
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if raw.is_null() {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            Ok(None)
        } else {
            Err(error)
        };
    }
    // SAFETY: a non-null result is a new handle that nothing else owns.
    Ok(Some(unsafe { OwnedHandle::from_raw_handle(raw) }))
}

pub(crate) fn in_job(process: &OwnedHandle, job: &OwnedHandle) -> io::Result<bool> {
    let mut result = 0;
    // SAFETY: both handles are live; `result` is a valid BOOL.
    if unsafe { IsProcessInJob(process.as_raw_handle(), job.as_raw_handle(), &mut result) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(result != 0)
}

/// The PIDs the job lists now.
pub(crate) fn process_ids(job: &OwnedHandle) -> io::Result<Vec<u32>> {
    let header = size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() - size_of::<usize>();
    let mut capacity = 64usize;
    for _ in 0..8 {
        let bytes = header + capacity * size_of::<usize>();
        let mut buffer = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        // SAFETY: `buffer` is aligned for the list and `bytes` long; the
        // kernel writes at most `bytes`.
        let listed = unsafe {
            QueryInformationJobObject(
                job.as_raw_handle(),
                JobObjectBasicProcessIdList,
                buffer.as_mut_ptr().cast(),
                bytes as u32,
                null_mut(),
            )
        };
        if listed == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_MORE_DATA as i32) {
                return Err(error);
            }
        }
        let list = buffer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
        // SAFETY: the header lies within `buffer`, zeroed or written by the kernel.
        let (assigned, in_list) = unsafe {
            (
                (*list).NumberOfAssignedProcesses,
                (*list).NumberOfProcessIdsInList,
            )
        };
        if listed != 0 && in_list >= assigned {
            let count = (in_list as usize).min(capacity);
            // SAFETY: the kernel wrote `in_list` ids, at most `capacity`, all
            // within `buffer`, after the header.
            let ids = unsafe {
                std::slice::from_raw_parts(
                    std::ptr::addr_of!((*list).ProcessIdList).cast::<usize>(),
                    count,
                )
            };
            return Ok(ids.iter().map(|id| *id as u32).collect());
        }
        capacity = assigned as usize + 16;
    }
    Err(io::Error::other(
        "Process list changed beyond the allocated snapshot",
    ))
}

/// Every running process of the job that can be identified, by PID and
/// creation time. A listed PID that exits, and so may be reused, before it
/// is opened is skipped: it is checked to be in the job and running once
/// opened.
///
/// A member that refuses to be opened (one that runs under a restricted
/// token or changed its own access rules, as a sandboxed child does) is
/// skipped rather than failing the list: without opening it there is no
/// creation time, so no honest `Identity`, and the job still owns and ends
/// it. Only a job that cannot be listed at all fails.
fn members(job: &OwnedHandle, coalition: u64) -> io::Result<Vec<Identity>> {
    let mut owned = vec![];
    for pid in process_ids(job)? {
        let Ok(Some(process)) = open_process(pid) else {
            continue;
        };
        if !in_job(&process, job).unwrap_or(false) || exited(&process) {
            continue;
        }
        let Ok(unique_id) = creation_time(&process) else {
            continue;
        };
        owned.push(Identity {
            pid,
            unique_id,
            pid_version: 0,
            coalition,
        });
    }
    Ok(owned)
}

fn active_processes(job: &OwnedHandle) -> io::Result<u32> {
    let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    // SAFETY: `accounting` is a valid value of the class named, of the size given.
    if unsafe {
        QueryInformationJobObject(
            job.as_raw_handle(),
            JobObjectBasicAccountingInformation,
            (&mut accounting as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
            size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(accounting.ActiveProcesses)
}

/// The running processes of the job, opened while they are still members,
/// so each can be waited for once the job is terminated. A PID that no
/// longer names a process is gone; one that names an exited process or a
/// process outside the job (its PID reused) is not a member. A failed
/// listing, or a member that cannot be opened or checked, is an error: its
/// exit cannot be confirmed by its handle.
fn member_handles(job: &OwnedHandle) -> io::Result<Vec<OwnedHandle>> {
    let mut handles = vec![];
    for pid in process_ids(job)? {
        let Some(process) = open_process(pid)? else {
            continue;
        };
        if !exited(&process) && in_job(&process, job)? {
            handles.push(process);
        }
    }
    Ok(handles)
}

/// Terminate every process of the job and confirm, within `CLEANUP_LIMIT`,
/// that none remains. A pass confirms only when the job could be listed,
/// every process it listed before it was terminated could be opened and has
/// exited, and the job counts no running process; the count alone drops to
/// zero before a terminated process has finished exiting. Anything else is
/// not yet confirmed and the pass is repeated until the deadline, after
/// which cleanup fails with what stood in the way. A process a member
/// started while the job was ending is terminated on the next pass.
///
/// A member that cannot be opened (see `members`) holds confirmation back
/// for as long as the job still lists it; once the job no longer lists it,
/// its exit is confirmed only by the job's own count, without its handle.
fn end_job(job: &OwnedHandle) -> Result<(), String> {
    let deadline = Instant::now() + CLEANUP_LIMIT;
    loop {
        let members = member_handles(job);
        // SAFETY: `job` is a live job handle with the terminate right.
        if unsafe { TerminateJobObject(job.as_raw_handle(), TERMINATED_EXIT_CODE) } == 0 {
            return Err(format!(
                "Could not end owned Provider work: {}",
                io::Error::last_os_error()
            ));
        }
        let unconfirmed: String = match members {
            Err(error) => format!("Could not inspect owned Provider work: {error}"),
            Ok(members) => {
                let all_exited = members
                    .iter()
                    .all(|member| wait(member, deadline.saturating_duration_since(Instant::now())));
                match active_processes(job) {
                    Ok(0) if all_exited => return Ok(()),
                    Ok(_) => "Owned Provider work did not exit before the cleanup deadline".into(),
                    Err(error) => format!("Could not inspect owned Provider work: {error}"),
                }
            }
        };
        if Instant::now() >= deadline {
            return Err(unconfirmed);
        }
        std::thread::sleep(EXIT_POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(line: &[u16]) -> Vec<String> {
        // What the C runtime's argument parser makes of the line, for the
        // rules `append_argument` relies on.
        let text = String::from_utf16(&line[..line.len() - 1]).unwrap();
        let mut arguments = vec![];
        let mut chars = text.chars().peekable();
        // The program name: up to its closing quote.
        assert_eq!(chars.next(), Some('"'));
        for character in chars.by_ref() {
            if character == '"' {
                break;
            }
        }
        loop {
            while chars.peek().is_some_and(|c| *c == ' ' || *c == '\t') {
                chars.next();
            }
            if chars.peek().is_none() {
                break;
            }
            let mut argument = String::new();
            let mut quoted = false;
            loop {
                let mut backslashes = 0;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    backslashes += 1;
                }
                match chars.peek() {
                    Some('"') => {
                        argument.extend(std::iter::repeat_n('\\', backslashes / 2));
                        chars.next();
                        if backslashes % 2 == 1 {
                            argument.push('"');
                        } else {
                            quoted = !quoted;
                        }
                    }
                    Some(' ' | '\t') if !quoted => {
                        argument.extend(std::iter::repeat_n('\\', backslashes));
                        break;
                    }
                    None => {
                        argument.extend(std::iter::repeat_n('\\', backslashes));
                        break;
                    }
                    Some(_) => {
                        argument.extend(std::iter::repeat_n('\\', backslashes));
                        argument.push(chars.next().unwrap());
                    }
                }
            }
            arguments.push(argument);
        }
        arguments
    }

    #[test]
    fn arguments_survive_spaces_quotes_and_backslashes() {
        let arguments = [
            "plain",
            "two words",
            "quote\"inside",
            "trailing\\",
            "back\\\\\"slash",
            "",
            "tab\there",
            "C:\\path with space\\",
        ];
        let line = command_line(Path::new("C:\\bin\\provider.exe"), &arguments).unwrap();
        assert_eq!(split(&line), arguments);
        assert!(command_line(Path::new("C:\\p.exe"), &["a\0b"]).is_err());
    }

    #[test]
    fn variable_names_compare_without_case() {
        assert_eq!(
            variable_key(OsStr::new("Path")),
            variable_key(OsStr::new("PATH"))
        );
        assert_ne!(
            variable_key(OsStr::new("PATH")),
            variable_key(OsStr::new("PATHEXT"))
        );
        let refusal = check_launch_values(
            Some(("CLAUDE_CONFIG_DIR", Path::new("C:\\home"))),
            &[("claude_config_dir", "C:\\elsewhere")],
        );
        assert!(
            refusal
                .unwrap_err()
                .contains("would replace the provider directory")
        );
    }

    #[test]
    fn only_a_native_executable_named_as_win32_reads_it_is_started() {
        assert_eq!(check_executable(Path::new("C:\\bin\\provider.exe")), Ok(()));
        assert_eq!(check_executable(Path::new("C:\\bin\\provider.EXE")), Ok(()));
        for (executable, refusal) in [
            ("C:\\bin\\tool.cmd", "batch script"),
            ("C:\\bin\\tool.Bat", "batch script"),
            // Win32 drops a final dot or space and would run tool.cmd.
            ("C:\\bin\\tool.cmd.", "ends in a character"),
            ("C:\\bin\\tool.cmd ", "ends in a character"),
            ("C:\\bin\\tool.exe.", "ends in a character"),
            ("C:\\bin\\tool.exe\\", "ends in a character"),
            // A NUL would cut the name to the batch file before it.
            ("C:\\bin\\a.bat\0.exe", "NUL character"),
            ("C:\\bin\\tool", "not a Windows executable"),
            ("C:\\bin\\tool.com", "not a Windows executable"),
            ("C:\\bin\\tool.ps1", "not a Windows executable"),
            ("C:\\bin\\tool.exe:stream", "not a Windows executable"),
            ("tool.exe", "not a full path"),
            ("\\bin\\tool.exe", "not a full path"),
        ] {
            let error = check_executable(Path::new(executable)).unwrap_err();
            assert!(error.contains(refusal), "{executable:?}: {error}");
        }
    }

    #[test]
    fn the_coalition_is_unique_to_the_job_and_read_back_from_its_name() {
        let (first, second) = (job_name(), job_name());
        assert_ne!(job_coalition(&first), job_coalition(&second));
        let digits = &first[first.len() - 16..];
        assert_eq!(
            job_coalition(&first),
            u64::from_str_radix(digits, 16).unwrap().max(1)
        );
        assert_eq!(job_coalition("Local\\ByteBiteCode.Runtime.1.2.0"), 1);
    }

    #[test]
    fn only_names_this_crate_creates_are_reaped() {
        assert!(valid_job_name(&job_name()));
        assert!(!valid_job_name("Global\\Other"));
        assert!(!valid_job_name(JOB_NAME_PREFIX));
        assert!(!valid_job_name(&format!("{JOB_NAME_PREFIX}1.2.zz")));
        assert_ne!(job_name(), job_name());
    }
}
