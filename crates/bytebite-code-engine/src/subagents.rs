//! A provider's own subagents as children of the parent Session (docs/specs/provider-subagents.md).
//!
//! A child is one `subagent` Item under the Turn that launched it; its own work is ordinary
//! Items and Requests carrying the child's Item id. The live index maps an adapter's child
//! reference to that Item for one runtime generation only, so a lookup is a hash probe, never a
//! scan. The index keeps every child of the generation so new work can reopen a settled one in
//! place; past `SETTLED_CHILDREN` settled entries the oldest are forgotten.
use super::session_state::SessionState;
use super::{Engine, State, id, now};
use bytebite_code_contracts::{
    EntityUpdate, HistoryItem, Item, ItemKind, Subagent, SubagentFact, SubagentLoss,
    SubagentOrigin, SubagentState,
};
use bytebite_code_provider::RuntimeGeneration;
use bytebite_code_provider::protocol::{ProviderEvent, SubagentEvent};
use std::collections::HashMap;

/// Separates a child's reference from its own Item references, which may repeat across children.
/// A provider reference containing it is refused, so the namespaces below cannot meet.
const CHILD_SEPARATOR: char = '\u{1f}';
/// Settled children the live index remembers per runtime generation.
const SETTLED_CHILDREN: usize = 256;
const TITLE_BYTES: usize = 200;
const ROLE_BYTES: usize = 80;
const MODEL_BYTES: usize = 120;
const EFFORT_BYTES: usize = 80;
const PROGRESS_BYTES: usize = 300;
pub(super) const BRIEF_BYTES: usize = 8 * 1024;
const RESULT_BYTES: usize = 16 * 1024;
const FAILURE_BYTES: usize = 4 * 1024;

/// One child the live index knows: where its Item is, for which runtime generation.
#[derive(Clone, Debug)]
pub(super) struct LiveChild {
    pub turn_id: String,
    pub item_id: String,
    pub generation: Option<RuntimeGeneration>,
    pub terminal: bool,
    /// When the index last changed this child, for forgetting the oldest settled ones.
    pub touched: u64,
}

/// The child's own entry. Its namespace starts with the separator, which no accepted provider
/// reference contains, so it never meets a parent's or a child's activity reference.
pub(super) fn entry_reference(child: &str) -> String {
    format!("{CHILD_SEPARATOR}subagent{CHILD_SEPARATOR}{child}")
}

fn activity_reference(child: &str, reference: &str) -> String {
    format!("{CHILD_SEPARATOR}child{CHILD_SEPARATOR}{child}{CHILD_SEPARATOR}{reference}")
}

fn accepted_reference(reference: &str) -> bool {
    !reference.is_empty() && !reference.contains(CHILD_SEPARATOR)
}

/// Unicode format characters that reorder or hide text (bidirectional controls, zero-width
/// marks): a provider string must not disguise a child's name or an approval heading.
fn hidden_format(ch: char) -> bool {
    matches!(
        ch,
        '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}'
    )
}

fn capped(value: String, limit: usize) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.len() <= limit {
        return Some(value.to_string());
    }
    let end = value.floor_char_boundary(limit.saturating_sub(3));
    Some(format!("{}…", value[..end].trim_end()))
}

/// A name, role, model or progress: one plain line without control or hidden characters.
fn line(value: Option<String>, limit: usize) -> Option<String> {
    let mut plain = String::new();
    let mut space = false;
    for ch in value?.chars() {
        if ch.is_whitespace() {
            space = !plain.is_empty();
        } else if !ch.is_control() && !hidden_format(ch) {
            if space {
                plain.push(' ');
                space = false;
            }
            plain.push(ch);
        }
    }
    capped(plain, limit)
}

/// A child's progress as its entry shows it: one plain line, capped as a
/// provider child's is.
pub(super) fn progress_line(value: &str) -> Option<String> {
    line(Some(value.to_string()), PROGRESS_BYTES)
}

