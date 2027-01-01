//! The changed lines of one file in one scrolled box, as the beta and the
//! Changes panel draw them. A long patch lays out only its rows in sight.
use super::*;
use gpui::{ContentMask, ListAlignment};
use gpui_component::scroll::ScrollableElement as _;
use std::{cell::Cell, ops::Range, rc::Rc};

/// The beta's `max-h-72`.
const HEIGHT: f32 = 288.;
/// Fewer rows than this fit without a list, so the box can be lower.
const LONG: usize = 18;
const RADIUS: f32 = 12.;

struct Line {
    /// '…' stands for the lines between two hunks.
    sign: char,
    number: u64,
    text: Range<usize>,
}

enum Scroll {
    Short(ScrollHandle),
    Long(ListState),
}

impl Scroll {
    fn offset(&self) -> Point<Pixels> {
        match self {
            // A handle keeps the raw distance until the next layout limits it.
            Self::Short(handle) => {
                let y = handle.offset().y;
                point(px(0.), y.clamp(-handle.max_offset().y.max(px(0.)), px(0.)))
            }
            Self::Long(list) => list.scroll_px_offset_for_scrollbar(),
        }
    }

    fn max(&self) -> Point<Pixels> {
        match self {
            Self::Short(handle) => handle.max_offset(),
            Self::Long(list) => list.max_offset_for_scrollbar(),
        }
    }

    fn set(&self, offset: Point<Pixels>) {
        match self {
            Self::Short(handle) => handle.set_offset(offset),
            Self::Long(list) => list.set_offset_from_scrollbar(offset),
        }
    }
}

/// An open patch. It lives as long as it is open and its row is mounted.
pub(super) struct Lines {
    text: SharedString,
    lines: Vec<Line>,
    digits: usize,
    scroll: Scroll,
    focus: FocusHandle,
    /// The rounded box, for the colors painted inside it.
    frame: Cell<Bounds<Pixels>>,
    offset: Cell<Pixels>,
}

impl Lines {
    pub(super) fn new(kind: &str, diff: &str, cx: &mut App) -> Self {
        let mut lines = Vec::new();
        display::scan_diff(kind, diff, |sign, number, text| {
            let start = match sign {
                '…' => 0,
                _ => text.as_ptr() as usize - diff.as_ptr() as usize,
            };
            lines.push(Line {
                sign,
                number,
                text: start..start + text.len(),
            });
        });
        let last = lines.iter().map(|line| line.number).max().unwrap_or(0);
        Self {
            text: diff.to_owned().into(),
            digits: last.to_string().len(),
            scroll: if lines.len() < LONG {
                Scroll::Short(ScrollHandle::new())
            } else {
                Scroll::Long(ListState::new(lines.len(), ListAlignment::Top, px(40.)))
            },
            lines,
            focus: cx.focus_handle().tab_stop(true),
            frame: Cell::default(),
            offset: Cell::default(),
        }
    }

    /// The color of one cell. Clipping is square, so a cell at a corner would
    /// stick out of the rounded box. Each paints its part of the whole box.
    fn wash(self: &Rc<Self>, color: Hsla) -> impl IntoElement + use<> {
        let this = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_quad(gpui::fill(this.frame.get(), color).corner_radii(px(RADIUS)));
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn row(self: &Rc<Self>, at: usize, gutter: Pixels, p: Palette) -> AnyElement {
        #[cfg(test)]
        DRAWN.with_borrow_mut(|rows| rows.insert(at));
        let line = &self.lines[at];
        let number = div().relative().flex_none().w(gutter);
        if line.sign == '…' {
            return div()
                .id(("lines-not-shown", at))
                .aria_label("Lines not shown")
                .flex()
                .w_full()
                .child(number.text_center().text_color(faint(p)).child("⋯"))
                .into_any_element();
        }
        let washes = match line.sign {
            '+' => Some(p.diff_added_wash()),
            '-' => Some(p.diff_removed_wash()),
            _ => None,
        };
        let ink = if washes.is_some() {
            p.foreground
        } else {
            faint(p)
        };
        let text = SharedString::from(self.text[line.text.clone()].to_owned());
        div()
            .flex()
            .w_full()
            .min_h(line_height(p))
            .child(
                number
                    .pr(px(8.))
                    .text_right()
                    .text_color(ink)
                    .children(washes.map(|(_, color)| self.wash(color)))
                    .child(div().relative().child(line.number.to_string())),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .children(washes.map(|(color, _)| self.wash(color)))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(px(16.))
                            .pl(px(4.))
                            .children(washes.is_some().then(|| line.sign.to_string())),
                    )
                    .child(div().relative().flex_1().min_w_0().pr(px(12.)).child(
                        gpui_base::SelectableText::new(("diff-text", at), text).in_paint_order(),
                    )),
            )
            .into_any_element()
    }

