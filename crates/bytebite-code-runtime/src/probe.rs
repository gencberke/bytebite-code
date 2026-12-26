use crate::{Input, Job, Output, ProcessPolicy, with_cleanup_error};
use bytebite_code_provider::RuntimeRegistry;
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{io::AsyncReadExt, time::timeout};

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// The stdout bound of an ordinary probe, such as a version.
pub const PROBE_OUTPUT_LIMIT: u64 = 64 * 1024;
/// The stdout bound of a probe that lists what the user set up, such as
/// every model or every configuration source, which can be far larger.
pub const LISTING_OUTPUT_LIMIT: u64 = 2 * 1024 * 1024;

/// What an owned, noninteractive probe printed and how it exited.
pub struct ProbeOutput {
    pub success: bool,
    pub bytes: Vec<u8>,
}

/// Windows starts the provider directly, so a provider that is not there
/// fails the start itself; it is still the provider that is missing, not the
/// check that could not run. Elsewhere a failed start is the launcher's.
#[cfg(windows)]
fn start_failure(executable: &Path, error: String) -> ProbeFailure {
    if executable.is_file() {
        ProbeFailure::Start(error)
    } else {
        ProbeFailure::Launch(error)
    }
}

#[cfg(not(windows))]
fn start_failure(_executable: &Path, error: String) -> ProbeFailure {
    ProbeFailure::Start(error)
}

/// The stage at which a probe failed, for each provider to word in its own text.
pub enum ProbeFailure {
    Start(String),
    Read(String),
    /// Stdout exceeded the probe's bound.
    Oversized,
    /// The launcher could not execute the CLI.
    Launch(String),
    /// The probe did not finish within its deadline.
    TimedOut,
    Cleanup(String),
}

/// Run `executable arguments` as an owned job, read at most 64 KiB of stdout
/// within 10 seconds and hand it to `interpret`. The job is always cleaned up;
/// a failed cleanup is joined after the first error instead of replacing it.
pub async fn probe<T>(
    executable: &Path,
    workspace: &Path,
    arguments: &[&str],
    registry: Option<Arc<dyn RuntimeRegistry>>,
    home_environment: Option<(&str, &Path)>,
    describe: fn(ProbeFailure) -> String,
    interpret: impl FnOnce(ProbeOutput) -> Result<T, String>,
) -> Result<T, String> {
    probe_bounded(
        executable,
        workspace,
        arguments,
        registry,
        home_environment,
        PROBE_OUTPUT_LIMIT,
        ProcessPolicy::default(),
        describe,
        interpret,
    )
    .await
}

/// [`probe`] reading at most `limit` bytes of stdout, with the provider's own
/// `policy` for the process.
#[allow(clippy::too_many_arguments)]
pub async fn probe_bounded<T>(
    executable: &Path,
    workspace: &Path,
    arguments: &[&str],
    registry: Option<Arc<dyn RuntimeRegistry>>,
    home_environment: Option<(&str, &Path)>,
    limit: u64,
    policy: ProcessPolicy,
    describe: fn(ProbeFailure) -> String,
    interpret: impl FnOnce(ProbeOutput) -> Result<T, String>,
) -> Result<T, String> {
    let job = Job::spawn_probe(
        executable,
        workspace,
        arguments,
        registry,
        home_environment,
        policy,
    )
    .await;
    collect(
        job,
        executable,
        limit,
        PROBE_TIMEOUT,
        describe,
        |output, _| interpret(output),
    )
    .await
}

/// Explicit plugin operations may fetch catalogs and packages. Never relay
/// arbitrary CLI output or prompts. In particular, stdin stays closed.
pub async fn plugin_command(
    executable: &Path,
    workspace: &Path,
    arguments: &[&str],
    registry: Arc<dyn RuntimeRegistry>,
    home_environment: Option<(&str, &Path)>,
    policy: ProcessPolicy,
    writing: bool,
) -> Result<Vec<u8>, String> {
    let job = Job::spawn_probe(
        executable,
        workspace,
        arguments,
        Some(registry),
        home_environment,
        policy,
    )
    .await;
    collect(job, executable, 12 * 1024 * 1024, Duration::from_secs(if writing {90} else {35}),
        |failure| match failure {
            ProbeFailure::Oversized => "The marketplace response was too large.",
            ProbeFailure::TimedOut => "The harness timed out. Refresh its plugins before trying again.",
            _ => "Could not verify the plugin operation. Check the harness and refresh.",
        }.into(),
        |out, _| if out.success {
            Ok(out.bytes)
        } else {
            Err("The harness could not complete this request. Check its version, sign-in and approval requirements in the CLI.".into())
        }
    ).await
}

/// A provider whose catalog command reports account state on stderr.
/// Interpret the bounded diagnostic here, never expose it as a UI error.
pub async fn catalog_probe<T>(
    executable: &Path,
    workspace: &Path,
    arguments: &[&str],
    registry: Option<Arc<dyn RuntimeRegistry>>,
    describe: fn(ProbeFailure) -> String,
    interpret: impl FnOnce(ProbeOutput, Option<String>) -> Result<T, String>,
) -> Result<T, String> {
    let job =
        Job::spawn_captured_probe(executable, workspace, arguments, registry, None, &[]).await;
    collect(
        job,
        executable,
        PROBE_OUTPUT_LIMIT,
        PROBE_TIMEOUT,
        describe,
        interpret,
    )
    .await
}

