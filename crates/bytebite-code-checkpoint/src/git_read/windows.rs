//! Every process a Git command starts, held in one job (platform seam 9 on
//! Windows). `git` on the search path is often Git for Windows' launcher,
//! which starts the real Git with the same pipes, and Git starts a shell or
//! a helper the same way: ending the launcher alone leaves the pipes open.
//!
//! Git is created by the app's one process constructor
//! (`bytebite-code-owned-process`, platform seam 6): suspended, already a member of
//! a new job, inheriting
//! only its three standard handles, and then resumed through its own primary
//! thread. The `Command` only carries the arguments, environment and folder;
//! it is never spawned.
//!
//! One limit, fixed before Git is created, bounds the read: Git runs until
//! it, then its job is ended. Late cleanup keeps the read guard. A checkout
//! instead keeps writing until it exits, even if the supervisor closes.
use super::{OutputLimit, ReadOutput, drain};
use crate::{CheckpointError, Result};
use bytebite_code_owned_process::{
    self as owned_process, Environment, Start, create_job, null_device, pipe, start_suspended,
    terminate_job,
};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Write},
    os::windows::{io::OwnedHandle, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// How long ending Git's job, its exit and the end of its output may take
/// past the read's limit.
const END_GRACE: Duration = Duration::from_secs(1);
/// How often the read checks its output cap and the caller's check.
const POLL: Duration = Duration::from_millis(2);
/// The exit code of a Git the read ended.
const ENDED: u32 = 1;

/// Run `command` once with `input`, keep at most `limit` bytes of its
/// output, and end it and everything it started by `until`.
pub(super) fn execute(
    command: &Command,
    input: Option<Vec<u8>>,
    limit: OutputLimit,
    until: Instant,
    check: impl Fn() -> Result<()>,
) -> Result<ReadOutput> {
    let end_by = until + END_GRACE;
    let io_error = |operation: &str| {
        let operation = operation.to_string();
        move |source| CheckpointError::Io { operation, source }
    };
    let git = Git::start(
        command,
        Operation::Read {
            piped_input: input.is_some(),
        },
    )
    .map_err(io_error("run read-only Git"))?;
    let exceeded = Arc::new(AtomicBool::new(false));
    let (limit, stdout_exceeded) = match limit {
        OutputLimit::Strict(bytes) => (bytes, exceeded.clone()),
        OutputLimit::Prefix(bytes) => (bytes, Arc::new(AtomicBool::new(false))),
    };
    let output = Collector::start(git.stdout, limit, stdout_exceeded.clone());
    let errors = Collector::start(git.stderr, 32 * 1024, exceeded.clone());
    let writer = git
        .stdin
        .zip(input)
        .map(|(stdin, data)| Collector::write(stdin, data));
    let tree = git.tree;
    let mut timed_out = false;
    let outcome = loop {
        if owned_process::wait(&tree.process, POLL) {
            break Ok(());
        }
        if exceeded.load(Ordering::Acquire) {
            break Ok(());
        }
        if Instant::now() >= until {
            timed_out = true;
            break Ok(());
        }
        if let Err(error) = check() {
            break Err(error);
        }
    };
    // Nothing Git started outlives the read, nor holds its pipes open.
    tree.end(end_by).map_err(io_error("end Git"))?;
    let code = owned_process::exit_code(&tree.process).map_err(io_error("wait for Git"))?;
    let stdout = output
        .collect(end_by)?
        .map_err(io_error("read Git output"))?;
    let stderr = errors
        .collect(end_by)?
        .map_err(io_error("read Git errors"))?;
    outcome?;
    check()?;
    if timed_out {
        return Err(CheckpointError::Incomplete(
            "Git preview timed out. Refresh to try again.".into(),
        ));
    }
    let limited = exceeded.load(Ordering::Acquire);
    if !limited
        && code == 0
        && let Some(writer) = writer
    {
        writer
            .collect(end_by)?
            .map_err(io_error("write Git input"))?;
    }
    Ok(ReadOutput {
        status: ExitStatus::from_raw(code),
        stdout,
        stderr,
        limited: limited || stdout_exceeded.load(Ordering::Acquire),
    })
}

/// A checkout may be rewriting the index. Never kill it to meet a timeout:
/// transfer the job to a waiter and keep the engine claim until all writers exit.
pub(crate) enum CheckoutExit {
    Exited(ReadOutput),
    StillRunning(mpsc::Receiver<()>),
}

pub(crate) fn run_checkout(
    command: Command,
    limit: Duration,
) -> std::result::Result<CheckoutExit, String> {
    run_writer(command, limit, None)
}

/// Windows has no graceful signal for a console-less Git. Stop limits how
/// long we wait, but a writer must be allowed to close its own lock files.
pub(crate) fn run_writer(
    command: Command,
    limit: Duration,
    stop: Option<&AtomicBool>,
) -> std::result::Result<CheckoutExit, String> {
    let until = Instant::now() + limit;
    let Git {
        tree,
        stdout,
        stderr,
        ..
    } = Git::start(&command, Operation::Checkout)
        .map_err(|error| format!("Could not run Git: {error}"))?;
    let exceeded = Arc::new(AtomicBool::new(false));
    let output = Collector::start(stdout, 4 * 1024 * 1024, exceeded.clone());
    let errors = Collector::start(stderr, 32 * 1024, exceeded.clone());
    let mut deadline = until;
    let mut stopping = false;
    loop {
        let poll = if stop.is_some() && !stopping {
            deadline.min(Instant::now() + Duration::from_millis(50))
        } else {
            deadline
        };
        if tree.exited_by(poll) {
            break;
        }
        if Instant::now() < deadline {
            if !stopping && stop.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                stopping = true;
                deadline = deadline.min(Instant::now() + crate::STOP_GRACE);
            }
            continue;
        }
        let (done, waited) = mpsc::channel();
        thread::spawn(move || {
            while !tree.exited_by(Instant::now() + Duration::from_secs(1)) {}
            let _ = done.send(());
        });
        return Ok(CheckoutExit::StillRunning(waited));
    }
    let code = owned_process::exit_code(&tree.process)
        .map_err(|error| format!("Could not wait for Git: {error}"))?;
    let end_by = Instant::now() + END_GRACE;
    let bytes = |reader: Collector<Vec<u8>>| {
        reader
            .collect(end_by)
            .ok()
            .and_then(io::Result::ok)
            .unwrap_or_default()
    };
    Ok(CheckoutExit::Exited(ReadOutput {
        status: ExitStatus::from_raw(code),
        stdout: bytes(output),
        stderr: bytes(errors),
        limited: exceeded.load(Ordering::Acquire),
    }))
}

