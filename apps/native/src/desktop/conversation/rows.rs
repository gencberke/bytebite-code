//! The rows of a Turn at work. One Turn is one row of the transcript, and an
//! agent puts hundreds of calls into it. A row that was measured and is out of
//! sight keeps its height and is not built. A row in sight is a part, which is
//! built with every frame except the steps of a growing reply.
use super::*;
use gpui::{
    AvailableSpace, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Style,
};
use std::{cell::RefCell, ops::Range, rc::Rc};

/// Rows this close to the viewport are built, so a scroll meets no gap.
const NEAR: f32 = 240.;

/// Which rows of a Turn are built.
#[derive(Clone, Copy)]
pub(super) enum Seen {
    /// The Turn settled, and all of it is one part.
    Settled,
    All,
    Near {
        hold: bool,
    },
}

/// What decides the height of a row besides its own content.
#[derive(PartialEq)]
pub(super) struct Look {
    pub(super) width: f32,
    pub(super) scale: f32,
    pub(super) palette: Palette,
    pub(super) fonts: [SharedString; 2],
}

struct Measured {
    content: u64,
    height: Pixels,
    /// The last frame that laid the row out, and the last that built it.
    frame: u64,
    built: u64,
}

#[derive(Default)]
pub(super) struct Rows {
    look: Option<Look>,
    frame: u64,
    rows: HashMap<String, Measured>,
}

impl Rows {
    pub(super) fn begin(&mut self, look: Look) {
        let look = Some(look);
        if self.look != look {
            self.rows.clear();
            self.look = look;
        }
        let last = self.frame;
        self.rows.retain(|_, row| row.frame == last);
        self.frame += 1;
    }

    fn height(&mut self, id: &str, content: u64) -> Option<Pixels> {
        let frame = self.frame;
        let row = self.rows.get_mut(id).filter(|row| row.content == content)?;
        row.frame = frame;
        Some(row.height)
    }

    fn built_last(&self, id: &str) -> bool {
        self.rows
            .get(id)
            .is_some_and(|row| row.built + 1 >= self.frame)
    }

    fn built(&mut self, id: &str, content: u64, height: Pixels) {
        let frame = self.frame;
        let row = Measured {
            content,
            height,
            frame,
            built: frame,
        };
        self.rows.insert(id.to_owned(), row);
    }
}

/// Which items of a Turn a row draws.
#[derive(Clone, PartialEq)]
struct Spot {
    ended: Vec<(u32, WorkStatus)>,
    items: Range<usize>,
    pref: SessionViewPreferences,
    /// An item of an open run, whose header is a row of its own.
    member: bool,
}

impl Spot {
    fn heads(&self, items: &[HistoryItem]) -> bool {
        !self.member && work::headed(items)
    }
}

/// A row of a Turn at work, or a whole settled Turn. It keeps its last frame
/// while nothing but a reply grows, which draws itself. All else that changes a
/// transcript notifies its body, and then every part is drawn again.
#[derive(PartialEq)]
pub(super) struct Part {
    turn: usize,
    /// None for the whole Turn.
    row: Option<Spot>,
    width: f32,
    changes: u64,
}

type PartRegion = Entity<Region<Conversation, Part>>;

#[derive(Default)]
pub(super) struct Parts {
    frame: u64,
    limit: f32,
    width: f32,
    changes: u64,
    /// The parts of this frame that can stay as they are.
    still: usize,
    /// The last frame of the window drew the transcript, so what its parts
    /// know of that frame is true.
    drawn: bool,
    regions: HashMap<String, (u64, PartRegion)>,
    /// The rows that were parts when their Turn settled, by that Turn. They
    /// keep their names in it, and so what is open in them.
    settled: HashMap<String, (u64, HashMap<String, PartRegion>)>,
    watch: Option<gpui::Subscription>,
    #[cfg(test)]
    pub(super) states: HashMap<String, EntityId>,
}

impl Parts {
    pub(super) fn begin(&mut self, width: f32, limit: f32, list: &ListState) {
        // GPUI handles viewport resizes. A new cap can reflow the same
        // viewport, including the offscreen rows of a kept or archived tab.
        if self.frame > 0 && self.limit != limit && self.width != width {
            list.remeasure();
        }
        self.limit = limit;
        let last = self.frame;
        self.regions.retain(|_, (frame, _)| *frame == last);
        self.settled.retain(|_, (frame, _)| *frame == last);
        self.frame += 1;
        self.width = width;
        self.still = 0;
        self.drawn = true;
    }

    /// The view that a row of a settled Turn was while the Turn was at work.
    fn settled_row(&mut self, turn: &str, row: &str) -> Option<&PartRegion> {
        if let Some((_, region)) = self.regions.remove(row) {
            let (frame, rows) = self.settled.entry(turn.to_owned()).or_default();
            *frame = self.frame;
            rows.insert(row.to_owned(), region);
        }
        let (_, rows) = self.settled.get(turn)?;
        rows.get(row)
    }
}

/// Keeps the names of what is in a part the same as when its region draws it,
/// and with them the focus, the hover and a notice.
struct Placed {
    view: EntityId,
    element: AnyElement,
}

