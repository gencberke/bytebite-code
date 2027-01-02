use crate::shared_host::WritePermit;
use crate::turn_connection::TurnConnection;
use bytebite_code_provider::{
    SteerPermit,
    protocol::{ProviderEvent, SteerResult},
};
use bytebite_code_runtime::FRAME_LIMIT;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{sync::mpsc, time::Instant};

const RPC_PREFIX: &str = "bytebite-code:steer:";
const RECEIPT_TIMEOUT: Duration = Duration::from_secs(5);
/// Bound the wait for a matching input event after the RPC returns.
const NOTE_GRACE: Duration = Duration::from_secs(1);

/// Input the app sent into the working Turn and has not yet settled.
///
/// The user's guidance goes by `turn/steer`, which interrupts the response
/// Codex is writing and samples again with the guidance: what a user who
/// steers wants. Text the app composes (a delegated task's result, D-79)
/// goes by `thread/inject_items` as Codex's own `<subagent_notification>`:
/// it waits as pending input for the model's next request, cuts nothing,
/// and keeps the Turn open until it is read, as Codex's own subagent
/// results do.
pub(crate) struct PendingSteer {
    command_id: String,
    deadline: Instant,
    kind: Kind,
}

enum Kind {
    Steer,
    /// `recorded` once Codex answered: the note is pending input of this
    /// Turn, or history of a Turn that was already ending.
    Note {
        recorded: bool,
        body: String,
    },
}

impl PendingSteer {
    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    /// Release the steer slot at the deadline, but keep one recorded note
    /// eligible for an exact input receipt until the next steer or Turn end.
    pub fn expire(self, events: &mpsc::UnboundedSender<ProviderEvent>) -> Option<Self> {
        let reason = match self.kind {
            Kind::Note { .. } => "Codex did not confirm the note in this turn",
            Kind::Steer => "Codex did not acknowledge the steer before the deadline",
        };
        report(
            events,
            self.command_id.clone(),
            SteerResult::Uncertain {
                reason: reason.into(),
            },
        );
        matches!(self.kind, Kind::Note { recorded: true, .. }).then_some(self)
    }
}

/// A successful injection can be history only. Never infer a receipt from
/// elapsed time, unrelated work or input belonging to another Turn.
pub(crate) fn observe_input(
    message: &Value,
    thread_id: &str,
    turn_id: &str,
    pending: &mut Option<PendingSteer>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) {
    let Some(PendingSteer {
        kind: Kind::Note {
            recorded: true,
            body,
        },
        ..
    }) = pending.as_ref()
    else {
        return;
    };
    let params = &message["params"];
    let item = &params["item"];
    if message["method"] == "item/started"
        && params["threadId"] == thread_id
        && params["turnId"] == turn_id
        && item["type"] == "userMessage"
        && item["id"].as_str().is_some_and(|id| !id.trim().is_empty())
        && let Some([input]) = item["content"].as_array().map(Vec::as_slice)
        && input["type"] == "text"
        && input["text"] == body.as_str()
    {
        let pending = pending.take().expect("matched note");
        report(events, pending.command_id, SteerResult::Applied);
    }
}

pub(crate) fn reject(
    events: &mpsc::UnboundedSender<ProviderEvent>,
    command_id: String,
    reason: &str,
) {
    report(
        events,
        command_id,
        SteerResult::Rejected {
            reason: reason.into(),
        },
    );
}

fn report(events: &mpsc::UnboundedSender<ProviderEvent>, command_id: String, result: SteerResult) {
    let _ = events.send(ProviderEvent::SteerResult { command_id, result });
}

/// The guidance as Codex input: each Skill as its own `skill` item, then the
/// text, as a first message carries them (GEN-75).
pub(crate) fn steer_input(
    text: &str,
    skills: &[bytebite_code_contracts::SkillSelection],
    attachments: &[bytebite_code_provider::attached_input::PreparedAttachment],
) -> Vec<Value> {
    let mut input = crate::command_catalog::skill_items(skills);
    if !text.trim().is_empty() || input.is_empty() || !attachments.is_empty() {
        input.extend(crate::attached_input::codex_content(text, attachments));
    }
    input
}

pub(crate) async fn send(
    runtime: &mut TurnConnection,
    events: &mpsc::UnboundedSender<ProviderEvent>,
    thread_id: &str,
    turn_id: &str,
    command_id: String,
    input: Vec<Value>,
    permit: SteerPermit,
) -> Result<Option<PendingSteer>, String> {
    let request = json!({
        "id": format!("{RPC_PREFIX}{command_id}"),
        "method": "turn/steer",
        "params": {
            "threadId": thread_id,
            "expectedTurnId": turn_id,
            "input": input,
        },
    });
    submit(runtime, events, command_id, request, permit, Kind::Steer).await
}

