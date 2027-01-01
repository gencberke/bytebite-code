//! The Changes tab as the beta draws it: one scrolling list with a section per
//! file. Only sections in sight are built, and a diff only its rows in sight.
use super::{
    Listing,
    patch::{Kind, Tone, UNREADABLE},
    sections::{Body, Item, Scroll, VISIBLE_ROWS},
};
use crate::tooltip::Tooltip;
use crate::{
    inspector::{
        Inspector, Location,
        tabs::strip::{control, glyph},
        viewer,
    },
    theme::Palette,
};
use bytebite_code_contracts::{
    WorkspaceChangeKind as Change, WorkspacePatchAvailability as Availability,
};
use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, FontWeight, Hsla,
    ListHorizontalSizingBehavior, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Role, SharedString, Stateful, Window, accesskit::Toggled, canvas, div, fill,
    prelude::*, px, uniform_list,
};
use gpui_base::SelectableText;
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use std::{cell::Cell, rc::Rc};

/// The beta's `max-h-72` around one diff.
const DIFF_HEIGHT: f32 = 288.;

const RADIUS: f32 = 12.;

/// The color of one cell. Clipping is square, so a cell at a corner would stick
/// out of the rounded box. Each cell paints its part of the whole box instead.
fn wash(frame: &Rc<Cell<Bounds<Pixels>>>, color: Hsla) -> impl IntoElement + use<> {
    let frame = frame.clone();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                window.paint_quad(fill(frame.get(), color).corner_radii(px(RADIUS)));
            });
        },
    )
    .absolute()
    .inset_0()
}

/// How a row is laid out in its diff box.
#[derive(Clone, Copy)]
struct Layout {
    gutter: Pixels,
    wrap: bool,
    /// How far the code is moved sideways. The gutter stays.
    aside: Pixels,
}

/// "+12 −3" in the diff colors. A zero side is left out.
pub fn change_counts(additions: u64, deletions: u64, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .text_size(px((p.ui_size - 2.).max(10.)))
        .when(additions > 0, |el| {
            el.child(
                div()
                    .text_color(p.diff_added())
                    .child(format!("+{additions}")),
            )
        })
        .when(deletions > 0, |el| {
            el.child(
                div()
                    .text_color(p.diff_removed())
                    .child(format!("−{deletions}")),
            )
        })
}

