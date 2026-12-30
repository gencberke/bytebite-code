//! Windows counterpart of the shared folder launcher. GPUI uses Tokio directly.
use std::{os::windows::ffi::OsStrExt, path::PathBuf, time::Duration};

pub(super) async fn open(folder: PathBuf) -> Result<(), String> {
    let address: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let open = tokio::task::spawn_blocking(move || crate::browser::shell::open(&address));
    tokio::time::timeout(Duration::from_secs(5), open)
        .await
        .map_err(|_| "Opening the folder timed out.")?
        .map_err(|_| "Could not open the folder.")?
}
