//! Only the visible slides and their neighbors own graphics. The tab keeps a revision-bound scroll
//! anchor, never a workbook, an archive reader or a slide task.
use super::super::navigation;
use super::{
    Format, Page,
    layout::{Block, Body},
};
use crate::{
    inspector::{Inspector, viewer},
    theme::Palette,
};
use gpui::{
    AnyElement, Context, FontWeight, ListAlignment, ListOffset, ListState, Pixels, ScrollHandle,
    Window, canvas, div, list, prelude::*, px, relative,
};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
};

pub(in crate::inspector) struct Anchor {
    revision: String,
    binding: String,
    pub(in crate::inspector) list: ListState,
    sheet: usize,
    tabs: ScrollHandle,
}

impl Anchor {
    pub(in crate::inspector) fn bookmark(&self) -> Option<(String, usize)> {
        (self.sheet != 0).then(|| (self.binding.clone(), self.sheet))
    }

    fn matches(&self, page: &Page) -> bool {
        page.revision.as_ref() == Some(&self.revision)
            && page.binding.as_ref() == Some(&self.binding)
    }
}

/// The width of a Word page over the window, at no zoom.
const PAGE: f32 = 820.;

impl Inspector {
    pub(in crate::inspector) fn mount_office(&mut self, cx: &mut Context<Self>) {
        self.screen.page.office.pictures.mount(cx);
        let page = &self.screen.page;
        let Some(doc) = &page.document else { return };
        if doc.source.format == Format::Pdf {
            return;
        }
        if self.screen.office.as_ref().is_none_or(|a| !a.matches(page)) {
            let state = ListState::new(doc.count, ListAlignment::Top, px(80.));
            // New bytes in the same file keep the page the reader was on.
            if let Some(last) = &self.screen.office
                && last.binding == doc.source.binding
                && doc.count > 0
            {
                let top = last.list.logical_scroll_top();
                state.scroll_to(if top.item_ix < doc.count {
                    top
                } else {
                    ListOffset {
                        item_ix: doc.count - 1,
                        offset_in_item: px(0.),
                    }
                });
            }
            let weak = cx.weak_entity();
            state.set_scroll_handler(move |_, _, cx| {
                _ = weak.update(cx, |_, cx| cx.notify());
            });
            if doc.source.format == Format::Pptx {
                let owner = cx.weak_entity();
                state.set_item_measurement_readiness(move |index, cx| {
                    owner.upgrade().is_some_and(|view| {
                        let content = &view.read(cx).screen.page.office;
                        content.pages.contains_key(&index) || content.failed.contains(&index)
                    })
                });
            }
            self.slide_task = None;
            self.screen.office = Some(Anchor {
                revision: doc.source.revision.clone(),
                binding: doc.source.binding.clone(),
                list: state,
                sheet: 0,
                tabs: ScrollHandle::new(),
            });
        }
        if let Some(anchor) = &mut self.screen.office
            && anchor.sheet != doc.index
        {
            anchor.tabs.scroll_to_item(doc.index.min(3));
            anchor.sheet = doc.index;
        }
        if doc.source.format == Format::Pptx
            && let Some(anchor) = &self.screen.office
        {
            let range = navigation::nearby(&anchor.list);
            // Drop the obsolete future so its cooperative worker releases
            // the range reader instead of blocking a jump to a distant page.
            if self
                .slide_task
                .as_ref()
                .is_some_and(|(index, _)| !range.contains(index))
            {
                self.slide_task = None;
            }
            let content = &mut self.screen.page.office;
            content.pages.retain(|i, _| range.contains(i));
            content.failed.retain(|i| range.contains(i));
        }
    }

    pub(in crate::inspector) fn office_index(&self) -> Option<usize> {
        let page = &self.screen.page;
        if !matches!(
            page.document.as_ref()?.source.format,
            Format::Docx | Format::Pptx
        ) {
            return None;
        }
        let anchor = self.screen.office.as_ref().filter(|a| a.matches(page))?;
        Some(navigation::current(&anchor.list))
    }

    pub(in crate::inspector) fn zoom_office(&mut self, cx: &mut Context<Self>) {
        if let Some(anchor) = &self.screen.office {
            anchor.list.remeasure();
            cx.notify();
        }
    }

    pub(in crate::inspector) fn office_jump(&self, index: usize) -> bool {
        if self.office_index().is_none() {
            return false;
        }
        if let Some(anchor) = &self.screen.office {
            anchor.list.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
        }
        true
    }

