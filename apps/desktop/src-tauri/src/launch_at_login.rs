//! Opens the installed app when its user signs in to the system. The system's own list is the
//! only record, so a change made there shows here. Development and acceptance builds offer
//! nothing: they would register a build folder.
use auto_launch::{AutoLaunch, AutoLaunchBuilder, MacOSLaunchMode};

const FAILED: &str = "The system did not change the sign-in setting. Try again.";

fn entry() -> Option<AutoLaunch> {
    if cfg!(debug_assertions) || cfg!(feature = "acceptance") {
        return None;
    }
    // An AppImage runs from a mount that is gone after it quits.
    let path = std::env::var_os("APPIMAGE")
        .map(Into::into)
        .or_else(|| std::env::current_exe().ok())?;
    AutoLaunchBuilder::new()
        .set_app_name("ByteBite Code")
        .set_app_path(path.to_str()?)
        .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
        .build()
        .ok()
}

/// `None` where this build cannot open at sign-in.
#[tauri::command]
pub(super) async fn read_launch_at_login() -> Option<bool> {
    tokio::task::spawn_blocking(|| entry()?.is_enabled().ok())
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub(super) async fn set_launch_at_login(on: bool) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let entry = entry().ok_or(FAILED)?;
        if on { entry.enable() } else { entry.disable() }.map_err(|_| FAILED)
    })
    .await
    .map_err(|_| FAILED)?
    .map_err(Into::into)
}
