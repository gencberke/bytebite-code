//! Input into a working Turn through OpenCode's ACP extension
//! `_session/steering` (verified live with 2.4.5, D-79): during a running
//! `session/prompt` it admits more prompt blocks to the Turn without
//! cancelling the running tool, and the one prompt response still ends the
//! Turn. A second `session/prompt` is refused and never used.
use bytebite_code_acp::{Connection, RpcError, prompt_blocks};
use bytebite_code_provider::{
    SteerPermit,
    protocol::{ProviderEvent, SteerResult},
};
use bytebite_code_runtime::FRAME_LIMIT;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{sync::mpsc, time::Instant};

const METHOD: &str = "_session/steering";
/// How long OpenCode may take to answer a steer; it answers in milliseconds
/// (observed).
const RECEIPT_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether `initialize` advertised the extension (`_meta.steering.supported`).
pub(crate) fn advertised(meta: &Value) -> bool {
    meta["steering"]["supported"] == true
}

/// A steer written and not yet answered.
pub(crate) struct PendingSteer {
    request: u64,
    command_id: String,
    deadline: Instant,
}

impl PendingSteer {
    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    pub fn answers(&self, id: u64) -> bool {
        self.request == id
    }

    pub fn expire(self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        report(
            events,
            self.command_id,
            SteerResult::Uncertain {
                reason: "OpenCode did not answer the steer before the deadline".into(),
            },
        );
    }

    /// Report the receipt and return whether OpenCode resolved where the
    /// steer went. An uncertain steer can belong to an untracked prompt.
    pub fn settle(
        self,
        result: Result<Value, RpcError>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> bool {
        let result = match result {
            Ok(result) => match result["outcome"].as_str() {
                Some("injected") => SteerResult::Applied,
                // Asked never to start one; a new Turn the app does not
                // track may still have taken the text.
                Some("startedNewTurn") => SteerResult::Uncertain {
                    reason: "OpenCode started a new turn with the steer".into(),
                },
                Some(outcome) => SteerResult::Rejected {
                    reason: match result["reason"].as_str() {
                        Some(reason) => format!("OpenCode refused the steer: {outcome} ({reason})"),
                        None => format!("OpenCode refused the steer: {outcome}"),
                    },
                },
                None => SteerResult::Uncertain {
                    reason: "OpenCode answered the steer without an outcome".into(),
                },
            },
            Err(error) => SteerResult::Rejected {
                reason: match error.message.trim() {
                    "" => format!("OpenCode refused the steer (code {})", error.code),
                    message => format!("OpenCode refused the steer: {message}"),
                },
            },
        };
        let certain = !matches!(result, SteerResult::Uncertain { .. });
        report(events, self.command_id, result);
        certain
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

/// Write the steer for `session`, its text as a prompt's text blocks. The
/// permit is claimed just before the write: a Stop that won first leaves it
/// unsent and Rejected. A failed write is Uncertain and fails the Turn.
pub(crate) async fn send(
    connection: &mut Connection,
    events: &mpsc::UnboundedSender<ProviderEvent>,
    session: &str,
    command_id: String,
    text: &str,
    permit: SteerPermit,
) -> Result<Option<PendingSteer>, String> {
    // No `_meta.steering.idleBehavior`: the 2.4.5 bundle names none, so an
    // idle Turn answers `promptRequired` on its own.
    let params = json!({"sessionId": session, "prompt": prompt_blocks(text, &[])});
    // The frame's envelope adds well under a kilobyte to its params.
    if serde_json::to_vec(&params).is_ok_and(|bytes| bytes.len() + 1024 > FRAME_LIMIT) {
        reject(
            events,
            command_id,
            "The steer exceeds OpenCode's request size limit",
        );
        return Ok(None);
    }
    if !permit.try_submit() {
        reject(
            events,
            command_id,
            "The turn stopped before the steer was sent",
        );
        return Ok(None);
    }
    match connection.request(METHOD, params).await {
        Ok(request) => Ok(Some(PendingSteer {
            request,
            command_id,
            deadline: Instant::now() + RECEIPT_TIMEOUT,
        })),
        Err(error) => {
            report(
                events,
                command_id,
                SteerResult::Uncertain {
                    reason: "The connection failed while sending the steer".into(),
                },
            );
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settled(result: Result<Value, RpcError>) -> SteerResult {
        let (sender, mut events) = mpsc::unbounded_channel();
        PendingSteer {
            request: 7,
            command_id: "c".into(),
            deadline: Instant::now(),
        }
        .settle(result, &sender);
        match events.try_recv().unwrap() {
            ProviderEvent::SteerResult { command_id, result } if command_id == "c" => result,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_outcome_maps_to_its_steer_result() {
        assert!(matches!(
            settled(Ok(json!({"outcome": "injected"}))),
            SteerResult::Applied
        ));
        assert!(matches!(
            settled(Ok(json!({"outcome": "promptRequired", "reason": "noRunningTurn"}))),
            SteerResult::Rejected { reason }
                if reason == "OpenCode refused the steer: promptRequired (noRunningTurn)"
        ));
        assert!(matches!(
            settled(Ok(json!({"outcome": "failed"}))),
            SteerResult::Rejected { reason } if reason.contains("failed")
        ));
        assert!(matches!(
            settled(Ok(json!({"outcome": "startedNewTurn"}))),
            SteerResult::Uncertain { .. }
        ));
        assert!(matches!(
            settled(Err(RpcError { code: -32602, message: "Invalid params".into(), data: Value::Null })),
            SteerResult::Rejected { reason } if reason.contains("Invalid params")
        ));
    }
}
