//! GEN-298: an app started from a Claude Code agent's shell inherits that
//! session's `CLAUDECODE` and `CLAUDE_CODE_*` variables. The `claude`
//! processes it starts must not see them, while the rest of its environment
//! and a profile's own `CLAUDE_CONFIG_DIR` still reach them.
//!
//! The test changes this process's environment, so it is alone in its binary.
#![cfg(target_os = "macos")]
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_contracts::ModelSelection;
use bytebite_code_provider::{
    Provider, RuntimeGeneration, RuntimeLaunch, TurnRequest, execution::run_single_turn,
    sign_in::SignInRequest,
};
use std::{os::unix::fs::PermissionsExt, path::Path, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

/// A `claude` that records, for each launch, its first argument, the names of
/// the variables this test is about and its configuration directory, then
/// runs the scripted peer.
fn recording_claude(root: &Path) -> std::path::PathBuf {
    let executable = std::env::current_exe().unwrap();
    let parent = executable.parent().unwrap();
    let peer = [
        parent.join("bytebite-code-scripted-claude"),
        parent.join("../bytebite-code-scripted-claude"),
    ]
    .into_iter()
    .find(|path| path.is_file())
    .expect("build scripted Claude peer first")
    .canonicalize()
    .unwrap();
    let path = root.join("claude");
    std::fs::write(
        &path,
        format!(
            r#"#!/bin/sh
names=$(env | grep -E '^(CLAUDECODE|CLAUDE_CODE_|BYTEBITE_CODE_INHERITED_)' | cut -d= -f1 | sort | tr '\n' ' ')
printf '%s|%s|%s\n' "$1" "$names" "${{CLAUDE_CONFIG_DIR-}}" >> '{root}/environment'
[ "$1" = auth ] && [ "$2" = login ] && exit 0
export BYTEBITE_CODE_CLAUDE_SCENARIO=text
export BYTEBITE_CODE_CLAUDE_CONTROL_DIR='{root}'
exec '{peer}' "$@"
"#,
            root = root.display(),
            peer = peer.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[tokio::test]
async fn claude_processes_do_not_inherit_an_agent_sessions_variables() {
    // Nothing else runs in this binary, and no thread has started yet.
    unsafe {
        std::env::set_var("CLAUDECODE", "1");
        std::env::set_var("CLAUDE_CODE_ENTRYPOINT", "cli");
        std::env::set_var("CLAUDE_CODE_SSE_PORT", "12345");
        std::env::set_var("CLAUDE_CONFIG_DIR", "/inherited/elsewhere");
        std::env::set_var("BYTEBITE_CODE_INHERITED_SETTING", "kept");
    }
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let workspace = root.join("workspace");
    let home = root.join("Work account");
    std::fs::create_dir(&workspace).unwrap();
    std::fs::create_dir(&home).unwrap();
    let provider = Arc::new(ClaudeProvider::new(recording_claude(&root)).with_home(home.clone()));

    // A check: the version and sign-in probes, then the setup runtime.
    provider.inspect(workspace.clone(), None).await.unwrap();
    // A Turn's runtime.
    let selection = ModelSelection {
        provider: "claude".into(),
        model: "scripted-model".into(),
        effort: Some("medium".into()),
    };
    let launch = RuntimeLaunch {
        provider_instance: "claude".into(),
        generation: RuntimeGeneration::next(),
        model_selection: selection.clone(),
        work_modes: None,
        workspace: workspace.clone(),
        conversation_reference: None,
        runtime_registry: None,
        agent_endpoint: None,
    };
    let request = TurnRequest {
        skills: Vec::new(),
        model_selection: selection,
        work_modes: None,
        attachments: Vec::new(),
        text: "Hello".into(),
        compaction: false,
    };
    let (_controls, controls) = mpsc::unbounded_channel();
    let (events, _received) = mpsc::unbounded_channel();
    timeout(
        Duration::from_secs(30),
        run_single_turn(provider.as_ref(), launch, request, controls, events),
    )
    .await
    .unwrap()
    .1
    .unwrap();
    // A sign-in.
    let (_cancel, cancelled) = oneshot::channel();
    timeout(
        Duration::from_secs(20),
        provider.sign_in(SignInRequest {
            email: None,
            registry: None,
            on_url: Box::new(|_| {}),
            cancel: cancelled,
        }),
    )
    .await
    .unwrap()
    .unwrap();

    let launches = std::fs::read_to_string(root.join("environment")).unwrap();
    let phases: Vec<_> = launches
        .lines()
        .map(|line| line.split('|').next().unwrap())
        .collect();
    // The check's probes and runtime, the Turn's version probe and runtime,
    // the sign-in.
    assert_eq!(
        phases,
        ["--version", "auth", "-p", "--version", "-p", "auth"],
        "{launches}"
    );
    for line in launches.lines() {
        assert_eq!(
            line.split('|').skip(1).collect::<Vec<_>>(),
            ["BYTEBITE_CODE_INHERITED_SETTING ", home.to_str().unwrap()],
            "{launches}"
        );
    }
}
