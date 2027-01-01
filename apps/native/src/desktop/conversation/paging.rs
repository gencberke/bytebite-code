//! One older-page read per tab. Both kinds of page share the same scroll
//! anchor and stale-result policy. Only retry the exact boundary requested.
use super::*;
use crate::history::{Boundary, Older, OlderItems, PageError};

enum Page {
    Turns(Older),
    Items(OlderItems),
}

#[derive(Clone)]
struct Before {
    /// Nobody asked for the read, so it must not release what is on screen.
    alone: bool,
    turn: Option<String>,
    cursor: Boundary,
}

impl Before {
    fn current(&self, history: &History) -> bool {
        let cursor = match &self.turn {
            Some(turn) => history.item_before.get(turn),
            None => history.before.as_ref(),
        };
        cursor == Some(&self.cursor)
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
        if self.paging {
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
            && !self.paging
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

    fn older_turns(&mut self, alone: bool, window: &Window, cx: &mut ViewCx) {
        let Some(cursor) = self.history.as_ref().and_then(|h| h.before.clone()) else {
            return;
        };
        let before = Before {
            alone,
            turn: None,
            cursor,
        };
        self.read_older(before, true, window, cx);
    }

    pub(super) fn older_items(
        &mut self,
        turn: String,
        cursor: Boundary,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        let before = Before {
            alone: false,
            turn: Some(turn),
            cursor,
        };
        self.read_older(before, true, window, cx);
    }

    fn read_older(&mut self, before: Before, retry: bool, window: &Window, cx: &mut ViewCx) {
        if self.paging
            || self.opening.is_some()
            || !self.history.as_ref().is_some_and(|h| before.current(h))
        {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let generation = self.generation;
        let engine = self.workspace.clone();
        self.paging = true;
        let request = before.clone();
        let read = tokio::task::spawn_blocking(move || match request.turn {
            Some(turn) => {
                History::older_items(&engine, &session, &turn, request.cursor).map(Page::Items)
            }
            None => History::older(&engine, &session, request.cursor).map(Page::Turns),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = read.await.map_err(|e| e.to_string()).and_then(|x| x);
            let _ = this.update_in(cx, |this, w, cx| {
                if this.generation != generation {
                    return;
                }
                this.older_read(before, result, retry, w, cx);
            });
        })
        .detach();
        // Only the line above the first row shows that a read runs.
        App::notify(cx, self.body.entity_id());
    }

    fn older_read(
        &mut self,
        before: Before,
        result: Result<Page, String>,
        retry: bool,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        self.changed(cx);
        self.paging = false;
        if !self.history.as_ref().is_some_and(|h| before.current(h)) {
            return;
        }
        let turns = before.turn.is_none();
        match result {
            Ok(Page::Turns(page)) if before.alone && !self.has_room(&page) => {
                self.conversation.older_asks = true;
            }
            Ok(page) => {
                let mut error = None;
                self.update_history(|h| {
                    error = match page {
                        Page::Turns(turns) => h.try_prepend(turns),
                        Page::Items(items) => h.try_prepend_items(items),
                    }
                    .err();
                });
                match error {
                    Some(PageError::Stale) if retry => self.read_older(before, false, window, cx),
                    Some(error) => self.older_fault(turns, error.to_string()),
                    None => {}
                }
            }
            Err(error) => self.older_fault(turns, error),
        }
    }

    fn has_room(&mut self, page: &Older) -> bool {
        (self.history.as_mut()).is_some_and(|history| history.has_room(page))
    }

    fn older_fault(&mut self, turns: bool, error: String) {
        if turns && self.archive.is_none() {
            self.conversation.older_failed = Some(error);
        } else {
            self.fault = Some(error);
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
                                assert!(tab.paging);
                            });
                        });
                    })
                    .unwrap();
                assert_eq!(shown.read(drawn), (before.0 + 1, before.1));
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
                            history.apply_visible(&EngineEvent { sequence, update }, true);
                        }
                        history.before = Some(Boundary::Latest);
                        let mut turn = history.turns[0].clone();
                        (turn.id, turn.position) = ("old".into(), 0);
                        let page = Page::Turns(history.older_fixture(turn));
                        let before = Before {
                            alone: true,
                            turn: None,
                            cursor: Boundary::Latest,
                        };
                        tab.older_read(before, Ok(page), false, window, cx);
                        let history = tab.history.as_ref().unwrap();
                        assert_eq!(history.turns.len(), 1);
                        assert_eq!(history.turns[0].id, "turn");
                        assert_eq!(history.items["turn"].len(), 999);
                        assert!(tab.conversation.older_asks);
                    });
                });
            },
        );
    }
}
