//! Virtual pages belong to the currently visible tab. Keep only nearby
//! rasters. A parked tab keeps a revision-bound page and offset, not a worker.
mod text_layer;
use super::{Frame, LocalWorkspace, Position, Zoom, navigation, selection::Selection};
use crate::inspector::{Inspector, Screen, viewer};
use gpui::{
    AnyElement, Context, ListAlignment, ListOffset, ListState, ObjectFit, RenderImage, StyledImage,
    Subscription, Task, WeakEntity, Window, canvas, div, img, list, prelude::*, px,
};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

// Each file keeps its own screen. New bytes at the same path keep the place.
#[derive(Clone)]
pub(in crate::inspector) struct Anchor {
    binding: String,
    index: usize,
    fraction: f32,
}

impl Anchor {
    /// A shorter document ends at its last page.
    fn place(&self, count: usize) -> (usize, f32) {
        if self.index < count {
            (self.index, self.fraction)
        } else {
            (count.saturating_sub(1), 0.)
        }
    }
}

pub(in crate::inspector) struct View {
    doc: Position,
    engine: LocalWorkspace,
    owner: WeakEntity<Inspector>,
    list: ListState,
    keep: Range<usize>,
    frames: HashMap<usize, Frame>,
    text_focus: gpui::FocusHandle,
    selection: Option<Selection>,
    loading: Option<(usize, Task<()>)>,
    failed: HashSet<usize>,
    zoom: Zoom,
    restore: Option<(usize, f32)>,
    viewport_width: f32,
    viewport_height: f32,
    _cleanup: Subscription,
}

impl Screen {
    pub(in crate::inspector) fn release_document(&mut self) {
        if self.page.document.is_some()
            && let Some(office) = &self.office
        {
            office.list.remeasure();
        }
        // A large PDF can have 100,000 pages. Park only the reading
        // position, never the list's measurement tree or a renderer.
        if let Some((_, list)) = self.document_view.take()
            && let Some(anchor) = &mut self.document_anchor
        {
            let top = list.logical_scroll_top();
            if let Some(bounds) = list.bounds_for_item(top.item_ix) {
                anchor.fraction =
                    (top.offset_in_item / bounds.size.height.max(px(1.))).clamp(0., 1.);
            } else if top.item_ix != anchor.index {
                anchor.fraction = 0.;
            }
            anchor.index = top.item_ix;
        }
    }
}

impl Inspector {
    #[cfg(feature = "driver")]
    pub fn driver_pdf_focused(&self, w: &Window, cx: &gpui::App) -> bool {
        self.screen
            .document_view
            .as_ref()
            .is_some_and(|(view, _)| view.read(cx).text_focus.is_focused(w))
    }

    // A page number can change before the worker returns or the row enters the viewport.
    #[cfg(feature = "driver")]
    pub fn driver_document(&self, cx: &gpui::App) -> Option<(usize, usize)> {
        if !self.visible || self.loading || self.error.is_some() {
            return None;
        }
        let index = self.document_index()?;
        let page = &self.screen.page;
        let doc = page.document.as_ref()?;
        let number = self.document_number.as_ref()?.input.read(cx).value();
        if number.as_str().parse::<usize>().ok()? != index + 1 {
            return None;
        }
        let list = if let Some((view, list)) = &self.screen.document_view {
            view.read(cx).frames.get(&index)?;
            list
        } else {
            page.office
                .pages
                .get(&index)
                .filter(|rows| !rows.is_empty())?;
            &self.screen.office.as_ref()?.list
        };
        let bounds = list.bounds_for_item(index)?;
        (!bounds.intersect(&list.viewport_bounds()).is_empty()).then_some((index + 1, doc.count))
    }