/// A delegated child entry's brief, cut as a provider child's is: the
/// entry's saved header holds it, while the task record and the child's
/// first message keep it whole (sixth outside review).
pub(super) fn entry_brief(brief: String) -> Option<String> {
    body(Some(brief), BRIEF_BYTES)
}

/// A brief, result or failure: line breaks and tabs stay, other control and hidden characters go.
fn body(value: Option<String>, limit: usize) -> Option<String> {
    let plain: String = value?
        .chars()
        .filter(|ch| matches!(ch, '\n' | '\t') || (!ch.is_control() && !hidden_format(*ch)))
        .collect();
    capped(plain, limit)
}

/// An Item of the child's own work, renamed so it cannot meet the parent's or a sibling's
/// references. Request references stay the provider's own: the answer goes back on them.
/// Unreferenced text is refused: a child's messages need their own references to stay apart.
fn attributed(child: &str, event: ProviderEvent) -> Option<ProviderEvent> {
    let item_reference = match &event {
        ProviderEvent::ItemDelta { reference, .. }
        | ProviderEvent::OutputDelta { reference, .. }
        | ProviderEvent::ItemUpdated { reference, .. } => Some(reference),
        // An MCP request has no Item of its own, so no reference to rename.
        ProviderEvent::Approval { item_reference, .. } if !item_reference.is_empty() => {
            Some(item_reference)
        }
        _ => None,
    };
    if item_reference.is_some_and(|reference| !accepted_reference(reference)) {
        return None;
    }
    Some(match event {
        ProviderEvent::ItemDelta {
            reference,
            item_kind,
            text,
        } => ProviderEvent::ItemDelta {
            reference: activity_reference(child, &reference),
            item_kind,
            text,
        },
        ProviderEvent::OutputDelta {
            reference,
            text,
            trim_start_bytes,
        } => ProviderEvent::OutputDelta {
            reference: activity_reference(child, &reference),
            text,
            trim_start_bytes,
        },
        ProviderEvent::ItemUpdated {
            completed,
            reference,
            item_kind,
            text,
            work,
        } => ProviderEvent::ItemUpdated {
            completed,
            reference: activity_reference(child, &reference),
            item_kind,
            text,
            work,
        },
        ProviderEvent::Approval {
            reference,
            item_reference,
            title,
            subject,
            is_command,
            reason,
            scope,
            details,
            options,
        } => ProviderEvent::Approval {
            reference,
            item_reference: if item_reference.is_empty() {
                item_reference
            } else {
                activity_reference(child, &item_reference)
            },
            title,
            subject,
            is_command,
            reason,
            scope,
            details,
            options,
        },
        event @ (ProviderEvent::Question { .. }
        | ProviderEvent::ResponseSubmitted { .. }
        | ProviderEvent::RequestResolved { .. }
        | ProviderEvent::RequestExpired { .. }
        | ProviderEvent::RequestCancelled { .. }) => event,
        _ => return None,
    })
}

fn is_request_event(event: &ProviderEvent) -> bool {
    matches!(
        event,
        ProviderEvent::Approval { .. }
            | ProviderEvent::Question { .. }
            | ProviderEvent::ResponseSubmitted { .. }
            | ProviderEvent::RequestResolved { .. }
            | ProviderEvent::RequestExpired { .. }
            | ProviderEvent::RequestCancelled { .. }
    )
}

/// A child's Item from live state, or its saved header once it settled.
fn child_item(session: &SessionState, saved: Option<HistoryItem>, item_id: &str) -> Option<Item> {
    if let Some(item) = session
        .items
        .get(item_id)
        .and_then(|index| session.detail.items.get(*index))
    {
        return Some(item.clone());
    }
    let saved = saved?;
    Some(Item {
        delegated_task_ids: None,
        child_request: None,
        attachments: None,
        skills: None,
        position: saved.position,
        completed: saved.completed,
        id: saved.id,
        session_id: saved.session_id,
        turn_id: saved.turn_id,
        kind: saved.kind,
        text: String::new(),
        created_at_ms: saved.created_at_ms,
        provider_reference: None,
        work: None,
        subagent: saved.subagent,
        child_item_id: saved.child_item_id,
        sender_session_id: None,
        compaction: None,
        inline_compaction: None,
    })
}

