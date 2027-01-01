//! An open text file: its lines, what changed in them since the last commit,
//! and the comments written under them. Only the rows in sight are built.
use super::{
    Context, Inspector, Location, Screen, Window,
    changes::{self, Place},
    code::{Change, Look, line_height},
    source::Source,
    tabs::strip::glyph,
};
use crate::{theme::Palette, tooltip::Tooltip};
use gpui::{
    AnyElement, App, Div, KeyDownEvent, ListHorizontalSizingBehavior, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Role, ScrollStrategy, SharedString, div, prelude::*, px,
    uniform_list,
};
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use std::sync::Arc;

/// Lines chosen by their numbers, to comment on them together.
#[derive(Clone, Copy)]
pub(super) struct Picked {
    anchor: usize,
    head: usize,
    dragging: bool,
}

impl Picked {
    fn place(self) -> Place {
        Place {
            from: self.anchor.min(self.head),
            to: self.anchor.max(self.head),
        }
    }
}

impl Place {
    fn contains(self, line: usize) -> bool {
        (self.from..=self.to).contains(&line)
    }
}

impl Screen {
    /// Markdown shown as the document that it is, not as its source.
    pub(super) fn reads_markdown(&self) -> bool {
        self.read_markdown && self.page.markdown.is_some()
    }

    /// Rows of the open text, with or without the lines that are gone.
    pub(super) fn rows(&self) -> usize {
        (self.page.source.as_ref()).map_or(0, |source| source.rows(self.show_changes))
    }

    pub(super) fn number_at(&self, row: usize) -> Option<u32> {
        let source = self.page.source.as_ref()?;
        let line = source.line(row.min(self.rows().checked_sub(1)?), self.show_changes);
        source.number(source.start(line))
    }

    pub(super) fn row_of(&self, number: u32) -> Option<usize> {
        let source = self.page.source.as_ref()?;
        Some(source.row(source.find(number)?, self.show_changes))
    }

    /// Exchanges what the rows show and keeps the top line where it is.
    fn keep_top(&mut self, change: impl FnOnce(&mut Self)) {
        self.release_wrapped();
        let top = self.top_row().unwrap_or(0);
        // A line that is gone has no number. The next one that has stands in.
        let number = (top..self.rows()).find_map(|row| self.number_at(row));
        change(self);
        let row = number.and_then(|number| self.row_of(number));
        let row = row.unwrap_or(top).min(self.rows().saturating_sub(1));
        self.scroll.scroll_to_item_strict(row, ScrollStrategy::Top);
    }

    fn set_show_changes(&mut self, show: bool) {
        if self.show_changes != show {
            self.keep_top(|screen| screen.show_changes = show);
            self.picked = None;
        }
    }

    /// Git answered after the file was already on screen.
    fn swap_source(&mut self, source: Source) {
        let source = Some(Arc::new(source));
        if self.show_changes {
            self.keep_top(|screen| screen.page.source = source);
        } else {
            // The same rows, some of them with a mark now.
            self.page.source = source;
        }
        self.picked = None;
    }
}

impl Inspector {
    /// Whether this file shows its changed lines now.
    pub(super) fn shows_changes(&self) -> bool {
        self.screen.show_changes && !self.screen.reads_markdown() && self.html.is_none()
    }

    pub(super) fn toggle_changes_shown(&mut self, cx: &mut Context<Self>) {
        let show = !self.shows_changes();
        // The document itself has no lines to mark. Its source does.
        self.screen.read_markdown &= !show;
        self.screen.set_show_changes(show);
        cx.notify();
    }

