mod child;
mod tasks;
use super::{Action, LocalWorkspace, Location, Page, Row, Style};
use crate::history::History;
use bytebite_code_contracts::{
    BackgroundTask, BackgroundTaskKind, HistoryItemCollection, HistoryTextValue, HistoryWindow,
    SubagentOrigin, TaskStatus,
};
pub(super) use tasks::{Header, TaskAction, Watch};

#[derive(Clone, PartialEq)]
pub(super) struct Child {
    pub epoch: String,
    pub parent: String,
    pub item: String,
    pub task: String,
    pub session: String,
}

pub(super) struct ChildHistory {
    pub older: Option<String>,
    pub newer: Option<String>,
}

#[derive(Clone)]
pub(super) enum Detail {
    Child(Child, HistoryWindow),
    Agent(String),
    Task(String),
    Tool { turn: String, item: String },
}

fn detail_link(label: String, style: Style, note: String, target: Detail) -> Row {
    Row::new(label, style)
        .note(note)
        .action(Action::Open(Location::Detail(target)))
}

pub(super) fn load(engine: &LocalWorkspace, id: &str) -> Result<Page, String> {
    let control = engine.read_session_control(id).map_err(|e| e.message)?;
    let summary = control.summary;
    let mut page = Page::new(summary.title);
    page.subtitle = format!("{:?}", summary.latest_turn_status);
    let rows = &mut page.rows;
    let agents = engine
        .read_session_subagent_list(id, HistoryWindow::Latest)
        .map_err(|e| e.message)?;
    if agents.session_id != id || agents.epoch != control.epoch || summary.id != id {
        return Err("The session changed. Refresh to try again.".into());
    }
    rows.push(Row::new("Subagents", Style::Heading));
    if agents.entries.is_empty() {
        rows.push(Row::new("No subagents", Style::Muted))
    }
    for item in &agents.entries {
        let Some(child) = &item.subagent else {
            continue;
        };
        let target = if child.origin == Some(SubagentOrigin::Delegated) {
            let (Some(session), Some(task)) = (&child.child_session_id, &child.task_id) else {
                rows.push(Row::new(&child.title, Style::Agent).note("Unavailable"));
                continue;
            };
            Detail::Child(
                Child {
                    epoch: agents.epoch.clone(),
                    parent: id.to_owned(),
                    item: item.id.clone(),
                    task: task.clone(),
                    session: session.clone(),
                },
                HistoryWindow::Latest,
            )
        } else {
            Detail::Agent(item.id.clone())
        };
        rows.push(detail_link(
            child.title.clone(),
            Style::Agent,
            format!("{:?}", child.state),
            target,
        ));
    }
    if agents.has_older {
        rows.push(Row::new("Only recent subagents are shown.", Style::Muted))
    }
    rows.push(Row::new("Workspace", Style::Heading));
    rows.push(Row::new(summary.workspace, Style::Normal).action(Action::Copy));
    if let Some(checkout) = control.checkout {
        rows.push(
            Row::new(checkout.label, Style::Normal).note(if checkout.is_worktree {
                "Worktree"
            } else if checkout.detached {
                "Detached"
            } else {
                "Branch"
            }),
        );
    }
    rows.push(Row::new("Session details", Style::Heading));
    rows.push(Row::new(summary.provider, Style::Normal).note(summary.provider_instance));
    let model = summary.latest_model_selection;
    rows.push(Row::new(model.model, Style::Normal).note(model.effort.unwrap_or_default()));
    rows.push(Row::new(id, Style::Muted).action(Action::Copy));
    if let Some(parent) = summary.delegated_by {
        rows.push(
            Row::new("Parent session", Style::Normal)
                .action(Action::Session(parent.parent_session_id)),
        );
    } else if let Some(parent) = summary
        .side_chat_parent_id
        .or(summary.created_by_session_id.map(String::from))
    {
        rows.push(Row::new("Parent session", Style::Normal).action(Action::Session(parent)));
    }
    if let Some(fork) = summary.fork {
        rows.push(
            Row::new("Original session", Style::Normal).action(Action::Session(fork.source_id)),
        );
    }
    if !control.pending_requests.is_empty() {
        rows.push(
            Row::new("Pending requests", Style::Normal)
                .note(control.pending_requests.len().to_string()),
        );
    }
    if !summary.queue.entries.is_empty() {
        rows.push(
            Row::new("Queued messages", Style::Normal)
                .note(summary.queue.entries.len().to_string()),
        );
    }
    if let Some(turn) = &control.latest_turn {
        rows.push(
            Row::new("Latest turn", Style::Heading)
                .note(format!("#{}", u64::from(turn.position) + 1)),
        );
        if let Some(progress) = &turn.progress {
            if let Some(context) = progress.context {
                rows.push(
                    Row::new("Context", Style::Normal).note(match context.max_tokens {
                        Some(limit) => format!("{} / {limit} tokens", context.used_tokens),
                        None => format!("{} tokens", context.used_tokens),
                    }),
                );
            }
            if let Some(steps) = &progress.tasks {
                for step in &steps.steps {
                    let status = match step.status {
                        TaskStatus::Pending => "Pending",
                        TaskStatus::InProgress => "In progress",
                        TaskStatus::Completed => "Completed",
                    };
                    rows.push(Row::new(&step.text, Style::Normal).note(status));
                }
            }
        }
        let items = engine
            .read_turn_items(
                id,
                &turn.id,
                HistoryItemCollection::All,
                HistoryWindow::Latest,
            )
            .map_err(|e| e.message)?;
        if items.entries.iter().any(|i| i.work.is_some()) {
            rows.push(Row::new("Recent tools", Style::Heading));
            for item in items.entries.into_iter().rev() {
                let Some(work) = item.work else { continue };
                rows.push(detail_link(
                    work.title.preview,
                    Style::Tool,
                    format!("{:?}", work.status),
                    Detail::Tool {
                        turn: turn.id.clone(),
                        item: item.id,
                    },
                ));
            }
        }
        if items.has_older {
            rows.push(Row::new("Only the latest work is shown.", Style::Muted))
        }
    }
    let tasks = engine
        .read_background_tasks(id)
        .map_err(|e| e.message)?
        .tasks;
    let tasks = tasks.into_iter().filter(|t| {
        t.kind != BackgroundTaskKind::Agent
            && !agents
                .entries
                .iter()
                .any(|entry| t.item_id.as_ref() == Some(&entry.id))
    });
    add_tasks(&mut page, tasks);
    Ok(page)
}

