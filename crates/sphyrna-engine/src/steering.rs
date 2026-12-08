use super::command_catalog::SkillResolution;
use super::{Effect, Engine, State, history_canonical, id, now};
use sphyrna_contracts::{
    CommandReceipt, EntityUpdate, Item, ItemKind, SessionSummary, SkillSelection, SteerReceipt,
    SteerStatus, TurnStatus,
};
use sphyrna_provider::protocol::SteerResult;
use sphyrna_provider::{ProviderControl, SteerPermit};

pub(super) enum SteerInput {
    /// Typed guidance with its resolved Skills.
    Draft(String, Vec<SkillSelection>),
    Queued(String),
}

pub(super) struct SteerTarget {
    pub session_id: String,
    pub turn_id: String,
    pub provider_instance: String,
}

fn pending<'a>(summary: &'a SessionSummary, turn_id: &str) -> Option<&'a SteerReceipt> {
    summary
        .latest_steer
        .as_deref()
        .filter(|steer| steer.turn_id == turn_id && steer.status == SteerStatus::Submitting)
}

pub(super) fn pending_queue_message(summary: &SessionSummary, message_id: &str) -> bool {
    summary.latest_steer.as_ref().is_some_and(|steer| {
        steer.status == SteerStatus::Submitting
            && steer.queue_message_id.as_deref() == Some(message_id)
    })
}

