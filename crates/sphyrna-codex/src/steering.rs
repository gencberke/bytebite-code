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

pub(crate) async fn send(
    runtime: &mut TurnConnection,
    events: &mpsc::UnboundedSender<ProviderEvent>,
    thread_id: &str,
    turn_id: &str,
    command_id: String,
    text: String,
    permit: SteerPermit,
) -> Result<Option<PendingSteer>, String> {
    let request = json!({
        "id": format!("{RPC_PREFIX}{command_id}"),
        "method": "turn/steer",
        "params": {
            "threadId": thread_id,
            "expectedTurnId": turn_id,
            "input": [{ "type": "text", "text": text, "text_elements": [] }],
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
