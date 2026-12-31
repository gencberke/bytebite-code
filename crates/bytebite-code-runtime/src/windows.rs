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
//!   end only it holds; it inherits exactly those three handles. The process
//!   is created by `bytebite-code-owned-process`, the app's one constructor
//!   (platform seam 6); its policy stays here.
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
use crate::root_exit::platform::Notice;
use crate::stderr_tail::StderrCapture;
use bytebite_code_contracts::path_spelling;
use bytebite_code_owned_process::{
    self as owned_process, CommandLineError, Environment, PrimaryThread, Start, exit_code,
    null_device, start_suspended, terminate_job, variable_key,
};
use std::{
    collections::{BTreeMap, hash_map::RandomState},
    ffi::{OsStr, OsString},
    hash::BuildHasher,
    io,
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
        ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA, FILETIME, GENERIC_READ,
        GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, OPEN_EXISTING,
    },
    System::{
        JobObjects::{
            IsProcessInJob, JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList,
            OpenJobObjectW, QueryInformationJobObject,
        },
        Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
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

#[derive(Clone, Copy)]
enum JobMode {
    Protocol,
    Probe,
    /// A probe whose stderr is its stdout pipe, so both read as one stream.
    JoinedProbe,
    Request,
    CapturedProbe,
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
    /// Capture stderr separately for setup, usage and installer probes.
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
        let executable = executable.to_path_buf();
        let workspace = workspace.to_path_buf();
        let arguments: Vec<String> = arguments.iter().map(|a| (*a).to_owned()).collect();
        let home_environment =
            home_environment.map(|(key, home)| (key.to_owned(), home.to_path_buf()));
        let values: Vec<(String, String)> = values
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        // A probe's or installer's child reads no input, so closing ours
        // asks it nothing: it is ended at once instead (GEN-298).
        let exit_grace = policy.exit_grace.map(|grace| match mode {
            JobMode::Protocol | JobMode::Request => grace,
            JobMode::Probe | JobMode::JoinedProbe | JobMode::CapturedProbe => ExitGrace {
                after_input_closed: Duration::ZERO,
                ..grace
            },
        });
        // Resolve the program, build its environment and create the private
        // transport off the async worker.
        let transport = |e: io::Error| format!("Could not open private Provider transport: {e}");
        type Prepared = (
            PathBuf,
            Vec<u16>,
            Vec<u16>,
            PathBuf,
            Option<Pipe>,
            Pipe,
            Option<Pipe>,
        );
        let (program, command_line, environment, directory, input, output, stderr) =
            launch_step(move || -> Result<Prepared, String> {
                let (program, script) = program(&executable, path_environment.as_deref())?;
                check_executable(&program)?;
                let arguments: Vec<&str> = script
                    .iter()
                    .map(String::as_str)
                    .chain(arguments.iter().map(String::as_str))
                    .collect();
                let command_line = command_line(&program, &arguments)?;
                let directory = path_spelling::plain(workspace);
                check_path(&directory, "working folder")?;
                let home = home_environment
                    .as_ref()
                    .map(|(key, home)| (key.as_str(), home.as_path()));
                let values: Vec<(&str, &str)> = values
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str()))
                    .collect();
                let environment = environment_block(
                    policy.withheld_environment,
                    path_environment,
                    home,
                    &values,
                )?;
                // The pipes are connected before the provider exists, so
                // nothing but this process and the provider can hold either end.
                let input = matches!(mode, JobMode::Protocol | JobMode::Request)
                    .then(|| Pipe::create(Direction::ToProvider))
                    .transpose()
                    .map_err(transport)?;
                let output = Pipe::create(Direction::FromProvider).map_err(transport)?;
                let stderr = matches!(mode, JobMode::Protocol | JobMode::CapturedProbe)
                    .then(|| Pipe::create(Direction::FromProvider))
                    .transpose()
                    .map_err(transport)?;
                Ok((
                    program,
                    command_line,
                    environment,
                    directory,
                    input,
                    output,
                    stderr,
                ))
            })
            .await??;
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
        // Process and job creation plus the durable ownership record block;
        // keep them off the async worker.
        let (mut job, thread) = launch_step(move || -> Result<(Job, PrimaryThread), String> {
            let name = job_name();
            let job_handle = create_job(&name)?;
            // Suspended, inside its job from creation, inheriting exactly
            // these three handles (platform seam 6).
            let launch = start_suspended(Start {
                application: &program,
                command_line,
                environment: &environment,
                directory: &directory,
                stdio: [&child_input, &child_output, &child_error],
                job: &job_handle,
            })
            .map_err(|e| format!("Could not start {}: {e}", program.display()))?;
            // The provider has its own copies; ours would keep its input open
            // and its output from ending.
            drop((child_input, child_output, child_error));
            let created = creation_time(&launch.process);
            let pid = launch.pid;
            let process = launch.process;
            let thread = launch.thread;
            let mut job = Self {
                root: Identity {
                    pid,
                    ..no_identity()
                },
                name,
                job: Some(Arc::new(job_handle)),
                process: Some(process),
                cleaned: false,
                registry,
                stderr: None,
                retry_off_worker: false,
                exit_grace,
            };
            // From here every early return drops `job`, which terminates the
            // still suspended provider and removes its record.
            let created = created
                .map_err(|e| format!("Provider runtime kernel identity is unavailable: {e}"))?;
            job.root = Identity {
                pid,
                unique_id: created,
                pid_version: 0,
                coalition: job_coalition(&job.name),
            };
            if let Some(handle) = &job.job {
                register_owned_job(job.root.coalition, handle);
            }
            job.record()?;
            Ok((job, thread))
        })
        .await??;
        job.stderr = stderr_server.map(StderrCapture::start);
        // The irrevocable start decision, serialized with engine refusal.
        let job = launch_step(move || -> Result<Job, String> {
            let mut start = || resume(&thread);
            match &job.registry {
                Some(registry) => registry.authorize_start(&mut start)?,
                None => start()?,
            }
            Ok(job)
        })
        .await??;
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
        let code = exit_code(process)
            .map_err(|error| format!("Could not read Provider version exit status: {error}"))?;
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
    /// Told when the root exits. Taken once per runtime and kept.
    pub fn root_exit(&self) -> RootExit {
        let process = |job: &Self| job.process.as_ref().and_then(|p| p.try_clone().ok());
        let released = self.process.is_none();
        let held = process(self);
        RootExit::new(
            || Notice::new(process(self).ok_or(io::ErrorKind::NotFound)?),
            // Without a second handle the fallback cannot ask; the root's
            // output then reports its end, as for any ordinary exit.
            move || released || held.as_ref().is_some_and(exited),
        )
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

fn check_path(path: &Path, what: &str) -> Result<(), String> {
    if path.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err(format!("The provider {what} contains a NUL character"));
    }
    Ok(())
}

