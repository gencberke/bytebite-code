//! Extract mapped text and its baseline inside the isolated raster worker.
use super::super::selection::{Glyph, MAX_GLYPHS, MAX_MAPPING, MAX_TEXT};
use super::reading_order::{self, Positioned};
use hayro::{
    hayro_interpret::{
        BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
        InterpreterCache, InterpreterSettings, Paint, SoftMask, TransformExt,
        font::{Glyph as PdfGlyph, GlyphRun},
        hayro_cmap::{BfString, WritingMode},
        interpret_page,
    },
    hayro_syntax::Pdf,
    kurbo::{Affine, BezPath, Rect, Shape},
};
use std::collections::HashMap;

const MAX_DEPTH: usize = 128;

pub(super) fn extract(pdf: &Pdf, index: usize, scale: f32, width: u32, height: u32) -> Vec<Glyph> {
    let Some(page) = pdf.pages().get(index) else {
        return Vec::new();
    };
    // Match hayro::render, including the crop origin, page rotation and Y flip.
    let transform = Affine::scale(f64::from(scale)) * page.initial_transform(true).to_kurbo();
    if !transform.is_finite() || scale <= 0.0 || width == 0 || height == 0 {
        return Vec::new();
    }
    let target = Rect::new(0., 0., f64::from(width), f64::from(height));
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        transform,
        target,
        &cache,
        pdf.xref(),
        InterpreterSettings::default(),
    );
    let mut text = Text {
        clip: target,
        ..Default::default()
    };
    interpret_page(page, &mut context, &mut text);
    text.finish()
}

#[derive(Default)]
struct Text {
    clip: Rect,
    stack: Vec<Rect>,
    outlines: HashMap<u128, Rect>,
    glyphs: Vec<Positioned>,
    bytes: usize,
    failed: bool,
    last_fill: Option<usize>,
}

impl Text {
    fn finish(self) -> Vec<Glyph> {
        if self.failed {
            Vec::new()
        } else {
            reading_order::arrange(self.glyphs)
        }
    }

    fn push(&mut self, clip: Rect) {
        if self.failed || self.stack.len() == MAX_DEPTH || !clip.is_finite() {
            self.failed = true;
            return;
        }
        self.stack.push(self.clip);
        self.clip = self.clip.intersect(clip);
    }

    fn append(&mut self, text: String, bounds: [f32; 4], transform: Affine, vertical: bool) {
        if self.glyphs.len() >= MAX_GLYPHS || self.bytes + text.len() > MAX_TEXT {
            self.failed = true;
            return;
        }
        self.bytes += text.len();
        self.glyphs
            .push(Positioned::new(text, bounds, transform, vertical));
    }
}

impl Device<'_> for Text {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, mode: &DrawMode) {
        // Hayro emits a fill immediately followed by a stroke for Tr 2 and 6.
        let mut previous = self
            .last_fill
            .take()
            .filter(|_| matches!(mode, DrawMode::Stroke(_)));
        if self.failed
            || matches!(mode, DrawMode::Invisible)
            || self.clip.area() <= 0.
            || props.soft_mask.is_some()
            || !matches!(&props.paint, Paint::Color(c) if c.to_rgba().to_rgba8()[3] > 0)
        {
            return;
        }
        let start = self.glyphs.len();
        if matches!(mode, DrawMode::Fill(_)) {
            self.last_fill = Some(start);
        }
        for glyph in run.glyphs() {
            // Type 3 glyphs are arbitrary drawing programs, with no outline
            // bounds available here. Do not execute them again for selection.
            let PdfGlyph::Outline(font) = &**glyph else {
                continue;
            };
            let Some(mapping) = glyph.as_unicode() else {
                continue;
            };
            let text = match mapping {
                // Expand only presentation ligatures. Do not normalize other
                // characters (for example superscripts and mathematical symbols).
                BfString::Char('\u{fb00}') => "ff".into(),
                BfString::Char('\u{fb01}') => "fi".into(),
                BfString::Char('\u{fb02}') => "fl".into(),
                BfString::Char('\u{fb03}') => "ffi".into(),
                BfString::Char('\u{fb04}') => "ffl".into(),
                BfString::Char(c) => c.to_string(),
                BfString::String(s) => s,
            };
            if text.len() > MAX_MAPPING {
                self.failed = true;
                return;
            }
            if text.is_empty() || text.contains(char::is_control) {
                continue;
            }
            let transform = props.transform * glyph.transform();
            if !transform.is_finite() || transform.determinant() == 0. {
                continue;
            }
            // Cache only ink extents, never paths. Keep this bounded even if
            // the page paints many different glyphs outside its crop.
            let key = font.identifier().glyph_key();
            let ink = if let Some(rect) = self.outlines.get(&key) {
                *rect
            } else {
                if self.outlines.len() >= MAX_GLYPHS {
                    self.failed = true;
                    return;
                }
                let rect = font.outline().bounding_box();
                self.outlines.insert(key, rect);
                rect
            };
            // A mapped space has an advance but no ink. Hayro normalizes
            // outline fonts to 1000 units per em.
            let cell = if ink.area() == 0. && text.chars().all(char::is_whitespace) {
                let Some(advance) = font.advance_width() else {
                    continue;
                };
                Rect::new(0., -200., f64::from(advance), 800.)
            } else {
                ink
            };
            if !cell.is_finite() || cell.width() <= 0. || cell.height() <= 0. {
                continue;
            }
            let rect = transform.transform_rect_bbox(cell);
            if !rect.is_finite() {
                continue;
            }
            let clipped = self.clip.intersect(rect);
            let bounds = [clipped.x0, clipped.y0, clipped.x1, clipped.y1].map(|n| n as f32);
            if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
                continue;
            }
            if let Some(i) = previous {
                if i < start
                    && self.glyphs[i].glyph.bounds == bounds
                    && self.glyphs[i].glyph.text == text
                {
                    previous = Some(i + 1);
                    continue;
                }
                previous = None;
            }
            self.append(
                text,
                bounds,
                transform,
                matches!(run.writing_mode(), WritingMode::Vertical),
            );
            if self.failed {
                return;
            }
        }
    }

    fn push_clip_rect(&mut self, rect: &Rect) {
        self.push(*rect);
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        // Form XObjects also pass their rectangular bounds as a path. For
        // arbitrary masks a bounding box alone could expose clipped text.
        use hayro::kurbo::PathEl::{ClosePath, LineTo, MoveTo};
        let rect = match clip.path.elements() {
            [MoveTo(a), LineTo(b), LineTo(c), LineTo(d), ClosePath]
                if (a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y)
                    || (a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x) =>
            {
                Rect::from_points(*a, *c)
            }
            _ => Rect::ZERO,
        };
        self.push(rect);
    }

    fn pop_clip(&mut self) {
        if let Some(clip) = self.stack.pop() {
            self.clip = clip;
        } else {
            self.failed = true;
        }
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
        self.push(if opacity > 0. && mask.is_none() {
            self.clip
        } else {
            Rect::ZERO
        });
    }

    fn pop_transparency_group(&mut self) {
        self.pop_clip();
    }
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overflowing_multibyte_mapping_discards_the_entire_selection() {
        let mut text = Text::default();
        let bounds = [0., 0., 1., 1.];
        for _ in 0..MAX_TEXT / MAX_MAPPING {
            text.append("é".repeat(MAX_MAPPING / 2), bounds, Affine::IDENTITY, false);
        }
        assert!(!text.failed);
        text.append("é".into(), bounds, Affine::IDENTITY, false);
        assert!(text.finish().is_empty());
    }
}
