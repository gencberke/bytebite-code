//! A picture at its full size within the window: a click zooms it where it was
//! pressed, a drag moves it, and its name shows while the pointer moves.
use crate::{
    motion,
    theme::{self, Palette},
    tooltip::Tooltip,
};
use bytebite_code_contracts::MotionPreference;
use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, Context, CursorStyle, Div, FontWeight,
    MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, PinchEvent, Pixels, Point, RenderImage,
    Role, ScrollEvent, SharedString, Size, Task, Window, black, div, img, linear_color_stop,
    linear_gradient, point, prelude::*, px, size, svg,
};
use std::{rc::Rc, sync::Arc, time::Duration};

const LARGEST: f32 = 8.;
/// How long the name stays after the pointer rests.
const NAME_STAYS: Duration = Duration::from_millis(1800);

#[derive(Clone)]
pub enum Source {
    /// Nothing to show yet, or ever. Its owner says which.
    None,
    Still(Arc<RenderImage>),
    Playing(AnyView, Size<f32>),
}

impl Source {
    fn size(&self) -> Option<Size<f32>> {
        let size = match self {
            Self::None => return None,
            Self::Still(data) => {
                let pixels = data.size(0);
                size(
                    u32::from(pixels.width) as f32,
                    u32::from(pixels.height) as f32,
                )
            }
            Self::Playing(_, size) => *size,
        };
        (size.width > 0. && size.height > 0.).then_some(size)
    }
}

/// Where the picture is, relative to its fitted place.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    scale: f32,
    offset: Point<Pixels>,
}

const FITTED: Place = Place {
    scale: 1.,
    offset: point(Pixels::ZERO, Pixels::ZERO),
};

impl Place {
    /// Keeps a picture of the fitted size `fit` reachable.
    fn within(mut self, fit: Size<Pixels>) -> Self {
        let most = |side: Pixels| side * ((self.scale - 1.) / 2.);
        let (x, y) = (most(fit.width), most(fit.height));
        self.offset = point(self.offset.x.clamp(-x, x), self.offset.y.clamp(-y, y));
        self
    }

    /// What is at `at`, measured from the middle of the window, stays there.
    fn zoomed(self, factor: f32, at: Point<Pixels>, fit: Size<Pixels>) -> Self {
        let scale = (self.scale * factor).clamp(1., LARGEST);
        let ratio = scale / self.scale;
        Self {
            scale,
            offset: at + (self.offset - at) * ratio,
        }
        .within(fit)
    }
}

struct Drag {
    /// The pointer less the offset of the picture.
    from: Point<Pixels>,
    moved: bool,
}

type Close = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct PictureView {
    source: Source,
    title: SharedString,
    detail: SharedString,
    place: Place,
    drag: Option<Drag>,
    named: bool,
    /// The name has been shown, so hiding it is a change to animate.
    was_named: bool,
    hide: Task<()>,
    close: Close,
}