/// The command line `CommandLineToArgvW` and the C runtime split back into
/// exactly `executable` and `arguments`; no shell sees it.
fn command_line(executable: &Path, arguments: &[&str]) -> Result<Vec<u16>, String> {
    owned_process::command_line(executable.as_os_str(), arguments.iter().map(OsStr::new)).map_err(
        |error| match error {
            CommandLineError::Nul => "A provider launch argument contains a NUL byte".into(),
            CommandLineError::TooLong => {
                "Provider launch arguments exceed the Windows command-line limit".into()
            }
            CommandLineError::QuoteInProgram => format!(
                "Provider executable {} contains a quote",
                executable.display()
            ),
        },
    )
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
    let mut environment = Environment::inherited();
    if let Some(withheld) = withheld {
        environment.retain(|name| !withheld(&OsString::from_wide(&variable_key(name))));
    }
    if let Some(path) = path_environment {
        environment.set("PATH", path);
    }
    if let Some((key, home)) = home_environment {
        environment.set(key, provider_directory(home)?.into_os_string());
    }
    for (key, value) in values {
        environment.set(*key, *value);
    }
    environment
        .block()
        .map_err(|error| format!("Provider launch environment is not usable: {error}"))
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

/// The provider's new named job: nothing the provider starts can leave it,
/// and closing it ends every member (`owned_process::create_job`).
fn create_job(name: &str) -> Result<OwnedHandle, String> {
    owned_process::create_job(Some(OsStr::new(name))).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            "Provider runtime ownership name is already in use".into()
        } else {
            format!("Could not create Provider runtime ownership: {error}")
        }
    })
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

/// Own the result of a call that returns `INVALID_HANDLE_VALUE` or null on
/// failure; call it straight after, before the last error changes.
fn owned(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a valid result is a new handle that nothing else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// Let the suspended provider run, through the primary thread its creation
/// returned. It was suspended exactly once.
fn resume(thread: &PrimaryThread) -> Result<(), String> {
    thread.resume().map_err(|error| match error.raw_os_error() {
        Some(_) => format!("Could not authorize Provider runtime: {error}"),
        None => "Provider runtime was not held before authorization".into(),
    })
}

/// Wait up to `limit` for `process` to exit; whether it has.
pub(crate) fn wait(process: &OwnedHandle, limit: Duration) -> bool {
    owned_process::wait(process, limit)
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
        terminate_job(job, TERMINATED_EXIT_CODE)
            .map_err(|error| format!("Could not end owned Provider work: {error}"))?;
        let unconfirmed: String = match members {
            Err(error) => format!("Could not inspect owned Provider work: {error}"),
            Ok(members) => {
                let all_exited = members
                    .iter()
                    .all(|member| wait(member, deadline.saturating_duration_since(Instant::now())));
                match owned_process::active_processes(job) {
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

    #[test]
    fn a_launch_value_may_not_replace_the_provider_directory_in_any_case() {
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
