//! Read the overview only while its popover is open. The view owns its
//! pending reads, so closing it also retires the callbacks for that session.
mod export;
use super::*;
use bytebite_code_contracts::{
    BackgroundTask, BackgroundTasksSnapshot, MessageAttachment, MessageAttachmentKind,
    SessionAttachmentPage, TurnContextUsage,
};

pub(super) fn margin(width: f32) -> f32 {
    // Match the panel container query. The native title bar owns the platform
    // controls separately, so a pane never subtracts the caption buttons twice.
    const ROOM: f32 = 384.;
    if width < ROOM + 512. {
        0.
    } else {
        (ROOM * 2. + conversation::COLUMN - width).clamp(0., ROOM)
    }
}

#[derive(Default)]
struct Files {
    entries: Vec<(String, MessageAttachment)>,
    total: u32,
    next: u32,
    busy: bool,
    failed: bool,
}

impl Files {
    fn accept(&mut self, page: Option<SessionAttachmentPage>) {
        self.busy = false;
        self.failed = page.is_none();
        let Some(page) = page else { return };
        self.total = page.total;
        self.next = if page.entries.is_empty() {
            self.total
        } else {
            self.next.saturating_add(page.entries.len() as u32)
        };
        let mut ids: HashSet<_> = self
            .entries
            .iter()
            .map(|(_, file)| file.id.clone())
            .collect();
        self.entries.extend(
            page.entries
                .into_iter()
                .filter(|(_, file)| ids.insert(file.id.clone())),
        );
    }
}

#[derive(Default)]
struct Tasks {
    headers: Vec<BackgroundTask>,
    pending: HashMap<String, (u32, BackgroundTask)>,
    snapshot_through: Option<u32>,
    ready: bool,
    failed: bool,
}

impl Tasks {
    fn change(&mut self, task: &BackgroundTask, sequence: u32) {
        // The blocking read can see a task finish before the corresponding
        // ordered event batch has reached the UI.
        if self.snapshot_through.is_some_and(|end| sequence <= end) {
            return;
        }
        if !self.ready {
            self.pending
                .insert(task.id.clone(), (sequence, task.clone()));
        } else if let Some(old) = self.headers.iter_mut().find(|t| t.id == task.id) {
            *old = task.clone();
        } else {
            self.headers.push(task.clone());
        }
    }
    fn accept(&mut self, snapshot: Option<BackgroundTasksSnapshot>) {
        self.ready = true;
        self.failed = snapshot.is_none();
        self.snapshot_through = snapshot.as_ref().map(|s| s.sequence);
        self.headers = snapshot.map(|s| s.tasks).unwrap_or_default();
        for (_, (seq, task)) in std::mem::take(&mut self.pending) {
            self.change(&task, seq);
        }
    }
}

pub(super) struct State {
    panel: Uuid,
    key: TabId,
    epoch: String,
    session: String,
    workspace: String,
    changes: Option<String>,
    agents: String,
    agents_idle: bool,
    export: export::Feedback,
    tasks: Tasks,
    files: Files,
    _counts: Option<Task<()>>,
    _status: Option<Task<()>>,
    agent_read: Option<Task<()>>,
    agents_changed: bool,
    _attachments: Option<Task<()>>,
}

impl State {
    pub(super) fn task_changed(&mut self, session: &str, task: &BackgroundTask, sequence: u32) {
        if self.session == session {
            self.tasks.change(task, sequence);
        }
    }
    fn matches(&self, desktop: &Desktop) -> bool {
        desktop.active == self.key
            && desktop.model.snapshot.epoch == self.epoch
            && desktop
                .summary(self.key)
                .is_some_and(|s| s.id == self.session && s.workspace == self.workspace)
    }
}

fn heading(label: &'static str, p: Palette) -> Div {
    caption(label, p)
        .h(px(24.))
        .line_height(px(16.))
        .px(px(8.))
        .py(px(4.))
        .font_weight(FontWeight::MEDIUM)
}

