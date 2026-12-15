//! Provider install and update detection on Windows (platform seam 5): a
//! provider installed by npm is recognized from its executable, and npm, a
//! script, is asked and run as an owned `node.exe` with npm's entry script,
//! never through `cmd.exe`. The runtime's fixture, copied in as `node.exe`,
//! answers as npm; no real npm runs and nothing is installed.
#![cfg(windows)]

use sphyrna_provider::RuntimeRegistry;
use sphyrna_runtime::provider_installation::{Cli, resolve};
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
        env!("CARGO_BIN_EXE_sphyrna-owned-process-fixture"),
        prefix.join("node.exe"),
    )
    .unwrap();
    let registry: Arc<dyn RuntimeRegistry> = Arc::new(Registry);
    let installation = timeout(LIMIT, resolve(Cli::Claude, &executable, registry.clone()))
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
        timeout(LIMIT, installation.latest(true, registry.clone()))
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
