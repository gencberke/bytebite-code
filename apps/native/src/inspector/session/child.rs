//! The parent owns the report. Only delegated children have a separate Session.
use super::{Child, ChildHistory, History, LocalWorkspace, Page, Row, Style, lines};
use bytebite_code_contracts::{
    HistoryItem, HistoryItemCollection, HistoryReadErrorCode, HistoryWindow, ItemKind, Subagent,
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
    let available = if let Some(child) = activity {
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
        child.summary.archive.is_none()
    } else {
        false
    };
    worker(move || load(&engine, &parent, target, window, available)).await
}

fn load(
    engine: &LocalWorkspace,
    parent: &str,
    target: Child,
    window: HistoryWindow,
    available: bool,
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
    let mut page = report_page(&report, conversation);
    let show_prompt = conversation || present(&report.brief).is_none();
    let show_reply = conversation || result(&report).is_none();
    let Some(turns) = turns else {
        page.message("The child session is unavailable.");
        return Ok(page);
    };
    page.child_history = Some(ChildHistory {
        selection: target.clone(),
        older: turns.before_cursor.filter(|_| turns.has_older),
        newer: turns.after_cursor.filter(|_| turns.has_newer),
    });
    for turn in turns.entries {
        if show_prompt && let Some(message) = &turn.user_message {
            message_body(
                &mut page,
                engine,
                &target,
                &turn.id,
                message,
                ItemKind::UserMessage,
            )?;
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
            if let Some(agent) = &item.subagent {
                page.rows.push(Row::new(&agent.title, Style::Agent));
                continue;
            }
            activity_item(&mut page, &item);
        }
        if show_reply && let Some(message) = &turn.final_assistant_message {
            message_body(
                &mut page,
                engine,
                &target,
                &turn.id,
                message,
                ItemKind::AssistantMessage,
            )?;
        }
    }
    // Settings alone are not output.
    if page.rows.len() == 1 {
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
    expected: ItemKind,
) -> Result<(), String> {
    if message.session_id != target.session
        || message.turn_id != turn
        || message.kind != expected
        || message.child_item_id.is_some()
    {
        return Err(CHANGED.into());
    }
    let heading = speaker(message, Some(&target.parent)).ok_or(CHANGED)?;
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

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|s| !s.trim().is_empty())
}

fn result(report: &Subagent) -> Option<&str> {
    match report.state {
        SubagentState::Running => None,
        SubagentState::Completed => {
            present(&report.result).or_else(|| present(&report.last_message))
        }
        _ => present(&report.result),
    }
}

fn report_page(report: &Subagent, conversation: bool) -> Page {
    let mut page = Page {
        title: report.title.clone(),
        subtitle: super::list::state_name(report.state).into(),
        code: true,
        ..Default::default()
    };
    let model = present(&report.model);
    let effort = present(&report.effort);
    let role = present(&report.role).filter(|_| report.origin != Some(SubagentOrigin::Delegated));
    page.message(
        [
            present(&report.provider),
            model,
            effort,
            role,
            (model.is_none() && effort.is_none()).then_some("Not reported"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · "),
    );
    for (heading, text) in [
        ("Brief", present(&report.brief).filter(|_| !conversation)),
        (
            "Progress",
            present(&report.last_message)
                .filter(|_| !conversation && report.state == SubagentState::Running),
        ),
        ("Result", result(report).filter(|_| !conversation)),
        ("Failure", present(&report.failure)),
    ] {
        if let Some(text) = text {
            page.rows.push(Row::new(heading, Style::Heading));
            lines(&mut page, text);
        }
    }
    page
}

fn speaker(message: &HistoryItem, parent: Option<&str>) -> Option<&'static str> {
    match message.kind {
        ItemKind::AssistantMessage => Some("Assistant"),
        ItemKind::UserMessage => Some(match message.sender_session_id.as_deref() {
            None => "User",
            Some(sender) if Some(sender) == parent => "From parent session",
            Some(_) => "From another session",
        }),
        _ => None,
    }
}

pub(super) fn provider_page(report: &Subagent, items: &[HistoryItem]) -> Page {
    let mut page = report_page(report, false);
    let mut visible = items
        .iter()
        .filter(|item| item.kind != ItemKind::Reasoning)
        .peekable();
    if visible.peek().is_some() {
        page.rows.push(Row::new("Activity", Style::Heading));
        for item in visible {
            activity_item(&mut page, item);
        }
    } else if page.rows.len() == 1 {
        page.message("No output available.");
    }
    page
}

fn activity_item(page: &mut Page, item: &HistoryItem) {
    if let Some(heading) = speaker(item, None) {
        page.rows.push(Row::new(heading, Style::Heading));
    }
    let text = item.work.as_ref().map_or(&item.text, |w| &w.title);
    lines(page, &text.preview);
    if !text.complete {
        page.message("Preview only.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report() -> Subagent {
        serde_json::from_value(json!({
            "title": "Review", "state": "running", "startedAtMs": 0,
            "role": "Reviewer", "progress": "private tool marker",
            "lastMessage": "Public update"
        }))
        .unwrap()
    }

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
    fn provider_activity_excludes_reasoning_from_display_and_copy_rows() {
        let page = provider_page(
            &report(),
            &[
                message(ItemKind::Reasoning, "hidden sentinel"),
                message(ItemKind::AssistantMessage, "Visible reply"),
            ],
        );
        assert!(page.rows.iter().any(|r| r.text == "Visible reply"));
        assert!(page.rows.iter().any(|r| r.text.contains("Reviewer")));
        assert!(
            !page
                .rows
                .iter()
                .any(|r| r.text.contains("hidden sentinel")
                    || r.text.contains("private tool marker"))
        );
    }

    #[test]
    fn delegated_update_becomes_a_result_only_on_success() {
        let mut child = report();
        child.origin = Some(SubagentOrigin::Delegated);
        let page = report_page(&child, false);
        assert!(
            page.rows
                .windows(2)
                .any(|pair| pair[0].text == "Progress" && pair[1].text == "Public update")
        );
        assert!(
            !page
                .rows
                .iter()
                .any(|r| r.text == "Result" || r.text.contains("Reviewer"))
        );
        child.state = SubagentState::Failed;
        assert!(
            !report_page(&child, false)
                .rows
                .iter()
                .any(|r| r.text == "Result")
        );
        child.state = SubagentState::Completed;
        assert!(
            report_page(&child, false)
                .rows
                .windows(2)
                .any(|pair| pair[0].text == "Result" && pair[1].text == "Public update")
        );
    }

    #[test]
    fn sent_prompts_are_not_attributed_to_the_user() {
        let mut prompt = message(ItemKind::UserMessage, "Follow up");
        assert_eq!(speaker(&prompt, Some("parent")), Some("User"));
        prompt.sender_session_id = Some("parent".into());
        assert_eq!(
            speaker(&prompt, Some("parent")),
            Some("From parent session")
        );
        assert_eq!(
            speaker(&prompt, Some("other")),
            Some("From another session")
        );
    }
}
