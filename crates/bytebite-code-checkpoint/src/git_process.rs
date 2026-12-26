use crate::{CheckpointError, GitRepository, Result};
use std::{
    ffi::OsString,
    io::{Seek, SeekFrom, Write},
    path::Path,
    process::{Command, Output, Stdio},
};

#[derive(Clone, Copy)]
pub(crate) enum Location {
    Worktree,
    Database,
}

pub(crate) fn base_command() -> Command {
    let mut command = Command::new("git");
    // An inherited GIT_DIR, GIT_INDEX_FILE, object directory, namespace, or
    // config override must never redirect operations to an unrelated repository.
    for (name, _) in std::env::vars_os() {
        if inherited_git_variable(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    command
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        // Replacement refs must not substitute different contents for a saved tree.
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        // Git invokes a reference-transaction hook even for update-ref.
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ]);
    command
}

/// Whether the environment variable `name` is one of Git's own.
#[cfg(unix)]
fn inherited_git_variable(name: &str) -> bool {
    name.starts_with("GIT_")
}

/// Windows variable names ignore letter case: `git_dir` is `GIT_DIR`.
#[cfg(windows)]
fn inherited_git_variable(name: &str) -> bool {
    name.get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("GIT_"))
}

#[cfg(unix)]
pub(crate) fn at_directory(command: &mut Command, directory: &std::fs::File) {
    use std::os::{fd::AsRawFd, unix::process::CommandExt};
    let fd = directory.as_raw_fd();
    // SAFETY: the pinned directory remains alive while this synchronous child
    // is spawned. fchdir is async-signal-safe and runs before exec.
    unsafe {
        command.pre_exec(move || {
            if libc::fchdir(fd) == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        });
    }
}

/// Start the command in the pinned folder `directory`, by its path, which
/// the pin keeps naming it. Without a path the start fails rather than run
/// Git in another folder.
#[cfg(windows)]
pub(crate) fn at_directory(command: &mut Command, directory: &std::fs::File) {
    match crate::pinned_folder::path_of(directory) {
        Ok(path) => command.current_dir(path),
        // A NUL in the folder makes the start itself fail.
        Err(_) => command.current_dir("\0"),
    };
}

#[cfg(unix)]
pub(crate) fn discovery_output(directory: &std::fs::File, args: &[&str]) -> Result<Output> {
    let mut command = base_command();
    at_directory(&mut command, directory);
    if crate::turn_budget::active() {
        return crate::turn_budget::git(command, args, None);
    }
    command
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| CheckpointError::Io {
            operation: format!("run git {}", args.join(" ")),
            source,
        })
}

/// Discovery on Windows: Git started at the pinned folder `directory` by the
/// app's process constructor, within the Turn's budget when one is running
/// and otherwise within a limit of its own.
#[cfg(windows)]
pub(crate) fn discovery_output(directory: &std::fs::File, args: &[&str]) -> Result<Output> {
    const DISCOVERY_BYTES: usize = 1024 * 1024;
    let mut command = base_command();
    at_directory(&mut command, directory);
    command.args(["-c", "core.longpaths=true"]);
    if crate::turn_budget::active() {
        return crate::turn_budget::git(command, args, None);
    }
    let output = crate::git_read::execute(
        command,
        args,
        None,
        DISCOVERY_BYTES,
        std::time::Instant::now() + std::time::Duration::from_secs(5),
    )?;
    if output.limited {
        return Err(CheckpointError::Incomplete(
            "Git discovery output limit exceeded".into(),
        ));
    }
    Ok(Output {
        status: output.status,
        stdout: output.stdout,
        stderr: output.stderr,
    })
}

pub(crate) fn discovery_checked(directory: &std::fs::File, args: &[&str]) -> Result<Vec<u8>> {
    check(args.join(" "), discovery_output(directory, args)?)
}

