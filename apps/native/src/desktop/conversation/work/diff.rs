//! The changed lines of one file in one scrolled box, drawn as Files draws
//! them. A long patch lays out only its rows in sight.
use super::*;
use bytebite_code_native::inspector::code::{Change, Code, Look, line_height};
use gpui::ListAlignment;
use gpui_component::scroll::ScrollableElement as _;
use std::{cell::Cell, rc::Rc};

const HEIGHT: f32 = 320.;
/// Fewer rows than this fit without a list, so the box can be lower.
const LONG: usize = 18;
const RADIUS: f32 = 12.;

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
    code: Code,
    scroll: Scroll,
    focus: FocusHandle,
    frame: Cell<Bounds<Pixels>>,
    offset: Cell<Pixels>,
}

impl Lines {
    pub(super) fn new(path: &str, kind: &str, diff: &str, cx: &mut App) -> Self {
        let mut lines = Vec::new();
        display::scan_diff(kind, diff, |sign, number, text| {
            let start = match sign {
                // This one is no slice of the diff.
                '…' => 0,
                _ => text.as_ptr() as usize - diff.as_ptr() as usize,
            };
            lines.push((sign, number, start..start + text.len()));
        });
        let code = Code::new(
            path,
            lines.into_iter().map(|(sign, number, text)| {
                let number = u32::try_from(number).ok();
                let change = match sign {
                    '…' => return None,
                    '+' => Some(Change::Added),
                    '-' => Some(Change::Removed),
                    _ => None,
                };
                // A removed line is not in the file any more.
                let number = number.filter(|_| sign != '-');
                Some((diff[text].trim_end_matches('\r'), number, change))
            }),
        );
        Self {
            scroll: if code.lines.len() < LONG {
                Scroll::Short(ScrollHandle::new())
            } else {
                Scroll::Long(ListState::new(
                    code.lines.len(),
                    ListAlignment::Top,
                    px(40.),
                ))
            },
            code,
            focus: cx.focus_handle().tab_stop(true),
            frame: Cell::default(),
            offset: Cell::default(),
        }
    }

    fn row(self: &Rc<Self>, at: usize, look: Look) -> AnyElement {
        #[cfg(test)]
        DRAWN.with_borrow_mut(|rows| rows.insert(at));
        self.code
            .row(at, ("diff-text", at), look)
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
        let look = Look {
            p,
            gutter: self.code.gutter(digit),
            wrap: true,
            tinted: true,
            marked: false,
        };
        let content = match &self.scroll {
            Scroll::Short(handle) => div()
                .relative()
                .child(
                    div()
                        .id("rows")
                        .max_h(px(HEIGHT))
                        .overflow_y_scroll()
                        .track_scroll(handle)
                        .children((0..self.code.lines.len()).map(|at| self.row(at, look))),
                )
                .vertical_scrollbar(handle)
                .into_any_element(),
            Scroll::Long(rows) => {
                let this = self.clone();
                div()
                    .relative()
                    .h(px(HEIGHT))
                    .child(list(rows.clone(), move |at, _, _| this.row(at, look)).size_full())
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
            .py(px(8.))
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
