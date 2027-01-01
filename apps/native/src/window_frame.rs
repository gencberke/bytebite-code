//! On Windows and Linux the app draws Minimize, Maximize and Close itself, in
//! the window's upper right corner and as tall as the top rows. They belong to
//! the window, so they stand above every page and dialog.

use crate::theme::Palette;
use gpui::{
    AnyElement, App, CursorStyle, Decorations, Div, Hsla, MouseButton, ResizeEdge, Role, Window,
    WindowControlArea, deferred, div, prelude::*, px, rgb, svg, white,
};
use std::rc::Rc;

/// What a top row leaves free at its end, beside its own 8 px.
pub const ROOM: f32 = 128.;
const HEIGHT: f32 = 36.;
const BUTTON: f32 = 44.;
/// How far into the window its edges can be dragged.
const GRIP: f32 = 5.;
const CORNER: f32 = 8.;

#[cfg(feature = "driver")]
thread_local! {
    /// Lets a test on macOS see the frame.
    pub static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Without client decorations, the Linux desktop still draws its own bar.
pub fn is_drawn(window: &Window) -> bool {
    #[cfg(feature = "driver")]
    if FORCED.get() {
        return true;
    }
    cfg!(target_os = "windows")
        || cfg!(target_os = "linux")
            && matches!(window.window_decorations(), Decorations::Client { .. })
}

/// The free end of a top row that reaches the window's upper right corner.
pub fn room(window: &Window) -> f32 {
    if is_drawn(window) { ROOM } else { 0. }
}

type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// Lays the frame over the content of the window.
pub fn over(
    content: AnyElement,
    p: Palette,
    close: impl Fn(&mut Window, &mut App) + 'static,
    window: &Window,
) -> AnyElement {
    if !is_drawn(window) {
        return content;
    }
    let frame = div()
        .absolute()
        .inset_0()
        .child(controls(p, Rc::new(close), window))
        .when(cfg!(target_os = "linux"), |frame| {
            frame.children(grips(window))
        });
    div()
        .relative()
        .size_full()
        .child(content)
        .child(deferred(frame).with_priority(gpui_base::TOP_PRIORITY + 2))
        .into_any_element()
}

fn controls(p: Palette, close: Press, window: &Window) -> Div {
    let active = window.is_window_active();
    let color = if active { p.foreground } else { p.muted };
    let supported = window.window_controls();
    let (maximize, glyph) = if window.is_maximized() {
        ("Restore", "caption-restore")
    } else {
        ("Maximize", "caption-maximize")
    };
    let on_danger: Hsla = if p.dark {
        rgb(0x450a0a).into()
    } else {
        white()
    };
    div()
        .absolute()
        .top_0()
        .right_0()
        .flex()
        .when(supported.minimize, |group| {
            group.child(
                button(
                    "window-minimize",
                    "Minimize",
                    "caption-minimize",
                    WindowControlArea::Min,
                    color,
                    p,
                    |window, _| window.minimize_window(),
                )
                .hover(move |style| style.bg(p.hover))
                .active(move |style| style.bg(p.pressed)),
            )
        })
        .when(supported.maximize, |group| {
            group.child(
                button(
                    "window-maximize",
                    maximize,
                    glyph,
                    WindowControlArea::Max,
                    color,
                    p,
                    |window, _| window.zoom_window(),
                )
                .hover(move |style| style.bg(p.hover))
                .active(move |style| style.bg(p.pressed)),
            )
        })
        .child(
            button(
                "window-close",
                "Close window",
                "caption-close",
                WindowControlArea::Close,
                color,
                p,
                move |window, cx| close(window, cx),
            )
            .group("window-close")
            .hover(move |style| style.bg(p.danger))
            .active(move |style| style.bg(p.danger.opacity(0.8)))
            // An icon does not take the color of the button around it.
            .child(
                icon("caption-close", on_danger)
                    .absolute()
                    .left(px((BUTTON - 10.) / 2.))
                    .top(px((HEIGHT - 10.) / 2.))
                    .opacity(0.)
                    .group_hover("window-close", |style| style.opacity(1.)),
            ),
        )
}

fn icon(name: &'static str, color: Hsla) -> gpui::Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(10.))
        .flex_none()
        .text_color(color)
}

fn button(
    id: &'static str,
    label: &'static str,
    glyph: &'static str,
    area: WindowControlArea,
    color: Hsla,
    p: Palette,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .relative()
        .w(px(BUTTON))
        .h(px(HEIGHT))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        // The row below moves the window, and Windows asks for the first area at a point.
        .occlude()
        .window_control_area(area)
        .focus_visible(move |style| style.shadow(p.focus_ring()))
        // A press keeps the focus where it was.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(move |event, window, cx| {
            // Windows acts on the area itself, which is also what opens its Snap layouts.
            if !cfg!(target_os = "windows") || event.is_keyboard() {
                press(window, cx);
            }
        })
        .child(icon(glyph, color))
}

/// A Linux window without the desktop's frame has to offer its edges itself.
fn grips(window: &Window) -> Vec<Div> {
    use ResizeEdge::*;
    let Decorations::Client { tiling } = window.window_decorations() else {
        return Vec::new();
    };
    if window.is_maximized() || window.is_fullscreen() || !window.is_resizable() {
        return Vec::new();
    }
    [
        Top,
        Right,
        Bottom,
        Left,
        TopLeft,
        TopRight,
        BottomLeft,
        BottomRight,
    ]
    .into_iter()
    .filter(|edge| {
        let (top, bottom) = (!tiling.top, !tiling.bottom);
        let (left, right) = (!tiling.left, !tiling.right);
        match edge {
            Top => top,
            Bottom => bottom,
            Left => left,
            Right => right,
            TopLeft => top && left,
            TopRight => top && right,
            BottomLeft => bottom && left,
            BottomRight => bottom && right,
        }
    })
    .map(grip)
    .collect()
}

fn grip(edge: ResizeEdge) -> Div {
    use ResizeEdge::*;
    let (wide, corner) = (px(GRIP), px(CORNER));
    let zone = div()
        .absolute()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.start_window_resize(edge);
        });
    let bend = |zone: Div| zone.size(corner);
    match edge {
        Top => zone.top_0().left(corner).right(corner).h(wide),
        Bottom => zone.bottom_0().left(corner).right(corner).h(wide),
        Left => zone.left_0().top(corner).bottom(corner).w(wide),
        Right => zone.right_0().top(corner).bottom(corner).w(wide),
        TopLeft => bend(zone).top_0().left_0(),
        TopRight => bend(zone).top_0().right_0(),
        BottomLeft => bend(zone).bottom_0().left_0(),
        BottomRight => bend(zone).bottom_0().right_0(),
    }
    .cursor(match edge {
        Top | Bottom => CursorStyle::ResizeUpDown,
        Left | Right => CursorStyle::ResizeLeftRight,
        TopLeft | BottomRight => CursorStyle::ResizeUpLeftDownRight,
        TopRight | BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    })
}
