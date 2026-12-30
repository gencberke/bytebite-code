//! One selected delegated child. Its report lives in the parent, its
//! conversation and work belong to the child's own Session.
use super::{Child, ChildHistory, History, LocalWorkspace, Page, Row, Style, lines};
use bytebite_code_contracts::{
    HistoryItem, HistoryItemCollection, HistoryReadErrorCode, HistoryWindow, ItemKind,
    SubagentOrigin,
};

const CHANGED: &str = "The subagent changed. Go back and select it again.";

pub(super) fn detail(
    engine: &LocalWorkspace,
    parent: &str,
    target: Child,
    window: HistoryWindow,
) -> Result<Page, String> {
    if parent != target.parent || parent == target.session {
        return Err(CHANGED.into());
    }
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
    let report = agents
        .entries
        .into_iter()
        .find(|item| item.id == target.item && item.session_id == parent)
        .and_then(|item| item.subagent)
        .filter(|child| {
            child.origin == Some(SubagentOrigin::Delegated)
                && child.task_id.as_ref() == Some(&target.task)
                && child.child_session_id.as_ref() == Some(&target.session)
        })
        .ok_or(CHANGED)?;
    let mut page = Page {
        title: report.title,
        subtitle: format!("{:?}", report.state),
        code: true,
        ..Default::default()
    };
    let settings = [report.provider, report.model, report.effort, report.role]
        .into_iter()
        .flatten()
        .filter(|v| !v.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if !settings.is_empty() {
        page.message(settings);
    }
    // A later delegation to this child can change its latest task ID.
    // The selected parent entry above owns the historical task identity.
    let available = match engine.read_session_activity(&target.session) {
        Ok(child)
            if child.epoch == target.epoch
                && child.session_id == target.session
                && child.summary.id == target.session
                && child
                    .summary
                    .delegated_by
                    .as_ref()
                    .is_some_and(|d| d.parent_session_id == parent) =>
        {
            child.summary.archive.is_none()
        }
        Ok(_) => return Err(CHANGED.into()),
        Err(e) if e.code == HistoryReadErrorCode::SessionNotFound => false,
        Err(e) => return Err(e.message),
    };
    let turns = if available {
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
    let show_prompt = conversation || report.brief.is_none();
    let show_reply = conversation || (report.result.is_none() && report.last_message.is_none());
    for (heading, text) in [
        ("Task", report.brief.filter(|_| !conversation)),
        ("Progress", report.progress),
        (
            "Result",
            report
                .result
                .or(report.last_message)
                .filter(|_| !conversation),
        ),
        ("Error", report.failure),
    ] {
        if let Some(text) = text {
            page.rows.push(Row::new(heading, Style::Heading));
            lines(&mut page, &text);
        }
    }
    let Some(turns) = turns else {
        page.message("The child session is unavailable.");
        return Ok(page);
    };
    page.child_history = Some(ChildHistory {
        older: turns.before_cursor.filter(|_| turns.has_older),
        newer: turns.after_cursor.filter(|_| turns.has_newer),
    });
    for turn in turns.entries {
        if show_prompt && let Some(message) = &turn.user_message {
            message_body(&mut page, engine, &target, &turn.id, message, "User")?;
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
            page.message("Open the session to see earlier work.");
        }
        for item in items.entries {
            if item.session_id != target.session || item.turn_id != turn.id {
                return Err(CHANGED.into());
            }
            // Never expose reasoning from a collapsed or hidden transcript.
            if matches!(
                item.kind,
                ItemKind::Reasoning | ItemKind::UserMessage | ItemKind::Notice | ItemKind::Plan
            ) || item.child_item_id.is_some()
                || turn
                    .final_assistant_message
                    .as_ref()
                    .is_some_and(|m| m.id == item.id)
            {
                continue;
            }
            if let Some(agent) = item.subagent {
                page.rows.push(Row::new(agent.title, Style::Agent));
                continue;
            }
            let text = item.work.as_ref().map_or(&item.text, |w| &w.title);
            lines(&mut page, &text.preview);
            if !text.complete {
                page.message("Preview only.");
            }
        }
        if show_reply && let Some(message) = &turn.final_assistant_message {
            message_body(&mut page, engine, &target, &turn.id, message, "Assistant")?;
        }
    }
    if page.rows.is_empty() {
        page.message("No output available.");
    }
    Ok(page)
}

fn message_body(
    page: &mut Page,
    engine: &LocalWorkspace,
    target: &Child,
    turn: &str,
    message: &HistoryItem,
    heading: &str,
) -> Result<(), String> {
    if message.session_id != target.session || message.turn_id != turn {
        return Err(CHANGED.into());
    }
    page.rows.push(Row::new(heading, Style::Heading));
    let text = &message.text;
    if !text.complete
        && text
            .byte_length
            .parse::<usize>()
            .is_ok_and(|n| n <= 64 * 1024)
        && let Ok(full) = History::expand(engine, &target.epoch, &target.session, text)
    {
        lines(page, &full.preview);
    } else {
        lines(page, &text.preview);
        if !text.complete {
            page.message("Open the session for the full message.");
        }
    }
    Ok(())
}
