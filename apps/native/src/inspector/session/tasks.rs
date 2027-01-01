//! A single watch follows the foreground inspector location. Stop receipts
//! belong to the submitted task even after the user navigates elsewhere.
use super::super::{
    Action, Context, Inspector, InspectorEvent, LocalWorkspace, Location, Page, Row, Style, Tab,
    Window, worker,
};
use super::{Detail, lines};
use bytebite_code_contracts::{
    BackgroundTask, BackgroundTaskEnd as End, BackgroundTaskKind, BackgroundTaskOutput,
    BackgroundTaskState as State, Command, CommandReceipt,
};
use gpui::{Task, WindowVisibility};
use std::{collections::HashMap, time::Duration};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    session: String,
    task: String,
    epoch: String,
    started: u64,
    turn: Option<String>,
    item: Option<String>,
}

#[derive(Clone)]
pub(in crate::inspector) struct Header {
    target: Target,
    task: BackgroundTask,
}

impl Header {
    fn read(engine: &LocalWorkspace, session: &str, id: &str) -> Result<Self, String> {
        let snapshot = engine
            .read_background_tasks_for_task(session, id)
            .map_err(|e| e.message)?;
        let task = snapshot
            .tasks
            .into_iter()
            .find(|t| t.id == id && t.kind != BackgroundTaskKind::Agent)
            .filter(|_| snapshot.session_id == session && !id.is_empty())
            .ok_or("Background task unavailable.")?;
        Ok(Self {
            target: Target {
                session: session.into(),
                task: id.into(),
                epoch: snapshot.epoch,
                started: task.started_at_ms,
                turn: task.turn_id.clone(),
                item: task.item_id.clone(),
            },
            task,
        })
    }

    fn needs_refresh(&self, next: &BackgroundTask, watching: bool) -> bool {
        if self.task == *next {
            return false;
        }
        // Live output advances independently of the header. Coalesce a burst
        // into the next scheduled tail read. Always reconcile state transitions.
        !watching
            || !self.watches_output()
            || self.task.state != next.state
            || self.task.output_while_running != next.output_while_running
            || self.task.label != next.label
            || self.task.short_label != next.short_label
            || self.task.started_at_ms != next.started_at_ms
            || self.task.item_id != next.item_id
            || self.task.turn_id != next.turn_id
            || self.task.kind != next.kind
            || self.task.id != next.id
    }

    fn running(&self) -> bool {
        matches!(self.task.state, State::Running)
    }
    fn watches_output(&self) -> bool {
        self.running() && self.task.output_while_running
    }
}

pub(super) fn status(state: &State) -> String {
    match state {
        State::Running => "Running",
        State::Stopping { timed_out: false } => "Stopping",
        State::Stopping { timed_out: true } => "Stop not confirmed",
        State::Ended {
            reason, exit_code, ..
        } => match reason {
            End::Exited => {
                return exit_code.map_or_else(|| "Exited".into(), |code| format!("Exit {code}"));
            }
            End::Stopped => "Stopped by you",
            End::Closed => "Closed with the app",
            End::Lost => "Lost with its process",
            End::Unknown => "End not reported",
        },
    }
    .into()
}

pub(super) fn load(engine: &LocalWorkspace, session: &str, id: &str) -> Result<Page, String> {
    let header = Header::read(engine, session, id)?;
    let output = if header.task.output_while_running || !header.task.state.is_live() {
        Some(
            engine
                .read_background_task_output(session, id)
                .map_err(|e| e.message),
        )
    } else {
        None
    };
    Ok(output_page(header, output))
}

fn output_page(mut header: Header, output: Option<Result<BackgroundTaskOutput, String>>) -> Page {
    let mut page = Page::new(
        header
            .task
            .short_label
            .clone()
            .unwrap_or_else(|| header.task.label.clone()),
    );
    page.subtitle = status(&header.task.state);
    page.code = true;
    // Keep controls separate from copyable output, with a stable row for Cancel.
    page.message("");
    page.message("");
    if header.task.kind == BackgroundTaskKind::Command {
        page.message("Command");
        lines(&mut page, &header.task.label);
    }
    page.message("Output");
    match output {
        None => page.message(if header.task.kind == BackgroundTaskKind::Command {
            "Output appears when this command finishes."
        } else {
            "Output appears when this task finishes."
        }),
        Some(Err(error)) => page.notice = format!("{error} Refresh to retry."),
        Some(Ok(output)) => {
            header.task.output_revision = output.revision;
            if output.dropped_bytes != "0" {
                page.message(format!("{} earlier bytes omitted.", output.dropped_bytes));
            }
            if output.tail.is_empty() {
                page.message(if header.task.state.is_live() {
                    "No output yet."
                } else {
                    "No output reported."
                });
            } else {
                // Preserve the newest end of the tail even for high-volume
                // commands that write a newline for every byte.
                let text = if let Some((at, _)) = output.tail.rmatch_indices('\n').nth(19_980) {
                    page.message("Only the latest output lines are shown.");
                    &output.tail[at + 1..]
                } else {
                    &output.tail
                };
                lines(&mut page, text);
            }
        }
    }
    page.task_header = Some(header);
    page
}

