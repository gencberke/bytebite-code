//! Workspace and Session inspector. Only the host may navigate to a
//! Session or add an explicitly submitted review snapshot to the composer.
mod changes;
mod document;
pub(crate) fn render_document() -> bool {
    document::serve()
}
mod editor;
pub use editor::{EditorAttempt, EditorOrigin, EditorStatus};
mod files;
mod html;
mod names;
pub use html::{HtmlFile, HtmlFrame};
mod picture;
mod refresh;
mod render;
mod session;
pub use session::{agents::AgentChanges, marks};
mod shared;
mod tabs;
mod viewer;
mod wrapping;
pub use changes::change_counts;
pub use tabs::ChangeSummary;
pub use tabs::saved::{PanelStore, SETTING as PANEL_SETTING, SavedPanel};

use crate::message::syntax::Token;
use crate::theme::Palette;
use bytebite_code_contracts::{SessionSummary, TurnStatus, WorkspaceFileChange};
use bytebite_code_native_client::delivery::ReviewComment;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{Context, Entity, EventEmitter, Task, UniformListScrollHandle, Window, prelude::*};
use std::time::Instant;

#[cfg(feature = "driver")]
pub struct ChildProbe(pub fn(&str, &gpui::App) -> Option<gpui::AnyElement>);
#[cfg(feature = "driver")]
impl gpui::Global for ChildProbe {}

pub enum InspectorEvent {
    Close,
    PanelChanged {
        id: String,
        workspace: String,
        panel: SavedPanel,
    },
    SideChat(String),
    CloseSideChat(String),
    PreviewHtml(HtmlFile),
    ExpandHtml(String),
    StopTask(bytebite_code_contracts::Command),
    Comment {
        session_id: String,
        workspace: String,
        comment: ReviewComment,
    },
    OpenSession(String),
    OpenChild {
        epoch: String,
        parent: String,
        child: String,
    },
    RetryEditor(std::rc::Rc<EditorAttempt>),
    OpenEditor {
        session_id: String,
        path: String,
        line: Option<u32>,
        column: Option<u32>,
    },
}

impl EventEmitter<InspectorEvent> for Inspector {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    New,
    Changes,
    Files,
    Session,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::New => "New tab",
            Self::Changes => "Changes",
            Self::Files => "Files",
            Self::Session => "Subagents",
        }
    }
}

#[derive(Clone)]
enum Location {
    Root(Tab),
    File {
        path: String,
        line: Option<u32>,
        column: Option<u32>,
        end_line: Option<u32>,
    },
    Detail(session::Detail),
}

#[derive(Clone)]
enum Action {
    Open(Location),
    Folder { path: String, expanded: bool },
    More(files::More),
    Copy,
    Task(session::TaskAction),
}

#[derive(Clone, Copy, Default)]
enum Style {
    #[default]
    Normal,
    Heading,
    Muted,
    File,
    Folder,
    Agent,
    Code,
    Deleted,
}

/// The longest row in bytes.
const MAX_ROW: usize = 4096;

#[derive(Default)]
struct Row {
    text: String,
    note: String,
    style: Style,
    action: Option<Action>,
    depth: usize,
    cells: Option<Vec<String>>,
    /// Git leaves this entry of the tree out.
    ignored: bool,
    /// Code colors within `text`, ordered and apart.
    tokens: Box<[(std::ops::Range<usize>, Token)]>,
}

impl Row {
    fn new(text: impl Into<String>, style: Style) -> Self {
        Self {
            text: text.into(),
            style,
            ..Default::default()
        }
    }

    fn note(mut self, text: impl Into<String>) -> Self {
        self.note = text.into();
        self
    }

    fn action(mut self, action: Action) -> Self {
        self.action = Some(action);
        self
    }
}

#[derive(Default)]
struct Page {
    task_header: Option<session::Header>,
    child_history: Option<session::ChildHistory>,
    agent_changes: AgentChanges,
    agents: Option<session::list::Agents>,
    title: String,
    subtitle: String,
    rows: Vec<Row>,
    code: bool,
    widest: Option<usize>,
    image: Option<picture::Picture>,
    raster: Option<document::Frame>,
    image_size: (u32, u32),
    document: Option<document::Position>,
    office: document::office::Content,
    binding: Option<String>,
    revision: Option<String>,
    html_digest: Option<[u8; 32]>,
    video: Option<html::Video>,
    markdown: Option<gpui::SharedString>,
    preview_markdown: bool,
    git_marks: files::GitMarks,
    changes: changes::Listing,
    changes_read_at: Option<Instant>,
    tree_focus: Option<usize>,
    tree_typeahead: files::TreeTypeAhead,
    notice: String,
    checked: bool,
    deleted: bool,
    audio: bool,
    highlight: Option<std::ops::Range<usize>>,
    previous: Option<u32>,
    next: Option<u32>,
}

