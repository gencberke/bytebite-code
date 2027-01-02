mod archive_actions;
mod archive_computers;
mod archive_tray;
pub(super) use archive_tray::ArchiveTarget;
mod archive_undo;
mod checkouts;
mod choices;
mod computers;
mod filters;
mod latest_reply;
mod passed;
pub(super) use activity::Indicator;
use activity::preview as tip;
use bytebite_code_native_client::session_preview::Request as PreviewRequest;
mod peek;
pub(super) use peek::{Peek, StatusPosition};
mod projects;
pub(super) mod sessions;
use super::*;
use bytebite_code_native_client::connection::Drawn;
type Cx<'a> = Context<'a, Sidebar>;
pub(super) struct Sidebar {
    pub(super) services: Services,
    pub(super) host: Arc<Host>,
    pub(super) remote: Remote,
    pub(super) archive: Entity<LocalArchive>,
    pub(super) preferences: Entity<Preferences>,
    pub(super) sidebar_toggle: FocusHandle,
    pub(super) focus: FocusHandle,
    pub(super) activity: bool,
    pub(super) collapsed: HashSet<String>,
    pub(super) show_counts: HashMap<String, usize>,
    pub(super) sidebar_state: State,
    pub(super) sidebar_rows: Vec<Row>,
    pub(super) sidebar_clock: Option<(i64, Task<()>)>,
    pub(super) sidebar_list: ListState,
    pub(super) session_rows: Entity<SessionRows>,
    /// Everything above the rows, and the archive tray below them.
    pub(super) head: Entity<Region<Self, Head>>,
    pub(super) tray: Entity<Region<Self, ()>>,
    pub(super) frame: Entity<repaint::Frame<Self>>,
    pub(super) peek_focus: FocusHandle,
    pub(super) session_menu_rename: FocusHandle,
    pub(super) archive_heading: FocusHandle,
}

pub(super) enum SidebarEvent {
    Dismiss,
    FocusEditor,
    CoverPages,
    SaveLayout,
    ToggleArchive,
    Activity(bool),
    ActivityOptions(Bounds<Pixels>),
    AddProject,
    Search,
    Extensions,
    New,
    StartIn(Option<String>),
    Select(String),
    Open(String, bool),
    QuickArchive(String),
    Fork(branches::fork::MenuFork),
    Peer(crate::remote::Peer, String, Option<surfaces::Listed>),
    Tray(ArchiveTarget, bool),
    ReadArchive(bytebite_code_native_client::workspace_access::LocalArchiveEntry),
    CancelWait(std::rc::Rc<archive_wait::CancelWait>),
    Toggle(Popover),
    SessionMenu(Popover),
    Anchor(Bounds<Pixels>, SharedString),
    MenuAction(MenuAction<Sidebar>),
}
impl EventEmitter<SidebarEvent> for Sidebar {}
impl Sidebar {
    fn state<'a>(&self, cx: &'a App) -> &'a WindowState {
        self.services.window_state.read(cx)
    }
    fn toggle(&self, which: Popover, _: &mut Window, cx: &mut Cx) {
        cx.emit(SidebarEvent::Toggle(which));
    }
    fn open_peer_at(
        &self,
        peer: crate::remote::Peer,
        label: String,
        target: Option<surfaces::Listed>,
        _: &mut Window,
        cx: &mut Cx,
    ) {
        cx.emit(SidebarEvent::Peer(peer, label, target));
    }
}
/// Places of the window that the head marks as current.
#[derive(PartialEq)]
pub(super) struct Head {
    new_session: bool,
    library: bool,
    activity: bool,
    filters: usize,
}

impl Sidebar {
    /// Matches the rail to what the frame showed: which computers it watches,
    /// its row preview and its clock. A settled rail is only read.
    pub(super) fn settle_frame(
        rail: &Entity<Self>,
        listing: bool,
        observe: bool,
        visible: bool,
        refresh: i64,
        cx: &mut App,
    ) {
        rail.read(cx).sidebar_state.mounted.set(listing);
        if listing && rail.read(cx).sidebar_state.lines_stale.replace(false) {
            rail.update(cx, |rail, cx| {
                if rail.rebuild_sidebar(cx) {
                    App::notify(cx, rail.session_rows.entity_id());
                }
            });
        }
        if !rail.read(cx).activity_computers_settled(observe, cx) {
            rail.update(cx, |rail, cx| rail.sync_activity_computers(observe, cx));
        }
        if !listing && rail.read(cx).sidebar_state.preview.is_some() {
            rail.update(cx, tip::dismiss);
        }
        let view = rail.read(cx);
        let deadline = refresh.min(view.sidebar_state.row_refresh.get());
        if !activity::clock_settled(&view.sidebar_clock, visible, deadline) {
            rail.update(cx, |rail, cx| {
                activity::sync_clock(rail, |view| &mut view.sidebar_clock, visible, deadline, cx)
            });
        }
    }
}
impl MenuHost for Sidebar {
    fn menu_state(&self) -> &Entity<WindowState> {
        &self.services.window_state
    }
    fn anchor(&mut self, bounds: Bounds<Pixels>, name: SharedString, cx: &mut Cx) {
        cx.emit(SidebarEvent::Anchor(bounds, name));
    }
}
impl MenuItems for Sidebar {
    fn run_menu(&mut self, action: MenuAction<Self>, _: &mut Window, cx: &mut Cx) {
        cx.emit(SidebarEvent::MenuAction(action));
    }
}

/// The list has a fixed viewport. Reuse its layout and paint between scene
/// ticks, while keeping selection, engine changes and clocks on the sidebar.
pub(super) struct SessionRows {
    sidebar: WeakEntity<Sidebar>,
    glide: Option<passed::Glide>,

    #[cfg(feature = "driver")]
    pub(super) renders: u64,
}

impl SessionRows {
    pub(super) fn new(cx: &mut Cx) -> Entity<Self> {
        let sidebar = cx.entity();
        cx.new(|_| Self {
            sidebar: sidebar.downgrade(),
            glide: None,

            #[cfg(feature = "driver")]
            renders: 0,
        })
    }
}

impl Render for SessionRows {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "driver")]
        {
            self.renders += 1;
        }
        let sidebar = self.sidebar.clone();
        let Ok(state) = sidebar.read_with(cx, |view, _| {
            // A reused frame must retain the next deadline of its visible rows.
            view.sidebar_state.row_refresh.set(i64::MAX);
            view.sidebar_list.clone()
        }) else {
            return div().into_any_element();
        };
        self.glide(&state, window, cx);
        let passed = (sidebar.update(cx, |view, cx| view.draw_passed(cx)).ok()).flatten();
        // The list draws in this view, so the bar that moves it does too. It
        // stands in the margin beside the rows.
        div()
            .relative()
            .size_full()
            .pr(px(8.))
            .child(
                list(state.clone(), move |index, window, cx| {
                    sidebar
                        .update(cx, |view, cx| view.sidebar_row(index, window, cx))
                        .unwrap_or_else(|_| div().into_any_element())
                })
                .size_full(),
            )
            .vertical_scrollbar(&state)
            .children(passed)
            .into_any_element()
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) undo: archive_undo::Undo,
    preview: Option<tip::Preview>,
    #[cfg(feature = "driver")]
    pub(super) peek_visible: std::cell::Cell<bool>,
    checkouts: checkouts::Checkouts,
    choices: choices::Choices,
    computers: computers::Computers,
    pub(in crate::desktop) project_starts: crate::peer::ProjectStarts,
    peer_archives: Option<Vec<archive_computers::Section>>,
    pub(super) visiting_archive: bool,
    peer_restores: Vec<crate::remote::archive::Archived>,
    peer_offers: Vec<archive_actions::Offer>,
    peer_confirmations: HashMap<crate::remote::Peer, (String, Task<()>)>,
    peer_archiving: Vec<crate::remote::archive::ArchiveCandidate>,
    edit: Option<projects::Edit>,
    session_edit: Option<sessions::Edit>,
    // Include folded and off-shelf rows, without copying their IDs on each key press.
    project_order: Vec<(usize, usize)>,
    // Only live rows ordered by a moving timestamp need a line-only update.
    project_lines: Vec<(usize, f64)>,
    view_focus: Option<FocusHandle>,
    pub(super) view_first: Option<FocusHandle>,
    sorting: bool,
    filter: Option<filters::Field>,
    filter_options: HashMap<filters::Field, Vec<(SharedString, SharedString)>>,
    filters: activity::ActivityFilters,
    provider_colors: bool,
    opened: Option<String>,
    hidden: usize,
    pub(super) refresh: i64,
    pub(super) row_refresh: std::cell::Cell<i64>,
    mounted: std::cell::Cell<bool>,
    lines_stale: std::cell::Cell<bool>,
    empty: bool,
}

impl State {
    pub(super) fn new(filters: activity::ActivityFilters) -> Self {
        Self {
            filters,
            ..Self::default()
        }
    }

    /// The name this computer goes by, once it has one, and whether it is a laptop.
    pub(super) fn this_computer(&self) -> (Option<SharedString>, bool) {
        let computers = &self.computers;
        let name = computers.local_label.clone().map(Into::into);
        (name, computers.local_laptop)
    }

    #[cfg(feature = "driver")]
    pub(super) fn driver_preview(&self) -> Option<&tip::Preview> {
        self.preview.as_ref()
    }

    pub(super) fn dismiss(&mut self) {
        self.preview = None;
        self.edit = None;
        self.session_edit = None;
        self.filter = None;
        self.filter_options.clear();
        self.sorting = false;
        self.view_first = None;
    }
}

use activity::state::{BackgroundWork, SessionState, session_state};

use serde_json::{Value, json};

use activity::SIDEBAR_SETTING_KEY as SIDEBAR;
use fading_line::fading_line;
use gpui_component::scroll::ScrollableElement as _;
const INITIAL: usize = 5;
const PAGE: usize = 25;

#[derive(PartialEq, Eq)]
pub(super) enum Row {
    Projects {
        source: usize,
    },
    Computer {
        source: usize,
    },
    Heading {
        source: usize,
        show_count: bool,
        key: String,
        title: String,
        count: usize,
        project: Option<String>,
        folded: Option<Folded>,
    },
    Session {
        source: usize,
        session: String,
        index: usize,
        background: BackgroundWork,
        layout: &'static str,
    },
    Page {
        key: String,
        more: usize,
        next: usize,
        less: bool,
    },
    Empty,
}

