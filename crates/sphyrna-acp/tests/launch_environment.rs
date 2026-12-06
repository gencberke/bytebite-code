//! An agent launched with environment values sees them exactly as given
//! (GEN-302: OpenCode reads its launch rules from `OPENCODE_CONFIG_CONTENT`).
//! The agent here is a shell that prints the value as its only frame.
use serde_json::json;
use sphyrna_acp::{Connection, Incoming};
use std::path::Path;

const NAME: &str = "SPHYRNA_TEST_LAUNCH_VALUE";
const ECHO: &str = "printf '%s\\n' \"$SPHYRNA_TEST_LAUNCH_VALUE\"";

async fn first_frame(connection: &mut Connection) -> Result<Incoming, String> {
    tokio::time::timeout(std::time::Duration::from_secs(10), connection.read())
        .await
        .map_err(|_| "no frame in time".to_string())?
}

#[tokio::test]
async fn a_launch_value_reaches_the_agent_intact() {
    let workspace = std::env::temp_dir();
    // A JSON value with quotes, brackets and an asterisk, as launch rules are.
    let frame = json!({
        "jsonrpc": "2.0",
        "method": "test/environment",
        "params": {"permissions": [{"action": "shell", "resource": "*", "effect": "ask"}]}
    })
    .to_string();
    let mut connection = Connection::spawn_with_environment(
        "Agent",
        Path::new("/bin/sh"),
        &workspace,
        &["-c", ECHO],
        None,
        &[(NAME, &frame)],
    )
    .await
    .expect("launch");
    let received = first_frame(&mut connection).await;
    connection.cleanup().await.expect("cleanup");
    assert_eq!(
        received,
        Ok(Incoming::Notification {
            method: "test/environment".into(),
            params: json!({"permissions": [{"action": "shell", "resource": "*", "effect": "ask"}]}),
        })
    );
}

#[tokio::test]
async fn a_launch_without_values_sets_none() {
    let workspace = std::env::temp_dir();
    let mut connection = Connection::spawn(
        "Agent",
        Path::new("/bin/sh"),
        &workspace,
        &["-c", ECHO],
        None,
        None,
    )
    .await
    .expect("launch");
    // The shell prints an empty line, which carries no frame, then exits.
    let received = first_frame(&mut connection).await;
    connection.cleanup().await.expect("cleanup");
    assert_eq!(received, Err("Agent ended without a result".into()));
}
