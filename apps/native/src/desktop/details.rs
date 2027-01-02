//! Session details stay open beside the conversation (D-107). The card reads
//! only while a pane shows it. The view owns its pending reads, so closing it
//! also retires the callbacks for that session.
use crate::history::TaskRoster;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod drawn;
mod export;
mod tasks;
use super::*;
use bytebite_code_contracts::{
    BackgroundTask, MessageAttachment, MessageAttachmentKind, SessionAttachmentPage, SubagentState,
    TurnContextUsage,
};
use bytebite_code_native::inspector::marks::{Badge, child_mark};
use bytebite_code_native::inspector::{AgentLine, ChangeSummary, change_counts};
use bytebite_code_native::tooltip::Tooltip;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui_component::scroll::ScrollableElement;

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

/// The details and the space on both sides of them.
const ROOM: f32 = 320.;
const WIDTH: f32 = 288.;

/// Whether a pane has room for the details beside its conversation. In a
/// narrower one they lie over it.
pub(super) fn stands_beside(width: f32, column: f32) -> bool {
    width >= column + 24. + ROOM
}

/// What stays free at the left and at the right of the conversation. It moves
/// into the free space at its left, and no further than the details need. It
/// never gets narrower for them: without that space they lie over it.
pub(super) fn margins(width: f32, column: f32) -> (f32, f32) {
    (
        (width - ROOM - column - 96.).clamp(0., ROOM),
        (width - column - 24.).clamp(0., ROOM),
    )
}

/// What the pane around the card passes in.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Card {
    pub key: TabId,
    pub width: f32,
    pub height: f32,
    /// Nothing lies under the details, so they stand on the main frame itself
    /// (D-112). Over the conversation they need a surface of their own.
    pub beside: bool,
}

#[derive(Default)]
struct Files {
    entries: Vec<(String, MessageAttachment)>,
    total: u32,
    next: u32,
    busy: bool,
    failed: bool,
    /// A later message has files that the first page does not hold yet.
    behind: bool,
}

impl Files {
    /// Whether a message brought a file that is not in the list.
    fn misses(&self, item: &HistoryItem) -> bool {
        (item.attachments.iter().flatten())
            .any(|new| self.entries.iter().all(|(_, file)| file.id != new.id))
    }

    /// Takes the first page again. The newest files come first, so the new ones stand before
    /// those it also holds.
    fn accept_latest(&mut self, page: Option<SessionAttachmentPage>) {
        self.busy = false;
        self.failed = page.is_none();
        // A retry then asks for the same page.
        self.behind |= self.failed;
        let Some(page) = page else { return };
        self.total = page.total;
        let known: HashSet<_> = self.entries.iter().map(|(_, file)| &file.id).collect();
        let mut latest: Vec<_> = (page.entries.iter())
            .filter(|(_, file)| !known.contains(&file.id))
            .cloned()
            .collect();
        if latest.len() < page.entries.len() {
            latest.append(&mut self.entries);
        }
        // Without one in common there may be files between the two.
        self.entries = latest;
        self.next = self.entries.len() as u32;
    }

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

/// A list that folds to one row, which says how much it holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Fold {
    Agents,
    Tasks,
    Attachments,
    Terminal,
}

/// The card for one Session. Dropping it drops its reads, so a late result
/// cannot reach the next one.
pub(super) struct Details {
    services: Services,
    engine: LocalWorkspace,
    // A closed tab must not stay alive behind its card.
    conversation: WeakEntity<Conversation>,
    inspector: Entity<Inspector>,
    key: TabId,
    epoch: String,
    session: String,
    workspace: String,
    changes: Option<ChangeSummary>,
    focus: FocusHandle,
    open: HashSet<Fold>,
    agents: Vec<AgentLine>,
    agents_failed: bool,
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
    /// The inspector answered for the changes when it was last asked.
    supplied: bool,
}