    pub(super) fn draw(
        self: &Rc<Self>,
        id: String,
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let mono = crate::scene::mono_font_family(cx);
        let size = px(p.code_size);
        let text = window.text_system();
        let digit = text
            .ch_advance(text.resolve_font(&gpui::font(mono.clone())), size)
            .unwrap_or(size * 0.6);
        let gutter = digit * (self.digits + 2) as f32;
        let content = match &self.scroll {
            Scroll::Short(handle) => div()
                .relative()
                .child(
                    div()
                        .id("rows")
                        .max_h(px(HEIGHT))
                        .overflow_y_scroll()
                        .track_scroll(handle)
                        .children((0..self.lines.len()).map(|at| self.row(at, gutter, p))),
                )
                .vertical_scrollbar(handle)
                .into_any_element(),
            Scroll::Long(rows) => {
                let this = self.clone();
                div()
                    .relative()
                    .h(px(HEIGHT))
                    .child(list(rows.clone(), move |at, _, _| this.row(at, gutter, p)).size_full())
                    .vertical_scrollbar(rows)
                    .into_any_element()
            }
        };
        #[cfg(test)]
        SHOWN.set(Some(self.clone()));
        let (frame, wheel, keys) = (self.clone(), self.clone(), self.clone());
        let shown = self.focus.is_focused(window) && window.last_input_was_keyboard();
        div()
            .id(id)
            .role(Role::Region)
            .aria_label("Changed lines")
            .track_focus(&self.focus)
            .relative()
            .w_full()
            .rounded(px(RADIUS))
            .overflow_hidden()
            .bg(p.code)
            .py(px(4.))
            .font_family(mono)
            .text_size(size)
            .line_height(line_height(p))
            .text_color(p.code_text())
            .child(content)
            // After the rows, so that their list knows its width.
            .child(
                canvas(
                    move |bounds, _, _| {
                        let last = frame.frame.replace(bounds);
                        // A list forgets its heights with its width. Without a
                        // guess a fast wheel stops at the last row it measured.
                        if last.size.width != bounds.size.width
                            && let Scroll::Long(rows) = &frame.scroll
                        {
                            let _ = rows.clone().with_uniform_item_height(line_height(p));
                        }
                        frame.offset.set(frame.scroll.offset().y);
                    },
                    |_, _, _, _| (),
                )
                .absolute()
                .inset_0(),
            )
            .on_scroll(move |_, _, cx| {
                // At its edge the wheel belongs to the transcript around it.
                let now = wheel.scroll.offset().y;
                if wheel.offset.replace(now) != now {
                    cx.stop_propagation();
                }
            })
            .on_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
                if !keys.focus.is_focused(w) || event.keystroke.modifiers.modified() {
                    return;
                }
                let offset = keys.scroll.offset();
                let next = bytebite_code_native::reading::scroll_target(
                    &event.keystroke.key,
                    offset,
                    keys.scroll.max(),
                    px(HEIGHT),
                );
                if next != offset {
                    keys.scroll.set(next);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .when(shown, |area| {
                area.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(RADIUS))
                        .border_2()
                        .border_color(p.ring),
                )
            })
            .into_any_element()
    }
}

fn line_height(p: Palette) -> Pixels {
    px((p.code_size * 16. / 12.).round())
}

#[cfg(test)]
thread_local! {
    /// The open patch and the rows it has drawn, for the window tests.
    pub(super) static SHOWN: std::cell::RefCell<Option<Rc<Lines>>> = const { std::cell::RefCell::new(None) };
    pub(super) static DRAWN: std::cell::RefCell<std::collections::BTreeSet<usize>> = const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
impl Lines {
    pub(super) fn place(&self) -> Bounds<Pixels> {
        self.frame.get()
    }
}