/// Merge a provider report into a child. Returns false when nothing may change. A terminal
/// child reopens only for new work and never from unknown; a late report of the same end may
/// only fill a result or failure that end left out and give its final usage (Codex's `wait`
/// result after the child's own Turn ended; Claude's notification after its status patch).
fn merge(subagent: &mut Subagent, event: SubagentEvent) -> bool {
    if subagent.state.is_terminal() {
        if !event.reopen || subagent.state == SubagentState::Unknown {
            if event.state.is_some_and(|state| state != subagent.state) {
                return false;
            }
            let previous = subagent.clone();
            if subagent.result.is_none() {
                subagent.result = body(event.result, RESULT_BYTES);
            }
            if subagent.failure.is_none() {
                subagent.failure = body(event.failure, FAILURE_BYTES);
            }
            // The end's own usage is the final count, past any progress tick's.
            if event.total_tokens.is_some() {
                subagent.total_tokens = event.total_tokens;
            }
            return *subagent != previous;
        }
        subagent.state = SubagentState::Running;
        subagent.ended_at_ms = None;
        subagent.result = None;
        subagent.progress = None;
        subagent.last_message = None;
        subagent.failure = None;
        subagent.lost_at = None;
    }
    let previous = subagent.clone();
    if let Some(title) = line(event.title, TITLE_BYTES) {
        subagent.title = title;
    }
    if let Some(role) = line(event.role, ROLE_BYTES) {
        subagent.role = Some(role);
    }
    if let Some(brief) = body(event.brief, BRIEF_BYTES) {
        subagent.brief = Some(brief);
    }
    if let Some(model) = line(event.model, MODEL_BYTES) {
        subagent.model = Some(model);
    }
    if let Some(effort) = line(event.effort, EFFORT_BYTES) {
        subagent.effort = Some(effort);
    }
    if let Some(progress) = line(event.progress, PROGRESS_BYTES) {
        subagent.progress = Some(progress);
    }
    if let Some(result) = body(event.result, RESULT_BYTES) {
        subagent.result = Some(result);
    }
    if let Some(failure) = body(event.failure, FAILURE_BYTES) {
        subagent.failure = Some(failure);
    }
    if let Some(tokens) = event.total_tokens {
        subagent.total_tokens = Some(tokens);
    }
    if event.background == Some(true) {
        subagent.background = true;
    }
    if !event.unreported.is_empty() {
        subagent.unreported = event.unreported;
    }
    if let Some(state) = event.state.filter(|state| *state != SubagentState::Running) {
        if matches!(
            state,
            SubagentState::Failed | SubagentState::Stopped | SubagentState::Completed
        ) {
            subagent
                .unreported
                .retain(|fact| *fact != SubagentFact::Outcome);
        }
        subagent.state = state;
        subagent.ended_at_ms = Some(now());
        subagent.progress = None;
        // Some providers (OpenCode) report success without a separate result.
        if state != SubagentState::Completed || subagent.result.is_some() {
            subagent.last_message = None;
        }
    }
    *subagent != previous || event.reopen
}

impl State {
    /// Whether one of the provider's own subagents in this Session still works.
    /// Between Turns that is a child running in the background (D-64).
    pub(super) fn subagent_working(&self, session_id: &str) -> bool {
        self.live(session_id)
            .is_some_and(|live| live.subagents.values().any(|child| !child.terminal))
    }
}

