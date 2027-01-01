use super::{
    Action, Inspector, InspectorEvent, Location, Row, Screen, Style, Tab,
    names::{file_glyph, file_name},
    session::Detail,
    tabs::strip::{control, glyph},
    viewer::{message, pending, scroll_area, tool},
};
use crate::tooltip::Tooltip;
use crate::{
    media::viewer::{PictureView, Source},
    message::syntax::Token,
    theme::Palette,
};
use bytebite_code_contracts::HistoryWindow;
use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, ListHorizontalSizingBehavior, ObjectFit,
    SharedString, StyledImage, Window, div, img, prelude::*, px, uniform_list,
};
use gpui_base::FocusTrapElement;
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use std::ops::Range;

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

    /// The header of a page below the Subagents list.
    fn navigation(&self, cx: &mut Context<Self>) -> Div {
        let page = &self.screen.page;
        let p = Palette::current(cx);
        let mut header = div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .min_h(px(40.))
            .gap(px(6.))
            .py(px(8.))
            .pl(px(8.))
            .pr(px(12.))
            .border_b_1()
            .border_color(p.border)
            .text_size(px(p.ui_size))
            .line_height(px(20.));
        if !self.back.is_empty() {
            let generation = self.generation;
            let back = tool(
                "back",
                "arrow-left",
                "Back to subagents",
                None,
                p,
                cx,
                move |this, window, cx| {
                    if this.generation == generation {
                        this.go_back(window, cx);
                    }
                },
            );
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
                .child(title.clone())
                .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx)),
        );
        if !page.subtitle.is_empty() {
            header = header.child(
                div()
                    .flex_none()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .text_color(p.muted)
                    .child(page.subtitle.clone()),
            );
        }
        let Location::Detail(Detail::Child(target, _)) = &self.screen.location else {
            return header;
        };
        let Some(history) = page.child_history.as_ref().filter(|_| {
            !self.loading
                && self.error.is_none()
                && self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.id == target.parent && !s.archived)
        }) else {
            return header;
        };
        let generation = self.generation;
        for (id, icon, tip, cursor) in [
            (
                "older-child",
                "chevron-up-md",
                "Earlier messages",
                history.older.as_ref(),
            ),
            (
                "newer-child",
                "chevron-down-md",
                "Later messages",
                history.newer.as_ref(),
            ),
        ] {
            let Some(cursor) = cursor.cloned() else {
                continue;
            };
            let target = target.clone();
            header = header.child(tool(id, icon, tip, None, p, cx, move |this, window, cx| {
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
                this.screen = Screen::new(Location::Detail(Detail::Child(target.clone(), page)));
                this.reload(window, cx);
            }));
        }
        #[cfg(feature = "driver")]
        let probe = child_probe(cx, format!("open-child-{}-{}", target.epoch, target.item));
        let target = target.clone();
        let open = control(
            SharedString::from(format!("open-child-{}-{}", target.epoch, target.item)),
            "Open session",
            p,
            cx,
            move |_, this, _, cx| {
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
            },
        )
        .h(px(24.))
        .px(px(4.))
        .font_weight(FontWeight::MEDIUM)
        .child("Open session");
        #[cfg(feature = "driver")]
        let open = open.relative().children(probe);
        header.child(open)
    }

    /// A row of the file tree, in the shape of the beta's.
    fn tree_row(&self, index: usize, row: &Row, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let folder = match &row.action {
            Some(Action::Folder { expanded, .. }) => Some(*expanded),
            _ => None,
        };
        let more = matches!(row.action, Some(Action::More(_)));
        let entry = folder.is_some() || matches!(row.style, Style::File | Style::Deleted);
        let unavailable = row.action.is_none() && !row.note.is_empty();
        let ignored = row.ignored;
        let mark = self.screen.page.git_marks.mark(row);
        let spoken = match mark {
            Some("A") => ", Added",
            Some("U") => ", Untracked",
            Some("M") => ", Modified",
            Some("D") => ", Deleted",
            Some(_) => ", contains changes",
            None => "",
        };
        let label = format!(
            "{}{spoken}{}{}",
            row.text,
            if unavailable { ", unavailable" } else { "" },
            if ignored { ", ignored" } else { "" }
        );
        let tip = if unavailable {
            format!("{} · {}", row.text, row.note)
        } else {
            row.text.clone()
        };
        let box_14 = || {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(14.))
        };
        let mut line = div()
            .id(("inspector-row", index))
            .aria_label(label)
            .flex()
            .items_center()
            .h(px(28.))
            .gap(px(6.))
            .pl(px(4. + row.depth.min(7) as f32 * 12.))
            .pr(px(12.))
            .rounded(px(8.))
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .when(self.screen.page.tree_focus == Some(index), |line| {
                line.bg(p.hover)
            })
            .child(box_14().children(if more {
                Some(glyph("dots-horizontal", 14., p.muted))
            } else {
                folder.map(|expanded| {
                    glyph(
                        if expanded {
                            "chevron-down-md"
                        } else {
                            "chevron-right-md"
                        },
                        14.,
                        p.muted,
                    )
                })
            }))
            .when(entry || unavailable, |line| {
                line.child(glyph(
                    match folder {
                        Some(true) => "folder-open",
                        Some(false) => "folder",
                        None => file_glyph(&row.text),
                    },
                    16.,
                    p.muted,
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(if !entry || ignored || unavailable {
                        p.muted
                    } else {
                        p.foreground
                    })
                    .when(matches!(row.style, Style::Deleted), |name| {
                        name.line_through()
                    })
                    .child(if entry && folder.is_none() {
                        file_name(&row.text)
                    } else {
                        div().truncate().child(row.text.clone())
                    }),
            )
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
        if let Some(mark) = mark {
            line = line.child(match mark {
                // A folder that holds changes.
                "•" => box_14()
                    .w(px(12.))
                    .child(div().size(px(4.)).rounded_full().bg(p.muted)),
                letter => div()
                    .w(px(12.))
                    .flex_none()
                    .text_center()
                    .font_family(crate::scene::mono_font_family(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(match letter {
                        "M" => p.git_modified(),
                        "D" => p.git_deleted(),
                        _ => p.git_added(),
                    })
                    .child(letter),
            });
        }
        if unavailable {
            line = line.child(
                div()
                    .flex_none()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .text_color(p.muted)
                    .child("Unavailable"),
            );
        }
        if !self.loading && self.screen.row_action(row).is_some() {
            let generation = self.generation;
            line = line
                .hover(move |line| line.bg(p.hover))
                .active(move |line| line.bg(p.pressed))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.generation == generation {
                        this.activate(index, window, cx)
                    }
                }));
        }
        // A list lays out its rows without their margins.
        div().w_full().px(px(4.)).child(line).into_any_element()
    }

    fn row(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::current(cx);
        if matches!(self.screen.location, Location::Root(Tab::Files)) {
            return self.tree_row(index, row, p, cx);
        }
        let is_code = self.screen.page.code;
        let wrap = self.screen.wrapped.is_some();
        let height = if row.cells.is_some() {
            29.
        } else if is_code {
            (p.code_size * 16. / 12.).round()
        } else {
            (p.ui_size + 16.).max(28.)
        };
        let mut line = div()
            .id(("inspector-row", index))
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
        let selectable = is_code
            && matches!(self.screen.location, Location::File { .. })
            && matches!(row.action, Some(Action::Copy));
        let enabled = !selectable && self.screen.row_action(row).is_some();
        if enabled {
            let generation = self.generation;
            line = line.cursor_pointer().hover(move |this| this.bg(p.hover));
            line = line.on_click(cx.listener(move |this, _, window, cx| {
                if this.generation == generation {
                    this.activate(index, window, cx)
                }
            }));
            if matches!(row.action, Some(Action::Copy)) {
                line = line.tooltip(|window, cx| Tooltip::new("Copy text").build(window, cx));
            } else if !is_code {
                let label = row.text.clone();
                line =
                    line.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx));
            }
        }
        if is_code {
            line = line
                .font_family(crate::scene::mono_font_family(cx))
                .text_size(px(p.code_size))
                .text_color(p.code_text());
            let linked = self
                .screen
                .page
                .highlight
                .as_ref()
                .is_some_and(|range| range.contains(&index));
            if !row.note.is_empty() {
                let gutter = div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(if linked { p.foreground } else { p.chat_faint() })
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
            if linked {
                line = line.bg(p.hover);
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
            Style::Muted => line = line.text_color(p.muted),
            Style::Agent => line = line.child(glyph("robot", 14., p.muted)),
            Style::Code | Style::Normal | Style::File | Style::Folder | Style::Deleted => (),
        }
        if selectable {
            let id = SharedString::from(format!("source-{}-{index}", self.generation));
            let tokens = row.tokens.iter().map(|(span, token)| {
                let color = match token {
                    Token::Comment => p.chat_faint(),
                    token => token.color(p.dark),
                };
                (
                    span.clone(),
                    HighlightStyle {
                        color: Some(color),
                        ..Default::default()
                    },
                )
            });
            let text = gpui_base::SelectableText::new(id, row.text.clone())
                .in_paint_order()
                .highlights(tokens);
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
                .when(wrap, |this| this.flex_1().min_w_0())
                .child(row.text.clone()),
        );
        if !is_code {
            if !row.note.is_empty() {
                line = line.child(
                    div()
                        .text_color(p.muted)
                        .text_size(px((p.ui_size - 2.).max(11.)))
                        .child(row.note.clone()),
                );
            }
            if matches!(row.action, Some(Action::Copy)) {
                line = line.child(glyph("copy", 14., p.muted))
            }
        }
        line.into_any_element()
    }
}