/// What a folded Project still says (D-108).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Folded {
    /// How many of its Sessions wait on the user.
    waiting: usize,
    /// The most pressing Session by its place in the snapshot, and whether
    /// tasks of it run in the background.
    pressing: Option<(usize, BackgroundWork)>,
}

impl Folded {
    fn of(sessions: &[activity::ActivityRow<'_>]) -> Self {
        let pressure = |row: &activity::ActivityRow<'_>| {
            use SessionState::*;
            let pressure = match session_state(row.session, row.background) {
                NeedsApproval => 9,
                NeedsAnswer => 8,
                Error => 7,
                Failed if row.session.unread => 6,
                Limited => 5,
                Paused => 4,
                Working => 3,
                Background => 2,
                // Once read, these leave their row after a while.
                Failed | Done => 1,
                Idle => return None,
            };
            Some(pressure)
        };
        let waits = |row: &&activity::ActivityRow<'_>| pressure(row).is_some_and(|p| p >= 5);
        Self {
            waiting: sessions.iter().filter(waits).count(),
            pressing: sessions
                .iter()
                .filter_map(|row| Some((pressure(row)?, row)))
                .max_by(|(a, x), (b, y)| {
                    let (x, y) = (x.session, y.session);
                    (a.cmp(b).then(x.unread.cmp(&y.unread)))
                        .then(x.last_activity_at_ms.total_cmp(&y.last_activity_at_ms))
                })
                .map(|(_, row)| (row.index, row.background)),
        }
    }
}

/// Between a Session and the row below it. Space alone parts cards of several lines.
fn session_gap(layout: &str) -> Pixels {
    px(if layout == "compact" { 2. } else { 8. })
}

fn session_height(layout: &str) -> Pixels {
    px(match layout {
        "compact" => 32.,
        "reply" => 68.,
        _ => 49.,
    })
}

/// The same line of the list, whatever it says now.
#[derive(PartialEq, Eq, Hash)]
enum RowKey<'a> {
    Computer(usize),
    Projects(usize),
    Heading(&'a str),
    Session(usize, &'a str),
    Page(&'a str),
    Empty,
}

impl Row {
    /// With the space below it.
    fn session_height(&self) -> Option<Pixels> {
        match self {
            Self::Session { layout, .. } => Some(session_height(layout) + session_gap(layout)),
            _ => None,
        }
    }

    fn key(&self) -> RowKey<'_> {
        match self {
            Self::Projects { source } => RowKey::Projects(*source),
            Self::Computer { source } => RowKey::Computer(*source),
            Self::Heading { key, .. } => RowKey::Heading(key),
            Self::Session {
                source, session, ..
            } => RowKey::Session(*source, session),
            Self::Page { key, .. } => RowKey::Page(key),
            Self::Empty => RowKey::Empty,
        }
    }

    /// A Session's place in its snapshot moves whenever another one leaves.
    fn unchanged(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Row::Session {
                    background, layout, ..
                },
                Row::Session {
                    background: other_background,
                    layout: other_layout,
                    ..
                },
            ) => {
                self.key() == other.key()
                    && background == other_background
                    && layout == other_layout
            }
            _ => self == other,
        }
    }
}

/// The rows of `old` that `new` replaces, and how many replace them.
fn replaced(old: &[Row], new: &[Row]) -> (std::ops::Range<usize>, usize) {
    let prefix = old
        .iter()
        .zip(new)
        .take_while(|(a, b)| a.unchanged(b))
        .count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a.unchanged(b))
        .count();
    (prefix..old.len() - suffix, new.len() - prefix - suffix)
}

/// Where the reader's place went when the rows around it were replaced: the
/// row at the top, or the next one that is still listed. A row that moved to
/// another section does not take the list along. It has neither of its
/// neighbors, which every other row keeps on one side at least.
fn followed(old: &[Row], new: &[Row], top: usize) -> Option<(usize, usize)> {
    let beside = |rows: &[Row], at: usize, a: &[Row], b: usize| {
        let same = |x: Option<&Row>, y: Option<&Row>| x.map(Row::key) == y.map(Row::key);
        same(rows.get(at + 1), a.get(b + 1))
            || same(
                at.checked_sub(1).and_then(|i| rows.get(i)),
                b.checked_sub(1).and_then(|i| a.get(i)),
            )
    };
    // Usually only the top row needs locating. After a filter or a fold,
    // many consecutive rows may be gone. Avoid scanning the new list afresh
    // for every one of them.
    let key = old.get(top)?.key();
    if let Some(next) = new.iter().position(|row| row.key() == key)
        && beside(old, top, new, next)
    {
        return Some((top, next));
    }
    if top + 1 == old.len() || new.is_empty() {
        return None;
    }
    let mut positions = HashMap::with_capacity(new.len());
    for (at, row) in new.iter().enumerate() {
        positions.entry(row.key()).or_insert(at);
    }
    (top + 1..old.len()).find_map(|at| {
        let &next = positions.get(&old[at].key())?;
        beside(old, at, new, next).then_some((at, next))
    })
}

/// Gives the list its new rows and keeps the reader's place. Returns whether
/// any row changed.
fn replace_rows(list: &ListState, old: &[Row], new: &[Row]) -> bool {
    let (range, count) = replaced(old, new);
    if range.is_empty() && count == 0 {
        return false;
    }
    // GPUI keeps the index, or moves to the start of the replaced rows. At the
    // very top, new work still appears in view.
    let top = list.logical_scroll_top();
    let place = (range.contains(&top.item_ix) && (top.item_ix > 0 || top.offset_in_item > px(0.)))
        .then(|| followed(old, new, top.item_ix))
        .flatten();
    let resized = old.len() != new.len();
    if resized {
        list.splice(range, count);
        // A row without a height counts as none. The list would end a little
        // below the view, and a quick scroll would stop there in every frame.
        // Every row gets its own height once it is drawn.
        if let Some(height) = new.iter().find_map(Row::session_height) {
            let _ = list.clone().with_uniform_item_height(height);
        }
    } else {
        list.remeasure_items(range);
    }
    if let Some((from, item_ix)) = place
        && (resized || item_ix != top.item_ix)
    {
        list.scroll_to(ListOffset {
            item_ix,
            offset_in_item: if from == top.item_ix {
                top.offset_in_item
            } else {
                px(0.)
            },
        });
    }
    true
}

pub(super) fn activity_view(model: &Model) -> bool {
    model
        .setting(SIDEBAR)
        .is_some_and(|s| s["view"] == "activity")
}

pub(super) use bytebite_code_native::provider_mark::provider_mark;

fn kept(session: &SessionSummary, background: BackgroundWork) -> bool {
    use SessionState::*;
    background != BackgroundWork::None
        || match session_state(session, background) {
            Idle | Done => false,
            Failed => session.unread,
            _ => true,
        }
}

// The latest used Sessions come first onto the shelf and keep the order of
// `members` there. Keep the selected session and waiting work visible even
// below the fold. Paging counts only hidden rows. A page can therefore span
// more than 25 IDs.
fn shelf<T>(
    rows: &mut Vec<Row>,
    key: String,
    shown: usize,
    members: impl Iterator<Item = (T, f64, bool)>,
    tie_break: impl Fn(&T, &T) -> std::cmp::Ordering,
    mut render: impl FnMut(T) -> Row,
) {
    // Activity and pinned Sessions have no page boundary. Keep their
    // existing order without allocating paging and sorting tables.
    if shown == usize::MAX {
        rows.extend(members.map(|(item, ..)| render(item)));
        return;
    }
    let mut more = 0;
    let mut next = shown;
    let mut less = false;
    let members: Vec<_> = members.collect();
    let mut recent: Vec<_> = (0..members.len()).collect();
    if members.len() > shown || members.len() > INITIAL {
        recent.sort_by(|&a, &b| {
            members[b]
                .1
                .total_cmp(&members[a].1)
                .then_with(|| tie_break(&members[a].0, &members[b].0))
        });
    }
    let mut listed = vec![false; members.len()];
    for (i, &at) in recent.iter().enumerate() {
        let keep = members[at].2;
        if i >= shown && more < PAGE {
            next = i + 1;
            more += usize::from(!keep);
        }
        listed[at] = i < shown || keep;
        less |= listed[at] && i >= INITIAL && !keep;
    }
    for ((row, ..), listed) in members.into_iter().zip(listed) {
        if listed {
            rows.push(render(row));
        }
    }
    if more > 0 || less {
        rows.push(Row::Page {
            key,
            more,
            next,
            less,
        });
    }
}

/// Projects view shows every pinned Session, so its heading has nothing to fold.
fn is_pinned(key: &str) -> bool {
    key == "projects:pinned"
}

