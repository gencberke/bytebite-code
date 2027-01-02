//! What a change draws again. The conversations, the Session list and the
//! regions around them replay their last frame until something notifies them,
//! and the little that is left is built with each frame. A notify of `Desktop`
//! reaches all of it, so a change that touches less says so here.
use super::*;
use bytebite_code_native_client::connection::Drawn;

/// Draws the tree that its owner builds. Hover, focus and motion notify the
/// view that an element was drawn in. That is this view and not the owner, so
/// they draw a frame without claiming that the owner changed.
pub(super) struct Frame<T> {
    owner: WeakEntity<T>,
}

pub(super) trait Framed: Sized + 'static {
    fn frame(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
}

impl<T: Framed> Frame<T> {
    pub(super) fn new(cx: &mut Context<T>) -> Entity<Self> {
        let owner = cx.weak_entity();
        cx.new(|_| Self { owner })
    }
}

impl<T: Framed> Render for Frame<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner
            .update(cx, |owner, cx| owner.frame(window, cx))
            .unwrap_or_else(|_| Empty.into_any_element())
    }
}

impl Desktop {
    /// Every change of the window itself first refreshes what its cached views
    /// read from it.
    pub(super) fn watch_changes(cx: &mut Cx) {
        cx.observe(&cx.entity(), |this, _, cx| {
            // A second click can arrive before the frame that shows the first.
            this.sync_selection(cx);
            this.refreshed = true;
            for key in this.shown_tabs(cx) {
                let body = this.tabs[&key].read(cx).body.entity_id();
                App::notify(cx, body);
            }
            this.redraw(cx);
            this.redraw_rail(cx);
        })
        .detach();
    }

    /// The tabs in the panes and the Side chats beside them.
    pub(super) fn shown_tabs(&self, cx: &App) -> Vec<TabId> {
        self.state(cx)
            .visible_tabs(&self.tabs)
            .flat_map(|main| std::iter::once(main).chain(self.side_of(main, cx)))
            .collect()
    }

    /// Draw everything around the transcripts and the Session list. Those two
    /// keep what they show.
    pub(super) fn redraw(&self, cx: &mut App) {
        // Notifying a panel could come back here.
        self.panel_pages.take();
        let rail = self.sidebar.read(cx);
        let mut regions = vec![
            self.frame.entity_id(),
            self.bar.entity_id(),
            self.status.entity_id(),
            self.details_card.entity_id(),
            rail.head.entity_id(),
            rail.tray.entity_id(),
        ];
        regions.extend(self.strips.iter().map(|strip| strip.region.entity_id()));
        regions.extend(
            self.shown_tabs(cx)
                .into_iter()
                .map(|key| self.tabs[&key].read(cx).foot.entity_id()),
        );
        for region in regions {
            App::notify(cx, region);
        }
    }

    /// Draw what reads the Sidebar.
    pub(super) fn redraw_rail(&self, cx: &mut App) {
        let rail = self.sidebar.read(cx);
        let regions = [
            rail.session_rows.entity_id(),
            rail.head.entity_id(),
            rail.tray.entity_id(),
            self.strips[0].region.entity_id(),
            self.strips[1].region.entity_id(),
        ];
        for region in regions {
            App::notify(cx, region);
        }
    }

    /// The page in front takes the whole workspace. A dialog, the palette and
    /// another computer's tab leave the local panes in sight.
    pub(super) fn workspace_hidden(&self, cx: &App) -> bool {
        self.workspace_replaced(cx) || self.pages.read(cx).shows_expanded()
    }

    /// The same without an expanded page, which belongs to the transcript or
    /// the panel it came from. Those keep what they hold until it returns.
    pub(super) fn workspace_replaced(&self, cx: &App) -> bool {
        let state = self.state(cx);
        state.settings || state.library || state.onboarding()
    }

