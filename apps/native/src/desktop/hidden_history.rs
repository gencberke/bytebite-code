//! One limit for the transcripts of all tabs that are out of view. Each open
//! tab keeps its own page, and a day of long Sessions would add them up.
use super::*;
use crate::history::Weight;

/// Turns kept above the reader's place, so a return draws the same rows and
/// scrolling back does not start with a read.
const ABOVE: usize = 8;
/// No Turn is lower than its status line and the space below it.
const LOWEST: f32 = 40.;

/// The first row that a return needs, or `None` while nothing says so.
fn needed(list: &ListState, latest: bool) -> Option<usize> {
    let place = if latest && list.is_following_tail() {
        // It returns to the end. The row last drawn at the top falls behind
        // with every Turn that arrives out of view.
        let height = list.viewport_bounds().size.height;
        if height <= px(0.) {
            return None;
        }
        let rows = (height / px(LOWEST)).ceil() as usize;
        list.item_count().saturating_sub(rows)
    } else {
        let top = list.logical_scroll_top().item_ix;
        if top >= list.item_count() {
            return None;
        }
        top
    };
    Some(place.saturating_sub(ABOVE))
}

impl Conversation {
    fn releasable(&self) -> Option<Weight> {
        if self.paging.is_some() || self.opening.is_some() {
            return None;
        }
        self.history.as_ref().map(History::weight)
    }

    /// How many of its oldest Turns can go. A page of one Turn, or one whose
    /// reader is at its top, keeps them all.
    fn spare(&self) -> Option<usize> {
        let history = self.history.as_ref()?;
        let last = history.turns.len().checked_sub(1)?;
        let spare = needed(&self.list, !history.has_newer)?.min(last);
        (spare > 0).then_some(spare)
    }

    fn release_older(&mut self, excess: Weight) -> Weight {
        let Some(keep) = self.spare() else {
            return excess;
        };
        let mut left = excess;
        self.update_history(|history| {
            left = history.release_older(keep, excess);
        });
        left
    }
}

impl Desktop {
    /// Hidden tabs together may hold as much as one tab in view. The heaviest
    /// give up their oldest Turns first, which touches the fewest tabs.
    pub(super) fn limit_hidden_histories(&self, cx: &mut Cx) {
        let shown: Vec<_> = self
            .state(cx)
            .visible_tabs(&self.tabs)
            .flat_map(|main| [Some(main), self.side_of(main, cx)])
            .flatten()
            .collect();
        let mut hidden: Vec<_> = self
            .tabs
            .iter()
            .filter(|(key, _)| !shown.contains(key))
            .filter_map(|(_, view)| Some((view.read(cx).releasable()?, view.clone())))
            .collect();
        let held: Weight = hidden.iter().map(|(weight, _)| *weight).sum();
        let mut excess = held.over(Weight::PAGE);
        if excess.is_zero() {
            return;
        }
        // Live updates ask again with every batch.
        hidden.retain(|(_, view)| view.read(cx).spare().is_some());
        hidden.sort_by_key(|(weight, _)| std::cmp::Reverse(weight.bytes()));
        for (_, view) in hidden {
            // Nothing in view changes, so no frame is asked for.
            excess = view.as_mut(cx).release_older(excess);
            if excess.is_zero() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ABOVE, needed};
    use gpui::{
        Context, FollowMode, IntoElement, ListAlignment, ListOffset, ListState, ParentElement,
        Render, Styled, TestAppContext, Window, div, list, px,
    };

    struct Tab {
        list: ListState,
        hidden: bool,
    }

    impl Render for Tab {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if self.hidden {
                return div().size_full();
            }
            div().size_full().child(
                list(self.list.clone(), |_, _, _| {
                    div().w_full().h(px(50.)).into_any_element()
                })
                .size_full(),
            )
        }
    }

