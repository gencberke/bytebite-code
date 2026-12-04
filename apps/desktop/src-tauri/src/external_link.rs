//! Web links open in the system browser (GEN-245). The webview has no new-window handler, so a
//! link that asks for a new window (a sign-in page, a link in a reply) would otherwise do nothing.

use std::{process::Stdio, time::Duration};
use tauri::Url;
use tokio::{process::Command, time::timeout};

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
    if !cfg!(target_os = "macos") {
        return Err("Opening web links is currently supported on macOS.".into());
    }
    let status = timeout(
        Duration::from_secs(10),
        Command::new("/usr/bin/open")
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
