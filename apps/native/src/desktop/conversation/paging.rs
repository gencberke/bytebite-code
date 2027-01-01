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
    pub(super) fn older(&mut self, window: &Window, cx: &mut ViewCx) {
        let Some(cursor) = self.history.as_ref().and_then(|h| h.before.clone()) else {
            return;
        };
        self.read_older(Before { turn: None, cursor }, true, window, cx);
    }

    pub(super) fn older_items(
        &mut self,
        turn: String,
        cursor: Boundary,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        let turn = Some(turn);
        self.read_older(Before { turn, cursor }, true, window, cx);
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
                this.changed(cx);
                this.paging = false;
                if !this.history.as_ref().is_some_and(|h| before.current(h)) {
                    return;
                }
                match result {
                    Ok(page) => {
                        let mut error = None;
                        this.update_history(|h| {
                            error = match page {
                                Page::Turns(turns) => h.try_prepend(turns),
                                Page::Items(items) => h.try_prepend_items(items),
                            }
                            .err();
                        });
                        match error {
                            Some(PageError::Stale) if retry => {
                                this.read_older(before, false, w, cx)
                            }
                            Some(error) => this.fault = Some(error.to_string()),
                            None => {}
                        }
                    }
                    Err(error) => this.fault = Some(error),
                }
            });
        })
        .detach();
        // Only the button above the first row shows that a read runs.
        App::notify(cx, self.body.entity_id());
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod tests {
    use super::*;
    use crate::desktop::test_window::on_a_window;
    use ::core::prelude::v1::test;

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
}
