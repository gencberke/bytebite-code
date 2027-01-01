//! The parent owns the report. Only delegated children have a separate Session.
use super::{
    Child, ChildHistory, History, LocalWorkspace, Page,
    list::state_name,
    report::{Block, Report, add_call, present, result, whole},
    standing,
};
use crate::tool_run;
use bytebite_code_contracts::{
    HistoryItem, HistoryItemCollection, HistoryReadErrorCode, HistoryWindow, ItemKind,
    SubagentOrigin, SubagentState,
};

const CHANGED: &str = "The subagent changed. Go back and select it again.";

pub(super) async fn detail(
    engine: LocalWorkspace,
    parent: String,
    mut target: Child,
    mut window: HistoryWindow,
) -> Result<Page, String> {
    use super::super::worker;
    if parent != target.parent || parent == target.session {
        return Err(CHANGED.into());
    }
    let reader = engine.clone();
    let session = target.session.clone();
    let activity = worker(move || match reader.read_session_activity(&session) {
        Ok(activity) => Ok(Some(activity)),
        Err(e) if e.code == HistoryReadErrorCode::SessionNotFound => Ok(None),
        Err(e) => Err(e.message),
    })
    .await?;
    let workspace = if let Some(child) = activity {
        let link = child.summary.delegated_by.as_ref().ok_or(CHANGED)?;
        if child.epoch != target.epoch
            || child.session_id != target.session
            || child.summary.id != target.session
            || link.parent_session_id != parent
        {
            return Err(CHANGED.into());
        }
        // A parked panel missed the launch event. Resolve only a changed
        // task against its parent's bounded list before reusing the view.
        if link.task_id != target.task && child.summary.archive.is_none() {
            let mut next = None;
            super::agents::read(engine.clone(), parent.clone(), |epoch, item| {
                if epoch == target.epoch
                    && item.position > target.position
                    && let Some(candidate) = Child::from_item(epoch, &parent, item)
                    && candidate.session == target.session
                    && candidate.task == link.task_id
                {
                    next = Some(candidate);
                }
            })
            .await?;
            target = next.ok_or(CHANGED)?;
            window = HistoryWindow::Latest;
        }
        let summary = child.summary;
        summary.archive.is_none().then_some(summary.workspace)
    } else {
        None
    };
    worker(move || load(&engine, &parent, target, window, workspace)).await
}

fn load(
    engine: &LocalWorkspace,
    parent: &str,
    target: Child,
    window: HistoryWindow,
    workspace: Option<String>,
) -> Result<Page, String> {
    let agents = engine
        .read_session_subagents(
            parent,
            HistoryWindow::Around {
                anchor_id: target.item.clone(),
            },
        )
        .map_err(|e| e.message)?;
    if agents.epoch != target.epoch || agents.session_id != parent {
        return Err(CHANGED.into());
    }
    let item = agents
        .entries
        .into_iter()
        .find(|item| item.id == target.item && item.session_id == parent)
        .ok_or(CHANGED)?;
    let report = (item.subagent.as_ref())
        .filter(|child| {
            child.origin == Some(SubagentOrigin::Delegated)
                && child.task_id.as_ref() == Some(&target.task)
                && child.child_session_id.as_ref() == Some(&target.session)
        })
        .ok_or(CHANGED)?;
    let (known, parent_folder) = standing(engine, parent, &target.epoch, &item)?;
    let turns = if workspace.is_some() {
        let history = engine
            .read_session_history(&target.session, window)
            .map_err(|e| e.message)?;
        if history.session_id != target.session
            || history.epoch != target.epoch
            || history
                .entries
                .iter()
                .any(|t| t.session_id != target.session)
        {
            return Err(CHANGED.into());
        }
        Some(history)
    } else {
        None
    };
    let conversation = turns
        .as_ref()
        .is_some_and(|h| h.has_older || h.has_newer || h.entries.len() > 1);
    let show_prompt = conversation || present(&report.brief).is_none();
    let show_reply = conversation || result(report).is_none();
    let mut work = Vec::new();
    let mut child_history = None;
    let (older, newer) = match &turns {
        Some(turns) => {
            let history = ChildHistory {
                selection: target.clone(),
                older: turns.before_cursor.clone().filter(|_| turns.has_older),
                newer: turns.after_cursor.clone().filter(|_| turns.has_newer),
            };
            let pages = (history.older.is_some(), history.newer.is_some());
            child_history = Some(history);
            pages
        }
        None => {
            work.push(Block::Note("The child session is unavailable.".into()));
            (false, false)
        }
    };
    if older {
        work.push(Block::Older);
    }
    for turn in turns.into_iter().flat_map(|turns| turns.entries) {
        if show_prompt && let Some(message) = &turn.user_message {
            message_body(&mut work, engine, &target, &turn.id, message)?;
        }
        let items = engine
            .read_turn_items(
                &target.session,
                &turn.id,
                HistoryItemCollection::All,
                HistoryWindow::Latest,
            )
            .map_err(|e| e.message)?;
        if items.session_id != target.session
            || items.epoch != target.epoch
            || items.parent_id.as_ref() != Some(&turn.id)
        {
            return Err(CHANGED.into());
        }
        if items.has_older {
            let note = "Open the session to see earlier work.";
            work.push(Block::Note(note.into()));
        }
        for item in items.entries {
            if item.session_id != target.session || item.turn_id != turn.id {
                return Err(CHANGED.into());
            }
            let answer = turn.final_assistant_message.as_ref();
            if item.child_item_id.is_some() || answer.is_some_and(|m| m.id == item.id) {
                continue;
            }
            if let Some(agent) = &item.subagent {
                work.push(Block::Agent {
                    provider: agent.provider.clone(),
                    title: agent.title.clone(),
                    state: agent.state,
                });
            } else if item.kind == ItemKind::AssistantMessage {
                message_body(&mut work, engine, &target, &turn.id, &item)?;
            } else if tool_run::call(&item) {
                add_call(&mut work, item, turn.status.is_active());
            }
        }
        if show_reply && let Some(message) = &turn.final_assistant_message {
            message_body(&mut work, engine, &target, &turn.id, message)?;
        }
    }
    if newer {
        work.push(Block::Newer);
    }
    // The panel opens files of its own Session's folder only.
    let folder = parent_folder.filter(|folder| workspace.as_ref() == Some(folder));
    let source = (target.epoch.as_str(), target.session.as_str());
    Ok(Page {
        title: report.title.clone(),
        subtitle: state_name(report.state).into(),
        child_history,
        report: Some(Report::new(
            (known, folder),
            report,
            source,
            work,
            conversation,
        )),
        ..Default::default()
    })
}