/// A usage CLI can start a private server, contact the account service and
/// list many quota groups. Capture bounded diagnostics only for these probes.
pub async fn usage_probe<T>(
    executable: &Path,
    workspace: &Path,
    arguments: &[&str],
    registry: Option<Arc<dyn RuntimeRegistry>>,
    provider: &str,
    interpret: impl FnOnce(&serde_json::Value) -> Result<T, String>,
) -> Result<T, String> {
    let job =
        Job::spawn_captured_probe(executable, workspace, arguments, registry, None, &[]).await;
    let describe = |failure| match failure {
        ProbeFailure::Start(error) | ProbeFailure::Read(error) | ProbeFailure::Cleanup(error) => {
            error
        }
        ProbeFailure::Oversized => format!("{provider} returned too much usage data."),
        ProbeFailure::Launch(_) => format!("{provider} could not start the usage request."),
        ProbeFailure::TimedOut => format!("{provider} did not answer the usage request."),
    };
    collect(
        job,
        executable,
        256 * 1024,
        Duration::from_secs(20),
        describe,
        |output, detail| {
            let reply = output.success.then(|| usage_reply(&output.bytes)).flatten();
            match reply {
                Some(reply) => interpret(&reply),
                None => Err(format!("{provider} could not read usage.")),
            }
            .map_err(|error| usage_error(provider, detail.as_deref()).unwrap_or(error))
        },
    )
    .await
}

fn usage_reply(bytes: &[u8]) -> Option<serde_json::Value> {
    // Skip banner and warning lines, then require one complete JSON object.
    let mut start = 0;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        if line.trim_ascii_start().starts_with(b"{") {
            return serde_json::from_slice(&bytes[start..]).ok();
        }
        start += line.len();
    }
    None
}

fn usage_error(provider: &str, detail: Option<&str>) -> Option<String> {
    // A CLI may echo credentials. Only a recognized category crosses the seam.
    let error = detail?.to_ascii_lowercase();
    if [
        "unauthorized",
        "not signed in",
        "not logged in",
        "authentication required",
        "token expired",
        "unauthenticated",
    ]
    .iter()
    .any(|phrase| error.contains(phrase))
    {
        Some(format!("Check your {provider} sign-in and refresh usage."))
    } else if [
        "network",
        "econnrefused",
        "enotfound",
        "timed out",
        "fetch failed",
        "econnreset",
    ]
    .iter()
    .any(|phrase| error.contains(phrase))
    {
        Some(format!(
            "Check your connection and refresh {provider} usage."
        ))
    } else {
        None
    }
}

async fn collect<T>(
    job: Result<(Job, Input, Output), String>,
    executable: &Path,
    limit: u64,
    deadline: Duration,
    describe: impl Fn(ProbeFailure) -> String,
    interpret: impl FnOnce(ProbeOutput, Option<String>) -> Result<T, String>,
) -> Result<T, String> {
    let (mut job, input, output) =
        job.map_err(|error| describe(start_failure(executable, error)))?;
    drop(input);
    let result = timeout(deadline, async {
        let mut bytes = Vec::new();
        output
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|error| describe(ProbeFailure::Read(error.to_string())))?;
        if bytes.len() as u64 > limit {
            return Err(describe(ProbeFailure::Oversized));
        }
        let status = job.version_status()?;
        if let Some(error) = status.error {
            return Err(describe(ProbeFailure::Launch(error)));
        }
        interpret(
            ProbeOutput {
                success: status.success,
                bytes,
            },
            job.failure_detail().await,
        )
    })
    .await
    .map_err(|_| describe(ProbeFailure::TimedOut))
    .and_then(|result| result);
    let cleanup = job
        .cleanup_async()
        .await
        .map_err(|error| describe(ProbeFailure::Cleanup(error)));
    let value = result.map_err(|error| with_cleanup_error(error, &cleanup))?;
    cleanup.map(|()| value)
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use super::*;

    async fn usage(script: &str) -> Result<bool, String> {
        usage_probe(
            Path::new("/bin/sh"),
            &std::env::temp_dir(),
            &["-c", script],
            None,
            "Test CLI",
            |reply| Ok(reply["ready"] == true),
        )
        .await
    }

    #[tokio::test]
    async fn usage_accepts_a_large_reply_after_a_warning_and_bounds_output() {
        let reply =
            usage(r#"echo warning; printf '{"ready":true,"padding":"%070000d"}\n' 0"#).await;
        assert_eq!(reply, Ok(true));
        let overflow = usage(r#"printf '{"ready":true,"padding":"%0300000d"}\n' 0"#).await;
        assert_eq!(
            overflow.unwrap_err(),
            "Test CLI returned too much usage data."
        );
    }

    #[tokio::test]
    async fn usage_reports_a_sign_in_error_without_echoing_cli_output() {
        let error = usage("echo 'Error: unauthorized private-data' >&2; exit 1")
            .await
            .unwrap_err();
        assert_eq!(error, "Check your Test CLI sign-in and refresh usage.");
    }
}
