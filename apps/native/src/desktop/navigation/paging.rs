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

impl Desktop {
    pub(in crate::desktop) fn older(&mut self, key: TabId, window: &Window, cx: &mut Cx) {
        let Some(cursor) = self
            .tab(key, cx)
            .and_then(|t| t.history.as_ref()?.before.clone())
        else {
            return;
        };
        self.read_older(key, Before { turn: None, cursor }, true, window, cx);
    }

    pub(in crate::desktop) fn older_items(
        &mut self,
        key: TabId,
        turn: String,
        cursor: Boundary,
        window: &Window,
        cx: &mut Cx,
    ) {
        self.read_older(
            key,
            Before {
                turn: Some(turn),
                cursor,
            },
            true,
            window,
            cx,
        );
    }

    fn read_older(
        &mut self,
        key: TabId,
        before: Before,
        retry: bool,
        window: &Window,
        cx: &mut Cx,
    ) {
        let Some(tab) = self.tab(key, cx).filter(|t| {
            !t.paging
                && t.opening.is_none()
                && t.history.as_ref().is_some_and(|h| before.current(h))
        }) else {
            return;
        };
        let Some(session) = tab.session.clone() else {
            return;
        };
        let generation = tab.generation;
        let engine = self.host.workspace.clone();
        self.tabs[&key].update(cx, |tab, _| {
            tab.paging = true;
        });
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
                let Some(_) = this.tab(key, cx).filter(|t| t.generation == generation) else {
                    return;
                };
                cx.notify();
                let mut tab = this.tabs[&key].as_mut(cx);
                tab.paging = false;

                if !tab.history.as_ref().is_some_and(|h| before.current(h)) {
                    return;
                }
                match result {
                    Ok(page) => {
                        let mut error = None;
                        tab.update_history(|h| {
                            error = match page {
                                Page::Turns(turns) => h.try_prepend(turns),
                                Page::Items(items) => h.try_prepend_items(items),
                            }
                            .err();
                        });
                        match error {
                            Some(PageError::Stale) if retry => {
                                drop(tab);
                                this.read_older(key, before, false, w, cx)
                            }
                            Some(error) => tab.fault = Some(error.to_string()),
                            None => {}
                        }
                    }
                    Err(error) => tab.fault = Some(error),
                }
            });
        })
        .detach();
        cx.notify();
    }
}