fn line() -> Div {
    row()
        .w_full()
        .flex_shrink_0()
        .min_h(px(28.))
        .px(px(8.))
        .gap(px(8.))
}

fn context_row(usage: Option<&TurnContextUsage>, p: Palette) -> Div {
    let mut view = line().text_color(p.muted);
    let Some(usage) = usage else {
        return view
            .child(mark("empty-circle", 16., p.muted))
            .child("Context not reported yet");
    };
    let used = usage.used_tokens;
    if let Some(limit) = usage.max_tokens.filter(|n| *n > 0) {
        let fraction = (f64::from(used) / f64::from(limit)).min(1.);
        let ink = if fraction >= 0.9 {
            p.warning
        } else {
            p.foreground
        };
        view = view
            .child(mark("empty-circle", 16., ink))
            .child(
                div()
                    .text_color(ink)
                    .child(format!("{:.0}% context", fraction * 100.)),
            )
            .child(fill())
            .child(caption(format!("{used} of {limit}"), p));
    } else {
        view = view.child(mark("empty-circle", 16., p.muted)).child(
            div()
                .flex_1()
                .child(format!("{used} tokens, window size not reported")),
        );
    }
    view
}

enum Destination {
    Changes,
    Agents,
    Task(String),
}

impl Desktop {
    #[cfg(feature = "driver")]
    pub(super) fn details_ready(&self) -> bool {
        self.valid_details().is_some_and(|s| {
            s.changes.is_some() && s.tasks.ready && s.agent_read.is_none() && !s.files.busy
        })
    }

    #[cfg(feature = "driver")]
    pub(super) fn details_files(&self) -> Option<usize> {
        self.valid_details().map(|s| s.files.entries.len())
    }

    fn valid_details(&self) -> Option<&State> {
        self.details
            .as_ref()
            .filter(|details| details.matches(self))
    }