impl Engine {
    /// Ingest a `Subagent` or `Child` event. `turn` is the runtime Turn that carried it, if any:
    /// a new child is recorded only under the active Turn, while a known child's later reports
    /// reach its own Turn even after that Turn settled (D-64).
    pub(super) fn ingest_subagent(
        &self,
        session_id: &str,
        turn: Option<&str>,
        generation: Option<RuntimeGeneration>,
        event: ProviderEvent,
    ) {
        let child_event = {
            let Ok(mut state) = self.0.lock_state() else {
                return;
            };
            if state.closing
                || Self::storage_failed(&state)
                || generation.is_some_and(|generation| {
                    state
                        .runtime(session_id)
                        .is_none_or(|runtime| runtime.generation != generation)
                })
            {
                return;
            }
            match event {
                ProviderEvent::Subagent { event } => {
                    self.apply_subagent(&mut state, session_id, turn, generation, event);
                    return;
                }
                ProviderEvent::Child { child, event } => {
                    if !accepted_reference(&child) {
                        return;
                    }
                    let Some(known) = state
                        .live(session_id)
                        .and_then(|live| live.subagents.get(&child))
                        .filter(|known| known.generation == generation)
                        .cloned()
                    else {
                        return;
                    };
                    let request = is_request_event(&event);
                    let Some(event) = attributed(&child, *event) else {
                        return;
                    };
                    // A child's Request is answered through the runtime's active Turn, whichever
                    // Turn launched the child; with no Turn active it has no response path.
                    let target = if request {
                        // The runtime names the Turn it is running; between Turns ask the runtime.
                        let active = turn.map(str::to_string).or_else(|| {
                            state
                                .runtime_turn(session_id)
                                .map(|active| active.id.clone())
                        });
                        let Some(active) = active else {
                            return;
                        };
                        active
                    } else {
                        known.turn_id.clone()
                    };
                    (target, known.item_id, event)
                }
                _ => return,
            }
        };
        let (turn_id, item_id, event) = child_event;
        self.ingest_turn_event(
            session_id,
            &turn_id,
            generation,
            event,
            true,
            Some(&item_id),
            &mut None,
        );
    }