    #[gpui::test]
    fn turns_that_arrive_out_of_view_are_released_unless_the_reader_stopped_above(
        cx: &mut TestAppContext,
    ) {
        let (tab, cx) = cx.add_window_view(|_, _| {
            let list = ListState::new(30, ListAlignment::Top, px(680.));
            list.set_follow_mode(FollowMode::Tail);
            Tab {
                list,
                hidden: false,
            }
        });
        let rows = tab.read_with(cx, |tab, _| tab.list.clone());
        let mut show = |shown: bool| {
            tab.update(cx, |tab, cx| {
                tab.hidden = !shown;
                cx.notify();
            });
            cx.run_until_parked();
        };
        show(true);
        let from_end = |list: &ListState| {
            let top = list.logical_scroll_top();
            (list.item_count() - top.item_ix, top.offset_in_item)
        };
        let end = from_end(&rows);

        show(false);
        rows.splice(30..30, 200);
        let keep = needed(&rows, true).unwrap();
        assert!(keep > 150, "{keep}");
        rows.splice(0..keep, 0);
        show(true);
        assert!(rows.is_following_tail());
        assert_eq!(from_end(&rows), end);

        // A reader who stopped above the end keeps that row and all after it.
        rows.scroll_to(ListOffset {
            item_ix: 12,
            offset_in_item: px(5.),
        });
        show(true);
        show(false);
        rows.splice(rows.item_count()..rows.item_count(), 200);
        assert_eq!(needed(&rows, true), Some(12 - ABOVE));
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod desktop_tests {
    use super::super::{
        test_window::{Shown, on_a_window},
        *,
    };
    use crate::history::Weight;
    use bytebite_code_contracts::SessionControl;
    use core::prelude::v1::test;
    use serde_json::json;

    fn history(session: &str, epoch: &str) -> History {
        let text = |preview: &str| {
            json!({
                "preview": preview, "complete": true, "byteLength": preview.len().to_string(),
                "textRef": {"id": "field", "revision": "1"}
            })
        };
        let turn = |position: u32| {
            let text = text("test");
            json!({
                "id": format!("turn-{position}"), "sessionId": session, "position": position,
                "origin": "user", "status": "completed", "startedAtMs": 1,
                "modelProvider": text, "modelId": text, "runtimeMode": text,
                "itemCount": 1, "requestCount": 0, "noticeCount": 0, "planCount": 0,
                "hasUnfinishedContent": false, "hasUnfinishedMessageContent": false
            })
        };
        let item: HistoryItem = serde_json::from_value(json!({
            "id": "reply", "sessionId": session, "turnId": "turn-1", "position": 1,
            "kind": "assistantMessage", "completed": true, "createdAtMs": 1,
            "text": text("reply")
        }))
        .unwrap();
        let control: SessionControl = serde_json::from_value(json!({
            "epoch": epoch, "sequence": 15, "sessionId": session,
            "summary": {
                "id": session, "title": "Hidden", "workspace": "/test",
                "provider": "test", "providerInstance": "test",
                "createdAtMs": 0, "lastActivityAtMs": 0, "latestTurnStatus": "completed",
                "latestModelSelection": {"provider": "test", "model": "test"},
                "pendingRequests": 0
            },
            "latestTurn": turn(1), "runtimePresent": true, "pendingRequests": []
        }))
        .unwrap();
        let mut history = History::fixture(control, serde_json::from_value(turn(1)).unwrap(), item);
        history.before = None;
        for position in 2..=300 {
            history.apply_visible(
                &EngineEvent {
                    sequence: position + 20,
                    update: EngineUpdate::TurnChanged {
                        session_id: session.into(),
                        turn: Box::new(serde_json::from_value(turn(position)).unwrap()),
                    },
                },
                Some(1),
            );
        }
        history
    }

    #[test]
    fn hidden_tabs_streaming_share_one_page_budget() {
        let name =
            "desktop::hidden_history::desktop_tests::hidden_tabs_streaming_share_one_page_budget";
        on_a_window(name, hold_one_page);
    }

    fn hold_one_page(shown: &mut Shown) {
        let epoch = shown.desktop.read_with(&shown.cx, |desktop, cx| {
            desktop.model.read(cx).snapshot.epoch.clone()
        });
        let mut keys = Vec::new();
        shown.act(|this, window, cx| {
            for index in 0..5 {
                let session = format!("hidden-{index}");
                let key = this.make_tab(None, window, cx).unwrap();
                this.tabs[&key].update(cx, |tab, cx| {
                    tab.session = Some(session.clone());
                    tab.list.reset(300);
                    tab.list.set_follow_mode(FollowMode::Normal);
                    tab.list.scroll_to(ListOffset {
                        item_ix: 283,
                        offset_in_item: px(0.),
                    });
                    tab.history = Some(history(&session, &epoch));
                    cx.notify();
                });
                keys.push(key);
            }
            cx.notify();
        });
        shown.act(|this, window, cx| {
            let key = keys[0];
            let session = this.tabs[&key].read(cx).session.clone().unwrap();
            let event = EngineEvent {
                sequence: 9999,
                update: EngineUpdate::TurnChanged {
                    session_id: session,
                    turn: Box::new(serde_json::from_value(json!({
                        "id": "turn-301", "sessionId": "hidden-0", "position": 301,
                        "origin": "user", "status": "completed", "startedAtMs": 1,
                        "modelProvider": {"preview":"x","complete":true,"byteLength":"1","textRef":{"id":"f","revision":"1"}},
                        "modelId": {"preview":"x","complete":true,"byteLength":"1","textRef":{"id":"f","revision":"1"}},
                        "runtimeMode": {"preview":"x","complete":true,"byteLength":"1","textRef":{"id":"f","revision":"1"}},
                        "itemCount": 1, "requestCount": 0, "noticeCount": 0, "planCount": 0,
                        "hasUnfinishedContent": false, "hasUnfinishedMessageContent": false
                    })).unwrap()),
                },
            };
            this.apply(vec![event], window, cx);
        });
        let total: Weight = shown.desktop.read_with(&shown.cx, |desktop, cx| {
            keys.iter()
                .map(|key| {
                    desktop.tabs[key]
                        .read(cx)
                        .history
                        .as_ref()
                        .unwrap()
                        .weight()
                })
                .sum()
        });
        assert!(
            total.over(Weight::PAGE).is_zero(),
            "hidden tabs hold {} bytes",
            total.bytes()
        );
    }
}
