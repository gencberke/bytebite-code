//! What the reader did to the list of changed files. Folding, wrapping and the
//! place survive a refresh. Parsed diffs exist only near the visible part.
use super::{Listing, file_id, patch::Diff, review::Range};
use bytebite_code_contracts::WorkspaceFileChange;
use gpui::{
    App, Bounds, FocusHandle, ListAlignment, ListOffset, ListState, Pixels, ScrollHandle,
    ScrollStrategy, SharedString, UniformListScrollHandle, Window, px,
};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

/// A diff scrolls inside its own box above this many rows, as in the beta.
pub(super) const VISIBLE_ROWS: usize = 18;
/// Enough for a tall window. A diff farther away is parsed again on return.
const MOUNTED: usize = 48;

#[derive(Clone, Copy)]
pub(super) enum Item {
    Summary,
    Layer(&'static str),
    File(usize),
}

pub(super) enum Scroll {
    /// Few enough rows to lay out at once, so the box can fit them.
    Short(ScrollHandle),
    Wrapped(ListState),
    Flat(UniformListScrollHandle),
}

impl Scroll {
    fn new(rows: usize, wrap: bool, top: usize) -> Self {
        let top = top.min(rows.saturating_sub(1));
        if !wrap {
            let handle = UniformListScrollHandle::new();
            handle.scroll_to_item_strict(top, ScrollStrategy::Top);
            Self::Flat(handle)
        } else if rows < VISIBLE_ROWS {
            let handle = ScrollHandle::new();
            handle.scroll_to_top_of_item(top);
            Self::Short(handle)
        } else {
            let list = ListState::new(rows, ListAlignment::Top, px(40.));
            list.scroll_to(ListOffset {
                item_ix: top,
                offset_in_item: px(0.),
            });
            Self::Wrapped(list)
        }
    }

    pub(super) fn top(&self, rows: usize) -> usize {
        match self {
            Self::Short(handle) => handle.top_item(),
            Self::Wrapped(list) => list.logical_scroll_top().item_ix,
            Self::Flat(handle) => {
                let state = handle.0.borrow();
                match (&state.deferred_scroll_to_item, state.last_item_size) {
                    (Some(target), _) => target.item_index,
                    // `item` is the size of the box, `contents` of all its rows.
                    (None, Some(size)) if size.contents.height > px(0.) => {
                        let past = -state.base_handle.offset().y / size.contents.height;
                        // A row at the very top must not round down to the one before it.
                        (past * rows as f32 + 0.01) as usize
                    }
                    _ => 0,
                }
            }
        }
    }

    fn reveal(&self, index: usize) {
        match self {
            Self::Short(handle) => handle.scroll_to_item(index),
            Self::Wrapped(list) => list.scroll_to_reveal_item(index),
            Self::Flat(handle) => handle.scroll_to_item(index, ScrollStrategy::Nearest),
        }
    }

    /// Handles keep the raw wheel distance until the next layout limits it.
    fn offset(&self) -> Pixels {
        let limited = |handle: &ScrollHandle| {
            handle
                .offset()
                .y
                .clamp(-handle.max_offset().y.max(px(0.)), px(0.))
        };
        match self {
            Self::Short(handle) => limited(handle),
            Self::Wrapped(list) => list.scroll_px_offset_for_scrollbar().y,
            Self::Flat(handle) => limited(&handle.0.borrow().base_handle),
        }
    }
}

/// A list forgets every height when its width changes, and then a fast wheel
/// stops at the last row it measured. Guess the rest once per width.
#[derive(Default)]
struct Guess(Cell<Pixels>);

impl Guess {
    fn fill(&self, list: &ListState, height: Pixels) {
        let width = list.viewport_bounds().size.width;
        if self.0.replace(width) != width {
            let _ = list.clone().with_uniform_item_height(height);
        }
    }
}

pub(super) struct Body {
    pub diff: Diff,
    pub range: Option<Range>,
    pub focus: FocusHandle,
    pub scroll: Scroll,
    /// Where the rounded box is on screen, for the colors painted inside it.
    pub frame: Rc<Cell<Bounds<Pixels>>>,
    offset: Cell<Pixels>,
    guess: Guess,
}

impl Body {
    fn new(file: Arc<WorkspaceFileChange>, wrap: bool, top: usize, focus: FocusHandle) -> Self {
        let diff = Diff::new(file);
        Self {
            scroll: Scroll::new(diff.lines.len(), wrap, top),
            diff,
            range: None,
            focus,
            frame: Rc::default(),
            offset: Cell::default(),
            guess: Guess::default(),
        }
    }

    pub fn reveal(&self, line: usize) {
        self.scroll.reveal(line);
    }

    pub fn painted(&self) {
        if let Scroll::Wrapped(list) = &self.scroll {
            self.guess.fill(list, px(16.));
        }
        self.offset.set(self.scroll.offset());
    }