    pub(super) fn read_details(&mut self, cx: &mut Cx) {
        let key = self.active;
        let Some(summary) = self.summary(key) else {
            return;
        };
        let session = summary.id.clone();
        let workspace = summary.workspace.clone();
        let engine = self.host.workspace.clone();
        let id = session.clone();
        let panel = Uuid::new_v4();
        let job = tokio::task::spawn_blocking(move || engine.read_background_tasks(&id).ok());
        let status = cx.spawn(async move |this, cx| {
            let tasks = job.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.details.as_mut().filter(|v| v.panel == panel) {
                    state.tasks.accept(
                        tasks.filter(|s| s.epoch == state.epoch && s.session_id == state.session),
                    );
                    cx.notify();
                }
            });
        });
        let changes = self
            .inspector
            .read(cx)
            .changes_summary(summary)
            .map(str::to_owned);
        let counts = if changes.is_some() {
            None
        } else {
            let read = Inspector::workspace_summary(
                self.host.workspace.clone(),
                session.clone(),
                workspace.clone(),
            );
            Some(cx.spawn(async move |this, cx| {
                let value = read.await.unwrap_or_else(|_| "Changes unavailable".into());
                let _ = this.update(cx, |this, cx| {
                    if let Some(state) = this.details.as_mut().filter(|v| v.panel == panel) {
                        state.changes = Some(value);
                        cx.notify();
                    }
                });
            }))
        };
        self.details = Some(State {
            panel,
            key,
            session,
            workspace,
            epoch: self.model.snapshot.epoch.clone(),
            changes,
            agents: String::new(),
            agents_idle: false,
            export: Default::default(),
            agent_read: None,
            agents_changed: false,
            tasks: Tasks::default(),
            files: Files::default(),
            _counts: counts,
            _status: Some(status),
            _attachments: None,
        });
        self.read_detail_agents(cx);
        self.read_detail_files(cx);
    }

    pub(super) fn update_detail_agents(&mut self, events: &[EngineEvent], cx: &mut Cx) {
        let Some(state) = self.valid_details() else {
            return;
        };
        if events.iter().any(|event| {
            matches!(&event.update, EngineUpdate::ItemChanged { session_id, item }
            if session_id == &state.session && item.kind == ItemKind::Subagent)
        }) {
            self.read_detail_agents(cx);
        }
    }

    fn read_detail_agents(&mut self, cx: &mut Cx) {
        let Some(state) = &mut self.details else {
            return;
        };
        state.agents_idle = false;
        if state.agent_read.is_some() {
            state.agents_changed = true;
            return;
        }
        state.agents_changed = false;
        let id = state.session.clone();
        let panel = state.panel;
        let engine = self.host.workspace.clone();
        state.agent_read = Some(cx.spawn(async move |this, cx| {
            let (label, active) = Inspector::agent_summary(engine, id)
                .await
                .unwrap_or_else(|_| ("Subagents unavailable".into(), true));
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.details.as_mut().filter(|v| v.panel == panel) {
                    state.agent_read = None;
                    if state.agents_changed {
                        this.read_detail_agents(cx);
                        return;
                    }
                    state.agents = label;
                    state.agents_idle = !active;
                    cx.notify();
                }
            });
        }));
    }

    fn read_detail_files(&mut self, cx: &mut Cx) {
        let Some(state) = self.valid_details().filter(|s| !s.files.busy) else {
            return;
        };
        let id = state.session.clone();
        let panel = state.panel;
        let offset = state.files.next;
        let engine = self.host.workspace.clone();
        let job = tokio::task::spawn_blocking(move || engine.session_attachments(&id, offset));
        if let Some(state) = &mut self.details {
            state.files.busy = true;
            state._attachments = Some(cx.spawn(async move |this, cx| {
                let files = job.await.ok().and_then(Result::ok);
                let _ = this.update(cx, |this, cx| {
                    if let Some(state) = this.details.as_mut().filter(|v| v.panel == panel) {
                        state.files.accept(files);
                        cx.notify();
                    }
                });
            }));
            cx.notify();
        }
    }

    fn detail_target(&mut self, target: Destination, w: &mut Window, cx: &mut Cx) {
        let Some(state) = self.valid_details() else {
            return;
        };
        let key = state.key;
        let id = state.session.clone();
        if !self.dismiss(cx) {
            return;
        }
        if self.side_shown(key) {
            self.hide_side(key, w, cx);
        }
        if self.active != key
            || self.side_shown(key)
            || self.summary(key).is_none_or(|s| s.id != id)
        {
            return;
        }
        self.show_inspector = true;
        self.sync_surface(w, cx);
        self.inspector.update(cx, |view, cx| match target {
            Destination::Changes => view.show_changes(w, cx),
            Destination::Agents => view.show_subagents(w, cx),
            Destination::Task(task) => view.show_task(&id, &task, w, cx),
        });
    }

    fn detail_attachments(&self, state: &State, p: Palette, cx: &Cx) -> Option<Div> {
        let files = &state.files;
        if files.total == 0 && !files.failed {
            return None;
        }
        let key = state.key;
        let mut list = column()
            .id("details-files")
            .max_h(px(144.))
            .overflow_y_scroll();
        for (item, file) in &files.entries {
            let name = file.name.clone();
            let preview = if file.kind == MessageAttachmentKind::Image {
                self.detail_tile(key, &state.session, item, file, p)
            } else {
                div().flex_none().child(mark("file-document", 16., p.muted))
            };
            let label = conversation::size_label(file.size_bytes);
            let id = state.session.clone();
            let item = item.clone();
            let file = file.clone();
            list = list.child(
                action(
                    format!("details-file-{}", file.id),
                    format!("Inspect {name}"),
                    p,
                    cx,
                    move |s, w, cx| s.inspect_attachment(key, &id, &item, &file, w, cx),
                )
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .child(preview)
                .child(fill().truncate().child(name))
                .child(caption(label, p).flex_shrink_0()),
            );
        }
        let mut section = column()
            .flex_shrink_0()
            .child(
                row()
                    .justify_between()
                    .pr(px(8.))
                    .child(heading("Attachments", p))
                    .when(files.total > 0, |el| {
                        el.child(caption(files.total.to_string(), p))
                    }),
            )
            .child(list);
        if files.failed || files.next < files.total {
            if files.busy {
                section = section.child(caption("Loading…", p).px(px(8.)));
            } else {
                if files.failed {
                    section = section.child(caption("Attachments unavailable", p).px(px(8.)));
                }
                section = section.child(button(
                    "details-more",
                    if files.failed {
                        "Try again"
                    } else {
                        "Show more"
                    },
                    p,
                    cx,
                    |s, _, cx| s.read_detail_files(cx),
                ));
            }
        }
        Some(section)
    }

    fn detail_activity(&self, state: &State, p: Palette, cx: &Cx) -> Option<Div> {
        let tasks = &state.tasks;
        if tasks.headers.is_empty() && !tasks.failed {
            return None;
        }
        let mut section = column()
            .flex_shrink_0()
            .child(heading("Background tasks", p));
        let mut ended = 0;
        for task in &tasks.headers {
            if !task.state.is_live() {
                ended += 1;
                continue;
            }
            let id = task.id.clone();
            let label = task.short_label.as_ref().unwrap_or(&task.label).clone();
            section = section.child(
                action(
                    format!("details-task-{id}"),
                    format!("View background task {label}"),
                    p,
                    cx,
                    move |s, w, cx| s.detail_target(Destination::Task(id.clone()), w, cx),
                )
                .px(px(8.))
                .gap(px(8.))
                .child(mark("pulse", 16., p.muted))
                .child(fill().truncate().child(label))
                .child(mark("chevron-right", 14., p.muted)),
            );
        }
        if ended > 0 {
            section = section.child(
                line()
                    .pl(px(32.))
                    .text_color(p.muted)
                    .child(format!("{ended} ended")),
            );
        }
        if tasks.failed {
            section = section.child(line().text_color(p.muted).child("Tasks unavailable"));
        }
        Some(section)
    }

    pub(super) fn detail_menu(&self, p: Palette, width: f32, height: f32, cx: &Cx) -> Div {
        let menu = panel(p)
            .w(px((width - 16.).clamp(96., 288.)))
            .gap_0()
            .bg(p.background);
        let Some(state) = self.valid_details() else {
            return menu.child(caption("Session unavailable", p).p(px(8.)));
        };
        let key = state.key;
        let Some(session) = self.summary(key) else {
            return menu;
        };
        let control = self.tabs[&key].control();
        let checkout = control.and_then(|c| c.checkout.as_ref());
        let change = self
            .inspector
            .read(cx)
            .changes_summary(session)
            .or(state.changes.as_deref())
            .unwrap_or("Reading changes…");
        let git = change != "No Git";
        let mut location = line()
            .min_h(px(32.))
            .child(mark(
                if checkout.is_some_and(|c| c.is_worktree) {
                    "folder-git-2"
                } else {
                    "folder"
                },
                16.,
                p.muted,
            ))
            .child(div().min_w_0().truncate().child(folder(&state.workspace)));
        if git {
            let branch = checkout
                .map(|b| b.label.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Choose branch");
            location = location.child(
                action(
                    "details-branch",
                    format!("Choose branch, {branch}"),
                    p,
                    cx,
                    move |s, w, cx| s.branch(key, false, w, cx),
                )
                .min_w_0()
                .flex_shrink(1.)
                .px(px(4.))
                .gap(px(5.))
                .text_size(px(p.ui_size - 2.))
                .font_weight(FontWeight::MEDIUM)
                .child(mark("branch", 14., p.muted))
                .child(div().min_w_0().truncate().child(branch.to_owned())),
            );
        }
        let mut workspace = column()
            .flex_shrink_0()
            .child(heading(if git { "Changes" } else { "Workspace" }, p))
            .child(location);
        if git {
            workspace = workspace.child(
                action("details-changes", "View changes", p, cx, |s, w, cx| {
                    s.detail_target(Destination::Changes, w, cx)
                })
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .text_color(p.muted)
                .child(mark("compare", 16., p.muted))
                .child(fill().truncate().child(change.to_owned())),
            );
        }
        let mut list = column()
            .id("details-list")
            .max_h(px((height - 62.).max(40.)))
            .gap(px(8.))
            .overflow_y_scroll()
            .child(workspace)
            .child(
                column()
                    .flex_shrink_0()
                    .child(heading("Environment", p))
                    .child(
                        line()
                            .child(mark("desktop", 16., p.muted))
                            .child("This computer"),
                    ),
            )
            .children(self.detail_attachments(state, p, cx));
        if let Some(detail) = self.side_detail(key, p, cx) {
            list = list.child(
                column()
                    .flex_shrink_0()
                    .child(heading("Side chat", p))
                    .child(detail),
            );
        }
        if !state.agents.is_empty() {
            list = list.child(
                column()
                    .flex_shrink_0()
                    .child(heading("Subagents", p))
                    .child(
                        action("details-agents", "View subagents", p, cx, |s, w, cx| {
                            s.detail_target(Destination::Agents, w, cx)
                        })
                        .px(px(8.))
                        .gap(px(8.))
                        .child(mark("chats", 16., p.muted))
                        .child(fill().truncate().child(state.agents.clone()))
                        .child(mark("chevron-right", 14., p.muted)),
                    ),
            );
        }
        let model = self.model_name(key, false);
        let usage = control
            .and_then(|c| c.latest_turn.as_ref())
            .and_then(|t| t.progress.as_ref())
            .and_then(|v| v.context.as_ref());
        let name = format!("{} · {model}", provider_label(&session.provider));
        let model = column()
            .flex_shrink_0()
            .child(heading("Model", p))
            .child(
                line()
                    .child(sidebar::provider_mark(
                        &session.provider,
                        self.style.preferences.provider_colors,
                        p,
                    ))
                    .child(div().min_w_0().flex_1().child(name)),
            )
            .child(context_row(usage, p));
        menu.child(
            list.children(self.detail_activity(state, p, cx))
                .child(model.child(self.branch_actions(key, p, cx)))
                .children(self.detail_export(state, p, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BackgroundTask, BackgroundTasksSnapshot, Files, MessageAttachment, MessageAttachmentKind,
        SessionAttachmentPage, Tasks,
    };
    use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskKind, BackgroundTaskState};
    #[test]
    fn opening_details_cannot_revive_a_finished_task() {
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
            let mut seen = Tasks::default();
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

            let mut late = Tasks::default();
            late.accept(Some(snapshot));
            late.change(event, 2);
            assert_eq!(late.headers.as_slice(), std::slice::from_ref(&done));
        }
    }
    #[test]
    fn attachment_pages_can_overlap_when_a_message_arrives_and_retry_does_not_skip_a_page() {
        let entries = |ids: &[&str]| SessionAttachmentPage {
            total: 5,
            entries: ids
                .iter()
                .map(|id| {
                    (
                        "message".into(),
                        MessageAttachment {
                            id: id.to_string(),
                            name: "picture.png".into(),
                            kind: MessageAttachmentKind::Image,
                            mime_type: "image/png".into(),
                            size_bytes: 244,
                        },
                    )
                })
                .collect(),
        };
        let mut files = Files::default();
        files.accept(Some(entries(&["a", "b"])));
        files.accept(None);
        assert_eq!(files.next, 2);
        files.accept(Some(entries(&["b", "c"])));
        assert_eq!(files.next, 4);
        assert_eq!(
            files
                .entries
                .iter()
                .map(|(_, file)| file.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        files.accept(Some(entries(&[])));
        assert_eq!(files.next, files.total);
    }
}
