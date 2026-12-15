//! Bounded read-only Git subprocesses, separate from capture/publication.
//! On Unix Git runs in its own process group; on Windows in its own job
//! (`git_read/windows.rs`). Either way a stop ends everything it started.
use crate::{CheckpointError, Result, git_process};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    fs::File,
    io::{Read, Write},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) struct ReadOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub limited: bool,
}

#[cfg(windows)]
mod windows;

struct ReadChild {
    child: Child,
    group: i32,
    #[cfg(windows)]
    tree: windows::ProcessTree,
    stopped: bool,
}

impl ReadChild {
    fn stop(&mut self) {
        if !self.stopped {
            // SAFETY: spawn created this process group; never target the caller's group.
            #[cfg(unix)]
            unsafe {
                libc::kill(-self.group, libc::SIGKILL)
            };
            #[cfg(windows)]
            self.tree.end();
            let _ = self.child.wait();
            self.stopped = true;
        }
    }
}

impl Drop for ReadChild {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Reads a pipe to its end, keeping at most `limit` bytes and flagging any excess.
pub(crate) fn drain(
    mut reader: impl Read,
    limit: usize,
    exceeded: Arc<AtomicBool>,
) -> std::io::Result<Vec<u8>> {
    let mut result = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let count = reader.read(&mut chunk)?;
        if count == 0 {
            return Ok(result);
        }
        let keep = count.min(limit.saturating_sub(result.len()));
        result.extend_from_slice(&chunk[..keep]);
        if keep < count {
            exceeded.store(true, Ordering::Release);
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
        limit,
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
    limit: usize,
    deadline: Instant,
    command_limit: Duration,
    check: impl Fn() -> Result<()>,
) -> Result<ReadOutput> {
    check()?;
    if Instant::now() >= deadline {
        return Err(CheckpointError::Incomplete("Git preview timed out".into()));
    }
    #[cfg(unix)]
    command.process_group(0);
    command
        .args(args)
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
    #[cfg(unix)]
    let child = command.spawn().map_err(spawn_error)?;
    #[cfg(windows)]
    let (child, tree) = windows::ProcessTree::spawn(&mut command).map_err(spawn_error)?;
    let mut process = ReadChild {
        group: child.id() as i32,
        child,
        #[cfg(windows)]
        tree,
        stopped: false,
    };
    let child = &mut process.child;
    let exceeded = Arc::new(AtomicBool::new(false));
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let output_limit = exceeded.clone();
    let error_limit = exceeded.clone();
    let output = thread::spawn(move || drain(stdout, limit, output_limit));
    let errors = thread::spawn(move || drain(stderr, 32 * 1024, error_limit));
    let writer = input.map(|data| {
        let mut stdin = child.stdin.take().unwrap();
        thread::spawn(move || stdin.write_all(&data))
    });
    let command_deadline = deadline.min(Instant::now() + command_limit);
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
            #[cfg(unix)]
            unsafe {
                libc::kill(-process.group, libc::SIGKILL);
            }
            // The job holds Git and everything it started.
            #[cfg(windows)]
            process.tree.end();
            break child.wait().map_err(|source| CheckpointError::Io {
                operation: "reap Git".into(),
                source,
            });
        }
        if let Err(error) = check() {
            break Err(error);
        }
        thread::sleep(Duration::from_millis(2));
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
        limited: exceeded.load(Ordering::Acquire),
    })
}

pub(crate) fn checked(output: ReadOutput) -> Result<Vec<u8>> {
    if output.limited {
        return Err(CheckpointError::Incomplete(
            "Git preview output limit exceeded".into(),
        ));
    }
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(CheckpointError::Incomplete(format!(
            "Git preview failed: {}",
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .next()
                .unwrap_or("command failed")
        )));
    }
    Ok(output.stdout)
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
            &sphyrna_contracts::path_spelling::canonical(path).unwrap(),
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