fn add_tasks(page: &mut Page, tasks: impl Iterator<Item = BackgroundTask>) {
    for (index, task) in tasks.enumerate() {
        if index == 0 {
            page.rows.push(Row::new("Background tasks", Style::Heading));
        }
        page.rows.push(detail_link(
            task.short_label.unwrap_or(task.label),
            Style::Tool,
            tasks::status(&task.state),
            Detail::Task(task.id),
        ));
    }
}

fn lines(page: &mut Page, text: &str) {
    for line in text.lines() {
        if page.rows.len() >= 20_000 {
            page.message("Only the first 20,000 rows are shown.");
            break;
        }
        page.source_line(line, String::new());
    }
}

fn body(page: &mut Page, engine: &LocalWorkspace, epoch: &str, id: &str, value: &HistoryTextValue) {
    if value.complete {
        lines(page, &value.preview)
    } else if let Ok(full) = History::expand(engine, epoch, id, value) {
        lines(page, &full.preview)
    } else {
        page.message("Only a preview is available. Refresh to read the current output.");
        lines(page, &value.preview);
    }
}

pub(super) fn detail(engine: &LocalWorkspace, id: &str, target: Detail) -> Result<Page, String> {
    let mut page = Page {
        code: true,
        ..Default::default()
    };
    match target {
        Detail::Task(task) => return tasks::load(engine, id, &task),
        Detail::Child(target, window) => return child::detail(engine, id, target, window),
        Detail::Agent(item) => {
            let agents = engine
                .read_session_subagents(
                    id,
                    HistoryWindow::Around {
                        anchor_id: item.clone(),
                    },
                )
                .map_err(|e| e.message)?;
            let child = agents
                .entries
                .into_iter()
                .find(|row| row.id == item)
                .and_then(|row| row.subagent)
                .ok_or("Subagent unavailable.")?;
            page.title = child.title;
            page.subtitle = format!("{:?}", child.state);
            for (heading, value) in [
                ("Task", child.brief),
                ("Progress", child.progress),
                ("Result", child.result.or(child.last_message)),
                ("Error", child.failure),
            ] {
                if let Some(text) = value {
                    page.rows.push(Row::new(heading, Style::Heading));
                    lines(&mut page, &text);
                }
            }
            let activity = engine
                .read_subagent_activity(id, &item, HistoryWindow::Latest)
                .map_err(|e| e.message)?;
            if !activity.entries.is_empty() {
                page.rows.push(Row::new("Recent activity", Style::Heading));
                for entry in activity.entries {
                    let text = entry.work.as_ref().map(|w| &w.title).unwrap_or(&entry.text);
                    lines(&mut page, &text.preview);
                    if !text.complete {
                        page.message("Preview only.")
                    }
                }
            }
        }
        Detail::Tool { turn, item } => {
            let page_items = engine
                .read_turn_items(
                    id,
                    &turn,
                    HistoryItemCollection::All,
                    HistoryWindow::Around {
                        anchor_id: item.clone(),
                    },
                )
                .map_err(|e| e.message)?;
            let row = page_items
                .entries
                .into_iter()
                .find(|row| row.id == item)
                .ok_or("Tool unavailable.")?;
            let work = row.work.ok_or("Tool details unavailable.")?;
            page.title = work.title.preview.clone();
            page.subtitle = format!("{:?}", work.status);
            if !work.title.complete {
                body(&mut page, engine, &page_items.epoch, id, &work.title)
            }
            if row.text.byte_length != "0" && row.text.preview != work.title.preview {
                page.rows.push(Row::new("Input", Style::Heading));
                body(&mut page, engine, &page_items.epoch, id, &row.text);
            }
            // A tool can start several independent provider tasks. Keep each
            // task addressable by its own durable id, even after its Turn ends.
            match engine.read_background_tasks_for_item(id, &item) {
                Ok(snapshot) if snapshot.session_id == id && snapshot.epoch == page_items.epoch => {
                    add_tasks(
                        &mut page,
                        snapshot.tasks.into_iter().filter(|task| {
                            task.kind != BackgroundTaskKind::Agent
                                && task.item_id.as_ref() == Some(&item)
                                && task.turn_id.as_ref().is_none_or(|origin| origin == &turn)
                        }),
                    );
                }
                _ => page.message("Background task details unavailable. Refresh to retry."),
            }
            if work.output_deleted_at_ms.is_some() {
                page.message("Output deleted.")
            } else if work.output.byte_length != "0" {
                page.rows.push(Row::new("Output", Style::Heading));
                if work.output_dropped_bytes > 0 {
                    page.message(format!(
                        "{} earlier bytes omitted.",
                        work.output_dropped_bytes
                    ))
                }
                body(&mut page, engine, &page_items.epoch, id, &work.output);
            }
            if work.change_count > 0 {
                let changes = engine
                    .read_item_changes(id, &item, HistoryWindow::First)
                    .map_err(|e| e.message)?;
                page.rows.push(Row::new("Changed files", Style::Heading));
                for file in changes.entries {
                    let mut row =
                        Row::new(&file.path.preview, Style::File).note(file.change.preview);
                    if file.path.complete {
                        row.action = Some(Action::Open(Location::File {
                            path: file.path.preview,
                            line: None,
                            end_line: None,
                            column: None,
                        }));
                    }
                    page.rows.push(row);
                }
                if changes.has_newer {
                    page.message("Only the first page is shown.")
                }
            }
        }
    }
    if page.rows.is_empty() {
        page.message("No output available.")
    }
    Ok(page)
}
