//! Session-wide child identities survive transcript paging. Keep only the
//! identity and bounded line excerpts, never full message or output bodies.
use super::{History, HistoryItem, HistoryWindow, LocalWorkspace, child_words};
use bytebite_code_contracts::{BackgroundTaskKind, ItemKind, SubagentOrigin, SubagentState};
use std::collections::HashMap;

const CAPACITY: usize = 500;

pub struct Child {
    pub title: String,
    /// What its provider calls its kind. A delegated child has its title only.
    pub role: Option<String>,
    pub background: bool,
    pub started_at_ms: f64,
    pub ended_at_ms: Option<f64>,
    pub provider: Option<String>,
    pub preview: String,
    pub state: SubagentState,
    pub task: Option<String>,
    sequence: u32,
    pub position: u32,
    turn: String,
    pub delegated: Option<String>,
}

fn excerpt(value: &str) -> String {
    let mut chars = value.chars();
    let mut out: String = chars
        .by_ref()
        .take(160)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

#[derive(Default)]
pub(super) struct Children {
    rows: HashMap<String, Child>,
    first_read: Option<u32>,
    active: usize,
    latest: HashMap<String, String>,
    by_task: HashMap<String, String>,
    running_by_turn: HashMap<String, Vec<String>>,
}

impl Children {
    pub(super) fn read(workspace: &LocalWorkspace, session: &str, epoch: &str) -> Self {
        let mut children = Self::default();
        let mut window = HistoryWindow::Latest;
        let mut edge = None;
        // The priority list selects up to 500 children across all Turns. The
        // engine can stop a page early at the byte cap, even below 100 rows.
        for _ in 0..CAPACITY {
            let Ok(page) = workspace.read_session_subagent_list(session, window) else {
                break;
            };
            if page.session_id != session
                || page.epoch != epoch
                || page.parent_id.as_deref() != Some(session)
                || page.entries.iter().any(|i| {
                    i.session_id != session
                        || i.kind != ItemKind::Subagent
                        || i.subagent.is_none()
                        || edge.is_some_and(|older_than| i.position >= older_than)
                })
            {
                break;
            }
            children.first_read.get_or_insert(page.sequence);
            edge = page.entries.first().map(|item| item.position);
            for item in page
                .entries
                .iter()
                .rev()
                .take(CAPACITY - children.rows.len())
            {
                if !children.record(item, page.sequence) {
                    children.recount();
                    return children;
                }
            }
            if !page.has_older || children.rows.len() == CAPACITY {
                break;
            }
            let Some(cursor) = page.before_cursor.filter(|_| edge.is_some()) else {
                break;
            };
            window = HistoryWindow::Before { cursor };
        }
        children.recount();
        children
    }

    pub(super) fn change(&mut self, item: &HistoryItem, sequence: u32) {
        // The first page fences unseen launches. Later pages fence only
        // their own rows, since a settlement can race the page walk.
        if self.first_read.is_some_and(|s| sequence <= s) || !self.record(item, sequence) {
            return;
        }
        if self.rows.len() > CAPACITY {
            // Evict a superseded task before its newer sibling, even if
            // the earlier task never emitted a terminal state.
            self.recount();
            let oldest = self
                .rows
                .iter()
                .min_by_key(|(id, row)| {
                    let current = row
                        .delegated
                        .as_ref()
                        .is_none_or(|session| self.latest.get(session) == Some(*id));
                    (current, !row.state.is_terminal(), row.position)
                })
                .map(|(id, _)| id.clone())
                .unwrap();
            self.rows.remove(&oldest);
        }
        self.recount();
    }

    fn record(&mut self, item: &HistoryItem, sequence: u32) -> bool {
        let Some(agent) = &item.subagent else {
            return false;
        };
        let delegated = agent
            .child_session_id
            .as_deref()
            .filter(|id| agent.origin == Some(SubagentOrigin::Delegated) && !id.is_empty());
        let mut recount = true;
        if let Some(row) = self.rows.get(&item.id) {
            if sequence <= row.sequence || item.position != row.position || item.turn_id != row.turn
            {
                return false;
            }
            recount = row.state.is_terminal() != agent.state.is_terminal()
                || row.delegated.as_deref() != delegated
                || row.task != agent.task_id;
        }
        let own = agent.origin != Some(SubagentOrigin::Delegated);
        let title = match own {
            true => child_words::title(&agent.title, agent.brief.as_deref()),
            false => agent.title.clone(),
        };
        self.rows.insert(
            item.id.clone(),
            Child {
                sequence,
                position: item.position,
                turn: item.turn_id.clone(),
                delegated: delegated.map(str::to_owned),
                task: agent.task_id.clone(),
                state: agent.state,
                title: excerpt(&title),
                role: (agent.role.as_deref())
                    .filter(|role| own && !role.is_empty())
                    .map(excerpt),
                background: agent.background,
                started_at_ms: agent.started_at_ms,
                ended_at_ms: agent.ended_at_ms,
                provider: agent.provider.clone(),
                preview: child_words::preview(agent).unwrap_or_default(),
            },
        );
        recount
    }

    fn recount(&mut self) {
        self.latest.clear();
        self.by_task.clear();
        for (id, row) in &self.rows {
            if let Some(task) = &row.task {
                self.by_task.insert(task.clone(), id.clone());
            }
            if let Some(session) = &row.delegated
                && self
                    .latest
                    .get(session)
                    .is_none_or(|old| self.rows[old].position < row.position)
            {
                self.latest.insert(session.clone(), id.clone());
            }
        }
        self.active = 0;
        self.running_by_turn.clear();
        for (id, row) in &self.rows {
            if row.state == SubagentState::Running
                && row.delegated.as_ref().is_none_or(|s| self.latest[s] == *id)
            {
                self.active += 1;
                self.running_by_turn
                    .entry(row.turn.clone())
                    .or_default()
                    .push(id.clone());
            }
        }
        for ids in self.running_by_turn.values_mut() {
            ids.sort_unstable_by_key(|id| self.rows[id].position);
        }
    }
}

impl History {
    pub fn child_line(&self, id: &str) -> Option<&Child> {
        self.children.rows.get(id)
    }

    pub fn latest_child(&self, session: &str) -> Option<&str> {
        self.children.latest.get(session).map(String::as_str)
    }

    /// The inspector follows the newest task. An older request must stay a caption.
    pub fn request_child(&self, session: &str, position: u32, title: &str) -> Option<&str> {
        let id = self.latest_child(session)?;
        let row = self.child_line(id)?;
        (row.position < position && row.title == excerpt(title) && row.task.is_some()).then_some(id)
    }

    pub fn current_child(&self, id: &str) -> bool {
        self.child_line(id).is_some_and(|row| {
            row.delegated
                .as_deref()
                .is_none_or(|s| self.latest_child(s) == Some(id))
        })
    }

    pub fn running_children(&self, turn: &str) -> &[String] {
        self.children
            .running_by_turn
            .get(turn)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Deliveries name original tasks, even after a follow-up to the same Session.
    pub fn delivered_children(&self, tasks: &[String]) -> Vec<&str> {
        let mut ids: Vec<_> = tasks
            .iter()
            .filter_map(|task| self.child_for_task(task))
            .collect();
        ids.sort_unstable_by_key(|id| self.children.rows[*id].position);
        ids.dedup();
        ids
    }

    pub fn child_for_task(&self, task: &str) -> Option<&str> {
        self.children.by_task.get(task).map(String::as_str)
    }

    /// Live standalone tasks and running children outside the active Turn.
    pub fn background_counts(&self) -> (usize, usize) {
        let tasks = self
            .tasks
            .headers()
            .iter()
            .filter(|task| {
                task.state.is_live()
                    && task.kind != BackgroundTaskKind::Agent
                    && !task
                        .item_id
                        .as_ref()
                        .is_some_and(|id| self.children.rows.contains_key(id))
            })
            .count();
        let current = self
            .control
            .latest_turn
            .as_ref()
            .filter(|turn| turn.status.is_active())
            .map(|turn| self.running_children(&turn.id).len())
            .unwrap_or_default();
        (tasks, self.children.active - current)
    }

    /// A child may be outside the resident Turn page.
    pub fn carries_child(&self, item: &str) -> bool {
        self.children.rows.contains_key(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::TurnPage;
    use bytebite_code_contracts::{BackgroundTasksSnapshot, EngineEvent, EngineUpdate, TurnStatus};
    use serde_json::json;

    #[test]
    fn counts_only_standalone_work_and_the_latest_child_run_across_turns() {
        let text = json!({"preview":"","complete":true,"byteLength":"0",
            "textRef":{"id":"field","revision":"1"}});
        let control = serde_json::from_value(json!({
            "epoch":"engine","sequence":10,"sessionId":"s","runtimePresent":true,"pendingRequests":[],
            "summary":{"id":"s","title":"Test","workspace":"/test","provider":"test","providerInstance":"test",
                "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
                "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0},
            "latestTurn":{"id":"current","sessionId":"s","position":2,"origin":"user","status":"stopping",
                "startedAtMs":1,"modelProvider":text,"modelId":text,"runtimeMode":text,"itemCount":0,
                "requestCount":0,"noticeCount":0,"planCount":0,"hasUnfinishedContent":false,
                "hasUnfinishedMessageContent":false}
        })).unwrap();
        // The transcript does not contain the originating Turn.
        let turns = serde_json::from_value(json!({"epoch":"engine","sequence":10,"sessionId":"s",
            "entries":[],"hasOlder":false,"hasNewer":true}))
        .unwrap();
        let mut history = History::from_page(
            control,
            TurnPage {
                size: Default::default(),
                cursor: None,
                turns,
                children: vec![],
            },
        );
        let task = |id: &str, kind: &str, item: &str| {
            serde_json::from_value(json!({
                "id":id,"kind":kind,"itemId":item,"label":id,"startedAtMs":0,
                "state":{"kind":"stopping","timedOut":false},"outputRevision":"1","outputWhileRunning":false
            })).unwrap()
        };
        history.tasks.accept(Some(BackgroundTasksSnapshot {
            epoch: "engine".into(),
            session_id: "s".into(),
            sequence: 10,
            tasks: vec![
                task("shell", "command", "work"),
                task("carrier", "other", "first"),
                task("agent", "agent", "unlinked"),
            ],
        }));
        let child = |id: &str, position: u32, turn: &str, session: &str, state: &str| {
            serde_json::from_value::<HistoryItem>(json!({
                "id":id,"sessionId":"s","turnId":turn,"position":position,"kind":"subagent",
                "completed":state != "running","createdAtMs":0,"text":text,
                "subagent":{"state":state,"origin":"delegated","childSessionId":session,"taskId":id,"title":id,"startedAtMs":0}
            })).unwrap()
        };
        let event = |sequence, item| EngineEvent {
            sequence,
            update: EngineUpdate::ItemChanged {
                session_id: "s".into(),
                item: Box::new(item),
            },
        };
        history.children.first_read = Some(10);
        history
            .children
            .record(&child("first", 1, "old", "one", "running"), 12);
        history.children.recount();
        // A later page has already seen a newer state for this one row.
        history.apply(&event(11, child("first", 1, "old", "one", "completed")));
        assert_eq!(history.background_counts(), (1, 1));
        history.apply(&event(12, child("next", 2, "current", "one", "running")));
        assert_eq!(history.background_counts(), (1, 0));
        history.apply(&event(13, child("sibling", 3, "old", "two", "running")));
        assert_eq!(history.background_counts(), (1, 1));
        let mut settled = history.control.latest_turn.clone().unwrap();
        settled.status = TurnStatus::Completed;
        history.apply(&EngineEvent {
            sequence: 14,
            update: EngineUpdate::TurnChanged {
                session_id: "s".into(),
                turn: Box::new(settled),
            },
        });
        assert_eq!(history.background_counts(), (1, 2));
        history.apply(&event(15, child("next", 2, "current", "one", "completed")));
        assert_eq!(history.background_counts(), (1, 1));
        assert!(history.carries_child("next"));
        assert_eq!(history.running_children("old"), &["sibling"]);
        assert!(history.running_children("current").is_empty());
        assert_eq!(history.latest_child("one"), Some("next"));
        assert!(!history.current_child("first"));
        assert_eq!(history.request_child("one", 2, "first"), None);
        assert_eq!(history.request_child("one", 2, "next"), None);
        assert_eq!(history.request_child("one", 3, "first"), None);
        assert_eq!(history.request_child("one", 3, "next"), Some("next"));
        assert_eq!(
            history.delivered_children(&["next".into(), "first".into()]),
            ["first", "next"]
        );
        let mut progress = child("sibling", 3, "old", "two", "running");
        progress.subagent.as_mut().unwrap().last_message = Some("Reading files".into());
        history.apply(&event(16, progress));
        assert_eq!(
            history.child_line("sibling").unwrap().preview,
            "Reading files"
        );
        assert_eq!(history.background_counts(), (1, 1));
        // A stale pre-continuation row must not come back to life when
        // the priority page rolls past the completed continuation.
        for n in 4..=501 {
            let id = format!("finished-{n}");
            history.apply(&event(n + 20, child(&id, n, "later", &id, "completed")));
        }
        assert_eq!(history.background_counts().1, 1);
    }
}
