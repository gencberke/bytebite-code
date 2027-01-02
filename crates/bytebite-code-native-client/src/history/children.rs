//! Session-wide child identities survive transcript paging. Keep only the
//! identity and bounded line excerpts, never full message or output bodies.
use super::{
    History, HistoryItem, HistoryItemCollection, HistoryPage, HistoryWindow, LocalWorkspace,
    TurnOverview, child_words,
};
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

impl Child {
    fn project(item: &HistoryItem, sequence: u32) -> Option<Self> {
        if item.kind != ItemKind::Subagent || item.child_item_id.is_some() {
            return None;
        }
        let agent = item.subagent.as_ref()?;
        let delegated = agent
            .child_session_id
            .as_deref()
            .filter(|id| agent.origin == Some(SubagentOrigin::Delegated) && !id.is_empty());
        let own = agent.origin != Some(SubagentOrigin::Delegated);
        let title = match own {
            true => child_words::title(&agent.title, agent.brief.as_deref()),
            false => agent.title.clone(),
        };
        Some(Self {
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
            provider: agent.provider.as_deref().map(excerpt),
            preview: agent
                .progress
                .as_deref()
                .filter(|s| agent.state == SubagentState::Running && !s.trim().is_empty())
                .or_else(|| {
                    agent
                        .last_message
                        .as_deref()
                        .filter(|_| agent.state == SubagentState::Running)
                })
                .map(child_words::plain_line)
                .unwrap_or_default(),
        })
    }
}

/// Projected off the UI thread. A short Turn needs no extra read. When its
/// Items have another page, read just missing launches, never child output.
#[derive(Default)]
pub(super) struct Launches(Vec<(String, Child)>);

impl Launches {
    pub(super) fn include(&mut self, items: &HistoryPage<HistoryItem>) {
        for item in &items.entries {
            if let Some(child) = Child::project(item, items.sequence) {
                self.0.push((item.id.clone(), child));
            }
        }
    }

    pub(super) fn missing(
        &mut self,
        workspace: &LocalWorkspace,
        turn: &TurnOverview,
        items: &HistoryPage<HistoryItem>,
    ) {
        let have = items
            .entries
            .iter()
            .filter(|item| item.kind == ItemKind::Subagent && item.child_item_id.is_none())
            .count();
        if turn.launch_count.unwrap_or(0) as usize <= have {
            return;
        }
        self.walk(turn, items, |window| {
            workspace
                .read_turn_items(
                    &turn.session_id,
                    &turn.id,
                    HistoryItemCollection::Launches,
                    window,
                )
                .ok()
        });
    }

    pub(super) fn walk(
        &mut self,
        turn: &TurnOverview,
        items: &HistoryPage<HistoryItem>,
        mut read: impl FnMut(HistoryWindow) -> Option<HistoryPage<HistoryItem>>,
    ) {
        let mut window = HistoryWindow::Latest;
        let mut edge = None;
        // Failure leaves an incomplete count. The Turn still opens and can retry.
        while self.0.len() < CAPACITY {
            let Some(page) = read(window) else {
                break;
            };
            if page.epoch != items.epoch
                || page.session_id != turn.session_id
                || page.parent_id.as_deref() != Some(turn.id.as_str())
                || page.entries.is_empty()
                || page
                    .entries
                    .windows(2)
                    .any(|pair| pair[0].position >= pair[1].position)
                || page.entries.iter().any(|item| {
                    item.turn_id != turn.id
                        || item.session_id != turn.session_id
                        || item.kind != ItemKind::Subagent
                        || item.subagent.is_none()
                        || item.child_item_id.is_some()
                        || edge.is_some_and(|position| item.position >= position)
                })
            {
                break;
            }
            edge = page.entries.first().map(|item| item.position);
            for item in page.entries.iter().rev().take(CAPACITY - self.0.len()) {
                if let Some(child) = Child::project(item, page.sequence) {
                    self.0.push((item.id.clone(), child));
                }
            }
            let Some(cursor) = page.before_cursor.filter(|_| page.has_older) else {
                break;
            };
            window = HistoryWindow::Before { cursor };
        }
    }
}

#[derive(Default)]
pub(super) struct Children {
    older: HashMap<String, Child>,
    rows: HashMap<String, Child>,
    first_read: Option<u32>,
    working: Vec<String>,
    /// A partial read must never be mistaken for a complete empty list.
    unread: bool,
    latest: HashMap<String, String>,
    by_task: HashMap<String, String>,
    running_by_turn: HashMap<String, Vec<String>>,
    /// A follow-up supersedes the child in the inspector, never its original launch.
    launches: HashMap<String, Vec<String>>,
}

impl Children {
    pub(super) fn read(workspace: &LocalWorkspace, session: &str, epoch: &str) -> Self {
        let mut children = Self {
            unread: true,
            ..Self::default()
        };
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
                children.unread = page.has_older;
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

    pub(super) fn change(
        &mut self,
        item: &HistoryItem,
        sequence: u32,
        resident: impl Fn(&str) -> bool,
    ) {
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
            if let Some(row) = self.rows.remove(&oldest)
                && resident(&row.turn)
            {
                self.remember(oldest, row);
            }
        }
        self.recount();
    }

