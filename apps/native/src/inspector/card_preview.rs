//! The first look at a file, small enough for a card of the chat. It goes
//! through the same confined readers as the open file, then keeps only a small
//! picture or a few lines. Nothing of a card answers a click of its own.
use super::{
    LocalWorkspace, Page, document,
    files::{self, Status},
    worker,
};
use crate::theme::Palette;
use bytebite_code_contracts::WorkspacePreviewFormat as Format;
use document::office::{Block, Body, Scene};
use gpui::{
    AnyElement, App, FontWeight, ObjectFit, Pixels, RenderImage, Size, StyledImage, SvgRenderer,
    div, img, prelude::*, px, relative, rgb,
};
use std::sync::Arc;

/// Twice what the widest card shows, for a dense display.
const PIXELS: f32 = 560.;
const LINES: usize = 18;
const ROWS: usize = 6;
const COLUMNS: usize = 4;
/// Space around a picture or a slide, and above a page.
const INSET: f32 = 12.;
/// How much of the card's width a page of paper takes.
const PAPER: f32 = 0.62;

pub struct CardPreview {
    art: Art,
    /// The size of the file that was read.
    pub bytes: Option<u64>,
}

enum Art {
    Picture(Arc<RenderImage>),
    Page(Arc<RenderImage>),
    Slide(Scene),
    Text(Vec<Line>),
    Table(Vec<Vec<String>>),
    /// The card keeps the mark of its type.
    None,
    Missing,
}

struct Line {
    text: String,
    heading: bool,
}

impl CardPreview {
    pub async fn read(
        engine: LocalWorkspace,
        session: String,
        path: String,
        renderer: SvgRenderer,
    ) -> Self {
        let read = files::Read::Open(Status::Unknown);
        let page = files::read(engine.clone(), session, path, (None, None), None, read).await;
        let page = match page {
            Ok(page) => page,
            Err(error) => {
                let missing = error == files::NOT_FOUND;
                let art = if missing { Art::Missing } else { Art::None };
                return Self { art, bytes: None };
            }
        };
        let bytes = page.document.as_ref().map(|doc| doc.bytes());
        let bytes = bytes.or(page.bytes);
        let art = Art::of(page, engine, renderer).await.unwrap_or(Art::None);
        Self { art, bytes }
    }

    pub fn missing(&self) -> bool {
        matches!(self.art, Art::Missing)
    }

    /// Whether the card has more to show than the mark of its type.
    pub fn drawn(&self) -> bool {
        !matches!(self.art, Art::None | Art::Missing)
    }

    /// Call before it is painted. Dropping the preview frees a slide's pictures.
    pub fn mount(&mut self, cx: &mut App) {
        if let Art::Slide(scene) = &mut self.art {
            scene.mount(cx);
        }
    }

    pub fn release(&self, cx: &mut App) {
        if let Art::Picture(image) | Art::Page(image) = &self.art {
            cx.drop_image(image.clone(), None);
        }
    }

    pub fn draw(&self, room: Size<Pixels>, p: Palette) -> Option<AnyElement> {
        let (width, height) = (f32::from(room.width), f32::from(room.height));
        let middle = || div().size_full().flex().items_center().justify_center();
        let top = || {
            div()
                .size_full()
                .flex()
                .justify_center()
                .items_start()
                .pt(px(INSET))
        };
        Some(match &self.art {
            Art::None | Art::Missing => return None,
            Art::Picture(image) => {
                let (w, h) = natural(image);
                // Half of the pixels: the picture was read for a dense display.
                let scale = ((width - 2. * INSET) / w)
                    .min((height - 2. * INSET) / h)
                    .min(1.);
                middle()
                    .child(
                        img(image.clone())
                            .w(px(w * scale))
                            .h(px(h * scale))
                            .rounded(px(4.))
                            .object_fit(ObjectFit::Contain),
                    )
                    .into_any_element()
            }
            Art::Page(image) => {
                let (w, h) = natural(image);
                let paper = if w > h {
                    width - 2. * INSET
                } else {
                    width * PAPER
                };
                top()
                    .child(
                        div().flex_none().shadow_xs().child(
                            img(image.clone())
                                .w(px(paper))
                                .h(px(paper * h / w))
                                .object_fit(ObjectFit::Fill),
                        ),
                    )
                    .into_any_element()
            }
            Art::Slide(scene) => middle()
                .child(
                    scene
                        .small(width - 2. * INSET, height - 2. * INSET)
                        .shadow_xs(),
                )
                .into_any_element(),
            Art::Text(lines) => {
                let mut paper = div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(width * PAPER))
                    .min_h(px(height))
                    .gap(px(2.))
                    .p(px(10.))
                    .bg(rgb(0xffffff))
                    .text_color(rgb(0x2a2a2a))
                    .text_size(px(4.5))
                    .line_height(relative(1.45))
                    .shadow_xs();
                for line in lines {
                    paper = paper.child(
                        div()
                            .when(line.heading, |el| {
                                el.text_size(px(7.)).font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(line.text.clone()),
                    );
                }
                top().child(paper).into_any_element()
            }
            Art::Table(rows) => {
                let mut table = div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .pt(px(4.))
                    .text_size(px(10.))
                    .line_height(px(20.));
                for (index, cells) in rows.iter().enumerate() {
                    table = table.child(
                        div()
                            .flex()
                            .flex_none()
                            .h(px(21.))
                            .px(px(INSET))
                            .gap(px(8.))
                            .border_b_1()
                            .border_color(p.border)
                            .text_color(if index == 0 { p.foreground } else { p.muted })
                            .when(index == 0, |row| row.font_weight(FontWeight::MEDIUM))
                            .children(cells.iter().map(|cell| {
                                div().flex_1().min_w_0().truncate().child(cell.clone())
                            })),
                    );
                }
                table.into_any_element()
            }
        })
    }
}

impl Art {
    async fn of(
        mut page: Page,
        engine: LocalWorkspace,
        renderer: SvgRenderer,
    ) -> Result<Self, String> {
        let Some(doc) = page.document.clone() else {
            if page.image.is_some() {
                let page = super::picture::decode(page, renderer).await?;
                let pixels = page.image.as_ref().and_then(|image| image.pixels());
                let pixels = pixels.ok_or("No pixels.")?;
                return worker(move || Ok(Self::Picture(shrink(&pixels)))).await;
            }
            return Ok(Self::table(&page));
        };
        Ok(match doc.format() {
            Format::Xlsx => Self::table(&page),
            Format::Pdf | Format::Pptx => {
                // The opened file and its first page share one worker.
                let mut first = doc.read(engine, 0).await?;
                drop(page);
                if let Some(frame) = first.raster.take() {
                    drop(first);
                    return worker(move || Ok(Self::Page(shrink(&frame.image)))).await;
                }
                Self::body(first.office.pages.remove(&0))
            }
            Format::Docx => Self::body(page.office.pages.remove(&0)),
            _ => Self::None,
        })
    }