impl Element for Placed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::View(self.view))
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.element.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element.paint(window, cx);
    }
}

type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

pub(super) struct Row {
    pub(super) rows: Rc<RefCell<Rows>>,
    pub(super) id: String,
    /// Changes with everything that can change the height.
    pub(super) content: u64,
    /// Focus is in the transcript. A row that has it must not go away.
    pub(super) hold: bool,
    /// Draws the rows again when a height was wrong.
    pub(super) host: EntityId,
    pub(super) build: Option<Build>,
    pub(super) element: Option<AnyElement>,
}

impl Row {
    fn element(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        let content = self
            .build
            .take()
            .map_or_else(|| Empty.into_any_element(), |build| build(window, cx));
        column().w_full().child(content).into_any_element()
    }
}

impl Element for Row {
    type RequestLayoutState = ();
    type PrepaintState = ();

    // An id would move the state of the row while it changes sides.
    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let height = self.rows.borrow_mut().height(&self.id, self.content);
        if let Some(height) = height {
            let mut style = Style::default();
            style.size.width = relative(1.).into();
            style.size.height = height.into();
            style.flex_shrink = 0.;
            return (window.request_layout(style, None, cx), ());
        }
        let mut element = self.element(window, cx);
        let layout = element.request_layout(window, cx);
        self.element = Some(element);
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(element) = &mut self.element {
            element.prepaint(window, cx);
            self.rows
                .borrow_mut()
                .built(&self.id, self.content, bounds.size.height);
            return;
        }
        let near = window.content_mask().bounds.dilate(px(NEAR));
        let held = self.hold && self.rows.borrow().built_last(&self.id);
        if !held && !bounds.intersects(&near) {
            return;
        }
        let mut element = self.element(window, cx);
        let space = size(
            AvailableSpace::Definite(bounds.size.width),
            AvailableSpace::MinContent,
        );
        let height = element.layout_as_root(space, window, cx).height;
        element.prepaint_at(bounds.origin, window, cx);
        self.rows.borrow_mut().built(&self.id, self.content, height);
        if (height - bounds.size.height).abs() >= px(0.5) {
            let host = self.host;
            cx.defer(move |cx| cx.notify(host));
        }
        self.element = Some(element);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(element) = &mut self.element {
            element.paint(window, cx);
        }
    }
}

impl Conversation {
    /// Everything that changes more than a message itself comes by here.
    pub(super) fn watch_parts(&self, cx: &mut ViewCx) {
        let mut parts = self.conversation.parts.borrow_mut();
        if parts.watch.is_none() {
            parts.watch = Some(cx.observe(&self.body, |this, _, _| {
                this.conversation.parts.borrow_mut().changes += 1;
            }));
        }
    }

    /// Whether the transcript draws only what changed in it. A cached view
    /// that changed draws all that is in it, so this frame must not cache it.
    /// The next one that does draws everything once more, which pays only
    /// when something can be kept. Asked once for each frame of the window.
    pub(super) fn steps_alone(&self) -> bool {
        let drew = self.conversation.shown.borrow().take_drew();
        let mut parts = self.conversation.parts.borrow_mut();
        if !std::mem::take(&mut parts.drawn) {
            parts.changes += 1;
        }
        drew && parts.still > 0
    }

    /// Assistive tools and Find read every row, also out of sight. A selection
    /// ends with the row that an end of it is in, and copies what lies between
    /// from the rows that are there.
    pub(super) fn only_seen(&self, window: &mut Window, cx: &mut App) -> bool {
        !window.is_a11y_active()
            && self.find_hit(cx).is_none()
            && !gpui_base::TextSelection::has_selection(window, cx)
    }

    /// A part that cannot stay as it is is drawn with what is around it.
    fn part(
        &self,
        id: String,
        part: Part,
        still: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let mut parts = self.conversation.parts.borrow_mut();
        let frame = parts.frame;
        parts.still += usize::from(still);
        let (seen, region) = parts.regions.entry(id).or_insert_with(|| {
            let region = Region::fitted(cx, |this: &mut Self, part: &Part, window, cx| {
                this.draw_part(part, window, cx)
            });
            // What is open in a part notifies the view that it was opened in.
            cx.observe(&region, |this, region, cx| {
                if region.read(cx).is_inline.get() {
                    App::notify(cx, this.body.entity_id());
                }
            })
            .detach();
            (0, region)
        });
        // A list that scrolls itself builds its rows twice for one frame, and
        // the second time the region knows its place in neither.
        let again = std::mem::replace(seen, frame) == frame;
        if still && !again {
            let style = StyleRefinement::default().w_full();
            return Region::mount(region, part, style, window, cx);
        }
        region.read(cx).is_inline.set(true);
        let view = region.entity_id();
        drop(parts);
        // A row keeps state by the names around it when it is built, which is
        // before it is in them.
        let element = window.with_id(ElementId::View(view), |window| {
            self.draw_part(&part, window, cx)
        });
        Placed { view, element }.into_any_element()
    }

    fn draw_part(&self, part: &Part, window: &mut Window, cx: &mut ViewCx) -> AnyElement {
        match &part.row {
            None => self.turn(part.turn, part.width, window, cx),
            Some(spot) => self
                .built_row(part.turn, spot, window, cx)
                .unwrap_or_else(|| Empty.into_any_element()),
        }
    }

