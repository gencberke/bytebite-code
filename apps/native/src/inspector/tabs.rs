//! Keep navigation separate from loaded content. A background file keeps its
//! viewport and presentation choices, never the text, bitmap or player.
mod open_files;
mod overview;
pub use overview::ChangeSummary;
pub(crate) mod saved;
pub(super) mod strip;
use super::*;
use gpui::FocusHandle;
use gpui_component::input::InputState;
use std::collections::{HashMap, VecDeque};

use bytebite_code_native_client::local_settings::panels::MAX_FILES;
const MAX_SESSIONS: usize = 32;
const NEW: Key = Key::Tool(Tab::New);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    SideChat,
    Tool(Tab),
    File(String),
}

fn transient(path: &str) -> bool {
    path.starts_with(['/', '\\'])
        || path.as_bytes().get(1) == Some(&b':')
        || path.contains("://")
        || path.contains('\0')
        || path.split(['/', '\\']).any(|c| c == "..")
}

impl Key {
    fn file(path: &str) -> Self {
        if transient(path) {
            return Key::File(path.into());
        }
        let path = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path.to_owned()
        };
        Self::File(
            path.split('/')
                .filter(|c| !matches!(*c, "" | "."))
                .collect::<Vec<_>>()
                .join("/"),
        )
    }
    // Identity only. The engine still receives the original reference and
    // rechecks the actual workspace confinement, binding and revision.
    fn workspace_file(path: &str, workspace: &str) -> Self {
        let root = std::path::Path::new(workspace);
        if root.is_absolute()
            && let Ok(relative) = std::path::Path::new(path).strip_prefix(root)
            && let Some(relative) = relative.to_str()
            && !relative.is_empty()
            && !transient(relative)
        {
            return Self::file(relative);
        }
        Self::file(path)
    }
    /// The panel's tools stand left of its files and keep only their icons.
    fn pinned(&self) -> bool {
        match self {
            Self::SideChat | Self::Tool(Tab::Files | Tab::Session) => true,
            Self::Tool(Tab::New) | Self::File(_) => false,
        }
    }
    fn temporary(&self) -> bool {
        matches!(self,Self::File(path) if transient(path))
    }
    fn title(&self) -> &str {
        match self {
            Self::SideChat => "Side chat",
            Self::Tool(t) => t.label(),
            Self::File(path) => path,
        }
    }
    fn location(&self) -> Option<Location> {
        Some(match self {
            Self::SideChat => return None,
            Self::Tool(t) => Location::Root(*t),
            Self::File(path) => Location::File {
                path: path.clone(),
                line: None,
                end_line: None,
                column: None,
            },
        })
    }
}

struct Position {
    screen: Screen,
    back: Vec<Screen>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FileLink {
    pub line: u32,
    pub column: Option<u32>,
    pub end_line: Option<u32>,
}

struct Deck {
    /// The tools first, then the files and New tab.
    order: Vec<Key>,
    current: Key,
    /// The next file that opens takes this one's tab, until the user keeps it.
    /// A file from outside the workspace is never more than that.
    preview: Option<Key>,
    positions: HashMap<Key, Position>,
    // A paged source window is not a new conversation link.
    links: HashMap<Key, FileLink>,
    binding: Option<String>,
    limited: bool,
    /// What was not committed when Git was last read.
    changes: Option<changes::Listing>,
    /// Files shows only those.
    only_changed: bool,
    tree: files::TreeAnchor,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            order: vec![NEW],
            current: NEW,
            preview: None,
            positions: Default::default(),
            links: Default::default(),
            binding: None,
            limited: false,
            changes: None,
            only_changed: false,
            tree: Default::default(),
        }
    }
}