fn list_rows(
    sections: Vec<computers::Section<'_>>,
    activity: bool,
    layout: &'static str,
    selected: Option<(usize, &str)>,
    renaming: Option<&str>,
    collapsed: &HashSet<String>,
    show_counts: &HashMap<String, usize>,
) -> Vec<Row> {
    let headings = sections.len() > 1;
    let mut rows = Vec::new();
    for (source, section) in sections.into_iter().enumerate() {
        let owner = section.owner;
        if owner.is_some() && section.groups.is_empty() {
            continue;
        }
        if headings {
            rows.push(Row::Computer { source });
        }
        let mut projects_heading =
            !activity && (owner.is_none() || section.groups.iter().any(|g| g.project_id.is_some()));
        for group in section.groups {
            if projects_heading && (group.project_id.is_some() || group.id == "recents") {
                rows.push(Row::Projects { source });
                projects_heading = false;
            }
            let limited = !activity && group.id != "pinned";
            let key = if let Some(owner) = owner {
                // Peer shelves live only in this window. Never share the local
                // persisted Projects namespace, even with identical IDs.
                format!(
                    "peer:{}",
                    json!([
                        owner.peer.activity_id(),
                        owner.snapshot.epoch,
                        group.project_id.is_some(),
                        group.id
                    ])
                )
            } else if activity {
                format!("activity:{}", group.id)
            } else {
                format!("projects:{}", group.id)
            };
            let folds = !is_pinned(&key) && collapsed.contains(&key);
            rows.push(Row::Heading {
                folded: (folds && group.project_id.is_some()).then(|| Folded::of(&group.sessions)),
                source,
                show_count: if activity {
                    matches!(group.id.as_str(), "needs-you" | "working" | "done")
                } else {
                    group.project_id.is_none() && group.id == "pinned"
                },
                key: key.clone(),
                title: group.title,
                count: group.sessions.len(),
                project: group.project_id,
            });
            if folds {
                continue;
            }
            let shown = if limited {
                show_counts.get(&key).copied().unwrap_or(INITIAL)
            } else {
                usize::MAX
            };
            let members = group.sessions.into_iter().map(|item| {
                let keep = limited
                    && (selected == Some((source, item.session.id.as_str()))
                        || (source == 0 && renaming == Some(item.session.id.as_str()))
                        || kept(item.session, item.background));
                (item, item.session.last_activity_at_ms, keep)
            });
            // A display-order change must not replace a Session at the
            // five-row boundary when multiple timestamps are identical.
            shelf(
                &mut rows,
                key,
                shown,
                members,
                |a, b| {
                    b.session
                        .created_at_ms
                        .total_cmp(&a.session.created_at_ms)
                        .then_with(|| a.session.id.cmp(&b.session.id))
                },
                |item| Row::Session {
                    source: if activity { item.source } else { source },
                    session: item.session.id.clone(),
                    index: item.index,
                    background: item.background,
                    layout,
                },
            );
        }
    }
    rows
}

pub(super) fn sidebar_palette(mut p: Palette) -> Palette {
    p.hover = p.foreground.opacity(if p.dark { 0.05 } else { 0.04 });
    p
}

fn adjacent<T: Clone + PartialEq>(ids: &[T], selected: Option<&T>, direction: i8) -> Option<T> {
    let last = ids.len().checked_sub(1)?;
    let current = selected.and_then(|id| ids.iter().position(|s| s == id));
    let index = match direction {
        0 => current.map_or(0, |i| (i + 1) % ids.len()),
        -1 => current.map_or(last, |i| i.saturating_sub(1)),
        1 => current.map_or(0, |i| (i + 1).min(last)),
        _ => return None,
    };
    (current != Some(index)).then(|| ids[index].clone())
}

impl Sidebar {
    #[cfg(feature = "driver")]
    pub(super) fn driver_sibling_row(&self, id: &str, cx: &App) -> Option<String> {
        let owner = self.sidebar_state.computers.source(1)?;
        let epoch = &owner.snapshot.epoch;
        self.listed_peer(&owner.peer, epoch, id, cx).then(|| {
            format!(
                "remote-session-{}",
                json!([owner.peer.activity_id(), epoch, id])
            )
        })
    }

    #[cfg(feature = "driver")]
    pub(super) fn driver_project_heading(&self, label: &str) -> Option<(&str, bool)> {
        if self.activity {
            return None;
        }
        let computers = &self.sidebar_state.computers;
        let [a, b] = computers.items.as_slice() else {
            return None;
        };
        if a.label == b.label {
            return None;
        }
        self.sidebar_rows.iter().find_map(|item| {
            let Row::Heading {
                source,
                key,
                project: Some(project),
                ..
            } = item
            else {
                return None;
            };
            let owner = computers.source(*source)?;
            let [row] = owner.snapshot.sessions.as_slice() else {
                return None;
            };
            (owner.label == label
                && owner.peer.manage()
                && owner.current(&self.remote)
                && row.project_id.as_ref() == Some(project))
            .then_some((key.as_str(), row.unread))
        })
    }

    // A known new epoch rules out the old destination. A folded shelf or
    // an incomplete overview is not evidence that a Session was removed.
    pub(in crate::desktop) fn reader_history_current(
        &self,
        peer: &crate::remote::Peer,
        destination: &crate::peer::Destination,
    ) -> bool {
        self.sidebar_state
            .computers
            .items
            .iter()
            .find(|item| &item.peer == peer)
            .is_none_or(|item| destination.epoch.as_ref() == Some(&item.snapshot.epoch))
    }

    pub(in crate::desktop) fn on_laptop(&self, peer: &crate::remote::Peer) -> bool {
        let computers = &self.sidebar_state.computers.items;
        computers.iter().any(|c| &c.peer == peer && c.laptop)
    }

    pub(in crate::desktop) fn listed_reader(
        &self,
        peer: &crate::remote::Peer,
        destination: &crate::peer::Destination,
    ) -> Option<&SessionSummary> {
        if destination.starting || destination.archived {
            return None;
        }
        let item = self.sidebar_state.computers.items.iter().find(|item| {
            &item.peer == peer
                && Some(&item.snapshot.epoch) == destination.epoch.as_ref()
                && item.current(&self.remote)
        })?;
        let id = destination.session.as_ref()?;
        item.snapshot.sessions.iter().find(|s| &s.id == id)
    }