    fn new_part(&self, turn: usize, row: Option<Spot>) -> Part {
        let parts = self.conversation.parts.borrow();
        Part {
            turn,
            row,
            width: parts.width,
            changes: parts.changes,
        }
    }

    /// One Turn in the list. It is a part at any time, or the focus and the
    /// state in it would go when it settles.
    pub(super) fn turn_part(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let Some(turn) = self.history.as_ref().and_then(|h| h.turns.get(index)) else {
            return div().into_any_element();
        };
        let still = !turn.status.is_active()
            && !(index == 0 && self.edge_waits())
            && self.only_seen(window, cx)
            && self.conversation.shown.borrow_mut().keep_turn(&turn.id, cx);
        let id = format!("turn-{}-{}", self.key, turn.id);
        {
            // Also while the Turn stays as it is and draws no row.
            let mut parts = self.conversation.parts.borrow_mut();
            let now = parts.frame;
            if let Some((frame, _)) = parts.settled.get_mut(&turn.id) {
                *frame = now;
            }
        }
        self.part(id, self.new_part(index, None), still, window, cx)
    }

    /// A row of a Turn. Each line of an open run is a row too, so that one
    /// which changes leaves the others as they are.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn row(
        &self,
        h: &History,
        turn: usize,
        items: Range<usize>,
        pref: SessionViewPreferences,
        seen: Seen,
        jobs: &background::Jobs<'_>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let row = h.items.get(&h.turns.get(turn)?.id)?.get(items.clone())?;
        let start = items.start;
        let spot = |items, member: bool| Spot {
            ended: if member || jobs.is_empty() {
                Vec::new()
            } else {
                row.iter()
                    .filter_map(|item| {
                        let tasks = jobs.get(item.id.as_str())?;
                        Some((item.position, background::outcome(tasks)?))
                    })
                    .collect()
            },
            items,
            pref,
            member,
        };
        let line = self.line(h, turn, spot(items, false), seen, window, cx)?;
        if !work::headed(row) || !self.run_fold(row, pref).open {
            return Some(line);
        }
        let mut below = work::below(transcript(Palette::current(cx)));
        for (at, item) in row.iter().enumerate() {
            if work::member(item, pref) {
                if let Some(tasks) = jobs.get(item.id.as_str())
                    && background::standalone(item)
                {
                    for task in tasks {
                        below = below.child(self.background_row(task, window, cx));
                    }
                    continue;
                }
                let at = start + at;
                below =
                    below.children(self.line(h, turn, spot(at..at + 1, true), seen, window, cx));
            }
        }
        Some(
            column()
                .w_full()
                .child(line)
                .child(below)
                .into_any_element(),
        )
    }

    /// At work it is a part for the same reason as a Turn.
    fn line(
        &self,
        h: &History,
        turn: usize,
        spot: Spot,
        seen: Seen,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let row = h
            .items
            .get(&h.turns.get(turn)?.id)?
            .get(spot.items.clone())?;
        let first = row.first()?;
        let id = self.row_id(&spot, row)?;
        let hold = match seen {
            Seen::Settled => {
                return self.in_place(&first.turn_id, id, window, cx, |window, cx| {
                    self.built_row(turn, &spot, window, cx)
                });
            }
            Seen::All => None,
            Seen::Near { hold } => Some(hold),
        };
        if let Some(hold) = hold
            && let Some(row) = self.sparse_row(h, turn, spot.clone(), hold, cx)
        {
            return Some(row.into_any_element());
        }
        // What is open keeps its place in the window and needs no height.
        let kept = match first.kind {
            _ if spot.heads(row) => true,
            // The document of an open thought lives by the frames that name it.
            ItemKind::Reasoning => {
                first.text.complete && self.conversation.shown.borrow_mut().keep(&id, cx)
            }
            _ => spot.member,
        };
        let still = hold.is_some() && kept && row.iter().all(|item| item.completed);
        let part = self.new_part(turn, Some(spot));
        Some(window.with_id(self.turn_name(&first.turn_id), |window| {
            self.part(id, part, still, window, cx)
        }))
    }

    /// A row of a settled Turn under the name that it had while the Turn was at
    /// work, or an open page in it would close as the Turn ends.
    pub(super) fn in_place(
        &self,
        turn: &str,
        row: String,
        window: &mut Window,
        cx: &mut ViewCx,
        build: impl FnOnce(&mut Window, &mut ViewCx) -> Option<AnyElement>,
    ) -> Option<AnyElement> {
        let view = (self.conversation.parts.borrow_mut())
            .settled_row(turn, &row)
            .map(|region| {
                region.read(cx).is_inline.set(true);
                region.entity_id()
            });
        let Some(view) = view else {
            return build(window, cx);
        };
        let element = window.with_id(self.turn_name(turn), |window| {
            window.with_id(ElementId::View(view), |window| build(window, cx))
        })?;
        Some(Placed { view, element }.into_any_element())
    }

    /// What the rows of a Turn are in.
    pub(super) fn turn_name(&self, turn: &str) -> ElementId {
        format!("turn-{}-{turn}", self.key).into()
    }

    #[cfg(test)]
    pub(super) fn note_state(&self, id: &str, window: &mut Window, cx: &mut ViewCx) {
        let state = window.use_keyed_state(format!("state-{id}"), cx, |_, _| ());
        let mut parts = self.conversation.parts.borrow_mut();
        parts.states.insert(id.to_owned(), state.entity_id());
    }

    fn row_id(&self, spot: &Spot, items: &[HistoryItem]) -> Option<String> {
        let kind = if spot.heads(items) { "run" } else { "item" };
        Some(format!("{kind}-{}-{}", self.key, items.first()?.id))
    }

    /// Whether a call keeps nothing in the window that leaving it out would
    /// drop: an open page, a scroll position or a pending read.
    fn plain_call(&self, h: &History, item: &HistoryItem, pref: SessionViewPreferences) -> bool {
        let Some(work) = &item.work else {
            return false;
        };
        if !item.completed {
            return false;
        }
        // The same case as in `tool_line`: saved files are lines of their own.
        if item.kind == ItemKind::FileChange && work.status == WorkStatus::Succeeded {
            return h.changes(&item.id).is_some_and(|page| {
                !page.has_older
                    && !page.has_newer
                    && page.entries.iter().all(|file| {
                        let id = format!("patch-{}-{}-{}", self.key, item.id, file.id);
                        file.path.complete
                            && file.change.complete
                            && file.diff.complete
                            && !self.conversation.detail(&id, false).open
                    })
            });
        }
        let id = format!("item-{}-{}", self.key, item.id);
        let open = pref.command_output == ToolDetail::Open;
        !self.conversation.detail(&id, open).open
    }

    /// A row that is built only near the viewport, or `None` for one that has
    /// to be there.
    fn sparse_row(
        &self,
        h: &History,
        turn: usize,
        spot: Spot,
        hold: bool,
        cx: &ViewCx,
    ) -> Option<Row> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let pref = spot.pref;
        let rows = h
            .items
            .get(&h.turns.get(turn)?.id)?
            .get(spot.items.clone())?;
        let first = rows.first()?;
        let mut content = DefaultHasher::new();
        let id = self.row_id(&spot, rows)?;
        // A line in a run is narrower than one of its own.
        spot.member.hash(&mut content);
        if !spot.heads(rows) {
            match first.kind {
                _ if work::tool(first) => {
                    if !self.plain_call(h, first, pref) {
                        return None;
                    }
                }
                ItemKind::AssistantMessage => {
                    if !first.completed || !first.text.complete {
                        return None;
                    }
                    // A text that is still parsed has another height later.
                    let ready = self.conversation.shown.borrow_mut().keep(&id, cx);
                    ready.hash(&mut content);
                }
                ItemKind::Reasoning if pref.reasoning == ReasoningDetail::Hidden => return None,
                ItemKind::Reasoning | ItemKind::WebSearch | ItemKind::CommandExecution
                    if first.completed && !self.item_fold(&id, first, pref).open => {}
                _ => return None,
            }
        }
        for item in rows {
            item.id.hash(&mut content);
            item.completed.hash(&mut content);
            item.text.byte_length.hash(&mut content);
            h.item_sequence(&item.turn_id, &item.id).hash(&mut content);
        }
        let still = rows.iter().all(|item| item.completed);
        let (owner, name) = (cx.weak_entity(), id.clone());
        let build: Build = Box::new(move |window, cx| {
            owner
                .update(cx, |this, cx| {
                    let part = this.new_part(turn, Some(spot));
                    this.part(name, part, still, window, cx)
                })
                .unwrap_or_else(|_| Empty.into_any_element())
        });
        Some(Row {
            rows: self.conversation.rows.clone(),
            id,
            content: content.finish(),
            hold,
            host: self.body.entity_id(),
            build: Some(build),
            element: None,
        })
    }

    fn built_row(
        &self,
        turn: usize,
        spot: &Spot,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let pref = spot.pref;
        let h = self.history.as_ref()?;
        let turn = h.turns.get(turn)?;
        let items = h.items.get(&turn.id)?.get(spot.items.clone())?;
        let first = items.first()?;
        Some(if spot.heads(items) {
            self.run_heading(items, pref, &spot.ended, window, cx)
                .into_any_element()
        } else if work::tool(first) {
            let live = turn.status.is_active();
            self.tool_line(first, pref, live, window, cx)
                .into_any_element()
        } else {
            self.item(first, pref, window, cx)?
        })
    }
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    // A glob would also import GPUI's own test attribute.
    use super::{Look, Palette, Row, Rows};
    use gpui::{
        Context, Entity, FollowMode, IntoElement, ListAlignment, ListOffset, ListState,
        ParentElement, Render, Styled, TestAppContext, VisualTestContext, Window, div, list, px,
    };
    use std::{
        cell::RefCell,
        collections::{BTreeSet, HashMap},
        rc::Rc,
    };

    const ROWS: usize = 300;

    struct Work {
        list: ListState,
        rows: Rc<RefCell<Rows>>,
        built: Rc<RefCell<BTreeSet<usize>>>,
        /// Height and content of the rows that are not 20 pixels high.
        other: HashMap<usize, (f32, u64)>,
        hold: bool,
        width: f32,
    }

    impl Render for Work {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.built.borrow_mut().clear();
            self.rows.borrow_mut().begin(Look {
                width: self.width,
                scale: 1.,
                palette: Palette::from_preferences(&Default::default(), false),
                fonts: Default::default(),
            });
            let host = cx.entity_id();
            let (rows, built) = (self.rows.clone(), self.built.clone());
            let (other, hold) = (self.other.clone(), self.hold);
            let turn = move |_: usize, _: &mut Window, _: &mut gpui::App| {
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .children((0..ROWS).map(|index| {
                        let (height, content) = other.get(&index).copied().unwrap_or((20., 0));
                        let built = built.clone();
                        Row {
                            rows: rows.clone(),
                            id: format!("row-{index}"),
                            content,
                            hold,
                            host,
                            build: Some(Box::new(move |_, _| {
                                built.borrow_mut().insert(index);
                                div().w_full().h(px(height)).into_any_element()
                            })),
                            element: None,
                        }
                    }))
                    .into_any_element()
            };
            div()
                .w(px(400.))
                .h(px(500.))
                .child(list(self.list.clone(), turn).size_full())
        }
    }

    fn frame(
        view: &Entity<Work>,
        cx: &mut VisualTestContext,
        change: impl FnOnce(&mut Work),
    ) -> BTreeSet<usize> {
        view.update(cx, |view, cx| {
            change(view);
            cx.notify();
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| view.built.borrow().clone())
    }

    fn total(view: &Entity<Work>, cx: &mut VisualTestContext) -> f32 {
        view.read_with(cx, |view, _| {
            f32::from(view.list.bounds_for_item(0).unwrap().size.height)
        })
    }

    #[gpui::test]
    fn a_step_builds_only_the_rows_in_sight(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| {
            let list = ListState::new(1, ListAlignment::Top, px(680.));
            list.set_follow_mode(FollowMode::Tail);
            Work {
                list,
                rows: Default::default(),
                built: Default::default(),
                other: HashMap::new(),
                hold: false,
                width: 400.,
            }
        });
        cx.run_until_parked();
        // 500 pixels in sight and 240 near them, at the end that it follows.
        let end = frame(&view, cx, |_| {});
        assert!(end.contains(&(ROWS - 1)) && end.contains(&(ROWS - 25)));
        assert!(end.len() < 50, "{} rows", end.len());
        assert_eq!(total(&view, cx), 6000.);

        // A row out of sight that changed is measured again.
        let grown = frame(&view, cx, |view| {
            view.other.insert(3, (80., 1));
        });
        assert!(grown.contains(&3) && grown.len() < 50);
        assert_eq!(total(&view, cx), 6060.);

        // The frame after a jump already has the rows there.
        let top = frame(&view, cx, |view| {
            view.list.set_follow_mode(FollowMode::Normal);
            view.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            });
        });
        assert!((0..22).all(|row| top.contains(&row)), "{top:?}");
        assert!(top.len() < 50);

        // A row that may have the focus stays while it is out of sight.
        let held = frame(&view, cx, |view| {
            view.hold = true;
            view.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(3000.),
            });
        });
        assert!(held.contains(&0) && held.contains(&150));

        // Another width can wrap every row anew.
        let all = frame(&view, cx, |view| view.width = 300.);
        assert_eq!(all.len(), ROWS);
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod selected {
    use super::super::super::test_window::{Shown, on_a_window};
    use core::prelude::v1::test;
    use gpui::{
        Focusable as _, FollowMode, ListOffset, Modifiers, MouseButton, MouseDownEvent,
        MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, point, px,
    };
    use gpui_base::TextSelection;
    use serde_json::json;

    fn send(shown: &mut Shown, event: PlatformInput) {
        shown
            .window
            .update(&mut shown.cx, |_, window, cx| {
                window.dispatch_event(event, cx);
            })
            .unwrap();
        shown.cx.run_until_parked();
    }

    fn point_at(shown: &mut Shown, position: Point<Pixels>, pressed: bool) {
        let event = MouseMoveEvent {
            position,
            pressed_button: pressed.then_some(MouseButton::Left),
            modifiers: Modifiers::default(),
        };
        send(shown, PlatformInput::MouseMove(event));
    }

    fn selected(shown: &mut Shown) -> String {
        let window = shown.window;
        window
            .update(&mut shown.cx, |_, window, cx| {
                TextSelection::selected_text(window, cx)
            })
            .unwrap()
    }

    /// Drags over the text that is in sight.
    pub(super) fn select(shown: &mut Shown) {
        let mut text = Vec::new();
        for x in [500., 600., 700.] {
            for y in (80..600).step_by(6) {
                let at = point(px(x), px(y as f32));
                point_at(shown, at, false);
                let hit = shown
                    .window
                    .update(&mut shown.cx, |_, window, cx| {
                        TextSelection::is_selectable_at(at, window, cx)
                    })
                    .unwrap();
                if hit {
                    text.push(at);
                }
            }
            if text.len() > 5 {
                break;
            }
            text.clear();
        }
        let (from, to) = (text[1], text[text.len() - 1]);
        let (button, modifiers, click_count) = (MouseButton::Left, Modifiers::default(), 1);
        point_at(shown, from, false);
        send(
            shown,
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position: from,
                modifiers,
                click_count,
                first_mouse: false,
            }),
        );
        point_at(shown, to, true);
        send(
            shown,
            PlatformInput::MouseUp(MouseUpEvent {
                button,
                position: to,
                modifiers,
                click_count,
            }),
        );
    }

    #[test]
    fn a_selection_outlives_the_sight_of_its_rows() {
        let name =
            "desktop::conversation::rows::selected::a_selection_outlives_the_sight_of_its_rows";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            for index in 0..80 {
                let text = format!("Settled words of reply {index} in the same Turn.");
                shown.apply(json!({"kind":"itemChanged","sessionId":"one","item":{
                    "id":format!("said-{index}"),"sessionId":"one","turnId":"turn",
                    "position":index + 2,"kind":"assistantMessage","completed":true,
                    "createdAtMs":1,"text":{
                        "preview":text,"complete":true,"byteLength":text.len().to_string(),
                        "textRef":{"id":format!("text-{index}"),"revision":"1"}
                    }
                }}));
            }
            shown.act(|this, _, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    tab.list.set_follow_mode(FollowMode::Normal);
                    tab.list.scroll_to(ListOffset {
                        item_ix: 0,
                        offset_in_item: px(0.),
                    });
                    cx.notify();
                });
            });
            select(shown);
            shown.settle();
            let before = selected(shown);
            assert!(before.matches("Turn.").count() > 1, "{before:?}");

            // The reader goes on in the composer, at the end of the Turn.
            shown.act(|this, window, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    tab.input.focus_handle(cx).focus(window, cx);
                    tab.list.set_follow_mode(FollowMode::Tail);
                    cx.notify();
                });
            });
            shown.settle();
            assert_eq!(selected(shown), before);
        });
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
pub(super) mod parts {
    use super::super::super::test_window::{Shown, on_a_window};
    use bytebite_code_contracts::EngineEvent;
    use core::prelude::v1::test;
    use gpui::{App, MouseMoveEvent, PlatformInput, point, px};
    use serde_json::{Value, json};
    use std::time::Duration;