fn message_body(
    work: &mut Vec<Block>,
    engine: &LocalWorkspace,
    target: &Child,
    turn: &str,
    message: &HistoryItem,
) -> Result<(), String> {
    if message.session_id != target.session
        || message.turn_id != turn
        || message.child_item_id.is_some()
    {
        return Err(CHANGED.into());
    }
    let (block, whole) = said(
        engine,
        (target.epoch.as_str(), target.session.as_str()),
        message,
        Some(&target.parent),
    )
    .ok_or(CHANGED)?;
    work.extend(block);
    if !whole {
        let note = "Open the session for the full message.";
        work.push(Block::Note(note.into()));
    }
    Ok(())
}

/// A message, unless it is empty, and whether all of it is there. None for
/// what is not a message.
fn said(
    engine: &LocalWorkspace,
    (epoch, session): (&str, &str),
    message: &HistoryItem,
    parent: Option<&str>,
) -> Option<(Option<Block>, bool)> {
    let from = sender(message, parent)?;
    let value = &message.text;
    let full = (!value.complete && whole(value))
        .then(|| History::expand(engine, epoch, session, value).ok())
        .flatten();
    let complete = value.complete || full.is_some();
    let text = full.map_or_else(|| value.preview.clone(), |full| full.preview);
    let id = message.id.clone();
    let block = (!text.trim().is_empty()).then(|| {
        let text = text.into();
        match message.kind {
            ItemKind::UserMessage => Block::Prompt { id, from, text },
            _ => Block::Reply { id, text },
        }
    });
    Some((block, complete))
}

/// Who a prompt is from, if not from the user. None for what is not a message.
fn sender(message: &HistoryItem, parent: Option<&str>) -> Option<Option<&'static str>> {
    match message.kind {
        ItemKind::AssistantMessage => Some(None),
        ItemKind::UserMessage => Some(message.sender_session_id.as_deref().map(|sender| {
            if Some(sender) == parent {
                "From parent session"
            } else {
                "From another session"
            }
        })),
        _ => None,
    }
}

/// What a provider's own subagent did, which its parent's Session keeps.
pub(super) fn provider_page(
    engine: &LocalWorkspace,
    parent: &str,
    epoch: &str,
    child: &HistoryItem,
    items: Vec<HistoryItem>,
) -> Result<Page, String> {
    let standing = standing(engine, parent, epoch, child)?;
    let child = child.subagent.as_ref().ok_or("Subagent unavailable.")?;
    let active = child.state == SubagentState::Running;
    let source = (epoch, parent);
    let work = provider_work(items, active, |item| said(engine, source, item, None));
    Ok(Page {
        title: child.title.clone(),
        subtitle: state_name(child.state).into(),
        report: Some(Report::new(standing, child, source, work, false)),
        ..Default::default()
    })
}

fn provider_work(
    items: Vec<HistoryItem>,
    active: bool,
    said: impl Fn(&HistoryItem) -> Option<(Option<Block>, bool)>,
) -> Vec<Block> {
    let mut work = Vec::new();
    for item in items {
        if tool_run::call(&item) {
            add_call(&mut work, item, active);
        } else if let Some((block, whole)) = said(&item) {
            work.extend(block);
            if !whole {
                work.push(Block::Note(
                    "Only the start of this message is shown.".into(),
                ));
            }
        }
    }
    work
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn message(kind: ItemKind, text: &str) -> HistoryItem {
        serde_json::from_value(json!({
            "id": text, "sessionId": "s", "turnId": "t", "position": 1,
            "kind": kind, "completed": true, "createdAtMs": 1,
            "text": {"preview": text, "complete": true, "byteLength": text.len().to_string(),
                     "textRef": {"id": "field", "revision": "1"}}
        }))
        .unwrap()
    }

    #[test]
    fn reasoning_never_reaches_the_page_of_a_subagent() {
        let folder = tempfile::tempdir().unwrap();
        let engine = LocalWorkspace::fixture(folder.path());
        let items = vec![
            message(ItemKind::Reasoning, "hidden sentinel"),
            message(ItemKind::AssistantMessage, "Visible reply"),
        ];
        let work = provider_work(items, false, |item| {
            said(&engine, ("epoch", "s"), item, None)
        });
        let reply = Block::Reply {
            id: "Visible reply".into(),
            text: "Visible reply".into(),
        };
        assert_eq!(work, [reply]);
    }

    #[test]
    fn sent_prompts_are_not_attributed_to_the_user() {
        let mut prompt = message(ItemKind::UserMessage, "Follow up");
        assert_eq!(sender(&prompt, Some("parent")), Some(None));
        prompt.sender_session_id = Some("parent".into());
        assert_eq!(
            sender(&prompt, Some("parent")),
            Some(Some("From parent session"))
        );
        assert_eq!(
            sender(&prompt, Some("other")),
            Some(Some("From another session"))
        );
    }
}