    pub(super) fn draw_changes(&self, drawn: Drawn, cx: &mut Cx) {
        if drawn.window {
            cx.notify();
            return;
        }
        // These read Sessions that no pane has to show.
        let state = self.state(cx);
        let listing = state.popover.is_some()
            || state.checkout
            || self.search.is_some()
            || self.external.is_some();
        let mut frame = drawn.readout || (listing && (drawn.lines || !drawn.sessions.is_empty()));
        if drawn.lines {
            let sidebar_shown = sidebar_lines_shown(
                self.usage_watch.visible,
                self.state(cx).sidebar,
                self.state(cx).peeking(),
                self.sidebar.read(cx).mounted(),
            );
            if sidebar_shown {
                frame |= self.sidebar.update(cx, |rail, cx| {
                    rail.lines_moved(&drawn, cx);
                    rail.previewing()
                });
            } else if self.sidebar.read(cx).tracks_lines() {
                self.sidebar.read(cx).mark_lines_stale();
            }
        }
        if !drawn.sessions.is_empty() && !self.workspace_hidden(cx) {
            for key in self.shown_tabs(cx) {
                let tab = self.tabs[&key].read(cx);
                if tab
                    .session
                    .as_ref()
                    .is_some_and(|id| drawn.sessions.contains(id))
                {
                    let body = tab.body.entity_id();
                    App::notify(cx, body);
                    // The composer and the tab strip read the same Session.
                    frame = true;
                }
            }
        }
        if frame {
            self.redraw(cx);
        }
    }
}

fn sidebar_lines_shown(window_visible: bool, sidebar: bool, peeking: bool, mounted: bool) -> bool {
    window_visible && (sidebar || peeking) && mounted
}

#[cfg(test)]
mod tests {
    use super::{Frame, Framed, sidebar_lines_shown};
    use gpui::{
        AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, Modifiers,
        ParentElement, Render, StyleRefinement, Styled, TestAppContext, Window, black, div, point,
        px,
    };

