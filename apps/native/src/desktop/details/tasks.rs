//! The same task can be stopped from multiple surfaces. Keep a click pending
//! until both the receipt and the corresponding event batch have arrived.
use super::*;
use bytebite_code_contracts::{BackgroundTaskKind, BackgroundTaskState as Status, CommandReceipt};

struct Pending {
    session: String,
    task: String,
    through: Option<u32>,
}

#[derive(Default)]
pub(in crate::desktop) struct TaskStops(HashMap<String, Pending>);

impl TaskStops {
    pub(in crate::desktop) fn pending(&self, session: &str, task: &str) -> bool {
        self.0
            .values()
            .any(|p| p.session == session && p.task == task)
    }

    pub(in crate::desktop) fn begin(&mut self, token: &str, session: &str, task: &str) -> bool {
        if self.pending(session, task) {
            return false;
        }
        self.0.insert(
            token.into(),
            Pending {
                session: session.into(),
                task: task.into(),
                through: None,
            },
        );
        true
    }

    pub(in crate::desktop) fn refused(&mut self, token: &str) {
        self.0.remove(token);
    }

    pub(in crate::desktop) fn receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        through: u32,
        observed: u32,
    ) {
        let Some(stop) = self.0.get_mut(token) else {
            return;
        };
        if through > observed && matches!(result, Ok(r) if r.accepted && r.command_id == token) {
            stop.through = Some(through);
        } else {
            self.refused(token);
        }
    }

    pub(in crate::desktop) fn observed(&mut self, sequence: u32) -> bool {
        let before = self.0.len();
        self.0
            .retain(|_, stop| stop.through.is_none_or(|end| end > sequence));
        self.0.len() != before
    }
}

impl State {
    fn standalone(&self, task: &BackgroundTask) -> bool {
        task.kind != BackgroundTaskKind::Agent
            && !task.item_id.as_ref().is_some_and(|item| {
                self.agent_items
                    .as_ref()
                    .is_some_and(|ids| ids.contains(item))
            })
    }
}

impl Desktop {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_detail_tasks(&self, cx: &App) -> Option<&[BackgroundTask]> {
        self.valid_details(cx)
            .filter(|s| {
                self.state(cx).popover == Some(Popover::Detail)
                    && s.tasks.ready()
                    && !s.tasks.failed()
            })
            .map(|s| s.tasks.headers())
    }

    fn task_controls_ready(&self, state: &State, cx: &Cx) -> bool {
        self.online
            && !self.closing()
            && (!self.state(cx).covered() || self.visible_find(cx))
            && !self.switching_peer
            && self.state(cx).popover == Some(Popover::Detail)
            && state.agent_read.is_none()
            && state.agent_items.is_some()
            && state.tasks.ready()
            && !state.tasks.failed()
            && self
                .summary(state.key, cx)
                .is_some_and(|s| s.archive.is_none())
    }

    fn show_detail_task(&mut self, panel: Uuid, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(state) = self
            .valid_details(cx)
            .filter(|s| s.panel == panel && self.state(cx).popover == Some(Popover::Detail))
        else {
            return;
        };
        let Some(task) = state
            .tasks
            .headers()
            .iter()
            .find(|t| t.id == id && state.standalone(t))
            .cloned()
        else {
            return;
        };
        self.jump_to_task(state.key, &task, w, cx);
    }

    fn stop_detail_task(&mut self, panel: Uuid, task_id: &str, cx: &mut Cx) {
        let Some(state) = self
            .valid_details(cx)
            .filter(|s| s.panel == panel && self.task_controls_ready(s, cx))
        else {
            return;
        };
        if !state
            .tasks
            .headers()
            .iter()
            .any(|t| t.id == task_id && t.state.can_request_stop() && state.standalone(t))
        {
            return;
        }
        self.send(
            Purpose::StopTask,
            Command::StopBackgroundTask {
                command_id: id(),
                session_id: state.session.clone(),
                task_id: task_id.to_owned(),
            },
            cx,
        );
    }