    fn text(text: &str, id: &str, revision: usize) -> Value {
        json!({
            "preview":text,"complete":true,"byteLength":text.len().to_string(),
            "textRef":{"id":id,"revision":revision.to_string()}
        })
    }

    fn item(turn: &str, position: usize, words: &str, revision: usize, done: bool) -> Value {
        let id = format!("{turn}-{position}");
        json!({
            "id":id,"sessionId":"one","turnId":turn,"position":position,
            "kind":"assistantMessage","completed":done,"createdAtMs":1,
            "text":text(words, &format!("text-{id}"), revision)
        })
    }

    fn change(shown: &mut Shown, item: Value) {
        shown.event(json!({"kind":"itemChanged","sessionId":"one","item":item}));
    }

    fn turn(shown: &mut Shown, id: &str, position: usize, last: Option<Value>) {
        let field = text("test", "field", 1);
        shown.event(json!({"kind":"turnChanged","sessionId":"one","turn":{
            "id":id,"sessionId":"one","position":position,"origin":"user",
            "status":if last.is_some() { "completed" } else { "working" },
            "startedAtMs":4e12,"settledAtMs":last.as_ref().map(|_| 4e12),
            "finalAssistantMessage":last,"modelProvider":field,"modelId":field,
            "runtimeMode":field,"itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":true,"hasUnfinishedMessageContent":true
        }}));
    }

