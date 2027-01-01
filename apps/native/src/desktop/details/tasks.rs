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
            // Find leaves the card usable. The palette covers it.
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

    pub(super) fn activity(&self, p: Palette, clock: &mut bool, cx: &ViewCx) -> Option<Div> {
        let tasks = &self.tasks;
        let mut section = section("Background tasks", p);
        let mut ended = Vec::new();
        let mut live = 0;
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
                    ended.push(task);
                    continue;
                }
                Status::Stopping { timed_out: true } if !pending => {
                    ("stop not confirmed".to_owned(), ready)
                }
                Status::Stopping { .. } => ("stopping".to_owned(), false),
                Status::Running if pending => ("stopping".to_owned(), false),
                Status::Running => {
                    *clock = true;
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
            let mut row = row().relative().group("detail-task").child(filled(
                action(
                    format!("details-task-{id}"),
                    format!("{label}, {spoken}. Show in the conversation"),
                    p,
                    cx,
                    move |s, _, cx| s.show_task(&id, cx),
                )
                .tooltip(move |window, cx| Tooltip::new(command.clone()).build(window, cx)),
                glyph("record", p),
                label,
                Some(
                    caption(meta, p)
                        .flex_none()
                        .when(can_stop, |s| {
                            s.group_hover("detail-task", |s| s.opacity(0.))
                        })
                        .into_any_element(),
                ),
            ));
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
        if !ended.is_empty() {
            let label = format!("{} finished", ended.len());
            section = section.child(self.fold(Fold::Tasks, label, glyph("check-circle", p), p, cx));
        }
        if self.is_open(Fold::Tasks) {
            section = section.children(ended.iter().map(|task| {
                let id = task.id.clone();
                let label = task.short_label.as_ref().unwrap_or(&task.label).clone();
                let command = task.label.clone();
                filled(
                    action(
                        format!("details-task-{id}"),
                        format!("{label}, finished. Show in the conversation"),
                        p,
                        cx,
                        move |s, _, cx| s.show_task(&id, cx),
                    )
                    .text_color(p.muted)
                    .tooltip(move |window, cx| Tooltip::new(command.clone()).build(window, cx)),
                    None,
                    label,
                    None,
                )
            }));
        }
        if tasks.failed() {
            let quiet = row().text_color(p.muted);
            section = section.child(filled(quiet, None, "Tasks unavailable", None));
        }
        (live + ended.len() > 0 || tasks.failed()).then_some(section)
    }
}
