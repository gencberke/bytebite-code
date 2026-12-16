//! GEN-223: Codex signs in through `codex login` in the instance's CODEX_HOME.
use bytebite_code_codex::CodexProvider;
use bytebite_code_provider::{Provider, sign_in::SignInRequest};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, Rule, StagedProvider, provider_path, scripted_peer,
};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::oneshot, time::timeout};

#[tokio::test]
async fn sign_in_runs_codex_login_and_reports_the_address_printed_on_stderr() {
    let directory = tempfile::tempdir().unwrap();
    let root = provider_path(directory.path());
    let home = root.join("codex home");
    std::fs::create_dir(&home).unwrap();
    // Like the real CLI: the address goes to stderr, and it exits once the browser returns.
    let executable = StagedProvider::new(scripted_peer("bytebite-code-scripted-codex"))
        .rule(
            Rule::launch(&[])
                .record(
                    root.join("launch"),
                    '\t',
                    [
                        LaunchField::Arguments,
                        LaunchField::Variable("CODEX_HOME".into()),
                    ],
                )
                .stderr("Starting local login server on http://localhost:1455.")
                .stderr("If your browser did not open, navigate to this URL to authenticate:")
                .stderr("")
                .stderr("https://auth.example.test/oauth/authorize?state=abc")
                .stdout("Successfully logged in")
                .exit(0),
        )
        .stage(&root, "codex");
    let provider = CodexProvider::new(executable).with_home(home.clone());
    let urls = Arc::new(Mutex::new(Vec::new()));
    let seen = urls.clone();
    let (_cancel, cancelled) = oneshot::channel();
    timeout(
        Duration::from_secs(20),
        provider.sign_in(SignInRequest {
            email: Some("ignored@example.test".into()),
            registry: None,
            on_url: Box::new(move |url| seen.lock().unwrap().push(url)),
            cancel: cancelled,
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("launch")).unwrap(),
        format!("login\t{}\n", home.display())
    );
    assert_eq!(
        urls.lock().unwrap().as_slice(),
        ["https://auth.example.test/oauth/authorize?state=abc".to_string()]
    );
}
