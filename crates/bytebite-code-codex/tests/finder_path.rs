#![cfg(target_os = "macos")]
use bytebite_code_provider_test_support::execution::StartRequest;

use bytebite_code_claude::{ClaudeProvider, ExecutableSearch as ClaudeSearch};
use bytebite_code_codex::{CodexProvider, ExecutableSearch as CodexSearch};
use bytebite_code_contracts::ModelSelection;
use bytebite_code_provider::{
    Provider,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;
use tokio::sync::mpsc;

const FIXTURE: &str = "BYTEBITE_CODE_FINDER_PATH_FIXTURE";
const BASELINE: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn quote(path: &Path) -> String {
    format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"))
}

fn staged_binary(name: &str) -> PathBuf {
    let binary = std::env::current_exe().unwrap();
    let parent = binary.parent().unwrap();
    [parent.join(name), parent.join("../").join(name)]
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("Missing staged {name}"))
        .canonicalize()
        .unwrap()
}

fn make_fixture(root: &Path) {
    let tools = root.join("login tools");
    for name in [
        "login tools",
        "home",
        "workspace",
        "codex-home",
        "claude-home",
        "tmp",
    ] {
        fs::create_dir(root.join(name)).unwrap();
    }
    script(
        &root.join("login-shell"),
        r#"
test "$1" = "-ilc" || exit 90
printf '%s\n' start >> "$BYTEBITE_CODE_FINDER_PATH_FIXTURE/shell-calls"
printf 'Startup banner\nUNRELATED=private-login-value\n'
export PATH="$BYTEBITE_CODE_FINDER_PATH_FIXTURE/login tools:$PATH:relative:."
export BYTEBITE_CODE_LOGIN_ONLY=private-login-value
exec /bin/sh -c "$2"
"#,
    );
    script(
        &tools.join("finder-test-child"),
        r#"
printf '%s %s\n' "$1" "$2" >> "$BYTEBITE_CODE_FINDER_PATH_FIXTURE/$1-child-tools"
"#,
    );
    for (provider, config) in [("codex", "CODEX_HOME"), ("claude", "CLAUDE_CONFIG_DIR")] {
        let binary = quote(&staged_binary(&format!(
            "bytebite-code-scripted-{provider}"
        )));
        let control = quote(&root.join(format!("{provider}-home")));
        let prefix = provider.to_ascii_uppercase();
        let wrapper = format!(
            r#"
test -z "${{BYTEBITE_CODE_LOGIN_ONLY+x}}" || exit 91
test "${{{config}}}" = {control} || exit 92
finder-test-child {provider} "$1" || exit 93
export BYTEBITE_CODE_{prefix}_CONTROL_DIR={control}
export BYTEBITE_CODE_{prefix}_SCENARIO=ordinary
if [ "{provider}" = claude ]; then export BYTEBITE_CODE_CLAUDE_SCENARIO=resume; fi
exec {binary} "$@"
"#,
        );
        script(&tools.join(provider), &wrapper);
    }
    fs::write(root.join("codex-home/continue"), "").unwrap();
}

async fn inspect_and_run(root: &Path, name: &str, provider: &dyn Provider) -> Result<(), String> {
    let workspace = root.join("workspace");
    let availability = provider
        .inspect(workspace.clone(), None)
        .await
        .map_err(|e| format!("{name} inspect: {e}"))?;
    assert_eq!(
        Path::new(&availability.executable),
        root.join("login tools").join(name)
    );
    let model = &availability.models[0];
    let request = StartRequest {
        skills: Vec::new(),
        work_modes: provider
            .work_mode_catalog()
            .map(|catalog| catalog.default_modes),
        workspace,
        text: "Finder path fixture".into(),
        attachments: vec![],
        model_selection: ModelSelection {
            provider: provider.descriptor().name,
            model: model.id.clone(),
            effort: Some(model.default_effort.clone()),
            modes: vec![],
        },
        conversation_reference: None,

        runtime_registry: None,
    };
    let (_hold_controls, controls) = mpsc::unbounded_channel();
    let (events, mut received) = mpsc::unbounded_channel();
    tokio::time::timeout(
        std::time::Duration::from_secs(12),
        request.run(provider, controls, events),
    )
    .await
    .map_err(|e| format!("{name} run timeout: {e}"))?
    .map_err(|e| format!("{name} run: {e}"))?;
    let mut complete = false;
    while let Ok(event) = received.try_recv() {
        if matches!(
            event,
            ProviderEvent::Terminal {
                outcome: Outcome::Completed
            }
        ) {
            complete = true;
        }
    }
    if !complete {
        return Err(format!("{name}: missing completed event"));
    }
    Ok(())
}

async fn child(root: &Path) {
    // The fixture shell is the first candidate and succeeds. No host account
    // lookup, installed login shell, or inherited secrets enter this process.
    assert_eq!(
        bytebite_code_runtime::provider_path().await.as_deref(),
        Some(std::ffi::OsStr::new(BASELINE))
    );
    bytebite_code_runtime::prepare_provider_path();
    bytebite_code_runtime::prepare_provider_path();
    let codex =
        CodexProvider::installed(CodexSearch::environment()).with_home(root.join("codex-home"));
    let claude =
        ClaudeProvider::installed(ClaudeSearch::environment()).with_home(root.join("claude-home"));
    let (codex, claude) = tokio::join!(
        inspect_and_run(root, "codex", &codex),
        inspect_and_run(root, "claude", &claude),
    );
    if codex.is_err() || claude.is_err() {
        let journals = ["shell-calls", "codex-child-tools", "claude-child-tools"]
            .map(|name| (name, fs::read_to_string(root.join(name))));
        panic!("Codex: {codex:?}; Claude: {claude:?}; child journals: {journals:?}");
    }
    let explicit_codex =
        CodexProvider::new(root.join("login tools/codex")).with_home(root.join("codex-home"));
    inspect_and_run(root, "codex", &explicit_codex)
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.join("shell-calls")).unwrap(),
        "start\n"
    );
    assert_eq!(std::env::var("PATH").unwrap(), BASELINE);
    assert!(std::env::var_os("BYTEBITE_CODE_LOGIN_ONLY").is_none());
    for name in ["codex", "claude"] {
        let journal = fs::read_to_string(root.join(format!("{name}-child-tools"))).unwrap();
        assert!(
            journal.lines().any(|line| line.ends_with("--version")),
            "{journal}"
        );
        assert!(
            journal
                .lines()
                .any(|line| line.ends_with(if name == "codex" { "app-server" } else { "-p" })),
            "{journal}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn finder_path_discovers_both_providers_and_reaches_their_child_tools() {
    if let Some(root) = std::env::var_os(FIXTURE) {
        child(Path::new(&root)).await;
        return;
    }
    let directory = TempDir::new().unwrap();
    let root = directory.path().canonicalize().unwrap();
    make_fixture(&root);
    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "finder_path_discovers_both_providers_and_reaches_their_child_tools",
            "--nocapture",
        ])
        .env_clear()
        .env(FIXTURE, &root)
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("SHELL", root.join("login-shell"))
        .env("PATH", BASELINE)
        .env("CODEX_HOME", root.join("unused-codex-home"))
        .env("CLAUDE_CONFIG_DIR", root.join("unused-claude-home"))
        .status()
        .unwrap();
    assert!(result.success());
}
