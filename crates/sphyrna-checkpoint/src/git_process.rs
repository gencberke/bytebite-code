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
        if name.to_string_lossy().starts_with("GIT_") {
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

#[cfg(unix)]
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
    #[cfg(not(unix))]
    {
        let _ = (repository, location, index);
        Err(CheckpointError::Unsupported(
            "Checkpoint capture requires Unix file-descriptor APIs".into(),
        ))
    }
}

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

pub(crate) fn checked_with_objects(
    repository: &GitRepository,
    index: &Path,
    objects: &Path,
    args: &[&str],
) -> Result<Vec<u8>> {
    #[cfg(unix)]
    if crate::turn_budget::active() {
        return bounded_with_objects(repository, Some(index), objects, args, None);
    }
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

pub(crate) fn with_input(
    repository: &GitRepository,
    index: &Path,
    objects: &Path,
    args: &[&str],
    input: &[u8],
) -> Result<Vec<u8>> {
    #[cfg(unix)]
    if crate::turn_budget::active() {
        return bounded_with_objects(repository, Some(index), objects, args, Some(input.to_vec()));
    }
    // Spool index entries to the private temp directory so a failing Git
    // process cannot deadlock against a full stderr pipe while we write stdin.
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
pub(crate) fn bounded_with_objects(
    repository: &GitRepository,
    index: Option<&Path>,
    objects: &Path,
    args: &[&str],
    input: Option<Vec<u8>>,
) -> Result<Vec<u8>> {
    let mut command = command(repository, Location::Database, index)?;
    command.env("GIT_OBJECT_DIRECTORY", objects);
    let output = crate::turn_budget::git(command, args, input)?;
    repository.identity.verify()?;
    checked_turn(args, output)
}

#[cfg(unix)]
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
pub(crate) fn ignored(
    repository: &GitRepository,
    index: &Path,
    path: &Path,
    directory: bool,
) -> Result<bool> {
    use std::os::unix::ffi::OsStrExt;
    let mut input = path.as_os_str().as_bytes().to_vec();
    if directory {
        input.push(b'/');
    }
    input.push(0);
    let args = ["check-ignore", "--no-index", "-z", "--stdin"];
    let mut command = command(repository, Location::Worktree, Some(index))?;
    let output = if crate::turn_budget::active() {
        crate::turn_budget::git(command, &args, Some(input))?
    } else {
        let mut child = command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| CheckpointError::Io {
                operation: "run git check-ignore".into(),
                source,
            })?;
        let written = child.stdin.take().expect("piped stdin").write_all(&input);
        let output = child
            .wait_with_output()
            .map_err(|source| CheckpointError::Io {
                operation: "wait for git check-ignore".into(),
                source,
            })?;
        written.map_err(|source| CheckpointError::Io {
            operation: "write to git check-ignore".into(),
            source,
        })?;
        output
    };
    repository.identity.verify()?;
    let warning = String::from_utf8_lossy(&output.stderr).trim().to_string();
    match output.status.code() {
        Some(0 | 1) if !warning.is_empty() => Err(CheckpointError::Incomplete(format!(
            "Git could not evaluate ignore rules without warnings: {warning}"
        ))),
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        status => Err(CheckpointError::Git {
            operation: "check-ignore".into(),
            status,
            stderr: warning,
        }),
    }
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
    output.push(b'"');
    for &byte in path.as_bytes() {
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
