//! GEN-223: Codex signs in through `codex login` in the instance's CODEX_HOME.
// The fake `codex` is a `/bin/sh` script with mode bits; a Windows twin needs a native fake.
#![cfg(unix)]
use sphyrna_codex::CodexProvider;
use sphyrna_provider::{Provider, sign_in::SignInRequest};
use std::{
    os::unix::fs::PermissionsExt,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::oneshot, time::timeout};

#[tokio::test]
async fn sign_in_runs_codex_login_and_reports_the_address_printed_on_stderr() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let home = root.join("codex home");
    std::fs::create_dir(&home).unwrap();
    let executable = root.join("codex");
    // Like the real CLI: the address goes to stderr, and it exits once the browser returns.
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\nprintf '%s\\t%s\\n' \"$*\" \"$CODEX_HOME\" > \"{}\"\necho 'Starting local login server on http://localhost:1455.' >&2\necho 'If your browser did not open, navigate to this URL to authenticate:' >&2\necho '' >&2\necho 'https://auth.example.test/oauth/authorize?state=abc' >&2\necho 'Successfully logged in'\n",
            root.join("launch").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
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