impl Deck {
    fn deletion_hint(&self, path: &str, review: bool) -> Option<bool> {
        // The launcher and the narrowed list name files that no folder read has.
        if (review || self.current == NEW || self.only_changed)
            && let Some(file) = (self.changes.as_ref()).and_then(|changes| changes.file(path))
        {
            return Some(file.change == bytebite_code_contracts::WorkspaceChangeKind::Deleted);
        }
        self.binding.as_ref()?;
        self.tree
            .files
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, deleted)| *deleted)
    }

    fn can_show(&self, key: &Key) -> bool {
        !matches!(key, Key::File(_))
            || self.order.contains(key)
            || key.temporary()
            || self
                .order
                .iter()
                .filter(|k| matches!(k, Key::File(_)) && !k.temporary())
                // The file takes the preview's place.
                .filter(|k| self.preview.as_ref() != Some(*k))
                .count()
                < MAX_FILES
    }
    fn show(&mut self, key: Key) {
        if matches!(key, Key::File(_)) && !self.order.contains(&key) {
            let old = self.preview.replace(key.clone());
            if let Some(old) = old
                && let Some(at) = self.order.iter().position(|k| k == &old)
            {
                self.positions.remove(&old);
                self.links.remove(&old);
                if self.current == NEW {
                    // New tab's own place is free.
                    self.order.remove(at);
                } else {
                    self.order[at] = key.clone();
                }
            }
        }
        let existing = self.order.contains(&key);
        if self.current == NEW && key != NEW {
            let i = self.order.iter().position(|k| k == &NEW).unwrap();
            if existing {
                self.order.remove(i);
            } else {
                self.order[i] = key.clone();
            }
            self.positions.remove(&NEW);
        } else if !existing {
            self.order.push(key.clone());
        }
        self.current = key;
        self.limited = false;
        self.arrange();
    }

    fn arrange(&mut self) {
        // Stable, so each group keeps the order that the user gave it.
        self.order.sort_by_key(|key| !key.pinned());
    }

    /// Returns whether the file was a preview that can stay.
    fn keep(&mut self, key: &Key) -> bool {
        let keeps = self.preview.as_ref() == Some(key) && !key.temporary();
        if keeps {
            self.preview = None;
        }
        keeps
    }

    fn files(&self) -> Vec<Key> {
        (self.order.iter())
            .filter(|key| matches!(key, Key::File(_)))
            .cloned()
            .collect()
    }

    /// The other files, or only those right of this one.
    fn files_beside(&self, key: &Key, right: bool) -> Vec<Key> {
        let mut files = self.files();
        if right && let Some(at) = files.iter().position(|k| k == key) {
            files.drain(..at);
        }
        files.retain(|k| k != key);
        files
    }

    // Returns true only when closing the sole Open page.
    fn close(&mut self, key: &Key) -> bool {
        let Some(index) = self.order.iter().position(|k| k == key) else {
            return false;
        };
        self.positions.remove(key);
        self.links.remove(key);
        if self.preview.as_ref() == Some(key) {
            self.preview = None;
        }
        if matches!(key, Key::File(_)) {
            self.limited = false;
        }
        if key == &Key::Tool(Tab::Files) {
            self.tree = Default::default();
            self.only_changed = false;
        }
        if self.order.len() == 1 {
            let hide = key == &NEW;
            self.order[0] = NEW;
            self.current = NEW;
            return hide;
        }
        self.order.remove(index);
        if key == &self.current {
            self.current = self.order[index.min(self.order.len() - 1)].clone();
        }
        false
    }
    fn reorder(&mut self, from: usize, to: usize) {
        if self.can_move(from, to) {
            let item = self.order.remove(from);
            self.order.insert(to, item);
        }
    }
    /// A tool stays among the tools and a file among the files.
    fn can_move(&self, from: usize, to: usize) -> bool {
        from != to
            && (self.order.get(from).zip(self.order.get(to)))
                .is_some_and(|(a, b)| a.pinned() == b.pinned())
    }
    fn forget_files(&mut self) {
        self.links.clear();
        self.preview = None;
        self.positions
            .retain(|k, _| !matches!(k, Key::File(_) | Key::Tool(Tab::Files)));
        self.order.retain(|k| !matches!(k, Key::File(_)));
        self.binding = None;
        self.tree = Default::default();
        self.changes = None;
        self.limited = false;
        if !self.order.contains(&self.current) {
            self.show(NEW);
        }
    }
}

