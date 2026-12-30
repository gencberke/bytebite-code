//! A Session's live tasks and the most recent ended tasks, shared by the
//! conversation and Session details. Only a disclosure reads output.
use bytebite_code_contracts::{BackgroundTask, BackgroundTaskState, BackgroundTasksSnapshot};
use std::collections::HashMap;

const RECENT_ENDED: usize = 20;

#[derive(Clone, Default)]
pub struct TaskRoster {
    headers: Vec<BackgroundTask>,
    pending: HashMap<String, (u32, BackgroundTask)>,
    snapshot_through: Option<u32>,
    ready: bool,
}

impl TaskRoster {
    pub fn ready(&self) -> bool {
        self.ready
    }
    pub fn failed(&self) -> bool {
        self.ready && self.snapshot_through.is_none()
    }
    pub fn headers(&self) -> &[BackgroundTask] {
        &self.headers
    }

    pub fn change(&mut self, task: &BackgroundTask, sequence: u32) {
        if self.snapshot_through.is_some_and(|end| sequence <= end) {
            return;
        }
        if !self.ready {
            self.pending
                .insert(task.id.clone(), (sequence, task.clone()));
            return;
        }
        if let Some(old) = self.headers.iter_mut().find(|t| t.id == task.id) {
            *old = task.clone();
        } else {
            self.headers.push(task.clone());
        }
        if !task.state.is_live() {
            // Mirror the store's newest-first limit, including its tie break.
            self.headers.sort_by(|a, b| match (&a.state, &b.state) {
                (
                    BackgroundTaskState::Ended { at_ms: left, .. },
                    BackgroundTaskState::Ended { at_ms: right, .. },
                ) => right.cmp(left).then_with(|| b.id.cmp(&a.id)),
                _ => b.state.is_live().cmp(&a.state.is_live()),
            });
            let live = self.headers.partition_point(|t| t.state.is_live());
            self.headers.truncate(live + RECENT_ENDED);
        }
    }

    pub fn accept(&mut self, snapshot: Option<BackgroundTasksSnapshot>) {
        self.ready = true;
        self.snapshot_through = snapshot.as_ref().map(|s| s.sequence);
        self.headers = snapshot.map(|s| s.tasks).unwrap_or_default();
        let mut pending: Vec<_> = std::mem::take(&mut self.pending).into_values().collect();
        pending.sort_unstable_by_key(|(seq, _)| *seq);
        for (seq, task) in pending {
            self.change(&task, seq);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BackgroundTask, BackgroundTasksSnapshot, TaskRoster};
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskKind, BackgroundTaskState};
    #[test]
    fn opening_a_task_list_cannot_revive_a_finished_task() {
        let running = BackgroundTask {
            id: "build".into(),
            turn_id: None,
            item_id: None,
            label: "build".into(),
            short_label: None,
            kind: BackgroundTaskKind::Command,
            started_at_ms: 1,
            state: BackgroundTaskState::Running,
            output_revision: "1".into(),
            output_while_running: false,
        };
        let done = BackgroundTask {
            state: BackgroundTaskState::Ended {
                reason: BackgroundTaskEnd::Exited,
                exit_code: Some(0),
                at_ms: 2,
                after_turn: None,
            },
            ..running.clone()
        };
        for sequence in [1, 3] {
            let mut seen = TaskRoster::default();
            let (snapshot, event) = if sequence < 2 {
                (&running, &done)
            } else {
                (&done, &running)
            };
            let snapshot = BackgroundTasksSnapshot {
                epoch: "current".into(),
                session_id: "chat".into(),
                sequence,
                tasks: vec![snapshot.clone()],
            };
            seen.change(event, 2);
            seen.accept(Some(snapshot.clone()));
            assert_eq!(seen.headers.as_slice(), std::slice::from_ref(&done));

            let mut late = TaskRoster::default();
            late.accept(Some(snapshot));
            late.change(event, 2);
            assert_eq!(late.headers.as_slice(), std::slice::from_ref(&done));
        }
    }
}
