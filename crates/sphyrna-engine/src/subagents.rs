//! A provider's own subagents as children of the parent Session (docs/specs/provider-subagents.md).
//!
//! A child is one `subagent` Item under the Turn that launched it; its own work is ordinary
//! Items and Requests carrying the child's Item id. The live index maps an adapter's child
//! reference to that Item for one runtime generation only, so a lookup is a hash probe, never a
//! scan, and the index holds the children of the active Turn plus those still running.
use super::session_state::SessionState;
use super::{Engine, State, id, now};
use sphyrna_contracts::{
    EntityUpdate, HistoryItem, Item, ItemKind, Subagent, SubagentLoss, SubagentState,
};
use sphyrna_provider::RuntimeGeneration;
use sphyrna_provider::protocol::{ProviderEvent, SubagentEvent};

/// Separates a child's reference from its own Item references, which may repeat across children.
const CHILD_SEPARATOR: char = '\u{1f}';
const TITLE_BYTES: usize = 200;
const ROLE_BYTES: usize = 80;
const MODEL_BYTES: usize = 120;
const PROGRESS_BYTES: usize = 300;
const BRIEF_BYTES: usize = 8 * 1024;
const RESULT_BYTES: usize = 16 * 1024;
const FAILURE_BYTES: usize = 4 * 1024;

/// One child the live index knows: where its Item is, for which runtime generation.
#[derive(Clone, Debug)]
pub(super) struct LiveChild {
    pub turn_id: String,
    pub item_id: String,
    pub generation: Option<RuntimeGeneration>,
    pub terminal: bool,
}

pub(super) fn entry_reference(child: &str) -> String {
    format!("subagent{CHILD_SEPARATOR}{child}")
}

fn activity_reference(child: &str, reference: &str) -> String {
    format!("{child}{CHILD_SEPARATOR}{reference}")
}

fn bounded(value: Option<String>, limit: usize) -> Option<String> {
    let value = value?;
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.len() <= limit {
        return Some(value.to_string());
    }
    let end = value.floor_char_boundary(limit.saturating_sub(3));
    Some(format!("{}…", &value[..end]))
}

/// An Item of the child's own work, renamed so it cannot meet the parent's or a sibling's
/// references. Request references stay the provider's own: the answer goes back on them.
fn attributed(child: &str, event: ProviderEvent) -> Option<ProviderEvent> {
    Some(match event {
        ProviderEvent::Text { text } => ProviderEvent::ItemDelta {
            reference: activity_reference(child, "text"),
            item_kind: ItemKind::AssistantMessage,
            text,
        },
        ProviderEvent::TextCompleted { text } => ProviderEvent::ItemUpdated {
            completed: true,
            reference: activity_reference(child, "text"),
            item_kind: ItemKind::AssistantMessage,
            text,
            work: None,
        },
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
            item_reference: activity_reference(child, &item_reference),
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
    })
}