    fn selected_sidebar_entry<'a>(&self, cx: &'a App) -> Option<(usize, &'a str)> {
        if let Some((peer, target)) = self.state(cx).peer_selection.as_ref() {
            if target.starting || target.archived {
                return None;
            }
            let index = self.sidebar_state.computers.items.iter().position(|c| {
                &c.peer == peer && target.epoch.as_ref() == Some(&c.snapshot.epoch)
            })?;
            return Some((index + 1, target.session.as_deref()?));
        }
        Some((0, self.state(cx).ordinary_session()?))
    }

    /// Returns whether another list of rows came out.
    pub(super) fn rebuild_sidebar(&mut self, cx: &App) -> bool {
        self.activity = self
            .sidebar_state
            .preference(self.services.model.read(cx))
            .is_some_and(|s| s["view"] == "activity");
        self.sidebar_state.provider_colors =
            theme::appearance_from_settings(&self.services.model.read(cx).settings).provider_colors;
        let layout = if self.activity {
            match self
                .sidebar_state
                .preference(self.services.model.read(cx))
                .and_then(|s| s["cards"]["layout"].as_str())
            {
                Some("compact") => "compact",
                Some("title") => "title",
                Some("details") => "details",
                _ => "reply",
            }
        } else {
            "compact"
        };
        let selected = self
            .selected_sidebar_entry(cx)
            .map(|(source, id)| (source, id.to_owned()));
        let selected = selected.as_ref().map(|(source, id)| (*source, id.as_str()));
        let renaming = self.renaming_session().map(str::to_owned);
        let sections = self.sidebar_state.grouped(
            self.services.model.read(cx),
            self.activity,
            selected.filter(|s| s.0 == 0).map(|s| s.1),
        );
        let mut rows = list_rows(
            sections,
            self.activity,
            layout,
            selected,
            renaming.as_deref(),
            &self.collapsed,
            &self.show_counts,
        );
        if self.activity && rows.is_empty() && !self.sidebar_state.empty {
            rows.push(Row::Empty);
        }
        let changed = replace_rows(&self.sidebar_list, &self.sidebar_rows, &rows);
        self.sidebar_rows = rows;
        changed
    }

    /// Whether the sidebar frame was mounted by the last surface draw.
    pub(super) fn mounted(&self) -> bool {
        self.sidebar_state.mounted.get()
    }

    /// A line changed while the sidebar was not mounted; rebuild once shown.
    pub(super) fn mark_lines_stale(&self) {
        self.sidebar_state.lines_stale.set(true);
    }

    /// The hidden list needs one refresh on return only if a line can affect it.
    pub(super) fn tracks_lines(&self) -> bool {
        self.activity || !self.sidebar_state.project_lines.is_empty()
    }

    /// Activity draws previews and dates. In Projects, a known Turn start
    /// keeps streaming output out of the sort path.
    pub(super) fn lines_moved(&mut self, drawn: &Drawn, cx: &mut Cx) {
        if !self.activity {
            let snapshot = &self.services.model.read(cx).snapshot;
            if self.sidebar_state.project_lines.iter().any(|&(i, at)| {
                snapshot
                    .sessions
                    .get(i)
                    .is_some_and(|s| s.last_activity_at_ms != at)
            }) && self.rebuild_sidebar(cx)
            {
                App::notify(cx, self.session_rows.entity_id());
            }
            return;
        }
        let dated = !self.sidebar_state.filters.date.is_empty();
        let regroup = drawn.places || (drawn.days && dated);
        let moved = regroup && self.rebuild_sidebar(cx);
        // Cards have a fixed height. Offscreen quotes pick up their latest
        // text from the snapshot as soon as scrolling brings them into view.
        let quoted = || {
            let visible = self
                .sidebar_list
                .visible_range()
                .unwrap_or(0..self.sidebar_rows.len());
            self.sidebar_rows[visible].iter().any(|row| {
                matches!(row, Row::Session { source: 0, layout: "reply", session, .. }
                    if drawn.previews.contains(session))
            })
        };
        if moved || drawn.ages || (!drawn.previews.is_empty() && quoted()) {
            App::notify(cx, self.session_rows.entity_id());
        }
    }

    /// A Session's hover card is open.
    pub(super) fn previewing(&self) -> bool {
        self.sidebar_state
            .preview
            .as_ref()
            .is_some_and(tip::Preview::opened)
    }

    fn unfold_session(&mut self, id: &str, _: &Window, cx: &mut Cx) {
        if let Some(session) = self.services.model.read(cx).session(id)
            && !self.activity
        {
            let group = if session.pinned {
                "pinned"
            } else {
                session.project_id.as_deref().unwrap_or("recents")
            };
            if self.collapsed.remove(&format!("projects:{group}")) {
                cx.emit(SidebarEvent::SaveLayout);
            }
        }
    }

    pub(super) fn reveal_sidebar_selection(&mut self, window: &Window, cx: &mut Cx) {
        let selected = self.state(cx).session.clone();
        if let Some(id) = selected.as_deref() {
            self.unfold_session(id, window, cx);
        }
        if self.activity && !self.sidebar_state.filters.is_empty() {
            self.sidebar_state.opened = selected.clone().filter(|id| {
                self.sidebar_rows
                    .iter()
                    .any(|row| matches!(row,Row::Session{source: 0,session,..} if session==id))
            });
        }
        self.rebuild_sidebar(cx);
        if let Some(id) = selected {
            self.reveal_row(&id);
        }
    }

    fn reveal_row(&self, id: &str) {
        let row = (self.sidebar_rows.iter())
            .position(|row| matches!(row,Row::Session{source: 0,session,..} if session==id));
        if let Some(row) = row {
            self.sidebar_list.scroll_to_reveal_item(row);
        }
    }

    // The local command palette can only dispatch local Session IDs.
    pub(super) fn adjacent_session(&self, direction: i8, cx: &App) -> Option<String> {
        self.adjacent_target(direction, true, cx).map(|(_, id)| id)
    }

    pub(super) fn step_sidebar(&mut self, direction: i8, window: &mut Window, cx: &mut Cx) {
        let Some((source, session)) = self.adjacent_target(direction, false, cx) else {
            return;
        };
        if source == 0 {
            cx.emit(SidebarEvent::Open(session, false));
        } else if let Some(owner) = self.sidebar_state.computers.source(source) {
            let peer = owner.peer.clone();
            let epoch = owner.snapshot.epoch.clone();
            self.open_listed_peer(&peer, &epoch, &session, window, cx);
        }
    }

    fn adjacent_target(
        &self,
        direction: i8,
        local_only: bool,
        cx: &App,
    ) -> Option<(usize, String)> {
        let selected = self.selected_sidebar_entry(cx).map(|(source, id)| {
            let session = if source == 0 {
                self.services
                    .model
                    .read(cx)
                    .session(id)
                    .and_then(|row| row.side_chat_parent_id.clone())
                    .unwrap_or_else(|| id.to_owned())
            } else {
                id.to_owned()
            };
            (source, session)
        });
        let now = chrono::Utc::now().timestamp_millis();
        if !self.activity && direction != 0 {
            let state = &self.sidebar_state;
            let model = self.services.model.read(cx);
            let order = &state.project_order;
            let order = if local_only {
                &order[..order.partition_point(|(source, _)| *source == 0)]
            } else {
                order.as_slice()
            };
            let session = |(source, index): (usize, usize)| {
                let snapshot = if source == 0 {
                    &model.snapshot
                } else {
                    &state.computers.source(source)?.snapshot
                };
                snapshot.sessions.get(index)
            };
            let current = selected.as_ref().and_then(|(owner, id)| {
                order.iter().find(|&&entry| {
                    entry.0 == *owner && session(entry).is_some_and(|s| &s.id == id)
                })
            });
            let target = adjacent(order, current, direction)?;
            return Some((target.0, session(target)?.id.clone()));
        }
        let mut ids: Vec<(usize, String)> = if direction == 0 {
            let state = &self.sidebar_state;
            let opened = selected
                .as_ref()
                .and_then(|(source, id)| (*source == 0).then_some(id.as_str()))
                .filter(|id| self.activity && state.opened.as_deref() == Some(*id))
                .map(|id| ("local", id));
            let all = activity::ActivityFilters::default();
            activity::merged_with_checkouts(
                state.computers.inputs(self.services.model.read(cx)),
                activity::ActivityGrouping::default(),
                now,
                if self.activity { &state.filters } else { &all },
                opened,
                &state.checkouts.values,
            )
            .0
            .into_iter()
            .find(|g| g.id == "needs-you")
            .into_iter()
            .flat_map(|g| g.sessions)
            .map(|row| (row.source, row.session.id.clone()))
            .collect()
        } else {
            self.sidebar_rows
                .iter()
                .filter_map(|r| match r {
                    Row::Session {
                        source, session, ..
                    } => Some((*source, session.clone())),
                    _ => None,
                })
                .collect()
        };
        if local_only {
            ids.retain(|(source, _)| *source == 0);
        }
        adjacent(&ids, selected.as_ref(), direction)
    }

    pub(super) fn sidebar_setting(
        &mut self,
        activity: bool,
        grouping: Option<activity::ActivityGrouping>,
        cx: &mut Cx,
    ) {
        let mut setting = self
            .sidebar_state
            .preference(self.services.model.read(cx))
            .filter(|s| s.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        setting["view"] = json!(if activity { "activity" } else { "projects" });
        if let Some(g) = grouping {
            setting["activityGrouping"] =
                json!({"attention":g.attention,"lastActivity":g.last_activity});
        }
        self.save_sidebar(setting, cx);
    }

    fn save_sidebar(&mut self, setting: Value, cx: &mut Cx) {
        let token = id();
        let command = Command::SaveSetting {
            command_id: token.clone(),
            setting: Setting {
                key: SIDEBAR.into(),
                value: setting.clone(),
            },
        };
        if self.services.submissions.send(
            Purpose::SidebarSetting { preferences: false },
            command,
            cx,
        ) {
            self.sidebar_submitted(token, setting, cx);
        }
    }

    fn sidebar_row(&self, index: usize, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let slot = index;
        let p = sidebar_palette(Palette::current(cx));
        match self.sidebar_rows.get(index) {
            Some(Row::Projects { source }) => {
                let first = index == 0
                    || matches!(self.sidebar_rows.get(index - 1), Some(Row::Computer { .. }));
                column()
                    .w_full()
                    .pt(px(if first { 0. } else { 16. }))
                    .pb(px(2.))
                    .child(
                        row()
                            .h(px(24.))
                            .pl(px(8.))
                            .pr(px(2.))
                            .child(caption("Projects", p).font_weight(FontWeight::MEDIUM))
                            .child(fill())
                            .when(*source == 0, |el| {
                                el.child(
                                    icon(
                                        "add-project",
                                        "Add project",
                                        "plus",
                                        p,
                                        cx,
                                        |_, _, cx| {
                                            cx.emit(SidebarEvent::AddProject);
                                        },
                                    )
                                    .size(px(24.)),
                                )
                            }),
                    )
                    .into_any_element()
            }
            Some(Row::Computer { source }) => {
                let (label, laptop) = match source {
                    0 => (
                        self.sidebar_state
                            .computers
                            .local_label
                            .as_deref()
                            .unwrap_or("This computer"),
                        self.sidebar_state.computers.local_laptop,
                    ),
                    _ => {
                        let Some(owner) = self.sidebar_state.computers.source(*source) else {
                            return div().into_any_element();
                        };
                        (owner.label.as_str(), owner.laptop)
                    }
                };
                column()
                    .w_full()
                    .when(index > 0, |d| {
                        d.pt(px(16.))
                            .child(separator(p).my(px(0.)))
                            .child(div().h(px(12.)))
                    })
                    .child(
                        row()
                            .h(px(24.))
                            .px(px(8.))
                            .gap(px(8.))
                            .child(mark(
                                if laptop { "laptop" } else { "desktop" },
                                16.,
                                p.muted,
                            ))
                            .child(
                                caption(label.to_owned(), p)
                                    .text_color(p.foreground)
                                    .font_weight(FontWeight::MEDIUM)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .into_any_element()
            }
            Some(Row::Heading {
                source,
                show_count,
                key,
                title,
                count,
                project,
                folded,
            }) => {
                let collapsed = self.collapsed.contains(key);
                let show_count = *show_count;
                let first = index == 0
                    || (project.is_some()
                        && matches!(self.sidebar_rows.get(index - 1), Some(Row::Projects { .. })))
                    || matches!(self.sidebar_rows.get(index - 1), Some(Row::Computer { .. }));
                let top = match (first, project.is_some()) {
                    (true, _) => 0.,
                    // Folded Projects stand together as a list.
                    (false, true)
                        if folded.is_some()
                            && matches!(
                                self.sidebar_rows.get(index - 1),
                                Some(Row::Heading {
                                    folded: Some(_),
                                    ..
                                })
                            ) =>
                    {
                        0.
                    }
                    (false, true) => 12.,
                    (false, false) => 16.,
                };
                let naming = project
                    .as_ref()
                    .filter(|_| *source == 0)
                    .and_then(|id| self.name_in_row(id, cx));
                let height = px(if project.is_some() { 32. } else { 24. });
                let root = project.as_ref().filter(|_| *source == 0).and_then(|id| {
                    let projects = &self.services.model.read(cx).snapshot.projects;
                    Some(SharedString::from(
                        projects.iter().find(|p| &p.id == id)?.root.clone(),
                    ))
                });
                if is_pinned(key) || (*source != 0 && show_count) {
                    // Pinned is a plain heading, without a fold action.
                    return column()
                        .w_full()
                        .pt(px(top))
                        .pb(px(2.))
                        .child(
                            row()
                                .h(px(24.))
                                .px(px(8.))
                                .child(caption(title.clone(), p).font_weight(FontWeight::MEDIUM))
                                .child(fill())
                                .child(caption(count.to_string(), p)),
                        )
                        .into_any_element();
                }
                let glyph = match (project.is_some(), collapsed) {
                    (true, true) => "folder",
                    (true, false) => "folder-open",
                    (false, true) => "chevron-right",
                    (false, false) => "chevron-down",
                };
                let group = key.clone();
                let verb = if collapsed { "Expand" } else { "Collapse" };
                let waits = folded.as_ref().and_then(|folded| {
                    let owner = self.sidebar_state.computers.source(*source);
                    let model = self.services.model.read(cx);
                    let (snapshot, reads) = match (*source, owner) {
                        (0, _) => (&model.snapshot, &model.reads),
                        (_, Some(owner)) => (&owner.snapshot, &owner.reads),
                        _ => return None,
                    };
                    let (at, background) = folded.pressing?;
                    let now = chrono::Utc::now().timestamp_millis();
                    let session = snapshot.sessions.get(at)?;
                    let mark = Indicator::for_session(session, background, now, reads, p)?;
                    if let Some(at) = mark.expires {
                        let refresh = &self.sidebar_state.row_refresh;
                        refresh.set(refresh.get().min(at));
                    }
                    Some((folded.waiting, mark))
                });
                let label = if let Some((waiting, mark)) = waits {
                    let most = mark.label;
                    match waiting {
                        0 => format!("{verb} {title}, {most}"),
                        waiting => format!("{verb} {title}, {waiting} waiting on you, {most}"),
                    }
                } else if show_count && *count > 0 {
                    format!("{verb} {title}, {count}")
                } else {
                    format!("{verb} {title}")
                };
                let mut header = row()
                    .group("project-row")
                    .w_full()
                    .h(height)
                    .pr(px(8.))
                    .rounded(px(8.))
                    .hover(move |d| d.bg(p.hover))
                    .child(
                        action(
                            format!("fold-{key}"),
                            label,
                            within_row(p),
                            cx,
                            move |this, _, cx| {
                                if !this.collapsed.remove(&group) {
                                    this.collapsed.insert(group.clone());
                                }
                                if group.starts_with("projects:") {
                                    cx.emit(SidebarEvent::SaveLayout);
                                }
                                this.rebuild_sidebar(cx);
                                cx.notify();
                            },
                        )
                        .flex_1()
                        .h(height)
                        .pl(px(8.))
                        .gap(px(if project.is_some() { 8. } else { 4. }))
                        .min_w_0()
                        .when_some(root.clone(), |d, root| {
                            d.tooltip(move |w, cx| {
                                bytebite_code_native::tooltip::Tooltip::new(root.clone())
                                    .build(w, cx)
                            })
                        })
                        .map(|d| {
                            if project.is_some() {
                                d.child(mark(glyph, 16., p.sidebar_secondary)).child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(p.ui_size))
                                        .text_color(p.sidebar_secondary)
                                        .font_weight(FontWeight::MEDIUM)
                                        .map(|v| match naming {
                                            Some(field) => v
                                                .child(Self::title_field(field, "Project title", p))
                                                .on_mouse_down_out(cx.listener(
                                                    |this, _, _, cx| this.rename_project(cx),
                                                )),
                                            None => v.child(fading_line(title.clone())),
                                        }),
                                )
                            } else {
                                d.child(
                                    caption(title.clone(), p)
                                        .font_weight(FontWeight::MEDIUM)
                                        .truncate(),
                                )
                            }
                        })
                        .when(project.is_none(), |d| {
                            d.child(
                                div()
                                    .when(!collapsed, |d| {
                                        d.opacity(0.).group_hover("project-row", |s| s.opacity(1.))
                                    })
                                    .child(mark(glyph, 14., p.muted)),
                            )
                        })
                        .when(show_count && *count > 0, |d| {
                            d.child(fill()).child(caption(count.to_string(), p))
                        }),
                    );
                // The name has the width of the actions until they show.
                let reveal = |button: Stateful<Div>| {
                    button
                        .h(px(24.))
                        .w(px(0.))
                        .overflow_hidden()
                        .opacity(0.)
                        .group_hover("project-row", |s| s.w(px(24.)).opacity(1.))
                        .focus_visible(|s| s.w(px(24.)).opacity(1.).shadow(p.focus_ring()))
                };
                if *source == 0
                    && let Some(project) = project
                {
                    let project = project.clone();
                    header = header.child(reveal(icon(
                        format!("new-in-{key}"),
                        format!(
                            "New session in {}",
                            root.as_ref().map_or(title.as_str(), |root| root.as_ref())
                        ),
                        "plus",
                        p,
                        cx,
                        move |_, _, cx| {
                            cx.emit(SidebarEvent::StartIn(Some(project.clone())));
                        },
                    )));
                } else if let Some(project) = project
                    && let Some(owner) = self.sidebar_state.computers.source(*source)
                    && owner
                        .peer
                        .permits(bytebite_code_contracts::RemoteScope::Operate)
                    && owner.current(&self.remote)
                {
                    let peer = owner.peer.clone();
                    let epoch = owner.snapshot.epoch.clone();
                    let project = project.clone();
                    header = header.child(reveal(icon(
                        format!("new-in-{key}"),
                        format!("New session in {title} on {}", owner.label),
                        "plus",
                        p,
                        cx,
                        move |this, window, cx| {
                            this.open_peer_project(&peer, &epoch, &project, window, cx)
                        },
                    )));
                } else if key == "projects:recents" {
                    header = header.child(
                        icon(
                            "new-projectless",
                            "New session without a project",
                            "plus",
                            p,
                            cx,
                            |_, _, cx| {
                                cx.emit(SidebarEvent::StartIn(None));
                            },
                        )
                        .size(px(24.)),
                    );
                }
                if let Some(project) = project {
                    let target = if *source == 0 {
                        project.clone()
                    } else {
                        key.clone()
                    };
                    let menu_id = target.clone();
                    header = header
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.toggle(Popover::Project(target.clone()), w, cx);
                            }),
                        )
                        .child(reveal(menu_icon(
                            format!("project-menu-{key}"),
                            format!("Actions for {title}"),
                            "ellipsis",
                            p,
                            cx,
                            move |this, w, cx| {
                                this.toggle(Popover::Project(menu_id.clone()), w, cx)
                            },
                        )));
                }
                // Hovered or not, the count and the mark stand where a row has its own.
                let header = header.children(waits.map(|(waiting, mark)| {
                    row()
                        .flex_shrink_0()
                        .gap(px(6.))
                        .when(waiting > 0, |d| {
                            d.child(caption(waiting.to_string(), p).text_color(p.sidebar_secondary))
                        })
                        .child(mark.render())
                }));
                column()
                    .w_full()
                    .pt(px(top))
                    .pb(px(2.))
                    .child(header)
                    .into_any_element()
            }
            Some(Row::Session {
                source,
                session,
                index,
                background,
                layout,
            }) => {
                let owner = self.sidebar_state.computers.source(*source);
                let snapshot = match (source, owner) {
                    (0, _) => &self.services.model.read(cx).snapshot,
                    (_, Some(owner)) => &owner.snapshot,
                    _ => return div().into_any_element(),
                };
                let control_id = owner.map_or_else(
                    || format!("session-{session}"),
                    |o| {
                        format!(
                            "remote-session-{}",
                            json!([o.peer.activity_id(), o.snapshot.epoch, session])
                        )
                    },
                );
                let identity = format!("preview-{}-{}-{control_id}", self.activity, snapshot.epoch);
                let anchor = tip::mount(
                    identity,
                    |cx| tip::Key {
                        slot: slot.into(),
                        session: session.clone(),
                        epoch: owner
                            .map_or(&self.services.model.read(cx).snapshot, |o| &o.snapshot)
                            .epoch
                            .clone(),
                        peer: owner.map(|o| o.peer.clone()),
                        activity: self.activity,
                    },
                    window,
                    cx,
                );
                let snapshot =
                    owner.map_or(&self.services.model.read(cx).snapshot, |o| &o.snapshot);
                let Some(s) = snapshot.sessions.get(*index).filter(|s| s.id == *session) else {
                    return div().into_any_element();
                };
                column()
                    .w_full()
                    .pb(session_gap(layout))
                    .child(self.sidebar_session(
                        s,
                        owner,
                        (*background, layout),
                        control_id,
                        anchor,
                        window,
                        cx,
                    ))
                    .into_any_element()
            }
            Some(Row::Page {
                key,
                more,
                next,
                less,
            }) => {
                // Each is a full row, as wide as the Sessions above it.
                let below = self.sidebar_rows[..index]
                    .iter()
                    .rev()
                    .find_map(|row| match row {
                        Row::Heading { project, .. } => Some(project.is_some()),
                        _ => None,
                    });
                let inset = if below == Some(true) { 32. } else { 8. };
                let line = |line: Stateful<Div>| {
                    line.w_full()
                        .h(px(32.))
                        .pl(px(inset))
                        .text_color(p.sidebar_secondary)
                };
                let mut paging = column().w_full().gap(px(2.)).pb(px(2.));
                if *more > 0 {
                    let group = key.clone();
                    let next = *next;
                    paging = paging.child(line(button(
                        format!("more-{group}"),
                        format!("Show {more} more"),
                        p,
                        cx,
                        move |this, _, cx| {
                            this.show_counts.insert(group.clone(), next);
                            this.rebuild_sidebar(cx);
                            cx.notify();
                        },
                    )));
                }
                if *less {
                    let group = key.clone();
                    paging = paging.child(line(button(
                        format!("less-{group}"),
                        "Show less",
                        p,
                        cx,
                        move |this, _, cx| {
                            this.show_counts.remove(&group);
                            this.rebuild_sidebar(cx);
                            cx.notify();
                        },
                    )));
                }
                paging.into_any_element()
            }
            Some(Row::Empty) => caption("No sessions yet", p)
                .px_3()
                .py_2()
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sidebar_session(
        &self,
        s: &SessionSummary,
        owner: Option<&crate::peer::ActivityComputer>,
        (background, layout): (BackgroundWork, &str),
        control_id: String,
        anchor: Entity<std::rc::Rc<tip::Trigger>>,
        window: &mut Window,
        cx: &Cx,
    ) -> Div {
        let touch = window.last_input_was_touch();
        let p = sidebar_palette(Palette::current(cx));
        let selected = !self.state(cx).library
            && match owner {
                Some(computer) => self
                    .state(cx)
                    .reader
                    .as_ref()
                    .and_then(WeakEntity::upgrade)
                    .is_some_and(|v| {
                        v.read(cx)
                            .showing(&computer.peer, &computer.snapshot.epoch, &s.id)
                    }),
                None => {
                    !self.state(cx).on_remote_tab()
                        && self.state(cx).session.as_ref() == Some(&s.id)
                }
            };
        let now = chrono::Utc::now().timestamp_millis();
        let (age, next_age) = activity::age_with_deadline(s.last_activity_at_ms, now);
        let cards = self
            .sidebar_state
            .preference(self.services.model.read(cx))
            .map(|setting| &setting["cards"])
            .unwrap_or(&Value::Null);
        let compact = layout == "compact";
        use SessionState::*;
        let reads = owner.map_or(&self.services.model.read(cx).reads, |o| &o.reads);
        let status = Indicator::for_session(s, background, now, reads, p);
        let snapshot = owner.map_or(&self.services.model.read(cx).snapshot, |o| &o.snapshot);
        let project = s
            .project_id
            .as_ref()
            .and_then(|id| snapshot.projects.iter().find(|pr| &pr.id == id));
        let name = project
            .map(|pr| pr.name.as_str())
            .unwrap_or("Without a project");
        let computer = owner
            .filter(|_| self.activity)
            .map(|o| o.label.as_str())
            .or_else(|| {
                (self.activity && cards["computerNames"] == "every").then_some(
                    self.sidebar_state
                        .computers
                        .local_label
                        .as_deref()
                        .unwrap_or("This computer"),
                )
            });
        let name = computer.map_or_else(|| name.to_owned(), |c| format!("{c} · {name}"));
        let provider = provider_label(&s.provider);
        let worktree = if owner.is_none() {
            self.activity_worktree(&s.workspace)
        } else {
            None
        };
        let mut label = format!(
            "{}, {name}, {provider}, {}, {age}",
            s.title,
            status.map_or(if s.unread { "Unread" } else { "Idle" }, |mark| mark.label)
        );
        if !self.activity
            && let Some(owner) = owner
        {
            label.push_str(", ");
            label.push_str(&owner.label);
        }
        if let Some(branch) = worktree {
            label.push_str(", Worktree ");
            label.push_str(branch);
        }
        let menu_open = match owner {
            Some(o) => {
                matches!(&self.state(cx).popover, Some(Popover::PeerSession(row)) if row.matches(&o.peer, &snapshot.epoch, &s.id))
            }
            None => {
                self.state(cx)
                    .menu_trigger
                    .as_ref()
                    .is_none_or(|id| id.starts_with("session-menu-"))
                    && matches!(&self.state(cx).popover,Some(Popover::Session(id)) if id==&s.id)
            }
        };
        let editing = self.title_in_row(&s.id, cx).filter(|_| owner.is_none());
        let mut title = row().w_full().gap_1().child(
            div()
                .flex_1()
                .min_w_0()
                .when(s.unread, |v| v.font_weight(FontWeight::MEDIUM))
                .when(!s.unread && !selected && status.is_none(), |v| {
                    v.text_color(p.sidebar.blend(p.foreground.opacity(0.88)))
                })
                .map(|v| match editing {
                    Some(field) => v
                        .child(Self::title_field(field, "Session title", p))
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.save_session_title(cx);
                        })),
                    None => v.child(fading_line(s.title.clone())),
                }),
        );
        if compact && let Some(computer) = computer {
            title = title.child(caption(computer.to_owned(), p).truncate().max_w(px(82.)));
        }
        let details_first = !compact && layout != "title";
        // The title leads, then the reply. The selected card's fill costs contrast, so
        // there the details fade less.
        let secondary = if compact {
            p.sidebar.blend(p.foreground.opacity(0.8))
        } else if selected {
            p.muted
        } else {
            p.sidebar_faint
        };
        let refresh = &self.sidebar_state.row_refresh;
        if let Some(at) = status.and_then(|mark| mark.expires) {
            refresh.set(refresh.get().min(at));
        }
        if !compact || (self.activity && status.is_none()) {
            refresh.set(refresh.get().min(activity::shared_minute(next_age)));
        }
        let age = caption(age, p).text_color(secondary);
        let project = caption(name, p).text_color(secondary).min_w_0().truncate();
        let place = if let Some(branch) = worktree.filter(|_| !compact) {
            let tip = format!("Worktree · {branch}");
            row().flex_1().gap(px(6.)).child(project).child(
                row()
                    .id("session-worktree")
                    .min_w(px(14.))
                    .flex_shrink(99.)
                    .overflow_hidden()
                    .gap(px(4.))
                    .child(mark("folder-git-2", 14., secondary))
                    .child(
                        caption(branch.to_owned(), p)
                            .text_color(secondary)
                            .min_w_0()
                            .truncate(),
                    )
                    .tooltip(move |w, cx| {
                        bytebite_code_native::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    }),
            )
        } else {
            project.flex_1()
        };
        let place = row()
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .when(s.project_id.is_some(), |d| {
                d.child(mark("folder", 14., secondary))
            })
            .child(place);
        let mut details = row().w_full().gap(px(8.)).child(place);
        let quick_archive = self.activity
            && !self.editing_session()
            && owner.is_none_or(|o| o.peer.manage() && o.current(&self.remote));
        let show_actions = menu_open || touch;
        let action_width = if quick_archive { 48. } else { 24. };
        let trailing = self.activity && cards["harness"] == "end";
        let harness = || {
            let icon = provider_mark(&s.provider, self.sidebar_state.provider_colors, p);
            if self.activity {
                row()
                    .w(px(16.))
                    .flex_shrink_0()
                    .justify_center()
                    .child(icon)
            } else {
                icon
            }
        };
        let mut end = row().flex_shrink_0().justify_end().gap(px(6.));
        if self.activity && compact && s.project_id.is_some() {
            end = end.child(mark("folder", 14., secondary));
        }
        if details_first || (self.activity && compact && status.is_none()) {
            end = end.child(age);
        } else if !compact {
            details = details.child(age);
        }
        if let Some(indicator) = status {
            end = end.child(indicator.render());
        }
        if compact && trailing {
            end = end.child(harness());
        }
        let end = if action_width > 0. {
            end.id(match owner {
                None => format!("session-marks-{}", s.id),
                Some(o) => format!(
                    "remote-marks-{}",
                    json!([o.peer.activity_id(), o.snapshot.epoch, s.id])
                ),
            })
            .when(show_actions, |d| d.min_w(px(action_width)).opacity(0.))
            .group_hover("session-row", |d| d.min_w(px(action_width)).opacity(0.))
            .into_any_element()
        } else {
            end.into_any_element()
        };
        if details_first {
            details = details.child(end);
        } else if self.activity || status.is_some() {
            title = title.child(end);
        }
        let preview = if layout == "reply" {
            match session_state(s, background) {
                NeedsApproval | NeedsAnswer | Paused | Limited | Error => {
                    status.map(|mark| mark.label.to_owned())
                }
                _ => s.latest_turn_preview.as_deref().map(latest_reply::plain),
            }
            .filter(|line| !line.is_empty())
        } else {
            None
        };
        // The mark belongs to one line of a card: the title's when it leads and
        // the last one when it trails. The other lines keep their whole width.
        let leading = self.activity && !trailing && !compact;
        let mut reply = preview.map(|preview| {
            row()
                .w_full()
                .gap(px(8.))
                .when(leading, |d| d.pl(px(24.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px((p.ui_size - 2.).max(10.)))
                        .text_color(p.muted)
                        .child(fading_line(preview)),
                )
        });
        if leading {
            title = row().w_full().gap(px(8.)).child(harness()).child(title);
            details = details.pl(px(24.));
        } else if trailing && !compact {
            if !details_first {
                details = details.child(harness());
            } else if let Some(line) = reply.take() {
                reply = Some(line.child(harness()));
            } else {
                title = title.gap(px(8.)).child(harness());
            }
        }
        let mut lines = column().flex_1().min_w_0().gap(px(2.));
        lines = match layout {
            "compact" => lines.child(title),
            "title" => lines.child(title).child(details),
            _ => lines.child(details).child(title),
        };
        let mut menu_top = if details_first { 2. } else { 4. };
        if layout == "reply" && reply.is_none() {
            // Without its last line the two remaining lines are centered in the card.
            menu_top += 9.;
        }
        lines = lines.children(reply);
        let target = s.id.clone();
        let remote = owner.map(|o| (o.peer.clone(), o.snapshot.epoch.clone()));
        let mut control = action(control_id, label, within_row(p), cx, move |this, w, cx| {
            if let Some((peer, epoch)) = &remote {
                this.open_listed_peer(peer, epoch, &target, w, cx);
            } else {
                cx.emit(SidebarEvent::Select(target.clone()));
            }
        })
        .when(owner.is_none(), |d| {
            d.on_drag(navigation::TabDrag::Sidebar(s.id.clone()), chrome::tab_drag)
        })
        .h(session_height(layout))
        .px(px(8.))
        .gap(px(8.))
        .min_w_0()
        .flex_1();
        control = if trailing || leading {
            control.child(lines)
        } else {
            control.child(harness()).child(lines)
        };
        #[cfg(feature = "driver")]
        let control = control.when(owner.is_none() && !selected, |d| {
            d.key_context("DriverOtherSession")
        });
        let (control, mounted) = tip::trigger(control, anchor, cx);
        let position = |button: Stateful<Div>, right: f32| {
            button
                .size(px(24.))
                .absolute()
                .right(px(right))
                .top(px(menu_top))
                .opacity(if show_actions { 1. } else { 0. })
                .group_hover("session-row", |style| style.opacity(1.))
                .focus_visible(|style| style.opacity(1.).bg(p.sidebar).shadow(p.focus_ring()))
        };
        if let Some(owner) = owner {
            let archive = quick_archive.then(|| {
                let candidate = crate::remote::archive::ArchiveCandidate {
                    peer: owner.peer.clone(),
                    epoch: owner.snapshot.epoch.clone(),
                    session: s.id.clone(),
                    title: s.title.clone(),
                };
                let key = archive_actions::button_id(
                    &candidate.peer,
                    &candidate.epoch,
                    &candidate.session,
                );
                let button = icon(
                    key,
                    format!("Archive {} on {}", s.title, owner.label),
                    "archive",
                    p,
                    cx,
                    move |this, w, cx| {
                        if !w.last_input_was_touch() || touch {
                            this.archive_peer_activity(&candidate, w, cx);
                        }
                    },
                );
                position(button, 32.)
            });
            let target = mounted.clone();
            let menu = menu_icon(
                format!(
                    "session-menu-peer-{}",
                    json!([owner.peer.activity_id(), snapshot.epoch, s.id])
                ),
                format!("Actions for {} on {}", s.title, owner.label),
                "ellipsis",
                p,
                cx,
                move |this, w, cx| {
                    if !w.last_input_was_touch() || touch {
                        this.toggle_peer_actions(&target, w, cx);
                    }
                },
            );
            return row()
                .group("session-row")
                .relative()
                .w_full()
                .rounded(px(8.))
                .hover(move |d| d.bg(p.hover))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        this.toggle_peer_actions(&mounted, w, cx);
                    }),
                )
                .child(control)
                .children(archive)
                .child(position(menu, 8.));
        }
        let archive = quick_archive.then(|| {
            let target = s.id.clone();
            let title = s.title.clone();
            let epoch = self.services.model.read(cx).snapshot.epoch.clone();
            let button = icon(
                format!("session-archive-{target}"),
                format!("Archive {title}"),
                "archive",
                p,
                cx,
                move |this, w, cx| {
                    // A first tap must not activate an action that was hidden at rest.
                    if (w.last_input_was_touch() && !touch)
                        || !this.activity
                        || this.services.submissions.read(cx).closing()
                        || this.state(cx).popover.is_some()
                        || this.services.model.read(cx).snapshot.epoch != epoch
                        || !this
                            .services
                            .model
                            .read(cx)
                            .session(&target)
                            .is_some_and(|row| row.archive.is_none() && row.title == title)
                    {
                        return;
                    }
                    cx.emit(SidebarEvent::QuickArchive(target.clone()));
                },
            );
            position(button, 32.)
        });
        let target = s.id.clone();
        let menu = menu_icon(
            format!("session-menu-{target}"),
            format!("Actions for {}", s.title),
            "ellipsis",
            p,
            cx,
            move |_, _, cx| cx.emit(SidebarEvent::SessionMenu(Popover::Session(target.clone()))),
        );
        let target = s.id.clone();
        row()
            .group("session-row")
            .w_full()
            .rounded(px(8.))
            .relative()
            .hover(move |d| d.bg(if selected { p.selected } else { p.hover }))
            .when(selected, |d| d.bg(p.selected))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.toggle(Popover::Session(target.clone()), w, cx);
                }),
            )
            .child(control)
            .children(archive)
            .child(position(menu, 8.))
    }
}
pub(super) fn frame(sidebar: Entity<repaint::Frame<Sidebar>>, footer: AnyElement, cx: &App) -> Div {
    let p = sidebar_palette(Palette::current(cx));
    column()
        .size_full()
        .min_h_0()
        .flex_shrink_0()
        .bg(p.sidebar.opacity(cx.global::<Appearance>().sidebar_opacity))
        .text_color(p.foreground)
        .text_size(px(p.ui_size))
        .child(sidebar)
        .child(footer)
}
impl Sidebar {
    pub(super) fn draw_head(&mut self, head: &Head, _: &mut Window, cx: &mut Cx) -> AnyElement {
        let p = sidebar_palette(Palette::current(cx));
        // The current row keeps its fill under the pointer.
        let current = |current: bool| Palette {
            hover: if current { p.selected } else { p.hover },
            ..p
        };
        let title = row()
            .h(px(36.))
            .pl(px(16.))
            .pr(px(8.))
            .gap(px(2.))
            .flex_shrink_0()
            .child(
                fill()
                    .text_size(px(p.ui_size + 6.))
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child("ByteBite Code"),
            )
            .child(self.view_button(head, p, cx))
            .child(icon_with_shortcut(
                ("search-sessions", "Search sessions", "search"),
                "k",
                Palette {
                    muted: p.sidebar_secondary,
                    ..p
                },
                cx,
                |_, _, cx| {
                    cx.emit(SidebarEvent::Search);
                },
            ));
        let top = column()
            .px(px(8.))
            .pt(px(4.))
            .pb(px(12.))
            .gap(px(2.))
            .flex_shrink_0()
            .child(
                action(
                    "new-session",
                    "New session",
                    current(head.new_session),
                    cx,
                    |_, _, cx| {
                        cx.emit(SidebarEvent::New);
                    },
                )
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .h(px(32.))
                .rounded(px(8.))
                .when(head.new_session, |d| d.bg(p.selected))
                .child(mark("square-pen", 16., p.sidebar_secondary))
                .child(fill().child("New session"))
                .child(caption(shortcut("N"), p).text_color(p.sidebar_secondary)),
            )
            .child(
                action(
                    "extensions",
                    "Extensions",
                    current(head.library),
                    cx,
                    |_, _, cx| {
                        cx.emit(SidebarEvent::Extensions);
                    },
                )
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .h(px(32.))
                .rounded(px(8.))
                .when(head.library, |d| d.bg(p.selected))
                .child(mark("blocks", 16., p.sidebar_secondary))
                .child("Extensions"),
            );
        column().child(title).child(top).into_any_element()
    }

