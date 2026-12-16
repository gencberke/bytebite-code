//! GEN-223: Claude Code signs in through `claude auth login` in the instance's own directory.
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_provider::{Provider, sign_in::SignInRequest};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, Rule, StagedProvider, provider_path, scripted_peer,
};
use std::{path::Path, time::Duration};
use tokio::{sync::oneshot, time::timeout};

/// A `claude` that records its arguments and configuration directory, prints like the real
/// sign-in and then either exits successfully or waits for the browser forever.
fn fake_claude(root: &Path, finish: bool) -> std::path::PathBuf {
    let mut sign_in = Rule::launch(&[])
        .record(
            root.join("launch"),
            '\t',
            [
                LaunchField::Arguments,
                LaunchField::Variable("CLAUDE_CONFIG_DIR".into()),
            ],
        )
        .stdout("Opening browser to sign in…")
        .stderr("If the browser didn't open, visit: https://example.test/manual");
    if !finish {
        sign_in = sign_in.sleep(600);
    }
    StagedProvider::new(scripted_peer("bytebite-code-scripted-claude"))
        .rule(sign_in.exit(0))
        .stage(root, "claude")
}

fn request(
    email: Option<&str>,
    cancel: oneshot::Receiver<()>,
) -> (SignInRequest, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let urls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = urls.clone();
    (
        SignInRequest {
            email: email.map(Into::into),
            registry: None,
            on_url: Box::new(move |url| seen.lock().unwrap().push(url)),
            cancel,
        },
        urls,
    )
}

#[tokio::test]
async fn sign_in_runs_auth_login_with_the_email_in_the_instance_directory() {
    let directory = tempfile::tempdir().unwrap();
    let root = provider_path(directory.path());
    let home = root.join("Work account");
    std::fs::create_dir(&home).unwrap();
    let provider = ClaudeProvider::new(fake_claude(&root, true)).with_home(home.clone());
    let (_cancel, cancelled) = oneshot::channel();
    let (request, urls) = request(Some(" me@example.test "), cancelled);
    timeout(Duration::from_secs(20), provider.sign_in(request))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("launch")).unwrap(),
        format!("auth login --email me@example.test\t{}\n", home.display())
    );
    // Claude's printed address is the paste-a-code fallback, which needs a terminal.
    assert!(urls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_cancelled_sign_in_stops_the_waiting_cli() {
    let directory = tempfile::tempdir().unwrap();
    let root = provider_path(directory.path());
    let home = root.join("home");
    std::fs::create_dir(&home).unwrap();
    let provider = ClaudeProvider::new(fake_claude(&root, false)).with_home(home);
    let (cancel, cancelled) = oneshot::channel();
    let (request, _) = request(None, cancelled);
    let run = tokio::spawn(async move { provider.sign_in(request).await });
    timeout(Duration::from_secs(20), async {
        while !root.join("launch").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("launch"))
            .unwrap()
            .split('\t')
            .next(),
        Some("auth login")
    );
    cancel.send(()).unwrap();
    let result = timeout(Duration::from_secs(20), run)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result, Err("Sign-in cancelled.".into()));
}