pub(crate) fn command(
    repository: &GitRepository,
    location: Location,
    index: Option<&Path>,
) -> Result<Command> {
    #[cfg(unix)]
    {
        repository.identity.verify()?;
        let mut command = base_command();
        match location {
            Location::Worktree => {
                at_directory(&mut command, &repository.identity.root_fd);
                command
                    .env("GIT_DIR", &repository.identity.git_path)
                    .env("GIT_COMMON_DIR", &repository.identity.common_path)
                    .env("GIT_WORK_TREE", ".");
            }
            Location::Database => {
                at_directory(&mut command, &repository.identity.common_fd);
                // Do not let a changed commondir file redirect object/ref writes.
                command.env("GIT_DIR", ".").env("GIT_COMMON_DIR", ".");
            }
        }
        if let Some(index) = index {
            command.env("GIT_INDEX_FILE", index);
        }
        Ok(command)
    }
    // Only a bounded Turn operation runs Git for a repository here: Git is
    // started by the app's process constructor within the operation's budget,
    // at the workspace root the operation keeps pinned, and with every Git
    // directory named by the absolute path discovery bound.
    #[cfg(windows)]
    {
        if !crate::turn_budget::active() {
            return Err(CheckpointError::Unsupported(
                "On Windows Git runs for a repository only within a Turn checkpoint operation"
                    .into(),
            ));
        }
        repository.identity.verify()?;
        let root = repository.identity.pinned_root()?;
        let mut command = base_command();
        at_directory(&mut command, &root);
        command.args(["-c", "core.longpaths=true"]);
        let identity = &repository.identity;
        match location {
            Location::Worktree => {
                command
                    .env("GIT_DIR", &identity.git_path)
                    .env("GIT_COMMON_DIR", &identity.common_path)
                    .env("GIT_WORK_TREE", ".");
            }
            Location::Database => {
                command
                    .env("GIT_DIR", &identity.common_path)
                    .env("GIT_COMMON_DIR", &identity.common_path);
            }
        }
        if let Some(index) = index {
            command.env("GIT_INDEX_FILE", index);
        }
        Ok(command)
    }
}

/// [`command`] run to its end within the Turn operation's budget.
#[cfg(windows)]
pub(crate) fn output(
    repository: &GitRepository,
    location: Location,
    index: Option<&Path>,
    args: &[&str],
) -> Result<Output> {
    let command = command(repository, location, index)?;
    let output = crate::turn_budget::git(command, args, None)?;
    repository.identity.verify()?;
    Ok(output)
}

#[cfg(unix)]
pub(crate) fn output(
    repository: &GitRepository,
    location: Location,
    index: Option<&Path>,
    args: &[&str],
) -> Result<Output> {
    let mut command = command(repository, location, index)?;
    #[cfg(unix)]
    if crate::turn_budget::active() {
        let output = crate::turn_budget::git(command, args, None)?;
        repository.identity.verify()?;
        return Ok(output);
    }
    let output = command
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| CheckpointError::Io {
            operation: format!("run git {}", args.join(" ")),
            source,
        })?;
    #[cfg(unix)]
    repository.identity.verify()?;
    Ok(output)
}

pub(crate) fn checked(
    repository: &GitRepository,
    location: Location,
    index: Option<&Path>,
    args: &[&str],
) -> Result<Vec<u8>> {
    check(args.join(" "), output(repository, location, index, args)?)
}

#[cfg(unix)]
pub(crate) fn checked_with_objects(
    repository: &GitRepository,
    index: &Path,
    objects: &Path,
    args: &[&str],
) -> Result<Vec<u8>> {
    let output = command(repository, Location::Database, Some(index))?
        .env("GIT_OBJECT_DIRECTORY", objects)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| CheckpointError::Io {
            operation: format!("run git {}", args.join(" ")),
            source,
        })?;
    #[cfg(unix)]
    repository.identity.verify()?;
    check(args.join(" "), output)
}

#[cfg(unix)]
pub(crate) fn with_input(
    repository: &GitRepository,
    index: &Path,
    objects: &Path,
    args: &[&str],
    input: &[u8],
) -> Result<Vec<u8>> {
    let input_file = spool_input(index, input)?;
    let output = command(repository, Location::Database, Some(index))?
        .env("GIT_OBJECT_DIRECTORY", objects)
        .args(args)
        .stdin(Stdio::from(input_file))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|source| CheckpointError::Io {
            operation: format!("run git {}", args.join(" ")),
            source,
        })?;
    #[cfg(unix)]
    repository.identity.verify()?;
    check(args.join(" "), output)
}