#[derive(Default)]
pub(super) struct Tabs {
    deck: Deck,
    saved: VecDeque<(String, String, Deck)>,
    strip: gpui::ScrollHandle,
    /// Only reads where the tools stand. They never scroll.
    pinned: gpui::ScrollHandle,
    open_files: Option<open_files::OpenFiles>,
    open_files_button: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    tools: bool,
    side_status: &'static str,
    overview: overview::Overview,
    search: Option<Entity<InputState>>,
    focus: HashMap<Key, FocusHandle>,
    pub(super) refresh: bool,
    /// The workspace changed while the window was hidden.
    pub(super) stale: bool,
    /// The read that showing the window started.
    pub(super) returned: Option<u64>,
    /// This read returned to a window whose Git status is still recent.
    pub(super) keep_git: bool,
    /// The file that opens next is there to see what changed in it.
    pub(super) review: bool,
    pub(super) changed: files::ChangedList,
}

#[cfg(feature = "driver")]
impl Inspector {
    pub fn driver_panel_tab(&self, title: &str) -> Option<gpui::Point<gpui::Pixels>> {
        let tabs = &self.tabs;
        let mut matches = tabs
            .deck
            .order
            .iter()
            .enumerate()
            .filter(|(_, key)| key.title() == title);
        let (index, _) = matches.next()?;
        if !self.visible || matches.next().is_some() {
            return None;
        }
        let tools = tabs.pinned_count();
        if index < tools {
            return Some(tabs.pinned.bounds_for_item(index)?.center());
        }
        let bounds = tabs.strip.bounds_for_item(index - tools)?;
        let viewport = tabs.strip.bounds();
        let offset = tabs.strip.offset();
        let center = bounds.center() + offset;
        (viewport.contains(&center)
            && bounds.left() + offset.x >= viewport.left()
            && bounds.right() + offset.x <= viewport.right())
        .then_some(center)
    }

    pub fn driver_panel_strip(&self, window: &Window, state: &mut serde_json::Value) {
        use gpui::px;
        use serde_json::json;
        if !self.visible {
            return;
        }
        let tabs = &self.tabs;
        let order = &tabs.deck.order;
        state["panel_tabs"] = json!(order.iter().map(Key::title).collect::<Vec<_>>());
        state["panel_preview"] = json!(tabs.deck.preview.as_ref().map(Key::title));
        state["panel_tab_focus"] = json!(
            order
                .iter()
                .find(|key| {
                    tabs.focus
                        .get(*key)
                        .is_some_and(|focus| focus.is_focused(window))
                })
                .map(Key::title)
        );
        let left = -tabs.strip.offset().x;
        state["panel_edges"] = json!([left > px(1.), left + px(1.) < tabs.strip.max_offset().x]);
    }
}

impl Tabs {
    pub(super) fn listing(&self) -> Option<&changes::Listing> {
        self.deck.changes.as_ref()
    }
    /// The file over the window has no neighbors.
    pub(super) fn show_only(&mut self, path: &str, workspace: &str) {
        let file = Key::workspace_file(path, workspace);
        self.deck = Deck {
            order: vec![file.clone()],
            current: file,
            ..Deck::default()
        };
    }
    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn show_files(&mut self) {
        self.deck.show(Key::Tool(Tab::Files));
    }
    /// Lays out the list that Git last gave.
    pub(super) fn show_changed(&mut self) {
        if let Some(listing) = &self.deck.changes {
            self.changed.show(listing);
        }
    }
    pub(super) fn only_changed(&self) -> bool {
        self.deck.only_changed
    }
    pub(super) fn set_only_changed(&mut self, only: bool) {
        self.deck.only_changed = only;
    }
    fn sync_focus(&mut self, cx: &Context<Inspector>) {
        let order = &self.deck.order;
        self.focus.retain(|key, _| order.contains(key));
        // Arrows can focus an inactive tab. Tab always returns to the
        // selected tab, followed by that same tab's close button.
        for key in order {
            let handle = self
                .focus
                .entry(key.clone())
                .or_insert_with(|| cx.focus_handle());
            let stop = key == &self.deck.current;
            if handle.tab_stop != stop {
                *handle = handle.clone().tab_stop(stop);
            }
        }
    }
    fn pinned_count(&self) -> usize {
        self.deck.order.iter().filter(|key| key.pinned()).count()
    }
    /// Scrolls the files to this tab. The tools are always in sight.
    fn reveal(&self, index: usize) {
        if let Some(index) = index.checked_sub(self.pinned_count()) {
            self.strip.scroll_to_item(index);
        }
    }
}