    fn record(&mut self, item: &HistoryItem, sequence: u32) -> bool {
        let known = self.row(&item.id);
        if known.is_some_and(|row| {
            sequence <= row.sequence || item.position != row.position || item.turn_id != row.turn
        }) {
            return false;
        }
        let Some(child) = Child::project(item, sequence) else {
            return false;
        };
        let recount = self.rows.get(&item.id).is_none_or(|row| {
            row.state.is_terminal() != child.state.is_terminal()
                || row.delegated != child.delegated
                || row.task != child.task
        });
        self.older.remove(&item.id);
        self.rows.insert(item.id.clone(), child);
        recount
    }

    fn row(&self, id: &str) -> Option<&Child> {
        self.rows.get(id).or_else(|| self.older.get(id))
    }

    /// Outside the Session list a line is still part of its loaded Turn.
    /// It must not change the active task, counts or the composer's marks.
    fn remember(&mut self, id: String, row: Child) -> bool {
        if let Some(current) = self.rows.get_mut(&id) {
            if row.sequence <= current.sequence {
                return false;
            }
            *current = row;
        } else {
            if self
                .older
                .get(&id)
                .is_some_and(|known| known.sequence >= row.sequence)
                || (self.older.len() >= CAPACITY && !self.older.contains_key(&id))
            {
                return false;
            }
            self.older.insert(id, row);
        }
        true
    }

    pub(super) fn include(&mut self, launches: Launches) {
        let mut changed = false;
        for (id, child) in launches.0 {
            changed |= self.remember(id, child);
        }
        if changed {
            self.recount();
        }
    }

    pub(super) fn forget(&mut self, turn: &str) {
        let Some(ids) = self.launches.get_mut(turn) else {
            return;
        };
        ids.retain(|id| {
            if let Some(removed) = self.older.remove(id) {
                if let Some(task) = removed.task {
                    self.by_task.remove(&task);
                }
                false
            } else {
                true
            }
        });
        if ids.is_empty() {
            self.launches.remove(turn);
        }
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
        self.working.clear();
        self.running_by_turn.clear();
        self.launches.clear();
        for (id, row) in &self.rows {
            self.launches
                .entry(row.turn.clone())
                .or_default()
                .push(id.clone());
            if row.state == SubagentState::Running
                && row.delegated.as_ref().is_none_or(|s| self.latest[s] == *id)
            {
                self.working.push(id.clone());
                self.running_by_turn
                    .entry(row.turn.clone())
                    .or_default()
                    .push(id.clone());
            }
        }
        for (id, row) in &self.older {
            self.launches
                .entry(row.turn.clone())
                .or_default()
                .push(id.clone());
            if let Some(task) = &row.task {
                self.by_task
                    .entry(task.clone())
                    .or_insert_with(|| id.clone());
            }
        }
        self.working
            .sort_unstable_by_key(|id| self.rows[id].position);
        for ids in self
            .running_by_turn
            .values_mut()
            .chain(self.launches.values_mut())
        {
            ids.sort_unstable_by_key(|id| {
                self.rows
                    .get(id)
                    .unwrap_or_else(|| &self.older[id])
                    .position
            });
        }
    }
}

impl History {
    /// Keep the last good rows through a transient list failure in this Session.
    /// A different engine epoch can reuse an id, so it starts afresh.
    pub fn retain_known_children(&mut self, previous: &mut Self) {
        if !self.children.unread
            || self.control.epoch != previous.control.epoch
            || self.control.session_id != previous.control.session_id
        {
            return;
        }
        let mut previous = std::mem::take(&mut previous.children);
        for (id, row) in previous.rows.drain() {
            if self
                .children
                .rows
                .get(&id)
                .is_some_and(|known| known.sequence >= row.sequence)
            {
                continue;
            }
            if self.children.rows.len() < CAPACITY || self.children.rows.contains_key(&id) {
                let row = self
                    .children
                    .older
                    .remove(&id)
                    .filter(|other| other.sequence > row.sequence)
                    .unwrap_or(row);
                self.children.rows.insert(id, row);
            }
        }
        self.children.recount();
    }

    pub fn children_at_work(&self) -> &[String] {
        &self.children.working
    }

    pub fn launch_limit_reached(&self, turn: &str) -> bool {
        self.children.older.len() >= CAPACITY || self.launches(turn).len() >= CAPACITY
    }

    pub fn children_unread(&self) -> bool {
        self.children.unread
    }

    pub fn child_line(&self, id: &str) -> Option<&Child> {
        self.children.row(id)
    }

    pub fn latest_child(&self, session: &str) -> Option<&str> {
        self.children.latest.get(session).map(String::as_str)
    }

    /// A paged-in launch can outlive the bounded session index. Only the
    /// report reader may fall back to it, after checking its parent and task.
    pub fn inspection_target<'a>(&'a self, item: &'a str) -> Option<(&'a str, &'a Child)> {
        let row = self.child_line(item)?;
        match row
            .delegated
            .as_deref()
            .and_then(|id| self.latest_child(id))
        {
            Some(latest) => Some((latest, self.child_line(latest)?)),
            None => Some((item, row)),
        }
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

    pub fn launches(&self, turn: &str) -> &[String] {
        self.children
            .launches
            .get(turn)
            .map(Vec::as_slice)
            .unwrap_or_default()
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
        ids.sort_unstable_by_key(|id| self.children.row(id).unwrap().position);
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
        (tasks, self.children.working.len() - current)
    }

    /// A child may be outside the resident Turn page.
    pub fn carries_child(&self, item: &str) -> bool {
        self.children.row(item).is_some()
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
                launches: Default::default(),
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
