use super::{Author, ExternalHistory, ExternalOrigin, ExternalSession, STALE};
use crate::id;
use bytebite_code_contracts::{
    EntityUpdate, Item, ItemKind, ModelSelection, Session, Turn, TurnOrigin, TurnStatus,
};
use std::path::PathBuf;

/// Produce settled history events, never a provider effect or a pending message.
pub(super) fn history_changes(
    entry: &ExternalSession,
    mut history: ExternalHistory,
    project_id: &str,
    workspace: String,
    instance: &str,
    provider: String,
    home: PathBuf,
) -> Result<Vec<EntityUpdate>, String> {
    let session_id = id();
    let selection = ModelSelection {
        provider: provider.clone(),
        model: history.model.take().unwrap_or_else(|| "Unknown".into()),
        effort: None,
        modes: vec![],
    };
    let first = history.messages.first().ok_or(STALE)?.timestamp_ms as f64;
    let mut detail = Session {
        id: session_id.clone(),
        title: entry.title.clone(),
        workspace,
        provider,
        provider_instance: instance.into(),
        provider_config_home: Some(home),
        provider_conversation_reference: None,
        project_id: Some(project_id.into()),
        created_at_ms: first,
        last_activity_at_ms: entry.modified_ms as f64,
        pinned: false,
        unread: false,
        next_model_selection: None,
        next_work_modes: None,
        queue: Default::default(),
        turns: Vec::new(),
        items: Vec::new(),
        requests: Vec::new(),
    };
    let conversation_id = history.conversation_id.clone();
    (detail.turns, detail.items) = messages(&mut history, &session_id, selection, 0, 0)?;
    let mut session = detail.summary();
    session.external_origin = Some(ExternalOrigin {
        conversation_id,
        revision: entry.revision.clone(),
        resumable: entry.resumable,
    });
    session.continuation_unavailable_reason=(!entry.resumable).then(||"Read-only import. ByteBite could not verify safe continuation. Continue in the original client.".into());
    let mut changes = vec![EntityUpdate::SessionChanged { session }];
    changes.extend(events(&session_id, detail.turns, detail.items));
    Ok(changes)
}

pub(super) fn messages(
    history: &mut ExternalHistory,
    session_id: &str,
    selection: ModelSelection,
    first_turn: u32,
    first_item: u32,
) -> Result<(Vec<Turn>, Vec<Item>), String> {
    let mut turns = Vec::new();
    let mut items = Vec::new();
    for (position, message) in history.messages.drain(..).enumerate() {
        let timestamp = message.timestamp_ms as f64;
        let user = message.author == Author::User;
        if user || turns.is_empty() {
            turns.push(Turn {
                native_boundary: None,
                changes: None,
                compaction: None,
                origin: if user {
                    TurnOrigin::User
                } else {
                    TurnOrigin::Provider
                },
                background_task_id: None,
                delegated_task_ids: None,
                automatic_restart_chain: None,
                work_modes: None,
                position: first_turn + turns.len() as u32,
                id: id(),
                session_id: session_id.to_owned(),
                model_selection: selection.clone(),
                resolved_model: None,
                progress: None,
                runtime_mode: "Imported".into(),
                status: TurnStatus::Completed,
                error: None,
                failure_detail: None,
                limit: None,
                limit_continuation: None,
                started_at_ms: timestamp,
                settled_at_ms: Some(timestamp),
            });
        }
        let turn = turns.last_mut().ok_or(STALE)?;
        turn.settled_at_ms = Some(timestamp);
        items.push(Item {
            delegated_task_ids: None,
            child_request: None,
            skills: None,
            attachments: None,
            position: first_item + position as u32,
            completed: true,
            id: id(),
            session_id: session_id.to_owned(),
            turn_id: turn.id.clone(),
            kind: if user {
                ItemKind::UserMessage
            } else {
                ItemKind::AssistantMessage
            },
            text: message.text,
            created_at_ms: timestamp,
            provider_reference: None,
            work: None,
            subagent: None,
            child_item_id: None,
            sender_session_id: None,
            compaction: None,
            inline_compaction: None,
        });
    }
    Ok((turns, items))
}

pub(super) fn events(session_id: &str, turns: Vec<Turn>, items: Vec<Item>) -> Vec<EntityUpdate> {
    let mut changes = Vec::new();
    let mut items = items.into_iter().peekable();
    for turn in turns {
        let turn_id = turn.id.clone();
        changes.push(EntityUpdate::TurnChanged {
            session_id: session_id.to_owned(),
            turn,
        });
        while let Some(item) = items.next_if(|item| item.turn_id == turn_id) {
            changes.push(EntityUpdate::ItemChanged {
                session_id: session_id.to_owned(),
                item,
            });
        }
    }
    changes
}