#[derive(Clone, Copy)]
pub(in crate::inspector) enum TaskAction {
    Ask,
    Cancel,
    Confirm,
}

#[derive(Default)]
pub(in crate::inspector) struct Watch {
    timer: Option<Task<()>>,
    dirty: bool,
    pub(in crate::inspector) obsolete: bool,
    confirm: Option<Target>,
    failure: Option<(Target, String)>,
    checking: Option<Task<()>>,
    pending: HashMap<String, Target>,
}

impl Watch {
    pub(in crate::inspector) fn cancel_read(&mut self) {
        self.timer = None;
        self.dirty = false;
        self.obsolete = false;
    }
    pub(in crate::inspector) fn leave(&mut self) {
        self.cancel_read();
        self.failure = None;
        self.confirm = None;
        self.checking = None;
    }

    fn pending(&self, target: &Target) -> bool {
        self.pending.values().any(|t| t == target)
    }

    fn request(&mut self, target: Target) -> Option<Command> {
        if self.confirm.take().as_ref() != Some(&target) || self.pending(&target) {
            return None;
        }
        self.failure = None;
        let command_id = Uuid::new_v4().to_string();
        let command = Command::StopBackgroundTask {
            command_id: command_id.clone(),
            session_id: target.session.clone(),
            task_id: target.task.clone(),
        };
        self.pending.insert(command_id, target);
        Some(command)
    }
}