    pub(in crate::inspector) fn mount_document(&mut self, cx: &mut Context<Self>) {
        if self.screen.document_view.is_some() {
            return;
        }
        let page = &self.screen.page;
        let Some(doc) = page.document.clone().filter(|doc| doc.pdf.is_some()) else {
            return;
        };
        let (index, fraction) = self
            .screen
            .document_anchor
            .as_ref()
            .filter(|a| a.binding == doc.source.binding)
            .map(|a| a.place(doc.count))
            .unwrap_or_default();
        let state = ListState::new(doc.count, ListAlignment::Top, px(80.));
        state.scroll_to(ListOffset {
            item_ix: index,
            offset_in_item: px(0.),
        });
        self.screen.document_anchor = Some(Anchor {
            binding: doc.source.binding.clone(),
            index,
            fraction,
        });
        let engine = self.engine.clone();
        let owner = cx.weak_entity();
        let zoom = self.screen.document_zoom;
        let reader = cx.new(|cx: &mut Context<View>| {
            let weak = cx.weak_entity();
            state.set_scroll_handler(move |_, _, cx| {
                _ = weak.update(cx, |this, cx| {
                    this.restore = None;
                    this.refresh_header(cx);
                    cx.notify();
                });
            });
            let reader = cx.weak_entity();
            state.set_item_measurement_readiness(move |index, cx| {
                reader.upgrade().is_some_and(|reader| {
                    let view = reader.read(cx);
                    view.frames.contains_key(&index) || view.failed.contains(&index)
                })
            });
            let cleanup = cx.on_release(|view, cx| {
                for (_, frame) in view.frames.drain() {
                    cx.drop_image(frame.image, None);
                }
            });
            let bounds = state.viewport_bounds();
            View {
                doc,
                engine,
                owner,
                list: state.clone(),
                frames: HashMap::new(),
                text_focus: cx.focus_handle(),
                selection: None,
                keep: navigation::nearby(&state),
                loading: None,
                failed: Default::default(),
                zoom,
                restore: (fraction > 0.).then_some((index, fraction)),
                viewport_width: f32::from(bounds.size.width).max(1.),
                viewport_height: bounds.size.height.into(),
                _cleanup: cleanup,
            }
        });
        self.screen.document_view = Some((reader, state));
    }
}

