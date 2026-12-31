//! What a change draws again. The conversations and the Session list replay
//! their last frame until something notifies them, and everything else the
//! window draws is built with each frame. A notify of `Desktop` reaches all of
//! it, so a change that touches less says so here.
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
            for main in this.state(cx).visible_tabs(&this.tabs) {
                for key in std::iter::once(main).chain(this.side_of(main, cx)) {
                    App::notify(cx, this.tabs[&key].entity_id());
                }
            }
            this.redraw_rows(cx);
        })
        .detach();
    }

    /// Draw a frame. The cached views keep what they show.
    pub(super) fn redraw(&self, cx: &mut App) {
        App::notify(cx, self.frame.entity_id());
    }

    pub(super) fn redraw_rows(&self, cx: &mut App) {
        App::notify(cx, self.sidebar.read(cx).session_rows.entity_id());
    }

    /// The page in front takes the whole workspace. A dialog, the palette and
    /// another computer's tab leave the local panes in sight.
    pub(super) fn workspace_hidden(&self, cx: &App) -> bool {
        let state = self.state(cx);
        state.settings
            || state.library
            || state.onboarding()
            || self.pages.read(cx).shows_expanded()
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
            frame |= self.sidebar.update(cx, |rail, cx| {
                rail.lines_moved(drawn.previews, drawn.ages, cx);
                rail.previewing()
            });
        }
        if !drawn.sessions.is_empty() && !self.workspace_hidden(cx) {
            for main in self.state(cx).visible_tabs(&self.tabs) {
                for key in std::iter::once(main).chain(self.side_of(main, cx)) {
                    let view = &self.tabs[&key];
                    if view
                        .read(cx)
                        .session
                        .as_ref()
                        .is_some_and(|id| drawn.sessions.contains(id))
                    {
                        App::notify(cx, view.entity_id());
                        // The composer and the tab strip read the same Session.
                        frame = true;
                    }
                }
            }
        }
        if frame {
            self.redraw(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Framed};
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
}
