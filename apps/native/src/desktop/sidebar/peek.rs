//! A hover reveal has no effect on the saved sidebar width or visibility.
use super::*;
use gpui_component::ActiveTheme;

const EDGE: f32 = 8.;
const RAIL: f32 = 40.;
const WIDE: f32 = 65. * 16.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::desktop) enum StatusPosition {
    Sidebar,
    Rail,
    Bottom,
}

impl StatusPosition {
    pub(in crate::desktop) fn collapsed(width: f32) -> Self {
        if width < WIDE {
            Self::Rail
        } else {
            Self::Bottom
        }
    }

    pub(in crate::desktop) fn reserved(position: Option<Self>) -> f32 {
        if position == Some(Self::Rail) {
            RAIL
        } else {
            0.
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Peek {
    #[default]
    Closed,
    // Escape under a stationary pointer must not immediately reopen the card.
    WaitForExit,
    Open,
    // Leave the drag source mounted but move it outside the clipped shell.
    Withdrawn,
}

impl Desktop {
    pub(in crate::desktop) fn status_body(
        &self,
        content: impl IntoElement,
        position: Option<StatusPosition>,
        cx: &Cx,
    ) -> AnyElement {
        let Some(position) = position else {
            return content.into_any_element();
        };
        let mut body = row()
            .relative()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .overflow_hidden();
        let show = !self.sidebar_peeking();
        if position == StatusPosition::Rail {
            body = body.child(
                column()
                    .flex_shrink_0()
                    .w(px(RAIL))
                    .justify_end()
                    .when(show, |d| d.child(self.status_controls(position, cx))),
            );
        }
        body.child(column().flex_1().min_h_0().child(content))
            .when(show && position == StatusPosition::Bottom, |d| {
                d.child(self.status_controls(position, cx))
            })
            .into_any_element()
    }

    pub(in crate::desktop) fn sidebar_peeking(&self) -> bool {
        matches!(self.sidebar_state.peek, Peek::Open | Peek::Withdrawn)
    }

    pub(in crate::desktop) fn can_peek(&self, w: &mut Window, cx: &mut Cx) -> bool {
        !self.sidebar
            && !self.closing()
            && self.external.is_none()
            && !self.state(cx).onboarding()
            && self.search.is_none()
            && self.state(cx).popover != Some(Popover::Shortcuts)
            && w.is_visible()
            && w.is_window_active()
            && !self.attachment_open(cx)
            && !self.modal_blocks_input(w, cx)
            && !self.state(cx).visible_tabs(&self.tabs).any(|key| {
                self.tabs
                    .get(&key)
                    .is_some_and(|tab| tab.media.read(cx).gallery_open())
            })
    }

    // Cover transitions can be discovered during layout. Only change the
    // projection there. Release the hidden tray after the frame commits.
    pub(in crate::desktop) fn retire_sidebar_peek(&mut self, w: &mut Window, cx: &mut Cx) {
        self.sidebar_state.peek = Peek::Closed;
        cx.defer_in(w, |this, _, cx| {
            if !this.sidebar && !this.sidebar_peeking() {
                this.archive.update(cx, |v, cx| v.set_tray(false, cx));
            }
        });
    }

    pub(in crate::desktop) fn close_sidebar_peek(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.sidebar_peeking() {
            return;
        }
        if self.peek_focus.contains_focused(w, cx)
            && w.is_window_active()
            && self.state(cx).popover.is_none()
        {
            self.sidebar_toggle.focus(w, cx);
        }
        self.sidebar_state.peek = if w.mouse_position().x >= px(0.)
            && w.mouse_position().x.as_f32() < EDGE
            && w.mouse_position().y.as_f32()
                >= if self.submissions.read(cx).online {
                    chrome::BAR
                } else {
                    2. * chrome::BAR
                }
            && w.mouse_position().y < w.viewport_size().height
            && w.is_window_active()
        {
            Peek::WaitForExit
        } else {
            Peek::Closed
        };
        self.archive.update(cx, |v, cx| v.set_tray(false, cx));
        cx.notify();
    }

    fn leave_peek(&mut self, pressed: bool, w: &mut Window, cx: &mut Cx) {
        if self.sidebar_state.peek == Peek::WaitForExit {
            self.sidebar_state.peek = Peek::Closed;
            cx.notify();
            return;
        }
        if self.state(cx).popover.is_some()
            || self.sidebar_state.session_edit.is_some()
            || self.sidebar_state.edit.is_some()
            || self.sidebar_state.filter.is_some()
        {
            return;
        }
        if pressed {
            if self.sidebar_state.peek == Peek::Open {
                self.sidebar_state.peek = Peek::Withdrawn;
                cx.notify();
            }
        } else {
            self.close_sidebar_peek(w, cx);
        }
    }

    // A dismissed edge is mounted under a stationary pointer. It may never
    // receive a hover-enter, so observe its first exit at the window too.
    fn peek_events(&self, width: f32, top: f32, cx: &Cx) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                // Leaving through the left edge need not generate a final
                // MouseMove. The platform may report the last inside point.
                let exited = weak.clone();
                w.on_mouse_event(move |e: &MouseExitEvent, phase, w, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = exited.update(cx, |this, cx| {
                            this.leave_peek(e.pressed_button.is_some(), w, cx);
                            if this.sidebar_state.peek == Peek::WaitForExit {
                                this.sidebar_state.peek = Peek::Closed;
                            }
                        });
                    }
                });
                let moved = weak.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                    if phase == DispatchPhase::Capture
                        && (e.position.x.as_f32() >= width
                            || e.position.x < px(0.)
                            || e.position.y.as_f32() < top
                            || e.position.y >= w.viewport_size().height)
                    {
                        let _ = moved.update(cx, |this, cx| {
                            this.leave_peek(e.pressed_button.is_some(), w, cx)
                        });
                    }
                });
                w.on_mouse_event(move |_: &MouseUpEvent, phase, w, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = weak.update(cx, |this, cx| {
                            if this.sidebar_state.peek == Peek::Withdrawn {
                                this.close_sidebar_peek(w, cx);
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    pub(in crate::desktop) fn sidebar_edge(
        &self,
        area: Div,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        if !self.can_peek(window, cx) {
            return area;
        }
        let width = (self.sidebar_width + EDGE).min(window.viewport_size().width.as_f32());
        let top = if self.submissions.read(cx).online {
            chrome::BAR
        } else {
            2. * chrome::BAR
        };
        let open = self.sidebar_state.peek == Peek::Open;
        let travel = open
            && !theme::motion_reduced(
                cx.global::<Appearance>().preferences.motion,
                cx.reduce_motion(),
            );
        let offset = gpui_base::spring(
            ElementId::Name("sidebar-reveal".into()),
            px(if open { 0. } else { -width }),
            cx.theme().motion_tokens().spring_move.with_travel(travel),
            window,
            cx,
        );
        #[cfg(feature = "driver")]
        self.sidebar_state
            .peek_visible
            .set(open && offset.abs() < px(0.5));
        let area = match self.sidebar_state.peek {
            Peek::Closed => area,
            Peek::WaitForExit => area.child(self.peek_events(EDGE, top, cx)),
            Peek::Open | Peek::Withdrawn => area.child(self.peek_events(width, top, cx)),
        };
        if !self.sidebar_peeking() {
            let p = Palette::current(cx);
            return area.child(
                column()
                    .id("sidebar-edge")
                    .absolute()
                    .top(px(top))
                    .bottom_0()
                    .left_0()
                    .w(px(EDGE))
                    .justify_center()
                    .pl(px(3.))
                    .child(
                        div()
                            .w(px(3.))
                            .h(px(56.))
                            .rounded_full()
                            .bg(p.foreground.opacity(0.22)),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, w, cx| {
                        if this.sidebar_state.peek == Peek::Closed
                            && event.pressed_button.is_none()
                            && !w.last_input_was_touch()
                            && !cx.has_active_drag()
                            && this.state(cx).popover.is_none()
                            && this.can_peek(w, cx)
                        {
                            this.pages.cover();
                            this.sidebar_state.peek = Peek::Open;
                            cx.notify();
                        }
                    })),
            );
        }

        area.child(
            div()
                .id("sidebar-peek")
                .aria_label("Sessions")
                .absolute()
                .top(px(top))
                .bottom_0()
                .left(offset)
                .w(px(width))
                .pl(px(EDGE))
                .pb(px(EDGE))
                .track_focus(&self.peek_focus)
                .occlude()
                .child(
                    panel(Palette::current(cx))
                        .p_0()
                        .pt(px(4.))
                        .size_full()
                        .overflow_hidden()
                        .bg(Palette::current(cx).sidebar)
                        .child(self.sidebar_view(window, cx).w_full()),
                ),
        )
    }
}
