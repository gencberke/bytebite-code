//! Queue proposals from explicit values. The engine owns observation, commit and execution.
#![no_std]

extern crate alloc;

use alloc::{boxed::Box, string::String, vec::Vec};
use bytebite_code_contracts::{
    CommandRefusal, MessageQueue, ModelInfo, ModelSelection, QueuedMessage, TurnStatus, WorkModes,
};

pub struct Input<'a> {
    pub queue: &'a MessageQueue,
    pub provider: &'a str,
    pub models: Option<&'a [ModelInfo]>,
    pub latest_status: Option<TurnStatus>,
    pub runtime_mode: Option<&'a str>,
    pub work_modes: Option<&'a WorkModes>,
}

pub enum Command {
    Enqueue {
        stopping_turn_id: Option<String>,
        attachments: Option<Vec<bytebite_code_contracts::MessageAttachment>>,
        /// Skills chosen for the message; resolved again at dispatch.
        skills: Vec<bytebite_code_contracts::SkillSelection>,
        entry_id: String,
        text: String,
        selection: ModelSelection,
        timestamp: f64,
    },
    Remove {
        entry_id: String,
        timestamp: f64,
    },
    /// Replace a waiting entry's text and attachments. Its position and captured
    /// model, effort and work modes stay.
    Edit {
        entry_id: String,
        text: String,
        attachments: Option<Vec<bytebite_code_contracts::MessageAttachment>>,
        /// The Skills after the edit; `None` keeps the entry's.
        skills: Option<Vec<bytebite_code_contracts::SkillSelection>>,
        timestamp: f64,
    },
    Pause,
    Resume,
}

pub enum Effect {
    Kick,
}

/// An accepted receipt outcome and its queue-only changes; Err is a refused receipt outcome,
/// typed when a caller acts on it.
pub struct Proposal {
    pub queue: MessageQueue,
    pub last_activity_at_ms: Option<f64>,
    pub effect: Option<Effect>,
}

pub fn decide(
    input: Input<'_>,
    command: Command,
) -> Result<Proposal, (Option<CommandRefusal>, &'static str)> {
    let mut queue = input.queue.clone();
    let mut last_activity_at_ms = None;
    let effect = match command {
        Command::Enqueue {
            stopping_turn_id,
            attachments,
            skills,
            entry_id,
            text,
            selection,
            timestamp,
        } => {
            if text.trim().is_empty()
                && attachments.as_ref().is_none_or(Vec::is_empty)
                && skills.is_empty()
            {
                return Err((Some(CommandRefusal::EmptyMessage), "Enter a message"));
            }
            if selection.provider != input.provider || selection.model.trim().is_empty() {
                return Err((None, "Choose a model for the Session's provider"));
            }
            if let Some(models) = input.models
                && !selection.matches_catalog(models)
            {
                return Err((None, "Choose a supported model and reasoning effort"));
            }
            clear_stale_pause(&mut queue);
            queue.entries.push(QueuedMessage {
                delivery_turn_id: None,
                possible_repeat: None,
                child_request: None,
                skills: (!skills.is_empty()).then_some(skills),
                background_task_id: None,
                sender_session_id: None,
                delegated_task_ids: None,
                child_request_id: None,
                attachments,
                work_modes: input.work_modes.cloned(),
                id: entry_id,
                text,
                model_selection: selection,
                runtime_mode: input.runtime_mode.expect("Session has a Turn").into(),
            });
            // A Stop can find an empty queue. The engine may already have
            // committed completion by the time input from Stopping arrives.
            if !queue.paused
                && (input.latest_status == Some(TurnStatus::Stopping) || stopping_turn_id.is_some())
            {
                queue.paused = true;
                queue.pause_reason = Some(USER_STOP.into());
            }
            last_activity_at_ms = Some(timestamp);
            Some(Effect::Kick)
        }
        Command::Remove {
            entry_id,
            timestamp,
        } => {
            let Some(index) = queue.entries.iter().position(|entry| entry.id == entry_id) else {
                return Err((
                    Some(CommandRefusal::MessageNotQueued),
                    "Queued message not found or already dispatched",
                ));
            };
            queue.entries.remove(index);
            last_activity_at_ms = Some(timestamp);
            Some(Effect::Kick)
        }
        Command::Edit {
            entry_id,
            text,
            attachments,
            skills,
            timestamp,
        } => {
            let Some(entry) = queue.entries.iter_mut().find(|entry| entry.id == entry_id) else {
                return Err(NO_LONGER_QUEUED);
            };
            if entry.background_task_id.is_some()
                || entry.delegated_task_ids.is_some()
                || entry.child_request_id.is_some()
            {
                return Err((None, "A task follow-up cannot be edited"));
            }
            if let Some(skills) = skills {
                entry.skills = (!skills.is_empty()).then_some(skills);
            }
            if text.trim().is_empty()
                && attachments.as_ref().is_none_or(Vec::is_empty)
                && entry.skills.is_none()
            {
                return Err((Some(CommandRefusal::EmptyMessage), "Enter a message"));
            }
            entry.text = text;
            entry.attachments = attachments.filter(|attachments| !attachments.is_empty());
            last_activity_at_ms = Some(timestamp);
            // A start already being checked for this entry is cancelled; the kick checks it again.
            Some(Effect::Kick)
        }
        Command::Pause => {
            queue.paused = true;
            queue.pause_reason = Some(USER_PAUSE.into());
            None
        }
        Command::Resume => {
            if input.latest_status == Some(TurnStatus::Stopping) {
                return Err((
                    Some(CommandRefusal::StopSettling),
                    "Wait for Stop to settle before resuming the queue",
                ));
            }
            queue.paused = false;
            queue.pause_reason = None;
            Some(Effect::Kick)
        }
    };
    Ok(Proposal {
        queue,
        last_activity_at_ms,
        effect,
    })
}

