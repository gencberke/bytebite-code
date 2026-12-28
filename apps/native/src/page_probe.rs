//! Exercise a real child view without starting the engine or opening a profile.
#[cfg(any(windows, target_os = "macos"))]
mod preview;
#[cfg(any(windows, target_os = "macos"))]
#[path = "preview/probe.rs"]
mod probe;
#[cfg(any(windows, target_os = "macos"))]
use preview::PageHost;

#[cfg(any(windows, target_os = "macos"))]
fn main() -> anyhow::Result<()> {
    // The standalone Windows probe also owns deferred profile cleanup.
    #[cfg(windows)]
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    #[cfg(windows)]
    let _guard = runtime.enter();
    probe::run()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("Use the Linux page renderer's sandbox test on this platform.")
}
