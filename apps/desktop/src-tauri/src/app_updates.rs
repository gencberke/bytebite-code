//! Public GitHub Releases are the catalog. The renderer can choose a channel
//! and confirm a version, never supply a download URL, key or installer.
use bytebite_code_engine::Engine;
use semver::Version;
use serde::Deserialize;
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_updater::{Update, UpdaterExt};

#[cfg(target_os = "linux")]
mod linux;

const CATALOG: &str = "https://api.github.com/repos/gencberke/bytebite-code/releases";
const DOWNLOADS: &str = "https://github.com/gencberke/bytebite-code/releases/download";
const NETWORK: &str = "Could not check GitHub Releases. Try again later.";
const BUSY: &str = "Finish active work, sign-ins and provider updates before restarting.";
#[cfg(target_os = "linux")]
const UNSUPPORTED: &str = "Use your package manager to update ByteBite Code on Linux.";
#[cfg(not(target_os = "linux"))]
const UNSUPPORTED: &str = "Install a release build to receive app updates.";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    prerelease: bool,
    draft: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

fn is_beta_prerelease(pre: &str) -> bool {
    pre.strip_prefix("beta.").is_some_and(|n| {
        !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())
    })
}

// pacman reserves a neighboring .sig for its own OpenPGP signatures.
fn signature_name(file: &str) -> String {
    if file.ends_with(".pkg.tar.zst") {
        format!("{file}.updater.sig")
    } else {
        format!("{file}.sig")
    }
}

fn candidate(releases: &[Release], current: &Version, beta: bool, file: &str) -> Option<Version> {
    let signature = signature_name(file);
    releases
        .iter()
        .filter(|r| !r.draft && (beta || !r.prerelease))
        .filter(|r| {
            r.assets.iter().any(|a| a.name == file) && r.assets.iter().any(|a| a.name == signature)
        })
        .filter_map(|r| r.tag_name.strip_prefix('v')?.parse::<Version>().ok())
        .filter(|v| {
            v.build.is_empty()
                && (v.pre.is_empty() || (beta && is_beta_prerelease(v.pre.as_str())))
                && v > current
        })
        .max()
}

fn package() -> Result<&'static str, &'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("ByteBite-Code-macos-arm64.app.tar.gz"),
        ("macos", "x86_64") => Ok("ByteBite-Code-macos-x64.app.tar.gz"),
        ("windows", "x86_64") => Ok("ByteBite-Code-windows-x64-setup.exe"),
        #[cfg(target_os = "linux")]
        ("linux", "x86_64") => linux::destination()
            .map(|target| target.asset())
            .map_err(|_| UNSUPPORTED),
        _ => Err(UNSUPPORTED),
    }
}

fn client() -> Result<reqwest::Client, &'static str> {
    reqwest::Client::builder()
        .user_agent("ByteBite-Code")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| NETWORK)
}

fn offer(
    releases: &[Release],
    current: &Version,
    beta: bool,
    file: &str,
) -> Option<(String, String)> {
    let version = candidate(releases, current, beta, file)?.to_string();
    let tag = format!("v{version}");
    let release = releases.iter().find(|r| r.tag_name == tag)?;
    Some((version, release.body.clone().unwrap_or_default()))
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    beta: bool,
) -> Result<Option<(String, String)>, &'static str> {
    if !app.config().plugins.0.contains_key("updater") {
        return Err(UNSUPPORTED);
    }
    let file = package()?;
    let releases = client()?
        .get(format!("{CATALOG}?per_page=100"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| NETWORK)?
        .json::<Vec<Release>>()
        .await
        .map_err(|_| NETWORK)?;
    Ok(offer(&releases, &app.package_info().version, beta, file))
}

#[derive(Default)]
pub struct AppUpdates {
    installing: tokio::sync::Mutex<()>,
    pending: Mutex<Option<(Update, Vec<u8>)>>,
}