    /// True when the last wheel event moved this diff. Otherwise it was at its
    /// edge and the event belongs to the list around it.
    pub fn took_wheel(&self) -> bool {
        let now = self.scroll.offset();
        self.offset.replace(now) != now
    }
}

/// One listed file, in the order of the listing.
struct Row {
    id: SharedString,
    // Made when the list is drawn, so a read in the background needs no window.
    focus: Option<FocusHandle>,
}

/// Where the list was when it was last mounted.
struct Place {
    file: Option<SharedString>,
    at: usize,
    offset: Pixels,
}

#[derive(Default)]
pub(in crate::inspector) struct Sections {
    folded: HashSet<SharedString>,
    all_folded: bool,
    rows: Vec<Row>,
    pub(super) items: Vec<Item>,
    pub(super) list: Option<ListState>,
    // The list knows the focus handle of every section.
    bound: bool,
    guess: Guess,
    pub(super) bodies: HashMap<usize, Body>,
    // None while the heading is at the top.
    place: Option<Place>,
    focused: Option<FocusHandle>,
}

impl Sections {
    pub(super) fn id(&self, index: usize) -> SharedString {
        self.rows
            .get(index)
            .map_or_else(SharedString::default, |row| row.id.clone())
    }

    pub(super) fn focus(&self, index: usize) -> Option<&FocusHandle> {
        self.rows.get(index)?.focus.as_ref()
    }

    pub(super) fn expanded(&self, index: usize) -> bool {
        self.rows
            .get(index)
            .is_some_and(|row| !self.folded.contains(&row.id))
    }

    pub(super) fn all_folded(&self) -> bool {
        self.all_folded
    }

    fn count_folds(&mut self) {
        let mut rows = self.rows.iter();
        self.all_folded = !rows.as_slice().is_empty() && rows.all(|r| self.folded.contains(&r.id));
    }

    pub(super) fn toggle(&mut self, index: usize) {
        let id = self.id(index);
        if !self.folded.remove(&id) {
            self.folded.insert(id);
            self.bodies.remove(&index);
        }
        self.count_folds();
    }

    pub(super) fn toggle_all(&mut self) {
        if self.all_folded {
            self.folded.clear();
        } else {
            self.folded.extend(self.rows.iter().map(|r| r.id.clone()));
            self.bodies.clear();
        }
        self.count_folds();
        self.remeasure();
    }

    pub(super) fn rewrap(&mut self, wrap: bool) {
        for body in self.bodies.values_mut() {
            body.scroll = Scroll::new(
                body.diff.lines.len(),
                wrap,
                body.scroll.top(body.diff.lines.len()),
            );
            body.guess = Guess::default();
        }
        self.remeasure();
    }

    /// Heights were measured with another text size or state.
    pub(in crate::inspector) fn remeasure(&self) {
        if let Some(list) = &self.list {
            list.remeasure();
        }
        for body in self.bodies.values() {
            if let Scroll::Wrapped(list) = &body.scroll {
                list.remeasure();
            }
        }
    }

    /// The list to draw. Most sections are about this tall.
    pub(super) fn drawn(&mut self, cx: &App) -> Option<ListState> {
        let list = self.list.clone()?;
        if !std::mem::replace(&mut self.bound, true) {
            // The list keeps the section with the focus built when it is out of
            // sight, so Tab goes on from there.
            for row in &mut self.rows {
                row.focus.get_or_insert_with(|| cx.focus_handle());
            }
            let handles = self.items.iter().map(|item| match item {
                Item::File(index) => self.focus(*index).cloned(),
                _ => None,
            });
            let top = list.logical_scroll_top();
            list.splice_focusable(0..self.items.len(), handles);
            list.scroll_to(top);
        }
        self.guess.fill(&list, px(160.));
        Some(list)
    }

    /// True once after the focus moved by keyboard, so its section can scroll
    /// into sight and the next one gets built for the next Tab.
    pub(super) fn focus_moved(&mut self, window: &Window, cx: &App) -> bool {
        let now = window.focused(cx);
        let moved = self.focused != now && window.last_input_was_keyboard();
        self.focused = now;
        moved
    }

    fn item(&self, index: usize) -> Option<usize> {
        self.items
            .iter()
            .position(|item| matches!(item, Item::File(file) if *file == index))
    }

    pub(super) fn reveal(&self, index: usize) {
        if let (Some(list), Some(item)) = (&self.list, self.item(index)) {
            list.scroll_to_reveal_item(item);
        }
    }

    pub(super) fn mount(
        &mut self,
        index: usize,
        file: &Arc<WorkspaceFileChange>,
        wrap: bool,
        cx: &App,
    ) -> &mut Body {
        if !self.bodies.contains_key(&index)
            && self.bodies.len() >= MOUNTED
            && let Some(far) = self
                .bodies
                .keys()
                .copied()
                .max_by_key(|i| i.abs_diff(index))
        {
            self.bodies.remove(&far);
        }
        self.bodies
            .entry(index)
            .or_insert_with(|| Body::new(file.clone(), wrap, 0, cx.focus_handle().tab_stop(true)))
    }

