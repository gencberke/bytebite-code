//! The renderer can reveal only the engine's fixed, validated diagnostic directory.
use bytebite_code_engine::Engine;
use std::{path::PathBuf, time::Duration};
use tauri::State;

#[tauri::command]
pub(crate) async fn open_provider_logs(engine: State<'_, Engine>) -> Result<(), String> {
    let engine = engine.inner().clone();
    let folder = crate::background_worker::run("Provider logs are unavailable.", move || {
        engine.provider_log_directory()
    })
    .await??;
    tokio::time::timeout(Duration::from_secs(5), open_folder(folder))
        .await
        .map_err(|_| "Opening provider logs timed out.")?
}

#[cfg(target_os = "macos")]
async fn open_folder(folder: PathBuf) -> Result<(), String> {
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
        _ => Err("Could not open the provider logs folder.".into()),
    }
}

#[cfg(windows)]
async fn open_folder(folder: PathBuf) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let address: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    crate::background_worker::run("Could not open the provider logs folder.", move || {
        crate::external_link::shell::open(&address)
            .map_err(|_| "Could not open the provider logs folder.".to_string())
    })
    .await?
}

#[cfg(not(any(target_os = "macos", windows)))]
async fn open_folder(_: PathBuf) -> Result<(), String> {
    Err("Opening provider logs is unavailable on this platform.".into())
}
