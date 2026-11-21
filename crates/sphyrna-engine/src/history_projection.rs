//! Prepare the exact event batch while its candidate rows are still transactional.
use super::history_store::HistoryStore;
use super::session_state::LiveRevisions;
use super::{Engine, State, history_live, id, live_fragments};
use sphyrna_contracts::{
    ContentField, EngineEvent, EngineUpdate, EntityUpdate, HistoryItem, Item, RequestStatus,
};
use std::collections::{HashMap, HashSet};

pub(super) struct PreparedEvent {
    change: Option<EntityUpdate>,
    update: EngineUpdate,
    live: Option<PreparedLive>,
}

struct PreparedLive {
    session_id: String,
    item_id: String,
    revisions: LiveRevisions,
    header: HistoryItem,
}

struct PendingLive {
    item: Item,
    revisions: LiveRevisions,
    header: HistoryItem,
}

type ItemKey = (String, String);

impl PreparedEvent {
    /// Expose one committed event. Memory that no longer matches the batch is
    /// refused rather than indexed; the caller reports it as a failed read.
    pub(super) fn publish(mut self, engine: &Engine, state: &mut State) -> Result<(), String> {
        // transition reserved the entire event batch before starting the transaction.
        state.sequence = state
            .sequence
            .checked_add(1)
            .ok_or("History sequence exhausted")?;
        if let Some(change) = self.change {
            state.apply(&change)?;
        }
        if let EngineUpdate::SessionChanged { session } = &mut self.update {
            *session = state
                .sessions
                .get(&session.id)
                .ok_or("Session is missing")?
                .visible_summary();
        }
        if let Some(live) = self.live {
            // The batch was checked against the same locked state before commit.
            let session = state
                .sessions
                .get_mut(&live.session_id)
                .ok_or("Session is missing")?;
            session
                .live_revisions
                .insert(live.item_id.clone(), live.revisions);
            session.live_headers.insert(live.item_id, live.header);
        }
        let _ = engine.0.updates.send(EngineEvent {
            sequence: state.sequence,
            update: self.update,
        });
        Ok(())
    }
}

fn ordinary(change: EntityUpdate, update: EngineUpdate) -> PreparedEvent {
    PreparedEvent {
        change: Some(change),
        update,
        live: None,
    }
}

fn live_event(
    change: EntityUpdate,
    update: EngineUpdate,
    session_id: String,
    item_id: String,
    revisions: LiveRevisions,
    header: HistoryItem,
) -> PreparedEvent {
    PreparedEvent {
        change: Some(change),
        update,
        live: Some(PreparedLive {
            session_id,
            item_id,
            revisions,
            header,
        }),
    }
}

fn append_piece(
    state: &State,
    pending: &mut HashMap<ItemKey, Option<PendingLive>>,
    session_id: &str,
    item_id: &str,
    field: ContentField,
    fragment: String,
    trim_start_bytes: u32,
) -> Result<PreparedEvent, String> {
    let key = (session_id.to_string(), item_id.to_string());
    if !pending.contains_key(&key) {
        let session = state
            .sessions
            .get(session_id)
            .ok_or("Live Session is missing")?;
        let index = session.items.get(item_id).ok_or("Live Item is missing")?;
        let item = session
            .detail
            .items
            .get(*index)
            .ok_or("Live Item is missing")?
            .clone();
        let revisions = session
            .live_revisions
            .get(item_id)
            .ok_or("Live Item revision is missing")?
            .clone();
        let header = session
            .live_headers
            .get(item_id)
            .ok_or("Live Item header is missing")?
            .clone();
        pending.insert(
            key.clone(),
            Some(PendingLive {
                item,
                revisions,
                header,
            }),
        );
    }
    let live = pending
        .get_mut(&key)
        .and_then(Option::as_mut)
        .ok_or("Completed Item cannot receive live content")?;
    let previous_revision = match field {
        ContentField::Text => live.header.text.text_ref.revision.clone(),
        ContentField::Output => live
            .header
            .work
            .as_ref()
            .ok_or("Live work header is missing")?
            .output
            .text_ref
            .revision
            .clone(),
    };
    match field {
        ContentField::Text => {
            live.item.text.push_str(&fragment);
            live.revisions.text = id();
        }
        ContentField::Output => {
            let work = live.item.work.as_mut().ok_or("Live work is missing")?;
            work.output.push_str(&fragment);
            let trim = trim_start_bytes as usize;
            if trim > work.output.len() || !work.output.is_char_boundary(trim) {
                return Err("Invalid provider output trim".into());
            }
            work.output.drain(..trim);
            work.output_dropped_bytes = work.output_dropped_bytes.saturating_add(trim_start_bytes);
            live.revisions.output = id();
        }
    }
    live.header = history_live::project_live_item(
        &live.item,
        &live.revisions,
        live.header.clone(),
        &state.epoch,
    )
    .map_err(|error| error.message)?;
    let (value, output_dropped_bytes) = match field {
        ContentField::Text => (live.header.text.clone(), None),
        ContentField::Output => {
            let work = live
                .header
                .work
                .as_ref()
                .ok_or("Live work header is missing")?;
            (work.output.clone(), Some(work.output_dropped_bytes))
        }
    };
    let change = EntityUpdate::ContentAppended {
        session_id: session_id.into(),
        item_id: item_id.into(),
        field,
        fragment: fragment.clone(),
        trim_start_bytes,
    };
    let update = EngineUpdate::ContentAppended {
        session_id: session_id.into(),
        item_id: item_id.into(),
        field,
        previous_revision,
        value,
        fragment,
        trim_start_bytes,
        output_dropped_bytes,
    };
    Ok(live_event(
        change,
        update,
        session_id.into(),
        item_id.into(),
        live.revisions.clone(),
        live.header.clone(),
    ))
}