impl PictureView {
    pub fn new(close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            source: Source::None,
            title: SharedString::default(),
            detail: SharedString::default(),
            place: FITTED,
            drag: None,
            named: false,
            was_named: false,
            hide: Task::ready(()),
            close: Rc::new(close),
        }
    }

    /// Called by the owner as it draws, so it does not ask for another frame.
    pub fn show(
        &mut self,
        source: Source,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
    ) {
        self.source = source;
        self.title = title.into();
        self.detail = detail.into();
    }

    /// Another picture takes this one's place.
    pub fn turn(&mut self, cx: &mut Context<Self>) {
        self.place = FITTED;
        self.drag = None;
        self.name(false, cx);
    }

    /// The name shows, and goes when the pointer rests unless it is `held`.
    fn name(&mut self, held: bool, cx: &mut Context<Self>) {
        self.hide = if held {
            Task::ready(())
        } else {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(NAME_STAYS).await;
                let _ = this.update(cx, |this, cx| this.unname(cx));
            })
        };
        if !self.named {
            (self.named, self.was_named) = (true, true);
            cx.notify();
        }
    }

    fn unname(&mut self, cx: &mut Context<Self>) {
        self.hide = Task::ready(());
        if std::mem::take(&mut self.named) {
            cx.notify();
        }
    }

    pub fn key(&mut self, key: &str, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(fit) = self.fit(window) else {
            return false;
        };
        let middle = Point::default();
        self.place = match key {
            "0" => FITTED,
            "+" | "=" => self.place.zoomed(1.5, middle, fit),
            "-" => self.place.zoomed(1. / 1.5, middle, fit),
            "enter" | "space" if self.place.scale > 1. => FITTED,
            "enter" | "space" => self.place.zoomed(2., middle, fit),
            "tab" => {
                self.name(false, cx);
                return false;
            }
            _ => return false,
        };
        cx.notify();
        true
    }

    /// The size that the whole picture has in this window.
    fn fit(&self, window: &Window) -> Option<Size<Pixels>> {
        let natural = self.source.size()?;
        let room = window.viewport_size();
        let scale = ((room.width.as_f32() - 64.) / natural.width)
            .min((room.height.as_f32() - 96.) / natural.height)
            .max(0.);
        Some(size(px(natural.width * scale), px(natural.height * scale)))
    }

    fn middle(window: &Window) -> Point<Pixels> {
        let room = window.viewport_size();
        point(room.width / 2., room.height / 2.)
    }

    fn picture(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let fit = self.fit(window)?;
        // A smaller window may have left the offset out of its bounds.
        let place = self.place.within(fit);
        let (width, height) = (fit.width * place.scale, fit.height * place.scale);
        let at = Self::middle(window) + place.offset - point(width / 2., height / 2.);
        let content = match &self.source {
            Source::None => return None,
            Source::Playing(view, _) => view.clone().into_any_element(),
            Source::Still(data) => img(data.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        };
        let cursor = if place.scale > 1. {
            CursorStyle::OpenHand
        } else {
            CursorStyle::PointingHand
        };
        Some(
            div()
                .id("picture")
                .role(Role::Image)
                .aria_label(format!("{}, {:.0}% zoom", self.title, place.scale * 100.))
                .absolute()
                .left(at.x)
                .top(at.y)
                .w(width)
                .h(height)
                .cursor(cursor)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.drag = (this.place.scale > 1.).then(|| Drag {
                            from: event.position - this.place.offset,
                            moved: false,
                        });
                    }),
                )
                .on_click(
                    cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        if this.drag.take().is_some_and(|drag| drag.moved) {
                            return;
                        }
                        this.place = if this.place.scale > 1. {
                            FITTED
                        } else {
                            let at = event.position() - Self::middle(window);
                            this.place.zoomed(2., at, fit)
                        };
                        cx.notify();
                    }),
                )
                .child(content)
                .into_any_element(),
        )
    }

    /// The name and details over the top of the window, always on dark.
    fn heading(&self, p: Palette, motion: MotionPreference, cx: &App) -> Option<AnyElement> {
        if !self.was_named {
            return None;
        }
        let shade = p.background;
        let heading = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .px(px(96.))
            .pt(px(12.))
            .pb(px(48.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .text_center()
            .bg(linear_gradient(
                180.,
                linear_color_stop(shade.opacity(0.95), 0.),
                linear_color_stop(shade.opacity(0.), 1.),
            ))
            .child(
                div()
                    .max_w_full()
                    .line_clamp(2)
                    .text_size(px(p.ui_size))
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .max_w_full()
                    .line_clamp(2)
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .text_color(p.muted)
                    .child(self.detail.clone()),
            );
        let named = self.named;
        if theme::motion_reduced(motion, cx.reduce_motion()) {
            return named.then(|| heading.into_any_element());
        }
        Some(
            heading
                .with_animation(
                    ("picture-name", usize::from(named)),
                    Animation::new(Duration::from_millis(theme::MOTION_FAST_MS)),
                    move |heading, shown| heading.opacity(if named { shown } else { 1. - shown }),
                )
                .into_any_element(),
        )
    }

    fn close_button(&self, p: Palette, scrim: f32) -> AnyElement {
        let close = self.close.clone();
        div()
            .id("close-picture")
            .role(Role::Button)
            .aria_label("Close")
            .tab_index(0)
            .absolute()
            .top(px(12.))
            .right(px(12.))
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(black().opacity(scrim))
            .hover(move |button| button.bg(p.hover))
            .focus_visible(move |button| button.shadow(p.focus_halo()))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                close(window, cx);
            })
            .tooltip(|window, cx| Tooltip::new("Close").build(window, cx))
            .map(|button: gpui::Stateful<Div>| {
                #[cfg(feature = "driver")]
                let button = button.key_context("DriverAttachmentClose");
                button
            })
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(16.))
                    .text_color(p.foreground),
            )
            .into_any_element()
    }
}

