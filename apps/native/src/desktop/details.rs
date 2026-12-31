//! Read the overview only while its popover is open. The view owns its
//! pending reads, so closing it also retires the callbacks for that session.
use crate::history::TaskRoster;
mod export;
mod tasks;
use super::*;
use bytebite_code_contracts::{
    BackgroundTask, MessageAttachment, MessageAttachmentKind, SessionAttachmentPage,
    TurnContextUsage,
};

pub(super) fn trigger_label(tasks: usize, children: usize) -> String {
    let mut label = "Session details".to_owned();
    if tasks > 0 {
        label.push_str(&format!(
            ", {tasks} background task{}",
            if tasks == 1 { "" } else { "s" }
        ));
    }
    if children > 0 {
        label.push_str(&format!(
            ", {children} subagent{} running",
            if children == 1 { "" } else { "s" }
        ));
    }
    label
}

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

pub(super) struct State {
    panel: Uuid,
    key: TabId,
    epoch: String,
    session: String,
    workspace: String,
    changes: Option<String>,
    agents: String,
    agent_items: Option<HashSet<String>>,
    agent_changes: crate::inspector::AgentChanges,
    agents_idle: bool,
    export: export::Feedback,
    tasks: TaskRoster,
    files: Files,
    counts: Option<Task<()>>,
    counts_changed: bool,
    counts_read: Option<Instant>,
    status: Option<Task<()>>,
    agent_read: Option<Task<()>>,
    agents_changed: bool,
    _attachments: Option<Task<()>>,
}

impl State {
    pub(super) fn task_changed(&mut self, session: &str, task: &BackgroundTask, sequence: u32) {
        // While awaiting a replacement transcript, that read already owns
        // event replay. A hidden menu must not collect a second backlog.
        if self.session == session && (self.tasks.ready() || self.status.is_some()) {
            self.tasks.change(task, sequence);
        }
    }
    fn matches(&self, desktop: &Desktop, cx: &App) -> bool {
        desktop.state(cx).active == self.key
            && desktop.model.read(cx).snapshot.epoch == self.epoch
            && desktop
                .summary(self.key, cx)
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
}

impl Desktop {
    #[cfg(feature = "driver")]
    pub(super) fn details_ready(&self, cx: &App) -> bool {
        self.valid_details(cx).is_some_and(|s| {
            self.detail_changes(cx).is_some()
                && s.tasks.ready()
                && s.agent_read.is_none()
                && !s.files.busy
        })
    }

    pub(super) fn detail_changes<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        let state = self.valid_details(cx)?;
        self.inspector
            .read(cx)
            .changes_summary(self.summary(state.key, cx)?)
            .or(state.changes.as_deref())
    }

    #[cfg(feature = "driver")]
    pub(super) fn details_files(&self, cx: &App) -> Option<usize> {
        self.valid_details(cx).map(|s| s.files.entries.len())
    }

    fn valid_details(&self, cx: &App) -> Option<&State> {
        self.details
            .as_ref()
            .filter(|details| details.matches(self, cx))
    }

    pub(super) fn read_details(&mut self, cx: &mut Cx) {
        let key = self.state(cx).active;
        let Some(summary) = self.summary(key, cx) else {
            return;
        };
        let session = summary.id.clone();
        let workspace = summary.workspace.clone();
        let panel = Uuid::new_v4();
        self.details = Some(State {
            panel,
            key,
            session,
            workspace,
            epoch: self.model.read(cx).snapshot.epoch.clone(),
            changes: None,
            agents: String::new(),
            agent_items: None,
            agent_changes: Default::default(),
            agents_idle: false,
            export: Default::default(),
            agent_read: None,
            agents_changed: false,
            tasks: TaskRoster::default(),
            files: Files::default(),
            counts: None,
            counts_changed: false,
            counts_read: None,
            status: None,
            _attachments: None,
        });
        self.load_detail_tasks(key, cx);
        self.refresh_detail_changes(false, cx);
        self.read_detail_agents(cx);
        self.read_detail_files(cx);
    }

    // A changed subscription can omit the last task event. Retire a pre-gap
    // read, but keep this popover's files, export and focus intact.
    pub(super) fn invalidate_detail_tasks(&mut self, cx: &App) {
        if self.state(cx).popover != Some(Popover::Detail) || self.valid_details(cx).is_none() {
            return;
        }
        if let Some(state) = &mut self.details {
            state.status = None;
            state.tasks = TaskRoster::default();
            state.agent_read = None;
            state.agent_items = None;
            state.agents.clear();
            state.agents_idle = false;
        }
    }

    pub(super) fn resume_detail_tasks(&mut self, key: TabId, cx: &mut Cx) {
        if self.usage_watch.visible
            && self.state(cx).popover == Some(Popover::Detail)
            && self.valid_details(cx).is_some_and(|state| {
                state.key == key && state.status.is_none() && !state.tasks.ready()
            })
            && self.tab(key, cx).is_some_and(|tab| tab.opening.is_none())
        {
            self.load_detail_tasks(key, cx);
            self.read_detail_agents(cx);
        }
    }

