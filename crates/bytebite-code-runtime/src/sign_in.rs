use crate::{Job, ProcessPolicy, with_cleanup_error};
use bytebite_code_provider::RuntimeRegistry;
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{io::AsyncReadExt, sync::oneshot, time::timeout};

/// How long a sign-in may wait for the user to finish in the browser.
pub const SIGN_IN_LIMIT: Duration = Duration::from_secs(10 * 60);
const LINE_LIMIT: usize = 4 * 1024;
/// The shell joins the CLI's stderr to its stdout: Codex prints its sign-in address on stderr,
/// Claude Code on stdout, and an owned probe job reads only stdout. Windows starts no shell; its
/// job joins the two streams itself.
#[cfg(not(windows))]
const JOIN_STREAMS: &str = "exec \"$0\" \"$@\" 2>&1";

/// Run a provider's sign-in command as an owned job in its configuration directory and wait
/// until it exits, is cancelled or runs past `limit`. Each printed line goes to `on_line`; the
/// job is always cleaned up, and a failed cleanup is added to the first error. `policy` is the
/// provider's own for its process.
#[allow(clippy::too_many_arguments)]
pub async fn sign_in(
    executable: &Path,
    arguments: &[&str],
    registry: Option<Arc<dyn RuntimeRegistry>>,
    home_environment: Option<(&str, &Path)>,
    policy: ProcessPolicy,
    limit: Duration,
    cancel: oneshot::Receiver<()>,
    on_line: impl FnMut(&str) + Send,
) -> Result<(), String> {
    // On Windows the provider's configuration directory is the working folder of a live
    // process for the whole sign-in, so it cannot be renamed or removed meanwhile.
    let directory = home_environment
        .map(|(_, home)| home.to_path_buf())
        .unwrap_or_else(std::env::temp_dir);
    sign_in_from(
        &directory,
        executable,
        arguments,
        registry,
        home_environment,
        policy,
        limit,
        cancel,
        on_line,
    )
    .await
}

/// The same run from a chosen folder, for a sign-in that depends on where it starts.
#[allow(clippy::too_many_arguments)]
async fn sign_in_from(
    directory: &Path,
    executable: &Path,
    arguments: &[&str],
    registry: Option<Arc<dyn RuntimeRegistry>>,
    home_environment: Option<(&str, &Path)>,
    policy: ProcessPolicy,
    limit: Duration,
    cancel: oneshot::Receiver<()>,
    mut on_line: impl FnMut(&str) + Send,
) -> Result<(), String> {
    #[cfg(not(windows))]
    let executable = executable
        .to_str()
        .ok_or("The provider executable path is not valid text")?;
    #[cfg(not(windows))]
    let mut shell = vec!["-c", JOIN_STREAMS, executable];
    #[cfg(not(windows))]
    shell.extend_from_slice(arguments);
    #[cfg(not(windows))]
    let started = Job::spawn_probe(
        Path::new("/bin/sh"),
        directory,
        &shell,
        registry,
        home_environment,
        policy,
    )
    .await;
    #[cfg(windows)]
    let started = Job::spawn_joined_probe(
        executable,
        directory,
        arguments,
        registry,
        home_environment,
        policy,
    )
    .await;
    let (mut job, input, mut output) =
        started.map_err(|error| format!("Could not start the sign-in: {error}"))?;
    // Closed input: a CLI that falls back to asking for a pasted code keeps waiting for the
    // browser instead (Claude Code), and the user can cancel.
    drop(input);
    let mut last = None;
    let read = async {
        let mut line = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            let size = output
                .read(&mut chunk)
                .await
                .map_err(|error| error.to_string())?;
            if size == 0 {
                break;
            }
            for &byte in &chunk[..size] {
                if matches!(byte, b'\n' | b'\r') {
                    finish_line(&mut line, &mut last, &mut on_line);
                } else if line.len() < LINE_LIMIT {
                    line.push(byte);
                }
            }
        }
        finish_line(&mut line, &mut last, &mut on_line);
        job.version_status()
    };
    let result = tokio::select! {
        result = timeout(limit, read) => match result {
            Ok(Ok(status)) if status.success => Ok(()),
            Ok(Ok(status)) => Err(last
                .clone()
                .or(status.error)
                .unwrap_or_else(|| "The sign-in did not finish.".into())),
            Ok(Err(error)) => Err(error),
            Err(_) => Err("The sign-in timed out. Try again.".into()),
        },
        _ = cancel => Err("Sign-in cancelled.".into()),
    };
    let cleanup = job.cleanup_async().await;
    result.map_err(|error| with_cleanup_error(error, &cleanup))?;
    cleanup
}

