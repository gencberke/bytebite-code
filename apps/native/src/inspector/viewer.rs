//! The chrome that the beta puts around an open file: one header of icons,
//! the quiet messages in place of a body, and the bar that moves it.
use super::{Inspector, Location, names, tabs::strip::control, tabs::strip::glyph};
use crate::theme::Palette;
use crate::tooltip::Tooltip;
use gpui::{
    AnyElement, Context, Div, FontWeight, SharedString, Stateful, accesskit::Toggled, div,
    prelude::*, px,
};
use gpui_component::scroll::{ScrollableElement, ScrollbarHandle};

/// Fills its column with `body` and puts the bar over its right edge.
pub(super) fn scroll_area<H: ScrollbarHandle + Clone>(body: impl IntoElement, handle: &H) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .overflow_hidden()
        .child(body)
        .vertical_scrollbar(handle)
}

/// A 24 px icon button. `pressed` is given by a control that stays on.
pub(super) fn tool(
    id: &'static str,
    icon: &'static str,
    label: impl Into<SharedString>,
    pressed: Option<bool>,
    p: Palette,
    cx: &Context<Inspector>,
    handler: impl Fn(&mut Inspector, &mut gpui::Window, &mut Context<Inspector>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let on = pressed == Some(true);
    control(id, label.clone(), p, cx, move |_, this, w, cx| {
        handler(this, w, cx)
    })
    .size(px(24.))
    .when(on, |tool| tool.bg(p.hover))
    .when_some(pressed, |tool, on| {
        tool.aria_toggled(if on { Toggled::True } else { Toggled::False })
    })
    .child(glyph(icon, 14., if on { p.foreground } else { p.muted }))
    .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
}

pub(super) fn message(p: Palette) -> Div {
    div()
        .flex()
        .flex_1()
        .min_h(px(160.))
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px(px(24.))
        .text_center()
        .text_size(px(p.ui_size))
        .line_height(px(20.))
        .text_color(p.muted)
}

pub(super) fn pending(text: &'static str, p: Palette) -> Div {
    message(p).child(glyph("clock", 16., p.muted)).child(text)
}

impl Inspector {
    pub(super) fn failed(&self, error: String, p: Palette, cx: &Context<Self>) -> Div {
        message(p)
            .child(glyph("exclamation-mark-circle", 16., p.danger))
            .child(div().min_w_0().child(error))
            .child(self.retry(p, cx))
    }

    fn retry(&self, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let generation = self.generation;
        control("refresh", "Retry", p, cx, move |_, this, w, cx| {
            if this.generation == generation && !this.loading {
                this.reload(w, cx);
            }
        })
        .h(px(28.))
        .px(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.foreground)
        .child("Retry")
    }

    /// The header of the file viewer. Everything that changes the body waits
    /// for a checked one; the path is there from the start.
    pub(super) fn file_header(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::current(cx);
        let page = &self.screen.page;
        let generation = self.generation;
        let path = match &self.screen.location {
            _ if !page.title.is_empty() => page.title.clone(),
            Location::File { path, .. } => path.clone(),
            _ => String::new(),
        };
        let (folder, name) = names::split_path(&path);
        let full = SharedString::from(path.clone());
        let mut header = div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(32.))
            .gap(px(4.))
            .pl(px(12.))
            .pr(px(6.))
            .border_b_1()
            .border_color(p.border)
            .text_size(px((p.ui_size - 2.).max(10.)))
            .child(
                div()
                    .id("inspector-title")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(p.muted)
                            .child(folder.to_owned()),
                    )
                    .child(
                        // The folder gives way first, then a name too long for the panel.
                        div()
                            .max_w_full()
                            .flex_none()
                            .truncate()
                            .text_color(p.foreground)
                            .child(name.to_owned()),
                    )
                    .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx)),
            );
        let ready = page.checked && self.shows_body() && self.error.is_none();
        let frame = self.html_frame(cx);
        if ready
            && !self.document_expanded
            && let Some(target) = self.html_offer()
        {
            header = header.child(self.html_toggle(target, frame.is_some(), p, cx));
        }
        if ready
            && page.document.is_none()
            && page.code
            && (page.rows.first().is_some_and(|row| row.cells.is_some())
                || self.screen.table_source)
            && page.title.rsplit_once('.').is_some_and(|(_, ext)| {
                ext.eq_ignore_ascii_case("csv") || ext.eq_ignore_ascii_case("tsv")
            })
        {
            let table = page.rows.first().is_some_and(|row| row.cells.is_some());
            header = header.child(tool(
                "table-source",
                "grid",
                "Preview table",
                Some(table),
                p,
                cx,
                move |this, w, cx| {
                    if this.generation == generation {
                        this.file_window(table.then_some(1), table, w, cx);
                    }
                },
            ));
        }
        if self.screen.can_wrap() && !page.preview_markdown && frame.is_none() {
            header = header.child(self.wrap_button(p, cx));
        }
        if ready && page.markdown.is_some() {
            header = header.child(tool(
                "markdown-mode",
                "eye",
                "Preview Markdown",
                Some(page.preview_markdown),
                p,
                cx,
                move |this, _, cx| {
                    if this.generation == generation {
                        let page = &mut this.screen.page;
                        page.preview_markdown = !page.preview_markdown;
                        cx.notify();
                    }
                },
            ));
        }
        let copied = self.copied.as_ref().filter(|(id, ..)| *id == path);
        let (icon, label) = match copied {
            Some((_, true, _)) => ("check-lg", "Copied"),
            Some(_) => ("copy", "Copy failed"),
            None => ("copy", "Copy path"),
        };
        let copy = path.clone();
        header = header.child(
            control("copy-file-path", label, p, cx, move |_, this, _, cx| {
                this.copy_confirmed(copy.clone(), copy.clone(), cx);
            })
            .size(px(24.))
            .child(glyph(
                icon,
                14.,
                if icon == "check-lg" {
                    p.success
                } else {
                    p.muted
                },
            ))
            .tooltip(move |w, cx| Tooltip::new(label).build(w, cx)),
        );
        if ready && !page.deleted {
            let open = tool(
                "preferred-editor",
                "external-link",
                self.shared.open_label(),
                None,
                p,
                cx,
                move |this, _, cx| {
                    if this.generation == generation {
                        this.open_editor(cx);
                    }
                },
            );
            #[cfg(feature = "driver")]
            let open = open.key_context("DriverPreferredEditor");
            header = header.child(open);
        }
        header.children(self.expand_tool(frame.is_some_and(|frame| frame.ready), p, cx))
    }

    fn expand_tool(&self, page_ready: bool, p: Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let generation = self.generation;
        if self.can_expand_file() {
            let (icon, label) = if self.document_expanded {
                ("x", "Return to side panel")
            } else {
                ("expand", "Expand file")
            };
            let expand = tool(
                "expand-document",
                icon,
                label,
                None,
                p,
                cx,
                move |this, w, cx| {
                    if this.generation == generation {
                        this.toggle_document_size(w, cx);
                    }
                },
            )
            .track_focus(&self.expand_button);
            #[cfg(feature = "driver")]
            let expand = expand.key_context("DriverExpandFile");
            return Some(expand.into_any_element());
        }
        page_ready.then(|| self.expand_html(p, cx))?
    }

    /// Where a document or a part of a large file stands, and the ways through
    /// it. None for a file that shows whole.
    pub(super) fn position_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = Palette::current(cx);
        let page = &self.screen.page;
        let generation = self.generation;
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .min_h(px(32.))
            .gap(px(4.))
            .pl(px(12.))
            .pr(px(6.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .line_height(px(16.))
            .text_color(p.muted);
        let (previous, next): (Option<Step>, Option<Step>) = if let Some(doc) = &page.document {
            let index = self.document_index().unwrap_or(doc.index);
            let part = |id, label, to| Step {
                id,
                label,
                to: Target::Part(to),
            };
            (
                index
                    .checked_sub(1)
                    .map(|to| part("doc-prev", "Previous page, sheet or slide", to)),
                (index + 1 < doc.count)
                    .then(|| part("doc-next", "Next page, sheet or slide", index + 1)),
            )
        } else if page.code && (page.previous.is_some() || page.next.is_some()) {
            let lines = |id, label, to| Step {
                id,
                label,
                to: Target::Line(to),
            };
            (
                page.previous
                    .map(|to| lines("previous-lines", "Previous lines", to)),
                page.next.map(|to| lines("next-lines", "Next lines", to)),
            )
        } else {
            return None;
        };
        if let (Some(field), Some(doc)) = (&self.document_number, &page.document) {
            bar = bar
                .child(
                    gpui_component::Sizable::small(gpui_component::input::Input::new(&field.input))
                        .w(px(64.))
                        .aria_label(doc.unit),
                )
                .child(format!("/ {}", doc.count));
        } else if page.document.is_some() {
            bar = bar.child(page.subtitle.clone());
        } else {
            bar = bar.child(format!("{} of a large file", page.subtitle));
        }
        bar = bar.child(div().flex_1().min_w_0());
        for (step, icon) in [(previous, "chevron-up-md"), (next, "chevron-down-md")] {
            let Some(Step { id, label, to }) = step else {
                continue;
            };
            let step = tool(id, icon, label, None, p, cx, move |this, w, cx| {
                if this.generation != generation {
                    return;
                }
                match to {
                    Target::Part(index) => this.document_part(index, w, cx),
                    Target::Line(line) => {
                        this.file_window(Some(line), this.screen.table_source, w, cx)
                    }
                }
            });
            #[cfg(feature = "driver")]
            let step = step.when(id == "doc-next", |step| step.key_context("DriverNextPage"));
            bar = bar.child(step);
        }
        if self.document_index().is_some() {
            bar = self.document_zoom_controls(bar, cx);
        }
        Some(bar)
    }
}

struct Step {
    id: &'static str,
    label: &'static str,
    to: Target,
}

#[derive(Clone, Copy)]
enum Target {
    Part(usize),
    Line(u32),
}