    fn remember_place(&mut self) {
        let Some(list) = self.list.take() else { return };
        let top = list.logical_scroll_top();
        self.place = None;
        if top.item_ix == 0 {
            return;
        }
        let items = self.items.get(top.item_ix..).unwrap_or_default();
        let next = items
            .iter()
            .enumerate()
            .find_map(|(past, item)| match item {
                Item::File(index) => Some((past, *index)),
                _ => None,
            });
        self.place = next.map(|(past, at)| Place {
            file: self.rows.get(at).map(|row| row.id.clone()),
            at,
            offset: if past == 0 {
                top.offset_in_item
            } else {
                px(0.)
            },
        });
    }

    /// The place in the new rows: the same file, else the next one that is
    /// still listed, else the one that now has its position.
    fn restore_place(&mut self, old: &[Row]) -> Option<(usize, Pixels)> {
        let place = self.place.take()?;
        let find = |id: &SharedString| self.rows.iter().position(|row| row.id == *id);
        if let Some(index) = place.file.as_ref().and_then(find) {
            return Some((index, place.offset));
        }
        let later = old.get(place.at..).unwrap_or_default();
        let index = later
            .iter()
            .find_map(|row| find(&row.id))
            .unwrap_or(place.at.min(self.rows.len().checked_sub(1)?));
        Some((index, px(0.)))
    }

    /// A parked panel keeps what the reader chose, never the diffs.
    pub(in crate::inspector) fn release(&mut self) {
        self.remember_place();
        self.items = Vec::new();
        self.rows = Vec::new();
        self.bodies = HashMap::new();
    }

    /// Take a new read. A file whose change is the same keeps its diff, scroll
    /// position and selection. The rest keep their fold and their row.
    pub(in crate::inspector) fn install(&mut self, old: &Listing, new: &mut Listing, wrap: bool) {
        let mut was_rows = std::mem::take(&mut self.rows);
        let before: HashMap<String, usize> = old
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| (file_id(file), index))
            .collect();
        let mut same = old.files.len() == new.files.len() && self.list.is_some();
        let mut bodies = HashMap::new();
        for (index, file) in new.files.iter_mut().enumerate() {
            let id = file_id(file);
            let was = before.get(&id).copied();
            self.rows.push(Row {
                id: id.into(),
                focus: was
                    .and_then(|was| was_rows.get_mut(was))
                    .and_then(|row| row.focus.take()),
            });
            let Some(was) = was else {
                same = false;
                continue;
            };
            let unchanged = old.files[was] == *file;
            if unchanged {
                *file = old.files[was].clone();
            }
            same &= unchanged && was == index;
            if let Some(body) = self.bodies.remove(&was) {
                let body = if unchanged {
                    body
                } else {
                    Body::new(
                        file.clone(),
                        wrap,
                        body.scroll.top(body.diff.lines.len()),
                        body.focus,
                    )
                };
                bodies.insert(index, body);
            }
        }
        self.bodies = bodies;
        self.count_folds();
        if same {
            return;
        }
        // The place names rows of the old list.
        let rows = std::mem::replace(&mut self.rows, was_rows);
        self.remember_place();
        let was_rows = std::mem::replace(&mut self.rows, rows);
        self.items.clear();
        if new.files.is_empty() {
            return;
        }
        self.items.push(Item::Summary);
        let mut layer = "";
        for (index, file) in new.files.iter().enumerate() {
            let heading = super::heading(&file.layer);
            if layer != heading {
                layer = heading;
                self.items.push(Item::Layer(heading));
            }
            self.items.push(Item::File(index));
        }
        let list = ListState::new(self.items.len(), ListAlignment::Top, px(80.));
        if let Some((at, offset_in_item)) = self.restore_place(&was_rows)
            && let Some(item_ix) = self.item(at)
        {
            list.scroll_to(ListOffset {
                item_ix,
                offset_in_item,
            });
        }
        self.bound = false;
        self.guess = Guess::default();
        self.list = Some(list);
    }

    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn driver_focused(&self, window: &gpui::Window) -> bool {
        self.bodies.values().any(|b| b.focus.is_focused(window))
    }

    /// Every listed change, and the changed lines of the diffs that are drawn.
    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn driver_state(
        &self,
        listing: &Listing,
    ) -> (serde_json::Value, serde_json::Value) {
        use super::patch::Tone;
        use serde_json::json;
        let files = || listing.files.iter().enumerate().take(32);
        let changes = files().map(|(_, file)| json!([file.path, file.additions, file.deletions]));
        let diffs = files().filter_map(|(index, file)| {
            let diff = &self.bodies.get(&index)?.diff;
            let lines = diff.lines.iter().enumerate().take(32);
            let lines = lines.filter_map(|(at, line)| {
                let sign = match line.tone {
                    Tone::Added => '+',
                    Tone::Removed => '-',
                    Tone::Context => return None,
                };
                line.number()?;
                let text = diff.text(at).chars().take(96).collect::<String>();
                Some(format!("{sign}{text}"))
            });
            Some(json!([file.path, lines.collect::<Vec<_>>()]))
        });
        (changes.collect(), diffs.collect())
    }
}