fn icon_button(
    id: impl Into<ElementId>,
    (icon, tone): (&'static str, Hsla),
    label: impl Into<SharedString>,
    tooltip: impl Into<SharedString>,
    p: Palette,
    cx: &Context<Inspector>,
    handler: impl Fn(&mut Inspector, &mut Window, &mut Context<Inspector>) + 'static,
) -> Stateful<Div> {
    let tooltip = tooltip.into();
    control(id, label, p, cx, move |_, this, w, cx| handler(this, w, cx))
        .size(px(24.))
        .child(glyph(icon, 14., tone))
        .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
}

fn message() -> Div {
    div()
        .flex()
        .flex_1()
        .min_h(px(160.))
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px(px(24.))
        .text_center()
}

fn line_height(p: Palette) -> Pixels {
    px((p.code_size * 16. / 12.).round())
}

fn split_path(path: &str) -> (&str, &str) {
    path.rsplit_once('/')
        .map_or((path, ""), |(folder, name)| (name, folder))
}

impl Inspector {
    pub(in crate::inspector) fn changes_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        let listing = &self.screen.page.changes;
        let quiet = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .text_color(p.muted);
        if let Some(error) = self.error.clone() {
            return quiet.child(
                message()
                    .child(glyph("exclamation-mark-circle", 16., p.danger))
                    .child(div().min_w_0().child(error))
                    .child(
                        control("retry-changes", "Retry", p, cx, |_, this, w, cx| {
                            if !this.loading {
                                this.reload(w, cx);
                            }
                        })
                        .h(px(28.))
                        .px(px(10.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.foreground)
                        .child("Retry"),
                    ),
            );
        }
        if self.screen.page.title.is_empty() {
            return quiet.child(
                message()
                    .child(glyph("clock", 16., p.muted))
                    .child("Loading changes"),
            );
        }
        if let Some(reason) = self.screen.page.rows.first() {
            return quiet.child(message().child(reason.text.clone()));
        }
        let status = |text: &str| {
            div()
                .flex_none()
                .px(px(12.))
                .py(px(8.))
                .text_size(px((p.ui_size - 2.).max(10.)))
                .line_height(px(16.))
                .child(text.to_owned())
        };
        let notice = &self.screen.page.notice;
        let panel = quiet
            .when(listing.truncated, |panel| {
                panel.child(status(
                    "Showing the first 200 change entries. More changes are outside this preview.",
                ))
            })
            .when(!notice.is_empty(), |panel| panel.child(status(notice)));
        let Some(list) = self.screen.changes.drawn(cx) else {
            return panel.child(message().child("No changes to display"));
        };
        if self.screen.changes.focus_moved(window, cx) {
            let weak = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |this, cx| this.reveal_focused_section(window, cx));
            });
        }
        panel.child(viewer::scroll_area(
            gpui::list(
                list.clone(),
                cx.processor(|this, index: usize, window, cx| this.change_item(index, window, cx)),
            )
            .size_full()
            .px(px(12.))
            .pb(px(16.)),
            &list,
        ))
    }

    fn reveal_focused_section(&self, window: &Window, cx: &mut Context<Self>) {
        let changes = &self.screen.changes;
        let count = self.screen.page.changes.files.len();
        let focused = (0..count).find(|index| {
            changes
                .focus(*index)
                .is_some_and(|focus| focus.contains_focused(window, cx))
        });
        if let Some(index) = focused {
            changes.reveal(index);
            cx.notify();
        }
    }

    fn change_item(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = Palette::current(cx);
        match self.screen.changes.items.get(index) {
            Some(Item::Summary) => self.changes_summary_rows(p, cx).into_any_element(),
            Some(Item::Layer(heading)) => div()
                .w_full()
                .h(px(24.))
                .flex()
                .items_center()
                .px(px(4.))
                .pt(px(8.))
                .text_size(px((p.ui_size - 2.).max(10.)))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .child(*heading)
                .into_any_element(),
            Some(Item::File(file)) => self.change_section(*file, p, window, cx),
            None => div().into_any_element(),
        }
    }

    fn changes_summary_rows(&self, p: Palette, cx: &Context<Self>) -> Div {
        let listing = &self.screen.page.changes;
        let collapsed = self.screen.changes.all_folded();
        let wrap = self.screen.wrap;
        let fold = if collapsed {
            "Expand all"
        } else {
            "Collapse all"
        };
        let small = px((p.ui_size - 2.).max(10.));
        let wrap_button = icon_button(
            "wrap-changes",
            ("text-wrap", if wrap { p.foreground } else { p.muted }),
            if wrap {
                "Do not wrap lines"
            } else {
                "Wrap lines"
            },
            if wrap {
                "Do not wrap lines"
            } else {
                "Wrap lines"
            },
            p,
            cx,
            |this, _, cx| {
                this.screen.wrap = !this.screen.wrap;
                this.screen.changes.rewrap(this.screen.wrap);
                cx.notify();
            },
        )
        .aria_toggled(if wrap { Toggled::True } else { Toggled::False })
        .when(wrap, |button| button.bg(p.hover));
        div()
            .w_full()
            .flex()
            .flex_col()
            .px(px(4.))
            .pt(px(12.))
            .pb(px(16.))
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(p.ui_size + 1.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.foreground)
                            .child("Uncommitted changes"),
                    )
                    .child(
                        control("fold-changes", fold, p, cx, |_, this, _, cx| {
                            this.screen.changes.toggle_all();
                            cx.notify();
                        })
                        .h(px(24.))
                        .px(px(8.))
                        .text_size(small)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.muted)
                        .child(fold),
                    )
                    .child(wrap_button),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(small)
                    .line_height(px(16.))
                    .text_color(p.muted)
                    .when(listing.branch.is_some(), |row| {
                        row.child(glyph("branch", 14., p.muted))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .children(listing.branch.clone()),
                    )
                    .child(div().flex_none().child(listing.label()))
                    .children(
                        listing
                            .totals()
                            .map(|(added, removed)| change_counts(added, removed, p)),
                    ),
            )
    }

    fn change_section(
        &mut self,
        index: usize,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(file) = self.screen.page.changes.files.get(index).cloned() else {
            return div().into_any_element();
        };
        let expanded = self.screen.changes.expanded(index);
        // Everything in a section is named by its file, not by its row, so the
        // focus stays on the same file when a refresh moves it.
        let id = self.screen.changes.id(index);
        let ready = file.availability == Availability::Ready;
        let (name, folder) = split_path(&file.path);
        let (letter, change, tone) = match file.change {
            Change::Added => ("A", "Added", p.git_added()),
            Change::Modified => ("M", "Modified", p.git_modified()),
            Change::Deleted => ("D", "Deleted", p.git_deleted()),
        };
        let generation = self.generation;
        let layer = super::layer(&file.layer);
        let heading = control(
            "change-section",
            format!(
                "{change} {}, {layer}{}",
                file.path,
                if ready {
                    format!(", {} added, {} removed", file.additions, file.deletions)
                } else {
                    String::new()
                }
            ),
            p,
            cx,
            move |_, this, _, cx| {
                if this.generation == generation {
                    this.screen.changes.toggle(index);
                    cx.notify();
                }
            },
        )
        .aria_expanded(expanded)
        .justify_start()
        .flex_1()
        .min_w_0()
        .h(px(36.))
        .px(px(4.))
        .gap(px(8.))
        .child(glyph(
            if expanded {
                "chevron-down-md"
            } else {
                "chevron-right-md"
            },
            16.,
            p.muted,
        ))
        .child(
            div()
                .w(px(12.))
                .flex_none()
                .font_family(crate::scene::mono_font_family(cx))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tone)
                .child(letter),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.foreground)
                .child(name.to_owned()),
        )
        .child(div().flex_1().min_w_0().truncate().child(folder.to_owned()))
        .when(ready, |row| {
            row.child(change_counts(
                file.additions.into(),
                file.deletions.into(),
                p,
            ))
        });
        let mut row = div().flex().items_center().gap(px(4.)).child(heading);
        if ready && file.patch.is_some() && self.can_comment() {
            let commented = file.clone();
            row = row.child(icon_button(
                "change-comment",
                ("chat", p.muted),
                format!("Comment on a line in {} ({layer})", file.path),
                "Comment on a line",
                p,
                cx,
                move |this, window, cx| {
                    if this.generation != generation {
                        return;
                    }
                    // The one being written shows again.
                    cx.notify();
                    if this.editor.is_some() {
                        return;
                    }
                    // Pressing a button gives it the focus.
                    let back = window
                        .focused(cx)
                        .or_else(|| this.screen.changes.focus(index).cloned());
                    if let Some(back) = back {
                        this.write_comment(commented.clone(), None, back, window, cx);
                    }
                },
            ));
        }
        let opened = file.path.clone();
        row = row.child(icon_button(
            "change-open",
            ("file-document", p.muted),
            format!("Open {name}"),
            format!("Open {name}"),
            p,
            cx,
            move |this, window, cx| {
                if this.generation == generation {
                    this.open(
                        Location::File {
                            path: opened.clone(),
                            line: None,
                            column: None,
                            end_line: None,
                        },
                        window,
                        cx,
                    );
                }
            },
        ));
        if file.patch.is_some() {
            let copied = self.copied.as_ref().filter(|copied| copied.0 == *id);
            let (icon, label) = match copied {
                Some((_, true, _)) => (("check-lg", p.success), "Copied"),
                Some((_, false, _)) => (("copy", p.chat_faint()), "Copy failed"),
                None => (("copy", p.chat_faint()), "Copy diff"),
            };
            row = row.child(
                icon_button(
                    "change-copy",
                    icon,
                    label,
                    label,
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.generation == generation {
                            this.copy_diff(index, cx);
                        }
                    },
                )
                .mr(px(4.)),
            );
        }
        let text = |text: &str| {
            div()
                .p(px(12.))
                .text_size(px((p.ui_size - 2.).max(10.)))
                .line_height(px(16.))
                .child(text.to_owned())
                .into_any_element()
        };
        let body = expanded.then(|| match file.availability {
            Availability::Binary => text("Binary file changed. A line diff is not available."),
            Availability::Ready if file.patch.is_none() => text("No line changes to show."),
            Availability::Ready => {
                let wrap = self.screen.wrap;
                let body = self.screen.changes.mount(index, &file, wrap, cx);
                body.painted();
                self.diff_box(index, p, window, cx)
            }
            _ => text(file.message.as_deref().unwrap_or("Line diff unavailable.")),
        });
        div()
            .id(id)
            .when_some(self.screen.changes.focus(index), |section, focus| {
                section.track_focus(focus)
            })
            .w_full()
            .pb(px(8.))
            .text_color(p.muted)
            .child(row)
            .children(body)
            .into_any_element()
    }

    fn diff_box(
        &self,
        file: usize,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(body) = self.screen.changes.bodies.get(&file) else {
            return div().into_any_element();
        };
        let mono = crate::scene::mono_font_family(cx);
        let size = px(p.code_size);
        let digit = window
            .text_system()
            .ch_advance(
                window.text_system().resolve_font(&gpui::font(mono.clone())),
                size,
            )
            .unwrap_or(size * 0.6);
        let commentable = self.can_comment();
        // Room for the comment button beside the number, as in the beta.
        let gutter = digit * (body.diff.digits + 2) as f32 + px(if commentable { 20. } else { 0. });
        let rows = body.diff.lines.len();
        let fixed = Layout {
            gutter,
            wrap: true,
            aside: px(0.),
        };
        let content = if rows == 0 {
            div()
                .px(px(12.))
                .py(px(8.))
                .text_color(p.muted)
                .child(UNREADABLE)
                .into_any_element()
        } else {
            let tall = rows >= VISIBLE_ROWS;
            match &body.scroll {
                Scroll::Short(handle) => div()
                    .relative()
                    .child(
                        div()
                            .id(("diff-rows", file))
                            .max_h(px(DIFF_HEIGHT))
                            .overflow_y_scroll()
                            .track_scroll(handle)
                            .children(
                                (0..rows)
                                    .map(|line| self.diff_line(body, file, line, fixed, p, cx)),
                            ),
                    )
                    .vertical_scrollbar(handle)
                    .into_any_element(),
                Scroll::Wrapped(list) => div()
                    .relative()
                    .h(px(DIFF_HEIGHT))
                    .child(
                        gpui::list(
                            list.clone(),
                            cx.processor(move |this, line: usize, _, cx| {
                                this.mounted_line(file, line, fixed, p, cx)
                            }),
                        )
                        .size_full(),
                    )
                    .vertical_scrollbar(list)
                    .into_any_element(),
                Scroll::Flat(handle) => {
                    let sideways = handle.0.borrow().base_handle.clone();
                    div()
                        .relative()
                        .h(if tall {
                            px(DIFF_HEIGHT)
                        } else {
                            line_height(p) * rows as f32
                        })
                        .max_h(px(DIFF_HEIGHT))
                        .child(
                            uniform_list(
                                ("diff-lines", file),
                                rows,
                                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                                    let moved = Layout {
                                        gutter,
                                        wrap: false,
                                        aside: -sideways.offset().x,
                                    };
                                    range
                                        .map(|line| this.mounted_line(file, line, moved, p, cx))
                                        .collect::<Vec<_>>()
                                }),
                            )
                            .track_scroll(handle)
                            .with_horizontal_sizing_behavior(
                                ListHorizontalSizingBehavior::Unconstrained,
                            )
                            .with_width_from_item(body.diff.widest)
                            .size_full(),
                        )
                        .scrollbar(handle, ScrollbarAxis::Both)
                        .into_any_element()
                }
            }
        };
        let generation = self.generation;
        let shown = body.focus.is_focused(window) && window.last_input_was_keyboard();
        let release =
            move |this: &mut Self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>| {
                this.release_lines(file)
            };
        let frame = body.frame.clone();
        // Another patch is another text, so nothing of it stays selected.
        let patch = std::sync::Arc::as_ptr(&body.diff.file) as usize;
        let area = div()
            .id(("diff", patch))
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
            .child(
                canvas(move |bounds, _, _| frame.set(bounds), |_, _, _, _| ())
                    .absolute()
                    .inset_0(),
            )
            .child(content)
            .on_scroll(cx.listener(move |this, _, _, cx| {
                // Without this the list around the diff would move as well.
                if this
                    .screen
                    .changes
                    .bodies
                    .get(&file)
                    .is_some_and(Body::took_wheel)
                {
                    cx.stop_propagation();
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
            });
        if rows == 0 || !commentable {
            return area.into_any_element();
        }
        #[cfg(feature = "driver")]
        let area = area.key_context("DriverReviewLines");
        area.track_focus(&body.focus)
            .role(Role::Group)
            .aria_label("Diff lines. Shift and arrow keys select a range. Enter to comment.")
            .on_key_down(cx.listener(move |this, event, window, cx| {
                if this.generation == generation {
                    this.diff_key_down(file, event, window, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release))
            .into_any_element()
    }

    fn mounted_line(
        &self,
        file: usize,
        line: usize,
        layout: Layout,
        p: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        match self.screen.changes.bodies.get(&file) {
            Some(body) if line < body.diff.lines.len() => {
                self.diff_line(body, file, line, layout, p, cx)
            }
            _ => div().into_any_element(),
        }
    }

    fn diff_line(
        &self,
        body: &Body,
        file: usize,
        index: usize,
        layout: Layout,
        p: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let height = line_height(p);
        let line = &body.diff.lines[index];
        let faint = p.chat_faint();
        let gutter = div()
            .relative()
            .left(layout.aside)
            .flex_none()
            .w(layout.gutter);
        if line.kind == Kind::Gap {
            return div()
                .flex()
                .h(height)
                .w_full()
                .child(gutter.text_center().text_color(faint).child("⋯"))
                .into_any_element();
        }
        let washes = match line.tone {
            Tone::Added => Some(p.diff_added_wash()),
            Tone::Removed => Some(p.diff_removed_wash()),
            Tone::Context => None,
        };
        let sign = match (line.kind, line.tone) {
            (Kind::Line, Tone::Added) => "+",
            (Kind::Line, Tone::Removed) => "-",
            _ => "",
        };
        let text = body.diff.text(index).to_owned();
        let owner = body.diff.owner(index).filter(|_| self.can_comment());
        let selected = owner.is_some_and(|line| body.range.is_some_and(|r| r.contains(line)));
        let selection = || selected.then(|| wash(&body.frame, p.diff_selection()));
        let generation = self.generation;
        let mut gutter = gutter
            .pr(px(8.))
            .text_right()
            .text_color(if washes.is_some() {
                p.foreground
            } else {
                faint
            })
            .children(washes.map(|(_, gutter)| wash(&body.frame, gutter)))
            .children(selection())
            .children(line.number().map(|number| number.to_string()));
        if let Some(numbered) = owner {
            // Only the numbers select lines. A press on the code selects text.
            gutter = gutter.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if this.generation == generation {
                        this.press_line(file, index, event.modifiers.shift, window, cx);
                    }
                }),
            );
            if numbered == index {
                gutter = gutter.child(
                    div()
                        .id(("comment-line", index))
                        .absolute()
                        .left_0()
                        .top_0()
                        .h(height)
                        .w(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(p.accent)
                        .cursor_pointer()
                        .invisible()
                        .group_hover("diff-line", |style| style.visible())
                        .on_mouse_down(MouseButton::Left, |_, _, cx: &mut App| {
                            cx.stop_propagation()
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if this.generation == generation {
                                this.comment_on_line(file, index, window, cx);
                            }
                        }))
                        .tooltip(|w, cx| Tooltip::new("Add comment").build(w, cx))
                        .child(glyph("plus", 14., p.accent_text)),
                );
            }
        }
        // The code starts as far to the right as the row was moved to the left,
        // and its text as far back, so what left the view is clipped at the gutter.
        let code = div()
            .relative()
            .ml(layout.aside)
            .flex_grow(1.)
            .overflow_hidden()
            .map(|el| {
                if layout.wrap {
                    el.flex_basis(px(0.)).min_w_0()
                } else {
                    el.flex_shrink_0()
                }
            })
            .children(washes.map(|(line, _)| wash(&body.frame, line)))
            .children(selection())
            .child(
                div()
                    .relative()
                    .flex()
                    .ml(-layout.aside)
                    .child(div().flex_none().w(px(16.)).pl(px(4.)).child(sign))
                    .child(
                        div()
                            .pr(px(12.))
                            .map(|el| {
                                if layout.wrap {
                                    el.flex_1().min_w_0().whitespace_normal()
                                } else {
                                    el.flex_none().whitespace_nowrap()
                                }
                            })
                            .map(|el| {
                                if line.kind == Kind::NoNewline {
                                    el.opacity(0.6).child(text)
                                } else {
                                    el.child(
                                        SelectableText::new(("code", index), text).in_paint_order(),
                                    )
                                }
                            }),
                    ),
            );
        let row = div()
            .id(("diff-line", index))
            .group("diff-line")
            .flex()
            .w_full()
            .min_h(height)
            .child(gutter)
            .child(code);
        if owner.is_none() {
            return row.into_any_element();
        }
        row.on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if this.generation == generation && event.pressed_button == Some(MouseButton::Left) {
                this.drag_line(file, index, cx);
            }
        }))
        .into_any_element()
    }
}

impl Listing {
    /// Totals of a complete read. Unknown counts must not read as zero.
    pub(in crate::inspector) fn totals(&self) -> Option<(u64, u64)> {
        let complete = !self.truncated
            && self
                .files
                .iter()
                .all(|file| file.availability == Availability::Ready);
        complete.then(|| {
            self.files.iter().fold((0, 0), |(added, removed), file| {
                (
                    added + u64::from(file.additions),
                    removed + u64::from(file.deletions),
                )
            })
        })
    }
}
