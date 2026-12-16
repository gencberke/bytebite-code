//! An agent launched with environment values sees them exactly as given, in
//! place of inherited values of the same name (GEN-302: OpenCode reads its
//! launch rules from `OPENCODE_CONFIG_CONTENT`, which the user may also have
//! set). The agent here is a shell that prints the values as its only frame.
// Owned provider processes are macOS-only until W2, and the agent here is a
// `/bin/sh` script; a Windows twin needs a native scripted agent.
#![cfg(target_os = "macos")]
use bytebite_code_acp::{Connection, Incoming};
use serde_json::json;
use std::path::Path;

const NAME: &str = "BYTEBITE_CODE_TEST_LAUNCH_VALUE";
const ECHO: &str = r#"printf '{"jsonrpc":"2.0","method":"test/environment","params":{"rules":%s,"home":"%s"}}\n' "$BYTEBITE_CODE_TEST_LAUNCH_VALUE" "$HOME""#;
const HOME: &str = "/bytebite-code-launch-home";

#[tokio::test]
async fn launch_values_reach_the_agent_and_replace_inherited_ones() {
    // HOME is inherited by every launch, so the replacement must win over it.
    let inherited = std::env::var("HOME").expect("the test runs with HOME set");
    assert_ne!(inherited, HOME);
    let workspace = std::env::temp_dir();
    // A JSON value with quotes, brackets and an asterisk, as launch rules are.
    let rules = json!({"permissions": [{"action": "shell", "resource": "*", "effect": "ask"}]});
    let rules_text = rules.to_string();
    let mut connection = Connection::spawn_with_environment(
        "Agent",
        Path::new("/bin/sh"),
        &workspace,
        &["-c", ECHO],
        None,
        &[(NAME, &rules_text), ("HOME", HOME)],
    )
    .await
    .expect("launch");
    let received = tokio::time::timeout(std::time::Duration::from_secs(10), connection.read())
        .await
        .expect("a frame in time");
    connection.cleanup().await.expect("cleanup");
    assert_eq!(
        received,
        Ok(Incoming::Notification {
            method: "test/environment".into(),
            params: json!({"rules": rules, "home": HOME}),
        })
    );
}
