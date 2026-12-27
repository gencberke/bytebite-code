//! Web links open in the system browser (GEN-245). The webview has no new-window handler, so a
//! link that asks for a new window (a sign-in page, a link in a reply) would otherwise do nothing.

use tauri::Url;

/// Only web addresses leave the app; anything else is refused before a process starts.
fn web_address(address: &str) -> Result<Url, String> {
    let url = Url::parse(address).map_err(|_| "The link is not a web address.".to_string())?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        _ => Err("Only web links open in the browser.".into()),
    }
}

#[tauri::command]
pub(crate) async fn open_external_link(url: String) -> Result<(), String> {
    let url = web_address(&url)?;
    open_web_address(&url).await
}

/// The system launcher hands the address to the default browser and returns.
#[cfg(any(target_os = "macos", target_os = "linux"))]
async fn open_web_address(url: &Url) -> Result<(), String> {
    use std::{process::Stdio, time::Duration};
    use tokio::{process::Command, time::timeout};
    #[cfg(target_os = "macos")]
    let mut launcher = Command::new("/usr/bin/open");
    #[cfg(target_os = "linux")]
    let mut launcher = {
        let mut command = Command::new("/usr/bin/gio");
        command.arg("open");
        if let Some(name) = bytebite_code_runtime::app_only_variable() {
            command.env_remove(name);
        }
        command
    };
    let status = timeout(
        Duration::from_secs(10),
        launcher
            .arg(url.as_str())
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status(),
    )
    .await
    .map_err(|_| "The browser did not respond to the request to open the link.".to_string())?
    .map_err(|error| format!("Could not open the link: {error}"))?;
    if !status.success() {
        return Err(format!("The link could not be opened ({status})."));
    }
    Ok(())
}

/// The shell's open of the address, which goes to the default browser; no command interpreter.
#[cfg(windows)]
async fn open_web_address(url: &Url) -> Result<(), String> {
    use std::time::Duration;
    use tokio::time::timeout;
    let address: Vec<u16> = url.as_str().encode_utf16().chain([0]).collect();
    timeout(
        Duration::from_secs(10),
        tokio::task::spawn_blocking(move || shell::open(&address)),
    )
    .await
    .map_err(|_| "The browser did not respond to the request to open the link.".to_string())?
    .map_err(|error| format!("Could not open the link: {error}"))?
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
async fn open_web_address(_url: &Url) -> Result<(), String> {
    Err("Opening web links is not available on this platform yet.".into())
}

#[cfg(windows)]
pub(crate) mod shell {
    use windows_sys::Win32::{
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };

    /// `address` is a validated web address or the fixed provider log folder, NUL-terminated. ShellExecute may hand it to a shell
    /// extension through COM, so this thread joins an apartment for the call.
    pub(crate) fn open(address: &[u16]) -> Result<(), String> {
        let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
        // SAFETY: both strings are NUL-terminated and outlive the call; no window owns it.
        let joined = unsafe {
            CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                address.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if joined >= 0 {
            // SAFETY: balances the successful CoInitializeEx above on this thread.
            unsafe { CoUninitialize() };
        }
        // ShellExecute reports success as a value above 32.
        if result > 32 {
            Ok(())
        } else {
            Err(format!(
                "The link could not be opened (shell error {result})."
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::web_address;

    #[test]
    fn only_web_addresses_open_in_the_browser() {
        assert!(web_address("https://auth.example.com/oauth?x=1").is_ok());
        assert!(web_address("http://localhost:3000/").is_ok());
        assert!(web_address("file:///etc/passwd").is_err());
        assert!(web_address("javascript:alert(1)").is_err());
        assert!(web_address("-a Calculator").is_err());
    }
}