impl View {
    pub(in crate::inspector) fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    /// Whether the layout that just finished asks for other pages, another
    /// size or the saved place. Other frames must not wake the display again.
    fn unsettled(&self) -> bool {
        let size = self.list.viewport_bounds().size;
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        width > 1.
            && height > 1.
            && ((width - self.viewport_width).abs() > 0.5
                || (height - self.viewport_height).abs() > 0.5
                || self.restore.is_some_and(|(index, _)| {
                    self.frames.contains_key(&index) && self.list.bounds_for_item(index).is_some()
                })
                || navigation::nearby(&self.list) != self.keep)
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        let size = self.list.viewport_bounds().size;
        let width = f32::from(size.width);
        let height = f32::from(size.height);
        if width <= 1. || height <= 1. {
            return;
        }
        let nearby = navigation::nearby(&self.list);
        if (width - self.viewport_width).abs() > 0.5 || (height - self.viewport_height).abs() > 0.5
        {
            self.viewport_width = width;
            self.viewport_height = height;
            self.list.remeasure();
            self.refresh_header(cx);
            cx.notify();
        } else if let Some((index, fraction)) = self.restore
            && self.frames.contains_key(&index)
            && let Some(bounds) = self.list.bounds_for_item(index)
        {
            self.restore = None;
            self.list.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: bounds.size.height * fraction,
            });
            self.refresh_header(cx);
            cx.notify();
        }
        if nearby != self.keep {
            self.keep(nearby, cx);
        }
    }

    fn keep(&mut self, nearby: Range<usize>, cx: &mut Context<Self>) {
        self.keep = nearby;
        if self
            .selection
            .as_ref()
            .is_some_and(|s| !self.keep.contains(&s.start.page) || !self.keep.contains(&s.end.page))
        {
            self.selection = None;
        }
        self.frames.retain(|index, picture| {
            let keep = self.keep.contains(index);
            if !keep {
                cx.drop_image(picture.image.clone(), None);
            }
            keep
        });
        self.failed.retain(|i| self.keep.contains(i));
        self.refresh_header(cx);
        cx.notify();
    }

    fn refresh_header(&self, cx: &mut Context<Self>) {
        let owner = self.owner.clone();
        cx.defer(move |cx| {
            _ = owner.update(cx, |_, cx| cx.notify());
        });
    }

    pub(in crate::inspector) fn jump(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.doc.count {
            return;
        }
        self.restore = None;
        self.list.scroll_to(ListOffset {
            item_ix: index,
            offset_in_item: px(0.),
        });
        self.keep(navigation::nearby(&self.list), cx);
    }

    pub(in crate::inspector) fn zoom(&mut self, next: Zoom, cx: &mut Context<Self>) {
        self.zoom = next;
        self.list.remeasure();
        cx.notify();
    }

    fn request(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading.is_some() || self.frames.contains_key(&index) || !self.keep.contains(&index)
        {
            return;
        }
        let retry = self.failed.remove(&index);
        let doc = self.doc.clone();
        let engine = self.engine.clone();
        self.loading = Some((
            index,
            cx.spawn_in(window, async move |weak, cx| {
                let frame = async {
                    if retry {
                        doc.pdf
                            .as_ref()?
                            .reconnect(&engine, &doc.source)
                            .await
                            .ok()?;
                    }
                    doc.read(engine, index).await.ok()?.raster
                }
                .await;
                _ = weak.update_in(cx, |this, _, cx| {
                    this.loading = None;
                    if this.keep.contains(&index) {
                        if let Some(frame) = frame {
                            this.frames.insert(index, frame);
                        } else {
                            this.failed.insert(index);
                        }
                        this.refresh_header(cx);
                    }
                    cx.notify();
                });
            }),
        ));
    }

    fn row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = self.viewport_width;
        let mut area = div()
            .id(("pdf-page", index))
            .w_full()
            .pt(px(if index == 0 { 24. } else { 8. }))
            .pb(px(if index + 1 == self.doc.count { 64. } else { 8. }))
            .flex()
            .justify_center();
        if let Some(frame) = self.frames.get(&index) {
            let (w, h) = dimensions(frame, self.zoom, width, self.viewport_height);
            let pixels: Arc<RenderImage> = frame.image.clone();
            area = area.child(
                div()
                    .id("page-width")
                    .flex()
                    .when(w <= width, |el| el.justify_center())
                    .w_full()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .relative()
                            .w(px(w))
                            .h(px(h))
                            .flex_none()
                            .child(img(pixels).size_full().object_fit(ObjectFit::Contain))
                            .when(!frame.glyphs.is_empty(), |body| {
                                body.child(self.text_layer(index, frame, cx))
                            }),
                    ),
            );
        } else if self.failed.contains(&index) {
            area = area
                .h(px(224.))
                .items_center()
                .child(format!("Page {} unavailable.", index + 1))
                .child(
                    Button::new("retry")
                        .small()
                        .ghost()
                        .label("Retry")
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.request(index, w, cx);
                            cx.notify();
                        })),
                );
        } else {
            self.request(index, window, cx);
            area = area
                .h(px((width * 1.3).clamp(160., 1024.)))
                .items_center()
                .child(format!("Loading page {}…", index + 1));
        }
        div()
            .w_full()
            .min_h(px(if index + 1 == self.doc.count {
                self.viewport_height
            } else {
                self.viewport_height / 4.
            }))
            .child(area)
            .into_any_element()
    }
}

fn dimensions(frame: &Frame, zoom: Zoom, available: f32, height: f32) -> (f32, f32) {
    let aspect = frame.height as f32 / frame.width as f32;
    let fit = (available - 48.)
        .min((height - 8.) / aspect)
        .clamp(1., 1920.);
    let width = (fit * zoom.scale()).floor().max(1.);
    (width, (width * aspect).max(1.))
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let reader = cx.weak_entity();
        // Runs after the list has laid out the same frame.
        let settle = canvas(
            move |_, window, cx| {
                if reader
                    .upgrade()
                    .is_some_and(|view| view.read(cx).unsettled())
                {
                    window.on_next_frame(move |_, cx| {
                        _ = reader.update(cx, |this, cx| this.settle(cx));
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let weak = cx.weak_entity();
        let pages = list(self.list.clone(), move |index, window, cx| {
            weak.update(cx, |this, cx| this.row(index, window, cx))
                .unwrap_or_else(|_| div().into_any_element())
        })
        .size_full();
        div()
            .id("pdf-reader")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .track_focus(&self.text_focus)
            .on_key_down(cx.listener(Self::copy_selection))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, _| this.finish_selection()),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, _| this.finish_selection()),
            )
            .child(viewer::scroll_area(pages, &self.list))
            .child(settle)
    }
}
