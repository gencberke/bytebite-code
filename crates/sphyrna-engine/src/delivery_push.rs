//! Pushed result deliveries (GEN-69, D-79): a delegated task's result
//! reaches its parent's working Turn at the agent's next step instead of
//! waiting for the Turn to end. The engine steers the parent's queued
//! delivery entry into the Turn, as the user steers a queued message, when
//! the Turn accepts steering, no other steer of the Session is submitting
//! and no open `task_wait` of the parent covers a task in the entry (that
//! wait returns the result itself). Settling the steer decides the entry
//! (`steering::settle_item`): applied, it leaves the queue delivered;
//! refused or uncertain, it stays for the delivery Turn. A provider that
//! never offers steering never receives a push.
use super::delegated_tasks::{self, DelegatedTask, POSSIBLE_REPEAT, delivery_prompt};
use super::steering::{SteerInput, SteerTarget};
use super::{Engine, State, id};
use sphyrna_contracts::{CommandReceipt, SteerStatus, TurnStatus};

/// The line that leads one pushed result, so that no provider takes it for
/// the user's words.
const LEAD: &str = "[ByteBite Code] A task you delegated has ended. This is not a message from the user. Go on with your work.";
/// The same line for several results.
const LEAD_SEVERAL: &str = "[ByteBite Code] Tasks you delegated have ended. This is not a message from the user. Go on with your work.";

/// What the provider receives for a pushed delivery entry: the lead line,
/// the repeat line when an earlier push of it may have arrived, then the
/// results as the delivery Turn gives them.
fn push_text(tasks: &[DelegatedTask], possible_repeat: bool) -> String {
    let lead = if tasks.len() == 1 { LEAD } else { LEAD_SEVERAL };
    let repeat = if possible_repeat {
        format!("{POSSIBLE_REPEAT}\n")
    } else {
        String::new()
    };
    format!("{lead}\n{repeat}{}", delivery_prompt(tasks))
}

impl Engine {
    /// Push `parent`'s first delivery entry into its working Turn when the
    /// Turn takes it now; nothing otherwise. Called after a settlement
    /// queued a result, when the Turn becomes steerable, when a steer of
    /// the Session settles and when a `task_wait` of the parent ends.
    pub(super) fn push_deliveries(&self, state: &mut State, parent: &str) {
        if state.closing || Self::storage_failed(state) || state.deleting_sessions.contains(parent)
        {
            return;
        }
        let Some(session) = state.sessions.get(parent) else {
            return;
        };
        let summary = &session.summary;
        let Some(turn) = session.detail.turns.last() else {
            return;
        };
        // Nothing is pushed into a compaction (GEN-73), and one steer at a
        // time: results that settle meanwhile ride in the next push.
        if turn.status != TurnStatus::Working
            || summary.latest_turn_status != TurnStatus::Working
            || turn.compaction.is_some()
            || summary.latest_turn_compaction.is_some()
            || summary.steerable_turn_id.as_deref() != Some(turn.id.as_str())
            || summary
                .latest_steer
                .as_ref()
                .is_some_and(|steer| steer.status == SteerStatus::Submitting)
            || state
                .live(parent)
                .and_then(|live| live.refused_push_turn.as_deref())
                == Some(turn.id.as_str())
        {
            return;
        }
        let mut found = None;
        for entry in &summary.queue.entries {
            let Some(task_ids) = &entry.delegated_task_ids else {
                continue;
            };
            match delegated_tasks::queued_in(state, &entry.id, task_ids) {
                Ok(tasks) if tasks.is_empty() => {}
                Ok(tasks) => {
                    found = Some((entry.id.clone(), entry.possible_repeat == Some(true), tasks));
                    break;
                }
                Err(error) => {
                    self.fail_storage_read(state, &error);
                    return;
                }
            }
        }
        let Some((entry_id, possible_repeat, tasks)) = found else {
            return;
        };
        if state.open_task_waits.cover(parent, &tasks) {
            return;
        }
        let target = SteerTarget {
            session_id: parent.to_string(),
            turn_id: turn.id.clone(),
            provider_instance: summary.provider_instance.clone(),
        };
        let mut receipt = CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: format!("delivery-push-{}", id()),
            accepted: false,
            session_id: Some(parent.to_string()),
            turn_id: None,
            error: None,
            archive_blocker: None,
        };
        let mut changes = vec![];
        let effect = self.steer(
            state,
            &mut receipt,
            &mut changes,
            target,
            SteerInput::Delivery {
                entry_id,
                text: push_text(&tasks, possible_repeat),
            },
        );
        // A Turn the steer checks refuse (its runtime gone, an update under
        // way) keeps the entry for the delivery Turn.
        if !receipt.accepted {
            return;
        }
        if self.transition(state, changes, None, true)
            && let Some(effect) = effect
        {
            self.execute(state, effect, None);
        }
    }
}
