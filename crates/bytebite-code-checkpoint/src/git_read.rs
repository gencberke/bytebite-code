//! Bounded read-only Git subprocesses, separate from capture/publication.
//! On Unix Git runs in its own process group; on Windows in its own job
//! (`git_read/windows.rs`). Either way a stop ends everything it started.
use crate::{CheckpointError, Result, git_process};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    fs::File,
    io::Read,
    process::{Command, ExitStatus},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
#[cfg(unix)]
use std::{
    io::Write,
    process::{Child, Stdio},
    sync::mpsc,
    thread,
};

/// How often a running Git is checked for a cancellation and its scratch size.
#[cfg(unix)]
const CHECK_PAUSE: Duration = Duration::from_millis(50);

pub(crate) enum OutputLimit {
    Strict(usize),
    // Drain the rest under the command deadline so we still see Git's
    // real exit status and any late diagnostic.
    Prefix(usize),
}

pub(crate) struct ReadOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub limited: bool,
}

#[cfg(windows)]
pub(crate) mod windows;

#[cfg(unix)]
struct ReadChild {
    child: Child,
    group: i32,
    stopped: bool,
}

#[cfg(unix)]
impl ReadChild {
    fn stop(&mut self) {
        if !self.stopped {
            // SAFETY: spawn created this process group; never target the caller's group.
            unsafe { libc::kill(-self.group, libc::SIGKILL) };
            let _ = self.child.wait();
            self.stopped = true;
        }
    }
}

#[cfg(unix)]
impl Drop for ReadChild {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Reads a pipe to its end, keeping at most `limit` bytes and reporting any excess.
pub(crate) fn drain(
    mut reader: impl Read,
    limit: usize,
    exceeded: impl Fn(),
) -> std::io::Result<Vec<u8>> {
    let mut result = Vec::new();
    // As much as a pipe holds, so a large output takes few wakeups.
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let count = reader.read(&mut chunk)?;
        if count == 0 {
            return Ok(result);
        }
        let keep = count.min(limit.saturating_sub(result.len()));
        result.extend_from_slice(&chunk[..keep]);
        if keep < count {
            exceeded();
        }
    }
}

/// A Git command at `directory` with the preview's fixed read settings.
pub(crate) fn read_command(directory: &File) -> Command {
    let mut command = git_process::base_command();
    git_process::at_directory(&mut command, directory);
    command.env("GIT_NO_LAZY_FETCH", "1").args([
        "--literal-pathspecs",
        "-c",
        "diff.autoRefreshIndex=false",
        "-c",
        "color.ui=false",
        "-c",
        "core.pager=cat",
    ]);
    // Git for Windows otherwise cannot reach a path over 260 characters. And
    // in a checkout that converts line endings it warns on its error stream,
    // which fails a read, whenever a file's endings differ from what a
    // checkout would write ("LF will be replaced by CRLF").
    #[cfg(windows)]
    command.args(["-c", "core.longpaths=true", "-c", "core.safecrlf=false"]);
    command
}

/// Repository discovery and configuration reads in the caller's own Git
/// context. These never read working tree contents; status, diff and object
/// reads go through [`crate::read_context::ReadContext`] instead.
pub(crate) fn discover(
    directory: &File,
    args: &[&str],
    limit: usize,
    deadline: Instant,
) -> Result<ReadOutput> {
    execute(read_command(directory), args, None, limit, deadline)
}

pub(crate) fn isolated_command(directory: &File) -> Command {
    let mut command = read_command(directory);
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CEILING_DIRECTORIES", "/");
    command
}

/// Run one bounded Git subprocess in its own process group.
pub(crate) fn execute(
    command: Command,
    args: &[&str],
    input: Option<Vec<u8>>,
    limit: usize,
    deadline: Instant,
) -> Result<ReadOutput> {
    execute_controlled(command, args, input, limit, deadline, || Ok(()))
}

pub(crate) fn execute_controlled(
    command: Command,
    args: &[&str],
    input: Option<Vec<u8>>,
    limit: usize,
    deadline: Instant,
    check: impl Fn() -> Result<()>,
) -> Result<ReadOutput> {
    execute_within(
        command,
        args,
        input,
        OutputLimit::Strict(limit),
        deadline,
        Duration::from_secs(5),
        check,
    )
}