/// Items in this batch that complete with exactly the text their published live revision
/// holds, keyed to that live text revision. Each gets one extra event: an empty append from
/// the live revision to the completed one, so a client holding the live body keeps it
/// instead of reading it again. The caller reserves one sequence for each.
pub(super) fn continued_live_texts(
    state: &State,
    changes: &[EntityUpdate],
) -> HashMap<ItemKey, String> {
    let mut seen: HashMap<ItemKey, usize> = HashMap::new();
    let mut appended = HashSet::new();
    for change in changes {
        match change {
            EntityUpdate::ItemChanged { session_id, item } => {
                *seen
                    .entry((session_id.clone(), item.id.clone()))
                    .or_default() += 1
            }
            EntityUpdate::ContentAppended {
                session_id,
                item_id,
                ..
            } => {
                appended.insert((session_id.clone(), item_id.clone()));
            }
            _ => {}
        }
    }
    changes
        .iter()
        .filter_map(|change| {
            let EntityUpdate::ItemChanged { session_id, item } = change else {
                return None;
            };
            let key = (session_id.clone(), item.id.clone());
            // Another change to the same Item in this batch moves its live revision first.
            if !item.completed || item.text.is_empty() || seen[&key] != 1 || appended.contains(&key)
            {
                return None;
            }
            let session = state.sessions.get(session_id)?;
            let previous = session
                .items
                .get(&item.id)
                .and_then(|index| session.detail.items.get(*index))?;
            if previous.completed || previous.text != item.text {
                return None;
            }
            let live = session.live_headers.get(&item.id)?;
            Some((key, live.text.text_ref.revision.clone()))
        })
        .collect()
}