#[cfg(unix)]
fn spool_input(index: &Path, input: &[u8]) -> Result<std::fs::File> {
    // Spool input in the private directory before starting Git so a large
    // input and a full output pipe cannot block each other.
    let mut input_file = tempfile::tempfile_in(index.parent().expect("index has a parent"))
        .map_err(|source| CheckpointError::Io {
            operation: "create private Git input".into(),
            source,
        })?;
    input_file
        .write_all(input)
        .map_err(|source| CheckpointError::Io {
            operation: "write private Git input".into(),
            source,
        })?;
    input_file
        .seek(SeekFrom::Start(0))
        .map_err(|source| CheckpointError::Io {
            operation: "rewind private Git input".into(),
            source,
        })?;
    Ok(input_file)
}

pub(crate) fn checked_turn(args: &[&str], output: Output) -> Result<Vec<u8>> {
    if output.status.success() && !output.stderr.is_empty() {
        return Err(CheckpointError::Incomplete(format!(
            "Git {} warned: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim(),
        )));
    }
    check(args[0].into(), output)
}

#[cfg(unix)]
pub(crate) fn ignored_paths(
    repository: &GitRepository,
    index: &Path,
    input: Vec<u8>,
) -> Result<std::collections::BTreeSet<Vec<u8>>> {
    let args = ["check-ignore", "--no-index", "-z", "--stdin"];
    let mut command = command(repository, Location::Worktree, Some(index))?;
    let output = if crate::turn_budget::active() {
        crate::turn_budget::git(command, &args, Some(input))?
    } else {
        command
            .args(args)
            .stdin(Stdio::from(spool_input(index, &input)?))
            .output()
            .map_err(|source| CheckpointError::Io {
                operation: "run git check-ignore".into(),
                source,
            })?
    };
    repository.identity.verify()?;
    let warning = String::from_utf8_lossy(&output.stderr).trim().to_string();
    match output.status.code() {
        Some(0 | 1) if !warning.is_empty() => Err(CheckpointError::Incomplete(format!(
            "Git could not evaluate ignore rules without warnings: {warning}"
        ))),
        Some(0 | 1) => Ok(output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(<[u8]>::to_vec)
            .collect()),
        status => Err(CheckpointError::Git {
            operation: "check-ignore".into(),
            status,
            stderr: warning,
        }),
    }
}

/// What a failed Git command reports to the user: its stderr, or a plain
/// fallback when it printed nothing.
pub(crate) fn failure_message(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr).trim().to_string();
    if text.is_empty() {
        "Git could not complete the command.".into()
    } else {
        text
    }
}

/// Git stops walking at a mount boundary as well as at the filesystem root.
/// A corrupt or inaccessible .git marker must still surface as a failure.
pub(crate) fn outside_repository(output: &Output) -> bool {
    !output.status.success()
        && String::from_utf8_lossy(&output.stderr).lines().any(|line| {
            line == "fatal: not a git repository (or any of the parent directories): .git"
                || line.starts_with("fatal: not a git repository (or any parent up to mount point ")
        })
}