    pub(super) fn draw_tray(&mut self, _: &(), window: &mut Window, cx: &mut Cx) -> AnyElement {
        let p = sidebar_palette(Palette::current(cx));
        column()
            .child(self.archive_tray(p, window, cx))
            .into_any_element()
    }
}
impl repaint::Framed for Sidebar {
    fn frame(&mut self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let p = sidebar_palette(Palette::current(cx));
        let state = self.state(cx);
        let head = Head {
            new_session: !state.library && !state.on_remote_tab() && state.draft,
            library: state.library,
            activity: self.activity,
            filters: if self.activity {
                self.sidebar_state.filter_count()
            } else {
                0
            },
        };
        let part = || StyleRefinement::default().w_full().flex_shrink_0();
        let head = Region::mount(&self.head, head, part(), window, cx);
        let archive = Region::mount(&self.tray, (), part(), window, cx);
        let sessions = region::show(
            &self.session_rows,
            StyleRefinement::default().size_full(),
            true,
            window,
        );
        column()
            .w_full()
            .flex_1()
            .min_h_0()
            .child(head)
            .child(column().flex_1().min_h_0().pl(px(8.)).child(sessions))
            .when(
                self.activity && (self.sidebar_state.empty || self.sidebar_state.hidden > 0),
                |d| d.child(self.activity_notice(p, cx)),
            )
            .when(
                (self.activity || !self.sidebar_state.computers.items.is_empty())
                    && self.sidebar_state.computers.incomplete,
                |d| {
                    d.child(
                        caption("Some computers could not be listed.", p)
                            .px_2()
                            .py_1(),
                    )
                },
            )
            .child(archive)
            .into_any_element()
    }
}

