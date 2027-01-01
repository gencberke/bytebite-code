//! The rows of a Turn at work. One Turn is one row of the transcript, and an
//! agent puts hundreds of calls into it. A row that was measured and is out of
//! sight keeps its height and is not built. Rows in sight are built with every
//! frame, so they follow hover, selection, folds and the theme as before.
use super::*;
use gpui::{
    AvailableSpace, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Style,
};
use std::{cell::RefCell, rc::Rc};

/// Rows this close to the viewport are built, so a scroll meets no gap.
const NEAR: f32 = 240.;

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
    /// Whether a call keeps nothing in the window that leaving it out would
    /// drop: an open page, a scroll position or a pending read.
    fn plain_call(&self, h: &History, item: &HistoryItem, pref: SessionViewPreferences) -> bool {
        let Some(work) = &item.work else {
            return false;
        };
        if !item.completed {
            return false;
        }
        // The same case as in `tool_line`: a single saved file has no call line.
        if item.kind == ItemKind::FileChange
            && work.status == WorkStatus::Succeeded
            && work.change_count <= 1
        {
            return work.change_count == 0
                || h.changes(&item.id).is_some_and(|page| {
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
    /// to be there. `items` names its items in the Turn.
    pub(super) fn sparse_row(
        &self,
        h: &History,
        turn: usize,
        items: std::ops::Range<usize>,
        pref: SessionViewPreferences,
        hold: bool,
        cx: &ViewCx,
    ) -> Option<Row> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let rows = h.items.get(&h.turns.get(turn)?.id)?.get(items.clone())?;
        let first = rows.first()?;
        let mut content = DefaultHasher::new();
        let id = if work::tool(first) {
            let id = format!("run-{}-{}", self.key, first.id);
            let open = self
                .conversation
                .detail(&id, pref.tool_calls == ToolDetail::Open)
                .open;
            if open && !rows.iter().all(|item| self.plain_call(h, item, pref)) {
                return None;
            }
            open.hash(&mut content);
            id
        } else {
            let id = format!("item-{}-{}", self.key, first.id);
            match first.kind {
                ItemKind::FileChange if first.work.is_some() => {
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
            id
        };
        for item in rows {
            item.id.hash(&mut content);
            item.completed.hash(&mut content);
            item.text.byte_length.hash(&mut content);
            h.item_sequence(&item.turn_id, &item.id).hash(&mut content);
        }
        let owner = cx.weak_entity();
        let build: Build = Box::new(move |window, cx| {
            owner
                .update(cx, |this, cx| this.built_row(turn, items, pref, window, cx))
                .ok()
                .flatten()
                .unwrap_or_else(|| Empty.into_any_element())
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
        items: std::ops::Range<usize>,
        pref: SessionViewPreferences,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let h = self.history.as_ref()?;
        let turn = h.turns.get(turn)?;
        let items = h.items.get(&turn.id)?.get(items)?;
        let first = items.first()?;
        Some(if work::tool(first) {
            self.tool_run(items, pref, window, cx).into_any_element()
        } else if first.kind == ItemKind::FileChange {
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