/// A started Git: its job and our ends of its standard streams.
struct Git {
    tree: ProcessTree,
    stdin: Option<OwnedHandle>,
    stdout: OwnedHandle,
    stderr: OwnedHandle,
}

enum Operation {
    Read { piped_input: bool },
    Checkout,
}

impl Git {
    fn start(command: &Command, operation: Operation) -> io::Result<Self> {
        let mut environment = Environment::inherited();
        for (name, value) in command.get_envs() {
            match value {
                Some(value) => environment.set(name, value),
                None => environment.remove(name),
            }
        }
        let application = executable(command.get_program(), environment.get(OsStr::new("PATH")))?;
        let command_line = owned_process::command_line(application.as_os_str(), command.get_args())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let directory = command.get_current_dir().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Git has no working folder")
        })?;
        let (child_stdin, stdin) = if matches!(operation, Operation::Read { piped_input: true }) {
            let (read, write) = pipe()?;
            (read, Some(write))
        } else {
            (null_device(false)?, None)
        };
        let (stdout, child_stdout) = pipe()?;
        let (stderr, child_stderr) = pipe()?;
        let job = create_job(None)?;
        let started = start_suspended(Start {
            application: &application,
            command_line,
            environment: &environment.block()?,
            directory,
            stdio: [&child_stdin, &child_stdout, &child_stderr],
            job: &job,
        })?;
        // Git has its own copies; ours would keep its output from ending.
        drop((child_stdin, child_stdout, child_stderr));
        let tree = ProcessTree {
            job,
            process: started.process,
        };
        if matches!(operation, Operation::Checkout) {
            owned_process::allow_finish_on_close(&tree.job)?;
        }
        if let Err(error) = started.thread.resume() {
            // No user code has run. Even a checkout must not stay suspended.
            terminate_job(&tree.job, ENDED)?;
            return Err(error);
        }
        Ok(Self {
            tree,
            stdin,
            stdout,
            stderr,
        })
    }
}

