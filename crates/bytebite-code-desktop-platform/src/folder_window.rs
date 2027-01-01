//! Shows one of the app's own folders in the system's file manager. Callers pass fixed folders,
//! never a path from the renderer.
use std::{path::PathBuf, time::Duration};

const FAILED: &str = "Could not open the folder.";

pub async fn open(folder: PathBuf) -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(5), show(folder))
        .await
        .map_err(|_| "Opening the folder timed out.")?
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
async fn show(folder: PathBuf) -> Result<(), String> {
    use std::process::Stdio;
    #[cfg(target_os = "macos")]
    let (program, args) = ("/usr/bin/open", &["-a", "Finder", "--"][..]);
    #[cfg(target_os = "linux")]
    let (program, args) = ("/usr/bin/gio", &["open"][..]);
    let mut command = tokio::process::Command::new(program);
    #[cfg(target_os = "linux")]
    if let Some(name) = bytebite_code_runtime::app_only_variable() {
        command.env_remove(name);
    }
    let opened = command
        .args(args)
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
    tokio::task::spawn_blocking(move || crate::external_link::shell::open(&address))
        .await
        .map_err(|_| FAILED)?
        .map_err(|_| FAILED.to_string())
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
async fn show(_: PathBuf) -> Result<(), String> {
    Err("Opening folders is unavailable on this platform.".into())
}