    fn body(body: Option<Body>) -> Self {
        let blocks = match body {
            Some(Body::Slide(scene)) => return Self::Slide(scene),
            Some(Body::Flow(blocks)) => blocks,
            None => return Self::None,
        };
        let lines: Vec<_> = (blocks.iter())
            .filter_map(|block| match block {
                Block::Paragraph { text, heading, .. } => Some(Line {
                    text: start(text, 240),
                    heading: *heading != 0,
                }),
                Block::Row(cells) => {
                    let cells: Vec<_> = cells.iter().map(|cell| cell.words()).collect();
                    Some(Line {
                        text: start(&cells.join("    "), 240),
                        heading: false,
                    })
                }
                Block::Picture(_) => None,
            })
            .filter(|line| !line.text.trim().is_empty())
            .take(LINES)
            .collect();
        if lines.is_empty() {
            Self::None
        } else {
            Self::Text(lines)
        }
    }

    fn table(page: &Page) -> Self {
        // A workbook starts with the letters of its columns.
        let letters = usize::from(page.document.is_some());
        let rows: Vec<Vec<_>> = (page.rows.iter())
            .filter_map(|row| row.cells.as_ref())
            .skip(letters)
            .take(ROWS)
            .map(|cells| cells.iter().take(COLUMNS).map(|c| start(c, 48)).collect())
            .collect();
        if rows.is_empty() {
            Self::None
        } else {
            Self::Table(rows)
        }
    }
}

fn start(text: &str, letters: usize) -> String {
    let end = text
        .char_indices()
        .nth(letters)
        .map_or(text.len(), |(at, _)| at);
    text[..end].replace(['\n', '\r', '\t'], " ")
}

fn natural(image: &RenderImage) -> (f32, f32) {
    let size = image.size(0);
    let side = |n: gpui::DevicePixels| (u32::from(n) as f32).max(1.);
    (side(size.width), side(size.height))
}

/// A card never holds the pixels of a whole page or photo.
fn shrink(image: &Arc<RenderImage>) -> Arc<RenderImage> {
    let (w, h) = natural(image);
    let scale = (PIXELS / w).min(1.5 * PIXELS / h);
    let Some(bytes) = image.as_bytes(0).filter(|_| scale < 1.) else {
        return image.clone();
    };
    let Some(whole) = image::RgbaImage::from_raw(w as u32, h as u32, bytes.to_vec()) else {
        return image.clone();
    };
    let side = |n: f32| ((n * scale).round() as u32).max(1);
    // The order of the color channels does not matter to an average.
    let small = image::imageops::thumbnail(&whole, side(w), side(h));
    Arc::new(RenderImage::new(vec![image::Frame::new(small)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(w: u32, h: u32) -> Arc<RenderImage> {
        let image = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255]));
        Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
    }

    #[test]
    fn a_card_keeps_few_pixels_and_their_shape() {
        let page = shrink(&pixels(2480, 3508));
        let (w, h) = natural(&page);
        assert!(w <= PIXELS && h <= 1.5 * PIXELS, "{w} × {h}");
        assert!((h / w - 3508. / 2480.).abs() < 0.01);
        assert_eq!(&page.as_bytes(0).unwrap()[..4], [10, 20, 30, 255]);
        let icon = pixels(64, 64);
        assert!(Arc::ptr_eq(&shrink(&icon), &icon));
    }
}
