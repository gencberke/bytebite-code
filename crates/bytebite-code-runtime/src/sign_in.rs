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
    // On Windows the provider's configuration directory is the working folder of a live
    // process for the whole sign-in, so it cannot be renamed or removed meanwhile.
    let directory = home_environment
        .map(|(_, home)| home.to_path_buf())
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(windows))]
    let started = Job::spawn_probe(
        Path::new("/bin/sh"),
        &directory,
        &shell,
        registry,
        home_environment,
        policy,
    )
    .await;
    #[cfg(windows)]
    let started = Job::spawn_joined_probe(
        executable,
        &directory,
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
