pub(super) mod agents;
mod child;
pub(super) mod list;
pub mod marks;
pub(super) mod report;
mod tasks;
use super::{LocalWorkspace, Page};
use crate::history::History;
use bytebite_code_contracts::{HistoryItem, HistoryWindow, SubagentOrigin};
pub(crate) use list::effort_name;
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
    pub selection: Child,
    pub older: Option<String>,
    pub newer: Option<String>,
}

#[derive(Clone, PartialEq)]
pub(super) enum Detail {
    Child(Child, HistoryWindow),
    Agent { epoch: String, item: String },
    Task(String),
}

impl Child {
    pub(super) fn from_item(epoch: &str, parent: &str, item: &HistoryItem) -> Option<Self> {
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
    let mut entries = Vec::new();
    let agents = agents::read(engine.clone(), id.clone(), |epoch, item| {
        entries.extend(list::Entry::new(epoch, &id, item));
    })
    .await?;
    entries.reverse();
    super::worker(move || {
        let (listed, _) = listed(&engine, &id, &agents.epoch, entries)?;
        let mut page = Page::new("Subagents");
        page.agent_changes = agents.changes;
        page.agents = Some(listed);
        Ok(page)
    })
    .await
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

/// Children with what the parent knows of their requests and stops, and the
/// folder that the parent works in.
fn listed(
    engine: &LocalWorkspace,
    id: &str,
    epoch: &str,
    entries: Vec<list::Entry>,
) -> Result<(list::Agents, String), String> {
    let control = engine.read_session_control(id).map_err(|e| e.message)?;
    if epoch != control.epoch || control.summary.id != id {
        return Err("The session changed. Refresh to try again.".into());
    }
    let tasks = engine
        .read_background_tasks(id)
        .map_err(|e| e.message)?
        .tasks;
    let agents = list::Agents::new(entries, &control, &tasks);
    Ok((agents, control.summary.workspace))
}

/// The same for the one child whose page is open.
fn standing(
    engine: &LocalWorkspace,
    parent: &str,
    epoch: &str,
    item: &HistoryItem,
) -> Result<(list::Agents, Option<String>), String> {
    let entry = list::Entry::new(epoch, parent, item).ok_or("Subagent unavailable.")?;
    let (agents, workspace) = listed(engine, parent, epoch, vec![entry])?;
    Ok((agents, Some(workspace)))
}

pub(super) async fn detail(
    engine: LocalWorkspace,
    id: String,
    target: Detail,
) -> Result<Page, String> {
    use super::worker;
    match target {
        Detail::Task(task) => worker(move || tasks::load(&engine, &id, &task)).await,
        Detail::Child(target, window) => child::detail(engine, id, target, window).await,
        Detail::Agent { epoch, item } => worker(move || provider(&engine, &id, epoch, item)).await,
    }
}

fn provider(
    engine: &LocalWorkspace,
    id: &str,
    epoch: String,
    item: String,
) -> Result<Page, String> {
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
        .filter(|row| {
            (row.subagent.as_ref())
                .is_some_and(|child| child.origin != Some(SubagentOrigin::Delegated))
        })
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
    child::provider_page(engine, id, &epoch, &child, activity.entries)
}