impl Engine {
    pub(super) fn steer(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        target: SteerTarget,
        input: SteerInput,
    ) -> Option<Effect> {
        let SteerTarget {
            session_id,
            turn_id,
            provider_instance,
        } = target;
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        // Nothing steers into a compaction; Send now on a queued message skips
        // it instead (GEN-73).
        if session.summary.provider_instance == provider_instance
            && let Some(turn) = session
                .detail
                .turns
                .last()
                .filter(|turn| turn.id == turn_id && turn.compaction.is_some())
        {
            return match input {
                SteerInput::Draft(..) => {
                    receipt.error = Some(super::compaction::STEER_REFUSAL.into());
                    None
                }
                SteerInput::Queued(message_id) => {
                    let turn = turn.clone();
                    self.skip_compaction(state, receipt, changes, session_id, &turn, &message_id)
                }
            };
        }
        // `/compact` never steers: it waits in the queue for the Turn to end.
        if let SteerInput::Draft(text, skills) = &input
            && state.is_compaction(&provider_instance, text, skills.is_empty())
        {
            let selection = session
                .summary
                .next_model_selection
                .clone()
                .unwrap_or_else(|| session.summary.latest_model_selection.clone());
            return self.decide_queue_command(
                state,
                receipt,
                changes,
                session_id,
                sphyrna_queue::Command::Enqueue {
                    attachments: None,
                    skills: skills.clone(),
                    entry_id: id(),
                    text: text.clone(),
                    selection,
                    timestamp: now(),
                },
            );
        }
        if session.summary.provider_instance != provider_instance
            || state.runtime(&session_id).is_none_or(|runtime| {
                runtime.turn.as_ref().is_none_or(|turn| turn.id != turn_id)
                    || runtime.provider_instance != provider_instance
            })
            || session.summary.latest_turn_status != TurnStatus::Working
            || session.summary.steerable_turn_id.as_deref() != Some(&turn_id)
        {
            receipt.error = Some("This Turn no longer accepts steering".into());
            return None;
        }
        if let Err(error) = state.admit_while_updating(&provider_instance) {
            receipt.error = Some(error);
            return None;
        }
        if pending(&session.summary, &turn_id).is_some() {
            receipt.error = Some("Wait for the current steering request to settle".into());
            return None;
        }
        let (text, skills, queue_message_id, sender_session_id) = match input {
            SteerInput::Draft(text, skills) => (text, skills, None, None),
            SteerInput::Queued(message_id) => {
                let Some(entry) = session
                    .summary
                    .queue
                    .entries
                    .iter()
                    .find(|entry| entry.id == message_id)
                else {
                    receipt.error = Some("Queued message not found or already dispatched".into());
                    return None;
                };
                if entry.background_task_id.is_some() {
                    receipt.error =
                        Some("A background task continuation starts as its own Turn".into());
                    return None;
                }
                if entry.delegated_task_ids.is_some() {
                    receipt.error = Some("A delegated task's result starts as its own Turn".into());
                    return None;
                }
                if entry.child_request_id.is_some() {
                    receipt.error =
                        Some("A delegated task's Request notice starts as its own Turn".into());
                    return None;
                }
                if entry
                    .attachments
                    .as_ref()
                    .is_some_and(|inputs| !inputs.is_empty())
                {
                    receipt.error = Some(
                        "This Turn accepts text steering only. The message and attachments remain queued."
                            .into(),
                    );
                    return None;
                }
                // Its Skills resolve in this Session's own instance and folder now.
                let skills = match entry.skills.as_deref() {
                    None | Some([]) => Vec::new(),
                    Some(chosen) => match state.resolve_skills(
                        &session.summary.provider_instance,
                        &session.summary.workspace,
                        chosen,
                    ) {
                        SkillResolution::Ready(skills) => skills,
                        SkillResolution::Loading => {
                            receipt.error = Some(
                                "The provider's Skills are still loading. Steer again in a moment."
                                    .into(),
                            );
                            return None;
                        }
                        SkillResolution::Refused(reason) => {
                            receipt.error = Some(reason);
                            return None;
                        }
                    },
                };
                (
                    entry.text.clone(),
                    skills,
                    Some(message_id),
                    entry.sender_session_id.clone(),
                )
            }
        };
        if text.trim().is_empty() && skills.is_empty() {
            receipt.error = Some("Enter a message".into());
            return None;
        }
        let Ok(position) = u32::try_from(session.next_item) else {
            receipt.error = Some("History position limit reached".into());
            return None;
        };
        let mut summary = session.summary.clone();
        let item_id = id();
        let steer = SteerReceipt {
            command_id: receipt.command_id.clone(),
            turn_id: turn_id.clone(),
            item_id: item_id.clone(),
            queue_message_id,
            text,
            status: SteerStatus::Submitting,
            reason: None,
        };
        let timestamp = now();
        let item = Item {
            child_request: None,
            skills: (!skills.is_empty()).then(|| skills.clone()),
            id: item_id,
            session_id: session_id.clone(),
            turn_id: turn_id.clone(),
            position,
            completed: true,
            kind: ItemKind::Notice,
            text: notice_text(&steer),
            created_at_ms: timestamp,
            attachments: None,
            provider_reference: None,
            work: None,
            subagent: None,
            child_item_id: None,
            sender_session_id,
            compaction: None,
        };
        let control = ProviderControl::Steer {
            command_id: steer.command_id.clone(),
            text: steer.text.clone(),
            skills,
            permit: SteerPermit::default(),
        };
        summary.last_activity_at_ms = timestamp;
        summary.latest_steer = Some(Box::new(steer));
        changes.extend([
            EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            },
            EntityUpdate::SessionChanged { session: summary },
        ]);
        receipt.accepted = true;
        receipt.turn_id = Some(turn_id);
        Some(Effect::Steer {
            session_id,
            control,
        })
    }

    pub(super) fn execute_steer(
        &self,
        state: &mut State,
        session_id: String,
        control: ProviderControl,
    ) {
        let ProviderControl::Steer {
            command_id, permit, ..
        } = &control
        else {
            // A Steer effect always carries a steer control.
            return;
        };
        let command_id = command_id.clone();
        state.live_mut(&session_id).steer_permit = Some(permit.clone());
        let sent = match state.runtime_turn(&session_id) {
            Some(turn) => Some((turn.id.clone(), turn.controls.send(control).is_ok())),
            None => state
                .sessions
                .get(&session_id)
                .and_then(|session| session.summary.latest_steer.as_ref())
                .map(|steer| (steer.turn_id.clone(), false)),
        };
        let Some((turn_id, delivered)) = sent else {
            return;
        };
        if !delivered {
            self.settle_steer(
                state,
                &session_id,
                &turn_id,
                &command_id,
                SteerResult::Rejected {
                    reason: "The provider connection closed before the steer was sent".into(),
                },
            );
        }
    }

    pub(super) fn stop_steer(&self, state: &mut State, session_id: &str) {
        if state
            .live(session_id)
            .and_then(|live| live.steer_permit.as_ref())
            .is_some_and(SteerPermit::revoke_before_submit)
            && let Some(steer) = state
                .sessions
                .get(session_id)
                .and_then(|session| session.summary.latest_steer.clone())
        {
            self.settle_steer(
                state,
                session_id,
                &steer.turn_id,
                &steer.command_id,
                SteerResult::Rejected {
                    reason: "Stop reached the Turn before the steer was sent".into(),
                },
            );
        }
    }

    pub(super) fn settle_interrupted_steer(
        &self,
        state: &mut State,
        session_id: &str,
        turn_id: &str,
    ) {
        let Some(steer) = state
            .sessions
            .get(session_id)
            .and_then(|session| pending(&session.summary, turn_id))
            .cloned()
        else {
            return;
        };
        let result = if state
            .live(session_id)
            .and_then(|live| live.steer_permit.as_ref())
            .is_some_and(SteerPermit::revoke_before_submit)
        {
            SteerResult::Rejected {
                reason: "The Turn ended before the steer was sent".into(),
            }
        } else {
            SteerResult::Uncertain {
                reason: "The Turn ended before the provider acknowledged the steer".into(),
            }
        };
        self.settle_steer(state, session_id, turn_id, &steer.command_id, result);
    }

    pub(super) fn settle_steer(
        &self,
        state: &mut State,
        session_id: &str,
        turn_id: &str,
        command_id: &str,
        result: SteerResult,
    ) {
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        if pending(&session.summary, turn_id).is_none_or(|steer| steer.command_id != command_id) {
            return;
        }
        let mut summary = session.summary.clone();
        let item = state
            .store
            .as_ref()
            .ok_or("History is unavailable".into())
            .and_then(|store| settle_item(&store.connection, &mut summary, result));
        let item = match item {
            Ok(item) => item,
            Err(error) => {
                self.fail_storage_read(state, &error);
                return;
            }
        };
        if self.transition(
            state,
            vec![
                EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item,
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
            true,
        ) {
            state.update_live(session_id, |live| live.steer_permit = None);
        }
    }
}