/// Sign in to an MCP server. The CLI's output can hold authorization details,
/// so a failure names the next step and never repeats a printed line.
#[allow(clippy::too_many_arguments)]
pub async fn server_sign_in(
    executable: &Path,
    workspace: &Path,
    arguments: &[&str],
    terminal: bool,
    home_environment: Option<(&str, &Path)>,
    policy: ProcessPolicy,
    request: bytebite_code_provider::sign_in::SignInRequest,
) -> Result<(), String> {
    const FAILED: &str =
        "The sign-in did not finish. Try again, or sign in to this server from the harness.";
    let wrapped = if terminal {
        Some(in_terminal(executable, arguments).ok_or(FAILED)?)
    } else {
        None
    };
    let (executable, arguments) = match &wrapped {
        Some((program, list)) => (*program, list.iter().map(String::as_str).collect()),
        None => (executable, arguments.to_vec()),
    };
    sign_in_from(
        workspace,
        executable,
        &arguments,
        request.registry,
        home_environment,
        policy,
        SIGN_IN_LIMIT,
        request.cancel,
        |_| {},
    )
    .await
    .map_err(|_| FAILED.into())
}

/// Whether this system can give a sign-in a terminal of its own.
pub const TERMINAL_SIGN_IN: bool = cfg!(any(target_os = "macos", target_os = "linux"));

/// Claude Code refuses this sign-in without a terminal. The system's `script`
/// gives it one, and closing the job closes that terminal.
#[cfg(target_os = "macos")]
fn in_terminal(executable: &Path, arguments: &[&str]) -> Option<(&'static Path, Vec<String>)> {
    let mut list = vec!["-q".into(), "/dev/null".into(), executable.to_str()?.into()];
    list.extend(arguments.iter().map(|a| a.to_string()));
    Some((Path::new("/usr/bin/script"), list))
}
#[cfg(target_os = "linux")]
fn in_terminal(executable: &Path, arguments: &[&str]) -> Option<(&'static Path, Vec<String>)> {
    let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
    let command = std::iter::once(executable.to_str()?)
        .chain(arguments.iter().copied())
        .map(quote)
        .collect::<Vec<_>>()
        .join(" ");
    Some((
        // `script` runs the command in $SHELL, and this quoting is for a POSIX shell.
        Path::new("/usr/bin/env"),
        vec![
            "SHELL=/bin/sh".into(),
            "script".into(),
            "-qec".into(),
            command,
            "/dev/null".into(),
        ],
    ))
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn in_terminal(_: &Path, _: &[&str]) -> Option<(&'static Path, Vec<String>)> {
    None
}

fn finish_line(line: &mut Vec<u8>, last: &mut Option<String>, on_line: &mut impl FnMut(&str)) {
    let text = String::from_utf8_lossy(line).trim().to_owned();
    line.clear();
    if text.is_empty() {
        return;
    }
    on_line(&text);
    *last = Some(text);
}

/// The first web address in a line the CLI printed, without trailing punctuation.
pub fn sign_in_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let url = line[start..]
        .split_whitespace()
        .next()?
        .trim_end_matches(['.', ',', ')', '>', '"', '\'']);
    Some(url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::sign_in_url;

    #[test]
    fn finds_the_address_in_a_printed_line() {
        assert_eq!(
            sign_in_url("If the browser didn't open, visit: https://example.test/a?b=c."),
            Some("https://example.test/a?b=c".into())
        );
        assert_eq!(sign_in_url("Opening browser to sign in…"), None);
    }
}
