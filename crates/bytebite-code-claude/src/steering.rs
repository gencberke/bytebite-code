//! Steering a working Turn: guidance written into Claude's input while the
//! Turn runs, read by the model at its next tool boundary without
//! interrupting the running tool (D-79; verified live on Claude Code 2.1.330
//! in the subagent flow findings).
//!
//! The guidance is a `user` frame with a fresh uuid and priority `next`; the
//! app's own text (a pushed result) is also marked `isSynthetic` and
//! `client_composed`, so the model does not take it for the user's words.
//! Claude reports each such message's fate on stdout as `command_lifecycle`
//! frames naming that uuid: `queued` at once, `started` when the Turn takes
//! it in, or `cancelled`, `discarded` or `refused`.
//!
//! A steer that arrives while Claude writes its final answer stays queued past
//! the Turn's `result`; about 10 ms later Claude starts it as a new turn of its
//! own (`started`, its frames, a second `result`), and `cancel_async_message`
//! by then always loses that race (verified live on 2.1.330). So a successful
//! result waits for the matching start. A user's message opens a new history
//! Turn without a second write. Synthetic deliveries stay in the original
//! Turn and combine the per-result usage. If no waiting steer
//! starts within [`START_LIMIT`], or the result is a failure or an
//! interruption, the leftovers are withdrawn instead and a turn Claude began
//! for one anyway is stopped.
use crate::{command_catalog, prompt_result, runtime::Runtime};
use bytebite_code_contracts::SkillSelection;
use bytebite_code_provider::{
    SteerOrigin, SteerPermit, TurnEnd,
    attached_input::PreparedAttachment,
    protocol::{Outcome, ProviderEvent, SteerResult},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    sync::mpsc,
    time::{Instant, timeout_at},
};
use uuid::Uuid;

const WITHDRAW_PREFIX: &str = "bytebite-code:steer-withdraw:";
/// How long after a successful result the Turn waits for Claude to start a
/// steer still waiting as the Turn's next turn.
pub(crate) const START_LIMIT: Duration = Duration::from_secs(5);
/// How long the end of a Turn waits for Claude to answer a withdrawal.
const WITHDRAW_LIMIT: Duration = Duration::from_secs(5);
/// How long a Turn that a steer started on its own may take to stop, as
/// Stop's own deadline.
const STRAY_STOP_LIMIT: Duration = Duration::from_secs(3);

struct PendingSteer {
    uuid: String,
    command_id: String,
    origin: SteerOrigin,
}

/// The steers written into this Turn that Claude has not yet taken in.
#[derive(Default)]
pub(crate) struct Steers {
    pending: Vec<PendingSteer>,
}

