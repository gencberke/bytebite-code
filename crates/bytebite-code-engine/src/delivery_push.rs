//! Pushes into a parent's working Turn (GEN-69, D-79): a delegated task's
//! result, or the notice that its child asks, reaches the parent's agent
//! at its next step instead of waiting for the Turn to end. The engine
//! steers the parent's first queued delivery entry or Request notice into
//! the Turn, as the user steers a queued message, when the Turn accepts
//! steering, no other steer of the Session is submitting, the parent waits
//! on no Request of its own and no open `task_wait` of the parent covers
//! the entry's task (that wait returns it itself). Settling the steer
//! decides the entry (`steering::settle_item`): applied, it leaves the
//! queue; refused or uncertain, it stays for a Turn of its own, and that
//! Turn is offered no other push. A provider that never offers steering
//! never receives one. A long result is pushed as its head and tail around
//! a line naming what was left out, which `task_status` returns; the
//! delivery Turn's text is not shortened so. A Request is pushed as
//! `task_status` lists it; a `task_wait` still lists it once, since the
//! agent may wait before it reads the push.
use super::agent_task_requests::{listed_for, unanswered_requests};
use super::child_request_notices;
use super::delegated_tasks::{
    self, DelegatedTask, POSSIBLE_REPEAT, delivery_prompt, running_of_child,
};
use super::steering::{SteerInput, SteerTarget};
use super::{Engine, State, id};
use bytebite_code_contracts::{SteerStatus, TurnStatus};

/// The line that leads one pushed result, so that no provider takes it for
/// the user's words.
const LEAD: &str = "[ByteBite Code] A task you delegated has ended. This is not a message from the user. Go on with your work.";
/// The same line for several results.
const LEAD_SEVERAL: &str = "[ByteBite Code] Tasks you delegated have ended. This is not a message from the user. Go on with your work.";

/// A pushed result longer than this many bytes is shortened.
const MESSAGE_LEAD: &str = "[ByteBite Code] A task you delegated sent you a message. This is not a message from the user, and it is not the task's result.";
const PUSHED_RESULT_BYTES: usize = 4_000;
/// The bytes of a shortened result's start and end that are pushed.
const PUSHED_HEAD_BYTES: usize = 3_000;
const PUSHED_TAIL_BYTES: usize = 1_000;
/// How far inside a cut a line break is looked for, to cut there instead.
const LINE_BREAK_REACH: usize = 200;

/// What the provider receives for a pushed delivery entry: the lead line,
/// the repeat line when an earlier push of it may have arrived, then the
/// results as the delivery Turn gives them, each long one shortened.
fn push_text(state: &State, tasks: &[DelegatedTask], possible_repeat: bool) -> String {
    let lead = if tasks.len() == 1 { LEAD } else { LEAD_SEVERAL };
    let repeat = if possible_repeat {
        format!("{POSSIBLE_REPEAT}\n")
    } else {
        String::new()
    };
    let shortened: Vec<DelegatedTask> = tasks.iter().map(shortened).collect();
    format!(
        "{lead}\n{repeat}{}",
        delivery_prompt(&shortened, |id| state.sessions.contains_key(id))
    )
}

/// `task` with a result longer than [`PUSHED_RESULT_BYTES`] cut to its
/// first and last bytes, on character boundaries and where possible at a
/// line break, with a line between them naming what was left out. A result
/// the store already cut keeps the delivery Turn's pointer to the child.
pub(super) fn shortened(task: &DelegatedTask) -> DelegatedTask {
    let mut task = task.clone();
    if task.result_truncated {
        return task;
    }
    let whole = format!(
        "Use task_status with task_id {} and follow next if truncated.",
        task.id
    );
    if let Some(cut) = task
        .result
        .as_deref()
        .and_then(|result| cut(result, &whole))
    {
        task.result = Some(cut);
    }
    task
}