impl tip::List for Sidebar {
    fn preview(&mut self) -> &mut Option<tip::Preview> {
        &mut self.sidebar_state.preview
    }

    fn row<'a>(&'a self, key: &tip::Key, w: &mut Window, cx: &'a mut Cx) -> Option<tip::Row<'a>> {
        if self.activity != key.activity
            || (self.state(cx).covered() && !self.state(cx).on_remote_tab())
            || self.state(cx).searching
            || self.services.submissions.read(cx).closing()
            || self.state(cx).popover.is_some()
            || self.sidebar_state.session_edit.is_some()
            || self.state(cx).attachment
            || self.state(cx).expanded
            || (!self.state(cx).sidebar && self.state(cx).peek != Peek::Open)
            || window_state::modal_blocks_input(
                &self.services.window_state,
                self.state(cx).expanded,
                self.state(cx).gallery,
                w,
                cx,
            )
            || self.state(cx).gallery
        {
            return None;
        }
        let (computer, snapshot) =
            match &key.peer {
                None if self.services.submissions.read(cx).online => {
                    (0, &self.services.model.read(cx).snapshot)
                }
                Some(peer) => {
                    let (slot, owner) =
                        self.sidebar_state.computers.items.iter().enumerate().find(
                            |(_, owner)| &owner.peer == peer && owner.current(&self.remote),
                        )?;
                    (slot + 1, &owner.snapshot)
                }
                _ => return None,
            };
        let identifies = |row: &Row| {
            matches!(row, Row::Session {source, session, ..}
            if *source == computer && session == &key.session)
        };
        if !self
            .sidebar_rows
            .get(key.slot.get())
            .is_some_and(identifies)
        {
            key.slot.set(self.sidebar_rows.iter().position(identifies)?);
        }
        let Row::Session {
            index, background, ..
        } = self.sidebar_rows.get(key.slot.get())?
        else {
            return None;
        };
        let row = snapshot.sessions.get(*index)?;
        (key.epoch == snapshot.epoch && row.id == key.session && row.archive.is_none()).then_some(
            tip::Row {
                session: row,
                background: *background,
                sequence: snapshot.sequence,
                palette: Palette::current(cx),
            },
        )
    }

