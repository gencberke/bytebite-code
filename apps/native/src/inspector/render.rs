use super::{Action, Inspector, InspectorEvent, Location, Row, Style, Tab, session::Detail};
use bytebite_code_contracts::HistoryWindow;
use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, ListHorizontalSizingBehavior, MouseButton,
    ObjectFit, StyledImage, Window, div, img, prelude::*, px, uniform_list,
};
use gpui_base::FocusTrapElement;
use gpui_component::{
    Icon, IconName, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, Textarea},
    tooltip::Tooltip,
};
use std::ops::Range;

fn strip(border: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .gap_1()
        .px_2()
        .h(px(38.))
        .border_b_1()
        .border_color(border)
}

fn icon(name: IconName, color: Hsla) -> Icon {
    Icon::new(name).size(px(14.)).text_color(color)
}

fn icon_button(id: &'static str, name: IconName, label: &'static str) -> Button {
    let button = Button::new(id).ghost().small().icon(name).tooltip(label);
    #[cfg(feature = "driver")]
    let button = button.when(id == "doc-next", |b| b.key_context("DriverNextPage"));
    button
}

#[cfg(feature = "driver")]
fn child_probe(cx: &gpui::App, id: String) -> Option<AnyElement> {
    (cx.try_global::<super::ChildProbe>()?.0)(&id, cx)
}

impl Inspector {
    // A reread keeps the last checked body, so its controls keep their place.
    // Their actions still wait for the read to finish.
    pub(super) fn shows_body(&self) -> bool {
        !self.loading || self.rereading
    }

