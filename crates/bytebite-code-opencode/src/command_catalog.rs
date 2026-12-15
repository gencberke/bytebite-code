//! OpenCode's slash menu list (GEN-75, GEN-302 slice 6): the
//! `available_commands_update` of a conversation in the folder.
//!
//! OpenCode 2.4.5 lists, by name, its commands (its own, the user's and MCP
//! prompts), `compact`, and the Skills it found, and runs whichever one a
//! message starting with `/name` names (read from the 2.4.5 bundle). The
//! list does not say which names are Skills, and the slash menu spec lists
//! no OpenCode Skills, so every entry is a command: its row writes `/name `
//! into the draft, and the message reaches OpenCode as text, as Antigravity's
//! commands do. Nothing is hidden: OpenCode has no Plan command (D-60), since
//! its modes are not commands.
use bytebite_code_acp::{
    AvailableCommand, CallFailure, Connection, Incoming, SessionUpdate, session_update,
};
use bytebite_code_contracts::{ProviderCommand, ProviderCommandKind, ProviderCommandSource};
use bytebite_code_provider::{
    RuntimeRegistry,
    catalog_cancel::{CATALOG_READ_STOPPED, CatalogCancel},
    protocol::ProviderEvent,
};
use serde_json::Value;
use std::{collections::HashSet, path::Path, sync::Arc, time::Duration};
use tokio::{sync::mpsc, time};

/// How long a fresh conversation may take to open and list its commands.
/// OpenCode starts its own server first, which takes longer than agy.
const LIST_LIMIT: Duration = Duration::from_secs(15);
/// Once stopped, a read has this long in all to learn its conversation and
/// remove it, so it ends, its process included, inside Quit's 2 s wait for
/// it and is never cut off half way (GEN-302, sixth outside review).
const STOP_BUDGET: Duration = Duration::from_millis(1200);
/// How long closing and deleting the read's conversation may each take.
const REMOVE_LIMIT: Duration = Duration::from_secs(5);