    fn request(&self, key: &tip::Key, row: &tip::Row<'_>) -> PreviewRequest {
        match &key.peer {
            Some(peer) => {
                PreviewRequest::peer(&self.remote, peer, &key.epoch, row.sequence, row.session)
            }
            None => {
                PreviewRequest::local(&self.host.workspace, &key.epoch, row.sequence, row.session)
            }
        }
    }
}

impl Sidebar {
    /// How many Sessions of a folded Project wait, and its most pressing one.
    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn folded(&self, group: &str, cx: &App) -> Option<(usize, Option<String>)> {
        let sessions = &self.services.model.read(cx).snapshot.sessions;
        self.sidebar_rows.iter().find_map(|row| match row {
            Row::Heading { key, folded, .. } if key == group => {
                let folded = (*folded)?;
                let pressing = folded.pressing.map(|(at, _)| sessions[at].title.clone());
                Some((folded.waiting, pressing))
            }
            _ => None,
        })
    }

    pub(super) fn dismiss_session_preview(&mut self, cx: &mut Cx) -> bool {
        tip::dismiss(self, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{INITIAL, Row, adjacent, followed, replace_rows, replaced, shelf};
    use gpui::{
        Context, IntoElement, ListAlignment, ListOffset, ListState, ParentElement, Render,
        ScrollDelta, ScrollEvent, Styled, TestAppContext, Window, div, list, point, px, size,
    };

    /// The rows that list these Sessions, where `snapshot` places them.
    fn listed(snapshot: &[&str], sections: &[(&str, &[&str])]) -> Vec<Row> {
        let mut rows = vec![];
        for (key, sessions) in sections {
            rows.push(Row::Heading {
                source: 0,
                show_count: false,
                key: (*key).into(),
                title: (*key).into(),
                count: 0,
                project: None,
                folded: None,
            });
            rows.extend(sessions.iter().map(|id| Row::Session {
                source: 0,
                session: (*id).into(),
                index: snapshot.iter().position(|s| s == id).unwrap(),
                background: Default::default(),
                layout: "compact",
            }));
        }
        rows
    }

    #[test]
    fn an_archived_session_leaves_every_other_row_in_place() {
        let ids = ["a", "b", "c", "d", "e"];
        let old = listed(&ids, &[("recent", &ids)]);
        // Every later Session moves up in the snapshot.
        let new = listed(&ids[1..], &[("recent", &ids[1..])]);
        assert_eq!(replaced(&old, &new), (1..2, 0));
        assert_eq!(replaced(&old, &old), (6..6, 0));
    }

    #[test]
    fn the_reader_keeps_the_place_when_a_session_changes_section() {
        let ids = ["a", "b", "c", "d", "e"];
        let old = listed(&ids, &[("recent", &ids)]);
        let new = listed(
            &ids,
            &[("working", &["d"]), ("recent", &["a", "b", "c", "e"])],
        );
        assert!(replaced(&old, &new).0.contains(&3));
        // "c" is at the top, and stays there.
        assert_eq!(followed(&old, &new, 3), Some((3, 5)));
        // "d" itself went up. The list stays with the row after it.
        assert_eq!(followed(&old, &new, 4), Some((5, 6)));
        let gone = listed(&["a", "e"], &[("recent", &["a", "e"])]);
        assert_eq!(followed(&old, &gone, 2), Some((5, 2)));
    }

    #[test]
    fn the_list_stays_with_its_top_row_when_the_number_of_rows_is_the_same() {
        let ids = ["x", "a", "b", "c", "d", "e"];
        let old = listed(&ids, &[("working", &["x"]), ("recent", &ids[1..])]);
        let new = listed(
            &ids,
            &[("working", &["d", "x"]), ("recent", &["a", "b", "c", "e"])],
        );
        assert_eq!(old.len(), new.len());
        let list = ListState::new(old.len(), ListAlignment::Top, px(0.));
        let place = |item_ix, offset| ListOffset {
            item_ix,
            offset_in_item: px(offset),
        };
        let top = || {
            let top = list.logical_scroll_top();
            (top.item_ix, top.offset_in_item)
        };
        // "c" is at the top, partly scrolled out.
        list.scroll_to(place(5, 8.));
        assert!(replace_rows(&list, &old, &new));
        assert_eq!(top(), (6, px(8.)));
        // At the very top, the new row comes into view instead.
        list.scroll_to(place(0, 0.));
        assert!(replace_rows(&list, &new, &old));
        assert_eq!(top(), (0, px(0.)));
    }

    struct Rows(ListState, usize);
    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.1 += 1;
            div().size_full().child(
                list(self.0.clone(), |_, _, _| {
                    div().h(px(34.)).into_any_element()
                })
                .size_full(),
            )
        }
    }