pub(super) fn prepare(
    state: &State,
    store: &HistoryStore,
    changes: Vec<EntityUpdate>,
    overviews: &[(String, String)],
) -> Result<Vec<PreparedEvent>, String> {
    let mut continued = continued_live_texts(state, &changes);
    let appended: HashSet<ItemKey> = changes
        .iter()
        .filter_map(|change| match change {
            EntityUpdate::ContentAppended {
                session_id,
                item_id,
                ..
            } => Some((session_id.clone(), item_id.clone())),
            _ => None,
        })
        .collect();
    let mut pending: HashMap<ItemKey, Option<PendingLive>> = HashMap::new();
    let mut added_sessions = HashSet::new();
    let mut removed_sessions = HashSet::new();
    let mut events = Vec::new();
    for change in changes {
        let update = match &change {
            EntityUpdate::ProviderProfilesChanged {
                profiles: active, ..
            } => EngineUpdate::ProviderProfilesChanged {
                profiles: active.clone(),
            },
            EntityUpdate::ProviderCheckRemoved { provider_instance } => {
                EngineUpdate::ProviderCheckRemoved {
                    provider_instance: provider_instance.clone(),
                }
            }
            EntityUpdate::ProviderCheckChanged { check } => EngineUpdate::ProviderCheckChanged {
                check: check.clone(),
            },
            EntityUpdate::SettingChanged { setting } => EngineUpdate::SettingChanged {
                setting: setting.clone(),
            },
            EntityUpdate::SettingRemoved { key } => {
                EngineUpdate::SettingRemoved { key: key.clone() }
            }
            EntityUpdate::ProjectChanged { project } => EngineUpdate::ProjectChanged {
                project: project.clone(),
            },
            EntityUpdate::ProjectRemoved { project_id } => EngineUpdate::ProjectRemoved {
                project_id: project_id.clone(),
            },
            EntityUpdate::SessionRemoved { session_id } => {
                added_sessions.remove(session_id);
                removed_sessions.insert(session_id.clone());
                EngineUpdate::SessionRemoved {
                    session_id: session_id.clone(),
                }
            }
            EntityUpdate::SessionChanged { session } => {
                removed_sessions.remove(&session.id);
                added_sessions.insert(session.id.clone());
                EngineUpdate::SessionChanged {
                    session: session.clone(),
                }
            }
            EntityUpdate::TurnChanged { session_id, turn } => {
                if !session_exists(state, &added_sessions, &removed_sessions, session_id) {
                    return Err("Turn Session is missing".into());
                }
                let turn = store
                    .read_one_turn(session_id, &turn.id)
                    .map_err(|error| error.message)?;
                EngineUpdate::TurnChanged {
                    session_id: session_id.clone(),
                    turn: Box::new(turn),
                }
            }
            EntityUpdate::ItemChanged { session_id, item } => {
                if !session_exists(state, &added_sessions, &removed_sessions, session_id) {
                    return Err("Item Session is missing".into());
                }
                let header = store
                    .stored_item(
                        session_id,
                        &item.turn_id,
                        &item.id,
                        item.kind,
                        item.completed,
                    )
                    .map_err(|error| error.message)?;
                let key = (session_id.clone(), item.id.clone());
                if !item.completed {
                    let mut revisions = LiveRevisions::new();
                    // The live file revision also fences the file list, so it
                    // changes only with the changes themselves.
                    if let Some(session) = state.sessions.get(session_id)
                        && let Some(previous) = session
                            .items
                            .get(&item.id)
                            .and_then(|index| session.detail.items.get(*index))
                        && !previous.completed
                        && previous.work.as_ref().map(|work| &work.changes)
                            == item.work.as_ref().map(|work| &work.changes)
                        && let Some(current) = session.live_revisions.get(&item.id)
                    {
                        revisions.files = current.files.clone();
                    }
                    let header =
                        history_live::project_live_item(item, &revisions, header, &state.epoch)
                            .map_err(|error| error.message)?;
                    if appended.contains(&key) {
                        pending.insert(
                            key,
                            Some(PendingLive {
                                item: item.clone(),
                                revisions: revisions.clone(),
                                header: header.clone(),
                            }),
                        );
                    }
                    let update = EngineUpdate::ItemChanged {
                        session_id: session_id.clone(),
                        item: Box::new(header.clone()),
                    };
                    let live = PreparedLive {
                        session_id: session_id.clone(),
                        item_id: item.id.clone(),
                        revisions,
                        header,
                    };
                    events.push(PreparedEvent {
                        change: Some(change),
                        update,
                        live: Some(live),
                    });
                    continue;
                }
                if appended.contains(&key) {
                    pending.insert(key.clone(), None);
                }
                if let Some(previous_revision) = continued.remove(&key) {
                    events.push(PreparedEvent {
                        change: None,
                        update: EngineUpdate::ContentAppended {
                            session_id: session_id.clone(),
                            item_id: item.id.clone(),
                            field: ContentField::Text,
                            previous_revision,
                            value: header.text.clone(),
                            fragment: String::new(),
                            trim_start_bytes: 0,
                            output_dropped_bytes: None,
                        },
                        live: None,
                    });
                }
                EngineUpdate::ItemChanged {
                    session_id: session_id.clone(),
                    item: Box::new(header),
                }
            }
            EntityUpdate::RequestChanged {
                session_id,
                request,
            } => {
                if !session_exists(state, &added_sessions, &removed_sessions, session_id) {
                    return Err("Request Session is missing".into());
                }
                let history = store
                    .read_one_request(session_id, &request.turn_id, &request.id)
                    .map_err(|error| error.message)?;
                EngineUpdate::RequestChanged {
                    session_id: session_id.clone(),
                    request: (request.status == RequestStatus::Pending)
                        .then(|| Box::new(request.clone())),
                    history: Box::new(history),
                }
            }
            EntityUpdate::ContentAppended {
                session_id,
                item_id,
                field,
                fragment,
                trim_start_bytes,
            } => {
                if !session_exists(state, &added_sessions, &removed_sessions, session_id) {
                    return Err("Live Session is missing".into());
                }
                if live_fragments::fits_one_piece(fragment) {
                    events.push(append_piece(
                        state,
                        &mut pending,
                        session_id,
                        item_id,
                        *field,
                        fragment.clone(),
                        *trim_start_bytes,
                    )?);
                } else {
                    for (piece, trim_start_bytes) in
                        live_fragments::pieces(fragment, *trim_start_bytes)
                    {
                        events.push(append_piece(
                            state,
                            &mut pending,
                            session_id,
                            item_id,
                            *field,
                            piece.into(),
                            trim_start_bytes,
                        )?);
                    }
                }
                continue;
            }
            EntityUpdate::DraftChanged { draft } => EngineUpdate::DraftChanged {
                draft: draft.clone(),
            },
            EntityUpdate::StorageChanged { storage } => EngineUpdate::StorageChanged {
                storage: storage.clone(),
            },
            EntityUpdate::RuntimeRecoveryChanged { error } => {
                EngineUpdate::RuntimeRecoveryChanged {
                    error: error.clone(),
                }
            }
        };
        events.push(ordinary(change, update));
    }
    for (session_id, turn_id) in overviews {
        let turn = store
            .read_one_turn(session_id, turn_id)
            .map_err(|error| error.message)?;
        events.push(PreparedEvent {
            change: None,
            update: EngineUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn: Box::new(turn),
            },
            live: None,
        });
    }
    Ok(events)
}

fn session_exists(
    state: &State,
    added: &HashSet<String>,
    removed: &HashSet<String>,
    id: &str,
) -> bool {
    added.contains(id) || (!removed.contains(id) && state.sessions.contains_key(id))
}
