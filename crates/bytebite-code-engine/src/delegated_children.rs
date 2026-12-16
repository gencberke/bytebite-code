//! What a parent Session shows of its delegated children while they work
//! (GEN-69; session delegation spec, "How a child appears in the parent
//! chat"). A child's latest work becomes its entry's progress, live and
//! never written, as a provider child's progress is. The Requests open in a
//! child Session while its task runs, with those of its own children, are
//! counted on the parent's summary, so the parent shows them and counts as
//! waiting for the user. They stay the child's Requests: answering one in
//! either Session answers the one Request.
use super::{Engine, State, history_canonical, subagents};
use bytebite_code_contracts::{ChildRequests, EntityUpdate, Item, SubagentState};

/// What a committed change may show differently in a parent: a child
/// Session whose summary changed (its open Requests) or that went, and a
/// child's latest work.
#[derive(Default)]
pub(super) struct ChildChanges {
    parents: Vec<String>,
    progress: Vec<(String, String)>,
}

impl ChildChanges {
    /// Read before the change commits, from the change alone; Sessions that
    /// were not delegated cost one lookup each.
    pub(super) fn of(state: &State, changes: &[EntityUpdate]) -> Self {
        let mut found = Self::default();
        for change in changes {
            let parent = match change {
                EntityUpdate::SessionChanged { session } => session
                    .delegated_by
                    .as_ref()
                    .map(|lineage| &lineage.parent_session_id),
                // A deleted child's Requests leave its parent with it.
                EntityUpdate::SessionRemoved { session_id } => state
                    .sessions
                    .get(session_id)
                    .and_then(|session| session.summary.delegated_by.as_ref())
                    .map(|lineage| &lineage.parent_session_id),
                // A provider child's own work inside the child is that child's, not the
                // child Session's progress.
                EntityUpdate::ItemChanged { session_id, item }
                    if item.child_item_id.is_none() && state.running_tasks.of_child(session_id) =>
                {
                    if let Some(progress) = progress(item) {
                        found.progress.retain(|(child, _)| child != session_id);
                        found.progress.push((session_id.clone(), progress));
                    }
                    None
                }
                _ => None,
            };
            if let Some(parent) = parent
                && !found.parents.contains(parent)
            {
                found.parents.push(parent.clone());
            }
        }
        found
    }
}

/// The progress a child's Item reports: the title of the work it runs.
fn progress(item: &Item) -> Option<String> {
    subagents::progress_line(&item.work.as_ref()?.title)
}

/// The open Requests of each child of `parent` whose task still runs, its
/// own children's included, in the order the parent shows them: those it
/// shows first, then new ones. After the task settles, its child's
/// Requests belong to the user's own work there (spec, `task_answer`), and
/// a child that went shows none.
fn child_requests(state: &State, parent: &str) -> Option<Vec<ChildRequests>> {
    let shown = state
        .sessions
        .get(parent)
        .and_then(|session| session.summary.child_requests.as_deref())
        .unwrap_or_default();
    let mut tasks: Vec<_> = state.running_tasks.delegated_by(parent).collect();
    tasks.sort_by_key(|task| {
        (
            shown
                .iter()
                .position(|shown| shown.session_id == task.child)
                .unwrap_or(usize::MAX),
            &task.child,
        )
    });
    let found: Vec<ChildRequests> = tasks
        .into_iter()
        .filter_map(|task| {
            let session = state.sessions.get(&task.child)?;
            let below = session.summary.child_requests.iter().flatten();
            let requests = session.summary.pending_requests
                + below.clone().map(|child| child.requests).sum::<u32>();
            let questions =
                session.summary.pending_questions + below.map(|child| child.questions).sum::<u32>();
            (requests > 0).then(|| ChildRequests {
                session_id: task.child.clone(),
                item_id: task.entry.clone(),
                requests,
                questions,
            })
        })
        .collect();
    (!found.is_empty()).then_some(found)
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
        self.show_running_tasks(state, changes.parents);
    }

    /// Each parent's summary counts the tasks it delegated that still run
    /// and their children's open Requests, after a commit that changed a
    /// task of theirs or a child: once a parent's own Turn has ended, its
    /// row shows the tasks as background work, and a Request open in a
    /// child shows it waiting.
    pub(super) fn show_running_tasks(&self, state: &mut State, mut parents: Vec<String>) {
        parents.sort_unstable();
        parents.dedup();
        let mut changes = vec![];
        for parent in parents {
            let shown = state.running_tasks.shown_for_parent(&parent);
            let requests = child_requests(state, &parent);
            let Some(session) = state.sessions.get(&parent) else {
                continue;
            };
            if session.summary.running_delegated_tasks == shown
                && session.summary.child_requests == requests
            {
                continue;
            }
            let mut summary = session.summary.clone();
            summary.running_delegated_tasks = shown;
            summary.child_requests = requests;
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
        // Most of a child's changes leave its latest work as it was: they are
        // told apart on the live entry, before anything is copied.
        let live = state.sessions.get(&parent).and_then(|session| {
            session
                .items
                .get(&entry)
                .and_then(|index| session.detail.items.get(*index))
        });
        let shows = |item: &Item| {
            item.completed
                || item.subagent.as_ref().is_none_or(|subagent| {
                    subagent.state != SubagentState::Running
                        || subagent.progress.as_deref() == Some(progress.as_str())
                })
        };
        if live.is_some_and(shows) {
            return Ok(());
        }
        let Some(mut item) = (match live {
            Some(item) => Some(item.clone()),
            None => self.saved_entry(state, &parent, &entry)?,
        }) else {
            return Ok(());
        };
        if shows(&item) {
            return Ok(());
        }
        let Some(subagent) = item.subagent.as_mut() else {
            return Ok(());
        };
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

    /// A child entry the parent holds no live copy of, as saved; none while
    /// its parent is gone.
    fn saved_entry(
        &self,
        state: &State,
        parent: &str,
        entry: &str,
    ) -> Result<Option<Item>, String> {
        if !state.sessions.contains_key(parent) {
            return Ok(None);
        }
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        history_canonical::item(connection, entry).map(Some)
    }
}