/// Serialize the Quit decision with the final admission check. If Quit wins,
/// the downloader sees a closing lifetime and cannot request a restart.
pub fn exit_transition<T>(
    app: &AppHandle,
    transition: impl FnOnce(&crate::window_close::Lifetime) -> T,
) -> T {
    let updates = app.state::<AppUpdates>();
    let _pending = updates
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    transition(&app.state::<crate::window_close::Lifetime>())
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    beta: bool,
    version: String,
) -> Result<(), &'static str> {
    let updates = app.state::<AppUpdates>();
    let _guard = updates
        .installing
        .try_lock()
        .map_err(|_| "An app update is already running.")?;
    let engine = app.state::<Engine>();
    if engine.has_live_work() || engine.installer_running() || crate::remote_access::active(&app) {
        return Err(BUSY);
    }
    if check_app_update(app.clone(), beta)
        .await?
        .as_ref()
        .map(|(v, _)| v)
        != Some(&version)
    {
        return Err("The release changed. Check again.");
    }
    let file = package()?;
    let url = format!("{DOWNLOADS}/v{version}/{file}");
    let signature = client()?
        .get(format!("{DOWNLOADS}/v{version}/{}", signature_name(file)))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| NETWORK)?
        .text()
        .await
        .map_err(|_| NETWORK)?;
    // restore_update verifies the signed version as well as the package bytes.
    let mut update = app
        .updater_builder()
        .endpoints(vec![CATALOG.parse().map_err(|_| NETWORK)?])
        .map_err(|_| NETWORK)?
        .build()
        .map_err(|_| UNSUPPORTED)?
        .restore_update(
            serde_json::json!({"version": version, "url": url, "signature": signature.trim()}),
        )
        .map_err(|_| NETWORK)?
        .ok_or("Check for updates again.")?;
    update.timeout = Some(Duration::from_secs(300));
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|_| "Download or signature verification failed. Check again.")?;
    // An ordinary Quit during the download must never turn into an install.
    let mut pending = updates.pending.lock().map_err(|_| BUSY)?;
    if app.state::<crate::window_close::Lifetime>().closing()
        || crate::remote_access::active(&app)
        || !engine.reserve_idle_shutdown()
    {
        return Err(BUSY);
    }
    *pending = Some((update, bytes));
    drop(pending);
    app.exit(0);
    Ok(())
}

/// Run only after the ordinary Quit path has retired agents, jobs and notifications.
/// NSIS exits the process itself. macOS returns after replacing the bundle.
pub async fn finish(app: &AppHandle, clean: bool) {
    let Some((update, bytes)) = app
        .state::<AppUpdates>()
        .pending
        .lock()
        .ok()
        .and_then(|mut p| p.take())
    else {
        return;
    };
    let handle = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if clean
            && handle.state::<Engine>().release_history_for_restart()
            && install_and_relaunch(&handle, update, bytes).is_ok()
        {
            return;
        }
        handle
            .dialog()
            .message("ByteBite Code could not finish updating. Reopen the app and check again.")
            .blocking_show();
    })
    .await;
}

// The Windows installer takes over and exits this process on success.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn install_and_relaunch(
    _: &AppHandle,
    update: Update,
    bytes: Vec<u8>,
) -> tauri_plugin_updater::Result<()> {
    update.install(bytes)
}

