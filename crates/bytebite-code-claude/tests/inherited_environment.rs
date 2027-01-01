//! GEN-298: an app started from a Claude Code agent's shell inherits that
//! session's `CLAUDECODE` and `CLAUDE_CODE_*` variables. The `claude`
//! processes it starts must not see them, while the rest of its environment
//! and a profile's own `CLAUDE_CONFIG_DIR` still reach them.
//!
//! The test changes this process's environment, so it is alone in its binary.
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_contracts::ModelSelection;
use bytebite_code_provider::{
    Provider, RuntimeGeneration, RuntimeLaunch, TurnRequest, execution::run_single_turn,
    sign_in::SignInRequest,
};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, Rule, StagedProvider, provider_path, scripted_peer,
};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

/// A `claude` that records, for each launch, its first argument, the names of
/// the variables this test is about and its configuration directory, then
/// runs the scripted peer.
fn recording_claude(root: &Path) -> std::path::PathBuf {
    StagedProvider::new(scripted_peer("bytebite-code-scripted-claude"))
        .variable("BYTEBITE_CODE_CLAUDE_SCENARIO", "text")
        .variable("BYTEBITE_CODE_CLAUDE_CONTROL_DIR", root)
        .record(
            root.join("environment"),
            '|',
            [
                LaunchField::Argument(1),
                LaunchField::VariableNames(vec![
                    "CLAUDECODE".into(),
                    "CLAUDE_CODE_".into(),
                    "BYTEBITE_CODE_INHERITED_".into(),
                ]),
                LaunchField::Variable("CLAUDE_CONFIG_DIR".into()),
            ],
        )
        .rule(Rule::launch(&["auth", "login"]).exit(0))
        .stage(root, "claude")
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
    let root = provider_path(directory.path());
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
        modes: vec![],
    };
    let launch = RuntimeLaunch {
        fork: None,
        reviewed_transcript: None,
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