/// Text the app composed, as the notice Codex writes for its own subagents.
pub(crate) async fn send_note(
    runtime: &mut TurnConnection,
    events: &mpsc::UnboundedSender<ProviderEvent>,
    thread_id: &str,
    command_id: String,
    text: &str,
    permit: SteerPermit,
) -> Result<Option<PendingSteer>, String> {
    let body = format!("<subagent_notification>\n{text}\n</subagent_notification>");
    let request = json!({
        "id": format!("{RPC_PREFIX}{command_id}"),
        "method": "thread/inject_items",
        "params": {
            "threadId": thread_id,
            "items": [{
                "type": "message",
                "role": "user",
                "content": [{
                    "type": "input_text",
                    "text": body,
                }],
            }],
        },
    });
    let kind = Kind::Note {
        recorded: false,
        body,
    };
    submit(runtime, events, command_id, request, permit, kind).await
}

async fn submit(
    runtime: &mut TurnConnection,
    events: &mpsc::UnboundedSender<ProviderEvent>,
    command_id: String,
    request: Value,
    permit: SteerPermit,
    kind: Kind,
) -> Result<Option<PendingSteer>, String> {
    if serde_json::to_vec(&request).is_ok_and(|bytes| bytes.len() > FRAME_LIMIT) {
        reject(
            events,
            command_id,
            "The steer exceeds Codex's request size limit",
        );
        return Ok(None);
    }
    match runtime
        .write_guarded(&request, Some(WritePermit::Steer(permit)))
        .await
    {
        Ok(true) => {}
        Ok(false) => {
            reject(
                events,
                command_id,
                "The turn stopped before the steer was sent",
            );
            return Ok(None);
        }
        Err(error) => {
            report(
                events,
                command_id,
                SteerResult::Uncertain {
                    reason: "The connection failed while sending the steer".into(),
                },
            );
            return Err(error);
        }
    }
    Ok(Some(PendingSteer {
        command_id,
        deadline: Instant::now() + RECEIPT_TIMEOUT,
        kind,
    }))
}

/// Late responses to a retired steer cannot affect a subsequent command or Stop.
pub(crate) fn handle_response(
    message: &Value,
    turn_id: &str,
    pending: &mut Option<PendingSteer>,
    events: &mpsc::UnboundedSender<ProviderEvent>,
) -> bool {
    let Some(command_id) = message["id"]
        .as_str()
        .and_then(|id| id.strip_prefix(RPC_PREFIX))
        .filter(|_| message.get("method").is_none())
    else {
        return false;
    };
    if pending
        .as_ref()
        .is_none_or(|pending| pending.command_id != command_id)
    {
        return true;
    }
    if let Some(note) = pending.as_mut()
        && let Kind::Note { recorded, .. } = &mut note.kind
        && message.get("result").is_some()
        && message.get("error").is_none()
    {
        // No receipt by itself: Codex answers the same for a Turn that was
        // already ending.
        *recorded = true;
        note.deadline = Instant::now() + NOTE_GRACE;
        return true;
    }
    let pending = pending.take().expect("matched steer");
    let result = match (message.get("result"), message.get("error")) {
        (Some(result), None) if result["turnId"] == turn_id => SteerResult::Applied,
        (None, Some(error)) if error["code"].as_i64().is_some() && error["message"].is_string() => {
            SteerResult::Rejected {
                reason: format!(
                    "Codex refused the steer: {}",
                    error["message"].as_str().unwrap()
                ),
            }
        }
        _ => SteerResult::Uncertain {
            reason: "Codex did not confirm delivery to the expected turn".into(),
        },
    };
    report(events, pending.command_id, result);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{ProviderCommandSource, SkillSelection};

    #[test]
    fn a_steer_with_a_skill_sends_the_skill_item_before_the_text() {
        let skill = SkillSelection {
            provider_instance: "codex".into(),
            workspace: "/w".into(),
            name: "review".into(),
            path: Some("/w/.agents/skills/review/SKILL.md".into()),
            source: ProviderCommandSource::Project,
            user_invocation_only: false,
        };
        assert_eq!(
            steer_input("focus on errors", std::slice::from_ref(&skill), &[]),
            vec![
                json!({"type": "skill", "name": "review", "path": "/w/.agents/skills/review/SKILL.md"}),
                json!({"type": "text", "text": "focus on errors", "text_elements": []}),
            ]
        );
        assert_eq!(
            steer_input("", &[skill], &[]).len(),
            1,
            "a Skill alone needs no empty text"
        );
        assert_eq!(
            steer_input("plain", &[], &[]),
            vec![json!({"type": "text", "text": "plain", "text_elements": []})]
        );
    }
}