    fn navigation(&self, cx: &mut Context<Self>) -> Div {
        let page = &self.screen.page;
        let p = crate::theme::Palette::current(cx);
        let mut header = strip(p.border).text_size(px((p.ui_size - 1.).max(11.)));
        if matches!(self.screen.location, Location::Root(Tab::Files)) {
            return self.file_toolbar(header, cx);
        }
        if !self.back.is_empty() {
            let generation = self.generation;
            let back = icon_button("back", IconName::ArrowLeft, "Back").on_click(cx.listener(
                move |this, _, window, cx| {
                    if this.generation == generation {
                        this.go_back(window, cx);
                    }
                },
            ));
            #[cfg(feature = "driver")]
            let back = match &self.screen.location {
                Location::Detail(Detail::Child(target, _)) => back.relative().children(
                    child_probe(cx, format!("child-back-{}-{}", target.epoch, target.item)),
                ),
                _ => back,
            };
            header = header.child(back);
        }
        let title = page.title.clone();
        header = header.child(
            div()
                .id("inspector-title")
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(if self.loading && title.is_empty() {
                    "Loading…".into()
                } else {
                    title.clone()
                })
                .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx)),
        );
        if self.can_review_diff() {
            let generation = self.generation;
            header = header.child(
                icon_button(
                    "review-lines",
                    IconName::Plus,
                    "Select lines with Shift + ↑ or ↓, then press Enter to comment",
                )
                .map(|button| {
                    #[cfg(feature = "driver")]
                    let button = button.key_context("DriverReviewLines");
                    button
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.generation == generation {
                        this.focus_diff(window, cx);
                    }
                })),
            );
        }
        let current = self.document_index();
        if let (Some(field), Some(doc)) = (&self.document_number, &page.document) {
            header = header
                .child(
                    Input::new(&field.input)
                        .small()
                        .w(px(64.))
                        .aria_label(doc.unit),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child(format!("/ {}", doc.count)),
                );
        } else if !page.subtitle.is_empty() {
            header = header.child(
                div()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(page.subtitle.clone()),
            );
        }
        if let Location::Detail(Detail::Child(target, _)) = &self.screen.location
            && let Some(history) = &page.child_history
            && !self.loading
            && self.error.is_none()
            && self
                .session
                .as_ref()
                .is_some_and(|s| s.id == target.parent && !s.archived)
        {
            let generation = self.generation;
            for (id, icon, tip, cursor) in [
                (
                    "older-child",
                    IconName::ChevronUp,
                    "Earlier messages",
                    history.older.as_ref(),
                ),
                (
                    "newer-child",
                    IconName::ChevronDown,
                    "Later messages",
                    history.newer.as_ref(),
                ),
            ] {
                let Some(cursor) = cursor.cloned() else {
                    continue;
                };
                let target = target.clone();
                header = header.child(icon_button(id, icon, tip).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if this.generation != generation || !this.visible || this.loading {
                            return;
                        }
                        let cursor = cursor.clone();
                        let page = if id == "older-child" {
                            HistoryWindow::Before { cursor }
                        } else {
                            HistoryWindow::After { cursor }
                        };
                        // Page within this selection. Back still returns to the list.
                        this.screen = super::Screen::new(Location::Detail(Detail::Child(
                            target.clone(),
                            page,
                        )));
                        this.reload(window, cx);
                    },
                )));
            }
            #[cfg(feature = "driver")]
            let probe = child_probe(cx, format!("open-child-{}-{}", target.epoch, target.item));
            let target = target.clone();
            let open = Button::new(format!("open-child-{}-{}", target.epoch, target.item))
                .ghost()
                .small()
                .label("Open session")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let selected = matches!(
                        &this.screen.location,
                        Location::Detail(Detail::Child(current, _)) if current == &target
                    );
                    if selected
                        && this.generation == generation
                        && this.visible
                        && !this.loading
                        && this
                            .session
                            .as_ref()
                            .is_some_and(|s| s.id == target.parent && !s.archived)
                    {
                        cx.emit(InspectorEvent::OpenChild {
                            epoch: target.epoch.clone(),
                            parent: target.parent.clone(),
                            child: target.session.clone(),
                        });
                    }
                }));
            #[cfg(feature = "driver")]
            let open = open.relative().children(probe);
            header = header.child(open);
        }
        if let Some(doc) = &page.document
            && self.shows_body()
        {
            for (key, name, tip, index) in [
                (
                    "doc-prev",
                    IconName::ChevronUp,
                    "Previous page, sheet or slide",
                    current.unwrap_or(doc.index).checked_sub(1),
                ),
                (
                    "doc-next",
                    IconName::ChevronDown,
                    "Next page, sheet or slide",
                    (current.unwrap_or(doc.index) + 1 < doc.count)
                        .then_some(current.unwrap_or(doc.index) + 1),
                ),
            ] {
                let Some(index) = index else { continue };
                let generation = self.generation;
                header = header.child(icon_button(key, name, tip).on_click(cx.listener(
                    move |this, _, w, cx| {
                        if this.generation == generation {
                            this.document_part(index, w, cx);
                        }
                    },
                )));
            }
        }
        if self.screen.can_wrap() && !page.preview_markdown && self.html_frame(cx).is_none() {
            header = header.child(self.wrap_button(cx));
        }
        if let Some(path) = &page.file {
            let generation = self.generation;
            let path = path.clone();
            header = header.child(
                icon_button("show-source", IconName::FileText, "Open file").on_click(cx.listener(
                    move |this, _, window, cx| {
                        if this.generation != generation {
                            return;
                        }
                        this.open(
                            Location::File {
                                path: path.clone(),
                                line: None,
                                end_line: None,
                                column: None,
                            },
                            window,
                            cx,
                        )
                    },
                )),
            );
        }
        if let Location::Diff(file) = &self.screen.location
            && file.patch.is_some()
        {
            let generation = self.generation;
            let (glyph, tip) = match &self.copied {
                Some((true, _)) => (IconName::Check, "Copied"),
                Some((false, _)) => (IconName::Copy, "Copy failed"),
                None => (IconName::Copy, "Copy diff"),
            };
            header = header.child(icon_button("copy-diff", glyph, tip).on_click(cx.listener(
                move |this, _, _, cx| {
                    if this.generation == generation {
                        this.copy_diff(cx);
                    }
                },
            )));
        }
        if matches!(self.screen.location, Location::File { .. }) && self.shows_body() {
            let generation = self.generation;
            for (key, name, tip, target) in [
                (
                    "previous-lines",
                    IconName::ChevronUp,
                    "Previous lines",
                    page.previous,
                ),
                ("next-lines", IconName::ChevronDown, "Next lines", page.next),
            ] {
                let Some(line) = target else { continue };
                header = header.child(icon_button(key, name, tip).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if this.generation == generation {
                            this.file_window(Some(line), this.screen.table_source, window, cx);
                        }
                    },
                )));
            }
        }
        header
    }

    fn editor(&self, cx: &mut Context<Self>) -> Option<Div> {
        let editor = self.editor.as_ref()?;
        let p = crate::theme::Palette::current(cx);
        let selection = &editor.selection;
        let mut panel = div()
            .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let Some(editor) = &this.editor else { return };
                if editor.input.read(cx).is_composing() {
                    return;
                }
                let mods = event.keystroke.modifiers;
                let submit = if cfg!(target_os = "macos") {
                    mods.platform
                } else {
                    mods.control
                };
                match event.keystroke.key.as_str() {
                    "escape" if !mods.modified() => {
                        this.editor = None;
                        cx.notify();
                    }
                    "enter" if submit && !mods.shift && !mods.alt => {
                        if !event.is_held {
                            this.submit_comment(cx);
                        }
                    }
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
            }))
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(p.border)
            .p_3()
            .child(div().truncate().text_color(p.muted).child(format!(
                "{} · {} · Section {} · {}",
                selection.path,
                selection.layer,
                selection.section + 1,
                selection.label
            )))
            .child(
                div()
                    .font_family("monospace")
                    .text_size(px(p.code_size))
                    .bg(p.code)
                    .px_2()
                    .py_1()
                    .id("review-excerpt")
                    .max_h(px(110.))
                    .overflow_scroll()
                    .whitespace_nowrap()
                    .child(selection.diff.clone()),
            )
            .when(
                !self.loading && !selection.matches_page(&self.screen.page),
                |panel| {
                    panel.child(div().text_color(p.warning).child(
                        "This comment quotes the original diff. The current view may differ.",
                    ))
                },
            )
            .child(
                Textarea::new(&editor.input)
                    .h(px(78.))
                    .aria_label("Comment on diff"),
            );
        if let Some(message) = editor.error {
            panel = panel.child(div().text_color(p.danger).child(message))
        }
        let read_only = self.session.as_ref().is_none_or(|s| s.archived);
        Some(
            panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-review")
                            .small()
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.editor = None;
                                cx.notify();
                            })),
                    )
                    .when(!read_only, |this| {
                        let add = Button::new("add-review");
                        #[cfg(feature = "driver")]
                        let add = add.key_context("DriverAddReview");
                        this.child(
                            add.small()
                                .primary()
                                .label("Add to draft")
                                .on_click(cx.listener(|this, _, _, cx| this.submit_comment(cx))),
                        )
                    }),
            ),
        )
    }

    fn row(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let p = crate::theme::Palette::current(cx);
        let is_code = self.screen.page.code;
        let wrap = self.screen.wrapped.is_some();
        let height = if is_code {
            (p.code_size + 9.).max(21.)
        } else {
            (p.ui_size + 16.).max(28.)
        };
        let row_id: gpui::ElementId = match &row.action {
            Some(Action::Open(Location::Detail(Detail::Child(target, _)))) => {
                format!("child-row-{}-{}", target.epoch, target.item).into()
            }
            Some(Action::Open(Location::Detail(Detail::Agent { item: id, .. }))) => {
                format!("agent-row-{id}").into()
            }
            _ => ("inspector-row", index).into(),
        };
        let mut line = div()
            .id(row_id)
            .flex()
            .gap_2()
            .pl(px(12. + row.depth.min(20) as f32 * 14.))
            .pr_3()
            .when(wrap, |line| {
                line.w_full()
                    .min_h(px(height))
                    .line_height(px(height))
                    .items_start()
                    .whitespace_normal()
            })
            .when(!wrap, |line| {
                line.h(px(height)).items_center().whitespace_nowrap()
            });
        if self.screen.page.tree_focus == Some(index) {
            line = line.bg(p.selected);
        }
        let comment = matches!(row.action, Some(Action::Comment(_)));
        let selectable = is_code
            && matches!(self.screen.location, Location::File { .. })
            && matches!(row.action, Some(Action::Copy));
        let enabled = !selectable
            && self.screen.row_action(row).is_some()
            && !(self.loading && matches!(self.screen.location, Location::Root(Tab::Files)))
            && (!comment || self.can_review_diff())
            && !(matches!(row.action, Some(Action::Open(Location::Diff(_))))
                && (self.loading || self.error.is_some()));
        if enabled {
            #[cfg(feature = "driver")]
            if let Some(Action::Open(Location::Detail(Detail::Child(target, _)))) = &row.action {
                line = line.relative().children(child_probe(
                    cx,
                    format!("child-row-{}-{}", target.epoch, target.item),
                ));
            }
            let generation = self.generation;
            line = line.cursor_pointer().hover(move |this| this.bg(p.hover));
            if comment {
                line = line
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            if this.generation == generation && this.editor.is_none() {
                                this.diff_focus.focus(window, cx);
                                this.screen
                                    .page
                                    .select_diff(index, event.modifiers.shift, true);
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                            if this.generation == generation
                                && event.pressed_button == Some(MouseButton::Left)
                                && this
                                    .screen
                                    .page
                                    .diff_range
                                    .is_some_and(|r| r.dragging && r.head != index)
                            {
                                this.screen.page.select_diff(index, true, true);
                                cx.notify();
                            }
                        }),
                    )
                    .tooltip(|window, cx| {
                        Tooltip::new(
                            "Drag or Shift-click to select lines. Use + or Enter to comment.",
                        )
                        .build(window, cx)
                    });
            } else {
                line = line.on_click(cx.listener(move |this, _, window, cx| {
                    if this.generation == generation {
                        this.activate(index, window, cx)
                    }
                }));
            }
            if matches!(row.action, Some(Action::Copy)) {
                line = line.tooltip(|window, cx| Tooltip::new("Copy text").build(window, cx));
            } else if !is_code {
                let label = row.text.clone();
                line =
                    line.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx));
            }
        }
        if is_code {
            line = line.font_family("monospace").text_size(px(p.code_size));
            if !row.note.is_empty() {
                let gutter = div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(p.muted)
                    .min_w(px(38.))
                    .text_right()
                    .child(row.note.clone());
                if selectable {
                    let generation = self.generation;
                    line = line.child(
                        gutter
                            .id("copy-source-row")
                            .cursor_pointer()
                            .tooltip(|w, cx| Tooltip::new("Copy text").build(w, cx))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if this.generation == generation {
                                    this.activate(index, w, cx);
                                }
                            })),
                    );
                } else {
                    line = line.child(gutter);
                }
            }
            if comment && (enabled || wrap) {
                let generation = self.generation;
                line = line.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .h(px(height))
                        .w(px(14.))
                        .when(enabled, |slot| {
                            slot.child(
                                div()
                                    .id(("comment-line", index))
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.generation == generation {
                                            this.activate(index, window, cx);
                                        }
                                        cx.stop_propagation();
                                    }))
                                    .tooltip(|w, cx| {
                                        Tooltip::new("Comment on selected lines").build(w, cx)
                                    })
                                    .child(icon(IconName::Plus, p.muted)),
                            )
                        }),
                )
            }
            if self
                .screen
                .page
                .highlight
                .as_ref()
                .is_some_and(|range| range.contains(&index))
            {
                line = line.bg(p.selected);
            }
            if let Some(cells) = &row.cells {
                line = line.gap_0().border_b_1().border_color(p.border);
                if index == 0 && self.screen.page.document.is_some() {
                    line = line
                        .bg(p.code)
                        .text_color(p.muted)
                        .font_weight(FontWeight::MEDIUM);
                }
                // A sheet load can paint the previous grid under the new
                // generation. Only resolve clicks from a settled page.
                let generation = (!self.loading).then_some(self.generation);
                for (column, value) in cells.iter().enumerate() {
                    line = line.child(
                        div()
                            .id(("grid-cell", column))
                            .w(px(148.))
                            .flex_none()
                            .truncate()
                            .px_2()
                            .border_l_1()
                            .border_color(p.border)
                            .cursor_pointer()
                            .hover(move |el| el.bg(p.hover))
                            .tooltip({
                                let label = value.chars().take(512).collect::<String>();
                                move |window, cx| Tooltip::new(label.clone()).build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if generation == Some(this.generation)
                                    && !this.loading
                                    && let Some(value) = this
                                        .screen
                                        .page
                                        .rows
                                        .get(index)
                                        .and_then(|row| row.cells.as_ref())
                                        .and_then(|cells| cells.get(column))
                                {
                                    crate::clipboard::write(value.clone(), cx);
                                }
                            }))
                            .child(
                                value[..value.floor_char_boundary(4096)].replace(['\n', '\r'], " "),
                            ),
                    );
                }
                return line.into_any_element();
            }
        } else {
            line = line.w_full().overflow_hidden();
        }
        match row.style {
            Style::Heading => {
                line = line
                    .text_color(p.muted)
                    .text_size(px((p.ui_size - 2.).max(11.)))
                    .font_weight(FontWeight::MEDIUM)
            }
            Style::Muted | Style::Deleted => line = line.text_color(p.muted),
            Style::Folder => {
                let expanded = matches!(row.action, Some(Action::Folder { expanded: true, .. }));
                line = line
                    .child(icon(
                        if expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        },
                        p.muted,
                    ))
                    .child(icon(
                        if expanded {
                            IconName::FolderOpen
                        } else {
                            IconName::Folder
                        },
                        p.muted,
                    ));
            }
            Style::File | Style::Change { .. } => line = line.child(icon(IconName::File, p.muted)),
            Style::Agent => line = line.child(icon(IconName::Bot, p.muted)),
            Style::Tool => line = line.child(icon(IconName::SquareTerminal, p.muted)),
            Style::Addition => line = line.bg(p.success.opacity(0.10)).text_color(p.success),
            Style::Deletion => line = line.bg(p.danger.opacity(0.10)).text_color(p.danger),
            Style::Hunk => line = line.bg(p.code).text_color(p.muted),
            Style::Code | Style::Normal => (),
        }
        if comment
            && self
                .screen
                .page
                .diff_range
                .is_some_and(|r| r.contains(index))
        {
            line = line.bg(p.selected);
        }
        if selectable {
            let id = gpui::SharedString::from(format!("source-{}-{index}", self.generation));
            let text = gpui_base::SelectableText::new(id, row.text.clone()).in_paint_order();
            if wrap {
                return line
                    .child(div().flex_1().min_w_0().child(text))
                    .into_any_element();
            }
            return line.child(text).into_any_element();
        }
        line = line.child(
            div()
                .when(!is_code, |this| this.flex_1().min_w_0().truncate())
                .when(matches!(row.style, Style::Deleted), |this| {
                    this.line_through()
                })
                .when(wrap, |this| this.flex_1().min_w_0())
                .child(row.text.clone()),
        );
        if !is_code {
            if let Style::Change {
                additions,
                deletions,
            } = row.style
            {
                line = line
                    .child(div().text_color(p.success).child(format!("+{additions}")))
                    .child(div().text_color(p.danger).child(format!("−{deletions}")));
            }
            if !row.note.is_empty() {
                line = line.child(
                    div()
                        .text_color(p.muted)
                        .text_size(px((p.ui_size - 2.).max(11.)))
                        .child(row.note.clone()),
                );
            }
            if matches!(self.screen.location, Location::Root(Tab::Files))
                && let Some(mark) = self.screen.page.git_marks.mark(row)
            {
                let color = match mark {
                    "A" | "U" => p.success,
                    "D" => p.danger,
                    "M" => p.warning,
                    _ => p.muted,
                };
                line = line.child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .child(mark),
                );
            }
            if matches!(row.action, Some(Action::Session(_))) {
                line = line.child(icon(IconName::ArrowRight, p.muted))
            }
            if matches!(row.action, Some(Action::Copy)) {
                line = line.child(icon(IconName::Copy, p.muted))
            }
        }
        line.into_any_element()
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "driver")]
        {
            self.renders += 1;
        }
        let p = crate::theme::Palette::current(cx);
        let mut root = div()
            .id("inspector")
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(p.panel)
            .text_size(px((p.ui_size - 1.).max(11.)))
            .text_color(p.foreground)
            .border_l_1()
            .border_color(p.border)
            .child(self.tabs(cx));
        if !self.visible || self.session.is_none() {
            return root
                .child(
                    div()
                        .p_3()
                        .text_color(p.muted)
                        .child("Open a session to inspect its workspace."),
                )
                .into_any_element();
        }
        if self.file_limit_reached() {
            root = root.child(
                div()
                    .p_2()
                    .text_color(p.muted)
                    .child("Close a file tab before opening another file."),
            );
        }
        if matches!(self.screen.location, Location::Root(Tab::New)) {
            return root.child(self.open_page(cx)).into_any_element();
        }
        self.mount_document(cx);
        self.mount_office(cx);
        if let Some(picture) = &mut self.screen.page.image {
            picture.mount(cx);
        }
        self.sync_document_number(window, cx);
        if !self.can_expand_file() && !self.rereading {
            self.document_expanded = false;
        }
        root = root.child(self.navigation(cx));
        if let Some(results) = self.file_results(cx) {
            return root.child(results).into_any_element();
        }
        if let Some(error) = &self.error {
            root = root.child(
                div()
                    .px_3()
                    .py_2()
                    .text_color(p.danger)
                    .child(error.clone()),
            );
        }
        let page = &self.screen.page;
        if !self.shows_body() && !page.title.is_empty() {
            root = root.child(div().px_3().py_1().text_color(p.muted).child("Loading…"));
        }
        if page.checked
            && self.shows_body()
            && self.error.is_none()
            && matches!(&self.screen.location, Location::File { .. })
        {
            let generation = self.generation;
            let mut tools = strip(p.border).h_auto().min_h(px(38.)).flex_wrap();
            let frame = self.html_frame(cx);
            if !self.document_expanded
                && let Some(target) = self.html_offer()
            {
                tools = self.html_tools(tools, target, frame.as_ref(), cx);
            }
            if !page.audio {
                tools = tools.child(
                    icon_button("copy-file-path", IconName::Copy, "Copy path").on_click(
                        cx.listener(move |this, _, _, cx| {
                            if this.generation == generation {
                                crate::clipboard::write(this.screen.page.title.clone(), cx);
                            }
                        }),
                    ),
                );
            }
            if self.document_index().is_some() {
                tools = self.document_zoom_controls(tools, cx);
                root = root.on_key_down(cx.listener(Self::document_key));
            } else if page.image.is_some() {
                for (id, label, zoom) in [
                    ("fit-picture", "Fit", 0),
                    ("actual-picture", "100%", 1),
                    ("zoom-picture", "200%", 2),
                ] {
                    tools = tools.child(Button::new(id).ghost().small().label(label).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if this.generation == generation {
                                this.screen.page.zoom = zoom;
                                cx.notify();
                            }
                        }),
                    ));
                }
            }
            if page.document.is_none()
                && page.rows.is_empty()
                && !page.notice.is_empty()
                && page.title.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(ext.to_ascii_lowercase().as_str(), "docx" | "pptx" | "pdf")
                })
            {
                tools = tools.child(
                    Button::new("retry-document")
                        .small()
                        .ghost()
                        .label("Retry")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.generation == generation {
                                this.reload(window, cx);
                            }
                        })),
                );
            }
            if self.can_expand_file() {
                let expand = Button::new("expand-document")
                    .track_focus(&self.expand_button)
                    .small()
                    .ghost()
                    .label(if self.document_expanded {
                        "Return to panel"
                    } else {
                        "Expand file"
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.generation == generation {
                            this.toggle_document_size(window, cx);
                        }
                    }));
                #[cfg(feature = "driver")]
                let expand = expand.key_context("DriverExpandFile");
                tools = tools.child(expand);
            }
            if page.markdown.is_some() {
                tools = tools.child(
                    Button::new("markdown-mode")
                        .ghost()
                        .small()
                        .label(if page.preview_markdown {
                            "Source"
                        } else {
                            "Preview"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.generation == generation {
                                let page = &mut this.screen.page;
                                page.preview_markdown = !page.preview_markdown;
                                cx.notify();
                            }
                        })),
                );
            }
            if page.document.is_none()
                && page.code
                && (page.rows.first().is_some_and(|r| r.cells.is_some())
                    || self.screen.table_source)
                && page.title.rsplit_once('.').is_some_and(|(_, ext)| {
                    ext.eq_ignore_ascii_case("csv") || ext.eq_ignore_ascii_case("tsv")
                })
            {
                let table = page.rows.first().is_some_and(|r| r.cells.is_some());
                tools = tools.child(
                    Button::new("table-source")
                        .small()
                        .ghost()
                        .label(if table { "Source" } else { "Table" })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if this.generation == generation {
                                this.file_window(table.then_some(1), table, w, cx);
                            }
                        })),
                );
            }
            if !page.audio {
                let preferred = Button::new("preferred-editor");
                #[cfg(feature = "driver")]
                let preferred = preferred.key_context("DriverPreferredEditor");
                tools = tools.child(div().flex_1()).child(
                    preferred
                        .small()
                        .ghost()
                        .label("Open in preferred editor")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.generation == generation {
                                this.open_editor(cx);
                            }
                        })),
                );
                root = root.child(tools).children(self.editor_notice(cx));
                if let Some(frame) = frame {
                    return root.child(self.html_body(frame, cx)).into_any_element();
                }
            }
        }
        if let Some(tabs) = self.sheet_tabs(cx) {
            root = root.child(tabs);
        }
        if !page.notice.is_empty() {
            root = root.child(
                div()
                    .px_3()
                    .py_2()
                    .text_color(p.muted)
                    .text_size(px(12.))
                    .child(page.notice.clone()),
            );
        }
        if page.audio
            && !self.loading
            && let Some(s) = &self.session
        {
            let card = self.media.update(cx, |media, cx| {
                media.render_item(
                    &s.id,
                    &page.title,
                    "Open in preferred editor",
                    crate::media::Card::Audio(&page.title),
                    p,
                    window,
                    cx,
                )
            });
            root = root.child(div().p_3().child(card));
        } else if let Some(markdown) = self.markdown_view() {
            root = root.child(markdown);
        } else if let Some((reader, _)) = &self.screen.document_view {
            root = root.child(reader.clone());
        } else if let Some(body) = self.office_body(cx) {
            root = root.children(body);
        } else if let Some(image) = page.image.as_ref().and_then(|image| image.pixels()) {
            let content = img(image).object_fit(ObjectFit::Contain);
            let image = if page.zoom == 0 {
                content.size_full()
            } else {
                let (w, h) = page.image_size;
                content
                    .w(px(w as f32 * f32::from(page.zoom)))
                    .h(px(h as f32 * f32::from(page.zoom)))
                    .flex_none()
            };
            root = root.child(
                div()
                    .id("inspector-image")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_scroll()
                    .p_3()
                    .child(image),
            );
        } else if let Some(state) = &self.screen.wrapped {
            let rows = gpui::list(
                state.clone(),
                cx.processor(|this, index: usize, _, cx| {
                    this.screen
                        .page
                        .rows
                        .get(index)
                        .map(|row| this.row(index, row, cx))
                        .unwrap_or_else(|| div().into_any_element())
                }),
            );
            let body = div().flex_1().min_h_0().w_full().child(rows.size_full());
            root = root.child(self.diff_body(body, cx));
        } else if !page.rows.is_empty() {
            let mut list = uniform_list(
                "inspector-lines",
                page.rows.len(),
                cx.processor(|this, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|index| {
                            this.screen
                                .page
                                .rows
                                .get(index)
                                .map(|row| this.row(index, row, cx))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.screen.scroll)
            .size_full();
            if page.code {
                list = list
                    .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                    .with_width_from_item(page.widest);
            }
            let body = div()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .child(list);
            if matches!(self.screen.location, Location::Root(Tab::Files)) {
                let tree = body
                    .id("files-tree")
                    .tab_index(0)
                    .aria_label("Workspace files")
                    .on_key_down(cx.listener(Self::tree_key_down));
                #[cfg(feature = "driver")]
                let tree = tree.key_context("DriverFileTree");
                root = root.child(tree);
            } else {
                root = root.child(self.diff_body(body, cx));
            }
        } else {
            root = root.child(div().flex_1());
        }
        if self.changes_selected()
            && let Some(editor) = self.editor(cx)
        {
            root = root.child(editor)
        }
        let expanded = self.expanded_file();
        if expanded || self.document_number.is_some() {
            root = root.capture_key_down(cx.listener(Self::document_escape));
            if !expanded {
                root = root.track_focus(&self.preview_focus);
            }
        }
        if expanded {
            let size = window.viewport_size();
            let overlay = root
                .w(size.width)
                .h(size.height)
                .occlude()
                .role(gpui::Role::Dialog)
                .aria_label(page.title.clone())
                .focus_trap("inspector", &self.preview_focus);
            // Keep the same element path so Markdown, image scroll and text
            // selection stay with the original viewer at either size.
            return div()
                .size_full()
                .child(gpui::deferred(
                    gpui::anchored()
                        .position(gpui::point(px(0.), px(0.)))
                        .child(overlay),
                ))
                .into_any_element();
        }
        root.into_any_element()
    }
}
