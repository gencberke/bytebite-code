//! How the app ends the Claude Code processes it starts (GEN-298).
//!
//! Every `claude` using one configuration directory shares one stored login,
//! and its refresh token is replaced on each renewal. A process killed after
//! the server issued a new token and before it saved it leaves the next one a
//! refused token, after which the CLI signs out every Claude Code using that
//! login. So the app lets a Claude process end by itself before the kill sweep.
use sphyrna_runtime::{ExitGrace, ProcessPolicy};
use std::time::Duration;

/// An idle Claude process exits by itself once its input closes, and the CLI
/// waits briefly for a renewal in flight. 3 s for that, then SIGTERM and 2 s,
/// then the kill sweep (at most 2 s): 7 s at worst, inside Quit's 10 s limit
/// and no longer than Codex's stop followed by its kill.
const EXIT_GRACE: ExitGrace = ExitGrace {
    after_input_closed: Duration::from_secs(3),
    after_terminate: Duration::from_secs(2),
};

/// A Turn that ended without Claude confirming it stopped, such as a Stop it
/// did not answer or Quit during the Turn, leaves the process working, and
/// closing its input does not end it. It is asked to end at once and given
/// the 700 ms the app waited for it before GEN-298, so the next message
/// waits no longer than it did.
const BUSY_EXIT_GRACE: ExitGrace = ExitGrace {
    after_input_closed: Duration::ZERO,
    after_terminate: Duration::from_millis(700),
};

/// Every Claude process but a sign-in, which ends by itself when it is done
/// and is otherwise cancelled by the user.
pub(crate) const POLICY: ProcessPolicy = ProcessPolicy {
    exit_grace: Some(EXIT_GRACE),
};

/// The grace of a runtime's process, which depends on whether its last Turn
/// left it working.
pub(crate) fn exit_grace(busy: bool) -> ExitGrace {
    if busy { BUSY_EXIT_GRACE } else { EXIT_GRACE }
}
