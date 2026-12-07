//! What a parent Session shows of its delegated children while they work
//! (GEN-69; session delegation spec, "How a child appears in the parent
//! chat"). A child's latest work becomes its entry's progress, live and
//! never written, as a provider child's progress is. The Requests open in a
//! child Session, with those of its own children, are counted on the
//! parent's summary, so the parent shows them and counts as waiting for the
//! user. They stay the child's Requests: answering one in either Session
//! answers the one Request.
use super::{Engine, State, delegated_tasks, history_canonical, subagents};
use sphyrna_contracts::{ChildRequests, EntityUpdate, Item, SubagentState};

/// What a committed change may show differently in a parent: a child
/// Session whose summary changed (its open Requests) and a child's latest
/// work.
#[derive(Default)]
pub(super) struct ChildChanges {
    summaries: Vec<String>,
    progress: Vec<(String, String)>,
}

impl ChildChanges {
    /// Read before the change commits, from the change alone; Sessions that
    /// were not delegated cost one lookup each.
    pub(super) fn of(state: &State, changes: &[EntityUpdate]) -> Self {
        let mut found = Self::default();
        for change in changes {
            match change {
                EntityUpdate::SessionChanged { session } if session.delegated_by.is_some() => {
                    if !found.summaries.contains(&session.id) {
                        found.summaries.push(session.id.clone());
                    }
                }
                // A provider child's own work inside the child is that child's, not the
                // child Session's progress.
                EntityUpdate::ItemChanged { session_id, item }
                    if item.child_item_id.is_none() && state.running_tasks.of_child(session_id) =>
                {
                    if let Some(progress) = progress(item) {
                        found.progress.retain(|(child, _)| child != session_id);
                        found.progress.push((session_id.clone(), progress));
                    }
                }
                _ => {}
            }
        }
        found
    }
}

/// The progress a child's Item reports: the title of the work it runs.
fn progress(item: &Item) -> Option<String> {
    subagents::progress_line(&item.work.as_ref()?.title)
}

impl Engine {
    /// Show in each parent what its children's committed change made of
    /// them. Runs after the commit, under its hold of the lock; what it
    /// writes is live only.
    pub(super) fn show_delegated_children(&self, state: &mut State, changes: ChildChanges) {
        for (child, progress) in changes.progress {
            if let Err(error) = self.show_progress(state, &child, progress) {
                self.fail_storage_read(state, &error);
                return;
            }
        }
        for child in changes.summaries {
            if let Err(error) = self.show_child_requests(state, &child) {
                self.fail_storage_read(state, &error);
                return;
            }
        }
    }

    /// Each parent's summary counts the tasks it delegated that still run,
    /// after a commit that wrote tasks of theirs: once a parent's own Turn
    /// has ended, its row shows them as background work.
    pub(super) fn show_running_tasks(&self, state: &mut State, mut parents: Vec<String>) {
        parents.sort_unstable();
        parents.dedup();
        let mut changes = vec![];
        for parent in parents {
            let shown = state.running_tasks.shown_for_parent(&parent);
            let Some(session) = state.sessions.get(&parent) else {
                continue;
            };
            if session.summary.running_delegated_tasks == shown {
                continue;
            }
            let mut summary = session.summary.clone();
            summary.running_delegated_tasks = shown;
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        if !changes.is_empty() {
            self.transition(state, changes, None, false);
        }
    }

    /// The child entry of a running task reports the child's latest work.
    fn show_progress(
        &self,
        state: &mut State,
        child: &str,
        progress: String,
    ) -> Result<(), String> {
        let Some(task) = state.running_tasks.task_of_child(child) else {
            return Ok(());
        };
        let (parent, entry) = (task.parent.clone(), task.entry.clone());
        let Some(mut item) = self.entry_item(state, &parent, &entry)? else {
            return Ok(());
        };
        let Some(subagent) = item.subagent.as_mut() else {
            return Ok(());
        };
        if item.completed
            || subagent.state != SubagentState::Running
            || subagent.progress.as_deref() == Some(progress.as_str())
        {
            return Ok(());
        }
        subagent.progress = Some(progress);
        self.transition(
            state,
            vec![EntityUpdate::ItemChanged {
                session_id: parent,
                item,
            }],
            None,
            false,
        );
        Ok(())
    }

    /// The parent's summary counts the child's open Requests and its own
    /// children's, by the child's latest entry.
    fn show_child_requests(&self, state: &mut State, child: &str) -> Result<(), String> {
        let Some(session) = state.sessions.get(child) else {
            return Ok(());
        };
        let Some(lineage) = session.summary.delegated_by.clone() else {
            return Ok(());
        };
        let below = session.summary.child_requests.iter().flatten();
        let requests = session.summary.pending_requests
            + below.clone().map(|child| child.requests).sum::<u32>();
        let questions =
            session.summary.pending_questions + below.map(|child| child.questions).sum::<u32>();
        let Some(parent) = state.sessions.get(&lineage.parent_session_id) else {
            return Ok(());
        };
        let mut shown = parent.summary.child_requests.clone().unwrap_or_default();
        let index = shown.iter().position(|shown| shown.session_id == child);
        match index {
            Some(index)
                if (shown[index].requests, shown[index].questions) == (requests, questions) =>
            {
                return Ok(());
            }
            None if requests == 0 => return Ok(()),
            Some(index) if requests == 0 => {
                shown.remove(index);
            }
            Some(index) => {
                shown[index].requests = requests;
                shown[index].questions = questions;
            }
            None => {
                let item_id = self.child_entry(state, child, &lineage.task_id)?;
                shown.push(ChildRequests {
                    session_id: child.into(),
                    item_id,
                    requests,
                    questions,
                });
            }
        }
        let mut summary = parent.summary.clone();
        summary.child_requests = (!shown.is_empty()).then_some(shown);
        self.transition(
            state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            false,
        );
        Ok(())
    }

    /// The entry a child's open Requests belong to: its running task's, else
    /// the task it was started for.
    fn child_entry(&self, state: &State, child: &str, task_id: &str) -> Result<String, String> {
        if let Some(task) = state.running_tasks.task_of_child(child) {
            return Ok(task.entry.clone());
        }
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        delegated_tasks::by_id(connection, task_id)?
            .map(|task| task.entry_item_id)
            .ok_or_else(|| "The delegated task could not be found".into())
    }

    /// A parent's child entry, live or as saved.
    fn entry_item(&self, state: &State, parent: &str, entry: &str) -> Result<Option<Item>, String> {
        let Some(session) = state.sessions.get(parent) else {
            return Ok(None);
        };
        if let Some(item) = session
            .items
            .get(entry)
            .and_then(|index| session.detail.items.get(*index))
        {
            return Ok(Some(item.clone()));
        }
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        history_canonical::item(connection, entry).map(Some)
    }
}