impl Inspector {
    /// An opened picture, which a click shows over the whole window.
    fn picture(&self, p: Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let page = &self.screen.page;
        let pixels = page.image.as_ref()?.pixels()?;
        let generation = self.generation;
        let (width, height) = (page.image_size.0 as f32, page.image_size.1 as f32);
        let name = super::names::split_path(&page.title).1.to_owned();
        // The whole picture at its own size, or as large as 384 px allows.
        let scale = (384. / height.max(1.)).min(1.);
        let open = control(
            "open-picture",
            format!("Open image: {name}"),
            p,
            cx,
            move |_, this, window, cx| {
                if this.generation == generation && !this.document_expanded {
                    this.toggle_document_size(window, cx);
                }
            },
        )
        .flex_shrink(1.)
        .max_w_full()
        .hover(|open| open.bg(gpui::transparent_black()))
        .child(
            img(pixels)
                .object_fit(ObjectFit::Contain)
                .w(px((width * scale).max(1.)))
                .max_w_full()
                .h(px((height * scale).max(1.)))
                .rounded(px(8.)),
        );
        Some(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .p(px(16.))
                .child(open)
                .child(
                    div()
                        .text_size(px((p.ui_size - 2.).max(10.)))
                        .line_height(px(16.))
                        .text_color(p.muted)
                        .child(page.subtitle.clone()),
                )
                .overflow_y_scrollbar()
                .into_any_element(),
        )
    }

