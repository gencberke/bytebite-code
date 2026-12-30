pub(super) mod agents;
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
    pub position: u32,
}

pub(super) struct ChildHistory {
    pub older: Option<String>,
    pub newer: Option<String>,
}

#[derive(Clone)]
pub(super) enum Detail {
    Child(Child, HistoryWindow),
    Agent { epoch: String, item: String },
    Task(String),
    Tool { turn: String, item: String },
}

fn detail_link(label: String, style: Style, note: String, target: Detail) -> Row {
    Row::new(label, style)
        .note(note)
        .action(Action::Open(Location::Detail(target)))
}

impl Child {
    pub(super) fn from_item(
        epoch: &str,
        parent: &str,
        item: &bytebite_code_contracts::HistoryItem,
    ) -> Option<Self> {
        let child = item.subagent.as_ref()?;
        let session = child.child_session_id.as_deref()?;
        let task = child.task_id.as_deref()?;
        if child.origin != Some(SubagentOrigin::Delegated)
            || item.session_id != parent
            || session == parent
            || session.is_empty()
            || task.is_empty()
        {
            return None;
        }
        Some(Self {
            epoch: epoch.into(),
            parent: parent.into(),
            item: item.id.clone(),
            session: session.into(),
            task: task.into(),
            position: item.position,
        })
    }
}

pub(super) async fn load(engine: LocalWorkspace, id: String) -> Result<Page, String> {
    let mut links = Vec::new();
    let agents = agents::read(engine.clone(), id.clone(), true, |epoch, item| {
        let Some(child) = &item.subagent else { return };
        let target = if child.origin == Some(SubagentOrigin::Delegated) {
            let Some(target) = Child::from_item(epoch, &id, item) else {
                links.push(Row::new(&child.title, Style::Agent).note("Unavailable"));
                return;
            };
            Detail::Child(target, HistoryWindow::Latest)
        } else {
            Detail::Agent {
                epoch: epoch.into(),
                item: item.id.clone(),
            }
        };
        links.push(detail_link(
            child.title.clone(),
            Style::Agent,
            format!("{:?}", child.state),
            target,
        ));
    })
    .await?;
    super::worker(move || load_session(&engine, &id, agents, links)).await
}

fn load_session(
    engine: &LocalWorkspace,
    id: &str,
    agents: agents::AgentSummary,
    links: Vec<Row>,
) -> Result<Page, String> {
    let control = engine.read_session_control(id).map_err(|e| e.message)?;
    let summary = control.summary;
    if agents.epoch != control.epoch || summary.id != id {
        return Err("The session changed. Refresh to try again.".into());
    }
    let mut page = Page::new(summary.title);
    page.subtitle = format!("{:?}", summary.latest_turn_status);
    let rows = &mut page.rows;
    rows.push(Row::new("Subagents", Style::Heading));
    if links.is_empty() {
        rows.push(Row::new("No subagents", Style::Muted))
    }
    rows.extend(links.into_iter().rev());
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
            && !t
                .item_id
                .as_ref()
                .is_some_and(|id| agents.items.contains(id))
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
        Detail::Agent { epoch, item } => {
            let agents = engine
                .read_session_subagents(
                    id,
                    HistoryWindow::Around {
                        anchor_id: item.clone(),
                    },
                )
                .map_err(|e| e.message)?;
            if agents.epoch != epoch || agents.session_id != id {
                return Err("Subagent unavailable.".into());
            }
            let child = agents
                .entries
                .into_iter()
                .find(|row| row.id == item && row.session_id == id)
                .and_then(|row| row.subagent)
                .filter(|child| child.origin != Some(SubagentOrigin::Delegated))
                .ok_or("Subagent unavailable.")?;
            let activity = engine
                .read_subagent_activity(id, &item, HistoryWindow::Latest)
                .map_err(|e| e.message)?;
            if activity.session_id != id
                || activity.epoch != agents.epoch
                || activity.parent_id.as_ref() != Some(&item)
                || activity
                    .entries
                    .iter()
                    .any(|row| row.session_id != id || row.child_item_id.as_ref() != Some(&item))
            {
                return Err("Subagent unavailable.".into());
            }
            return Ok(child::provider_page(&child, &activity.entries));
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