    /// The reply that grows.
    struct Reply {
        words: String,
        revision: usize,
    }

    impl Reply {
        fn more(&mut self) -> Value {
            self.words.push_str(" and more");
            self.revision += 1;
            json!({
                "kind":"contentAppended","sessionId":"one","itemId":"next-9","field":"text",
                "previousRevision":(self.revision - 1).to_string(),
                "value":text(&self.words, "text-next-9", self.revision),
                "fragment":" and more","trimStartBytes":0,"outputDroppedBytes":null
            })
        }

        fn steps(&mut self, shown: &mut Shown, count: usize) {
            for _ in 0..count {
                shown.apply(self.more());
                shown.cx.advance_clock(Duration::from_millis(80));
                shown.cx.run_until_parked();
            }
        }
    }

    fn point_at(shown: &mut Shown, x: f32, y: f32) {
        let event = MouseMoveEvent {
            position: point(px(x), px(y)),
            ..Default::default()
        };
        shown
            .window
            .update(&mut shown.cx, |_, window, cx| {
                window.dispatch_event(PlatformInput::MouseMove(event), cx)
            })
            .unwrap();
        shown.cx.run_until_parked();
    }

    /// How often the transcript was drawn, and its parts together.
    pub(in crate::desktop::conversation) fn drawn(shown: &mut Shown) -> (u64, u64) {
        shown.read(|this, cx| {
            let tab = this.tabs[&this.state(cx).active].read(cx);
            let parts = tab.conversation.parts.borrow();
            let parts = parts.regions.values().map(|(_, r)| r.read(cx).renders);
            (tab.body.read(cx).renders, parts.sum())
        })
    }

