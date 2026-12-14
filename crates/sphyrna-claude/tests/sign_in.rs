//! GEN-223: Claude Code signs in through `claude auth login` in the instance's own directory.
// The fake `claude` is a `/bin/sh` script with mode bits; a Windows twin needs a native fake.
#![cfg(unix)]
use sphyrna_claude::ClaudeProvider;
use sphyrna_provider::{Provider, sign_in::SignInRequest};
use std::{os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tokio::{sync::oneshot, time::timeout};

/// A `claude` that records its arguments and configuration directory, prints like the real
/// sign-in and then either exits successfully or waits for the browser forever.
fn fake_claude(root: &Path, finish: bool) -> std::path::PathBuf {
    let path = root.join("claude");
    let wait = if finish { "" } else { "sleep 600" };
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\nprintf '%s\\t%s\\n' \"$*\" \"$CLAUDE_CONFIG_DIR\" > \"{}\"\necho 'Opening browser to sign in…'\necho \"If the browser didn't open, visit: https://example.test/manual\" >&2\n{wait}\n",
            root.join("launch").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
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
    let root = directory.path().canonicalize().unwrap();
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
    let root = directory.path().canonicalize().unwrap();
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