/// `text` longer than [`PUSHED_RESULT_BYTES`] as its first and last bytes
/// around a line that names what was left out and, with `whole`, where
/// all of it is read.
fn cut(text: &str, whole: &str) -> Option<String> {
    if text.len() <= PUSHED_RESULT_BYTES {
        return None;
    }
    let head = head_end(text, PUSHED_HEAD_BYTES);
    let tail = tail_start(text, text.len() - PUSHED_TAIL_BYTES);
    let left_out = tail - head;
    Some(format!(
        "{}\n[... {left_out} bytes left out. {whole}]\n{}",
        &text[..head],
        &text[tail..],
    ))
}

/// What `parent`'s provider receives for `message` when the Session
/// `sender` that wrote it is a child `parent` delegated (D-79): the app's
/// own text naming the child's task, the message cut as a pushed result
/// is, and how to reply. `working` is a message read inside the parent's
/// working Turn. None for any other sender, whose text goes as written.
pub(super) fn from_child(
    state: &State,
    parent: &str,
    sender: &str,
    message: &str,
    item_id: &str,
    working: bool,
) -> Option<String> {
    let child = state.sessions.get(sender)?;
    let lineage = child
        .summary
        .delegated_by
        .as_ref()
        .filter(|lineage| lineage.parent_session_id == parent)?;
    let whole = super::agent_calls::message_lookup(parent, item_id);
    let message = cut(message, &whole).unwrap_or_else(|| message.to_string());
    let go_on = if working {
        " Go on with your work."
    } else {
        ""
    };
    Some(format!(
        "{MESSAGE_LEAD}\nDelegated task {} ({}) says:\n{message}\nTo reply, call send_message \
         with session_id {sender}.{go_on}",
        lineage.task_id, child.summary.title
    ))
}

/// Where a head of at most `limit` bytes ends: at the last line break
/// shortly before `limit`, else at the character boundary at or below it.
fn head_end(text: &str, limit: usize) -> usize {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let reach = text.ceil_char_boundary(end.saturating_sub(LINE_BREAK_REACH));
    text[reach..end].rfind('\n').map_or(end, |at| reach + at)
}

/// Where a tail starting at or after `from` begins: after the first line
/// break shortly after `from`, else at the character boundary at or above it.
fn tail_start(text: &str, from: usize) -> usize {
    let mut start = from.min(text.len());
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let reach = (start + LINE_BREAK_REACH).min(text.len());
    let mut reach_end = reach;
    while !text.is_char_boundary(reach_end) {
        reach_end -= 1;
    }
    text[start..reach_end]
        .find('\n')
        .map_or(start, |at| start + at + 1)
}

/// The queued entry a push would carry.
enum Pushable {
    Message(String),
    Results {
        entry_id: String,
        possible_repeat: bool,
        tasks: Vec<DelegatedTask>,
    },
    Request {
        entry_id: String,
        task: Box<DelegatedTask>,
        text: String,
    },
}