    fn apply_subagent(
        &self,
        state: &mut State,
        session_id: &str,
        turn: Option<&str>,
        generation: Option<RuntimeGeneration>,
        event: SubagentEvent,
    ) {
        if !accepted_reference(&event.reference) {
            return;
        }
        // A settled child of an earlier Turn takes late reports and new work on it; a child
        // that starts running under its reference without new work is another child, which
        // a provider that reuses references (Antigravity prefixes) launched in this Turn.
        let known = state
            .live(session_id)
            .and_then(|live| live.subagents.get(&event.reference))
            .filter(|known| known.generation == generation)
            .filter(|known| {
                !(known.terminal
                    && !event.reopen
                    && event.state == Some(SubagentState::Running)
                    && turn.is_some_and(|turn| turn != known.turn_id))
            })
            .cloned();
        let parent = event.parent.as_ref().and_then(|parent| {
            state
                .live(session_id)
                .and_then(|live| live.subagents.get(parent))
                .filter(|known| known.generation == generation)
                .cloned()
        });
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        let reference = entry_reference(&event.reference);
        let (turn_id, item) = if let Some(known) = &known {
            let saved = if session.items.contains_key(&known.item_id) {
                None
            } else {
                match state.store.as_ref().map(|store| {
                    store.item_by_reference(session_id, &known.turn_id, Some(&reference))
                }) {
                    Some(Ok(saved)) => saved,
                    // A failed read loses this one report, never every Session (2.2).
                    Some(Err(_)) | None => return,
                }
            };
            let Some(item) = child_item(session, saved, &known.item_id) else {
                return;
            };
            (known.turn_id.clone(), item)
        } else {
            let turn_id = match parent.as_ref() {
                // A running child's own child joins its parent's Turn, which for a background
                // child may have settled or been followed by the next Turn.
                Some(parent) if !parent.terminal => parent.turn_id.clone(),
                Some(_) => return,
                // Any other child is first recorded only under the runtime's active Turn.
                None => {
                    let Some(turn_id) = turn else { return };
                    if state
                        .runtime_turn(session_id)
                        .is_some_and(|active| active.id != turn_id)
                    {
                        return;
                    }
                    let active = session
                        .turns
                        .get(turn_id)
                        .and_then(|index| session.detail.turns.get(*index))
                        .is_some_and(|turn| turn.status.is_active());
                    if !active {
                        return;
                    }
                    turn_id.to_string()
                }
            };
            let Ok(position) = u32::try_from(session.next_item) else {
                return;
            };
            let started = now();
            let item = Item {
                delegated_task_ids: None,
                child_request: None,
                attachments: None,
                skills: None,
                completed: false,
                id: id(),
                session_id: session_id.into(),
                turn_id: turn_id.clone(),
                position,
                kind: ItemKind::Subagent,
                text: String::new(),
                created_at_ms: started,
                provider_reference: Some(reference.clone()),
                work: None,
                subagent: Some(Subagent {
                    origin: None,
                    task_id: None,
                    child_session_id: None,
                    provider_instance: None,
                    provider: None,
                    state: SubagentState::Running,
                    title: "Subagent".into(),
                    role: None,
                    brief: None,
                    model: None,
                    effort: None,
                    progress: None,
                    last_message: None,
                    result: None,
                    failure: None,
                    total_tokens: None,
                    background: false,
                    started_at_ms: started,
                    ended_at_ms: None,
                    unreported: vec![],
                    lost_at: None,
                }),
                child_item_id: parent.map(|parent| parent.item_id),
                sender_session_id: None,
                compaction: None,
                inline_compaction: None,
            };
            (turn_id, item)
        };
        // A new root launch can be the delivery Turn's only provider work.
        // Updates, nested activity and reopened children can belong to older Turns.
        if known.is_none()
            && event.parent.is_none()
            && !event.reopen
            && event.state == Some(SubagentState::Running)
            && !self.confirm_delivery(state, session_id, &turn_id)
        {
            return;
        }
        let mut item = item;
        let child_reference = event.reference.clone();
        let created = known.is_none();
        let Some(subagent) = item.subagent.as_mut() else {
            return;
        };
        let before = subagent.clone();
        if !merge(subagent, event) && !created {
            return;
        }
        // Progress and usage ticks are live only; anything else is history. A settled child's
        // usage is its final count, which is history too (Gemini round 2, 2.6).
        let terminal = subagent.state.is_terminal();
        let durable = created
            || saved_fields(&before) != saved_fields(subagent)
            || (terminal && before.total_tokens != subagent.total_tokens);
        item.completed = terminal;
        item.provider_reference = Some(reference);
        let item_id = item.id.clone();
        let live = state.live_mut(session_id);
        live.subagent_clock += 1;
        let touched = live.subagent_clock;
        live.subagents.insert(
            child_reference,
            LiveChild {
                turn_id,
                item_id,
                generation,
                terminal,
                touched,
            },
        );
        forget_oldest_settled(&mut live.subagents);
        if created || before.state.is_terminal() != terminal {
            state.bind_agent_progress(session_id);
            if created || !terminal {
                use bytebite_code_provider::diagnostics::{Operation, Phase};
                let operation = if created {
                    Operation::NativeChild
                } else {
                    Operation::NativeChildReopened
                };
                self.activity(
                    &state.sessions[session_id].summary.provider,
                    operation,
                    Phase::Observed,
                );
            }
        }
        self.transition(
            state,
            vec![EntityUpdate::ItemChanged {
                session_id: session_id.into(),
                item,
            }],
            None,
            durable,
        );
    }

    /// The runtime generation ended: its children that never reported an end are unknown.
    pub(super) fn lose_subagents(
        &self,
        state: &mut State,
        session_id: &str,
        generation: RuntimeGeneration,
    ) {
        let lost: Vec<String> = state
            .update_live(session_id, |live| {
                let lost = live
                    .subagents
                    .values()
                    .filter(|child| child.generation == Some(generation) && !child.terminal)
                    .map(|child| child.item_id.clone())
                    .collect();
                live.subagents
                    .retain(|_, child| child.generation != Some(generation));
                lost
            })
            .unwrap_or_default();
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        let changes: Vec<EntityUpdate> = lost
            .iter()
            .filter_map(|item_id| {
                let mut item = session
                    .items
                    .get(item_id)
                    .and_then(|index| session.detail.items.get(*index))?
                    .clone();
                let subagent = item.subagent.as_mut()?;
                if subagent.state.is_terminal() {
                    return None;
                }
                subagent.state = SubagentState::Unknown;
                subagent.lost_at = Some(SubagentLoss::Process);
                subagent.progress = None;
                subagent.last_message = None;
                item.completed = true;
                Some(EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item,
                })
            })
            .collect();
        if !changes.is_empty() {
            self.transition(state, changes, None, true);
        }
    }
}