/// Git's job and root process. Closing the job ends only read commands.
struct ProcessTree {
    job: OwnedHandle,
    process: OwnedHandle,
}

impl ProcessTree {
    // Git for Windows can be a launcher. Its exit does not prove that the
    // real Git and its filters have released their files.
    fn exited_by(&self, until: Instant) -> bool {
        if !owned_process::wait(
            &self.process,
            until.saturating_duration_since(Instant::now()),
        ) {
            return false;
        }
        loop {
            if matches!(owned_process::active_processes(&self.job), Ok(0)) {
                return true;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            thread::sleep(POLL.min(left));
        }
    }

    fn end(&self, end_by: Instant) -> io::Result<()> {
        let result = terminate_job(&self.job, ENDED);
        if self.exited_by(end_by) {
            return result;
        }
        // The caller's wait is bounded separately. Keep this worker (and
        // its workspace guard) alive until even a slow teardown is complete.
        while !self.exited_by(Instant::now() + END_GRACE) {
            let _ = terminate_job(&self.job, ENDED);
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Git processes did not exit within the cleanup limit",
        ))
    }
}

/// The result of a reader or writer thread, waited for until a deadline.
struct Collector<T>(mpsc::Receiver<io::Result<T>>);

impl Collector<Vec<u8>> {
    /// Drain `pipe` to its end on a thread of its own, keeping `limit` bytes.
    fn start(pipe: OwnedHandle, limit: usize, exceeded: Arc<AtomicBool>) -> Self {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(drain(File::from(pipe), limit, || {
                exceeded.store(true, Ordering::Release)
            }));
        });
        Self(receiver)
    }
}

impl Collector<()> {
    /// Write `data` to `pipe` on a thread of its own, then close it.
    fn write(pipe: OwnedHandle, data: Vec<u8>) -> Self {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(File::from(pipe).write_all(&data));
        });
        Self(receiver)
    }
}

impl<T> Collector<T> {
    /// The thread's result by `until`. Once Git's job has ended, only a
    /// process outside it that holds a copy of the pipe can keep the thread
    /// busy; it is then left behind and the read fails.
    fn collect(self, until: Instant) -> Result<io::Result<T>> {
        self.0
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .map_err(|_| {
                CheckpointError::Incomplete(
                    "Git's output did not end after Git was ended. Refresh to try again.".into(),
                )
            })
    }
}

/// The executable a `Command` names, found as the app's PATH finds it: an
/// absolute path as given, a bare name (`git`) as the first `<name>.exe` in
/// an absolute entry of the child's PATH, in order. Unlike the standard
/// library's search, neither the app's own folder nor the Windows folders
/// come first, a relative entry is skipped, and only a `.exe` is taken, so
/// `git.cmd` is never run through `cmd.exe`. On a usual Git for Windows
/// install that entry is `Git\cmd`, whose `git.exe` is the launcher that
/// starts the real Git with the same handles; the job holds both.
fn executable(program: &OsStr, path: Option<&OsStr>) -> io::Result<PathBuf> {
    let program = Path::new(program);
    if program.is_absolute() {
        return Ok(program.to_path_buf());
    }
    if program.components().count() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is neither a name nor a full path", program.display()),
        ));
    }
    let mut name = program.as_os_str().to_owned();
    if program.extension().is_none() {
        name.push(".exe");
    }
    path.into_iter()
        .flat_map(std::env::split_paths)
        .filter(|entry| entry.is_absolute())
        .map(|entry| entry.join(&name))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} was not found in PATH", program.display()),
            )
        })
}
