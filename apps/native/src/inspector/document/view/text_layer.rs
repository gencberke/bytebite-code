//! Overlay the existing image. The same transform handles scrolling, zoom
//! and the letterboxing of unusually wide pages.
use super::super::selection::{Cursor, Selection, boundary, selected_text};
use super::{Frame, View};
use gpui::{
    Bounds, Context, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    Window, canvas, div, fill, point, prelude::*, px, size,
};
use gpui_component::ActiveTheme;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
struct Transform {
    origin: Point<Pixels>,
    scale: f32,
}

impl Transform {
    fn fit(bounds: Bounds<Pixels>, width: f32, height: f32) -> Self {
        let scale =
            (f32::from(bounds.size.width) / width).min(f32::from(bounds.size.height) / height);
        Self {
            origin: bounds.origin
                + point(
                    (bounds.size.width - px(width * scale)) * 0.5,
                    (bounds.size.height - px(height * scale)) * 0.5,
                ),
            scale,
        }
    }

    fn cursor(
        &self,
        p: Point<Pixels>,
        frame: &Frame,
        page: usize,
        dragging: bool,
    ) -> Option<Cursor> {
        if self.scale <= 0. {
            return None;
        }
        let delta = p - self.origin;
        boundary(
            &frame.glyphs,
            f32::from(delta.x) / self.scale,
            f32::from(delta.y) / self.scale,
            dragging,
        )
        .map(|index| Cursor { page, index })
    }

    fn rect(&self, [l, t, r, b]: [f32; 4]) -> Bounds<Pixels> {
        Bounds::new(
            self.origin + point(px(l * self.scale), px(t * self.scale)),
            size(px((r - l) * self.scale), px((b - t) * self.scale)),
        )
    }
}

impl View {
    pub(super) fn finish_selection(&mut self) {
        if let Some(s) = &mut self.selection {
            s.dragging = false;
        }
    }

    pub(super) fn copy_selection(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        let command = if cfg!(target_os = "macos") {
            mods.platform && !mods.control
        } else {
            mods.control && !mods.platform
        };
        if !self.text_focus.is_focused(window)
            || !command
            || mods.alt
            || mods.shift
            || event.keystroke.key != "c"
        {
            return;
        }
        cx.stop_propagation();
        if event.is_held {
            return;
        }
        let Some(selection) = &self.selection else {
            return;
        };
        let (start, end) = selection.ordered();
        let mut result = String::new();
        for page in start.page..=end.page {
            // Do not copy a partial range across unloaded or evicted pages.
            let Some(frame) = self.frames.get(&page) else {
                return;
            };
            let glyphs = &frame.glyphs[selection.range(page, frame.glyphs.len())];
            if glyphs.is_empty() {
                continue;
            }
            if !result.is_empty() {
                result.push('\n');
            }
            result.push_str(&selected_text(glyphs));
        }
        if !result.is_empty() {
            crate::clipboard::write(result, cx);
        }
    }

    pub(super) fn text_layer(
        &self,
        index: usize,
        frame: &Frame,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let position = Rc::new(Cell::new(None::<Transform>));
        let measured = position.clone();
        let down = position.clone();
        let glyphs = frame.glyphs.clone();
        let range = self
            .selection
            .as_ref()
            .map(|s| s.range(index, glyphs.len()))
            .unwrap_or_default();
        let width = frame.width as f32;
        let height = frame.height as f32;
        let paint = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let transform = Transform::fit(bounds, width, height);
                measured.set(Some(transform));
                let color = cx.theme().selection;
                for glyph in &glyphs[range] {
                    window.paint_quad(fill(transform.rect(glyph.bounds), color));
                }
            },
        )
        .size_full();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let Some(frame) = this.frames.get(&index) else {
                        return;
                    };
                    this.selection = down
                        .get()
                        .and_then(|t| t.cursor(event.position, frame, index, false))
                        .map(|cursor| Selection {
                            start: cursor,
                            end: cursor,
                            dragging: true,
                        });
                    this.text_focus.focus(window, cx);
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                let Some(s) = this.selection.as_mut().filter(|s| s.dragging) else {
                    return;
                };
                let Some(frame) = this.frames.get(&index) else {
                    return;
                };
                if let Some(end) = position
                    .get()
                    .and_then(|t| t.cursor(event.position, frame, index, true))
                    && end != s.end
                {
                    s.end = end;
                    cx.notify();
                }
            }))
            .child(paint)
    }
}