pub enum Dispatch {
    Pause(MessageQueue),
    Start {
        queue: MessageQueue,
        message: Box<QueuedMessage>,
        turn_position: u32,
        item_position: u32,
    },
}

/// Called only after the coordinator revalidates the same head and observes readiness.
pub fn prepare_dispatch(queue: &MessageQueue, next_turn: u64, next_item: u64) -> Dispatch {
    let (Ok(turn_position), Ok(item_position)) =
        (u32::try_from(next_turn), u32::try_from(next_item))
    else {
        return Dispatch::Pause(paused(queue, "History position limit reached".into()));
    };
    let mut queue = queue.clone();
    let message = queue.entries.remove(0);
    Dispatch::Start {
        queue,
        message: Box::new(message),
        turn_position,
        item_position,
    }
}

/// Preserve every accepted entry when admission cannot safely start it.
pub fn paused(queue: &MessageQueue, reason: String) -> MessageQueue {
    let mut queue = queue.clone();
    queue.paused = true;
    queue.pause_reason = Some(reason);
    queue
}

/// The refusal of an edit whose entry has started or been removed.
pub const NO_LONGER_QUEUED: (Option<CommandRefusal>, &str) = (
    Some(CommandRefusal::MessageNotQueued),
    "Queued message is no longer queued",
);

/// The reason the programmatic `PauseQueue` command records. It is the only
/// pause that holds work the user has not yet queued.
pub const USER_PAUSE: &str = "Paused by the user";

/// Stop holds waiting entries, but does not pause future work on an empty queue.
pub const USER_STOP: &str = "Stopped by the user";

/// Hold the waiting entries after Stop, failure or recovery. With nothing
/// waiting there is nothing to hold, so later work is not paused by it, and a
/// pause already in place keeps its reason.
pub fn hold_waiting(queue: &MessageQueue, reason: &str) -> MessageQueue {
    if queue.entries.is_empty() || queue.paused {
        return queue.clone();
    }
    paused(queue, reason.into())
}

/// Only an explicit Pause survives removal of the last waiting entry.
pub fn holds_new_work(queue: &MessageQueue) -> bool {
    queue.paused && (!queue.entries.is_empty() || queue.pause_reason.as_deref() == Some(USER_PAUSE))
}

/// Clear an automatic pause before adding new work to an empty queue.
pub fn clear_stale_pause(queue: &mut MessageQueue) {
    if queue.paused && !holds_new_work(queue) {
        queue.paused = false;
        queue.pause_reason = None;
    }
}
