//! Exercise a real child view without starting the engine or opening a profile.
// The probe drives only part of the host. The app uses the rest.
#[cfg(target_os = "macos")]
#[allow(dead_code)]
mod preview;
// The Windows host is standalone. The probe has no workspace or engine
// from which to read a page.
#[cfg(windows)]
#[allow(dead_code)]
mod preview {
    mod windows;
    pub(super) use windows::PageHost;
}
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
    let result = probe::run();
    #[cfg(windows)]
    {
        drop(_guard);
        PageHost::finish_cleanup();
        runtime.shutdown_timeout(std::time::Duration::from_secs(1));
    }
    result
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("Use the Linux page renderer's sandbox test on this platform.")
}
