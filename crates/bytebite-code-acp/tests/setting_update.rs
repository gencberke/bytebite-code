//! A setting confirmed by its reply or by the `config_option_update` that
//! follows the reply (GEN-302: OpenCode 2.4.2 once reported a new effort only
//! in that update, GEN-288). The agent here is a shell that reads the
//! `session/set_config_option` request and prints scripted frames.
// Owned provider processes are macOS-only until W2, and the agent here is a
// `/bin/sh` script; a Windows twin needs a native scripted agent.
#![cfg(target_os = "macos")]
use bytebite_code_acp::{CallFailure, Connection};
use serde_json::{Value, json};
use std::path::Path;

const READ_REQUEST: &str = "read -r request\n";
/// Keeps the agent's output open past every limit the client waits for.
const HOLD: &str = "sleep 6\n";

fn effort(current: &str) -> Value {
    json!({"configOptions": [
        {"id": "effort", "category": "thought_level", "type": "select",
         "currentValue": current,
         "options": [{"value": "low", "name": "Low"}, {"value": "default", "name": "Default"}]}
    ]})
}

/// The reply to the client's first request, which has id 1.
fn reply(current: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "result": effort(current)})
}

fn update(session: &str, current: &str) -> Value {
    let mut update = effort(current);
    update["sessionUpdate"] = json!("config_option_update");
    json!({"jsonrpc": "2.0", "method": "session/update",
           "params": {"sessionId": session, "update": update}})
}

fn say(frame: Value) -> String {
    format!("printf '%s\\n' '{frame}'\n")
}

/// Ask the scripted agent to set effort `low` in session `s1` and return the
/// effort it was confirmed with.
async fn set_low_effort(script: &str) -> Result<String, CallFailure> {
    let workspace = std::env::temp_dir();
    let mut connection = Connection::spawn(
        "Agent",
        Path::new("/bin/sh"),
        &workspace,
        &["-c", script],
        None,
        None,
    )
    .await
    .expect("launch");
    let result = connection
        .set_config_option_with_update("s1", "effort", "low")
        .await;
    connection.cleanup().await.expect("cleanup");
    result.map(|options| {
        options
            .iter()
            .find(|option| option.id == "effort")
            .map(|option| option.current.clone())
            .unwrap_or_default()
    })
}

fn not_applied() -> CallFailure {
    CallFailure::Refused("Agent did not apply effort: requested low, reported default".into())
}

#[tokio::test]
async fn a_reply_reporting_the_value_applies_it() {
    let script = [READ_REQUEST, &say(reply("low")), HOLD].concat();
    assert_eq!(set_low_effort(&script).await, Ok("low".into()));
}

#[tokio::test]
async fn a_stale_reply_is_applied_by_the_update_that_follows_it() {
    // An update for another session changes nothing; an agent request meanwhile
    // is refused, and the agent sends the confirming update only once it has
    // read that refusal.
    let request = json!({"jsonrpc": "2.0", "id": "q1",
                         "method": "session/request_permission", "params": {}});
    let script = [
        READ_REQUEST,
        &say(reply("default")),
        &say(update("s2", "low")),
        &say(request),
        "read -r refusal\n",
        "case \"$refusal\" in *'\"id\":\"q1\"'*) case \"$refusal\" in *-32601*)\n",
        &say(update("s1", "low")),
        ";; esac ;; esac\n",
        HOLD,
    ]
    .concat();
    assert_eq!(set_low_effort(&script).await, Ok("low".into()));
}

#[tokio::test]
async fn an_update_before_the_reply_does_not_apply_it() {
    // An update ahead of the reply may be left over from an earlier change, so
    // a reply that disagrees stands.
    let script = [
        READ_REQUEST,
        &say(update("s1", "low")),
        &say(reply("default")),
        HOLD,
    ]
    .concat();
    assert_eq!(set_low_effort(&script).await, Err(not_applied()));
}

#[tokio::test]
async fn the_bound_after_a_stale_reply_starts_once() {
    // Repeated replies do not extend the wait: the update three seconds after
    // the first reply is past the two-second bound.
    let script = [
        READ_REQUEST,
        &say(reply("default")),
        "sleep 1\n",
        &say(reply("default")),
        "sleep 1\n",
        &say(reply("default")),
        "sleep 1\n",
        &say(update("s1", "low")),
        HOLD,
    ]
    .concat();
    assert_eq!(set_low_effort(&script).await, Err(not_applied()));
}

#[tokio::test]
async fn an_unapplied_change_names_the_latest_value_the_agent_reported() {
    // GEN-302: an update after the stale reply reports yet another value.
    let script = [
        READ_REQUEST,
        &say(reply("default")),
        &say(update("s1", "medium")),
        HOLD,
    ]
    .concat();
    assert_eq!(
        set_low_effort(&script).await,
        Err(CallFailure::Refused(
            "Agent did not apply effort: requested low, reported medium".into()
        ))
    );
}

#[tokio::test]
async fn a_refused_change_names_the_agents_reason() {
    let error = json!({"jsonrpc": "2.0", "id": 1,
                       "error": {"code": -32602, "message": "Invalid params", "data": "effort max"}});
    let script = [READ_REQUEST, &say(error), HOLD].concat();
    assert_eq!(
        set_low_effort(&script).await,
        Err(CallFailure::Refused("Invalid params: effort max".into()))
    );
}
