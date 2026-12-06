use crate::shared_host::WritePermit;
use crate::turn_connection::TurnConnection;
use serde_json::{Value, json};
use sphyrna_provider::{
    SteerPermit,
    protocol::{ProviderEvent, SteerResult},
};
use sphyrna_runtime::FRAME_LIMIT;
use std::time::Duration;
use tokio::{sync::mpsc, time::Instant};

const RPC_PREFIX: &str = "sphyrna:steer:";
const RECEIPT_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) struct PendingSteer {
    command_id: String,
    deadline: Instant,
}

impl PendingSteer {
    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    pub fn expire(self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        report(
            events,
            self.command_id,
            SteerResult::Uncertain {
                reason: "Codex did not acknowledge the steer before the deadline".into(),
            },
        );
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
pub(crate) fn steer_input(text: &str, skills: &[sphyrna_contracts::SkillSelection]) -> Vec<Value> {
    let mut input = crate::command_catalog::skill_items(skills);
    if !text.trim().is_empty() || input.is_empty() {
        input.push(json!({ "type": "text", "text": text, "text_elements": [] }));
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
                "The Turn stopped before the steer was sent",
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
            reason: "Codex did not confirm delivery to the expected Turn".into(),
        },
    };
    report(events, pending.command_id, result);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use sphyrna_contracts::{ProviderCommandSource, SkillSelection};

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
            steer_input("focus on errors", std::slice::from_ref(&skill)),
            vec![
                json!({"type": "skill", "name": "review", "path": "/w/.agents/skills/review/SKILL.md"}),
                json!({"type": "text", "text": "focus on errors", "text_elements": []}),
            ]
        );
        assert_eq!(
            steer_input("", &[skill]).len(),
            1,
            "a Skill alone needs no empty text"
        );
        assert_eq!(
            steer_input("plain", &[]),
            vec![json!({"type": "text", "text": "plain", "text_elements": []})]
        );
    }
}