fn notice_label(status: SteerStatus) -> &'static str {
    match status {
        SteerStatus::Submitting => "Steering submitted",
        SteerStatus::Rejected => "Steering was refused",
        SteerStatus::Uncertain => "Steering delivery is uncertain",
        SteerStatus::Applied => "Steering applied",
    }
}

fn notice_text(steer: &SteerReceipt) -> String {
    format!("{}\n\n{}", notice_label(steer.status), steer.text)
}

/// The status a steer's notice records: the outcome of a steer that the
/// Session's latest steer no longer names (`notice_text` in reverse).
pub(super) fn notice_status(text: &str) -> Option<SteerStatus> {
    [
        SteerStatus::Submitting,
        SteerStatus::Rejected,
        SteerStatus::Uncertain,
        SteerStatus::Applied,
    ]
    .into_iter()
    .find(|status| {
        text.strip_prefix(notice_label(*status))
            .is_some_and(|rest| rest.starts_with("\n\n"))
    })
}

pub(super) fn settle_item(
    connection: &rusqlite::Connection,
    summary: &mut SessionSummary,
    result: SteerResult,
) -> Result<Item, String> {
    let steer = summary
        .latest_steer
        .as_mut()
        .ok_or("Steering is no longer pending")?;
    let mut item = history_canonical::item(connection, &steer.item_id)?;
    if item.turn_id != steer.turn_id
        || item.session_id != summary.id
        || item.kind != ItemKind::Notice
    {
        return Err("Steering history item identity differs".into());
    }
    (steer.status, steer.reason) = match result {
        SteerResult::Applied => (SteerStatus::Applied, None),
        SteerResult::Rejected { reason } => (SteerStatus::Rejected, Some(reason)),
        SteerResult::Uncertain { reason } => (SteerStatus::Uncertain, Some(reason)),
    };
    if steer.status != SteerStatus::Rejected
        && let Some(id) = &steer.queue_message_id
    {
        // A possibly delivered message is recoverable in history but cannot be
        // replayed by the ordinary Resume action.
        summary.queue.entries.retain(|entry| &entry.id != id);
    }
    item.text = notice_text(steer);
    Ok(item)
}

pub(super) fn recover_steer(
    connection: &rusqlite::Connection,
    summary: &mut SessionSummary,
) -> Result<Option<EntityUpdate>, String> {
    summary.steerable_turn_id = None;
    if summary
        .latest_steer
        .as_ref()
        .is_none_or(|steer| steer.status != SteerStatus::Submitting)
    {
        return Ok(None);
    }
    let item = settle_item(
        connection,
        summary,
        SteerResult::Uncertain {
            reason: "The application stopped before steer delivery was confirmed".into(),
        },
    )?;
    Ok(Some(EntityUpdate::ItemChanged {
        session_id: summary.id.clone(),
        item,
    }))
}