    pub(super) fn detail_activity(
        &self,
        state: &State,
        p: Palette,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Option<Div> {
        let tasks = &state.tasks;
        let mut section = column()
            .flex_shrink_0()
            .child(heading("Background tasks", p));
        let mut ended = 0;
        let mut live = 0;
        let mut clock = false;
        let now = chrono::Utc::now().timestamp_millis().max(0) as u64;
        let ready = self.task_controls_ready(state, cx);
        for task in tasks.headers().iter().filter(|t| state.standalone(t)) {
            let pending = self.task_stops.pending(&state.session, &task.id);
            let (meta, can_stop) = match task.state {
                Status::Ended { .. } => {
                    ended += 1;
                    continue;
                }
                Status::Stopping { timed_out: true } if !pending => {
                    ("stop not confirmed".to_owned(), ready)
                }
                Status::Stopping { .. } => ("stopping".to_owned(), false),
                Status::Running if pending => ("stopping".to_owned(), false),
                Status::Running => {
                    clock = true;
                    (
                        conversation::duration(now.saturating_sub(task.started_at_ms) / 1000),
                        ready,
                    )
                }
            };
            live += 1;
            let id = task.id.clone();
            let label = task.short_label.as_ref().unwrap_or(&task.label).clone();
            let command = task.label.clone();
            let spoken = if task.state == Status::Running && !pending {
                format!("running {meta}")
            } else {
                meta.clone()
            };
            let panel = state.panel;
            let mut row = row().relative().group("detail-task").child(
                action(
                    format!("details-task-{id}"),
                    format!("{label}, {spoken}. Show in the conversation"),
                    p,
                    cx,
                    move |s, w, cx| s.show_detail_task(panel, &id, w, cx),
                )
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(command.clone()).build(window, cx)
                })
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .child(mark("record", 16., p.muted))
                .child(fill().min_w_0().truncate().child(label))
                .child(caption(meta, p).flex_shrink_0().when(can_stop, |s| {
                    s.group_hover("detail-task", |s| s.opacity(0.))
                })),
            );
            if can_stop {
                let id = task.id.clone();
                row = row.child(
                    icon(
                        format!("details-stop-{id}"),
                        format!("Stop {}", task.label),
                        "stop-circle",
                        p,
                        cx,
                        move |s, _, cx| s.stop_detail_task(panel, &id, cx),
                    )
                    .absolute()
                    .right(px(4.))
                    .top(px(2.))
                    .size(px(24.))
                    .opacity(0.)
                    .group_hover("detail-task", |s| s.opacity(1.))
                    .focus_visible(move |s| s.opacity(1.).bg(p.background)),
                );
            }
            section = section.child(row);
        }
        if clock {
            conversation::live_clock(format!("task-clock-{}", state.panel), window, cx);
        }
        if ended > 0 {
            section = section.child(
                line()
                    .pl(px(32.))
                    .text_color(p.muted)
                    .child(format!("{ended} ended")),
            );
        }
        if tasks.failed() {
            section = section.child(line().text_color(p.muted).child("Tasks unavailable"));
        }
        (live + ended > 0 || tasks.failed()).then_some(section)
    }
}

#[cfg(test)]
mod tests {
    use super::{CommandReceipt, TaskStops};

    #[test]
    fn stop_cannot_be_repeated_from_another_panel_before_the_event_arrives() {
        let mut stops = TaskStops::default();
        assert!(stops.begin("first", "session", "worker"));
        assert!(!stops.begin("reopen", "session", "worker"));
        assert!(stops.begin("other", "session", "sibling"));
        let receipt = CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: "first".into(),
            session_id: Some("session".into()),
            turn_id: None,
            accepted: true,
            error: None,
            archive_blocker: None,
        };
        stops.receipt("first", &Ok(receipt), 12, 10);
        stops.observed(11);
        assert!(!stops.begin("again", "session", "worker"));
        stops.observed(12);
        assert!(!stops.pending("session", "worker"));
        assert!(!stops.begin("duplicate", "session", "sibling"));
        stops.refused("other");
        assert!(stops.begin("retry", "session", "sibling"));
    }
}
