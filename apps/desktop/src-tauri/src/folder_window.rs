//! Shows one of the app's own folders in the system's file manager. Callers pass fixed folders,
//! never a path from the renderer.
use std::{path::PathBuf, time::Duration};

const FAILED: &str = "Could not open the folder.";

pub(crate) async fn open(folder: PathBuf) -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(5), show(folder))
        .await
        .map_err(|_| "Opening the folder timed out.")?
}

#[cfg(target_os = "macos")]
async fn show(folder: PathBuf) -> Result<(), String> {
    use std::process::Stdio;
    let opened = tokio::process::Command::new("/usr/bin/open")
        .args(["-a", "Finder", "--"])
        .arg(folder)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status()
        .await;
    match opened {
        Ok(status) if status.success() => Ok(()),
        _ => Err(FAILED.into()),
    }
}

#[cfg(windows)]
async fn show(folder: PathBuf) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let address: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    crate::background_worker::run(FAILED, move || {
        crate::external_link::shell::open(&address).map_err(|_| FAILED.to_string())
    })
    .await?
}

#[cfg(not(any(target_os = "macos", windows)))]
async fn show(_: PathBuf) -> Result<(), String> {
    Err("Opening folders is unavailable on this platform.".into())
}