/// What a frame said about this Turn's steers.
pub(crate) enum Observed {
    /// Not a lifecycle frame of a pending steer.
    Other,
    /// A pending steer's lifecycle frame, handled.
    Settled,
    /// The Turn took this steer in: its uuid now names this Turn's work too.
    Started {
        uuid: String,
        command_id: String,
        origin: SteerOrigin,
    },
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

pub(super) fn report(
    events: &mpsc::UnboundedSender<ProviderEvent>,
    command_id: String,
    result: SteerResult,
) {
    let _ = events.send(ProviderEvent::SteerResult { command_id, result });
}

/// The uuid and state of a `command_lifecycle` frame.
fn lifecycle(frame: &Value) -> Option<(&str, &str)> {
    let is_lifecycle = frame["type"] == "command_lifecycle"
        || (frame["type"] == "system" && frame["subtype"] == "command_lifecycle");
    if !is_lifecycle {
        return None;
    }
    Some((frame["command_uuid"].as_str()?, frame["state"].as_str()?))
}

/// Guidance uses the first message's content blocks at the next tool boundary.
fn steer_frame(
    uuid: &str,
    text: &str,
    skills: &[SkillSelection],
    attachments: &[PreparedAttachment],
    origin: SteerOrigin,
) -> Value {
    let mut frame = json!({
        "type": "user",
        "uuid": uuid,
        "message": {"role": "user", "content": command_catalog::message_content(text, attachments, skills)},
        "parent_tool_use_id": null,
        // Never `now`: that interrupts the running tool.
        "priority": "next",
    });
    if origin == SteerOrigin::App {
        frame["isSynthetic"] = json!(true);
        frame["client_composed"] = json!(true);
    }
    frame
}

impl Steers {
    /// Write the guidance unless Stop claimed the permit first. A failed
    /// write leaves its delivery uncertain and fails the Turn, as Codex's.
    #[allow(clippy::too_many_arguments)]
    pub async fn send(
        &mut self,
        rt: &mut Runtime,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        command_id: String,
        text: &str,
        skills: &[SkillSelection],
        attachments: &[PreparedAttachment],
        permit: SteerPermit,
        origin: SteerOrigin,
    ) -> Result<(), String> {
        let uuid = Uuid::new_v4().to_string();
        let frame = steer_frame(&uuid, text, skills, attachments, origin);
        if bytebite_code_runtime::encode_jsonl_line(&frame).is_err() {
            reject(
                events,
                command_id,
                "The steer exceeds Claude's input size limit",
            );
            return Ok(());
        }
        if !permit.try_submit() {
            reject(
                events,
                command_id,
                "The turn stopped before the steer was sent",
            );
            return Ok(());
        }
        if let Err(error) = rt.write(&frame).await {
            report(
                events,
                command_id,
                SteerResult::Uncertain {
                    reason: "The connection failed while sending the steer".into(),
                },
            );
            return Err(error);
        }
        self.pending.push(PendingSteer {
            uuid,
            command_id,
            origin,
        });
        Ok(())
    }