/// [`execute_controlled`] with a caller-chosen limit for this one command.
pub(crate) fn execute_within(
    mut command: Command,
    args: &[&str],
    input: Option<Vec<u8>>,
    limit: OutputLimit,
    deadline: Instant,
    command_limit: Duration,
    check: impl Fn() -> Result<()>,
) -> Result<ReadOutput> {
    check()?;
    if Instant::now() >= deadline {
        return Err(CheckpointError::Incomplete("Git preview timed out".into()));
    }
    command.args(args);
    #[cfg(test)]
    crate::turn_budget::count(1, 0);
    // The limit is fixed before Git is created, so it covers the creation.
    #[cfg(windows)]
    {
        let command_deadline = deadline.min(Instant::now() + command_limit);
        windows::execute(&command, input, limit, command_deadline, check)
    }
    #[cfg(unix)]
    {
        execute_in_group(command, input, limit, deadline, command_limit, check)
    }
}

/// [`execute_within`] on Unix: Git in a process group of its own.
#[cfg(unix)]
fn execute_in_group(
    mut command: Command,
    input: Option<Vec<u8>>,
    limit: OutputLimit,
    deadline: Instant,
    command_limit: Duration,
    check: impl Fn() -> Result<()>,
) -> Result<ReadOutput> {
    command.process_group(0);
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let spawn_error = |source| CheckpointError::Io {
        operation: "run read-only Git".into(),
        source,
    };
    let child = command.spawn().map_err(spawn_error)?;
    let mut process = ReadChild {
        group: child.id() as i32,
        child,
        stopped: false,
    };
    let child = &mut process.child;
    let exceeded = Arc::new(AtomicBool::new(false));
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (limit, output_limit) = match limit {
        OutputLimit::Strict(bytes) => (bytes, exceeded.clone()),
        OutputLimit::Prefix(bytes) => (bytes, Arc::new(AtomicBool::new(false))),
    };
    let stdout_exceeded = output_limit.clone();
    let error_limit = exceeded.clone();
    // Woken when Git's output ends, which is as it exits, or passes a limit.
    // This end stays open, so a wait after both readers are done still waits.
    let (wake, woken) = mpsc::channel();
    let over = |limit: Arc<AtomicBool>| {
        let wake = wake.clone();
        move || {
            if !limit.swap(true, Ordering::AcqRel) {
                let _ = wake.send(());
            }
        }
    };
    let output_over = over(output_limit);
    let error_over = over(error_limit);
    let output_end = wake.clone();
    let output = thread::spawn(move || {
        let read = drain(stdout, limit, output_over);
        let _ = output_end.send(());
        read
    });
    let errors = thread::spawn(move || drain(stderr, 32 * 1024, error_over));
    let writer = input.map(|data| {
        let mut stdin = child.stdin.take().unwrap();
        thread::spawn(move || stdin.write_all(&data))
    });
    let command_deadline = deadline.min(Instant::now() + command_limit);
    let mut pause = CHECK_PAUSE;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(source) => {
                break Err(CheckpointError::Io {
                    operation: "wait for Git".into(),
                    source,
                });
            }
        }
        if exceeded.load(Ordering::Acquire) || Instant::now() >= command_deadline {
            // The child owns this fresh process group, including any Git descendants.
            unsafe {
                libc::kill(-process.group, libc::SIGKILL);
            }
            break child.wait().map_err(|source| CheckpointError::Io {
                operation: "reap Git".into(),
                source,
            });
        }
        if let Err(error) = check() {
            break Err(error);
        }
        // While Git still writes there is only a cancellation to look for.
        // Once its output ended it is exiting; one that ended its output
        // early is looked at in growing steps.
        let left = command_deadline.saturating_duration_since(Instant::now());
        pause = match woken.recv_timeout(pause.min(left)) {
            Ok(()) => Duration::from_micros(100),
            Err(_) => (pause * 2).min(CHECK_PAUSE),
        };
    };
    // Do not leave an inherited pipe or a descendant alive after the root exits.
    process.stop();
    let written = writer.map(|writer| writer.join());
    let stdout = output
        .join()
        .map_err(|_| CheckpointError::Incomplete("Git output reader failed".into()))?
        .map_err(|source| CheckpointError::Io {
            operation: "read Git output".into(),
            source,
        })?;
    let stderr = errors
        .join()
        .map_err(|_| CheckpointError::Incomplete("Git error reader failed".into()))?
        .map_err(|source| CheckpointError::Io {
            operation: "read Git errors".into(),
            source,
        })?;
    let status = status?;
    check()?;
    if Instant::now() >= command_deadline && !exceeded.load(Ordering::Acquire) {
        return Err(CheckpointError::Incomplete(
            "Git preview timed out. Refresh to try again.".into(),
        ));
    }
    if !exceeded.load(Ordering::Acquire)
        && status.success()
        && let Some(written) = written
    {
        written
            .map_err(|_| CheckpointError::Incomplete("Git input writer failed".into()))?
            .map_err(|source| CheckpointError::Io {
                operation: "write Git input".into(),
                source,
            })?;
    }
    Ok(ReadOutput {
        status,
        stdout,
        stderr,
        limited: exceeded.load(Ordering::Acquire) || stdout_exceeded.load(Ordering::Acquire),
    })
}