    /// The expanded picture, over the whole window.
    fn picture_overlay(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = &self.screen.page;
        let pixels = page.image.as_ref()?.pixels()?;
        let name = super::names::split_path(&page.title).1.to_owned();
        let detail = page.subtitle.clone();
        let view = match &self.picture_view {
            Some(view) => view.clone(),
            None => {
                let this = cx.weak_entity();
                let view = cx.new(|_| {
                    PictureView::new(move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if this.document_expanded {
                                this.toggle_document_size(window, cx);
                            }
                        });
                    })
                });
                self.picture_view.insert(view).clone()
            }
        };
        view.update(cx, |view, _| view.show(Source::Still(pixels), name, detail));
        let size = window.viewport_size();
        Some(
            gpui::deferred(
                gpui::anchored()
                    .position(gpui::point(px(0.), px(0.)))
                    .child(
                        div()
                            .id("expanded-picture")
                            .relative()
                            .w(size.width)
                            .h(size.height)
                            .role(gpui::Role::Dialog)
                            .aria_label(self.screen.page.title.clone())
                            .capture_key_down(cx.listener(Self::document_escape))
                            .on_key_down(cx.listener(Self::picture_key))
                            .child(view)
                            .focus_trap("expanded-picture", &self.preview_focus),
                    ),
            )
            .into_any_element(),
        )
    }

    fn picture_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let pressing = matches!(key, "enter" | "space");
        if event.keystroke.modifiers.platform
            || event.keystroke.modifiers.control
            || event.keystroke.modifiers.alt
            || pressing && !self.preview_focus.is_focused(window)
        {
            return;
        }
        let Some(view) = self.picture_view.clone() else {
            return;
        };
        if view.update(cx, |view, cx| view.key(key, window, cx)) {
            window.prevent_default();
            cx.stop_propagation();
        }
    }

    /// The Files tab: the tree, or what stands in its place.
    fn files_body(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let page = &self.screen.page;
        let body = div().flex().flex_col().flex_1().min_h_0().w_full();
        if page.rows.is_empty() {
            return body.child(if let Some(error) = &self.error {
                self.failed(error.clone(), p, cx)
            } else if page.binding.is_some() && !self.loading {
                message(p).child("This workspace has no files yet.")
            } else {
                pending("Loading files…", p)
            });
        }
        let note = |text: &String| {
            div()
                .flex_none()
                .px(px(12.))
                .py(px(8.))
                .text_size(px((p.ui_size - 2.).max(10.)))
                .line_height(px(16.))
                .text_color(p.muted)
                .child(text.clone())
        };
        let tree = div()
            .id("files-tree")
            .role(gpui::Role::Tree)
            .tab_index(0)
            .aria_label("Project files")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .on_key_down(cx.listener(Self::tree_key_down))
            .child(scroll_area(self.lines(cx).size_full(), &self.screen.scroll));
        #[cfg(feature = "driver")]
        let tree = tree.key_context("DriverFileTree");
        body.children(
            self.error
                .as_ref()
                .map(|error| note(error).text_color(p.danger)),
        )
        .children((!page.notice.is_empty()).then(|| note(&page.notice)))
        .child(tree)
    }

    fn lines(&self, cx: &mut Context<Self>) -> gpui::UniformList {
        uniform_list(
            "inspector-lines",
            self.screen.page.rows.len(),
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
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "driver")]
        {
            self.renders += 1;
        }
        let p = Palette::current(cx);
        let mut root = div()
            .id("inspector")
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(crate::appearance::page(cx))
            .text_size(px((p.ui_size - 1.).max(11.)))
            .text_color(p.foreground)
            .border_l_1()
            .border_color(p.border)
            .child(self.tab_strip(Some(window), cx));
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
        if matches!(self.screen.location, Location::Root(Tab::Changes)) {
            return root
                .child(self.changes_panel(window, cx))
                .into_any_element();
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
        let file = matches!(self.screen.location, Location::File { .. });
        if matches!(self.screen.location, Location::Root(Tab::Files)) {
            let root = root.child(self.file_toolbar(cx));
            return match self.file_results(cx) {
                Some(results) => root.child(results),
                None => root.child(self.files_body(p, cx)),
            }
            .into_any_element();
        }
        if matches!(self.screen.location, Location::Root(Tab::Session)) {
            // A failed refresh says so above the children it already had.
            return if self.screen.page.agents.is_some() {
                root.children(self.error.as_ref().map(|error| {
                    div()
                        .flex_none()
                        .px(px(12.))
                        .py(px(8.))
                        .text_color(p.danger)
                        .child(error.clone())
                }))
                .child(self.agents_list(window, cx))
            } else if let Some(error) = &self.error {
                root.child(self.failed(error.clone(), p, cx))
            } else {
                root.child(pending("Loading content…", p))
            }
            .into_any_element();
        }
        root = root.child(if file {
            self.file_header(cx)
        } else {
            self.navigation(cx)
        });
        if let Some(error) = &self.error {
            return root
                .child(self.failed(error.clone(), p, cx))
                .into_any_element();
        }
        if !self.shows_body()
            && (self.screen.page.rows.is_empty() || self.screen.page.title.is_empty())
        {
            return root
                .child(pending(
                    if file {
                        "Loading file"
                    } else {
                        "Loading content…"
                    },
                    p,
                ))
                .into_any_element();
        }
        if file && self.screen.page.checked && self.shows_body() {
            root = root.children(self.editor_notice(cx));
            if let Some(frame) = self.html_frame(cx) {
                return root.child(self.html_body(frame, cx)).into_any_element();
            }
            if self.document_index().is_some() {
                root = root.on_key_down(cx.listener(Self::document_key));
            }
            root = root.children(self.position_bar(cx));
        }
        let page = &self.screen.page;
        if let Some(tabs) = self.sheet_tabs(cx) {
            root = root.child(tabs);
        }
        // A file without lines says why in the middle of its place.
        let empty = file && !page.code && page.document.is_none() && page.image.is_none();
        if empty
            && !page.audio
            && let Some(reason) = page
                .rows
                .first()
                .map(|row| &row.text)
                .or_else(|| (!page.notice.is_empty()).then_some(&page.notice))
        {
            let document = page.title.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(ext.to_ascii_lowercase().as_str(), "docx" | "pptx" | "pdf")
            });
            return root
                .child(if document && page.rows.is_empty() {
                    self.failed(reason.clone(), p, cx)
                } else {
                    message(p).child(reason.clone())
                })
                .into_any_element();
        }
        if !page.notice.is_empty() {
            root = root.child(
                div()
                    .flex_none()
                    .px(px(12.))
                    .py(px(8.))
                    .text_color(p.muted)
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .line_height(px(16.))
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
                    self.shared.open_label(),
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
        } else if let Some(picture) = self.picture(p, cx) {
            root = root.child(picture);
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
            root = root.child(scroll_area(rows.size_full(), state));
        } else if !page.rows.is_empty() {
            let code = page.code;
            let widest = page.widest;
            let mut list = self.lines(cx).size_full();
            if code {
                list = list
                    .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                    .with_width_from_item(widest);
            }
            root = root.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(list)
                    .scrollbar(
                        &self.screen.scroll,
                        if code {
                            ScrollbarAxis::Both
                        } else {
                            ScrollbarAxis::Vertical
                        },
                    ),
            );
        } else {
            root = root.child(div().flex_1());
        }
        let pictured = self.expanded_file() && self.screen.page.image.is_some();
        if pictured && let Some(overlay) = self.picture_overlay(window, cx) {
            return div()
                .size_full()
                .child(root)
                .child(overlay)
                .into_any_element();
        }
        // It would hold the pixels of a picture that is no longer open.
        self.picture_view = None;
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
                // The panel can be translucent. This covers the whole window.
                .bg(p.background)
                .occlude()
                .role(gpui::Role::Dialog)
                .aria_label(self.screen.page.title.clone())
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