/// What leads out of the card. The window decides where it goes.
pub(super) enum Event {
    Changes,
    Agent(String),
    Task(BackgroundTask),
    Attachment(String, MessageAttachment),
    /// Where its row is, for the menu.
    Branch(Bounds<Pixels>),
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

fn section(label: &'static str, p: Palette) -> Div {
    column().flex_shrink_0().child(heading(label, p))
}

/// The one row shape: an icon, a name, and a quiet value at the end.
pub(super) fn filled<E: ParentElement + Styled>(
    row: E,
    icon: Option<AnyElement>,
    name: impl IntoElement,
    value: Option<AnyElement>,
) -> E {
    row.w_full()
        .flex_shrink_0()
        .h(px(28.))
        .px(px(8.))
        .gap(px(8.))
        .child(
            div()
                .flex()
                .flex_none()
                .size(px(16.))
                .items_center()
                .justify_center()
                .children(icon),
        )
        .child(fill().truncate().child(name))
        .children(value)
}

fn glyph(name: &'static str, p: Palette) -> Option<AnyElement> {
    Some(mark(name, 16., p.muted).into_any_element())
}

fn value(text: impl Into<SharedString>, p: Palette) -> Option<AnyElement> {
    Some(caption(text, p).flex_none().into_any_element())
}

/// The beta's ring: a track at a quarter strength and the used part over it.
fn context_ring(fraction: f64, ink: Hsla) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let radius = 6.;
            let at = |turn: f64| {
                let angle = turn * std::f64::consts::TAU;
                bounds.center()
                    + point(
                        px(angle.sin() as f32 * radius),
                        px(-angle.cos() as f32 * radius),
                    )
            };
            let mut arc = |turn: f64, ink: Hsla| {
                let mut path = gpui::PathBuilder::default().with_style(gpui::PathStyle::Stroke(
                    gpui::StrokeOptions {
                        line_width: 2.,
                        line_cap: gpui::LineCap::Round,
                        ..Default::default()
                    },
                ));
                path.move_to(at(0.));
                // Half a turn at most in one arc, so its way round is never in doubt.
                for part in [turn.min(0.5), turn]
                    .into_iter()
                    .take(if turn > 0.5 { 2 } else { 1 })
                {
                    let radii = point(px(radius), px(radius));
                    path.arc_to(radii, px(0.), false, true, at(part));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, ink);
                }
            };
            arc(1., ink.opacity(0.25));
            if fraction > 0. {
                arc(fraction, ink);
            }
        },
    )
    .size(px(16.))
    .flex_none()
}

/// "138k", as the card has no room for every digit.
fn thousands(tokens: u32) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..999_500 => format!("{}k", (f64::from(tokens) / 1_000.).round()),
        _ => {
            let millions = (f64::from(tokens) / 100_000.).round() / 10.;
            format!("{millions}M")
        }
    }
}

/// The part of the context window in use, and its ink: nearly full is a danger.
fn context_share(used: u32, limit: u32, p: Palette) -> (f64, Hsla) {
    let fraction = (f64::from(used) / f64::from(limit)).min(1.);
    (fraction, if fraction >= 0.9 { p.danger } else { p.muted })
}

/// The ring alone with its words, for the line under the message box. Without
/// a reported window size there is no share to draw.
pub(super) fn context_mark(
    usage: &TurnContextUsage,
    p: Palette,
) -> Option<(impl IntoElement, SharedString)> {
    let limit = usage.max_tokens.filter(|n| *n > 0)?;
    let (fraction, ink) = context_share(usage.used_tokens, limit, p);
    let words = format!(
        "{:.0}% context · {} of {}",
        fraction * 100.,
        thousands(usage.used_tokens),
        thousands(limit)
    );
    Some((context_ring(fraction, ink), words.into()))
}