#[cfg(target_os = "linux")]
fn install_and_relaunch(
    _: &AppHandle,
    update: Update,
    bytes: Vec<u8>,
) -> tauri_plugin_updater::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;

    let destination = linux::destination()?;
    let binary = std::env::current_exe()?;
    linux::install(destination, &bytes, &update.version)?;
    after_exit(std::process::id(), &binary)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn install_and_relaunch(
    app: &AppHandle,
    update: Update,
    bytes: Vec<u8>,
) -> tauri_plugin_updater::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;

    // Resolve the same destination as the updater before it swaps the bundle.
    let env = app.env();
    let binary = tauri::process::current_binary(&env)?;
    let bundle = tauri_plugin_updater::extract_path_from_executable(&binary)?;
    if bundle.extension().is_none_or(|ext| ext != "app") {
        return Err(tauri_plugin_updater::Error::FailedToDetermineExtractPath);
    }
    update.install(bytes)?;
    // Tauri's request_restart uses open -n while this instance still owns its
    // Dock tile. Let Quit complete first, then use a normal LaunchServices open.
    after_exit(std::process::id(), "/usr/bin/open")
        .arg(bundle)
        .arg("--args")
        .args(env.args_os.iter().skip(1))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn after_exit(pid: u32, program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    // Only positional arguments cross the shell boundary. Bound the wait in
    // case shutdown stalls or the PID is reused.
    let mut command = std::process::Command::new("/bin/sh");
    // The new instance would take an inherited limit for the user's own.
    #[cfg(target_os = "linux")]
    if let Some(name) = bytebite_code_runtime::app_only_variable() {
        command.env_remove(name);
    }
    command
        .args([
            "-c",
            r#"
        failed() {
            if [ "$platform" = linux ]; then
                /usr/bin/logger -t bytebite-code "Update installed but restart failed"
                exec /usr/bin/gdbus call --session --dest org.freedesktop.Notifications \
                  --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify \
                  "ByteBite Code" 0 "" "ByteBite Code could not restart" "Reopen the app to finish the update." "[]" "{}" 0
            fi
            exec /usr/bin/osascript -e 'display alert "ByteBite Code could not restart" message "Reopen the app to finish the update."'
        }
        platform=$1
        pid=$2
        shift 2
        remaining=300
        while kill -0 "$pid" 2>/dev/null; do
            [ "$remaining" -gt 0 ] || failed
            /bin/sleep 0.1 || failed
            remaining=$((remaining - 1))
        done
        "$@" || failed
    "#,
            "bytebite-relaunch",
        ])
        .arg(std::env::consts::OS)
        .arg(pid.to_string())
        .arg(program);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arch_requires_its_own_updater_signature_even_when_debian_is_available() {
        let file = "ByteBite-Code-linux-x64.pkg.tar.zst";
        let mut releases = [Release {
            tag_name: "v0.4.0".to_owned(),
            prerelease: false,
            draft: false,
            body: None,
            assets: [
                "ByteBite-Code-linux-x64.deb",
                "ByteBite-Code-linux-x64.deb.sig",
                file,
                "ByteBite-Code-linux-x64.pkg.tar.zst.sig",
            ]
            .into_iter()
            .map(|name| Asset { name: name.into() })
            .collect(),
        }];
        let current = Version::parse("0.4.0-beta.2").unwrap();
        assert_eq!(candidate(&releases, &current, true, file), None);
        releases[0].assets.push(Asset {
            name: "ByteBite-Code-linux-x64.pkg.tar.zst.updater.sig".into(),
        });
        assert_eq!(
            candidate(&releases, &current, false, file),
            Some(Version::new(0, 4, 0))
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn relaunch_waits_for_exit_and_preserves_literal_arguments() {
        use std::process::{Command, Stdio};
        let mut old = Command::new("/bin/cat")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let bundle = "/Applications/ByteBite 'test' $(echo wrong).app";
        let mut launch = after_exit(old.id(), "/usr/bin/printf")
            .args(["%s\n", bundle, "--args", "two words"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(250));
        assert!(launch.try_wait().unwrap().is_none());
        assert!(old.wait().unwrap().success());
        let output = launch.wait_with_output().unwrap();
        assert!(output.status.success());
        assert_eq!(
            output.stdout,
            format!("{bundle}\n--args\ntwo words\n").as_bytes()
        );
    }

    #[test]
    fn channel_selection_requires_a_complete_newer_release_for_this_machine() {
        let release = |version: &str, prerelease| Release {
            tag_name: format!("v{version}"),
            body: Some(format!("Notes for {version}")),
            prerelease,
            draft: false,
            assets: ["app", "app.sig"]
                .map(|name| Asset { name: name.into() })
                .into(),
        };
        let mut releases = vec![
            release("1.4.0", true),
            release("1.2.0", false),
            release("1.5.0", false),
            release("1.6.0", true),
            release("1.3.0", false),
        ];
        releases[2].assets.pop();
        releases[3].draft = true;
        let current = Version::new(1, 1, 0);
        assert_eq!(
            candidate(&releases, &current, false, "app"),
            Some(Version::new(1, 3, 0))
        );
        assert_eq!(
            candidate(&releases, &current, true, "app"),
            Some(Version::new(1, 4, 0))
        );
        let (version, notes) = offer(&releases, &current, true, "app").unwrap();
        assert_eq!(notes, format!("Notes for {version}"));
        assert_eq!(candidate(&releases, &current, true, "other"), None);
        assert_eq!(
            candidate(&releases, &Version::new(1, 4, 0), false, "app"),
            None
        );
        releases.push(release("1.10.0", false));
        assert_eq!(
            candidate(&releases, &current, true, "app"),
            Some(Version::new(1, 10, 0))
        );
    }

    #[test]
    fn beta_prereleases_progress_independently_and_promote_cleanly_to_stable() {
        let release = |version: &str, prerelease| Release {
            tag_name: format!("v{version}"),
            body: Some(format!("Notes for {version}")),
            prerelease,
            draft: false,
            assets: ["app", "app.sig"]
                .map(|name| Asset { name: name.into() })
                .into(),
        };
        let v = |s: &str| Version::parse(s).unwrap();

        let mut releases = vec![
            release("0.2.22", false),
            release("0.2.23-beta.1", true),
            release("0.2.23-beta.2", true),
            release("0.2.23-beta.10", true),
            release("0.2.23-alpha.99", true),
            release("0.2.23-beta.0", true),
            release("0.2.24-beta.1", false), // misflagged prerelease must still be ignored by Stable
        ];

        // Stable users stay on 0.2.22 while Beta iterates independently.
        assert_eq!(candidate(&releases, &v("0.2.22"), false, "app"), None);

        // Beta users pick the numerically highest valid beta prerelease.
        assert_eq!(
            candidate(&releases, &v("0.2.22"), true, "app"),
            Some(v("0.2.24-beta.1"))
        );
        releases.pop();
        assert_eq!(
            candidate(&releases, &v("0.2.23-beta.2"), true, "app"),
            Some(v("0.2.23-beta.10"))
        );

        // Switching from Beta back to Stable never downgrades.
        assert_eq!(
            candidate(&releases, &v("0.2.23-beta.2"), false, "app"),
            None
        );

        // Promoting Beta to Stable 0.2.23 upgrades both Stable and Beta users cleanly.
        releases.push(release("0.2.23", false));
        assert_eq!(
            candidate(&releases, &v("0.2.22"), false, "app"),
            Some(v("0.2.23"))
        );
        assert_eq!(
            candidate(&releases, &v("0.2.23-beta.10"), true, "app"),
            Some(v("0.2.23"))
        );
        assert_eq!(
            candidate(&releases, &v("0.2.23-beta.2"), false, "app"),
            Some(v("0.2.23"))
        );

        // A Beta track ahead on 0.3.0-beta.1 is unaffected by a Stable 0.2.24 hotfix.
        releases.push(release("0.3.0-beta.1", true));
        releases.push(release("0.2.24", false));
        assert_eq!(
            candidate(&releases, &v("0.2.23"), false, "app"),
            Some(v("0.2.24"))
        );
        assert_eq!(candidate(&releases, &v("0.3.0-beta.1"), true, "app"), None);

        releases.push(release("0.2.26", false));
        releases.push(release("0.3.0", false));
        for (installed, beta) in [("0.2.26", false), ("0.3.0-beta.1", true)] {
            assert_eq!(
                candidate(&releases, &v(installed), beta, "app"),
                Some(v("0.3.0"))
            );
        }
        assert_eq!(candidate(&releases, &v("0.3.0"), true, "app"), None);
    }
}
