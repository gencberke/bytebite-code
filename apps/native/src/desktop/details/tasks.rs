use super::*;
use bytebite_code_contracts::{BackgroundTaskKind, BackgroundTaskState as Status};

impl Details {
    fn standalone(&self, task: &BackgroundTask) -> bool {
        task.kind != BackgroundTaskKind::Agent
            && !task.item_id.as_ref().is_some_and(|item| {
                self.agent_items
                    .as_ref()
                    .is_some_and(|ids| ids.contains(item))
            })
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_tasks(&self, cx: &App) -> Option<&[BackgroundTask]> {
        (self.valid(cx) && self.open(cx) && self.tasks.ready() && !self.tasks.failed())
            .then(|| self.tasks.headers())
    }

    fn task_controls_ready(&self, cx: &App) -> bool {
        let submissions = self.services.submissions.read(cx);
        let state = self.state(cx);
        submissions.online
            && !submissions.closing()
            // Find leaves the popover usable. The palette covers it.
            && !state.conversation_replaced()
            && (!state.searching || state.find)
            && !state.switching_peer
            && self.open(cx)
            && self.agent_read.is_none()
            && self.agent_items.is_some()
            && self.tasks.ready()
            && !self.tasks.failed()
            && self.summary(cx).is_some_and(|s| s.archive.is_none())
    }

    fn show_task(&self, id: &str, cx: &mut ViewCx) {
        if !self.valid(cx) || !self.open(cx) {
            return;
        }
        let Some(task) = self
            .tasks
            .headers()
            .iter()
            .find(|t| t.id == id && self.standalone(t))
            .cloned()
        else {
            return;
        };
        cx.emit(Event::Task(task));
    }

    fn stop_task(&self, task_id: &str, cx: &mut ViewCx) {
        if !self.valid(cx) || !self.task_controls_ready(cx) {
            return;
        }
        if !self
            .tasks
            .headers()
            .iter()
            .any(|t| t.id == task_id && t.state.can_request_stop() && self.standalone(t))
        {
            return;
        }
        self.services.submissions.send(
            Purpose::StopTask,
            Command::StopBackgroundTask {
                command_id: id(),
                session_id: self.session.clone(),
                task_id: task_id.to_owned(),
            },
            cx,
        );
    }

    pub(super) fn activity(&self, p: Palette, window: &mut Window, cx: &mut ViewCx) -> Option<Div> {
        let tasks = &self.tasks;
        let mut section = column()
            .flex_shrink_0()
            .child(heading("Background tasks", p));
        let mut ended = 0;
        let mut live = 0;
        let mut clock = false;
        let now = chrono::Utc::now().timestamp_millis().max(0) as u64;
        let ready = self.task_controls_ready(cx);
        for task in tasks.headers().iter().filter(|t| self.standalone(t)) {
            let pending = self
                .services
                .submissions
                .read(cx)
                .task_stops
                .pending(&self.session, &task.id);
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
            let mut row = row().relative().group("detail-task").child(
                action(
                    format!("details-task-{id}"),
                    format!("{label}, {spoken}. Show in the conversation"),
                    p,
                    cx,
                    move |s, _, cx| s.show_task(&id, cx),
                )
                .tooltip(move |window, cx| {
                    bytebite_code_native::tooltip::Tooltip::new(command.clone()).build(window, cx)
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
                        move |s, _, cx| s.stop_task(&id, cx),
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
            conversation::live_clock(format!("task-clock-{}", cx.entity_id()), window, cx);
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
