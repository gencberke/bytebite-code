//! One adjacent read per tab. Both edges and nested pages share the same scroll
//! anchor and stale-result policy. Only retry the exact boundary requested.
use super::*;
use crate::history::{Boundary, Edge, OlderItems, PageError, TurnPage};

/// Paging can move the heading to another Turn, add a day divider or
/// change a wrapping notice. Anchor the message, not the top of the Turn.
#[derive(Default)]
pub(in crate::desktop) struct PageAnchor {
    // Absolute Turn position and distance to its first message.
    measured: std::cell::Cell<Option<(u32, Pixels)>>,
    pending: std::cell::Cell<Option<(u32, Pixels)>>,
    // Desired message offset relative to the viewport in this frame.
    target: std::cell::Cell<Option<(u32, Pixels)>>,
}

impl PageAnchor {
    pub(in crate::desktop) fn preserve(&self, list: &ListState, history: &History, shift: i64) {
        let index = list.logical_scroll_top().item_ix;
        let removed = shift.max(0) as usize;
        let added = (-shift).max(0) as usize;
        if index > removed && removed < list.item_count() {
            // The former or future first Turn is above the viewport. GPUI
            // reuses measured heights there. Crossing its old heading on a
            // later wheel step would move the text by the heading's height.
            list.remeasure_items(removed..removed + 1);
            return;
        }
        if list.is_following_tail() {
            return;
        }
        // Only the old or new first Turn can gain or lose its heading.
        // A second event in this batch may leave the same correction pending.
        if index == removed
            && let Some(turn) = history.turns.get(added)
        {
            let inset = self
                .measured
                .get()
                .filter(|(at, _)| *at == turn.position)
                .map_or(px(0.), |(_, height)| height);
            self.pending.set(Some((turn.position, inset)));
        }
    }

    pub(super) fn begin(&self, list: &ListState, history: &History) {
        self.target.set(None);
        if let Some((position, inset)) = self.pending.take()
            && !list.is_following_tail()
        {
            let top = list.logical_scroll_top();
            if history
                .turns
                .get(top.item_ix)
                .is_some_and(|turn| turn.position == position)
            {
                self.target
                    .set(Some((position, inset - top.offset_in_item)));
            }
        }
    }

    pub(super) fn watch(
        self: &std::rc::Rc<Self>,
        body: Div,
        index: usize,
        position: u32,
        first: usize,
    ) -> Div {
        if index != 0
            && first == 0
            && self.target.get().is_none_or(|(at, _)| at != position)
            && self.measured.get().is_none_or(|(at, _)| at != position)
        {
            return body;
        }
        let anchor = self.clone();
        body.on_children_prepainted(move |bounds, window, _| {
            let Some(message) = bounds.get(first) else {
                return;
            };
            let mut viewport = window.content_mask().bounds;
            let top = bounds[0].top() - if index == 0 { TURN_TOP } else { px(0.) };
            let inset = message.top() - top;
            if top <= viewport.top() {
                anchor.measured.set(Some((position, inset)));
            }
            if let Some((at, target)) = anchor.target.get()
                && at == position
            {
                anchor.target.set(None);
                // GPUI relays this to the list before paint. The offset still
                // includes any wheel movement since the read was requested.
                let requested = message.top() - target;
                if requested != viewport.top() {
                    viewport.origin.y = requested;
                    window.request_autoscroll(viewport);
                }
            }
        })
    }
}

pub(super) enum NewerFailure {
    Latest(String),
    Adjacent(Boundary, String),
}

impl NewerFailure {
    pub(super) fn message(&self) -> &str {
        match self {
            Self::Latest(error) | Self::Adjacent(_, error) => error,
        }
    }
}

enum Page {
    Earlier(TurnPage),
    Later(TurnPage),
    Items(OlderItems),
}

#[derive(Clone)]
enum Target {
    Earlier { automatic: bool },
    Later,
    Items(String),
}

#[derive(Clone)]
struct Adjacent {
    target: Target,
    cursor: Boundary,
}

impl Adjacent {
    fn current(&self, history: &History) -> bool {
        match &self.target {
            Target::Earlier { .. } => history.before.as_ref() == Some(&self.cursor),
            Target::Later => history.newer_boundary().as_ref() == Some(&self.cursor),
            Target::Items(turn) => history.item_before.get(turn) == Some(&self.cursor),
        }
    }
}