    /// Settle a pending steer from its lifecycle frame while the Turn runs.
    pub fn observe(
        &mut self,
        frame: &Value,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Observed {
        let Some((uuid, state)) = lifecycle(frame) else {
            return Observed::Other;
        };
        let Some(index) = self.pending.iter().position(|steer| steer.uuid == uuid) else {
            return Observed::Other;
        };
        match state {
            "started" | "completed" => {
                let steer = self.pending.remove(index);
                Observed::Started {
                    uuid: steer.uuid,
                    command_id: steer.command_id,
                    origin: steer.origin,
                }
            }
            "cancelled" | "discarded" | "refused" => {
                let steer = self.pending.remove(index);
                reject(
                    events,
                    steer.command_id,
                    &format!("Claude {state} the steer"),
                );
                Observed::Settled
            }
            // `queued`, or a state this adapter does not know: still waiting.
            _ => Observed::Settled,
        }
    }

    /// Steers written and not yet taken in or turned down.
    pub fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The Turn ended without settling these steers: the engine settles
    /// them with the Turn.
    pub fn abandon(&mut self) {
        self.pending.clear();
    }

    /// The Turn ended while steers still waited: it failed, was stopped, or
    /// Claude did not start them within [`START_LIMIT`]. Withdraw each, so
    /// none starts a Turn of its own, and report it: rejected once Claude
    /// confirms the withdrawal, uncertain otherwise. A steer Claude had
    /// already begun as its own Turn is stopped there. False when Claude
    /// confirmed neither, so the runtime may still run one later.
    pub async fn withdraw_leftovers(
        &mut self,
        rt: &mut Runtime,
        events: &mpsc::UnboundedSender<ProviderEvent>,
        end: &mut TurnEnd,
        fresh: bool,
        session: &str,
    ) -> bool {
        if self.pending.is_empty() {
            return true;
        }
        let mut deadline = Instant::now() + WITHDRAW_LIMIT;
        let mut written = true;
        for steer in &self.pending {
            let request = json!({"type":"control_request","request_id":format!("{WITHDRAW_PREFIX}{}", steer.uuid),
                "request":{"subtype":"cancel_async_message","message_uuid":steer.uuid}});
            if rt.write(&request).await.is_err() {
                written = false;
                break;
            }
        }
        // A Turn Claude started for a steer after the result, being stopped.
        let mut stray = false;
        let mut started_user = None;
        while written && (!self.pending.is_empty() || stray) {
            let frame = match timeout_at(deadline, rt.read()).await {
                Ok(Ok(frame)) => frame,
                _ => break,
            };
            if let Some((uuid, state)) = lifecycle(&frame) {
                let Some(index) = self.pending.iter().position(|steer| steer.uuid == uuid) else {
                    continue;
                };
                let result = match state {
                    "cancelled" | "discarded" | "refused" => SteerResult::Rejected {
                        reason: "The turn ended before Claude read the steer".into(),
                    },
                    "started" => {
                        // Stop may reach the adapter just before the queued start
                        // receipt. It still belongs to a separate user Turn.
                        if self.pending[index].origin == SteerOrigin::User
                            && matches!(end.outcome, Outcome::Completed)
                        {
                            started_user = Some(prompt_result::Prompt::from_uuid(uuid.to_owned()));
                            end.cessation_confirmed = false;
                            end.outcome = Outcome::Interrupted;
                            SteerResult::StartedNextTurn {
                                previous_usage: end.usage.take(),
                            }
                        } else {
                            SteerResult::Uncertain {
                                reason: "The turn ended before Claude read the steer, and Claude began it on its own; that work was stopped".into(),
                            }
                        }
                    }
                    "completed" => SteerResult::Uncertain {
                        reason: "Claude did not confirm which turn read the steer".into(),
                    },
                    _ => continue,
                };
                let steer = self.pending.remove(index);
                // Record a matching start even if the interrupt write fails.
                report(events, steer.command_id, result);
                if state == "started" && !stray {
                    stray = true;
                    deadline = Instant::now() + STRAY_STOP_LIMIT;
                    if rt.write(&json!({"type":"control_request","request_id":"bytebite-code:steer-interrupt","request":{"subtype":"interrupt"}})).await.is_err() {
                        break;
                    }
                }
                continue;
            }
            let response = &frame["response"];
            if frame["type"] == "control_response"
                && let Some(uuid) = response["request_id"]
                    .as_str()
                    .and_then(|id| id.strip_prefix(WITHDRAW_PREFIX))
            {
                if response["subtype"] == "success"
                    && response["response"]["cancelled"] == true
                    && let Some(index) = self.pending.iter().position(|steer| steer.uuid == uuid)
                {
                    let steer = self.pending.remove(index);
                    reject(
                        events,
                        steer.command_id,
                        "The turn ended before Claude read the steer",
                    );
                }
                // Not withdrawn: its lifecycle says what became of it.
                continue;
            }
            if stray {
                // The prompt can complete before the interrupt reaches it.
                if frame["type"] == "result" {
                    if let Some(prompt) = &started_user {
                        if prompt.owner(&frame, session, true) != prompt_result::Owner::Turn {
                            continue;
                        }
                        end.cessation_confirmed = true;
                        let completed = prompt_result::confirmed_completion(&frame)
                            && prompt_result::failure(&frame).is_none();
                        end.usage = crate::turn_progress::result_usage(&frame, fresh, completed);
                        if completed {
                            end.outcome = Outcome::Completed;
                            if let Some(text) = prompt_result::reply(&frame) {
                                let _ =
                                    events.send(ProviderEvent::TextCompleted { text: text.into() });
                            }
                        }
                    }
                    stray = false;
                } else if rt.refuse_idle_request(&frame).await.is_err() {
                    break;
                }
                continue;
            }
            match rt.idle_frame(frame).await {
                Ok(false) => {}
                // A background wake begins; its owner reads it from here.
                Ok(true) | Err(_) => break,
            }
        }
        let confirmed = self.pending.is_empty() && !stray;
        for steer in self.pending.drain(..) {
            report(
                events,
                steer.command_id,
                SteerResult::Uncertain {
                    reason:
                        "Claude did not confirm that the steer was withdrawn when the turn ended"
                            .into(),
                },
            );
        }
        confirmed
    }
}