pub(super) fn clear_body(screen: &mut Screen) {
    screen.release_wrapped();
    screen.remember_source_anchor();
    screen.release_document();
    let page = &mut screen.page;
    *page = Page::default();
}

impl Inspector {
    pub(super) fn session_selected(&self) -> bool {
        self.tabs.deck.current == Key::Tool(Tab::Session)
    }

    pub fn changes_selected(&self) -> bool {
        // The command palette parks the panel without changing its selection.
        // Its owner checks whether the panel was open before toggling it.
        self.tabs.deck.current == Key::Tool(Tab::Files) && self.tabs.deck.only_changed
    }
    pub fn set_tools(
        &mut self,
        side_chat: bool,
        side_status: &'static str,
        cx: &mut Context<Self>,
    ) {
        if self.tabs.tools != side_chat || self.tabs.side_status != side_status {
            self.tabs.side_status = side_status;
            self.tabs.tools = side_chat;
            cx.notify();
        }
    }
    pub fn reset_panels(&mut self, cx: &mut Context<Self>) {
        self.hide(cx);
        self.suspend_editor();
        self.session = None;
        self.tabs.saved.clear();
        self.tabs.focus.clear();
        self.tabs.deck = Deck::default();
    }
    pub fn forget_session(&mut self, id: &str, cx: &mut Context<Self>) {
        self.tabs.saved.retain(|(key, _, _)| key != id);
        self.suspended.retain(|(key, _), _| key != id);
        if self.session.as_ref().is_some_and(|s| s.id == id) {
            self.hide(cx);
            self.session = None;
            self.editor = None;
            self.tabs.focus.clear();
            self.tabs.deck = Deck::default();
        }
    }

