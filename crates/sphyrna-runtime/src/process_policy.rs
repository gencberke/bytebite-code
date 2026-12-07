//! What a provider asks of the owned processes it starts beyond the launch
//! itself (GEN-298).
use std::{ffi::OsStr, time::Duration};

/// The default policy passes the app's whole environment and ends a job with
/// the kill sweep at once, as every provider did before GEN-298.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessPolicy {
    /// An inherited variable this names is left out of the child's
    /// environment. Values the launch sets on purpose, such as a profile's
    /// configuration directory, are added after it and kept.
    pub withheld_environment: Option<fn(&OsStr) -> bool>,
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
