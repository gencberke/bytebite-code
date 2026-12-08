//! Input into a working Turn as a second `session/prompt` (verified live
//! with agy 1.5.25, D-79). Antigravity documents that a prompt sent while a
//! Turn runs steers that Turn: the running prompt answers `end_turn` at once
//! and the work, its running tool included, goes on under the new prompt,
//! whose response ends the Turn. The response being written is not cut; the
//! model reads the new prompt at its next step. While a permission request
//! or a question is open the agent refuses the prompt with an error and
//! nothing changes. agy implements no `_session/steering`.
use serde_json::{Value, json};
use sphyrna_acp::{Connection, RpcError};
use sphyrna_provider::{
    SteerPermit,
    protocol::{ProviderEvent, SteerResult},
};
use sphyrna_runtime::FRAME_LIMIT;
use std::time::Duration;
use tokio::{sync::mpsc, time::Instant};

/// How long Antigravity may take to hand the Turn over or refuse; both
/// arrive within milliseconds of the write (observed).
const RECEIPT_TIMEOUT: Duration = Duration::from_secs(5);

/// A prompt written into a running Turn and not yet settled.
pub(crate) struct PushedPrompt {
    request: u64,
    /// The steer it carries, until its result is reported.
    command_id: Option<String>,
    deadline: Instant,
}

impl PushedPrompt {
    /// The prompt's request id: the Turn runs under it once handed over.
    pub fn request(&self) -> u64 {
        self.request
    }

    /// When an unreported steer becomes unconfirmed.
    pub fn deadline(&self) -> Option<Instant> {
        self.command_id.as_ref().map(|_| self.deadline)
    }

    /// Neither a hand-over nor a refusal arrived in time. The prompt stays
    /// tracked: a later hand-over still moves the Turn to it.
    pub fn expire(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        self.report(
            events,
            SteerResult::Uncertain {
                reason: "Antigravity did not take the input before the deadline".into(),
            },
        );
    }

    /// The running prompt answered `end_turn` with this one still open: the
    /// Turn goes on under it.
    pub fn handed_over(mut self, events: &mpsc::UnboundedSender<ProviderEvent>) -> u64 {
        self.report(events, SteerResult::Applied);
        self.request
    }

    /// This prompt was answered while the Turn's own prompt still runs: an
    /// error refused it, and a result is one the Turn never took up.
    pub fn answered_early(
        mut self,
        result: &Result<Value, RpcError>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) {
        let result = match result {
            Err(error) => SteerResult::Rejected {
                reason: match error.message.trim() {
                    "" => format!("Antigravity refused the input (code {})", error.code),
                    message => format!("Antigravity refused the input: {message}"),
                },
            },
            Ok(_) => SteerResult::Uncertain {
                reason: "Antigravity ended the input's prompt while the Turn still ran".into(),
            },
        };
        self.report(events, result);
    }

    fn report(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>, result: SteerResult) {
        if let Some(command_id) = self.command_id.take() {
            let _ = events.send(ProviderEvent::SteerResult { command_id, result });
        }
    }
}

pub(crate) fn reject(
    events: &mpsc::UnboundedSender<ProviderEvent>,
    command_id: String,
    reason: &str,
) {
    let _ = events.send(ProviderEvent::SteerResult {
        command_id,
        result: SteerResult::Rejected {
            reason: reason.into(),
        },
    });
}

/// Write `blocks` as a prompt into `session`'s running Turn. The permit is
/// claimed just before the write: a Stop that won first leaves it unsent and
/// Rejected. A failed write is Uncertain and fails the Turn.
pub(crate) async fn send(
    connection: &mut Connection,
    events: &mpsc::UnboundedSender<ProviderEvent>,
    session: &str,
    command_id: String,
    blocks: Vec<Value>,
    permit: SteerPermit,
) -> Result<Option<PushedPrompt>, String> {
    // The frame's envelope adds well under a kilobyte to its blocks.
    if serde_json::to_vec(&blocks).is_ok_and(|bytes| bytes.len() + 1024 > FRAME_LIMIT) {
        reject(
            events,
            command_id,
            "The input exceeds Antigravity's request size limit",
        );
        return Ok(None);
    }
    if !permit.try_submit() {
        reject(
            events,
            command_id,
            "The Turn stopped before the input was sent",
        );
        return Ok(None);
    }
    // Not through the prompt guard: it holds back a Turn's first prompt, and
    // this one joins a Turn already running.
    let params = json!({"sessionId": session, "prompt": blocks});
    match connection.request("session/prompt", params).await {
        Ok(request) => Ok(Some(PushedPrompt {
            request,
            command_id: Some(command_id),
            deadline: Instant::now() + RECEIPT_TIMEOUT,
        })),
        Err(error) => {
            let _ = events.send(ProviderEvent::SteerResult {
                command_id,
                result: SteerResult::Uncertain {
                    reason: "The connection failed while sending the input".into(),
                },
            });
            Err(error)
        }
    }
}