impl Page {
    fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Default::default()
        }
    }

    // Never ask the text shaper to lay out a megabyte-long source line.
    fn source_line(&mut self, mut line: &str, mut number: String) {
        loop {
            let mut end = line.len().min(MAX_ROW);
            while !line.is_char_boundary(end) {
                end -= 1
            }
            self.rows.push(
                Row::new(&line[..end], Style::Code)
                    .note(number)
                    .action(Action::Copy),
            );
            line = &line[end..];
            if line.is_empty() {
                break;
            }
            number = "↪".into();
        }
    }

    fn message(&mut self, text: impl Into<String>) {
        self.rows.push(Row::new(text, Style::Muted));
    }
}

struct Screen {
    location: Location,
    file_query: String,
    file_status: files::Status,
    document_view: Option<(Entity<document::view::View>, gpui::ListState)>,
    document_anchor: Option<document::view::Anchor>,
    document_zoom: document::Zoom,
    office: Option<document::office::Anchor>,
    changes: changes::Sections,
    page: Page,
    scroll: UniformListScrollHandle,
    wrap: bool,
    wrapped: Option<gpui::ListState>,
    table_source: bool,
    reveal: bool,
    source_anchor: Option<u32>,
    video: Option<html::Bookmark>,
    agents_scroll: gpui::ScrollHandle,
    expanded_agent: Option<String>,
}

impl Screen {
    fn prepare_read(&mut self) {
        match self.location {
            // The deck already holds expansion and focus. Keep the painted
            // rows, but only a fresh root may bind their actions again.
            Location::Root(Tab::Files) => self.page.binding = None,
            // Keep the last checked body until its replacement is ready. A PDF
            // must give back its worker first, or reopening could find none free.
            Location::File { .. }
                if self
                    .page
                    .document
                    .as_ref()
                    .is_none_or(|doc| !doc.holds_worker()) => {}
            Location::File { .. } | Location::Detail(session::Detail::Child(..)) => {
                tabs::clear_body(self)
            }
            _ => {}
        }
    }

    fn row_action<'a>(&self, row: &'a Row) -> Option<&'a Action> {
        if matches!(self.location, Location::Root(Tab::Files)) && !self.tree_interactive() {
            return None;
        }
        row.action.as_ref()
    }

    fn tree_interactive(&self) -> bool {
        self.page.binding.is_some() && self.file_query.trim().is_empty()
    }

    fn new(location: Location) -> Self {
        Self {
            wrap: matches!(location, Location::Root(Tab::Changes)),
            wrapped: None,
            location,
            file_query: String::new(),
            file_status: files::Status::Unknown,
            document_view: None,
            document_anchor: None,
            document_zoom: Default::default(),
            office: None,
            changes: Default::default(),
            page: Page::default(),
            scroll: UniformListScrollHandle::new(),
            table_source: false,
            reveal: false,
            source_anchor: None,
            video: None,
            agents_scroll: Default::default(),
            expanded_agent: None,
        }
    }
}

struct Selection {
    id: String,
    workspace: String,
    archived: bool,
    status: TurnStatus,
}

pub struct Inspector {
    engine: LocalWorkspace,
    shared: shared::Shared,
    agent_clock: Option<Task<()>>,
    media: Entity<crate::media::Media>,
    measured_code_size: f32,
    #[cfg(feature = "driver")]
    pub renders: u64,
    /// The empty part of the header, which moves the window.
    pub blank_header: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    session: Option<Selection>,
    tabs: tabs::Tabs,
    file_search: Option<files::Search>,
    git_read: Option<Task<()>>,
    screen: Screen,
    back: Vec<Screen>,
    editor: Option<Entity<changes::CommentEditor>>,
    comment_dialog: Option<changes::Shown>,
    draft_check: Option<changes::DraftCheck>,
    editor_attempt: Option<std::rc::Rc<EditorAttempt>>,
    suspended: std::collections::HashMap<(String, String), Entity<changes::CommentEditor>>,
    generation: u64,
    task: Option<Task<()>>,
    slide_task: Option<(usize, Task<()>)>,
    document_number: Option<document::navigation::Number>,
    document_expanded: bool,
    picture_view: Option<Entity<crate::media::viewer::PictureView>>,
    preview_focus: gpui::FocusHandle,
    expand_button: gpui::FocusHandle,
    tasks: session::Watch,
    loading: bool,
    /// The visible file is being read again. Its previous body stays painted.
    rereading: bool,
    file_check: Option<refresh::FileCheck>,
    hidden_document: Option<Task<()>>,
    /// Which diff was copied and how it ended, for as long as its button says so.
    copied: Option<(String, bool, Task<()>)>,
    error: Option<String>,
    visible: bool,
    html: Option<html::Preview>,
}