impl Engine {
    /// Push `parent`'s first delivery entry or Request notice into its
    /// working Turn when the Turn takes it now; nothing otherwise. Called
    /// after a settlement queued a result or a child's Request queued its
    /// notice, when the Turn becomes steerable, when a steer of the Session
    /// settles, when a Request of the parent's own is answered and when a
    /// `task_wait` of the parent ends.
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
            // An agent waiting for an answer takes no step until it has
            // one, and Antigravity refuses input meanwhile: the push goes
            // once the Request is answered.
            || unanswered_requests(state, parent) > 0
        {
            return;
        }
        let mut found = None;
        for entry in &summary.queue.entries {
            if entry.delivery_turn_id.as_deref() == Some(&turn.id) {
                continue;
            }
            let pushable = match (&entry.delegated_task_ids, &entry.child_request_id) {
                (Some(task_ids), _) => {
                    if state.runtime_turn(parent).is_some_and(|turn| {
                        task_ids.iter().any(|id| turn.offered_results.contains(id))
                    }) {
                        continue;
                    }
                    delegated_tasks::queued_in(state, &entry.id, task_ids).map(|tasks| {
                        (!tasks.is_empty()).then(|| Pushable::Results {
                            entry_id: entry.id.clone(),
                            possible_repeat: entry.possible_repeat == Some(true),
                            tasks,
                        })
                    })
                }
                // A Request a `task_wait` already listed in this Session
                // keeps its notice for after the Turn.
                (None, Some(request_id))
                    if child_request_notices::still_open(state, parent, entry)
                        && !state.reported_requests.told(parent, request_id) =>
                {
                    self.pushable_request(state, summary, turn.work_modes.as_ref(), entry)
                }
                (None, None)
                    if !summary.queue.paused
                        && state.runtime_turn(parent).is_some_and(|turn| {
                            turn.deferred_child_messages.contains(&entry.id)
                        })
                        && entry
                            .sender_session_id
                            .as_ref()
                            .and_then(|sender| state.sessions.get(sender))
                            .and_then(|child| child.summary.delegated_by.as_ref())
                            .is_some_and(|link| link.parent_session_id == parent) =>
                {
                    Ok(Some(Pushable::Message(entry.id.clone())))
                }
                _ => Ok(None),
            };
            match pushable {
                Ok(None) => {}
                Ok(Some(candidate)) => {
                    let covered = match &candidate {
                        Pushable::Results { tasks, .. } => {
                            state.open_task_waits.cover(parent, tasks)
                        }
                        Pushable::Request { task, .. } => state
                            .open_task_waits
                            .cover(parent, std::slice::from_ref(task.as_ref())),
                        Pushable::Message(_) => false,
                    };
                    if !covered {
                        found = Some(candidate);
                        break;
                    }
                }
                Err(error) => {
                    self.fail_storage_read(state, &error);
                    return;
                }
            }
        }
        let Some(found) = found else {
            return;
        };
        let target = SteerTarget {
            session_id: parent.to_string(),
            turn_id: turn.id.clone(),
            provider_instance: summary.provider_instance.clone(),
        };
        let images = super::attachments::ImageCopies::default();
        let input = match found {
            Pushable::Message(entry_id) => {
                // One automatic attempt per message. Rejection keeps it for
                // the queue without blocking unrelated results in this Turn.
                if let Some(turn) = state.runtime_turn_mut(parent) {
                    turn.deferred_child_messages.remove(&entry_id);
                }
                SteerInput::Queued(entry_id, &images)
            }
            Pushable::Results {
                entry_id,
                possible_repeat,
                tasks,
            } => SteerInput::Delivery {
                entry_id,
                text: push_text(state, &tasks, possible_repeat),
            },
            Pushable::Request { entry_id, text, .. } => SteerInput::ChildRequest { entry_id, text },
        };
        // A Turn the steer checks refuse (its runtime gone, an update under
        // way) keeps the entry for a Turn of its own.
        let command_id = format!("delivery-push-{}", id());
        let Ok(decision) = self.steer(state, command_id, target, input) else {
            return;
        };
        if self.transition(state, decision.changes, None, true)
            && let Some(effect) = decision.effect
        {
            self.execute(state, effect, None);
        }
    }

    /// The push of the queued Request notice `entry`, with its Request as
    /// `task_status` lists it for the parent's working Turn.
    fn pushable_request(
        &self,
        state: &State,
        summary: &bytebite_code_contracts::SessionSummary,
        modes: Option<&bytebite_code_contracts::WorkModes>,
        entry: &bytebite_code_contracts::QueuedMessage,
    ) -> Result<Option<Pushable>, String> {
        let (Some(request_id), Some(child)) = (&entry.child_request_id, &entry.sender_session_id)
        else {
            return Ok(None);
        };
        let Some(request) = child_request_notices::open_request(state, child, request_id) else {
            return Ok(None);
        };
        let Some(store) = state.store.as_ref() else {
            return Ok(None);
        };
        let Some(task) = running_of_child(&store.connection, child)? else {
            return Ok(None);
        };
        let listed = listed_for(state, child, &summary.provider_instance, modes, request);
        Ok(Some(Pushable::Request {
            entry_id: entry.id.clone(),
            text: child_request_notices::push_text(&task, &listed, &entry.text),
            task: Box::new(task),
        }))
    }
}