pub(crate) fn check(operation: String, output: Output) -> Result<Vec<u8>> {
    if !output.status.success() {
        return Err(CheckpointError::Git {
            operation,
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    Ok(output.stdout)
}

pub(crate) fn object_id(output: &[u8]) -> Result<String> {
    let value = std::str::from_utf8(output)
        .map_err(|_| CheckpointError::Invalid("Git returned a non-UTF-8 object id".into()))?
        .trim_end_matches('\n');
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(CheckpointError::Invalid(format!(
            "Invalid Git object id: {value}"
        )));
    }
    Ok(value.to_ascii_lowercase())
}

#[cfg(unix)]
pub(crate) fn os_string(bytes: Vec<u8>) -> Result<OsString> {
    use std::os::unix::ffi::OsStringExt;
    Ok(OsString::from_vec(bytes))
}

#[cfg(not(unix))]
pub(crate) fn os_string(bytes: Vec<u8>) -> Result<OsString> {
    String::from_utf8(bytes)
        .map(OsString::from)
        .map_err(|_| CheckpointError::Invalid("Git returned a non-UTF-8 path".into()))
}

/// Git's C-style path encoding for inputs that use newline or colon delimiters.
#[cfg(unix)]
pub(crate) fn quote_path(path: &std::ffi::OsStr, output: &mut Vec<u8>) {
    use std::os::unix::ffi::OsStrExt;
    quote_bytes(path.as_bytes(), output);
}

/// [`quote_path`] for Git for Windows, which reads a path as UTF-8. A path
/// that is not Unicode cannot be named to it; its replacement characters
/// name no file, so the Git command reading it fails.
#[cfg(windows)]
pub(crate) fn quote_path(path: &std::ffi::OsStr, output: &mut Vec<u8>) {
    quote_bytes(path.to_string_lossy().as_bytes(), output);
}

fn quote_bytes(bytes: &[u8], output: &mut Vec<u8>) {
    output.push(b'"');
    for &byte in bytes {
        match byte {
            b'"' | b'\\' => output.extend_from_slice(&[b'\\', byte]),
            b' '..=b'~' => output.push(byte),
            _ => output.extend_from_slice(&[
                b'\\',
                b'0' + (byte >> 6),
                b'0' + ((byte >> 3) & 7),
                b'0' + (byte & 7),
            ]),
        }
    }
    output.push(b'"');
}

/// One output pipe of a running Git, drained to its end on a thread of its
/// own. It keeps at most its cap and discards the rest, but never stops
/// reading, so Git never blocks writing to it. Shared by the branch checkout
/// and the worktree commands.
#[cfg(unix)]
pub(crate) struct PipeCapture {
    kept: std::sync::Arc<std::sync::Mutex<(Vec<u8>, bool)>>,
    ended: std::sync::mpsc::Receiver<()>,
}

/// What a [`PipeCapture`] read by the time it was collected.
#[cfg(unix)]
pub(crate) struct Captured {
    pub(crate) bytes: Vec<u8>,
    /// More arrived than the cap kept.
    pub(crate) over_cap: bool,
    /// The pipe reached its end; otherwise its reader was left behind.
    pub(crate) ended: bool,
}

#[cfg(unix)]
impl PipeCapture {
    pub(crate) fn start(mut pipe: impl std::io::Read + Send + 'static, limit: usize) -> Self {
        let kept = std::sync::Arc::new(std::sync::Mutex::new((Vec::new(), false)));
        let (end, ended) = std::sync::mpsc::channel();
        let shared = kept.clone();
        std::thread::spawn(move || {
            let mut chunk = [0; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => {
                        let mut kept = shared.lock().unwrap_or_else(|poison| poison.into_inner());
                        let keep = count.min(limit.saturating_sub(kept.0.len()));
                        kept.0.extend_from_slice(&chunk[..keep]);
                        kept.1 |= keep < count;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    // Losing Git's words is not fatal; its exit status is the result.
                    Err(_) => break,
                }
            }
            let _ = end.send(());
        });
        Self { kept, ended }
    }

    /// What was read by `until`, waiting on the reader's end rather than
    /// polling; a reader still busy then is left behind.
    pub(crate) fn collect(self, until: std::time::Instant) -> Captured {
        let ended = self
            .ended
            .recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
            .is_ok();
        let mut kept = self
            .kept
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        Captured {
            bytes: std::mem::take(&mut kept.0),
            over_cap: kept.1,
            ended,
        }
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    /// Windows variable names ignore letter case, so a lower-case Git
    /// variable would still redirect Git.
    #[test]
    fn a_git_variable_in_any_letter_case_is_not_passed_to_git() {
        const NAME: &str = "git_bytebite_code_inherited_probe";
        // SAFETY: Windows guards its environment block itself, and no other
        // test reads or writes this name.
        unsafe { std::env::set_var(NAME, "1") };
        let command = super::base_command();
        // SAFETY: as above.
        unsafe { std::env::remove_var(NAME) };
        assert!(
            command
                .get_envs()
                .any(|(name, value)| name.eq_ignore_ascii_case(NAME) && value.is_none()),
            "{NAME} would reach Git"
        );
    }
}
