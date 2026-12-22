use super::{Author, ExternalHistory, ExternalOrigin, ExternalSession, STALE};
use crate::id;
use bytebite_code_contracts::{
    EntityUpdate, Item, ItemKind, ModelSelection, Session, Turn, TurnOrigin, TurnStatus,
};
use std::path::PathBuf;

/// Produce settled history events, never a provider effect or a pending message.
pub(super) fn history_changes(
    entry: &ExternalSession,
    history: ExternalHistory,
    project_id: &str,
    workspace: String,
    instance: &str,
    provider: String,
    home: PathBuf,
) -> Result<Vec<EntityUpdate>, String> {
    let session_id = id();
    let selection = ModelSelection {
        provider: provider.clone(),
        model: history.model.unwrap_or_else(|| "Unknown".into()),
        effort: None,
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
    for (position, message) in history.messages.into_iter().enumerate() {
        let timestamp = message.timestamp_ms as f64;
        let user = message.author == Author::User;
        if user || detail.turns.is_empty() {
            detail.turns.push(Turn {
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
                position: detail.turns.len() as u32,
                id: id(),
                session_id: session_id.clone(),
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
        let turn = detail.turns.last_mut().ok_or(STALE)?;
        turn.settled_at_ms = Some(timestamp);
        detail.items.push(Item {
            delegated_task_ids: None,
            child_request: None,
            skills: None,
            attachments: None,
            position: position as u32,
            completed: true,
            id: id(),
            session_id: session_id.clone(),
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
        });
    }
    let mut session = detail.summary();
    session.external_origin = Some(ExternalOrigin {
        conversation_id: history.conversation_id,
        revision: entry.revision.clone(),
        resumable: entry.resumable,
    });
    session.continuation_unavailable_reason=(!entry.resumable).then(||"Read-only import. ByteBite could not verify safe continuation. Continue in the original client.".into());
    let mut changes = vec![EntityUpdate::SessionChanged { session }];
    let mut items = detail.items.into_iter().peekable();
    for turn in detail.turns {
        let turn_id = turn.id.clone();
        changes.push(EntityUpdate::TurnChanged {
            session_id: session_id.clone(),
            turn,
        });
        while let Some(item) = items.next_if(|item| item.turn_id == turn_id) {
            changes.push(EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            });
        }
    }
    Ok(changes)
}
