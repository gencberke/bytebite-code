//! Sidebar projections are shared with the client. The window owns its timer.
mod clock;
mod indicator;
pub use indicator::Indicator;
pub mod preview;

pub use bytebite_code_native_client::activity::*;
pub use clock::{clock_settled, shared_minute, sync_clock};
