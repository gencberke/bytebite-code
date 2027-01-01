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
use bytebite_code_native_client::workspace_access::LocalWorkspace;

type ViewCx<'a> = Context<'a, Details>;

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

/// One opening of the popover. Dropping it drops its reads, so a late result
/// cannot reach the next one.
pub(super) struct Details {
    services: Services,
    engine: LocalWorkspace,
    // A closed tab must not stay alive behind its popover.
    conversation: WeakEntity<Conversation>,
    inspector: Entity<Inspector>,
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
    /// What changed during a read, or for the agents at all, while the
    /// window was hidden.
    counts_unseen: bool,
    agents_unseen: bool,
    status: Option<Task<()>>,
    agent_read: Option<Task<()>>,
    agents_changed: bool,
    _attachments: Option<Task<()>>,
}

/// What leads out of the popover. The window decides where it goes.
pub(super) enum Event {
    Changes,
    Agents,
    Task(BackgroundTask),
    Attachment(String, MessageAttachment),
    Branch,
}
impl EventEmitter<Event> for Details {}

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

impl Desktop {
    #[cfg(feature = "driver")]
    pub(super) fn driver_details<'a>(&self, cx: &'a App) -> Option<&'a Details> {
        self.details.as_ref().map(|view| view.read(cx))
    }

    pub(super) fn open_details(&mut self, w: &mut Window, cx: &mut Cx) {
        let key = self.state(cx).active;
        let Some(summary) = self.summary(key, cx).cloned() else {
            return;
        };
        let view =
            cx.new(|cx| Details::new(&self.tabs[&key], &summary, self.inspector.clone(), cx));
        cx.observe(&view, |this, _, cx| this.redraw(cx)).detach();
        cx.subscribe_in(&view, w, Self::handle_details).detach();
        self.details = Some(view);
    }

    fn handle_details(
        &mut self,
        view: &Entity<Details>,
        event: &Event,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let details = view.read(cx);
        let key = details.key;
        let session = details.session.clone();
        match event {
            Event::Changes | Event::Agents => {
                if !self.reveal_details(key, &session, w, cx) {
                    return;
                }
                self.inspector.update(cx, |view, cx| match event {
                    Event::Changes => view.show_changes(w, cx),
                    _ => view.show_subagents(w, cx),
                });
            }
            Event::Task(task) => self.jump_to_task(key, task, w, cx),
            Event::Attachment(item, file) => {
                self.inspect_attachment(key, &session, item, file, w, cx)
            }
            Event::Branch => self.branch(key, false, w, cx),
        }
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
        let sections = self
            .details
            .as_ref()
            .filter(|view| view.read(cx).valid(cx))
            .and_then(|view| {
                let key = view.read(cx).key;
                let side = self.side_detail(key, p, cx);
                let branches = self.branch_actions(key, p, cx);
                view.update(cx, |view, cx| {
                    view.sections(side, branches, p, height, window, cx)
                })
            });
        match sections {
            Some(sections) => menu.child(sections),
            None => menu.child(caption("Session unavailable", p).p(px(8.))),
        }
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
}

impl Details {
    fn new(
        conversation: &Entity<Conversation>,
        summary: &SessionSummary,
        inspector: Entity<Inspector>,
        cx: &mut ViewCx,
    ) -> Self {
        let tab = conversation.read(cx);
        let services = tab.services.clone();
        let mut view = Self {
            engine: tab.workspace.clone(),
            conversation: conversation.downgrade(),
            inspector,
            key: tab.key,
            epoch: services.model.read(cx).snapshot.epoch.clone(),
            services,
            session: summary.id.clone(),
            workspace: summary.workspace.clone(),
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
            counts_unseen: false,
            agents_unseen: false,
            status: None,
            _attachments: None,
        };
        view.load_tasks(cx);
        view.refresh_changes(false, cx);
        view.read_agents(cx);
        view.read_files(cx);
        view
    }

