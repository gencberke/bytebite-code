//! Session-wide child identities survive transcript paging. Keep only the
//! fields that change the count, never progress, message or output bodies.
use super::{History, HistoryItem, HistoryWindow, LocalWorkspace};
use bytebite_code_contracts::{BackgroundTaskKind, ItemKind, SubagentOrigin, SubagentState};
use std::collections::HashMap;

const CAPACITY: usize = 500;

struct Child {
    sequence: u32,
    position: u32,
    turn: String,
    delegated: Option<String>,
    running: bool,
}

#[derive(Default)]
pub(super) struct Children {
    rows: HashMap<String, Child>,
    first_read: Option<u32>,
    active: usize,
    running_by_turn: HashMap<String, usize>,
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
            let oldest = self
                .rows
                .iter()
                .min_by_key(|(_, row)| (row.running, row.position))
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
        let running = agent.state == SubagentState::Running;
        if let Some(row) = self.rows.get_mut(&item.id) {
            if sequence <= row.sequence || item.position != row.position || item.turn_id != row.turn
            {
                return false;
            }
            row.sequence = sequence;
            if row.running == running && row.delegated.as_deref() == delegated {
                return false;
            }
            row.running = running;
            row.delegated = delegated.map(str::to_owned);
        } else {
            self.rows.insert(
                item.id.clone(),
                Child {
                    sequence,
                    position: item.position,
                    turn: item.turn_id.clone(),
                    delegated: delegated.map(str::to_owned),
                    running,
                },
            );
        }
        true
    }

    fn recount(&mut self) {
        let mut latest = HashMap::new();
        for row in self.rows.values() {
            if let Some(id) = row.delegated.as_deref() {
                let position = latest.entry(id).or_insert(row.position);
                *position = (*position).max(row.position);
            }
        }
        self.active = 0;
        self.running_by_turn.clear();
        for row in self.rows.values() {
            if row
                .delegated
                .as_deref()
                .is_some_and(|id| latest[id] > row.position)
            {
                continue;
            }
            if row.running {
                self.active += 1;
                *self.running_by_turn.entry(row.turn.clone()).or_default() += 1;
            }
        }
    }
}

impl History {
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
            .and_then(|turn| self.children.running_by_turn.get(&turn.id))
            .copied()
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
    use crate::history::Older;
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
            Older {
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
                "subagent":{"state":state,"origin":"delegated","childSessionId":session,"title":id,"startedAtMs":0}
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
    }
}