/// The fields of a child that are saved: everything but the live progress and usage.
fn saved_fields(subagent: &Subagent) -> Subagent {
    Subagent {
        progress: None,
        last_message: None,
        total_tokens: None,
        ..subagent.clone()
    }
}

fn forget_oldest_settled(children: &mut HashMap<String, LiveChild>) {
    let settled = children.values().filter(|child| child.terminal).count();
    if settled <= SETTLED_CHILDREN {
        return;
    }
    let mut oldest: Vec<(u64, String)> = children
        .iter()
        .filter(|(_, child)| child.terminal)
        .map(|(reference, child)| (child.touched, reference.clone()))
        .collect();
    oldest.sort_unstable();
    for (_, reference) in oldest.into_iter().take(settled - SETTLED_CHILDREN) {
        children.remove(&reference);
    }
}

/// Changes for a parent Turn that is settling. A child the provider runs in the background
/// keeps running (D-64); any other child still running ends unknown, since the provider never
/// said how it ended. A child's end never settles the Turn. Returns the children it settled.
pub(super) fn settle_children(
    session: &SessionState,
    turn_id: &str,
    changes: &mut Vec<EntityUpdate>,
) -> Vec<String> {
    let mut settled = vec![];
    for item in &session.detail.items {
        if item.turn_id != turn_id || item.completed {
            continue;
        }
        let Some(subagent) = item.subagent.as_ref() else {
            continue;
        };
        // A delegated child is a Session of its own: its task settles it.
        if subagent.state.is_terminal()
            || subagent.background
            || subagent.origin == Some(SubagentOrigin::Delegated)
        {
            continue;
        }
        let mut item = item.clone();
        if let Some(subagent) = item.subagent.as_mut() {
            subagent.state = SubagentState::Unknown;
            subagent.lost_at = Some(SubagentLoss::Turn);
            subagent.progress = None;
            subagent.last_message = None;
            subagent.ended_at_ms = Some(now());
        }
        item.completed = true;
        settled.push(item.id.clone());
        changes.push(EntityUpdate::ItemChanged {
            session_id: session.summary.id.clone(),
            item,
        });
    }
    settled
}

/// The live index learns that children a settled Turn ended unknown are settled.
pub(super) fn forget_settled(state: &mut State, session_id: &str, item_ids: &[String]) {
    if item_ids.is_empty() {
        return;
    }
    state.update_live(session_id, |live| {
        for child in live.subagents.values_mut() {
            if item_ids.contains(&child.item_id) {
                child.terminal = true;
            }
        }
        forget_oldest_settled(&mut live.subagents);
    });
}

/// Give a child's new Items and Requests the child's Item id, as the pipeline built them for
/// the parent's Turn. The child's own entry and Items that already carry a link keep theirs.
pub(super) fn attribute_changes(
    changes: &mut [EntityUpdate],
    child_item_id: &str,
    child_title: Option<&str>,
) {
    for change in changes {
        match change {
            EntityUpdate::ItemChanged { item, .. }
                if item.child_item_id.is_none() && item.id != child_item_id =>
            {
                item.child_item_id = Some(child_item_id.into());
            }
            EntityUpdate::RequestChanged { request, .. } if request.child_item_id.is_none() => {
                request.child_item_id = Some(child_item_id.into());
                request.child_title = child_title.map(str::to_owned);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "subagents_tests.rs"]
mod tests;