impl Render for PictureView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let own = Palette::current(cx);
        // The viewer is dark in both themes, over the scrim of the window.
        let (p, scrim) = (Palette::new(true, false), 0.56);
        let under = if own.dark { 0.56 } else { 0.36 };
        let preference = own.motion;
        let close = self.close.clone();
        let content = div()
            .id("picture-viewer")
            // Its motion places it relative, and everything in it is absolute.
            .size_full()
            .overflow_hidden()
            .text_color(p.foreground)
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                close(window, cx);
            })
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside {
                    this.unname(cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if !event.dragging() {
                    this.drag = None;
                    this.name(event.position.y < px(64.), cx);
                    return;
                }
                let Some(fit) = this.fit(window) else { return };
                let Some(drag) = &mut this.drag else { return };
                let offset = event.position - drag.from;
                let by = offset - this.place.offset;
                if !drag.moved && by.x.as_f32().hypot(by.y.as_f32()) < 4. {
                    return;
                }
                drag.moved = true;
                this.place = Place {
                    offset,
                    ..this.place
                }
                .within(fit);
                cx.notify();
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, window, cx| {
                cx.stop_propagation();
                this.zoom_at(1. + event.delta, event.position, window, cx);
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                cx.stop_propagation();
                let by = event.delta.pixel_delta(px(18.));
                if event.modifiers.control {
                    this.zoom_at((by.y.as_f32() * 0.01).exp(), event.position, window, cx);
                } else if let Some(fit) = this.fit(window)
                    && this.place.scale > 1.
                {
                    this.place.offset += by;
                    this.place = this.place.within(fit);
                    cx.notify();
                }
            }))
            .children(self.picture(window, cx))
            .children(self.heading(p, preference, cx))
            .child(self.close_button(p, scrim));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(black().opacity(1. - (1. - under) * (1. - scrim)))
            .child(motion::dialog("picture-arrives", content, preference, cx))
    }
}

impl PictureView {
    fn zoom_at(&mut self, factor: f32, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if let Some(fit) = self.fit(window) {
            self.place = self.place.zoomed(factor, at - Self::middle(window), fit);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zoomed_picture_keeps_the_pressed_point_and_its_edges() {
        let fit = size(px(400.), px(200.));
        let pressed = point(px(100.), px(-40.));
        let near = FITTED.zoomed(2., pressed, fit);
        // The pressed point of the picture was 100 from its middle and is 200 now.
        assert_eq!(near.offset + pressed * 2., pressed);
        // No drag or zoom brings an edge inside the fitted picture.
        let far = Place {
            offset: point(px(900.), px(-900.)),
            ..near
        }
        .within(fit);
        assert_eq!(far.offset, point(px(200.), px(-100.)));
        assert_eq!(far.zoomed(0.1, pressed, fit), FITTED);
        assert_eq!(far.zoomed(99., pressed, fit).scale, LARGEST);
    }
}