    fn state<'a>(&self, cx: &'a App) -> &'a WindowState {
        self.services.window_state.read(cx)
    }

    fn tab<'a>(&self, cx: &'a App) -> Option<&'a Conversation> {
        Some(self.conversation.upgrade()?.read(cx))
    }

    // The Session this popover opened for, while its tab still shows it.
    fn summary<'a>(&self, cx: &'a App) -> Option<&'a SessionSummary> {
        if self.state(cx).active != self.key
            || self.services.model.read(cx).snapshot.epoch != self.epoch
        {
            return None;
        }
        self.tab(cx)?
            .summary(cx)
            .filter(|s| s.id == self.session && s.workspace == self.workspace)
    }

    fn valid(&self, cx: &App) -> bool {
        self.summary(cx).is_some()
    }

    fn open(&self, cx: &App) -> bool {
        self.state(cx).popover == Some(Popover::Detail)
    }

    #[cfg(feature = "driver")]
    pub(super) fn ready(&self, cx: &App) -> bool {
        self.changes(cx).is_some()
            && self.tasks.ready()
            && self.agent_read.is_none()
            && !self.files.busy
    }

    pub(super) fn changes<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        let summary = self.summary(cx)?;
        self.inspector
            .read(cx)
            .changes_summary(summary)
            .or(self.changes.as_deref())
    }

    #[cfg(feature = "driver")]
    pub(super) fn driver_files(&self, cx: &App) -> Option<usize> {
        self.valid(cx).then_some(self.files.entries.len())
    }

    pub(super) fn task_changed(&mut self, session: &str, task: &BackgroundTask, sequence: u32) {
        // While awaiting a replacement transcript, that read already owns
        // event replay. A hidden menu must not collect a second backlog.
        if self.session == session && (self.tasks.ready() || self.status.is_some()) {
            self.tasks.change(task, sequence);
        }
    }

    // A changed subscription can omit the last task event. Retire a pre-gap
    // read, but keep this popover's files, export and focus intact.
    pub(super) fn invalidate_tasks(&mut self, cx: &App) {
        if !self.open(cx) || !self.valid(cx) {
            return;
        }
        self.status = None;
        self.tasks = TaskRoster::default();
        self.agent_read = None;
        self.agent_items = None;
        self.agents.clear();
        self.agents_idle = false;
    }

    /// Read again after a gap, once the transcript of `loaded` has settled.
    pub(super) fn resume_tasks(&mut self, loaded: TabId, cx: &mut ViewCx) {
        if self.open(cx)
            && self.valid(cx)
            && self.key == loaded
            && self.status.is_none()
            && !self.tasks.ready()
            && self.tab(cx).is_some_and(|tab| tab.opening.is_none())
        {
            self.load_tasks(cx);
            self.read_agents(cx);
        }
    }

    // On recovery, reuse the replacement transcript's event-fenced headers.
    // The initial open and a failed transcript can still read independently.
    fn load_tasks(&mut self, cx: &mut ViewCx) {
        if let Some(history) = self
            .tab(cx)
            .filter(|tab| !tab.loading.behind)
            .and_then(|tab| tab.history.as_ref())
            .filter(|h| {
                h.control.session_id == self.session
                    && h.control.epoch == self.epoch
                    && h.tasks.ready()
                    && !h.tasks.failed()
            })
        {
            self.tasks.clone_from(&history.tasks);
            return;
        }
        let engine = self.engine.clone();
        let id = self.session.clone();
        let job = tokio::task::spawn_blocking(move || engine.read_background_tasks(&id).ok());
        self.status = Some(cx.spawn(async move |this, cx| {
            let tasks = job.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.tasks.accept(
                    tasks.filter(|s| s.epoch == this.epoch && s.session_id == this.session),
                );
                cx.notify();
            });
        }));
    }

    pub(super) fn refresh_changes(&mut self, focus: bool, cx: &mut ViewCx) {
        if focus && std::mem::take(&mut self.agents_unseen) && self.valid(cx) {
            self.read_agents(cx);
        }
        let Some(summary) = self.summary(cx) else {
            return;
        };
        if self.inspector.read(cx).changes_summary(summary).is_some() {
            // The visible inspector already owns this read.
            return;
        }
        if self.counts.is_some() {
            self.counts_changed |= !focus || std::mem::take(&mut self.counts_unseen);
            return;
        }
        if focus
            && self
                .counts_read
                .is_some_and(|at| at.elapsed() < Inspector::CHANGES_FRESH_FOR)
        {
            return;
        }
        self.counts_changed = false;
        self.counts_unseen = false;
        let read = Inspector::workspace_summary(
            self.engine.clone(),
            self.session.clone(),
            self.workspace.clone(),
        );
        self.counts = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                this.counts = None;
                if this.counts_changed {
                    this.refresh_changes(false, cx);
                    return;
                }
                // The return reads what changed unseen during this read.
                let current = result.is_ok() && !std::mem::take(&mut this.counts_unseen);
                this.counts_read = current.then(Instant::now);
                this.changes = Some(result.unwrap_or_else(|_| "Changes unavailable".into()));
                cx.notify();
            });
        }));
    }

    /// A hidden window only notes the change, so its return reads once.
    pub(super) fn refresh_changes_if(
        &mut self,
        affected: impl FnOnce(&str) -> bool,
        visible: bool,
        cx: &mut ViewCx,
    ) {
        if !self.valid(cx) || !affected(&self.workspace) {
            return;
        }
        if visible {
            self.refresh_changes(false, cx);
        } else {
            self.counts_read = None;
            self.counts_unseen |= self.counts.is_some();
        }
    }

    pub(super) fn update_agents(&mut self, events: &[EngineEvent], visible: bool, cx: &mut ViewCx) {
        if !self.valid(cx) || !self.agent_changes.changed(&self.session, events) {
            return;
        }
        if visible {
            self.read_agents(cx);
        } else {
            self.agents_unseen = true;
        }
    }

    fn read_agents(&mut self, cx: &mut ViewCx) {
        self.agents_idle = false;
        if self.agent_read.is_some() {
            self.agents_changed = true;
            return;
        }
        self.agents_changed = false;
        let id = self.session.clone();
        let engine = self.engine.clone();
        self.agent_read = Some(cx.spawn(async move |this, cx| {
            let agents = Inspector::agent_summary(engine, id).await;
            let _ = this.update(cx, |this, cx| {
                this.agent_read = None;
                if this.agents_changed {
                    this.read_agents(cx);
                    return;
                }
                if let Ok(agents) = agents {
                    this.agents = agents.label;
                    this.agent_changes = agents.changes;
                    this.agents_idle = !agents.active;
                    this.agent_items = Some(agents.items);
                } else {
                    this.agents = "Subagents unavailable".into();
                    this.agents_idle = false;
                    this.agent_items = None;
                }
                cx.notify();
            });
        }));
    }

    fn read_files(&mut self, cx: &mut ViewCx) {
        if !self.valid(cx) || self.files.busy {
            return;
        }
        let id = self.session.clone();
        let offset = self.files.next;
        let engine = self.engine.clone();
        let job = tokio::task::spawn_blocking(move || engine.session_attachments(&id, offset));
        self.files.busy = true;
        self._attachments = Some(cx.spawn(async move |this, cx| {
            let files = job.await.ok().and_then(Result::ok);
            let _ = this.update(cx, |this, cx| {
                this.files.accept(files);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn show(&self, event: Event, cx: &mut ViewCx) {
        if self.valid(cx) {
            cx.emit(event);
        }
    }

    fn attachments(&self, tab: &Conversation, p: Palette, cx: &ViewCx) -> Option<Div> {
        let files = &self.files;
        if files.total == 0 && !files.failed {
            return None;
        }
        let mut list = column()
            .id("details-files")
            .max_h(px(144.))
            .overflow_y_scroll();
        for (item, file) in &files.entries {
            let name = file.name.clone();
            let preview = if file.kind == MessageAttachmentKind::Image {
                tab.detail_tile(&self.session, item, file, p, cx)
            } else {
                div().flex_none().child(mark("file-document", 16., p.muted))
            };
            let label = conversation::size_label(file.size_bytes);
            let item = item.clone();
            let file = file.clone();
            list = list.child(
                action(
                    format!("details-file-{}", file.id),
                    format!("Inspect {name}"),
                    p,
                    cx,
                    move |_, _, cx| cx.emit(Event::Attachment(item.clone(), file.clone())),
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
                    |s, _, cx| s.read_files(cx),
                ));
            }
        }
        Some(section)
    }

    /// The window draws what belongs to Side chat and forks.
    fn sections(
        &self,
        side: Option<Stateful<Div>>,
        branches: Div,
        p: Palette,
        height: f32,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Stateful<Div>> {
        let session = self.summary(cx)?;
        let tab = self.tab(cx)?;
        let control = tab.control();
        let checkout = control.and_then(|c| c.checkout.as_ref());
        let change = self.changes(cx).unwrap_or("Reading changes…");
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
            .child(div().min_w_0().truncate().child(folder(&self.workspace)));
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
                    |_, _, cx| cx.emit(Event::Branch),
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
                action("details-changes", "View changes", p, cx, |s, _, cx| {
                    s.show(Event::Changes, cx)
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
            .children(self.attachments(tab, p, cx));
        if let Some(detail) = side {
            list = list.child(
                column()
                    .flex_shrink_0()
                    .child(heading("Side chat", p))
                    .child(detail),
            );
        }
        if !self.agents.is_empty() {
            list = list.child(
                column()
                    .flex_shrink_0()
                    .child(heading("Subagents", p))
                    .child(
                        action("details-agents", "View subagents", p, cx, |s, _, cx| {
                            s.show(Event::Agents, cx)
                        })
                        .px(px(8.))
                        .gap(px(8.))
                        .child(mark("chats", 16., p.muted))
                        .child(fill().truncate().child(self.agents.clone()))
                        .child(mark("chevron-right", 14., p.muted)),
                    ),
            );
        }
        let model = tab.model_name(false, cx);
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
        Some(
            list.children(self.activity(p, window, cx))
                .child(model.child(branches))
                .children(self.export_section(p, cx)),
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

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window_tests {
    use super::super::test_window::on_a_window;
    use core::prelude::v1::test;

    #[test]
    fn a_hidden_window_reads_its_changes_once_when_it_returns() {
        let name = "desktop::details::window_tests::a_hidden_window_reads_its_changes_once_when_it_returns";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.act(|this, window, cx| this.open_details(window, cx));
            // A read is under way, or its result is here.
            let read = |this: &super::Desktop, cx: &gpui::App| {
                let details = this.details.as_ref().unwrap().read(cx);
                details.counts.is_some() || details.changes.is_some()
            };
            shown.act(|this, window, cx| {
                this.sync_window_reads(false, cx);
                this.details.clone().unwrap().update(cx, |view, _| {
                    view.counts = None;
                    view.changes = None;
                });
                this.refresh_workspace_views(|_| true, window, cx);
            });
            assert!(!shown.read(read), "a hidden window read its changes");
            // A change during a read waits for the return as well.
            shown.act(|this, window, cx| {
                this.details.clone().unwrap().update(cx, |view, cx| {
                    view.refresh_changes(false, cx);
                    assert!(view.counts.is_some());
                });
                this.refresh_workspace_views(|_| true, window, cx);
                let details = this.details.as_ref().unwrap().read(cx);
                assert!(!details.counts_changed && details.counts_unseen);
            });
            for _ in 0..400 {
                if shown.read(|this, cx| this.details.as_ref().unwrap().read(cx).counts.is_none()) {
                    break;
                }
                shown.settle();
            }
            shown.act(|this, _, cx| {
                this.details.clone().unwrap().update(cx, |view, _| {
                    assert!(view.counts.is_none() && view.counts_read.is_none());
                    view.changes = None;
                });
            });
            shown.act(|this, _, cx| this.sync_window_reads(true, cx));
            assert!(shown.read(read), "the change is not read after a return");
        });
    }
}
