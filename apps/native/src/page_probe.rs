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
    probe::run()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("Use the Linux page renderer's sandbox test on this platform.")
}