    #[gpui::test]
    fn momentum_at_a_sidebar_edge_stops_drawing_but_can_reverse(cx: &mut TestAppContext) {
        let list =
            ListState::new(50, ListAlignment::Top, px(240.)).with_uniform_item_height(px(34.));
        let (rows, cx) = cx.add_window_view(|_, _| Rows(list.clone(), 0));
        cx.simulate_resize(size(px(300.), px(400.)));
        cx.run_until_parked();
        let wheel = |cx: &mut gpui::VisualTestContext, delta| {
            cx.simulate_event(ScrollEvent {
                position: point(px(100.), px(100.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
                ..Default::default()
            });
            cx.run_until_parked();
        };
        for edge in [1., -1.] {
            wheel(cx, edge * 4000.);
            let before = rows.read_with(cx, |rows, _| rows.1);
            let at_edge = list.scroll_px_offset_for_scrollbar();
            for _ in 0..4 {
                wheel(cx, edge * 5.);
            }
            assert_eq!(rows.read_with(cx, |rows, _| rows.1), before);
            wheel(cx, -edge * 3.);
            assert_eq!(
                list.scroll_px_offset_for_scrollbar().y,
                at_edge.y - px(edge * 3.)
            );
            assert!(rows.read_with(cx, |rows, _| rows.1) > before);
        }
    }

    #[gpui::test]
    fn a_quick_scroll_goes_past_the_rows_that_were_drawn(cx: &mut TestAppContext) {
        let ids: Vec<_> = (0..200).map(|id| id.to_string()).collect();
        let ids: Vec<_> = ids.iter().map(String::as_str).collect();
        let rows = listed(&ids, &[("recent", &ids)]);
        let state = ListState::new(0, ListAlignment::Top, px(240.));
        assert!(replace_rows(&state, &[], &rows));
        let (_, cx) = cx.add_window_view(|_, _| Rows(state.clone(), 0));
        cx.simulate_resize(size(px(300.), px(400.)));
        cx.run_until_parked();
        cx.simulate_event(ScrollEvent {
            position: point(px(100.), px(100.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-1500.))),
            ..Default::default()
        });
        assert_eq!(state.scroll_px_offset_for_scrollbar().y, px(-1500.));
    }

    #[test]
    fn adjacent_navigation_clamps_but_waiting_wraps() {
        let ids = ["failed", "approval", "question"];
        assert_eq!(adjacent(&ids, None, -1), Some("question"));
        assert_eq!(adjacent(&ids, None, 1), Some("failed"));
        assert_eq!(adjacent(&ids, Some(&"question"), 1), None);
        assert_eq!(adjacent(&ids, Some(&"failed"), -1), None);
        assert_eq!(adjacent(&ids, Some(&"question"), 0), Some("failed"));
        assert_eq!(adjacent(&ids, Some(&"filtered-out"), 0), Some("failed"));
        assert_eq!(adjacent(&ids[..1], Some(&"failed"), 0), None);
        assert_eq!(adjacent::<&str>(&[], None, 0), None);
    }

    #[test]
    fn the_shelf_holds_the_latest_used_sessions_in_the_order_they_were_made() {
        let used = [9., 1., 8., 7., 2., 6., 5., 3.];
        let members = (used.iter().enumerate()).map(|(index, at)| (index, *at, index == 1));
        let mut rows = vec![];
        let row = |index: usize| Row::Session {
            source: 0,
            session: index.to_string(),
            index,
            background: Default::default(),
            layout: "compact",
        };
        shelf(
            &mut rows,
            "project".into(),
            INITIAL,
            members,
            usize::cmp,
            row,
        );
        let listed: Vec<_> = (rows.iter())
            .filter_map(|row| match row {
                Row::Session { index, .. } => Some(*index),
                _ => None,
            })
            .collect();
        // "1" is old and waits.
        assert_eq!(listed, [0, 1, 2, 3, 5, 6]);
        assert!(matches!(rows.last(), Some(Row::Page { more: 2, .. })));
    }

    #[test]
    fn a_page_reveals_twenty_five_hidden_sessions_without_losing_waiting_work() {
        let page = |shown| {
            let mut rows = vec![];
            let members =
                (0..40).map(|index| (index, -(index as f64), matches!(index, 6 | 20 | 38)));
            shelf(
                &mut rows,
                "project".into(),
                shown,
                members,
                usize::cmp,
                |index| Row::Session {
                    source: 0,
                    session: index.to_string(),
                    index,
                    background: Default::default(),
                    layout: "compact",
                },
            );
            rows
        };
        let first = page(INITIAL);
        assert_eq!(first.len(), 9);
        assert!(matches!(
            first.last(),
            Some(Row::Page {
                more: 25,
                next: 32,
                less: false,
                ..
            })
        ));
        let second = page(32);
        assert_eq!(second.len(), 34);
        assert!(matches!(
            second.get(32),
            Some(Row::Session { index: 38, .. })
        ));
        assert!(matches!(
            second.last(),
            Some(Row::Page {
                more: 7,
                next: 40,
                less: true,
                ..
            })
        ));
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window_tests {
    use super::{Popover, Row, SIDEBAR, json};
    use crate::desktop::test_window::on_a_window;

    #[test]
    fn project_shelf_and_keyboard_share_the_saved_order() {
        on_a_window(
            "desktop::sidebar::window_tests::project_shelf_and_keyboard_share_the_saved_order",
            |shown| {
                shown.apply(json!({"kind":"projectChanged","project":{
                    "id":"app","name":"App","root":"/test","pinned":false,"position":0
                }}));
                for (i, name) in ["f", "a", "e", "b", "d", "c"].into_iter().enumerate() {
                    shown.apply(json!({"kind":"sessionChanged","session":{
                        "id":name,"title":name,"projectId":"app","workspace":"/test",
                        "provider":"codex","providerInstance":"codex","createdAtMs":i+1,
                        "lastActivityAtMs":if name == "a" || name == "e" { 1 } else { i+2 },
                        "latestTurnStatus":"completed","pendingRequests":0,
                        "latestModelSelection":{"provider":"codex","model":"test"}
                    }}));
                }
                shown.event(json!({"kind":"settingChanged","setting":{
                    "key":SIDEBAR,"value":{"view":"projects","projectSort":{"app":"name"}}
                }}));
                shown.read(|this, cx| {
                    let rail = this.sidebar.read(cx);
                    let listed = rail
                        .sidebar_rows
                        .iter()
                        .filter_map(|row| match row {
                            Row::Session { session, .. } => Some(session.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(listed, ["b", "c", "d", "e", "f"]);
                    // The sixth row stays reachable even when it is off the shelf.
                    assert_eq!(rail.adjacent_session(1, cx).as_deref(), Some("a"));
                    assert_eq!(rail.adjacent_session(-1, cx).as_deref(), Some("f"));
                });
            },
        );
    }

    #[test]
    fn down_on_projects_opens_view_options_and_escape_returns_focus() {
        on_a_window(
            "desktop::sidebar::window_tests::down_on_projects_opens_view_options_and_escape_returns_focus",
            |shown| {
                shown.act(|this, w, cx| {
                    let focus = this
                        .sidebar
                        .read(cx)
                        .sidebar_state
                        .view_focus
                        .clone()
                        .unwrap();
                    focus.focus(w, cx);
                });
                shown.key("down");
                shown.read(|this, cx| {
                    assert!(!this.sidebar.read(cx).activity);
                    assert!(matches!(this.state(cx).popover, Some(Popover::Activity)));
                    assert_eq!(
                        this.state(cx).menu_trigger.as_deref(),
                        Some("activity-options")
                    );
                });
                // Capture the open surface after its entrance transition.
                for _ in 0..5 {
                    shown.settle();
                }
                shown.act(|this, w, cx| {
                    assert!(this.menu_focus.contains_focused(w, cx));
                });
                crate::desktop::conversation::notices::states::picture(shown, "project-options");
                shown.key("escape");
                shown.act(|this, w, cx| {
                    assert!(this.state(cx).popover.is_none());
                    assert!(
                        this.sidebar
                            .read(cx)
                            .sidebar_state
                            .view_focus
                            .as_ref()
                            .unwrap()
                            .is_focused(w)
                    );
                });
            },
        );
    }
}