fn context_row(usage: Option<&TurnContextUsage>, p: Palette) -> Div {
    let ring = |fraction, ink| Some(context_ring(fraction, ink).into_any_element());
    let quiet = |name: String| filled(row().text_color(p.muted), ring(0., p.muted), name, None);
    let Some(usage) = usage else {
        return quiet("Context not reported yet".into());
    };
    let used = thousands(usage.used_tokens);
    let Some(limit) = usage.max_tokens.filter(|n| *n > 0) else {
        return quiet(format!("{used} tokens, window size not reported"));
    };
    let (fraction, ink) = context_share(usage.used_tokens, limit, p);
    filled(
        row().when(ink == p.danger, |row| row.text_color(p.danger)),
        ring(fraction, ink),
        format!("{:.0}% context", fraction * 100.),
        value(format!("{used} of {}", thousands(limit)), p),
    )
}

impl Desktop {
    #[cfg(feature = "driver")]
    pub(super) fn driver_details<'a>(&self, cx: &'a App) -> Option<&'a Details> {
        self.details.as_ref().map(|view| view.read(cx))
    }

    /// Nothing but its button and Escape closes the card. It follows the
    /// Session in the active pane.
    pub(super) fn toggle_details(&mut self, window: &mut Window, cx: &mut Cx) {
        if (self.search.is_some() && !self.visible_find(cx)) || !self.dismiss(cx) {
            return;
        }
        if !self.close_details(window, cx) {
            self.window_state
                .update(cx, |state, _| state.details = true);
            cx.notify();
        }
    }

    /// Returns whether it was open.
    pub(super) fn close_details(&mut self, window: &mut Window, cx: &mut Cx) -> bool {
        if !self.state(cx).details {
            return false;
        }
        self.window_state
            .update(cx, |state, _| state.details = false);
        let held = (self.details.take())
            .is_some_and(|view| view.read(cx).focus.contains_focused(window, cx));
        if held {
            self.focus_editor(window, cx);
        }
        cx.notify();
        true
    }

    /// The pane that draws the active Session keeps the card on it. Where no
    /// pane can show the card, nothing is read for it.
    pub(super) fn follow_details(&mut self, shown: bool, window: &mut Window, cx: &mut Cx) {
        let key = self.state(cx).active;
        let shown = shown && self.state(cx).details;
        let Some(summary) = self.summary(key, cx).filter(|_| shown).cloned() else {
            self.details = None;
            return;
        };
        if let Some(view) = &self.details {
            let view = view.read(cx);
            if view.key == key && view.valid(cx) {
                return;
            }
        }
        let view =
            cx.new(|cx| Details::new(&self.tabs[&key], &summary, self.inspector.clone(), cx));
        // What the card reads changes nothing around it.
        cx.observe(&view, |this, _, cx| {
            App::notify(cx, this.details_card.entity_id())
        })
        .detach();
        cx.subscribe_in(&view, window, Self::handle_details)
            .detach();
        self.details = Some(view);
        App::notify(cx, self.details_card.entity_id());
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
            Event::Changes => {
                if self.reveal_details(key, &session, w, cx) {
                    self.inspector
                        .update(cx, |view, cx| view.show_changes(w, cx));
                }
            }
            Event::Agent(item) => {
                if !self.reveal_details(key, &session, w, cx) {
                    return;
                }
                // The list stays behind the one that was chosen. It is all
                // there is for a child whose history is not loaded.
                self.inspector
                    .update(cx, |view, cx| view.show_subagents(w, cx));
                self.view_subagent(key, &session, item, w, cx);
            }
            Event::Task(task) => self.jump_to_task(key, task, w, cx),
            Event::Attachment(item, file) => {
                self.inspect_attachment(key, &session, item, file, w, cx)
            }
            Event::Branch(row) => {
                self.branch(key, false, w, cx);
                let row = *row;
                self.window_state.update(cx, |state, _| {
                    if state.popover == Some(Popover::Checkout) {
                        state.menu_anchor = row;
                        state.menu_trigger = Some("details-branch".into());
                    }
                });
            }
        }
    }

    /// The card in the corner of its pane. Presses beside it reach what they hit.
    pub(super) fn mount_details(&self, card: Card, window: &Window, cx: &Cx) -> Div {
        div()
            .absolute()
            .top(px(2.))
            .right(px(8.))
            .child(Region::mount(
                &self.details_card,
                card,
                StyleRefinement::default(),
                window,
                cx,
            ))
    }

    pub(super) fn draw_details(
        &mut self,
        card: &Card,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let style = cx.global::<Appearance>();
        let mut p = style.palette;
        if p.dark {
            // Quiet text is a step stronger here, as it is in a translucent window.
            let mut preferences = style.preferences.clone();
            preferences.translucency = bytebite_code_contracts::Translucency::Low;
            p.muted = Palette::from_preferences(&preferences, true).muted;
        }
        let sections = self.details.clone().and_then(|view| {
            let side = self.side_detail(card.key, p, cx);
            let branches = self.branch_actions(card.key, p, cx);
            let computers = self.sidebar.read(cx).sidebar_state.this_computer();
            view.update(cx, |view, cx| {
                view.sections(side, branches, computers, p, window, cx)
            })
        });
        let Some(sections) = sections else {
            return Empty.into_any_element();
        };
        let surface = if card.beside {
            // The rows stand where they do on the card, which has a border.
            column()
                .p(px(7.))
                .text_color(p.foreground)
                .text_size(px(p.ui_size))
        } else {
            let mut shadow = p.floating_shadow();
            let light = white().opacity(if p.dark { 0.1 } else { 0.9 });
            shadow.push(BoxShadow::new(px(0.), px(1.), light).inset());
            panel(p)
                .gap_0()
                .rounded(px(16.))
                .bg(p.background)
                .shadow(shadow)
        };
        let surface = surface
            .id("session-details")
            .when_some(self.details.as_ref(), |d, view| {
                d.track_focus(&view.read(cx).focus)
            })
            .role(Role::Group)
            .aria_label("Session details")
            .w(px((card.width - 16.).clamp(96., WIDTH)))
            .max_h(px(card.height.max(40.)))
            .occlude()
            .child(
                column()
                    .id("details-list")
                    .min_h_0()
                    .gap(px(12.))
                    .overflow_y_scrollbar()
                    .children(sections),
            );
        motion::floating("details-card", surface, true, cx)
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

    pub(super) fn reveal_details(
        &mut self,
        key: TabId,
        id: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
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
            focus: cx.focus_handle(),
            open: HashSet::new(),
            agents: Vec::new(),
            agents_failed: false,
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
            supplied: false,
        };
        // Files reads the same counts while it is shown. The card takes the last ones over, and
        // reads by itself from then on.
        cx.observe(&view.inspector.clone(), |this, _, cx| {
            this.follow_inspector(cx)
        })
        .detach();
        view.follow_inspector(cx);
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
        self.state(cx).details
    }

    fn is_open(&self, fold: Fold) -> bool {
        self.open.contains(&fold)
    }

    /// The row that stands for a fold, and shows what it holds on a press.
    fn fold(
        &self,
        fold: Fold,
        label: impl Into<SharedString>,
        icon: Option<AnyElement>,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let open = self.is_open(fold);
        let label = label.into();
        let arrow = if open {
            "chevron-down-md"
        } else {
            "chevron-right-md"
        };
        filled(
            self.fold_control(fold, label.clone(), p, cx),
            icon,
            label,
            glyph(arrow, p),
        )
    }

    fn fold_control(
        &self,
        fold: Fold,
        label: SharedString,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let name = match fold {
            Fold::Agents => "details-finished-agents",
            Fold::Tasks => "details-finished-tasks",
            Fold::Attachments => "details-all-files",
            Fold::Terminal => "details-terminal",
        };
        action(name, label, p, cx, move |this, _, cx| {
            if !this.open.remove(&fold) {
                this.open.insert(fold);
            }
            cx.notify();
        })
        .aria_expanded(self.is_open(fold))
        .text_color(p.muted)
    }

    #[cfg(feature = "driver")]
    pub(super) fn ready(&self, cx: &App) -> bool {
        self.changes(cx).is_some()
            && self.tasks.ready()
            && self.agent_read.is_none()
            && !self.files.busy
    }

    #[cfg(feature = "driver")]
    pub(super) fn changes(&self, cx: &App) -> Option<ChangeSummary> {
        self.change_summary(cx)
    }

    fn change_summary(&self, cx: &App) -> Option<ChangeSummary> {
        let summary = self.summary(cx)?;
        self.inspector
            .read(cx)
            .changes_summary(summary)
            .or_else(|| self.changes.clone())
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
    // read, but keep this card's files, export and focus intact.
    pub(super) fn invalidate_tasks(&mut self, cx: &App) {
        if !self.open(cx) || !self.valid(cx) {
            return;
        }
        self.status = None;
        self.tasks = TaskRoster::default();
        self.agent_read = None;
        self.agent_items = None;
        self.agents.clear();
        self.agents_failed = false;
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
            // The gap may have held a message with files.
            self.files.behind = true;
            self.read_files(cx);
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

    fn follow_inspector(&mut self, cx: &mut ViewCx) {
        let Some(summary) = self.summary(cx) else {
            return;
        };
        let counts = self.inspector.read(cx).changes_summary(summary);
        let supplied = counts.is_some();
        let before = std::mem::replace(&mut self.supplied, supplied);
        if let Some(counts) = counts {
            let known = self.changes.as_ref();
            if known.is_none_or(|known| known.label != counts.label) {
                self.changes = Some(counts);
                cx.notify();
            }
        } else if before {
            self.refresh_changes(false, cx);
        }
    }

    pub(super) fn refresh_changes(&mut self, focus: bool, cx: &mut ViewCx) {
        if focus && self.files.behind {
            self.read_files(cx);
        }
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
                this.changes = Some(result.unwrap_or_else(|_| ChangeSummary {
                    label: "Changes unavailable".into(),
                    ..Default::default()
                }));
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

    pub(super) fn follow_events(&mut self, events: &[EngineEvent], visible: bool, cx: &mut ViewCx) {
        if !self.valid(cx) {
            return;
        }
        let files = events.iter().any(|event| {
            matches!(&event.update, EngineUpdate::ItemChanged { session_id, item }
                if *session_id == self.session && self.files.misses(item))
        });
        if files {
            self.files.behind = true;
            if visible {
                self.read_files(cx);
            }
        }
        if !self.agent_changes.changed(&self.session, events) {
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
                this.agents_failed = agents.is_err();
                if let Ok(agents) = agents {
                    this.agents = agents.children;
                    this.agent_changes = agents.changes;
                    this.agents_idle = !agents.active;
                    this.agent_items = Some(agents.items);
                } else {
                    this.agents.clear();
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
        let latest = std::mem::take(&mut self.files.behind);
        let offset = if latest { 0 } else { self.files.next };
        let engine = self.engine.clone();
        let job = tokio::task::spawn_blocking(move || engine.session_attachments(&id, offset));
        self.files.busy = true;
        self._attachments = Some(cx.spawn(async move |this, cx| {
            let files = job.await.ok().and_then(Result::ok);
            let _ = this.update(cx, |this, cx| {
                if latest {
                    this.files.accept_latest(files);
                } else {
                    this.files.accept(files);
                }
                // A message that came during the read.
                if this.files.behind && !this.files.failed {
                    this.read_files(cx);
                }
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

    /// Each child stands under its provider's mark with its state on the corner,
    /// as it does in the conversation.
    fn subagents(&self, provider: &str, p: Palette, clock: &mut bool, cx: &ViewCx) -> Option<Div> {
        if self.agents_failed {
            let note = filled(
                row().text_color(p.muted),
                None,
                "Subagents unavailable",
                None,
            );
            return Some(section("Subagents", p).child(note));
        }
        if self.agents.is_empty() {
            return None;
        }
        let now = chrono::Utc::now().timestamp_millis() as f64;
        let took = |agent: &AgentLine, until: f64| {
            conversation::duration((until - agent.started_at_ms).max(0.) as u64 / 1000)
        };
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let icon = |agent: &AgentLine, badge: Badge| {
            let provider = agent.provider.as_deref().unwrap_or(provider);
            Some(child_mark(provider, badge, colors, p).into_any_element())
        };
        let control = |agent: &AgentLine, state: String| {
            let item = agent.item.clone();
            action(
                format!("details-agent-{item}"),
                format!("{}, {state}. Show its activity", agent.title),
                p,
                cx,
                move |this, _, cx| this.show(Event::Agent(item.clone()), cx),
            )
        };
        let mut list = section("Subagents", p);
        let (running, finished): (Vec<_>, Vec<_>) =
            (self.agents.iter()).partition(|agent| !agent.state.is_terminal());
        for agent in running {
            *clock = true;
            let time = took(agent, now);
            let badge = if agent.background {
                Badge::Background
            } else {
                Badge::Running
            };
            list = list.child(filled(
                control(agent, format!("running {time}")),
                icon(agent, badge),
                agent.title.clone(),
                value(time, p),
            ));
        }
        if !finished.is_empty() {
            let label = format!("{} finished", finished.len());
            list = list.child(self.fold(Fold::Agents, label, glyph("check-circle", p), p, cx));
            if self.is_open(Fold::Agents) {
                list = list.children(finished.into_iter().map(|agent| {
                    // Only a reported end has a time of its own.
                    let (badge, state, note) = match agent.state {
                        SubagentState::Failed => (Badge::Failed, "failed", Some("Failed".into())),
                        SubagentState::Completed => (
                            Badge::Done,
                            "finished",
                            agent.ended_at_ms.map(|end| took(agent, end)),
                        ),
                        SubagentState::Stopped => {
                            (Badge::Neutral, "stopped", Some("Stopped".into()))
                        }
                        _ => (Badge::Neutral, "finished", None),
                    };
                    filled(
                        control(agent, state.to_owned()).text_color(p.muted),
                        icon(agent, badge),
                        agent.title.clone(),
                        note.and_then(|note: String| value(note, p)),
                    )
                }));
            }
        }
        Some(list)
    }

    fn attachments(&self, tab: &Conversation, p: Palette, cx: &ViewCx) -> Option<Div> {
        let files = &self.files;
        if files.total == 0 && !files.failed {
            return None;
        }
        // A long list starts short.
        const SHORT: usize = 2;
        let all = self.is_open(Fold::Attachments);
        let mut list = section("Attachments", p);
        let shown = if all { files.entries.len() } else { SHORT };
        for (item, file) in files.entries.iter().take(shown) {
            let name = file.name.clone();
            let preview = if file.kind == MessageAttachmentKind::Image {
                tab.detail_tile(&self.session, item, file, p, cx)
                    .into_any_element()
            } else {
                mark("file-document", 16., p.muted).into_any_element()
            };
            let label = conversation::size_label(file.size_bytes);
            let item = item.clone();
            let file = file.clone();
            list = list.child(filled(
                action(
                    format!("details-file-{}", file.id),
                    format!("Inspect {name}"),
                    p,
                    cx,
                    move |_, _, cx| cx.emit(Event::Attachment(item.clone(), file.clone())),
                ),
                Some(preview),
                name,
                value(label, p),
            ));
        }
        let more = (files.total as usize).saturating_sub(shown);
        if files.failed || (all && files.next < files.total) {
            if files.busy {
                let wait = row().text_color(p.muted);
                list = list.child(filled(wait, None, "Loading…", None));
            } else {
                let label = if files.failed {
                    "Couldn’t load attachments. Retry".to_owned()
                } else {
                    format!("Show {more} more")
                };
                let next = action("details-more", label.clone(), p, cx, |s, _, cx| {
                    s.read_files(cx)
                });
                list = list.child(filled(next.text_color(p.muted), None, label, None));
            }
        }
        if files.total as usize > SHORT && (all || !files.failed) {
            let label = SharedString::from(if all {
                "Show less".to_owned()
            } else {
                format!("Show {more} more")
            });
            let control = self.fold_control(Fold::Attachments, label.clone(), p, cx);
            list = list.child(filled(control, None, label, None));
        }
        Some(list)
    }

    fn workspace(
        &self,
        tab: &Conversation,
        computer: (Option<SharedString>, bool),
        p: Palette,
        cx: &ViewCx,
    ) -> Div {
        let checkout = tab.control().and_then(|c| c.checkout.as_ref());
        let changes = self.change_summary(cx);
        let change = changes
            .as_ref()
            .map_or("Reading changes…", |changes| changes.label.as_str());
        let git = change != "No Git";
        let worktree = checkout.is_some_and(|c| c.is_worktree);
        let path = self.workspace.clone();
        let (name, laptop) = computer;
        let named = name.is_some();
        let list = section("Workspace", p)
            .child(filled(
                row(),
                glyph(if laptop { "laptop" } else { "desktop" }, p),
                name.unwrap_or_else(|| "This computer".into()),
                named.then(|| caption("This computer", p).flex_none().into_any_element()),
            ))
            .child(
                filled(
                    row().id("details-folder"),
                    glyph(if worktree { "folder-git-2" } else { "folder" }, p),
                    folder(&self.workspace).to_owned(),
                    match (git, worktree) {
                        (false, _) => value("No Git", p),
                        (_, true) => value("Worktree", p),
                        _ => None,
                    },
                )
                .tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx)),
            );
        if !git {
            return list;
        }
        let branch = checkout
            .map(|b| b.label.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Choose branch");
        let place = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let anchor = place.clone();
        let list = list.child(filled(
            action(
                "details-branch",
                format!("Choose branch, {branch}"),
                p,
                cx,
                move |_, _, cx| cx.emit(Event::Branch(anchor.get())),
            )
            .relative()
            .child(
                canvas(move |area, _, _| place.set(area), |_, _, _, _| ())
                    .absolute()
                    .inset_0(),
            ),
            glyph("branch", p),
            branch.to_owned(),
            glyph("chevron-down-md", p),
        ));
        let Some(changes) = changes.as_ref().filter(|changes| changes.changed) else {
            let quiet = row().text_color(p.muted);
            return list.child(filled(quiet, glyph("compare", p), change.to_owned(), None));
        };
        let files = &changes.label;
        let action_label = match changes.lines {
            Some((more, less)) => format!("Open Changes, {files}, +{more} −{less}"),
            None => format!("Open Changes, {files}"),
        };
        list.child(filled(
            action("details-changes", action_label, p, cx, |s, _, cx| {
                s.show(Event::Changes, cx)
            }),
            glyph("compare", p),
            format!("{files} changed"),
            (changes.lines).map(|(more, less)| change_counts(more, less, p).into_any_element()),
        ))
    }

    /// The window draws what belongs to Side chat and forks. An empty section
    /// is left out.
    fn sections(
        &self,
        side: Option<Stateful<Div>>,
        branches: Vec<AnyElement>,
        computer: (Option<SharedString>, bool),
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Vec<AnyElement>> {
        let session = self.summary(cx)?;
        let tab = self.tab(cx)?;
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let usage = (tab.control())
            .and_then(|c| c.latest_turn.as_ref())
            .and_then(|t| t.progress.as_ref())
            .and_then(|v| v.context.as_ref());
        let mut clock = false;
        let model = section("Model", p)
            .child(filled(
                row(),
                Some(sidebar::provider_mark(&session.provider, colors, p).into_any_element()),
                tab.model_name(false, cx),
                None,
            ))
            .child(context_row(usage, p))
            .children(branches)
            .children(self.export_section(p, cx));
        let sections = [
            Some(self.workspace(tab, computer, p, cx)),
            self.subagents(&session.provider, p, &mut clock, cx),
            self.activity(p, &mut clock, cx),
            side.map(|row| section("Side chat", p).child(row)),
            self.attachments(tab, p, cx),
            Some(model),
        ];
        let sections = (sections.into_iter().flatten())
            .map(IntoElement::into_any_element)
            .collect();
        if clock {
            conversation::live_clock(format!("details-clock-{}", cx.entity_id()), window, cx);
        }
        Some(sections)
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
        // The newest file stands first, and the next page follows the whole list.
        files.accept_latest(Some(entries(&["n", "a", "b"])));
        let ids: Vec<_> = (files.entries.iter())
            .map(|(_, file)| file.id.as_str())
            .collect();
        assert_eq!((ids, files.next), (vec!["n", "a", "b", "c"], 4));
        files.accept(Some(entries(&[])));
        assert_eq!(files.next, files.total);
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window_tests {
    use super::super::{conversation::notices::states::item, test_window::on_a_window};
    use bytebite_code_contracts::{EngineEvent, EngineUpdate};
    use core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn a_hidden_window_reads_its_changes_once_when_it_returns() {
        let name = "desktop::details::window_tests::a_hidden_window_reads_its_changes_once_when_it_returns";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.act(|this, window, cx| this.toggle_details(window, cx));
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

    #[test]
    fn an_open_card_follows_new_files_and_takes_the_counts_over() {
        let name = "desktop::details::window_tests::an_open_card_follows_new_files_and_takes_the_counts_over";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.act(|this, window, cx| this.toggle_details(window, cx));
            let wait = |shown: &mut super::super::test_window::Shown,
                        done: fn(&super::Details) -> bool| {
                for _ in 0..400 {
                    if shown.read(|this, cx| done(this.details.as_ref().unwrap().read(cx))) {
                        return;
                    }
                    shown.settle();
                }
                panic!("the read did not end");
            };
            wait(shown, |view| !view.files.busy && view.counts.is_none());
            shown.act(|this, _, cx| {
                this.details.clone().unwrap().update(cx, |view, cx| {
                    let mut item = item("m", "userMessage", "See this");
                    item["sessionId"] = json!(view.session);
                    item["attachments"] = json!([{
                        "id":"new", "name":"a.txt", "kind":"file",
                        "mimeType":"text/plain", "sizeBytes":1
                    }]);
                    let events = [EngineEvent {
                        sequence: 9,
                        update: EngineUpdate::ItemChanged {
                            session_id: view.session.clone(),
                            item: Box::new(serde_json::from_value(item).unwrap()),
                        },
                    }];
                    view.follow_events(&events, false, cx);
                    assert!(!view.files.busy && view.files.behind, "a hidden card read");
                    view.refresh_changes(true, cx);
                    assert!(view.files.busy, "the return did not read the new file");
                });
            });
            wait(shown, |view| !view.files.busy);
            // Files had the counts until now, and no longer answers.
            shown.act(|this, _, cx| {
                this.details.clone().unwrap().update(cx, |view, _| {
                    view.supplied = true;
                    view.changes = None;
                });
                this.inspector.update(cx, |_, cx| cx.notify());
            });
            wait(shown, |view| {
                view.counts.is_none() && view.changes.is_some()
            });
            assert!(shown.read(|this, cx| !this.details.as_ref().unwrap().read(cx).supplied));
        });
    }
}

#[cfg(test)]
mod margin_tests {
    use super::{ROOM, margins, stands_beside};

    #[::core::prelude::v1::test]
    fn the_details_never_narrow_the_text_or_make_it_jump() {
        for column in [608., 736., 1024.] {
            let mut last: Option<(f32, f32)> = None;
            for width in (240..2000).map(|width| width as f32) {
                let (left, right) = margins(width, column);
                assert!(width - left - right >= width.min(column + 24.));
                assert_eq!(stands_beside(width, column), right == ROOM);
                if let Some(last) = last {
                    assert!((left - last.0).abs() <= 1. && (right - last.1).abs() <= 1.);
                }
                last = Some((left, right));
            }
            // A wide pane keeps the conversation in its middle.
            assert_eq!(margins(1800., column), (ROOM, ROOM));
        }
    }
}
