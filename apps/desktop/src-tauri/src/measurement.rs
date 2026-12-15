//! Measurement builds only (GEN-62). The engine records; the host exposes the
//! aggregates to the WebView and marks its own start.

use bytebite_code_engine::measurement::{self, Aggregates};

/// Return and reset the engine's lock and commit aggregates.
#[tauri::command]
pub fn measure_take() -> Aggregates {
    measurement::take()
}

/// The host process entered `main`, before the window or the engine exist.
pub fn host_started() {
    measurement::record_event("startup.hostStarted", None, None, None, None);
}

/// `connect` is returning the engine snapshot to the renderer: at startup and
/// after every resync reconnect. The first one bounds when the window can show
/// engine state.
pub fn renderer_connected() {
    measurement::record_event("renderer.connected", None, None, None, None);
}