    pub(in crate::inspector) fn sheet_tabs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = &self.screen.page;
        let doc = page.document.as_ref()?;
        if page.office.sheets.is_empty() {
            return None;
        }
        let generation = self.generation;
        let p = Palette::current(cx);
        let mut strip = div()
            .id("workbook-sheets")
            .track_scroll(&self.screen.office.as_ref()?.tabs)
            .flex()
            .flex_none()
            .w_full()
            .overflow_x_scroll()
            .border_b_1()
            .border_color(p.border);
        // Window very large workbooks around the active sheet. The adjacent
        // controls remain available even with thousands of sheets.
        let start = doc.index.saturating_sub(3);
        for (i, name) in page.office.sheets.iter().enumerate().skip(start).take(8) {
            let label = if name.is_empty() {
                format!("Sheet {}", i + 1)
            } else {
                name.clone()
            };
            strip = strip.child(
                div()
                    .id(("sheet-tab", i))
                    .flex_none()
                    .px_2()
                    .py_1()
                    .max_w(px(160.))
                    .truncate()
                    .when(i == doc.index, |el| {
                        el.bg(p.selected).border_b_2().border_color(p.accent)
                    })
                    .when(i != doc.index, |el| {
                        el.cursor_default().hover(move |el| el.bg(p.hover))
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.generation == generation {
                            this.document_part(i, window, cx);
                        }
                    })),
            );
        }
        Some(strip.into_any_element())
    }

    pub(in crate::inspector) fn office_body(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<[AnyElement; 2]> {
        let current = self.office_index()?;
        let state = self.screen.office.as_ref()?.list.clone();
        let size = state.viewport_bounds().size;
        let nearby = navigation::nearby(&state);
        let owner = cx.weak_entity();
        let before = nearby.clone();
        let after = state.clone();
        let generation = self.generation;
        // Runs after the list has laid out the same frame. Only a different
        // size, page or neighbor needs another one.
        let settle = canvas(
            move |_, window, _| {
                if after.viewport_bounds().size == size
                    && navigation::nearby(&after) == before
                    && navigation::current(&after) == current
                {
                    return;
                }
                window.on_next_frame(move |_, cx| {
                    _ = owner.update(cx, |view, cx| {
                        if view.generation == generation {
                            cx.notify();
                        }
                    });
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let weak = cx.weak_entity();
        let pages = list(state.clone(), move |index, window, cx| {
            weak.update(cx, |view, cx| {
                view.office_page(index, nearby.contains(&index), size, window, cx)
            })
            .unwrap_or_else(|_| div().into_any_element())
        })
        .size_full();
        let pages = viewer::scroll_area(pages, &state);
        Some([pages.into_any_element(), settle.into_any_element()])
    }

    fn office_page(
        &mut self,
        index: usize,
        nearby: bool,
        viewport: gpui::Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = Palette::current(cx);
        let page = &self.screen.page;
        let Some(doc) = page.document.as_ref() else {
            return div().into_any_element();
        };
        let slide = doc.source.format == Format::Pptx;
        let zoom = self.screen.document_zoom.scale();
        let row = div()
            .px_3()
            .py_1()
            .w_full()
            .min_h(if index + 1 == doc.count {
                viewport.height
            } else {
                viewport.height / 5.
            });
        if let Some(Body::Slide(scene)) = page.office.pages.get(&index) {
            return row
                .child(scene.paper(index, viewport, zoom))
                .into_any_element();
        }
        let mut paper = div()
            .id(("office-paper", index))
            .flex()
            .flex_col()
            .w_full()
            .min_h(px(if slide { 220. } else { 450. } * zoom))
            // Over the window a page is as wide as one can be read.
            .when(self.covers_window(), |paper| {
                paper.max_w(px(PAGE * zoom)).mx_auto().p(px(40.))
            })
            .bg(p.background)
            .text_color(p.foreground)
            .border_1()
            .border_color(p.border)
            .when(!self.covers_window(), |paper| paper.p_4())
            .gap_2()
            .child(div().text_size(px(11.)).text_color(p.muted).child(format!(
                "{} {}",
                doc.unit,
                index + 1
            )));
        if let Some(Body::Flow(blocks)) = page.office.pages.get(&index) {
            if slide {
                paper = paper.child(
                    div()
                        .text_color(p.muted)
                        .child("Text only · Slide graphics and layout are omitted."),
                );
            }
            if blocks.is_empty() {
                paper = paper.child(
                    div()
                        .text_color(p.muted)
                        .child("No readable text on this page."),
                );
            }
            for (i, group) in blocks
                .chunk_by(|left, right| matches!((left, right), (Block::Row(_), Block::Row(_))))
                .enumerate()
            {
                if matches!(group[0], Block::Row(_)) {
                    let mut table = div().id(("office-table", i)).w_full().overflow_x_scroll();
                    for (row, block) in group.iter().enumerate() {
                        table =
                            table.child(render_block(block, row, p, zoom, &page.office.pictures));
                    }
                    paper = paper.child(table);
                } else {
                    paper = paper.child(render_block(&group[0], i, p, zoom, &page.office.pictures));
                }
            }
        } else if page.office.failed.contains(&index) {
            paper = paper.child("Could not display this slide.").child(
                Button::new("retry-slide")
                    .ghost()
                    .small()
                    .label("Retry")
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.screen.page.office.failed.remove(&index);
                        cx.notify();
                    })),
            );
        } else {
            paper = paper.child(div().text_color(p.muted).child("Loading slide…"));
            // A reread owns the workers until it has installed its page.
            if slide && self.slide_task.is_none() && nearby && !self.loading {
                let doc = doc.clone();
                let engine = self.engine.clone();
                let generation = self.generation;
                let task = cx.spawn_in(window, async move |weak, cx| {
                    let result = doc.read(engine, index).await;
                    _ = weak.update_in(cx, |view, _, cx| {
                        if view.generation != generation {
                            return;
                        }
                        view.slide_task = None;
                        if view
                            .screen
                            .office
                            .as_ref()
                            .is_none_or(|a| !navigation::nearby(&a.list).contains(&index))
                        {
                            cx.notify();
                            return;
                        }
                        let content = &mut view.screen.page.office;
                        if let Some(mut body) = result
                            .ok()
                            .and_then(|mut page| page.office.pages.remove(&index))
                        {
                            if let Body::Slide(scene) = &mut body {
                                scene.mount(cx);
                            }
                            content.pages.insert(index, body);
                        } else {
                            content.failed.insert(index);
                        }

                        cx.notify();
                    });
                });
                self.slide_task = Some((index, task));
            }
        }
        // Keep the last sheet of paper reachable at the same reading line.
        row.child(paper).into_any_element()
    }
}

fn render_block(
    block: &Block,
    index: usize,
    p: Palette,
    zoom: f32,
    pictures: &super::word::Pictures,
) -> AnyElement {
    match block {
        Block::Paragraph {
            text,
            heading,
            centered,
            indent,
        } => {
            let size = (p.ui_size
                + match heading {
                    1 => 7.,
                    2 => 3.,
                    _ => 0.,
                })
                * zoom;
            div()
                .w_full()
                .pl(px(*indent as f32 * 12.))
                .text_size(px(size))
                .line_height(relative(1.4))
                .when(*heading != 0, |el| {
                    el.font_weight(FontWeight::SEMIBOLD).pt_1()
                })
                .when(*centered, |el| el.text_center())
                .child(
                    gpui_base::SelectableText::new(("paragraph", index), text.clone())
                        .in_paint_order(),
                )
                .into_any_element()
        }
        Block::Picture(slot) => pictures.render(*slot, zoom),
        Block::Row(cells) => {
            let mut row = div()
                .id(("office-table-row", index))
                .flex()
                .w_full()
                .text_size(px(p.ui_size * zoom));
            for (i, cell) in cells.iter().enumerate() {
                let mut column = div()
                    .id(("office-column", i))
                    .flex_1()
                    .min_w(px(84. * zoom))
                    .border_1()
                    .border_color(p.border)
                    .p_1();
                let mut start = 0;
                for (part, &(end, picture)) in cell.pictures.iter().enumerate() {
                    if start < end {
                        column = column.child(
                            gpui_base::SelectableText::new(
                                ("cell", part),
                                cell.text[start..end].to_owned(),
                            )
                            .in_paint_order(),
                        );
                    }
                    column = column.child(pictures.render(picture, zoom));
                    start = end;
                }
                if start < cell.text.len() {
                    column = column.child(
                        gpui_base::SelectableText::new(
                            ("cell", cell.pictures.len()),
                            cell.text[start..].to_owned(),
                        )
                        .in_paint_order(),
                    );
                }
                row = row.child(column);
            }
            row.into_any_element()
        }
    }
}
