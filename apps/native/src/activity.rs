//! Sidebar projections are shared with the client. The window owns its timer.
mod clock;

pub use bytebite_code_native_client::activity::*;
pub use clock::sync_clock;