    pub(super) fn save_panel(&mut self, cx: &mut Context<Self>) {
        self.tabs.open_files = None;
        if self.visible {
            self.park(cx);
        }
        if let Some(s) = &self.session {
            let mut deck = std::mem::take(&mut self.tabs.deck);
            if let Some(key) = deck.order.iter().find(|k| k.temporary()).cloned() {
                deck.close(&key);
            }
            deck.tree.files.clear();
            self.tabs
                .saved
                .push_front((s.id.clone(), s.workspace.clone(), deck));
            self.tabs.saved.truncate(MAX_SESSIONS);
        }
    }
    pub(super) fn restore_panel(&mut self, s: &SessionSummary) {
        if let Some(i) = self.tabs.saved.iter().position(|(id, _, _)| id == &s.id)
            && let Some((_, workspace, deck)) = self.tabs.saved.remove(i)
            && workspace == s.workspace
        {
            self.tabs.deck = deck;
        }
    }
    fn park(&mut self, cx: &mut Context<Self>) {
        self.tasks.leave();
        self.invalidate(cx);
        self.tabs.search = None;
        self.file_search = None;
        self.tabs.overview = Default::default();
        let mut screen = std::mem::replace(&mut self.screen, Screen::new(Location::Root(Tab::New)));
        let mut back = std::mem::take(&mut self.back);
        if self.tabs.deck.current == NEW || self.side_selected() {
            return;
        }
        if matches!(screen.location, Location::Root(Tab::Files)) && screen.page.binding.is_some() {
            self.tabs.deck.tree = files::TreeAnchor::capture(&screen.page);
        }
        clear_body(&mut screen);
        for prior in &mut back {
            clear_body(prior);
        }
        self.tabs
            .deck
            .positions
            .insert(self.tabs.deck.current.clone(), Position { screen, back });
    }
    pub(super) fn hide_panel(&mut self, cx: &mut Context<Self>) {
        self.tabs.open_files = None;
        self.park(cx);
        self.visible = false;
        cx.notify();
    }
    fn reveal_tab(&mut self) {
        let deck = &self.tabs.deck;
        if let Some(index) = deck.order.iter().position(|key| key == &deck.current) {
            self.tabs.reveal(index);
        }
    }
    pub(super) fn focus_current_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let key = self.tabs.deck.current.clone();
        self.focus_tab(&key, w, cx);
    }
    fn focus_tab(&mut self, key: &Key, w: &mut Window, cx: &mut Context<Self>) {
        let handle = self
            .tabs
            .focus
            .entry(key.clone())
            .or_insert_with(|| cx.focus_handle())
            .clone();
        handle.focus(w, cx);
    }
    pub(super) fn resume_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal_tab();
        let d = &mut self.tabs.deck;
        if let Some(pos) = d.positions.remove(&d.current) {
            self.screen = pos.screen;
            self.back = pos.back;
        } else {
            let Some(location) = d.current.location() else {
                // Desktop owns the side conversation. Leave the inspector parked.
                cx.notify();
                return;
            };
            self.screen = Screen::new(location);
            self.back.clear();
        }
        if d.current == NEW {
            self.start_search(window, cx);
        }
        self.reload(window, cx);
    }
    pub(super) fn side_selected(&self) -> bool {
        self.tabs.deck.current == Key::SideChat
    }
    fn request_side(&self, cx: &mut Context<Self>) {
        if self.visible
            && self.tabs.tools
            && let Some(s) = self.session.as_ref().filter(|s| !s.archived)
        {
            cx.emit(InspectorEvent::SideChat(s.id.clone()));
        }
    }
    fn switch_tab(&mut self, key: Key, w: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || !self.tabs.deck.order.contains(&key) {
            return;
        }
        if key == Key::SideChat {
            self.request_side(cx);
            return;
        }
        if self.tabs.deck.current == key {
            self.reveal_tab();
            cx.notify();
            return;
        }
        self.park(cx);
        self.tabs.deck.current = key;
        self.resume_panel(w, cx);
        self.panel_changed(cx);
    }
    /// A preview stays open from now on.
    fn keep_tab(&mut self, key: &Key, cx: &mut Context<Self>) {
        if self.tabs.deck.keep(key) {
            self.panel_changed(cx);
            cx.notify();
        }
    }
    /// What the user writes in a file must not leave with its preview.
    pub(super) fn keep_current_file(&mut self, cx: &mut Context<Self>) {
        let key = self.tabs.deck.current.clone();
        self.keep_tab(&key, cx);
    }
    /// Closes several files as one step, so none of them loads on the way.
    fn close_files(&mut self, files: Vec<Key>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || files.is_empty() {
            return;
        }
        let active = files.contains(&self.tabs.deck.current);
        if active {
            self.park(cx);
        }
        for key in &files {
            self.tabs.deck.close(key);
        }
        self.closed(active, w, cx);
        self.focus_current_tab(w, cx);
    }
    fn close_tab(&mut self, key: Key, restore_focus: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || !self.tabs.deck.order.contains(&key) {
            return;
        }
        if key == Key::SideChat {
            if let Some(s) = self.session.as_ref().filter(|s| !s.archived) {
                cx.emit(InspectorEvent::CloseSideChat(s.id.clone()));
            }
            return;
        }
        let active = key == self.tabs.deck.current;
        if active {
            self.park(cx);
        }
        if self.tabs.deck.close(&key) {
            cx.emit(InspectorEvent::Close);
            return;
        }
        self.closed(active, w, cx);
        if restore_focus {
            self.focus_current_tab(w, cx);
        }
    }
    /// Shows what is current after tabs closed.
    fn closed(&mut self, active: bool, w: &mut Window, cx: &mut Context<Self>) {
        if active {
            if self.side_selected() && !self.tabs.tools {
                self.tabs.deck.show(NEW);
            }
            self.resume_panel(w, cx);
        } else {
            self.reveal_tab();
            cx.notify();
        }
        self.panel_changed(cx);
        if active && self.side_selected() {
            self.request_side(cx);
        }
    }
    pub(super) fn show_tab(&mut self, location: Location, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref().filter(|_| self.visible) else {
            return;
        };
        let key = match &location {
            Location::Root(t) => Key::Tool(*t),
            Location::File { path, .. } => Key::workspace_file(path, &session.workspace),
            _ => return,
        };
        if !self.tabs.deck.can_show(&key) {
            self.tabs.deck.limited = true;
            cx.notify();
            return;
        }
        let positioned = matches!(location, Location::File { line: Some(_), .. });
        if self.tabs.deck.current == key && !positioned {
            self.reveal_tab();
            cx.notify();
            return;
        }
        let listed = !positioned
            && (self.tabs.review
                || self.tabs.deck.current == NEW
                || self.changes_selected()
                || (self.tabs.deck.current == Key::Tool(Tab::Files)
                    && self.screen.page.binding.is_some()));
        self.park(cx);
        // Parking Files captures the latest bound rows before we switch tabs.
        let deletion = if listed && let Key::File(path) = &key {
            self.tabs.deck.deletion_hint(path, self.tabs.review)
        } else {
            None
        };
        self.tabs.deck.show(key.clone());
        if let Location::File {
            line: Some(line),
            column,
            end_line,
            ..
        } = &location
        {
            self.tabs.deck.links.insert(
                key.clone(),
                FileLink {
                    line: *line,
                    column: *column,
                    end_line: *end_line,
                },
            );
        }
        if positioned
            || (!self.tabs.deck.positions.contains_key(&key)
                && matches!(location, Location::File { .. }))
        {
            let mut screen = Screen::new(location);
            if let Some(position) = self.tabs.deck.positions.get(&key) {
                screen.wrap = position.screen.wrap;
                screen.show_changes = position.screen.show_changes;
            }
            screen.table_source = positioned;
            screen.read_markdown = !positioned;
            screen.reveal = positioned;
            self.tabs.deck.positions.insert(
                key.clone(),
                Position {
                    screen,
                    back: Vec::new(),
                },
            );
        }
        if self.tabs.review
            && let Some(pos) = self.tabs.deck.positions.get_mut(&key)
        {
            pos.screen.show_changes = true;
            pos.screen.read_markdown = false;
        }
        if let Some(deleted) = deletion
            && let Some(pos) = self.tabs.deck.positions.get_mut(&key)
        {
            if deleted {
                // A parked tab can have an absolute link to this same file.
                // Revalidate the exact relative path from the listing.
                if let (Key::File(relative), Location::File { path, .. }) =
                    (&key, &mut pos.screen.location)
                {
                    path.clone_from(relative);
                }
                pos.screen.file_status = files::Status::Deleted;
            } else if pos.screen.file_status == files::Status::Deleted {
                pos.screen.file_status = files::Status::Unknown;
            }
        }
        self.resume_panel(w, cx);
        self.panel_changed(cx);
    }
    /// Makes room for a file that comes with its own screen.
    pub(super) fn show_moved(&mut self, path: &str, cx: &mut Context<Self>) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        let key = Key::workspace_file(path, &session.workspace);
        if !self.tabs.deck.can_show(&key) {
            self.tabs.deck.limited = true;
            cx.notify();
            return false;
        }
        self.park(cx);
        self.tabs.deck.show(key.clone());
        self.tabs.deck.positions.remove(&key);
        self.tabs.deck.links.remove(&key);
        self.reveal_tab();
        true
    }
    pub(super) fn remember_binding(&mut self) {
        let deck = &mut self.tabs.deck;
        if deck.binding.is_none() {
            deck.binding.clone_from(&self.screen.page.binding);
        }
    }
    pub(super) fn tree_anchor(&mut self) -> files::TreeAnchor {
        if matches!(self.screen.location, Location::Root(Tab::Files))
            && self.screen.page.binding.is_some()
        {
            // Keep the latest expansion state even if this refresh fails or is parked.
            self.tabs.deck.tree = files::TreeAnchor::capture(&self.screen.page);
        }
        self.tabs.deck.tree.for_refresh()
    }
    pub(super) fn linked_position(&self) -> Option<FileLink> {
        self.tabs.deck.links.get(&self.tabs.deck.current).copied()
    }
    pub(super) fn binding(&self) -> Option<String> {
        self.tabs.deck.binding.clone()
    }
    pub(super) fn remember_page(&mut self, page: &Page) {
        let deck = &mut self.tabs.deck;
        if let Some(binding) = &page.binding {
            if deck.binding.as_ref().is_some_and(|old| old != binding) {
                deck.forget_files();
            }
            deck.binding = Some(binding.clone());
        }
    }

    /// What is not committed, as Git last said.
    pub(super) fn listing(&self) -> Option<&changes::Listing> {
        self.tabs.listing()
    }

    pub(super) fn install_listing(&mut self, read: Result<changes::Listing, String>) {
        match read {
            Ok(listing) => {
                self.changes_error = None;
                self.tabs.deck.changes = Some(listing);
            }
            // The list from before stays, and says that it is an old one.
            Err(error) => self.changes_error = Some(error),
        }
    }

    /// Git is read on its own, so that a slow query never holds up browsing.
    pub(super) fn read_listing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        let (id, workspace) = (session.id.clone(), session.workspace.clone());
        let read = changes::load(self.engine.clone(), id, workspace, deadline);
        // A new read of the folder drops this task. Folders that open later
        // look up their marks in the list that it leaves.
        self.git_read = Some(cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.visible && matches!(this.screen.location, Location::Root(Tab::Files)) {
                    this.install_listing(read);
                    // Git supplies the results only for Changed. Refilter those
                    // by path without resetting a selection made during the read.
                    if this.tabs.only_changed() && !this.screen.file_query.trim().is_empty() {
                        this.refresh_file_search(window, cx);
                    }
                    cx.notify();
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_respects_replacements_and_discards_hints_on_workspace_change() {
        let mut deck = Deck {
            binding: Some("first".into()),
            ..Deck::default()
        };
        deck.tree.files.push(("gone".into(), true));
        deck.changes = Some(changes::tests::listing(&["replacement"]));
        assert_eq!(deck.deletion_hint("gone", false), Some(true));
        assert_eq!(deck.deletion_hint("replacement", false), Some(false));
        assert_eq!(deck.deletion_hint("nested/gone", false), None);
        // The narrowed list knows its files before the folder was ever read.
        deck.binding = None;
        deck.current = Key::Tool(Tab::Files);
        assert_eq!(deck.deletion_hint("replacement", false), None);
        deck.only_changed = true;
        assert_eq!(deck.deletion_hint("replacement", false), Some(false));
        assert_eq!(deck.deletion_hint("gone", false), None);
        deck.binding = Some("first".into());
        deck.forget_files();
        assert_eq!(deck.deletion_hint("gone", false), None);
    }

    fn open_kept(deck: &mut Deck, path: &str) {
        let key = Key::file(path);
        deck.show(key.clone());
        assert!(deck.keep(&key));
    }

    #[test]
    fn files_take_the_preview_tab_until_it_is_kept() {
        let mut deck = Deck::default();
        let files = Key::Tool(Tab::Files);
        deck.show(files.clone());
        deck.show(Key::file("a"));
        open_kept(&mut deck, "b");
        assert_eq!(deck.order, [files.clone(), Key::file("b")]);
        deck.show(Key::file("c"));
        deck.show(Key::file("b"));
        assert_eq!(deck.preview, Some(Key::file("c")));
        // From a file, from a tool and from New tab alike.
        deck.show(Key::file("d"));
        deck.show(files.clone());
        deck.show(Key::file("e"));
        deck.show(NEW);
        deck.show(Key::file("f"));
        assert_eq!(deck.order, [files, Key::file("b"), Key::file("f")]);
        assert_eq!(deck.current, Key::file("f"));
        // A file from outside takes it too, and cannot stay.
        let outside = Key::file("/outside");
        deck.show(outside.clone());
        assert!(!deck.keep(&outside));
        deck.show(Key::file("g"));
        assert!(!deck.order.contains(&outside));
        deck.close(&Key::file("g"));
        assert_eq!(deck.preview, None);
    }

    #[test]
    fn tools_stay_left_of_the_files() {
        let mut deck = Deck::default();
        open_kept(&mut deck, "a");
        open_kept(&mut deck, "b");
        deck.show(Key::Tool(Tab::Session));
        deck.show(Key::SideChat);
        let tools = [Key::Tool(Tab::Session), Key::SideChat];
        assert_eq!(deck.order[..2], tools);
        deck.reorder(1, 2);
        deck.reorder(3, 0);
        assert_eq!(deck.order[..2], tools);
        deck.reorder(3, 2);
        assert_eq!(deck.order[2..], [Key::file("b"), Key::file("a")]);
    }

    #[test]
    fn closing_beside_a_file_leaves_it_current() {
        let mut deck = Deck::default();
        deck.show(Key::Tool(Tab::Files));
        for path in ["a", "b", "c", "d"] {
            open_kept(&mut deck, path);
        }
        let b = Key::file("b");
        for key in deck.files_beside(&b, true) {
            deck.close(&key);
        }
        assert_eq!(deck.files(), [Key::file("a"), b.clone()]);
        assert_eq!(deck.current, b);
        deck.current = Key::file("a");
        for key in deck.files_beside(&b, false) {
            deck.close(&key);
        }
        assert_eq!(deck.current, b);
        for key in deck.files() {
            deck.close(&key);
        }
        assert_eq!(deck.order, [Key::Tool(Tab::Files)]);
    }

    #[test]
    fn new_replaces_its_slot_or_disappears_for_an_existing_tool() {
        let mut deck = Deck::default();
        let files = Key::Tool(Tab::Files);
        let agents = Key::Tool(Tab::Session);
        deck.show(files.clone());
        deck.show(NEW);
        deck.show(agents.clone());
        assert_eq!(deck.order, [files.clone(), agents.clone()]);
        deck.show(NEW);
        deck.show(files.clone());
        assert_eq!(deck.current, files);
        assert_eq!(deck.order, [files, agents]);
    }

    #[test]
    fn close_follows_neighbours_and_hides_only_on_last_new() {
        let mut deck = Deck::default();
        for path in ["a", "b", "c", "d"] {
            open_kept(&mut deck, path);
        }
        deck.current = Key::file("b");
        assert!(!deck.close(&Key::file("a")));
        assert_eq!(deck.current, Key::file("b"));
        deck.reorder(2, 1);
        assert_eq!(deck.current, Key::file("b"));
        assert!(!deck.close(&Key::file("b")));
        assert_eq!(deck.current, Key::file("d"));
        assert!(!deck.close(&Key::file("c")));
        assert!(!deck.close(&Key::file("d")));
        assert_eq!(deck.current, NEW);
        assert!(deck.close(&NEW));
    }

    #[test]
    fn absolute_links_match_only_the_exact_workspace_and_preserve_escape_attempts() {
        let root = if cfg!(windows) { "C:/repo" } else { "/repo" };
        assert_eq!(
            Key::workspace_file(&format!("{root}/src/lib.rs"), root),
            Key::file("src/lib.rs")
        );
        assert!(Key::workspace_file(&format!("{root}-copy/src/lib.rs"), root).temporary());
        assert!(Key::workspace_file(&format!("{root}/../src/lib.rs"), root).temporary());
    }

    #[test]
    fn limit_allows_refocus_and_one_transient_without_evicting_files() {
        let mut deck = Deck::default();
        for i in 0..32 {
            open_kept(&mut deck, &format!("src/{i}"));
        }
        assert!(deck.can_show(&Key::file("src/./2")));
        assert!(!deck.can_show(&Key::file("extra")));
        deck.show(Key::file("../first"));
        deck.show(Key::file("/outside"));
        assert_eq!(deck.order.len(), 33);
        assert!(!deck.order.contains(&Key::file("../first")));
        assert!(!deck.can_show(&Key::file("extra")));
        deck.close(&Key::file("src/2"));
        assert!(deck.can_show(&Key::file("extra")));
    }

    #[test]
    fn workspace_replacement_forgets_file_tabs_but_not_tools() {
        let mut deck = Deck::default();
        deck.show(Key::Tool(Tab::Files));
        deck.show(Key::Tool(Tab::Session));
        deck.show(Key::file("src/main.rs"));
        deck.forget_files();
        assert_eq!(
            deck.order,
            [Key::Tool(Tab::Files), Key::Tool(Tab::Session), NEW]
        );
        assert_eq!(deck.current, NEW);
    }

    #[test]
    fn parked_file_drops_source_and_preview_while_keeping_the_reading_anchor() {
        let mut screen = Screen::new(Location::File {
            path: "src/lib.rs".into(),
            line: Some(42),
            end_line: None,
            column: Some(5),
        });
        screen.page.message("source");
        screen.page.markdown = Some("body".into());
        screen.show_changes = true;
        clear_body(&mut screen);
        assert!(screen.page.rows.is_empty() && screen.page.markdown.is_none());
        assert!(screen.show_changes && screen.read_markdown);
        assert!(matches!(
            screen.location,
            Location::File {
                line: Some(42),
                column: Some(5),
                ..
            }
        ));
    }
}
