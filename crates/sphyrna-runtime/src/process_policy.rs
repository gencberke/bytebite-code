//! What a provider asks of the owned processes it starts beyond the launch
//! itself (GEN-298).
use std::time::Duration;

/// The default policy ends a job with the kill sweep at once, as every
/// provider did before GEN-298.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessPolicy {
    /// How long `cleanup_async` lets the process end by itself.
    pub exit_grace: Option<ExitGrace>,
}

/// The bounded time an owned process may take to end by itself when the app
/// is done with it. Its input is closed first; past `after_input_closed`
/// every process of the job still running is sent SIGTERM; past
/// `after_terminate` the kill sweep ends whatever is left, descendants
/// included.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExitGrace {
    /// For the root process to exit by itself once its input is closed.
    pub after_input_closed: Duration,
    /// For every process of the job to exit after SIGTERM.
    pub after_terminate: Duration,
}
