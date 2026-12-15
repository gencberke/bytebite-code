use crate::{Job, ProcessPolicy, with_cleanup_error};
use sphyrna_provider::RuntimeRegistry;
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
    /// The probe did not finish within 10 seconds.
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
    let (mut job, input, output) = Job::spawn_probe(
        executable,
        workspace,
        arguments,
        registry,
        home_environment,
        policy,
    )
    .await
    .map_err(|error| describe(start_failure(executable, error)))?;
    drop(input);
    let result = timeout(PROBE_TIMEOUT, async {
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
        interpret(ProbeOutput {
            success: status.success,
            bytes,
        })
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