    // On recovery, reuse the replacement transcript's event-fenced headers.
    // The initial open and a failed transcript can still read independently.
    fn load_detail_tasks(&mut self, key: TabId, cx: &mut Cx) {
        let Some(state) = self.details.as_mut() else {
            return;
        };
        if let Some(history) = self
            .tabs
            .get(&key)
            .map(|v| v.read(cx))
            .filter(|tab| !tab.loading.behind)
            .and_then(|tab| tab.history.as_ref())
            .filter(|h| {
                h.control.session_id == state.session
                    && h.control.epoch == state.epoch
                    && h.tasks.ready()
                    && !h.tasks.failed()
            })
        {
            state.tasks.clone_from(&history.tasks);
            return;
        }
        let engine = self.host.workspace.clone();
        let id = state.session.clone();
        let panel = state.panel;
        let job = tokio::task::spawn_blocking(move || engine.read_background_tasks(&id).ok());
        state.status = Some(cx.spawn(async move |this, cx| {
            let tasks = job.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.details.as_mut().filter(|v| v.panel == panel) {
                    state.tasks.accept(
                        tasks.filter(|s| s.epoch == state.epoch && s.session_id == state.session),
                    );
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn refresh_detail_changes(&mut self, focus: bool, cx: &mut Cx) {
        let Some(state) = self.valid_details(cx) else {
            return;
        };
        if self
            .summary(state.key, cx)
            .is_some_and(|s| self.inspector.read(cx).changes_summary(s).is_some())
        {
            // The visible inspector already owns this read.
            return;
        }
        let Some(state) = &mut self.details else {
            return;
        };
        if state.counts.is_some() {
            state.counts_changed |= !focus;
            return;
        }
        if focus
            && state
                .counts_read
                .is_some_and(|at| at.elapsed() < Inspector::CHANGES_FRESH_FOR)
        {
            return;
        }
        state.counts_changed = false;
        let panel = state.panel;
        let read = Inspector::workspace_summary(
            self.host.workspace.clone(),
            state.session.clone(),
            state.workspace.clone(),
        );
        state.counts = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.details.as_mut().filter(|v| v.panel == panel) else {
                    return;
                };
                state.counts = None;
                if state.counts_changed {
                    this.refresh_detail_changes(false, cx);
                    return;
                }
                state.counts_read = result.is_ok().then(Instant::now);
                state.changes = Some(result.unwrap_or_else(|_| "Changes unavailable".into()));
                cx.notify();
            });
        }));
    }

    pub(super) fn detail_workspace(&self, cx: &App) -> Option<&str> {
        self.valid_details(cx).map(|s| s.workspace.as_str())
    }

    pub(super) fn update_detail_agents(&mut self, events: &[EngineEvent], cx: &mut Cx) {
        if self.valid_details(cx).is_some()
            && let Some(state) = &mut self.details
            && state.agent_changes.changed(&state.session, events)
        {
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
            let agents = Inspector::agent_summary(engine, id).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.details.as_mut().filter(|v| v.panel == panel) {
                    state.agent_read = None;
                    if state.agents_changed {
                        this.read_detail_agents(cx);
                        return;
                    }
                    if let Ok(agents) = agents {
                        state.agents = agents.label;
                        state.agent_changes = agents.changes;
                        state.agents_idle = !agents.active;
                        state.agent_items = Some(agents.items);
                    } else {
                        state.agents = "Subagents unavailable".into();
                        state.agents_idle = false;
                        state.agent_items = None;
                    }
                    cx.notify();
                }
            });
        }));
    }

    fn read_detail_files(&mut self, cx: &mut Cx) {
        let Some(state) = self.valid_details(cx).filter(|s| !s.files.busy) else {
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
        let Some(state) = self.valid_details(cx) else {
            return;
        };
        let key = state.key;
        let id = state.session.clone();
        if !self.reveal_details(key, &id, w, cx) {
            return;
        }
        self.inspector.update(cx, |view, cx| match target {
            Destination::Changes => view.show_changes(w, cx),
            Destination::Agents => view.show_subagents(w, cx),
        });
    }

    pub(super) fn view_subagent(
        &mut self,
        key: TabId,
        session: &str,
        item: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.state(cx).active != key {
            self.activate(key, w, cx);
        }
        if self.state(cx).active != key || !self.reveal_details(key, session, w, cx) {
            return;
        }
        self.tabs[&key].update(cx, |tab, cx| {
            if let Some(history) = tab
                .history
                .as_ref()
                .filter(|h| h.control.session_id == session)
            {
                self.inspector
                    .update(cx, |view, cx| view.show_subagent(history, item, w, cx));
            }
        });
    }

    fn reveal_details(&mut self, key: TabId, id: &str, w: &mut Window, cx: &mut Cx) -> bool {
        if !self.dismiss(cx) {
            return false;
        }
        if self.side_shown(key, cx) {
            self.hide_side(key, w, cx);
        }
        if self.state(cx).active != key
            || self.side_shown(key, cx)
            || self.summary(key, cx).is_none_or(|s| s.id != id)
        {
            return false;
        }
        self.show_inspector = true;
        self.sync_surface(w, cx);
        true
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
                self.detail_tile(key, &state.session, item, file, p, cx)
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

    pub(super) fn detail_menu(
        &self,
        p: Palette,
        width: f32,
        height: f32,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let menu = panel(p)
            .w(px((width - 16.).clamp(96., 288.)))
            .gap_0()
            .bg(p.background);
        let Some(state) = self.valid_details(cx) else {
            return menu.child(caption("Session unavailable", p).p(px(8.)));
        };
        let key = state.key;
        let Some(session) = self.summary(key, cx) else {
            return menu;
        };
        let control = self.tabs[&key].read(cx).control();
        let checkout = control.and_then(|c| c.checkout.as_ref());
        let change = self.detail_changes(cx).unwrap_or("Reading changes…");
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
        let model = self.tabs[&key].read(cx).model_name(false, cx);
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
                        cx.global::<Appearance>().preferences.provider_colors,
                        p,
                    ))
                    .child(div().min_w_0().flex_1().child(name)),
            )
            .child(context_row(usage, p));
        menu.child(
            list.children(self.detail_activity(state, p, window, cx))
                .child(model.child(self.branch_actions(key, p, cx)))
                .children(self.detail_export(state, p, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Files, MessageAttachment, MessageAttachmentKind, SessionAttachmentPage};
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