impl Conversation {
    /// The place above the first loaded message. It keeps its height, so the
    /// text below stays where it is while a read runs.
    pub(super) fn older_edge(&self, p: Palette, cx: &ViewCx) -> Div {
        let line = row()
            .relative()
            .h(px(28.))
            .gap(px(8.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(faint(p));
        if self.paging == Some(Edge::Earlier) {
            return line
                .child(mark("clock", 14., faint(p)))
                .child("Loading older messages…");
        }
        if let Some(error) = &self.conversation.older_failed {
            let retry = button(
                format!("earlier-{}", self.key),
                "Retry",
                p,
                cx,
                |this, w, cx| this.retry_older(w, cx),
            );
            return line
                .child(div().min_w_0().truncate().child(error.clone()))
                .child(notices::sized(retry, 24., p));
        }
        if self.conversation.older_asks {
            let ask = button(
                format!("earlier-{}", self.key),
                "Load earlier messages",
                p,
                cx,
                |this, w, cx| this.older(w, cx),
            );
            return line.child(notices::sized(ask, 24., p));
        }
        // Scrolling reads the next messages. Where nothing scrolls, seeing the
        // edge does.
        let weak = cx.weak_entity();
        line.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    if !window.is_visible()
                        || bounds.intersect(&window.content_mask().bounds).is_empty()
                    {
                        return;
                    }
                    window.defer(cx, move |window, cx| {
                        let _ = weak.update(cx, |this, cx| this.older_alone(window, cx));
                    });
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
    }

    /// Whether the edge may read by itself. The Turn with it is drawn with
    /// every frame then, as only its drawing can tell. The list draws its rows
    /// while it holds its own state, so this cannot ask it anything.
    pub(super) fn edge_waits(&self) -> bool {
        self.history.as_ref().is_some_and(|h| h.before.is_some())
            && self.paging.is_none()
            && !self.conversation.older_asks
            && self.conversation.older_failed.is_none()
    }

    fn older_alone(&mut self, window: &Window, cx: &mut ViewCx) {
        let turns = self.history.as_ref().map_or(0, |h| h.turns.len());
        // Until the long texts are parsed, a full transcript looks short.
        if !self.edge_waits()
            || self.list.max_offset_for_scrollbar().y > px(0.)
            || !(0..turns).all(|index| self.measured(index, cx))
        {
            return;
        }
        self.older_turns(true, window, cx);
    }

    /// Only a moving reader close to the top prefetches the previous page.
    /// One active Turn can itself be many screens tall.
    pub(super) fn near_older_edge(&mut self, window: &Window, cx: &mut ViewCx) {
        if !self.edge_waits() || self.list.is_following_tail() {
            return;
        }
        let distance = -self.list.scroll_px_offset_for_scrollbar().y;
        if distance <= self.prefetch_distance() {
            self.older_turns(true, window, cx);
        }
    }

    fn prefetch_distance(&self) -> Pixels {
        (self.list.viewport_bounds().size.height * 0.4).min(px(240.))
    }

    pub(super) fn near_newer_edge(&mut self, window: &Window, cx: &mut ViewCx) {
        if self.paging.is_some()
            || self.opening.is_some()
            || self.loading.behind
            || self.conversation.newer_failed.is_some()
            || !self.history.as_ref().is_some_and(|h| h.has_newer)
        {
            return;
        }
        let left =
            self.list.max_offset_for_scrollbar().y + self.list.scroll_px_offset_for_scrollbar().y;
        if left <= self.prefetch_distance()
            && let Some(cursor) = self.history.as_ref().and_then(History::newer_boundary)
        {
            if let Some((boundary, position)) = &self.conversation.newer_blocked
                && *boundary == cursor
                && self.reader_anchor().is_some_and(|(at, _)| at == *position)
            {
                return;
            }
            self.conversation.newer_blocked = None;
            self.read_page(
                Adjacent {
                    target: Target::Later,
                    cursor,
                },
                true,
                window,
                cx,
            );
        }
    }

    pub(super) fn retry_newer(&mut self, window: &Window, cx: &mut ViewCx) {
        if self.paging.is_some() || self.opening.is_some() {
            return;
        }
        if let Some(NewerFailure::Adjacent(cursor, _)) = &self.conversation.newer_failed {
            let cursor = cursor.clone();
            self.conversation.newer_failed = None;
            self.read_page(
                Adjacent {
                    target: Target::Later,
                    cursor,
                },
                true,
                window,
                cx,
            );
            self.changed(cx);
        }
    }

    pub(super) fn retry_older(&mut self, window: &Window, cx: &mut ViewCx) {
        self.conversation.older_failed = None;
        self.older(window, cx);
    }

    pub(super) fn older(&mut self, window: &Window, cx: &mut ViewCx) {
        if self.conversation.older_failed.is_some() {
            return;
        }
        self.conversation.older_asks = false;
        self.older_turns(false, window, cx);
    }

    fn older_turns(&mut self, automatic: bool, window: &Window, cx: &mut ViewCx) {
        let Some(cursor) = self.history.as_ref().and_then(|h| h.before.clone()) else {
            return;
        };
        let request = Adjacent {
            target: Target::Earlier { automatic },
            cursor,
        };
        self.read_page(request, true, window, cx);
    }

    pub(super) fn older_items(
        &mut self,
        turn: String,
        cursor: Boundary,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        let request = Adjacent {
            target: Target::Items(turn),
            cursor,
        };
        self.read_page(request, true, window, cx);
    }

    fn read_page(&mut self, request: Adjacent, retry: bool, window: &Window, cx: &mut ViewCx) {
        if self.paging.is_some()
            || self.opening.is_some()
            || !self.history.as_ref().is_some_and(|h| request.current(h))
        {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let generation = self.generation;
        let engine = self.workspace.clone();
        let edge = match request.target {
            Target::Later => Edge::Later,
            _ => Edge::Earlier,
        };
        if edge == Edge::Later {
            self.loading.forward = self.history.as_ref().map(History::forward);
        }
        self.paging = Some(edge);
        let worker = request.clone();
        let read = tokio::task::spawn_blocking(move || match worker.target {
            Target::Items(turn) => {
                History::older_items(&engine, &session, &turn, worker.cursor).map(Page::Items)
            }
            Target::Earlier { .. } => {
                History::adjacent(&engine, &session, worker.cursor, edge).map(Page::Earlier)
            }
            Target::Later => {
                History::adjacent(&engine, &session, worker.cursor, edge).map(Page::Later)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = read.await.map_err(|e| e.to_string()).and_then(|x| x);
            let _ = this.update_in(cx, |this, w, cx| {
                if this.generation == generation {
                    this.page_read(request, result, retry, w, cx);
                }
            });
        })
        .detach();
        if edge == Edge::Earlier {
            // Only the line above the first row shows that a read runs.
            App::notify(cx, self.body.entity_id());
        }
    }

    fn page_read(
        &mut self,
        request: Adjacent,
        result: Result<Page, String>,
        retry: bool,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        self.paging = None;
        let forward = self.loading.forward.take();
        if !self.history.as_ref().is_some_and(|h| request.current(h)) {
            self.changed(cx);
            return;
        }
        let mut only_earlier = false;
        let error = match result {
            Ok(page) => {
                // Measure protection when the page arrives. A reversal during
                // the read must not evict what has since come into view.
                let visible = self
                    .list
                    .visible_range()
                    .unwrap_or(0..self.list.item_count());
                let automatic = matches!(request.target, Target::Earlier { automatic: true });
                let mut error = None;
                self.update_history(|h| {
                    error = match page {
                        Page::Earlier(turns) => {
                            let end = h.window().end;
                            let added =
                                h.try_prepend(turns, if automatic { visible.end } else { 0 });
                            // A prefetch can also evict newer Turns. In that
                            // case the live end and its controls can change.
                            only_earlier = automatic && added.is_ok() && h.window().end == end;
                            added
                        }
                        Page::Later(turns) => h.try_append(turns, visible.start, forward),
                        Page::Items(items) => h.try_prepend_items(items),
                    }
                    .err();
                });
                match error {
                    Some(PageError::Full) if automatic => {
                        self.conversation.older_asks = true;
                        None
                    }
                    Some(PageError::Stale) if retry => {
                        self.read_page(request, false, window, cx);
                        return;
                    }
                    Some(PageError::Full) if matches!(request.target, Target::Later) => {
                        // A retry with the same viewport cannot succeed. The
                        // explicit jump must remain available even here.
                        self.conversation.newer_blocked = self
                            .reader_anchor()
                            .map(|(at, _)| (request.cursor.clone(), at));
                        None
                    }
                    Some(error) => Some(error.to_string()),
                    None => {
                        if matches!(request.target, Target::Later)
                            && self.history.as_ref().is_some_and(|h| {
                                !h.needs_latest_read(self.services.submissions.read(cx).online)
                            })
                        {
                            // Fetching the last page is not itself a jump.
                            self.list.follow_tail_on_return();
                        }
                        None
                    }
                }
            }
            Err(error) => Some(error),
        };
        if let Some(error) = error {
            match request.target {
                Target::Earlier { .. } if self.archive.is_none() => {
                    self.conversation.older_failed = Some(error)
                }
                Target::Later => {
                    self.conversation.newer_failed =
                        Some(NewerFailure::Adjacent(request.cursor, error))
                }
                _ => self.fault = Some(error),
            }
        }
        if only_earlier && self.archive.is_none() {
            App::notify(cx, self.body.entity_id());
        } else {
            self.changed(cx);
        }
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod tests {
    use super::*;
    use crate::desktop::test_window::on_a_window;
    use ::core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn scrolling_cancels_a_pending_jump_to_latest_without_replacing_the_page() {
        on_a_window(
            "desktop::conversation::paging::tests::scrolling_cancels_a_pending_jump_to_latest_without_replacing_the_page",
            |shown| {
                shown.work(1);
                shown.act(|this, window, cx| {
                    let active = this.state(cx).active;
                    this.tabs[&active].update(cx, |tab, cx| {
                        tab.history.as_mut().unwrap().has_newer = true;
                        tab.list.set_follow_mode(FollowMode::Normal);
                        let visible = tab.generation;
                        tab.jump_latest(window, cx);
                        assert!(tab.opening.is_some());
                        tab.scroll_marks(visible, px(5.), window, cx);
                        assert!(tab.opening.is_some(), "momentum pushing against the end");
                        tab.scroll_marks(visible, px(-20.), window, cx);
                        assert!(tab.opening.is_none(), "the wheel supersedes the jump");
                    });
                });
                shown.read(|this, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    let history = tab.history.as_ref().unwrap();
                    assert_eq!(history.turns[0].id, "turn");
                    assert!(history.has_newer && !tab.list.is_following_tail());
                    assert!(
                        tab.fault.is_none(),
                        "the abandoned read failed: {:?}",
                        tab.fault
                    );
                });
            },
        );
    }

    #[test]
    fn returning_to_the_end_after_a_turn_jump_follows_only_the_live_page() {
        on_a_window(
            "desktop::conversation::paging::tests::returning_to_the_end_after_a_turn_jump_follows_only_the_live_page",
            |shown| {
                shown.work(1);
                for newer in [true, false] {
                    shown.act(|this, window, cx| {
                        let active = this.state(cx).active;
                        this.tabs[&active].update(cx, |tab, cx| {
                            let h = tab.history.as_mut().unwrap();
                            h.has_newer = newer;
                            let destination = navigator::Destination::at(h, h.turns[0].position);
                            tab.navigate_turn(tab.generation, destination, window, cx);
                            assert!(!tab.list.is_following_tail());
                        });
                    });
                    shown.act(|this, window, cx| {
                        let active = this.state(cx).active;
                        this.tabs[&active].update(cx, |tab, cx| {
                            tab.scroll_marks(tab.generation, px(2000.), window, cx);
                        });
                    });
                    shown.read(|this, cx| {
                        let tab = this.tabs[&this.state(cx).active].read(cx);
                        assert_eq!(tab.list.is_following_tail(), !newer);
                    });
                }
            },
        );
    }

    #[test]
    fn a_read_of_earlier_work_draws_its_transcript_and_not_the_window() {
        on_a_window(
            "desktop::conversation::paging::tests::a_read_of_earlier_work_draws_its_transcript_and_not_the_window",
            |shown| {
                shown.work(1);
                let desktop = shown.desktop.clone();
                let drawn = |this: &Desktop, cx: &App| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    (tab.transcript_renders.get(), tab.composer_renders.get())
                };
                let before = shown.read(drawn);
                // The answer cannot arrive before the window waits again.
                shown
                    .window
                    .update(&mut shown.cx, |_, window, cx| {
                        desktop.update(cx, |this, cx| {
                            let active = this.state(cx).active;
                            this.tabs[&active].update(cx, |tab, cx| {
                                tab.history.as_mut().unwrap().before = Some(Boundary::Latest);
                                tab.older(window, cx);
                                assert!(tab.paging.is_some());
                            });
                        });
                    })
                    .unwrap();
                assert_eq!(shown.read(drawn), (before.0 + 1, before.1));
            },
        );
    }

    #[test]
    fn prepending_history_keeps_the_live_composer() {
        on_a_window(
            "desktop::conversation::paging::tests::prepending_history_keeps_the_live_composer",
            |shown| {
                shown.work(1);
                let drawn = |this: &Desktop, cx: &App| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    (tab.transcript_renders.get(), tab.composer_renders.get())
                };
                let before = shown.read(drawn);
                shown.act(|this, window, cx| {
                    let active = this.state(cx).active;
                    this.tabs[&active].update(cx, |tab, cx| {
                        let history = tab.history.as_mut().unwrap();
                        history.before = Some(Boundary::Latest);
                        let mut turn = history.turns[0].clone();
                        (turn.id, turn.position, turn.status) =
                            ("earlier".into(), 0, TurnStatus::Completed);
                        let page = Page::Earlier(history.older_fixture(turn));
                        let request = Adjacent {
                            target: Target::Earlier { automatic: true },
                            cursor: Boundary::Latest,
                        };
                        tab.paging = Some(Edge::Earlier);
                        tab.page_read(request, Ok(page), false, window, cx);
                        assert_eq!(tab.history.as_ref().unwrap().turns[0].id, "earlier");
                    });
                });
                let after = shown.read(drawn);
                assert!(after.0 > before.0);
                assert_eq!(after.1, before.1);
            },
        );
    }

    #[test]
    fn a_finished_turn_draws_while_earlier_work_is_not_loaded() {
        on_a_window(
            "desktop::conversation::paging::tests::a_finished_turn_draws_while_earlier_work_is_not_loaded",
            |shown| {
                shown.work(1);
                shown.act(|this, _, cx| {
                    let active = this.state(cx).active;
                    this.tabs[&active].update(cx, |tab, cx| {
                        let history = tab.history.as_mut().unwrap();
                        history.turns[0].status = TurnStatus::Completed;
                        history.before = Some(Boundary::Latest);
                        tab.list.reset(1);
                        cx.notify();
                    });
                });
                assert!(shown.read(|this, cx| {
                    this.tabs[&this.state(cx).active]
                        .read(cx)
                        .transcript_renders
                        .get()
                        > 0
                }));
            },
        );
    }

    #[test]
    fn a_read_nobody_asked_for_releases_nothing() {
        on_a_window(
            "desktop::conversation::paging::tests::a_read_nobody_asked_for_releases_nothing",
            |shown| {
                shown.work(1);
                shown.act(|this, window, cx| {
                    let active = this.state(cx).active;
                    this.tabs[&active].update(cx, |tab, cx| {
                        let history = tab.history.as_mut().unwrap();
                        let first = history.control.sequence;
                        // With the Turn and its reply, all that a history holds.
                        for position in 2..1_000 {
                            let text = json!({
                                "preview":"","complete":true,"byteLength":"0",
                                "textRef":{"id":format!("text-{position}"),"revision":"1"}
                            });
                            let update = serde_json::from_value(json!({
                                "kind":"itemChanged","sessionId":"one","item":{
                                    "id":format!("said-{position}"),"sessionId":"one",
                                    "turnId":"turn","position":position,"completed":true,
                                    "kind":"assistantMessage","createdAtMs":1,"text":text
                                }
                            }));
                            let sequence = first + position;
                            let update = update.unwrap();
                            history.apply_visible(&EngineEvent { sequence, update }, None);
                        }
                        history.before = Some(Boundary::Latest);
                        let mut turn = history.turns[0].clone();
                        (turn.id, turn.position) = ("old".into(), 0);
                        let page = Page::Earlier(history.older_fixture(turn));
                        let before = Adjacent {
                            target: Target::Earlier { automatic: true },
                            cursor: Boundary::Latest,
                        };
                        tab.page_read(before, Ok(page), false, window, cx);
                        let history = tab.history.as_ref().unwrap();
                        assert_eq!(history.turns.len(), 1);
                        assert_eq!(history.turns[0].id, "turn");
                        assert_eq!(history.items["turn"].len(), 999);
                        assert!(tab.conversation.older_asks);

                        // The other edge has no room either. A second
                        // attempt cannot free any part of this visible Turn.
                        let history = tab.history.as_mut().unwrap();
                        history.has_newer = true;
                        let mut next = history.turns[0].clone();
                        (next.id, next.position) = ("next".into(), 2);
                        history.control.latest_turn = Some(next.clone());
                        let cursor = history.newer_boundary().unwrap();
                        history.before = Some(cursor.clone());
                        let later = Page::Later(history.older_fixture(next));
                        let after = Adjacent {
                            target: Target::Later,
                            cursor,
                        };
                        tab.list.set_follow_mode(FollowMode::Normal);
                        tab.list.scroll_to(ListOffset {
                            item_ix: 0,
                            offset_in_item: px(0.),
                        });
                        tab.page_read(after, Ok(later), false, window, cx);
                        assert!(tab.conversation.newer_failed.is_none());
                        assert!(tab.conversation.newer_blocked.is_some());
                        assert_eq!(tab.history.as_ref().unwrap().turns[0].id, "turn");
                        tab.jump_latest(window, cx);
                        assert!(tab.opening.is_some(), "jump remains available");
                    });
                });
            },
        );
    }
}