/// The menu entries for a reported list, each name once, in OpenCode's order.
fn entries(commands: &[AvailableCommand<'_>]) -> Vec<ProviderCommand> {
    let mut seen = HashSet::new();
    commands
        .iter()
        .filter(|command| seen.insert(command.name))
        .map(|command| ProviderCommand {
            kind: ProviderCommandKind::Command,
            name: command.name.into(),
            description: Some(command.description.trim())
                .filter(|text| !text.is_empty())
                .map(str::to_owned),
            argument_hint: command.hint.map(str::to_owned),
            source: ProviderCommandSource::BuiltIn,
            plugin: None,
            skill_path: None,
            user_invocation_only: false,
        })
        .collect()
}

/// The list one `session/update` of `session` carries, if it carries one.
fn listed(params: &Value, session: &str) -> Option<Vec<ProviderCommand>> {
    match session_update(params) {
        Ok((id, SessionUpdate::AvailableCommands(commands))) if id == session => {
            Some(entries(&commands))
        }
        _ => None,
    }
}

/// Pass on the list a running runtime's conversation reports: OpenCode sends
/// one when the conversation opens and again whenever its commands or Skills
/// change, between Turns too. It reads no folder, so it is sent at once.
pub(crate) fn report(params: &Value, session: &str, events: &mpsc::UnboundedSender<ProviderEvent>) {
    if let Some(entries) = listed(params, session) {
        let _ = events.send(ProviderEvent::CommandsChanged {
            entries: Some(entries),
        });
    }
}

/// Whether the agent says it offers `capability` on sessions: `true` or an
/// object.
fn offers(capabilities: &Value, capability: &str) -> bool {
    matches!(
        capabilities["sessionCapabilities"][capability],
        Value::Bool(true) | Value::Object(_)
    )
}

/// `work`, cut off at `stop_by`, which is set `STOP_BUDGET` after the read is
/// stopped if that comes first. `None` once cut off.
async fn within_stop<T>(
    cancel: &mut CatalogCancel,
    stop_by: &mut Option<time::Instant>,
    work: impl Future<Output = T>,
) -> Option<T> {
    tokio::pin!(work);
    if stop_by.is_none() {
        tokio::select! {
            biased;
            output = &mut work => return Some(output),
            () = cancel.cancelled() => *stop_by = Some(time::Instant::now() + STOP_BUDGET),
        }
    }
    time::timeout_at(stop_by.expect("set once stopped"), work)
        .await
        .ok()
}

/// Read the list from a fresh conversation that is sent no prompt. OpenCode
/// lists it right after answering `session/new` (observed with 2.4.2). The
/// conversation is then closed and deleted, which removes it from OpenCode's
/// list of conversations (observed), also when the read is stopped or no
/// list arrives. A stopped read opens no conversation, and removes one it
/// opened within `STOP_BUDGET`.
pub(crate) async fn read(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
    mut cancel: CatalogCancel,
) -> Result<Vec<ProviderCommand>, String> {
    // Stopped before it started, the read starts nothing; stopped while
    // `opencode acp` starts, the launch is dropped and its job ended.
    let mut connection = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(CATALOG_READ_STOPPED.to_string()),
        connection = Connection::spawn(
            crate::AGENT,
            executable,
            workspace,
            &["acp"],
            registry,
            None,
        ) => connection?,
    };
    let mut stop_by: Option<time::Instant> = None;
    let result: Result<Vec<ProviderCommand>, String> = async {
        let agent = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(CATALOG_READ_STOPPED.to_string()),
            agent = connection.initialize(
                "bytebite-code",
                "ByteBite Code",
                env!("CARGO_PKG_VERSION"),
                true,
            ) => agent.map_err(CallFailure::into_message)?,
        };
        // Nothing awaits between this check and the request being queued.
        if cancel.is_cancelled() {
            return Err(CATALOG_READ_STOPPED.to_string());
        }
        let request = connection
            .request(
                "session/new",
                serde_json::json!({"cwd": workspace.to_string_lossy(), "mcpServers": []}),
            )
            .await?;
        let mut session: Option<String> = None;
        // Lists that arrive before the answer names the conversation wait here.
        let mut early: Vec<Value> = vec![];
        let listed_in_time = time::timeout(LIST_LIMIT, async {
            // Stopped, the read waits only to learn its conversation, so it can remove it.
            loop {
                if let Some(id) = &session
                    && let Some(entries) = early.iter().rev().find_map(|params| listed(params, id))
                {
                    return Ok::<_, String>(entries);
                }
                if stop_by.is_some() && session.is_some() {
                    return Err(CATALOG_READ_STOPPED.to_string());
                }
                let incoming = tokio::select! {
                    incoming = connection.read() => incoming?,
                    () = cancel.cancelled(), if stop_by.is_none() => {
                        stop_by = Some(time::Instant::now() + STOP_BUDGET);
                        continue;
                    }
                    () = time::sleep_until(stop_by.unwrap_or_else(time::Instant::now)), if stop_by.is_some() => {
                        return Err(CATALOG_READ_STOPPED.to_string());
                    }
                };
                match incoming {
                    Incoming::Response { id, result } if id == request => {
                        let reply = result.map_err(|error| {
                            format!("OpenCode refused session/new: {}", error.message)
                        })?;
                        let id = reply["sessionId"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or("OpenCode opened a conversation without an id")?;
                        session = Some(id.to_owned());
                    }
                    Incoming::Notification { method, params } if method == "session/update" => {
                        if matches!(
                            session_update(&params),
                            Ok((_, SessionUpdate::AvailableCommands(_)))
                        ) {
                            early.push(params);
                        }
                    }
                    Incoming::Request { id, .. } => connection.refuse(&id).await?,
                    _ => {}
                }
            }
        })
        .await
        .map_err(|_| "OpenCode did not list its commands in time.".to_string())
        .and_then(|listed| listed);
        // Once opened, the conversation is removed whatever became of the list.
        if let Some(session) = &session {
            for method in ["session/close", "session/delete"] {
                if offers(&agent.capabilities, &method["session/".len()..]) {
                    let call = connection.call(
                        method,
                        serde_json::json!({"sessionId": session}),
                        REMOVE_LIMIT,
                    );
                    if within_stop(&mut cancel, &mut stop_by, call).await.is_none() {
                        break;
                    }
                }
            }
        }
        listed_in_time
    }
    .await;
    connection.close();
    // A stopped read's process is ended at once: nothing of it is kept.
    if stop_by.is_none() && !cancel.is_cancelled() {
        let _ = time::timeout(Duration::from_millis(700), connection.drain()).await;
    }
    let cleanup = connection
        .cleanup()
        .await
        .map_err(|error| format!("OpenCode cleanup failed: {error}"));
    let listed = result?;
    cleanup?;
    Ok(listed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_entry_is_a_command_once_in_opencodes_order() {
        let params = json!({"sessionId": "ses_1", "update": {
        "sessionUpdate": "available_commands_update",
        "availableCommands": [
            {"name": "init", "description": "create/update AGENTS.md "},
            {"name": "review", "description": "", "input": {"hint": "branch"}},
            {"name": "compact", "description": "Compact the session"},
            {"name": "my-skill", "description": "A Skill OpenCode found"},
            {"name": "init", "description": "a second init"}
        ]}});
        let entries = listed(&params, "ses_1").unwrap();
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["init", "review", "compact", "my-skill"]);
        assert!(
            entries
                .iter()
                .all(|entry| entry.kind == ProviderCommandKind::Command)
        );
        assert_eq!(
            entries[0].description.as_deref(),
            Some("create/update AGENTS.md")
        );
        assert_eq!(entries[1].description, None);
        assert_eq!(entries[1].argument_hint.as_deref(), Some("branch"));
        assert_eq!(listed(&params, "ses_other"), None, "another conversation's");
    }
}
