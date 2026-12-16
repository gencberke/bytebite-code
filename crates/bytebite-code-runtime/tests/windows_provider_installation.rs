//! Provider install and update detection on Windows (platform seam 5): a
//! provider installed by npm is recognized from its executable, and npm, a
//! script, is asked and run as an owned `node.exe` with npm's entry script,
//! never through `cmd.exe`. The runtime's fixture, copied in as `node.exe`,
//! answers as npm; no real npm runs and nothing is installed.
#![cfg(windows)]

use bytebite_code_provider::RuntimeRegistry;
use bytebite_code_runtime::provider_installation::{Cli, resolve};
use bytebite_code_runtime::{ExecutableSearch, ProviderExecutable};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::time::timeout;

const LIMIT: Duration = Duration::from_secs(30);

/// The shim npm writes for Claude Code's command, from a real install.
const CLAUDE_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
/// The shim npm writes for itself once it updated itself into a prefix.
const NPM_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\npm\\bin\\npm-cli.js\" %*\r\n";

struct Registry;
impl RuntimeRegistry for Registry {
    fn store(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn file(path: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    path.to_path_buf()
}

/// The plain spelling of an existing folder, as npm and the user take it.
fn plain(path: &Path) -> String {
    let canonical = path.canonicalize().unwrap();
    canonical
        .to_str()
        .unwrap()
        .strip_prefix(r"\\?\")
        .unwrap()
        .to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_npm_install_is_recognized_read_and_updated_through_node_and_npms_script() {
    let root = tempfile::tempdir().unwrap();
    let prefix = root.path().join("npm prefix");
    let executable = file(
        &prefix.join("node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe"),
        "",
    );
    file(&prefix.join("claude.cmd"), CLAUDE_SHIM);
    file(&prefix.join("npm.cmd"), NPM_SHIM);
    file(&prefix.join("node_modules\\npm\\bin\\npm-cli.js"), "// npm");
    std::fs::copy(
        env!("CARGO_BIN_EXE_bytebite-code-owned-process-fixture"),
        prefix.join("node.exe"),
    )
    .unwrap();
    let registry: Arc<dyn RuntimeRegistry> = Arc::new(Registry);
    let selected = ExecutableSearch::new(vec![prefix.clone()], None, vec![])
        .locate(&ProviderExecutable {
            binary: "claude",
            product: "Claude Code",
            home_folders: &[],
            names_searched_folders: false,
        })
        .await
        .unwrap();
    assert_eq!(selected, executable);
    let installation = timeout(LIMIT, resolve(Cli::Claude, &selected, registry.clone()))
        .await
        .unwrap()
        .expect("npm owns the install");
    let prefix_text = plain(&prefix);
    assert_eq!(
        installation.command(),
        format!(
            "npm install -g --prefix \"{prefix_text}\" --allow-scripts=@anthropic-ai/claude-code \
             @anthropic-ai/claude-code@latest"
        )
    );
    assert!(installation.can_update());
    assert_eq!(
        timeout(
            LIMIT,
            installation.latest(Some(std::time::Instant::now()), registry.clone())
        )
        .await
        .unwrap()
        .as_deref(),
        Some("9.9.9")
    );
    let mut progress = Vec::new();
    let result = timeout(
        LIMIT,
        installation.update(registry, &mut |line| progress.push(line)),
    )
    .await
    .unwrap();
    assert_eq!(result, Ok(None));
    assert!(
        progress.contains(&"added 1 package".to_string()),
        "{progress:?}"
    );
    let recorded: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(prefix.join("install-arguments")).unwrap())
            .unwrap();
    assert_eq!(
        recorded,
        [
            "install",
            "-g",
            "--prefix",
            &prefix_text,
            "--allow-scripts=@anthropic-ai/claude-code",
            "@anthropic-ai/claude-code@latest",
        ]
    );
}

/// The file name of the program the process `pid` runs, if it can be read.
fn image_name(pid: u32) -> Option<String> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    // SAFETY: plain call; a null result is checked.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return None;
    }
    // SAFETY: a non-null result is a new handle that nothing else owns.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut name = vec![0u16; 32_768];
    let mut size = name.len() as u32;
    // SAFETY: `process` is live with limited query access; `name` holds `size` units.
    let read = unsafe {
        QueryFullProcessImageNameW(
            process.as_raw_handle(),
            PROCESS_NAME_WIN32,
            name.as_mut_ptr(),
            &mut size,
        )
    };
    (read != 0).then(|| {
        let path = PathBuf::from(String::from_utf16_lossy(&name[..size as usize]));
        path.file_name().unwrap().to_string_lossy().into_owned()
    })
}

/// By hand, on a machine with Codex installed by npm, and spending no model
/// quota: the executable search finds it, its version is read through an
/// owned probe, npm is recognized as its installer, and `codex app-server`
/// answers `initialize` over its pipes and ends when its input closes. Its
/// home is a fresh folder, so nothing of the user's Codex is read or written.
/// Run: `cargo test -p bytebite-code-runtime --test windows_provider_installation
/// -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "by hand: runs the Codex installed on this machine"]
async fn the_installed_codex_from_npm_starts_through_node() {
    use bytebite_code_runtime::{ExecutableSearch, Job, ProviderExecutable};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let codex = ProviderExecutable {
        binary: "codex",
        product: "Codex",
        home_folders: &[".local/bin", ".cargo/bin", "bin"],
        names_searched_folders: false,
    };
    let executable = ExecutableSearch::environment()
        .resolve(&codex)
        .await
        .unwrap();
    println!("executable: {}", executable.display());
    let folder = tempfile::tempdir().unwrap();
    let home = bytebite_code_contracts::path_spelling::canonical(folder.path()).unwrap();
    let home_environment = Some(("CODEX_HOME", home.as_path()));
    let (success, version) = bytebite_code_runtime::probe(
        &executable,
        &home,
        &["--version"],
        None,
        home_environment,
        |_| "the version probe failed".into(),
        |output| Ok((output.success, output.bytes)),
    )
    .await
    .unwrap();
    println!(
        "version probe: success {success}, {:?}",
        String::from_utf8_lossy(&version).trim()
    );
    assert!(success);
    let registry: Arc<dyn RuntimeRegistry> = Arc::new(Registry);
    let installation = timeout(LIMIT, resolve(Cli::Codex, &executable, registry.clone()))
        .await
        .unwrap()
        .expect("npm owns the install");
    println!(
        "update command: {} (can update: {})",
        installation.command(),
        installation.can_update()
    );
    println!(
        "latest: {:?}",
        timeout(
            LIMIT,
            installation.latest(Some(std::time::Instant::now()), registry)
        )
        .await
        .unwrap()
    );

    let (mut job, mut input, output) = Job::spawn(
        &executable,
        &home,
        &["app-server", "--stdio"],
        None,
        home_environment,
    )
    .await
    .unwrap();
    let mut lines = BufReader::new(output).lines();
    input
        .write_all(b"{\"id\":1,\"method\":\"initialize\",\"params\":{\"clientInfo\":{\"name\":\"bytebite-code-hand-check\",\"title\":\"ByteBite Code\",\"version\":\"0\"},\"capabilities\":{\"experimentalApi\":false}}}\n")
        .await
        .unwrap();
    let answer = timeout(LIMIT, lines.next_line())
        .await
        .unwrap()
        .unwrap()
        .expect("an answer to initialize");
    let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
    let keys: Vec<&String> = answer["result"]
        .as_object()
        .map(|result| result.keys().collect())
        .unwrap_or_default();
    println!(
        "initialize: id {}, result fields {keys:?}, error {}",
        answer["id"], answer["error"]
    );
    assert_eq!(answer["id"], 1);
    assert!(answer["result"].is_object());
    let members: Vec<String> = job
        .members()
        .unwrap()
        .iter()
        .map(|member| {
            let name = image_name(member.pid).unwrap_or_else(|| "?".into());
            if member.pid == job.root.pid {
                format!("{name} (root)")
            } else {
                name
            }
        })
        .collect();
    println!("job members: {members:?}");
    input.shutdown().await.unwrap();
    let mut rest = Vec::new();
    timeout(LIMIT, lines.into_inner().read_to_end(&mut rest))
        .await
        .expect("the output ends once the input closes")
        .unwrap();
    let status = job.version_status().unwrap();
    println!(
        "after closing input: root exited {}, exit success {}",
        job.root_exited(),
        status.success
    );
    job.cleanup_async().await.unwrap();
}