pub(crate) fn checked(output: ReadOutput) -> Result<Vec<u8>> {
    if output.limited {
        return Err(CheckpointError::Incomplete(
            "Git preview output limit exceeded".into(),
        ));
    }
    checked_prefix(output).map(|(bytes, _)| bytes)
}

pub(crate) fn checked_prefix(output: ReadOutput) -> Result<(Vec<u8>, bool)> {
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(CheckpointError::Incomplete(format!(
            "Git preview failed: {}",
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .next()
                .unwrap_or("command failed")
        )));
    }
    Ok((output.stdout, output.limited))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder handle Git can be started in.
    fn folder(path: &std::path::Path) -> File {
        #[cfg(unix)]
        return File::open(path).unwrap();
        #[cfg(windows)]
        return crate::pinned_folder::PinnedFolder::open(
            &bytebite_code_contracts::path_spelling::canonical(path).unwrap(),
        )
        .unwrap()
        .into_handle();
    }

    #[test]
    fn output_limit_is_explicit() {
        let temp = tempfile::tempdir().unwrap();
        let directory = folder(temp.path());
        let result = discover(
            &directory,
            &["--version"],
            1,
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
        assert!(result.limited);
        assert_eq!(result.stdout.len(), 1);
        assert!(checked(result).is_err());
    }

    /// Git's alias runs in Git's shell, which starts a background process
    /// holding Git's output pipes. `git` on the search path is usually Git for
    /// Windows' launcher, a further process between the read and Git.
    #[cfg(windows)]
    #[test]
    fn timeout_ends_every_process_git_started_and_closes_inherited_pipes() {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_OBJECT_0},
            System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        };
        let temp = tempfile::tempdir().unwrap();
        let directory = folder(temp.path());
        let started = Instant::now();
        let result = discover(
            &directory,
            &[
                "-c",
                "alias.pause=!sleep 30 & cat /proc/$!/winpid > child.pid; wait",
                "pause",
            ],
            1024,
            started + Duration::from_millis(1500),
        );
        assert!(result.err().unwrap().to_string().contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(5));
        let pid: u32 = std::fs::read_to_string(temp.path().join("child.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: a plain open by id; a null handle means it no longer exists.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if !handle.is_null() {
            // SAFETY: the handle is open and closed right after.
            let ended = unsafe { WaitForSingleObject(handle, 1000) } == WAIT_OBJECT_0;
            unsafe { CloseHandle(handle) };
            assert!(ended, "Git's descendant {pid} survived");
        }
    }

    /// The guard for platform seam 6. A provider's pipe end is inheritable
    /// while that provider is created; here it stays so while the Git reads
    /// start, so every Git start overlaps that moment. A provider-style child
    /// created by the app's process constructor holds the pipe, and Git
    /// reads run beside it. Once the provider ends and the app closes its
    /// copy, the pipe must reach its end while every Git is still running:
    /// a Git start that inherited every inheritable handle would hold it open.
    /// The reads have no limit of their own for minutes, far beyond the
    /// check, so an ended read cannot be what lets the pipe end; the test
    /// then ends them through their cancel check.
    #[cfg(windows)]
    #[test]
    fn git_reads_beside_a_provider_start_hold_none_of_its_pipe_ends() {
        use bytebite_code_owned_process::{
            Environment, Start, command_line, create_job, null_device, pipe, start_suspended,
        };
        use std::{os::windows::io::AsRawHandle, sync::mpsc, thread};
        const CANCELLED: &str = "cancelled by the test";
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        const READS: usize = 6;
        let temp = tempfile::tempdir().unwrap();
        let (provider_output, provider_end) = pipe().unwrap();
        // The provider: sort.exe lives until its input ends.
        let (provider_input, provider_input_writer) = pipe().unwrap();
        let provider_error = null_device(true).unwrap();
        let sort = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("sort.exe");
        let provider_job = create_job(None).unwrap();
        let provider = start_suspended(Start {
            application: &sort,
            command_line: command_line(sort.as_os_str(), []).unwrap(),
            environment: &Environment::inherited().block().unwrap(),
            directory: temp.path(),
            stdio: [&provider_input, &provider_end, &provider_error],
            job: &provider_job,
        })
        .unwrap();
        provider.thread.resume().unwrap();
        drop((provider_input, provider_error));
        // The constructor made the end inheritable only while it created the
        // provider; it stays so from here on, as if that moment lasted.
        // SAFETY: a live handle this test owns.
        let marked = unsafe {
            SetHandleInformation(
                provider_end.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        };
        assert_ne!(marked, 0);
        let limit = Duration::from_secs(300);
        let deadline = Instant::now() + limit;
        let cancel = Arc::new(AtomicBool::new(false));
        let reads: Vec<_> = (0..READS)
            .map(|index| {
                let directory = folder(temp.path());
                let alias = format!("alias.pause=!echo > started.{index}; sleep 600");
                let cancel = cancel.clone();
                thread::spawn(move || {
                    execute_within(
                        read_command(&directory),
                        &["-c", &alias, "pause"],
                        None,
                        OutputLimit::Strict(1024),
                        deadline,
                        limit,
                        || {
                            if cancel.load(Ordering::Acquire) {
                                Err(CheckpointError::Incomplete(CANCELLED.into()))
                            } else {
                                Ok(())
                            }
                        },
                    )
                })
            })
            .collect();
        let all_started = Instant::now() + Duration::from_secs(6);
        while (0..READS).any(|index| !temp.path().join(format!("started.{index}")).exists()) {
            assert!(Instant::now() < all_started, "the Git reads did not start");
            thread::sleep(Duration::from_millis(20));
        }
        // The provider ends and the app closes its own copy of the pipe end.
        drop(provider_input_writer);
        assert!(bytebite_code_owned_process::wait(
            &provider.process,
            Duration::from_secs(5)
        ));
        drop(provider_end);
        let (end, ended) = mpsc::channel();
        thread::spawn(move || {
            let mut rest = Vec::new();
            let _ = end.send(
                File::from(provider_output)
                    .read_to_end(&mut rest)
                    .map(|_| ()),
            );
        });
        let reached = ended.recv_timeout(Duration::from_secs(1));
        assert!(
            reads.iter().all(|read| !read.is_finished()),
            "a Git read ended before the pipe was checked"
        );
        assert!(
            matches!(reached, Ok(Ok(()))),
            "a Git read holds the provider's pipe end"
        );
        assert!(Instant::now() + Duration::from_secs(240) < deadline);
        let cancelled = Instant::now();
        cancel.store(true, Ordering::Release);
        for read in reads {
            let error = read.join().unwrap().err().unwrap().to_string();
            assert!(error.contains(CANCELLED), "{error}");
        }
        assert!(cancelled.elapsed() < Duration::from_secs(3));
    }

    /// A read whose deadline has passed creates no Git at all.
    #[cfg(windows)]
    #[test]
    fn a_deadline_already_past_starts_no_git() {
        let temp = tempfile::tempdir().unwrap();
        let directory = folder(temp.path());
        let result = discover(
            &directory,
            &["-c", "alias.mark=!echo > started", "mark"],
            1024,
            Instant::now(),
        );
        assert!(result.err().unwrap().to_string().contains("timed out"));
        // Long enough for a Git that was started to have written its mark.
        std::thread::sleep(Duration::from_millis(500));
        assert!(!temp.path().join("started").exists());
    }

    /// A read the caller's check cancels ends Git and everything it started,
    /// and returns within the one-second grace.
    #[cfg(windows)]
    #[test]
    fn a_cancelled_read_ends_its_git_within_the_grace() {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_OBJECT_0},
            System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        };
        let temp = tempfile::tempdir().unwrap();
        let directory = folder(temp.path());
        let pid_file = temp.path().join("child.pid");
        let cancel_after = Instant::now() + Duration::from_secs(10);
        let first_refusal = std::cell::Cell::new(None);
        let started = Instant::now();
        let result = execute_within(
            read_command(&directory),
            &[
                "-c",
                "alias.pause=!sleep 600 & cat /proc/$!/winpid > child.pid; wait",
                "pause",
            ],
            None,
            OutputLimit::Strict(1024),
            started + Duration::from_secs(300),
            Duration::from_secs(300),
            || {
                if pid_file.metadata().is_ok_and(|file| file.len() > 0)
                    || Instant::now() >= cancel_after
                {
                    first_refusal.set(first_refusal.get().or(Some(Instant::now())));
                    Err(CheckpointError::Incomplete("cancelled".into()))
                } else {
                    Ok(())
                }
            },
        );
        let returned = Instant::now();
        assert_eq!(result.err().unwrap().to_string(), "cancelled");
        let refused = first_refusal.get().unwrap();
        assert!(refused < cancel_after, "Git never started its child");
        assert!(returned - refused < Duration::from_millis(1500));
        let pid: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: a plain open by id; a null handle means it no longer exists.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if !handle.is_null() {
            // SAFETY: the handle is open and closed right after.
            let ended = unsafe { WaitForSingleObject(handle, 1000) } == WAIT_OBJECT_0;
            unsafe { CloseHandle(handle) };
            assert!(ended, "Git's descendant {pid} survived the cancel");
        }
    }

    #[test]
    fn prefix_retention_still_observes_late_git_errors() {
        let temp = tempfile::tempdir().unwrap();
        let directory = folder(temp.path());
        for command in [
            "alias.emit=!printf abcdef; exit 1",
            "alias.emit=!printf abcdef; echo warning >&2",
        ] {
            let output = execute_within(
                read_command(&directory),
                &["-c", command, "emit"],
                None,
                OutputLimit::Prefix(3),
                Instant::now() + Duration::from_secs(2),
                Duration::from_secs(2),
                || Ok(()),
            )
            .unwrap();
            assert_eq!(output.stdout, b"abc");
            assert!(checked_prefix(output).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn timeout_reaps_the_owned_process_group_and_closes_inherited_pipes() {
        let temp = tempfile::tempdir().unwrap();
        let directory = File::open(temp.path()).unwrap();
        let started = Instant::now();
        let result = discover(
            &directory,
            &["-c", "alias.pause=!echo $$ > child.pid; sleep 30", "pause"],
            1024,
            started + Duration::from_millis(600),
        );
        assert!(result.err().unwrap().to_string().contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(3));
        let pid: i32 = std::fs::read_to_string(temp.path().join("child.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // The caller reaps Git. A killed descendant's new parent may take
        // another scheduling turn to reap its zombie before kill(0) sees ESRCH.
        let reaped_by = Instant::now() + Duration::from_secs(1);
        loop {
            // SAFETY: signal 0 only tests the PID recorded by the fixture.
            if unsafe { libc::kill(pid, 0) } == -1 {
                assert_eq!(
                    std::io::Error::last_os_error().raw_os_error(),
                    Some(libc::ESRCH)
                );
                break;
            }
            assert!(Instant::now() < reaped_by, "Git descendant {pid} survived");
            thread::sleep(Duration::from_millis(5));
        }
    }
}