impl Inspector {
    #[cfg(feature = "driver")]
    pub fn driver_diff_focused(&self, w: &Window) -> bool {
        self.visible && self.screen.changes.driver_focused(w)
    }

    #[cfg(feature = "driver")]
    pub fn driver_review_focused(&self, w: &Window, cx: &gpui::App) -> bool {
        use gpui::Focusable;
        self.visible
            && self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.read(cx).input().focus_handle(cx).is_focused(w))
    }

    #[cfg(feature = "driver")]
    pub fn driver_state(&self, cx: &gpui::App) -> serde_json::Value {
        use serde_json::json;
        if !self.visible {
            return serde_json::Value::Null;
        }
        if self.side_selected() {
            return json!({"kind":"side-chat"});
        }
        let kind = match &self.screen.location {
            Location::Root(Tab::New) => "new",
            Location::Root(Tab::Changes) => "changes",
            Location::Root(Tab::Files) => "files",
            Location::Root(Tab::Session) => "session",
            Location::File { .. } => "file",
            Location::Detail(_) => "detail",
        };
        let page = &self.screen.page;
        let child = match &self.screen.location {
            Location::Detail(session::Detail::Child(target, _))
                if !self.loading && self.error.is_none() && page.child_history.is_some() =>
            {
                Some(json!({
                    "parent":target.parent, "session":target.session,
                    "task":target.task, "item":target.item,
                    "followup":page.rows.iter().any(|row| row.text == "Follow up B")
                        && page.rows.iter().any(|row| row.text == "Check B finished.")
                        && !page.rows.iter().any(|row| row.text.contains("Hold archive child A")),
                    "report":page.rows.windows(2).any(|rows|
                        rows[0].text == "Brief" && rows[1].text == "Hold archive child B")
                        && !page.rows.iter().any(|row| row.text.contains("Hold archive child A"))
                }))
            }
            _ => None,
        };
        // Inspect actual actionable links without deduplication or a second history read.
        let child_links = (kind == "session" && !self.loading && self.error.is_none()).then(|| {
            page.agents
                .iter()
                .flat_map(|agents| &agents.entries)
                .filter_map(|entry| match &entry.target {
                    Some(session::Detail::Child(target, _)) => {
                        Some((&target.session, &target.task, &target.item))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        let tree_name = if matches!(self.screen.location, Location::Root(Tab::Files)) {
            page.rows
                .get(page.tree_focus.unwrap_or(0))
                .map(|row| row.text.clone())
        } else {
            None
        };
        let (changes, diffs) = if kind == "changes" && self.error.is_none() {
            let (changes, diffs) = self.screen.changes.driver_state(&page.changes);
            (Some(changes), Some(diffs))
        } else {
            (None, None)
        };
        json!({"kind":kind,"changes":changes,"diffs":diffs,"child":child,"child_links":child_links,"loaded":!self.loading && self.error.is_none(),
            "review":self.editor.as_ref().filter(|_| self.changes_selected()).map(|editor| editor.read(cx).driver_state(cx)),
            "checked":page.checked,
            "table_sample":page.checked.then(|| page.rows.iter().take(2).filter_map(|row|
                row.cells.as_deref().map(|cells| cells.iter().take(2).map(|s|s.chars().take(64).collect::<String>()).collect::<Vec<_>>())).collect::<Vec<_>>()),
            "error":self.error.is_some(),"document":page.document.as_ref().map(|d|d.count),
            "page":self.document_index().map(|index|index+1),
            "document_percent":self.document_index().map(|_|self.screen.document_zoom.percent()),
            "file_match":self.driver_file_match(), "file_wrap": self.screen.wrap,
            "file_open":match &self.screen.location { Location::File { path, .. } => Some(path), _ => None },
            "file_first_line":if kind == "file" && !self.loading && self.error.is_none() {
                page.rows.first().map(|row| row.text.chars().take(96).collect::<String>())
            } else { None },
            "tree_name":tree_name})
    }

    pub fn new(engine: LocalWorkspace, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_visibility(window, |view, visibility, window, cx| {
            view.task_visibility(visibility, window, cx);
            view.preview_visibility(visibility, window, cx);
        })
        .detach();
        cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                return;
            }
            view.refresh_on_activation(window, cx);
        })
        .detach();
        cx.observe_in(&cx.entity(), window, |view, _, window, cx| {
            view.sync_comment_dialog(window, cx);
        })
        .detach();
        let media = cx.new(|cx| crate::media::Media::new(engine.clone(), cx));
        cx.observe(&media, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&media, |this, _, event: &crate::media::MediaEvent, cx| {
            let crate::media::MediaEvent::OpenFile { session_id, path } = event;
            if this.session.as_ref().is_some_and(|s| s.id == *session_id)
                && this.screen.page.audio
                && this.screen.page.title == *path
            {
                this.open_editor(cx);
            }
        })
        .detach();
        Self {
            engine,
            shared: Default::default(),
            agent_clock: None,
            media,
            measured_code_size: 0.,
            #[cfg(feature = "driver")]
            renders: 0,
            blank_header: Default::default(),
            session: None,
            tabs: Default::default(),
            file_search: None,
            git_read: None,
            screen: Screen::new(Location::Root(Tab::New)),
            back: Vec::new(),
            editor: None,
            comment_dialog: None,
            draft_check: None,
            editor_attempt: None,
            suspended: Default::default(),
            generation: 0,
            task: None,
            slide_task: None,
            document_number: None,
            document_expanded: false,
            picture_view: None,
            preview_focus: cx.focus_handle(),
            expand_button: cx.focus_handle().tab_stop(true),
            tasks: Default::default(),
            loading: false,
            rereading: false,
            file_check: None,
            hidden_document: None,
            copied: None,
            error: None,
            visible: false,
            html: None,
        }
    }

    pub fn sync(
        &mut self,
        model: &Entity<crate::connection::Model>,
        session: Option<&str>,
        saved: Option<&SavedPanel>,

        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let code_size = Palette::current(cx).code_size;
        if self.measured_code_size != code_size {
            if let Some(list) = &self.screen.wrapped {
                list.remeasure();
            }
            self.screen.changes.remeasure();
        }
        self.measured_code_size = code_size;
        let id = session;
        let Some(session) = id.and_then(|id| model.read(cx).session(id)) else {
            self.park_comment(window, cx);
            self.save_panel(cx);
            self.visible = false;
            self.suspend_editor();
            cx.notify();
            self.session = None;
            return;
        };
        let switching = self
            .session
            .as_ref()
            .is_none_or(|old| old.id != session.id || old.workspace != session.workspace);
        let settled = self
            .session
            .as_ref()
            .is_some_and(|old| old.status.is_active() && !session.latest_turn_status.is_active());
        let archived = session.archive.is_some();
        let read_only_changed = self
            .session
            .as_ref()
            .is_some_and(|old| old.archived != archived);
        if switching {
            self.park_comment(window, cx);
            self.save_panel(cx);
        }
        let session = id
            .and_then(|id| model.read(cx).session(id))
            .expect("saving the panel cannot change the projection");
        if switching {
            self.restore_panel(session);
            self.suspend_editor();
            self.editor = self
                .suspended
                .remove(&(session.id.clone(), session.workspace.clone()));
        }
        self.session = Some(Selection {
            id: session.id.clone(),
            workspace: session.workspace.clone(),
            archived,
            status: session.latest_turn_status,
        });
        if switching || !self.visible {
            self.share(model, cx);
            self.restore_saved(saved, session);
            self.visible = true;
            self.resume_panel(window, cx);
        } else if self.sync_side(saved, window, cx) {
            // It already refreshed what it shows.
        } else if read_only_changed && self.task_id().is_some() {
            self.tasks.leave();
            self.reload(window, cx);
        } else if settled
            && window.is_visible()
            && !self.side_selected()
            && matches!(self.screen.location, Location::Root(Tab::Session))
        {
            self.refresh_visible(window, cx);
        } else if read_only_changed {
            cx.notify();
        }
    }

    fn suspend_editor(&mut self) {
        if let (Some(session), Some(editor)) = (&self.session, self.editor.take()) {
            self.suspended
                .insert((session.id.clone(), session.workspace.clone()), editor);
        }
    }

    pub fn open_file(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_file_at(crate::links::FileReference::at_path(path), window, cx);
    }

    pub fn open_file_at(
        &mut self,
        reference: crate::links::FileReference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.visible || self.session.is_none() {
            return;
        }
        let crate::links::FileReference {
            path,
            line,
            column,
            end_line,
        } = reference;
        let line = line.filter(|n| *n > 0);
        let column = column.filter(|n| *n > 0 && line.is_some());
        let end_line = end_line.filter(|end| line.is_some_and(|start| *end >= start));
        self.open(
            Location::File {
                path,
                line,
                column,
                end_line,
            },
            window,
            cx,
        );
    }

    fn open_editor(&self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let Location::File { line, column, .. } = &self.screen.location else {
            return;
        };
        if !self.visible || self.loading || self.error.is_some() || !self.screen.page.checked {
            return;
        }
        let link = self.linked_position();
        cx.emit(InspectorEvent::OpenEditor {
            session_id: session.id.clone(),
            path: self.screen.page.title.clone(),
            line: link.map(|pos| pos.line).or(*line),
            column: link.map_or(*column, |pos| pos.column),
        });
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        self.hide_panel(cx);
    }

    fn invalidate(&mut self, cx: &mut Context<Self>) {
        self.media.update(cx, |m, cx| m.hide(cx));
        self.tabs.refresh = false;
        self.tabs.stale = false;
        self.tabs.keep_git = false;
        self.html = None;
        self.file_check = None;
        self.rereading = false;
        self.generation += 1;
        self.task = None;
        self.slide_task = None;
        self.document_number = None;
        self.document_expanded = false;
        self.picture_view = None;
        self.tasks.cancel_read();
        self.loading = false;
        self.copied = None;
        self.error = None;
    }

    /// Use the existing desktop event batch. A disappearing child retires
    /// its painted page and in-flight read before either can be used again.
    pub fn child_updates(
        &mut self,
        events: &[bytebite_code_contracts::EngineEvent],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use bytebite_code_contracts::EngineUpdate::*;
        if !self.visible {
            return;
        }
        self.shared_updates(events, cx);
        if self.side_selected() {
            return;
        }
        // Nobody sees a hidden panel. These two read everything on a return,
        // and a child report reads once if something changed.
        let shown = window.is_visible();
        if matches!(self.screen.location, Location::Root(Tab::New)) {
            if shown {
                self.update_overview_agents(events, cx);
            }
            return;
        }
        if matches!(self.screen.location, Location::Root(Tab::Session)) {
            if shown
                && let Some(parent) = &self.session
                && self.error.is_none()
            {
                let parent = parent.id.clone();
                let page = &mut self.screen.page;
                let listed = page.agent_changes.changed(&parent, events);
                let (changed, read) = page
                    .agents
                    .as_mut()
                    .map_or((false, false), |agents| agents.apply(&parent, events));
                if listed || read {
                    self.refresh_visible(window, cx);
                } else if changed {
                    cx.notify();
                }
            }
            return;
        }
        let Location::Detail(session::Detail::Child(target, _)) = &self.screen.location else {
            return;
        };
        let mut refresh = false;
        let mut next: Option<session::Child> = None;
        for event in events {
            match &event.update {
                SessionArchived { session_id } | SessionRemoved { session_id }
                    if session_id == &target.session || session_id == &target.parent =>
                {
                    self.invalidate(cx);
                    tabs::clear_body(&mut self.screen);
                    self.error = Some("The session is unavailable.".into());
                    cx.notify();
                    return;
                }
                ItemChanged { session_id, item } if session_id == &target.parent => {
                    if item.id == target.item && item.completed {
                        refresh = true;
                    } else if item.position > next.as_ref().unwrap_or(target).position
                        && let Some(candidate) =
                            session::Child::from_item(&target.epoch, session_id, item)
                        && candidate.session == target.session
                    {
                        next = Some(candidate);
                    }
                }
                ItemChanged { session_id, item }
                    if session_id == &target.session
                        && item.kind == bytebite_code_contracts::ItemKind::UserMessage =>
                {
                    refresh = true;
                }
                TurnChanged { session_id, turn }
                    if session_id == &target.session && !turn.status.is_active() =>
                {
                    refresh = true
                }
                _ => {}
            }
        }
        if let Some(next) = next {
            // Retire the old read and its paging cursor before installing the new report.
            self.screen.location = Location::Detail(session::Detail::Child(
                next,
                bytebite_code_contracts::HistoryWindow::Latest,
            ));
            if shown {
                self.reload(window, cx);
            } else {
                self.invalidate(cx);
                tabs::clear_body(&mut self.screen);
                self.tabs.stale = true;
            }
        } else if refresh && shown {
            self.refresh_visible(window, cx);
        } else if refresh {
            self.tabs.stale = true;
        }
    }

    pub fn show_subagent(
        &mut self,
        history: &crate::history::History,
        item: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let parent = &history.control.session_id;
        if !self.visible || self.session.as_ref().is_none_or(|s| s.id != *parent) {
            return;
        }
        let Some(row) = history.child_line(item) else {
            return;
        };
        let epoch = history.control.epoch.clone();
        let detail = if let Some(child) = row.delegated.as_deref() {
            let Some(latest) = history.latest_child(child) else {
                return;
            };
            let Some(current) = history.child_line(latest) else {
                return;
            };
            let Some(task) = current.task.as_ref().filter(|task| !task.is_empty()) else {
                return;
            };
            session::Detail::Child(
                session::Child {
                    epoch,
                    parent: parent.clone(),
                    item: latest.into(),
                    task: task.clone(),
                    session: child.into(),
                    position: current.position,
                },
                bytebite_code_contracts::HistoryWindow::Latest,
            )
        } else {
            session::Detail::Agent {
                epoch,
                item: item.into(),
            }
        };
        self.select(Tab::Session, window, cx);
        if self.session_selected() {
            if matches!(self.screen.location, Location::Detail(_)) {
                self.back.clear();
                self.screen = Screen::new(Location::Root(Tab::Session));
            }
            self.open(Location::Detail(detail), window, cx);
        }
    }

    /// The subagent whose page this panel shows now, and its Session.
    pub fn shown_child(&self) -> Option<(&str, &str)> {
        let session = self.session.as_ref().filter(|_| self.visible)?;
        let item = match &self.screen.location {
            Location::Detail(session::Detail::Child(child, _)) => &child.item,
            Location::Detail(session::Detail::Agent { item, .. }) => item,
            _ => return None,
        };
        Some((&session.id, item))
    }

    pub fn show_subagents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select(Tab::Session, window, cx);
        if self.visible
            && self.session_selected()
            && matches!(self.screen.location, Location::Detail(_))
        {
            self.tasks.leave();
            self.back.clear();
            self.screen = Screen::new(Location::Root(Tab::Session));
            self.reload(window, cx);
        }
    }

    pub fn browse_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select(Tab::Files, window, cx);
    }

    fn select(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.show_tab(Location::Root(tab), window, cx);
    }

    fn open(&mut self, location: Location, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(location, Location::File { .. } | Location::Root(_)) {
            self.show_tab(location, window, cx);
            return;
        }
        self.tasks.leave();
        let old = std::mem::replace(&mut self.screen, Screen::new(location));
        if !matches!(old.location, Location::File { .. }) {
            self.back.push(old);
        }
        self.read(false, window, cx);
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || self.back.is_empty() {
            return;
        }
        self.tasks.leave();
        self.invalidate(cx);
        if let Some(screen) = self.back.pop() {
            self.screen = screen;
            if self.screen.page.title.is_empty()
                || matches!(
                    self.screen.location,
                    Location::Root(Tab::Session) | Location::Detail(session::Detail::Task(_))
                )
            {
                self.reload(window, cx)
            } else {
                cx.notify()
            }
        }
    }

    pub const CHANGES_FRESH_FOR: std::time::Duration = std::time::Duration::from_secs(10);

    /// Git summaries, tree marks and the open file follow overlapping workspaces.
    /// `refresh_visible` leaves a file alone unless its revision really changed.
    pub fn refresh_changes_if(
        &mut self,
        affected: impl FnOnce(&str) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.visible
            && !self.side_selected()
            && matches!(
                self.screen.location,
                Location::Root(Tab::New | Tab::Changes | Tab::Files) | Location::File { .. }
            )
            && self
                .session
                .as_ref()
                .is_some_and(|s| affected(&s.workspace))
        {
            if window.is_visible() {
                self.refresh_visible(window, cx);
            } else {
                // Any number of Turns can settle unseen. Read once on return.
                self.tabs.stale = true;
            }
        }
    }

    fn refresh_visible(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            self.tabs.refresh = true;
        } else if !self.check_file(window, cx) {
            self.reload(window, cx);
        }
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read(true, window, cx);
    }

    fn read(&mut self, refresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || self.side_selected() {
            return;
        }
        self.git_read = None;
        if matches!(self.screen.location, Location::Root(Tab::New)) {
            self.read_overview(false, window, cx);
            return;
        }
        let Some(session) = &self.session else { return };
        let rereading = refresh && matches!(self.screen.location, Location::File { .. });
        let expanded = rereading && self.document_expanded;
        let id = session.id.clone();
        let workspace = session.workspace.clone();
        let location = self.screen.location.clone();
        let binding = self.binding();
        let status = self.screen.file_status;
        let sheet = self.screen.office.as_ref().and_then(|a| a.bookmark());
        let anchor = matches!(location, Location::Root(Tab::Files)).then(|| {
            self.refresh_file_search(window, cx);
            self.tree_anchor()
        });
        self.screen.prepare_read();
        let engine = self.engine.clone();
        let renderer = cx.svg_renderer();
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        self.run(
            window,
            cx,
            async move {
                match location {
                    Location::Root(Tab::New) => unreachable!(),
                    Location::Root(Tab::Changes) => {
                        changes::load(engine, id, workspace, deadline, changes::Read::List).await
                    }
                    Location::Root(Tab::Files) => files::root(engine, id, anchor.unwrap()).await,
                    Location::File {
                        path,
                        line,
                        end_line,
                        ..
                    } => {
                        let page = files::read(
                            engine.clone(),
                            id,
                            path,
                            (line, end_line),
                            binding,
                            files::Read::Open(status),
                        )
                        .await?;
                        // A changed workbook can have fewer sheets.
                        if let Some((binding, sheet)) = sheet
                            && page.binding.as_ref() == Some(&binding)
                            && let Some(doc) = page.document.clone()
                            && let index = sheet.min(doc.count.saturating_sub(1))
                            && index != 0
                        {
                            drop(page);
                            return doc.read(engine, index).await;
                        }
                        picture::decode(page, renderer).await
                    }
                    Location::Root(Tab::Session) => session::load(engine, id).await,
                    Location::Detail(target) => session::detail(engine, id, target).await,
                }
            },
            |view, page| view.install_page(page),
        );
        self.rereading = rereading;
        self.document_expanded = expanded;
    }

    fn install_page(&mut self, mut page: Page) {
        if let Some(child) = &page.child_history
            && let Location::Detail(session::Detail::Child(target, window)) =
                &mut self.screen.location
            && *target != child.selection
        {
            *target = child.selection.clone();
            *window = bytebite_code_contracts::HistoryWindow::Latest;
        }
        // A callback from a row painted during refresh must not act on its replacement.
        if matches!(self.screen.location, Location::Root(Tab::Changes)) {
            self.generation += 1;
            let screen = &mut self.screen;
            screen
                .changes
                .install(&screen.page.changes, &mut page.changes, screen.wrap);
        }
        self.keep_git_marks(&mut page);
        self.remember_page(&page);
        if matches!(self.screen.location, Location::File { .. }) {
            // The previous body stayed painted, so the reader may have moved.
            self.screen.release_wrapped();
            self.screen.remember_source_anchor();
            self.screen.file_status = if page.deleted {
                files::Status::Deleted
            } else if page.checked {
                files::Status::Seen
            } else {
                files::Status::Unknown
            };
        }
        if page.markdown.is_some() {
            page.preview_markdown = self.screen.page.preview_markdown;
        }
        if page.code {
            page.widest = page
                .rows
                .iter()
                .enumerate()
                .max_by_key(|(_, row)| {
                    row.cells
                        .as_ref()
                        .map_or(row.text.len() + row.note.len(), Vec::len)
                })
                .map(|(i, _)| i);
        }
        let link = self.linked_position();
        self.screen.position_source(&mut page, link);
        self.screen.reveal = false;
        self.screen.release_document();
        self.screen.page = page;
        self.screen.mount_wrapped();
    }

    fn document_part(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(doc) = self.screen.page.document.clone() else {
            return;
        };
        if let Some((view, _)) = &self.screen.document_view {
            view.update(cx, |v, cx| v.jump(index, cx));
            return;
        }
        if index < doc.count && self.office_jump(index) {
            cx.notify();
            return;
        }
        if index == doc.index || index >= doc.count {
            return;
        }
        self.run(
            window,
            cx,
            doc.read(self.engine.clone(), index),
            |view, page| {
                view.screen.scroll = UniformListScrollHandle::new();
                view.install_page(page);
            },
        );
    }

    /// One active read per panel. Dropping the GPUI task retires the receiver,
    /// even if an already admitted engine read still owns its worker permit.
    fn run<T: 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl Future<Output = Result<T, String>> + 'static,
        install: impl FnOnce(&mut Self, T) + 'static,
    ) {
        self.invalidate(cx);
        let generation = self.generation;
        self.loading = true;
        let limit = match &self.screen.location {
            Location::File { path, .. } if path.to_ascii_lowercase().ends_with(".pdf") => {
                std::time::Duration::from_secs(60)
            }
            // A Changes read already carries the engine's absolute deadline.
            Location::Root(Tab::New | Tab::Changes) => LocalWorkspace::WORKSPACE_CHANGES_LIMIT,
            _ => std::time::Duration::from_secs(5),
        };
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = tokio::time::timeout(limit, work)
                .await
                .unwrap_or_else(|_| Err("This read timed out. Refresh to try again.".into()));
            let _ = this.update_in(cx, |view, window, cx| {
                if !view.visible || generation != view.generation {
                    return;
                }
                view.loading = false;
                let rereading = std::mem::take(&mut view.rereading);
                if view.tasks.obsolete {
                    // The read predates a visibility or subscription gap.
                    // Discard its rows and any error before publishing either.
                    view.resume_task_page(window, cx);
                    return;
                }
                match result {
                    Ok(value) => {
                        install(view, value);
                        if matches!(view.screen.location, Location::Root(Tab::Changes)) {
                            view.compare_comment(cx);
                        }
                        let page = &view.screen.page;
                        if page.audio
                            && let Some(s) = view.session.as_ref()
                            && let (Some(binding), Some(revision)) = (&page.binding, &page.revision)
                        {
                            view.media.update(cx, |media, cx| {
                                media.begin_audio(
                                    &s.id,
                                    &s.workspace,
                                    &page.title,
                                    binding,
                                    revision,
                                    cx,
                                )
                            });
                        }
                    }
                    Err(error) => {
                        if matches!(view.screen.location, Location::Root(Tab::Files))
                            && view.screen.page.binding.is_none()
                        {
                            // A failed root read cannot vouch for the previous workspace.
                            // Folder and paging failures keep their bound retry rows.
                            tabs::clear_body(&mut view.screen);
                        }
                        if rereading {
                            // The old text or picture is no longer known to be the file.
                            tabs::clear_body(&mut view.screen);
                        }
                        view.error = Some(error);
                    }
                }
                view.sync_hidden_document(window, cx);
                if std::mem::take(&mut view.tabs.refresh) {
                    view.refresh_visible(window, cx);
                    cx.notify();
                    return;
                }
                if matches!(view.screen.location, Location::Root(Tab::Files))
                    && view.git_read.is_none()
                    && view.screen.page.binding.is_some()
                {
                    if std::mem::take(&mut view.tabs.keep_git) {
                        // Kept marks answer for the folders and pages that
                        // open later, as marks that were read do.
                        view.git_read = Some(Task::ready(()));
                    } else {
                        view.read_git_marks(cx);
                    }
                }
                view.after_task_read(window, cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.screen.page.rows.get(index) else {
            return;
        };
        let Some(action) = self.screen.row_action(row).cloned() else {
            return;
        };
        if matches!(self.screen.location, Location::Root(Tab::Files)) {
            self.screen.page.tree_focus = Some(index);
        }
        match action {
            Action::Task(action) => self.task_action(action, window, cx),
            Action::Open(location) => self.open(location, window, cx),
            Action::Copy => crate::clipboard::write(row.text.clone(), cx),
            Action::Folder { path, expanded } => self.folder(index, path, expanded, window, cx),
            Action::More(more) => self.load_more(index, more, window, cx),
        }
    }
}

async fn worker<T: Send + 'static>(
    read: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(read)
        .await
        .map_err(|_| "Could not finish reading this view.".to_owned())?
}