    fn matches_a_full_frame(shown: &mut Shown, what: &str) {
        let window = shown.window.into();
        let kept = shown.cx.capture_screenshot(window).unwrap();
        shown
            .window
            .update(&mut shown.cx, |_, window, _| window.refresh())
            .unwrap();
        shown.cx.run_until_parked();
        let full = shown.cx.capture_screenshot(window).unwrap();
        let wrong = kept.pixels().zip(full.pixels()).filter(|(a, b)| a != b);
        assert_eq!(wrong.count(), 0, "{what}: pixels out of date");
    }

    #[test]
    fn what_is_open_in_a_row_outlives_the_end_of_its_turn() {
        let name = "desktop::conversation::rows::parts::what_is_open_in_a_row_outlives_the_end_of_its_turn";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            let last = item("turn", 5, "The reply.", 1, true);
            change(shown, item("turn", 3, "A step.", 1, true));
            change(shown, last.clone());
            // The state that each row finds in the next frames that draw it.
            let states = |shown: &mut Shown| {
                shown.act(|this, _, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    tab.conversation.parts.borrow_mut().states.clear();
                    let body = tab.body.entity_id();
                    App::notify(cx, body);
                });
                shown.settle();
                shown.read(|this, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    let parts = tab.conversation.parts.borrow();
                    [3, 5].map(|at| parts.states[&format!("item-{}-turn-{at}", tab.key)])
                })
            };
            shown.act(|this, _, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, _| {
                    let fold = super::super::disclosure(tab.key, "turn");
                    tab.expanded.insert(fold);
                });
            });
            let before = states(shown);
            turn(shown, "turn", 1, Some(last));
            for _ in 0..4 {
                assert_eq!(states(shown), before);
            }
        });
    }

    #[test]
    fn what_changes_in_a_settled_turn_is_shown_beside_a_selection() {
        let name = "desktop::conversation::rows::parts::what_changes_in_a_settled_turn_is_shown_beside_a_selection";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            let first = item("turn", 5, "The reply.", 1, true);
            turn(shown, "turn", 1, Some(first));
            let line = "Settled words of a reply, in a Turn that is over.\n\n";
            let last = item("old", 5, &line.repeat(12), 1, true);
            turn(shown, "old", 2, Some(last.clone()));
            change(shown, last);
            // The state in the reply belongs to the part that draws the Turn.
            for _ in 0..4 {
                shown.settle();
            }
            super::selected::select(shown);
            shown.settle();
            let state = shown.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                let parts = tab.conversation.parts.borrow();
                assert_eq!(parts.still, 0, "a selection needs every row");
                parts.states[&format!("item-{}-old-5", tab.key)]
            });
            let before = drawn(shown).0;
            shown.act(|_, _, cx| App::notify(cx, state));
            shown.settle();
            assert!(drawn(shown).0 > before, "the change is not in the window");
        });
    }

    #[test]
    fn the_first_frame_back_shows_the_reply_that_grew_out_of_sight() {
        let name = "desktop::conversation::rows::parts::the_first_frame_back_shows_the_reply_that_grew_out_of_sight";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            let last = item("turn", 5, &"Earlier conversation.\n\n".repeat(70), 1, true);
            change(shown, last.clone());
            turn(shown, "turn", 1, Some(last));
            turn(shown, "next", 2, None);
            let words = "Reading the reply as it arrives.\n\n".repeat(70);
            change(shown, item("next", 9, &words, 1, false));
            let (list, body) = shown.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                (tab.list.clone(), tab.body.entity_id())
            });
            let at_end = |list: &gpui::ListState| {
                assert_eq!(list.logical_scroll_top().item_ix, 1);
                let reply = list.bounds_for_item(1).expect("the reply has a layout");
                assert_eq!(reply.bottom(), list.viewport_bounds().bottom());
                reply.size.height
            };
            let before = at_end(&list);
            // Leave the reply behind for several frames. While reading, it
            // grows past the limit for parsing a new document synchronously.
            for y in [0., 100., 200.] {
                list.scroll_to(gpui::ListOffset {
                    item_ix: 0,
                    offset_in_item: px(y),
                });
                shown.act(|_, _, cx| App::notify(cx, body));
            }
            let more = " More text.".repeat(300);
            let reply = words + &more;
            shown.event(json!({
                "kind":"contentAppended","sessionId":"one","itemId":"next-9","field":"text",
                "previousRevision":"1","value":text(&reply, "text-next-9", 2),
                "fragment":more,"trimStartBytes":0,"outputDroppedBytes":null
            }));
            assert_eq!(list.logical_scroll_top().item_ix, 0);
            assert_eq!(list.logical_scroll_top().offset_in_item, px(200.));

            list.scroll_to_end();
            gpui::AnyWindowHandle::from(shown.window)
                .update(&mut shown.cx, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    assert!(at_end(&list) >= before, "no flash of the previous Turn");
                })
                .unwrap();
            shown.settle();
            assert!(at_end(&list) > before, "the unseen text is included");
            matches_a_full_frame(shown, "back at the live reply");
        });
    }

    #[test]
    fn a_growing_reply_leaves_the_finished_parts_as_they_are() {
        let name = "desktop::conversation::rows::parts::a_growing_reply_leaves_the_finished_parts_as_they_are";
        on_a_window(name, |shown| {
            shown.event(json!({"kind":"settingChanged","setting":{
                "key":"appearance","value":{"motion":"reduced","mode":"light"}
            }}));
            shown.work(4_000_000_000_000);
            let last = item(
                "turn",
                5,
                "The **end** of a Turn.\n\n```\ncode\n```",
                1,
                true,
            );
            change(shown, last.clone());
            turn(shown, "turn", 1, Some(last));
            turn(shown, "next", 2, None);
            for position in 2..5 {
                let words = format!("Step {position} with `code`.\n\n- one\n- two");
                change(shown, item("next", position, &words, 1, true));
            }
            // A finished call that the reader left open.
            change(
                shown,
                json!({
                    "id":"call","sessionId":"one","turnId":"next","position":6,
                    "kind":"commandExecution","completed":true,"createdAtMs":1,
                    "text":text("", "words", 1),
                    "work":{
                        "title":text("cargo test", "title", 1),"output":text("one\ntwo\n", "output", 1),
                        "status":"succeeded","outputDroppedBytes":0,"changeCount":0
                    }
                }),
            );
            shown.act(|this, _, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    let id = format!("item-{}-call", tab.key);
                    tab.conversation.details.insert(id, true);
                    tab.conversation.runs.set("next", 6..=6, Some(true));
                    cx.notify();
                });
            });
            change(shown, item("next", 9, "A reply", 1, false));
            let (words, revision) = ("A reply".to_owned(), 1);
            let mut reply = Reply { words, revision };
            // The caret stands still after a while.
            for _ in 0..25 {
                shown.settle();
            }
            // Two frames after a change every part knows its place.
            reply.steps(shown, 3);
            let before = drawn(shown);
            let moved: Vec<_> = (0..20)
                .map(|_| {
                    let before = drawn(shown).1;
                    reply.steps(shown, 1);
                    drawn(shown).1 - before
                })
                .collect();
            assert_eq!(drawn(shown).0 - before.0, 20);
            // The six finished parts move together when the reply takes a new
            // line, which these words do twice, and rest in the other steps.
            assert!(moved.iter().all(|n| [0, 6].contains(n)), "{moved:?}");
            assert_eq!(moved.iter().sum::<u64>(), 12, "{moved:?}");
            let still = shown.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                tab.conversation.parts.borrow().still
            });
            assert_eq!(still, 6);
            matches_a_full_frame(shown, "steps");

            // The window draws other things and replays the transcript, whose
            // parts then have another place in the frame.
            reply.steps(shown, 3);
            for (x, y) in [(60., 92.), (60., 732.), (14., 782.)] {
                point_at(shown, x, y);
            }
            reply.steps(shown, 1);
            matches_a_full_frame(shown, "a step after other frames");

            reply.steps(shown, 3);
            for y in (80..600).step_by(40) {
                point_at(shown, 700., y as f32);
                reply.steps(shown, 1);
            }
            matches_a_full_frame(shown, "hover");

            // A row that changes in the same frame as the reply is not missed.
            reply.steps(shown, 3);
            let longer = item("next", 3, "Another\n\ntext\n\nhere.", 2, true);
            let (window, desktop) = (shown.window, shown.desktop.clone());
            window
                .update(&mut shown.cx, |_, window, cx| {
                    desktop.update(cx, |this, cx| {
                        let tab = this.tabs[&this.state(cx).active].read(cx);
                        let read = tab.history.as_ref().unwrap().control.sequence;
                        let first = this.model.read(cx).snapshot.sequence.max(read) + 1;
                        let change = json!({"kind":"itemChanged","sessionId":"one","item":longer});
                        let update = serde_json::from_value(change).unwrap();
                        let sequence = first;
                        this.apply(vec![EngineEvent { sequence, update }], window, cx);
                        // A step comes before the frame that shows the change.
                        let active = this.state(cx).active;
                        this.tabs[&active].update(cx, |tab, cx| {
                            let id = format!("item-{}-next-9", tab.key);
                            let document = tab.document(&id, "next", "", cx);
                            document.update(cx, |document, cx| document.returned(cx));
                        });
                    })
                })
                .unwrap();
            shown.cx.run_until_parked();
            matches_a_full_frame(shown, "changed row");
            reply.steps(shown, 3);
            shown.event(json!({"kind":"settingChanged","setting":{
                "key":"appearance","value":{"motion":"reduced","mode":"dark"}
            }}));
            reply.steps(shown, 1);
            matches_a_full_frame(shown, "appearance");
            reply.steps(shown, 3);
            shown.act(|this, window, cx| this.toggle_split(window, cx));
            reply.steps(shown, 3);
            matches_a_full_frame(shown, "narrow");
            shown.act(|this, window, cx| this.toggle_split(window, cx));
            reply.steps(shown, 3);
            shown.act(|this, _, cx| {
                let body = this.tabs[&this.state(cx).active].read(cx).body.entity_id();
                App::notify(cx, body);
            });
            reply.steps(shown, 3);
            matches_a_full_frame(shown, "wide");
        });
    }
}