/// Merge a provider report into a child. Returns false when nothing may change: a terminal
/// child takes no late report unless the provider gave it new work.
fn merge(subagent: &mut Subagent, event: SubagentEvent) -> bool {
    if subagent.state.is_terminal() {
        if !event.reopen {
            return false;
        }
        subagent.state = SubagentState::Running;
        subagent.ended_at_ms = None;
        subagent.failure = None;
        subagent.lost_at = None;
    }
    let previous = subagent.clone();
    if let Some(title) = bounded(event.title, TITLE_BYTES) {
        subagent.title = title;
    }
    if let Some(role) = bounded(event.role, ROLE_BYTES) {
        subagent.role = Some(role);
    }
    if let Some(brief) = bounded(event.brief, BRIEF_BYTES) {
        subagent.brief = Some(brief);
    }
    if let Some(model) = bounded(event.model, MODEL_BYTES) {
        subagent.model = Some(model);
    }
    if let Some(progress) = bounded(event.progress, PROGRESS_BYTES) {
        subagent.progress = Some(progress);
    }
    if let Some(result) = bounded(event.result, RESULT_BYTES) {
        subagent.result = Some(result);
    }
    if let Some(failure) = bounded(event.failure, FAILURE_BYTES) {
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
        subagent.state = state;
        subagent.ended_at_ms = Some(now());
        subagent.progress = None;
    }
    *subagent != previous || event.reopen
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
        if event.reference.is_empty() {
            return;
        }
        let known = state
            .live(session_id)
            .and_then(|live| live.subagents.get(&event.reference))
            .filter(|known| known.generation == generation)
            .cloned();
        let parent_item = event.parent.as_ref().and_then(|parent| {
            state
                .live(session_id)
                .and_then(|live| live.subagents.get(parent))
                .filter(|known| known.generation == generation)
                .map(|known| known.item_id.clone())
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
                    Some(Err(error)) => {
                        self.fail_storage_read(state, &error.message);
                        return;
                    }
                    None => return,
                }
            };
            let Some(item) = child_item(session, saved, &known.item_id) else {
                return;
            };
            (known.turn_id.clone(), item)
        } else {
            // A child is first recorded only under the runtime's active Turn.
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
            let Ok(position) = u32::try_from(session.next_item) else {
                return;
            };
            let started = now();
            let item = Item {
                attachments: None,
                skills: None,
                completed: false,
                id: id(),
                session_id: session_id.into(),
                turn_id: turn_id.into(),
                position,
                kind: ItemKind::Subagent,
                text: String::new(),
                created_at_ms: started,
                provider_reference: Some(reference.clone()),
                work: None,
                subagent: Some(Subagent {
                    state: SubagentState::Running,
                    title: "Subagent".into(),
                    role: None,
                    brief: None,
                    model: None,
                    progress: None,
                    result: None,
                    failure: None,
                    total_tokens: None,
                    background: false,
                    started_at_ms: started,
                    ended_at_ms: None,
                    unreported: vec![],
                    lost_at: None,
                }),
                child_item_id: parent_item,
            };
            (turn_id.to_string(), item)
        };
        let mut item = item;
        let child_reference = event.reference.clone();
        let created = known.is_none();
        let Some(subagent) = item.subagent.as_mut() else {
            return;
        };
        if !merge(subagent, event) && !created {
            return;
        }
        let terminal = subagent.state.is_terminal();
        item.completed = terminal;
        item.provider_reference = Some(reference);
        let item_id = item.id.clone();
        let active_turn = state
            .runtime_turn(session_id)
            .map(|active| active.id.clone());
        let live = state.live_mut(session_id);
        // Keep the active Turn's children (a terminal one can still take new work) and every
        // child still running; forget settled children of Turns that ended.
        live.subagents
            .retain(|_, child| !child.terminal || Some(&child.turn_id) == active_turn.as_ref());
        live.subagents.insert(
            child_reference,
            LiveChild {
                turn_id,
                item_id,
                generation,
                terminal,
            },
        );
        self.transition(
            state,
            vec![EntityUpdate::ItemChanged {
                session_id: session_id.into(),
                item,
            }],
            None,
            true,
        );
    }

    /// Changes for a parent Turn that is settling: its children still running are now
    /// background work. A child's end never settles the Turn; the Turn's end never ends a child.
    pub(super) fn background_children(session: &SessionState, turn_id: &str) -> Vec<EntityUpdate> {
        session
            .detail
            .items
            .iter()
            .filter(|item| item.turn_id == turn_id && !item.completed)
            .filter_map(|item| {
                let subagent = item.subagent.as_ref()?;
                (subagent.state == SubagentState::Running && !subagent.background).then(|| {
                    let mut item = item.clone();
                    if let Some(subagent) = item.subagent.as_mut() {
                        subagent.background = true;
                    }
                    EntityUpdate::ItemChanged {
                        session_id: session.summary.id.clone(),
                        item,
                    }
                })
            })
            .collect()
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