    struct Cached(usize);
    impl Render for Cached {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0 += 1;
            div().size_full()
        }
    }

    struct Owner {
        frame: Entity<Frame<Self>>,
        cached: Entity<Cached>,
        frames: usize,
    }
    impl Render for Owner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.frame.clone()
        }
    }
    impl Framed for Owner {
        fn frame(&mut self, _: &mut Window, _: &mut Context<Self>) -> AnyElement {
            self.frames += 1;
            div()
                .size_full()
                .child(
                    div()
                        .id("chrome")
                        .size(px(40.))
                        .hover(|style| style.bg(black())),
                )
                .child(
                    div().size(px(40.)).child(
                        self.cached
                            .clone()
                            .cached(StyleRefinement::default().size_full()),
                    ),
                )
                .into_any_element()
        }
    }

    #[gpui::test]
    fn a_hover_draws_a_frame_and_leaves_the_cached_views(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            // As the window does for its transcripts and rows.
            cx.observe(&cx.entity(), |owner: &mut Owner, _, cx| {
                App::notify(cx, owner.cached.entity_id())
            })
            .detach();
            Owner {
                frame: Frame::new(cx),
                cached: cx.new(|_| Cached(0)),
                frames: 0,
            }
        });
        cx.run_until_parked();
        let drawn = |cx: &gpui::VisualTestContext| {
            view.read_with(cx, |owner, cx| (owner.frames, owner.cached.read(cx).0))
        };
        cx.simulate_mouse_move(point(px(200.), px(200.)), None, Modifiers::default());
        let (frames, cached) = drawn(cx);
        cx.simulate_mouse_move(point(px(10.), px(10.)), None, Modifiers::default());
        assert_eq!(drawn(cx), (frames + 1, cached));
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(drawn(cx), (frames + 2, cached + 1));
    }
    #[test]
    fn a_hidden_window_or_unmounted_sidebar_skips_line_rebuilds() {
        assert!(sidebar_lines_shown(true, true, false, true));
        assert!(sidebar_lines_shown(true, false, true, true));
        assert!(!sidebar_lines_shown(false, true, false, true));
        assert!(!sidebar_lines_shown(true, false, false, true));
        assert!(!sidebar_lines_shown(true, true, false, false));
        assert!(!sidebar_lines_shown(false, false, true, true));
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window_tests {
    use super::*;
    use crate::desktop::test_window::on_a_window;
    use ::core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn activity_draws_only_changes_to_previews_in_view() {
        on_a_window(
            "desktop::repaint::window_tests::activity_draws_only_changes_to_previews_in_view",
            |shown| {
                shown.event(json!({"kind":"settingChanged","setting":{
                "key":activity::SIDEBAR_SETTING_KEY,"value":{"view":"activity","cards":{"layout":"reply"}}
            }}));
                for index in 0..24 {
                    shown.apply(json!({"kind":"sessionChanged","session":{
                        "id":format!("row-{index}"),"title":format!("Session {index}"),
                        "workspace":"/test","provider":"codex","providerInstance":"codex",
                        "createdAtMs":1,"lastActivityAtMs":index + 1,"latestTurnStatus":"working",
                        "latestTurnStartedAtMs":index + 1,"pendingRequests":0,
                        "latestModelSelection":{"provider":"codex","model":"test"}
                    }}));
                }
                shown.settle();
                let (visible, outside) = shown.read(|this, cx| {
                    let rail = this.sidebar.read(cx);
                    assert!(rail.activity && rail.mounted());
                    let list = &rail.sidebar_list;
                    let mut cards =
                        rail.sidebar_rows
                            .iter()
                            .enumerate()
                            .filter_map(|(index, row)| {
                                let sidebar::Row::Session {
                                    session,
                                    layout: "reply",
                                    ..
                                } = row
                                else {
                                    return None;
                                };
                                let in_view = list
                                    .bounds_for_item(index)
                                    .is_some_and(|b| list.viewport_bounds().intersects(&b));
                                Some((session.clone(), in_view))
                            });
                    let here = cards.clone().find(|c| c.1).unwrap().0;
                    let there = cards.rfind(|c| !c.1).unwrap().0;
                    (here, there)
                });
                let renders =
                    |this: &Desktop, cx: &App| this.sidebar.read(cx).session_rows.read(cx).renders;
                let before = shown.read(renders);
                let quote = |session| json!({"kind":"sessionPreviewChanged","sessionId":session,"preview":"More work"});
                shown.apply(quote(outside));
                assert_eq!(shown.read(renders), before);
                shown.apply(quote(visible));
                assert!(shown.read(renders) > before);
            },
        );
    }

    #[test]
    fn background_work_of_a_settled_session_draws_nothing_that_did_not_change() {
        on_a_window(
            "desktop::repaint::window_tests::background_work_of_a_settled_session_draws_nothing_that_did_not_change",
            |shown| {
                shown.work(1);
                let now = chrono::Utc::now().timestamp_millis();
                shown.event(json!({"kind":"sessionChanged","session":{
                    "id":"one","title":"One","workspace":"/test","provider":"codex",
                    "providerInstance":"codex","createdAtMs":1,"lastActivityAtMs":now,
                    "latestTurnStatus":"completed","latestTurnStartedAtMs":now,"pendingRequests":0,
                    "latestModelSelection":{"provider":"codex","model":"test"}
                }}));
                shown.event(json!({
                    "kind":"sessionControlChanged","sessionId":"one","runtimePresent":true,
                    "hasBackgroundTasks":true
                }));
                let drawn = |this: &Desktop, cx: &App| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    (
                        this.sidebar.read(cx).session_rows.read(cx).renders,
                        this.strips[0].region.read(cx).renders,
                        tab.transcript_renders.get(),
                        tab.composer_renders.get(),
                    )
                };
                let before = shown.read(drawn);
                for tick in 1..=3 {
                    shown.apply(json!({
                        "kind":"sessionPreviewChanged","sessionId":"one",
                        "lastActivityAtMs":now + tick
                    }));
                }
                assert_eq!(shown.read(drawn), before);
                // The end of the work changes the mark in every place.
                shown.apply(json!({
                    "kind":"sessionControlChanged","sessionId":"one","runtimePresent":true,
                    "hasBackgroundTasks":false
                }));
                let after = shown.read(drawn);
                assert!(after.0 > before.0 && after.1 > before.1);
            },
        );
    }
}
