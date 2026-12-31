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
        if self.paging || self.opening.is_some() {
            return None;
        }
        self.history.as_ref().map(History::weight)
    }

    fn release_older(&mut self, excess: Weight) -> Weight {
        let latest = self.history.as_ref().is_some_and(|h| !h.has_newer);
        let Some(keep) = needed(&self.list, latest) else {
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
