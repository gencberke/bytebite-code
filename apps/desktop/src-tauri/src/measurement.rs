//! Measurement builds only (GEN-62). The engine records; the host exposes the
//! aggregates to the WebView and marks its own start.

use sphyrna_engine::measurement::{self, Aggregates};

/// Return and reset the engine's lock and commit aggregates.
#[tauri::command]
pub fn measure_take() -> Aggregates {
    measurement::take()
}

/// The host process entered `main`, before the window or the engine exist.
pub fn host_started() {
    measurement::record_event("startup.hostStarted", None, None, None, None);
}