    /// Reads what changed in the open file. It never holds up the file itself.
    pub(super) fn read_file_change(&mut self, cx: &mut Context<Self>) {
        let (Some(session), Some(source)) = (&self.session, &self.screen.page.source) else {
            return;
        };
        if source.part || self.screen.page.deleted {
            return;
        }
        let page = &self.screen.page;
        let (engine, id) = (self.engine.clone(), session.id.clone());
        let (workspace, path) = (session.workspace.clone(), page.title.clone());
        let (before, source) = (page.change.clone(), source.clone());
        let generation = self.generation;
        self.git_read = Some(cx.spawn(async move |this, cx| {
            let Ok(change) = changes::read_file(engine, id, workspace, path).await else {
                return;
            };
            if change == before {
                return;
            }
            let read = change.clone();
            let marked = super::worker(move || Ok(source.with(read.as_ref()))).await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation || !this.visible {
                    return;
                }
                if let Ok(source) = marked {
                    this.screen.page.change = change;
                    this.screen.swap_source(source);
                    this.place_comment(cx);
                    cx.notify();
                }
            });
        }));
    }

    /// Long lines wrap as the reader chose, and always beside an open comment,
    /// which would otherwise be as wide as the longest line.
    fn sync_wrap(&mut self, cx: &App) {
        let wrap = self.screen.can_wrap() && (self.screen.wrap || self.comment_here(cx).is_some());
        if wrap && self.screen.wrapped.is_none() {
            self.screen.mount_wrapped();
        } else if !wrap && self.screen.wrapped.is_some() {
            self.screen.release_wrapped();
        }
    }

    pub(super) fn code_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.sync_wrap(cx);
        let p = Palette::current(cx);
        let font = window.text_style().font_family;
        let mono = crate::scene::mono_font_family(cx);
        let size = px(p.code_size);
        let text = window.text_system();
        let digit = text
            .ch_advance(text.resolve_font(&gpui::font(mono.clone())), size)
            .unwrap_or(size * 0.6);
        let Some(source) = self.screen.page.source.clone() else {
            return div();
        };
        let look = Look {
            p,
            gutter: source.code.gutter(digit),
            wrap: self.screen.wrapped.is_some(),
            tinted: self.screen.show_changes,
            marked: false,
        };
        let shown = self.lines_focus.is_focused(window) && window.last_input_was_keyboard();
        let generation = self.generation;
        let release = |this: &mut Self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>| {
            if let Some(picked) = &mut this.screen.picked {
                picked.dragging = false;
            }
        };
        let area = div()
            .id("source")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .font_family(mono)
            .text_size(size)
            .line_height(line_height(p))
            .text_color(p.code_text())
            .track_focus(&self.lines_focus)
            .role(Role::Group)
            .aria_label(if self.can_comment() {
                "File lines. Shift and arrow keys select a range. Enter to comment."
            } else {
                "File lines"
            })
            .on_key_down(cx.listener(move |this, event, window, cx| {
                if this.generation == generation {
                    this.lines_key(event, window, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release));
        #[cfg(feature = "driver")]
        let area = area.key_context("DriverReviewLines");
        let area = if let Some(list) = &self.screen.wrapped {
            let rows = gpui::list(
                list.clone(),
                cx.processor(move |this, row: usize, _, cx| {
                    this.code_row(row, look, font.clone(), cx)
                }),
            );
            area.child(rows.size_full().py(px(8.)))
                .vertical_scrollbar(list)
        } else {
            let rows = uniform_list(
                "source-lines",
                self.screen.rows(),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|row| this.code_row(row, look, font.clone(), cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.screen.scroll)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .with_width_from_item(source.widest(self.screen.show_changes));
            area.child(rows.size_full().py(px(8.)))
                .scrollbar(&self.screen.scroll, ScrollbarAxis::Both)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(area.when(shown, |area| {
                area.child(div().absolute().inset_0().border_2().border_color(p.ring))
            }))
    }

    fn code_row(
        &self,
        row: usize,
        mut look: Look,
        font: SharedString,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (screen, p) = (&self.screen, look.p);
        let Some(source) = screen.page.source.as_ref().filter(|_| row < screen.rows()) else {
            return div().into_any_element();
        };
        let at = source.line(row, screen.show_changes);
        let (line, own) = (&source.code.lines[at], source.start(at));
        let comment = self.comment_here(cx);
        let here = comment.as_ref().map(|(_, place)| *place);
        let linked = screen.page.highlight.as_ref();
        look.marked = here.is_some_and(|place| place.contains(own))
            || (screen.picked).is_some_and(|picked| picked.place().contains(own))
            || linked
                .zip(source.number(own))
                .is_some_and(|(linked, number)| linked.contains(&number));
        // Another text at the same place must not take over a selection.
        let text = Arc::as_ptr(source) as usize;
        let id = SharedString::from(format!("source-{text}-{at}"));
        let generation = self.generation;
        let mut drawn = source
            .code
            .row(at, id, look)
            .id(("line", at))
            .group("source-line")
            .child(
                // Only the numbers choose lines. A press on the code selects text.
                div()
                    .id("line-number")
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(look.gutter)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            if this.generation == generation {
                                this.pick(own, event.modifiers.shift, true);
                                this.lines_focus.focus(window, cx);
                                cx.notify();
                            }
                        }),
                    ),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let dragged = event.pressed_button == Some(MouseButton::Left)
                    && (this.screen.picked).is_some_and(|p| p.dragging && p.head != own);
                if this.generation == generation && dragged {
                    this.pick(own, true, true);
                    cx.notify();
                }
            }));
        if self.can_comment() && !line.rest {
            let label = match (line.change, line.number) {
                (Some(Change::Removed), _) => "Comment on removed line".to_owned(),
                (_, number) => format!("Comment on line {}", number.unwrap_or_default()),
            };
            let tip = label.clone();
            let open = here.is_some_and(|place| place.to == own);
            drawn = drawn.child(
                div()
                    .id("comment-line")
                    .role(Role::Button)
                    .aria_label(label)
                    .absolute()
                    .left(px(2.))
                    .top_0()
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .bg(p.panel)
                    .cursor_pointer()
                    .when(!open, |button| {
                        button
                            .invisible()
                            .group_hover("source-line", |style| style.visible())
                    })
                    .hover(move |style| style.bg(p.hover))
                    .active(move |style| style.bg(p.pressed))
                    .on_mouse_down(MouseButton::Left, |_, _, cx: &mut App| {
                        cx.stop_propagation()
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.generation == generation {
                            this.comment_on(own, window, cx);
                        }
                    }))
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    .child(glyph("plus", 14., p.foreground)),
            );
        }
        let Some((editor, place)) = comment else {
            return drawn.into_any_element();
        };
        // A hidden line has its comment at the next one that shows.
        let under = source.row(source.end(place.to), screen.show_changes);
        if row != under.min(screen.rows() - 1) {
            return drawn.into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(drawn)
            .child(
                div()
                    .py(px(8.))
                    .pr(px(16.))
                    .pl(look.gutter)
                    .font_family(font)
                    .child(editor),
            )
            .into_any_element()
    }

    fn pick(&mut self, head: usize, extend: bool, dragging: bool) {
        let before = self.screen.picked.filter(|_| extend);
        self.screen.picked = Some(Picked {
            anchor: before.map_or(head, |picked| picked.anchor),
            head,
            dragging,
        });
        self.screen.page.notice.clear();
    }

    /// Comments on the chosen lines around this one, or only on this one when
    /// others are chosen.
    fn comment_on(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.screen.picked.take().map(Picked::place);
        let only = Place {
            from: line,
            to: line,
        };
        let place = chosen.filter(|place| place.contains(line)).unwrap_or(only);
        self.write_comment(place, self.lines_focus.clone(), window, cx);
        let row = (self.screen.page.source.as_ref())
            .map(|source| source.row(source.end(place.to), self.screen.show_changes));
        self.sync_wrap(cx);
        if let (Some(list), Some(row)) = (&self.screen.wrapped, row) {
            // The line is as high as its comment now.
            list.remeasure_items(row..(row + 1).min(list.item_count()));
        }
    }

    /// Scrolls no further than it takes to see this row.
    fn reveal_row(&self, row: usize) {
        match &self.screen.wrapped {
            Some(list) => list.scroll_to_reveal_item(row),
            None => (self.screen.scroll).scroll_to_item(row, ScrollStrategy::Nearest),
        }
    }

    fn lines_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        // The open comment is inside the list and has its own keys.
        if event.keystroke.key == "c"
            && mods.secondary(cx)
            && self.lines_focus.is_focused(window)
            && let Some(picked) = self.screen.picked
            && let Some(source) = &self.screen.page.source
        {
            let Place { from, to } = picked.place();
            crate::clipboard::write(source.plain(from, to, self.screen.show_changes), cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if mods.platform
            || mods.control
            || mods.alt
            || !self.lines_focus.is_focused(window)
            || self.loading
        {
            return;
        }
        let (show, rows) = (self.screen.show_changes, self.screen.rows());
        let Some(source) = self.screen.page.source.clone().filter(|_| rows > 0) else {
            return;
        };
        let head = self.screen.picked.map(|picked| picked.head);
        let own = |row: usize| source.start(source.line(row, show));
        let key = event.keystroke.key.as_str();
        let target = match (key, head) {
            ("escape", None) => return,
            ("escape", Some(_)) => None,
            ("enter", Some(head)) => {
                window.prevent_default();
                cx.stop_propagation();
                if !event.is_held && self.can_comment() {
                    self.comment_on(head, window, cx);
                }
                return;
            }
            // Starts where the reader is, not at the top of the file.
            ("up" | "down" | "enter", None) => Some(own(self.first_row().min(rows - 1))),
            ("home", _) => Some(own(0)),
            ("end", _) => Some(own(rows - 1)),
            ("up", Some(head)) => {
                let row = source.row(head, show);
                Some(row.checked_sub(1).map_or(head, own))
            }
            ("down", Some(head)) => {
                let row = source.row(source.end(head), show) + 1;
                Some(if row < rows { own(row) } else { head })
            }
            _ => return,
        };
        window.prevent_default();
        cx.stop_propagation();
        match target {
            Some(line) => {
                self.pick(line, mods.shift, false);
                self.reveal_row(source.row(line, show));
            }
            None => self.screen.picked = None,
        }
        cx.notify();
    }

    fn first_row(&self) -> usize {
        match &self.screen.wrapped {
            Some(list) => list.logical_scroll_top().item_ix,
            None => self.screen.top_row().unwrap_or(0),
        }
    }

    pub(super) fn next_changed_file(&self) -> Option<usize> {
        let listing = self.listing()?;
        let here = listing.place(&self.screen.page.title);
        let next = here.map_or(0, |at| at + 1) % listing.files.len().max(1);
        (next < listing.files.len() && Some(next) != here).then_some(next)
    }

    /// Opens a file of the Changed list with its changed lines in sight.
    pub(super) fn open_changed(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self
            .listing()
            .and_then(|listing| Some(listing.files.get(index)?.path.clone()))
        else {
            return;
        };
        self.tabs.review = true;
        self.open(
            Location::File {
                path,
                line: None,
                column: None,
                end_line: None,
            },
            window,
            cx,
        );
        self.tabs.review = false;
    }
}