impl Inspector {
    pub fn show_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.visible
            && self.loading
            && matches!(self.screen.location, Location::Root(Tab::Changes))
        {
            return;
        }
        self.select(Tab::Changes, window, cx);
    }

    pub fn show_task(
        &mut self,
        session_id: &str,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.visible
            || task_id.is_empty()
            || self.session.as_ref().is_none_or(|s| s.id != session_id)
        {
            return;
        }
        self.select(Tab::Session, window, cx);
        self.back.clear();
        self.screen = super::super::Screen::new(Location::Root(Tab::Session));
        self.open(Location::Detail(Detail::Task(task_id.into())), window, cx);
    }

    pub(in crate::inspector) fn task_id(&self) -> Option<&str> {
        match &self.screen.location {
            Location::Detail(Detail::Task(id)) => Some(id),
            _ => None,
        }
    }

    fn at_target(&self, t: &Target) -> bool {
        self.visible
            && self.task_id() == Some(t.task.as_str())
            && self.session.as_ref().is_some_and(|s| s.id == t.session)
    }

    fn may_stop(&self, header: &Header) -> bool {
        self.at_target(&header.target)
            && !self.loading
            && self.error.is_none()
            && header.task.state.can_request_stop()
            && self.session.as_ref().is_some_and(|s| !s.archived)
            && !self.tasks.pending(&header.target)
    }

    fn task_controls(&mut self) {
        let Some(header) = self.screen.page.task_header.as_ref() else {
            return;
        };
        let action = |label: &str, a| Row::new(label, Style::Normal).action(Action::Task(a));
        let note = |s: &str| Row::new(s, Style::Muted);
        let mut second = note(&status(&header.task.state));
        if header.task.state.can_request_stop()
            && let Some((target, message)) = &self.tasks.failure
            && *target == header.target
        {
            second = note(message);
        }
        let first = if !header.task.state.can_request_stop() {
            self.tasks.confirm = None;
            self.tasks.checking = None;
            note("Background task")
        } else if self.tasks.pending(&header.target) {
            note("Stop requested…")
        } else if !self.may_stop(header) {
            note("Background task")
        } else if self.tasks.checking.is_some() {
            note("Checking task…")
        } else if self.tasks.confirm.as_ref() == Some(&header.target) {
            second = action("Confirm stop", TaskAction::Confirm);
            action("Cancel", TaskAction::Cancel)
        } else {
            action(
                if header.running() {
                    "Stop this task…"
                } else {
                    "Retry stop…"
                },
                TaskAction::Ask,
            )
        };
        self.screen.page.rows[0] = first;
        self.screen.page.rows[1] = second;
    }

    pub(in crate::inspector) fn task_action(
        &mut self,
        action: TaskAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(header) = self.screen.page.task_header.as_ref() else {
            return;
        };
        if !self.may_stop(header) || self.tasks.checking.is_some() {
            return;
        }
        let target = header.target.clone();
        match action {
            TaskAction::Ask => self.tasks.confirm = Some(target),
            TaskAction::Cancel => self.tasks.confirm = None,
            TaskAction::Confirm => {
                if self.tasks.confirm.as_ref() != Some(&target) {
                    return;
                }
                let engine = self.engine.clone();
                let check = target.clone();
                self.tasks.checking = Some(cx.spawn_in(window, async move |this, cx| {
                    let result = worker(move || {
                        let current = Header::read(&engine, &check.session, &check.task)?;
                        if current.target != check || !current.task.state.can_request_stop() {
                            return Err("The task is no longer running.".into());
                        }
                        let control = engine
                            .read_session_control(&check.session)
                            .map_err(|e| e.message)?;
                        if control.epoch != check.epoch
                            || control.summary.id != check.session
                            || control.summary.archive.is_some()
                        {
                            return Err("The session changed. Refresh to try again.".into());
                        }
                        Ok(())
                    })
                    .await;
                    let _ = this.update_in(cx, |view, _, cx| {
                        view.tasks.checking = None;
                        if !view.at_target(&target) {
                            return;
                        }
                        if let Err(message) = result {
                            view.tasks.confirm = None;
                            view.error = Some(message);
                        } else if view
                            .screen
                            .page
                            .task_header
                            .as_ref()
                            .is_some_and(|h| h.target == target && view.may_stop(h))
                        {
                            if let Some(command) = view.tasks.request(target) {
                                cx.emit(InspectorEvent::StopTask(command));
                            }
                        } else {
                            view.tasks.confirm = None;
                        }
                        view.task_controls();
                        cx.notify();
                    });
                }));
            }
        }
        self.task_controls();
        cx.notify();
    }

    pub fn task_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.tasks.pending.remove(token) else {
            return;
        };
        if !self.at_target(&target)
            || self
                .screen
                .page
                .task_header
                .as_ref()
                .is_some_and(|h| h.target != target)
        {
            return;
        }
        let failure = match result {
            Ok(r)
                if r.command_id != token
                    || r.session_id
                        .as_deref()
                        .is_some_and(|id| id != target.session) =>
            {
                Some("The stop response did not match this task.".into())
            }
            Ok(r) if r.accepted => None,
            Ok(r) => Some(
                r.error
                    .clone()
                    .unwrap_or_else(|| "Stop was rejected.".into()),
            ),
            Err(message) => Some(message.clone()),
        };
        self.tasks.failure = failure.map(|message| (target, message));
        self.tasks.confirm = None;
        self.tasks.dirty = true;
        self.resume_task_page(window, cx);
    }

    pub fn task_changed(
        &mut self,
        session_id: &str,
        task: &BackgroundTask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.visible
            || self.session.as_ref().is_none_or(|s| s.id != session_id)
            || task.kind == BackgroundTaskKind::Agent
        {
            return;
        }
        if let Some(id) = self.task_id() {
            if id != task.id {
                return;
            }
            if !task.state.can_request_stop() {
                self.tasks.confirm = None;
                self.tasks.checking = None;
            }
            if self
                .screen
                .page
                .task_header
                .as_ref()
                .is_some_and(|h| !h.needs_refresh(task, self.tasks.timer.is_some()))
            {
                return;
            }
        } else if matches!(self.screen.location, Location::Root(Tab::Session))
            || matches!(&self.screen.location,Location::Detail(Detail::Tool{item,turn})
                if task.item_id.as_ref()==Some(item) && task.turn_id.as_ref().is_none_or(|origin|origin==turn))
        {
            let note = status(&task.state);
            if self.screen.page.rows.iter().any(|row|{
                matches!(&row.action,Some(Action::Open(Location::Detail(Detail::Task(id)))) if id==&task.id) && row.note==note
            }){return;}
        } else {
            return;
        }
        self.tasks.dirty = true;
        self.resume_task_page(window, cx);
    }

    pub(in crate::inspector) fn shows_tasks(&self) -> bool {
        self.visible
            && !self.side_selected()
            && matches!(
                self.screen.location,
                Location::Root(Tab::Session)
                    | Location::Detail(Detail::Task(_) | Detail::Tool { .. })
            )
    }

    pub fn invalidate_task_page(&mut self) {
        if self.shows_tasks() {
            self.tasks.timer = None;
            self.tasks.checking = None;
            self.tasks.confirm = None;
            self.tasks.obsolete = self.loading;
            self.tasks.dirty = true;
        }
    }

    // A read already in flight owns its slot until completion. Any number
    // of missed changes then requests one fresh read of this same page.
    pub fn resume_task_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tasks.dirty
            && !self.loading
            && self.shows_tasks()
            && window.visibility() == WindowVisibility::Visible
        {
            self.reload(window, cx);
        }
    }

    pub(in crate::inspector) fn task_visibility(
        &mut self,
        visibility: WindowVisibility,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_task_page();
        if visibility == WindowVisibility::Visible {
            self.resume_task_page(window, cx);
        }
    }

    pub(in crate::inspector) fn after_task_read(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tasks.dirty && window.visibility() == WindowVisibility::Visible {
            self.reload(window, cx);
            return;
        }
        self.task_controls();
        self.schedule_output(window, cx);
    }

    fn schedule_output(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(header) = self.screen.page.task_header.as_ref() else {
            return;
        };
        if !header.watches_output()
            || !self.at_target(&header.target)
            || self.error.is_some()
            || !self.screen.page.notice.is_empty()
            || window.visibility() != WindowVisibility::Visible
        {
            return;
        }
        let header = header.clone();
        let generation = self.generation;
        let engine = self.engine.clone();
        self.tasks.timer = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let result = worker(move || {
                let output = engine
                    .read_background_task_output_after(
                        &header.target.session,
                        &header.target.task,
                        Some(&header.task.output_revision),
                    )
                    .map_err(|e| e.message)?;
                Ok(output.map(|output| output_page(header, Some(Ok(output)))))
            })
            .await;
            let _ = this.update_in(cx, |view, window, cx| {
                if generation != view.generation || !view.visible {
                    return;
                }
                match result {
                    Ok(Some(page)) => {
                        view.install_page(page);
                        view.task_controls();
                        cx.notify();
                    }
                    Ok(None) => {}
                    Err(error) => {
                        view.error = Some(error);
                        view.task_controls();
                        cx.notify();
                        return;
                    }
                }
                view.schedule_output(window, cx);
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn header() -> Header {
        Header {
            target: Target {
                session: "session".into(),
                task: "task".into(),
                epoch: "epoch".into(),
                started: 1,
                turn: Some("turn".into()),
                item: None,
            },
            task: BackgroundTask {
                id: "task".into(),
                turn_id: Some("turn".into()),
                item_id: None,
                kind: BackgroundTaskKind::Command,
                label: "build".into(),
                short_label: None,
                started_at_ms: 1,
                state: State::Running,
                output_revision: "one".into(),
                output_while_running: true,
            },
        }
    }

    #[test]
    fn stop_requires_fresh_confirmation_and_cannot_cross_sessions_or_be_resent_after_navigation() {
        let mut watch = Watch::default();
        let target = header().target;
        assert!(watch.request(target.clone()).is_none());
        watch.confirm = Some(target.clone());
        let mut other = target.clone();
        other.session = "elsewhere".into();
        assert!(watch.request(other.clone()).is_none());
        watch.confirm = Some(target.clone());
        let command = watch.request(target.clone()).unwrap();
        assert!(
            matches!(&command,Command::StopBackgroundTask{session_id,task_id,..} if session_id=="session" && task_id=="task")
        );
        watch.leave();
        watch.confirm = Some(target.clone());
        assert!(watch.request(target.clone()).is_none());
        assert!(!watch.pending(&other));
        watch.pending.remove(command.id());
        assert!(watch.request(target.clone()).is_none());
        watch.confirm = Some(target.clone());
        watch.leave();
        assert!(watch.request(target).is_none());
    }

    #[test]
    fn coalesces_output_bursts_but_reads_the_final_revision_even_after_a_stop_timeout() {
        let mut current = header();
        assert!(current.watches_output());
        let mut next = current.task.clone();
        next.output_revision = "two".into();
        assert!(!current.needs_refresh(&next, true));
        assert!(current.needs_refresh(&next, false));
        next.state = State::Stopping { timed_out: true };
        assert!(current.needs_refresh(&next, true));
        current.task = next.clone();
        assert!(!current.watches_output());
        assert!(!current.running());
        next.state = State::Ended {
            reason: End::Exited,
            exit_code: Some(2),
            at_ms: 3,
            after_turn: Some(true),
        };
        assert!(current.needs_refresh(&next, false));
        current.task = next;
        assert!(!current.watches_output());
        let page = output_page(
            current,
            Some(Ok(BackgroundTaskOutput {
                revision: "final".into(),
                dropped_bytes: "42".into(),
                tail: format!("{}last line", "x\n".repeat(22_000)),
            })),
        );
        assert_eq!(page.subtitle, "Exit 2");
        assert!(
            page.rows
                .iter()
                .any(|r| r.text.contains("42 earlier bytes"))
        );
        assert_eq!(page.rows.last().unwrap().text, "last line");
    }

    #[test]
    fn deferred_output_does_not_start_a_poll() {
        let mut current = header();
        current.task.output_while_running = false;
        assert!(!current.watches_output());
        assert!(
            output_page(current, None)
                .rows
                .iter()
                .any(|r| r.text.contains("when this command finishes"))
        );
    }
}
