//! The journals both scripted ACP peers keep, Antigravity's and OpenCode's.
use crate::{ReceivedServer, Scripted, ScriptedAgent, answered_as};
use serde_json::Value;

/// The method that opened each conversation, with the `bytebite-code` entry
/// it received.
pub fn opened<A: ScriptedAgent>(scripted: &Scripted<A>) -> Vec<(String, ReceivedServer)> {
    scripted
        .journal("agent-servers.jsonl")
        .into_iter()
        .map(|row| {
            let server = row["servers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|server| server["name"] == "bytebite-code")
                .cloned()
                .unwrap_or(Value::Null);
            let process = row["pid"].as_u64().unwrap();
            (
                row["method"].as_str().unwrap().to_owned(),
                ReceivedServer { process, server },
            )
        })
        .collect()
}

pub fn token(server: &Value) -> String {
    let headers = server["headers"].as_array().unwrap();
    assert_eq!(headers.len(), 1, "{headers:?}");
    assert_eq!(headers[0]["name"], "Authorization");
    headers[0]["value"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap()
        .to_string()
}

pub fn refused_entries<A: ScriptedAgent>(scripted: &Scripted<A>) -> usize {
    scripted.journal("agent-servers-refused.jsonl").len()
}

pub fn refused_calls<A: ScriptedAgent>(scripted: &Scripted<A>) -> Vec<Result<String, u64>> {
    scripted
        .journal("refused-server-calls.jsonl")
        .iter()
        .map(|row| answered_as(&row["reply"]))
        .collect()
}
