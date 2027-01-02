use super::super::worker;
use super::LocalWorkspace;
use bytebite_code_contracts::{HistoryItem, HistoryWindow, SubagentOrigin, SubagentState};

/// The task and subagent sections share a single bounded read. One provider
/// task can be the carrier of a child and must not be offered as a second job.
#[derive(Clone)]
pub struct AgentLine {
    pub item: String,
    pub title: String,
    /// Its own provider, when it runs on another one than its parent.
    pub provider: Option<String>,
    pub state: SubagentState,
    pub background: bool,
    pub started_at_ms: f64,
    pub ended_at_ms: Option<f64>,
}

#[derive(Default)]
pub struct AgentSummary {
    pub changes: AgentChanges,
    pub epoch: String,
    pub label: String,
    pub active: bool,
    pub items: std::collections::HashSet<String>,
    /// The children in launch order.
    pub children: Vec<AgentLine>,
}

/// Launch order covers every entry, including superseded ones with no
/// visible link. Progress does not affect the list or background count.
#[derive(Default, Clone, Copy)]
pub struct AgentChanges {
    newest: Option<u32>,
}

impl AgentChanges {
    pub fn changed(
        &mut self,
        parent: &str,
        events: &[bytebite_code_contracts::EngineEvent],
    ) -> bool {
        let mut changed = false;
        for event in events {
            if let bytebite_code_contracts::EngineUpdate::ItemChanged { session_id, item } =
                &event.update
                && session_id == parent
                && item.session_id == parent
                && item.subagent.is_some()
            {
                if self.newest.is_none_or(|n| item.position > n) {
                    self.newest = Some(item.position);
                    changed = true;
                } else if item.completed {
                    changed = true;
                }
            }
        }
        changed
    }
}

pub(in crate::inspector) async fn read(
    engine: LocalWorkspace,
    id: String,
    mut visit: impl FnMut(&str, &HistoryItem),
) -> Result<AgentSummary, String> {
    // Own pagination in the panel task. Closing it can leave at most the
    // current page on the blocking pool, never a scan of the remaining pages.
    let page = |window| {
        let engine = engine.clone();
        let id = id.clone();
        worker(move || {
            engine
                .read_session_subagent_list(&id, window)
                .map_err(|e| e.message)
        })
    };
    let mut items = page(HistoryWindow::Latest).await?;
    let mut seen = std::collections::HashSet::new();
    let mut summary = AgentSummary {
        epoch: items.epoch.clone(),
        ..Default::default()
    };
    let mut edge = None;
    let (mut active, mut done) = (0, 0);
    loop {
        if items.session_id != id
            || items.epoch != summary.epoch
            || items.parent_id.as_deref() != Some(&id)
            || (items.has_older && items.entries.is_empty())
        {
            return Err("Subagents unavailable".into());
        }
        for item in items.entries.iter().rev() {
            if item.session_id != id || edge.is_some_and(|position| item.position >= position) {
                return Err("Subagents unavailable".into());
            }
            edge = Some(item.position);
            let Some(child) = &item.subagent else {
                continue;
            };
            summary.changes.newest.get_or_insert(item.position);
            summary.items.insert(item.id.clone());
            if child.origin == Some(SubagentOrigin::Delegated)
                && let Some(session) = child.child_session_id.as_deref().filter(|s| !s.is_empty())
                && !seen.insert(session.to_owned())
            {
                continue;
            }
            visit(&summary.epoch, item);
            summary.children.push(AgentLine {
                item: item.id.clone(),
                title: if child.origin == Some(SubagentOrigin::Delegated) {
                    child.title.clone()
                } else {
                    super::list::title(&child.title, child.brief.as_deref())
                },
                provider: child.provider.clone(),
                state: child.state,
                background: child.background,
                started_at_ms: child.started_at_ms,
                ended_at_ms: child.ended_at_ms,
            });
            if child.state.is_terminal() {
                done += 1
            } else {
                active += 1
            }
        }
        // The engine bounds the priority list to 500 children. An older page
        // can still contain a running child that blocks a CLI handoff.
        if !items.has_older {
            break;
        }
        let cursor = items.before_cursor.ok_or("Subagents unavailable")?;
        items = page(HistoryWindow::Before { cursor }).await?;
    }
    summary.children.reverse();
    let counts = match (active, done) {
        (0, 0) => return Ok(summary),
        (0, done) => format!("{done} done"),
        (active, 0) => format!("{active} active"),
        _ => format!("{active} active · {done} done"),
    };
    summary.label = counts;
    summary.active = active > 0;
    Ok(summary)
}
