//! Single-page CPU rasterization in the preview worker. The worker's process
//! limits also cover parser state, decompression and intermediate surfaces.
mod reading_order;
mod text;
use super::selection::Glyph;
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{
        Pdf,
        object::{Dict, Name, Rect},
    },
    vello_cpu::{color::palette::css::WHITE, peniko::ImageAlphaType},
};

const MAX_DOCUMENT: usize = 256 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;
const MAX_PIXELS: u32 = 4_000_000;
const MAX_PAGE_POINTS: f64 = 14_400.0;

pub(super) struct Page {
    pub count: usize,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub glyphs: Vec<Glyph>,
}

// Pdf::new tries an empty password and doesn't expose the trailer's encryption
// flag. Reject the reserved name before parsing, including #xx name escapes.
// Conservatively also refuse a literal occurrence in an uncompressed stream.
fn encrypted(bytes: &[u8]) -> bool {
    bytes.split(|&b| b == b'/').skip(1).any(|part| {
        if !matches!(part.first(), Some(b'E' | b'#')) {
            return false;
        }
        let length = part
            .iter()
            .take(22)
            .take_while(|&&b| !b"\0\t\n\x0c\r ()<>[]{}/%".contains(&b))
            .count();
        (7..=21).contains(&length)
            && Name::new(&part[..length]).is_some_and(|name| name.as_ref() == b"Encrypt")
    })
}

// Match hayro::render's f32 multiplication and integer truncation *before*
// allocation. One scale preserves the aspect ratio after cropping/rotation.
fn raster_size(width: f32, height: f32) -> Option<(f32, u32, u32)> {
    let (w, h) = (f64::from(width), f64::from(height));
    if !(1.0..=MAX_PAGE_POINTS).contains(&w) || !(1.0..=MAX_PAGE_POINTS).contains(&h) {
        return None;
    }
    let scale = 2.0_f64
        .min(f64::from(MAX_SIDE) / w.max(h))
        .min((f64::from(MAX_PIXELS) / (w * h)).sqrt()) as f32;
    let width = (width * scale) as u32;
    let height = (height * scale) as u32;
    ((1..=MAX_SIDE).contains(&width)
        && (1..=MAX_SIDE).contains(&height)
        && width.checked_mul(height)? <= MAX_PIXELS)
        .then_some((scale, width, height))
}

/// Keep the document and its owned source bytes for the lifetime of one tab.
/// Each draw uses a fresh render cache so glyphs and images from previously
/// viewed pages do not accumulate in the rasterizer.
pub(super) struct Document {
    pdf: Pdf,
}

impl Document {
    pub(super) fn open(bytes: Vec<u8>) -> Option<Self> {
        if bytes.len() > MAX_DOCUMENT
            || !bytes.starts_with(b"%PDF-")
            || !bytes.trim_ascii_end().ends_with(b"%%EOF")
            || encrypted(&bytes)
        {
            return None;
        }
        let pdf = Pdf::new(bytes).ok()?;
        let count = pdf.pages().len();
        // A repaired or partial page tree must not silently shift page numbers.
        let root = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id())?;
        if count == 0 || root.get::<Dict<'_>>(b"Pages")?.get::<u32>(b"Count")? as usize != count {
            return None;
        }

        Some(Self { pdf })
    }

    pub(super) fn count(&self) -> usize {
        self.pdf.pages().len()
    }

    pub(super) fn draw(&self, index: usize) -> Option<Page> {
        let page = self.pdf.pages().get(index)?;
        let count = self.count();
        // Hayro substitutes A4 for degenerate boxes. Reject these before calling
        // render_dimensions(), while respecting inherited page boxes.
        for name in [b"MediaBox".as_slice(), b"CropBox".as_slice()] {
            if page.raw().contains_key(name) {
                page.raw().get::<Rect>(name)?;
            }
        }
        let crop = page.intersected_crop_box();
        if !(1.0..=MAX_PAGE_POINTS).contains(&crop.width())
            || !(1.0..=MAX_PAGE_POINTS).contains(&crop.height())
        {
            return None;
        }
        let (w, h) = page.render_dimensions();
        let (scale, width, height) = raster_size(w, h)?;
        if page.raw().contains_key(b"Contents") {
            page.page_stream()?;
        }

        // The default resolvers use only bundled fonts and CMaps. Annotations
        // contribute their static appearance streams, never actions or links.
        let pixmap = hayro::render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        if u32::from(pixmap.width()) != width || u32::from(pixmap.height()) != height {
            return None;
        }
        let mut bgra = pixmap.take_rgba8(ImageAlphaType::AlphaPremultiplied);
        if bgra.len() != (width * height * 4) as usize {
            return None;
        }
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Some(Page {
            count,
            width,
            height,
            bgra,
            glyphs: text::extract(&self.pdf, index, scale, width, height),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::selection::{boundary, decode, encode, selected_text};
    use super::{Document, MAX_PIXELS, MAX_SIDE, raster_size};
    use std::fmt::Write;

    // Generate the cross-reference offsets from the actual bytes. Page one
    // has a red left half; page two uses a rotated, inset crop box.
    fn document(media: &str, trailer: &str) -> Vec<u8> {
        with_content(media, trailer, "1 0 0 rg 0 0 10 12 re f")
    }

    fn with_content(media: &str, trailer: &str, paint: &str) -> Vec<u8> {
        with_mapping(media, trailer, paint, None)
    }

    fn with_mapping(media: &str, trailer: &str, paint: &str, cmap: Option<&str>) -> Vec<u8> {
        let mapping = if cmap.is_some() {
            "/ToUnicode 6 0 R"
        } else {
            ""
        };
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            format!(
                "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [{media}] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica {mapping} >> >> >> >>"
            ),
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".into(),
            "<< /Type /Page /Parent 2 0 R /CropBox [2 2 16 10] /Rotate 90 /Contents 5 0 R >>"
                .into(),
            format!("<< /Length {} >>\nstream\n{paint}\nendstream", paint.len()),
        ];
        if let Some(cmap) = cmap {
            objects.push(format!(
                "<< /Length {} >>\nstream\n{cmap}\nendstream",
                cmap.len()
            ));
        }
        let size = objects.len() + 1;
        let mut pdf = String::from("%PDF-1.7\n");
        let mut xref = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for (i, object) in objects.iter().enumerate() {
            writeln!(xref, "{:010} 00000 n ", pdf.len()).unwrap();
            writeln!(pdf, "{} 0 obj\n{object}\nendobj", i + 1).unwrap();
        }
        let offset = pdf.len();
        writeln!(
            pdf,
            "{xref}trailer\n<< /Size {size} /Root 1 0 R {trailer} >>\nstartxref\n{offset}\n%%EOF"
        )
        .unwrap();
        pdf.into_bytes()
    }

    #[test]
    fn draws_opaque_bgra_and_honors_rotated_crop() {
        let bytes = document("0 0 20 12", "");
        let doc = Document::open(bytes).unwrap();
        assert_eq!(doc.count(), 2);
        let first = doc.draw(0).unwrap();
        assert_eq!((first.count, first.width, first.height), (2, 40, 24));
        assert_eq!(first.bgra.len(), 40 * 24 * 4);
        let sample = |x: usize| {
            let i = (12 * 40 + x) * 4;
            &first.bgra[i..i + 4]
        };
        assert_eq!(sample(5), [0, 0, 255, 255]);
        assert_eq!(sample(32), [255; 4]);
        let second = doc.draw(1).unwrap();
        assert_eq!((second.width, second.height), (16, 28));
        assert!(doc.draw(2).is_none());
        assert_eq!(doc.draw(0).unwrap().bgra, first.bgra);
    }

    #[test]
    fn text_layer_tracks_the_actual_raster_including_rotated_crops() {
        let bytes = with_content("0 0 60 25", "", "BT /F1 5 Tf 3 4 Td (Hi) Tj ET");
        let doc = Document::open(bytes).unwrap();
        for index in 0..2 {
            let page = doc.draw(index).unwrap();
            assert_eq!(
                page.glyphs
                    .iter()
                    .map(|g| g.text.as_str())
                    .collect::<String>(),
                "Hi"
            );
            for g in &page.glyphs {
                let [l, t, r, b] = g.bounds;
                assert!(l >= 0. && t >= 0. && r <= page.width as f32 && b <= page.height as f32);
                assert!(
                    (t.floor() as u32..b.ceil() as u32).any(|y| {
                        (l.floor() as u32..r.ceil() as u32)
                            .any(|x| page.bgra[((y * page.width + x) * 4) as usize] < 200)
                    }),
                    "glyph did not overlap its pixels on page {index}"
                );
            }
        }
    }

    #[test]
    fn rotated_selection_follows_the_baseline_and_copies_complete_unicode_mappings() {
        let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap
            /CMapName /Test def /CMapType 2 def
            1 begincodespacerange <00> <FF> endcodespacerange
            2 beginbfchar <48> <00660069> <69> <FB03> endbfchar
            endcmap CMapName currentdict /CMap defineresource pop end end";
        let bytes = with_mapping("0 0 60 25", "", "BT /F1 5 Tf 3 4 Td (Hi) Tj ET", Some(cmap));
        let page = Document::open(bytes).unwrap().draw(1).unwrap();
        let glyphs = decode(&encode(&page.glyphs), page.width, page.height).unwrap();
        assert_eq!(glyphs.len(), 2);
        let [l, t, r, b] = glyphs[0].bounds;
        let x = (l + r) * 0.5;
        let start = boundary(&glyphs, x, t + (b - t) * 0.1, false).unwrap();
        let end = boundary(&glyphs, x, b - (b - t) * 0.1, true).unwrap();
        assert_eq!(selected_text(&glyphs[start..end]), "fi");
        assert_eq!(selected_text(&glyphs), "fiffi");
    }

    #[test]
    fn copy_reads_columns_in_order_and_skips_repainted_and_invisible_runs() {
        let paint = "BT /F1 10 Tf
            1 0 0 1 90 50 Tm (C) Tj
            1 0 0 1 10 50 Tm (A) Tj
            1 0 0 1 90 30 Tm (D) Tj
            1 0 0 1 10 30 Tm (B) Tj
            1 0 0 1 10 50 Tm (A) Tj
            3 Tr 1 0 0 1 40 20 Tm (hidden) Tj ET";
        let bytes = with_content("0 0 130 80", "", paint);
        let page = Document::open(bytes).unwrap().draw(0).unwrap();
        let glyphs = decode(&encode(&page.glyphs), page.width, page.height).unwrap();
        assert_eq!(selected_text(&glyphs), "A\nB\nC\nD");
    }

    #[test]
    fn refuses_broken_encrypted_and_degenerate_input() {
        assert!(Document::open(b"%PDF-1.7\ninvalid\n%%EOF".to_vec()).is_none());
        for marker in ["/Encrypt 8 0 R", "/#45ncr#79pt 8 0 R"] {
            assert!(Document::open(document("0 0 20 12", marker)).is_none());
        }
        assert!(
            Document::open(document("0 0 0 12", ""))
                .and_then(|doc| doc.draw(0))
                .is_none()
        );
        assert!(
            Document::open(document("0 0 9999999 12", ""))
                .and_then(|doc| doc.draw(0))
                .is_none()
        );
    }

    #[test]
    fn scale_limits_apply_before_rasterization() {
        assert_eq!(raster_size(612., 792.), Some((2., 1224, 1584)));
        for (w, h) in [
            (14400., 14400.),
            (3000., 300.),
            (300., 3000.),
            (2000.25, 1999.75),
        ] {
            let (scale, width, height) = raster_size(w, h).unwrap();
            assert!(
                scale <= 2.
                    && width <= MAX_SIDE
                    && height <= MAX_SIDE
                    && width * height <= MAX_PIXELS
            );
        }
        for w in [0., f32::INFINITY, f32::NAN, -1.] {
            assert!(raster_size(w, 792.).is_none());
        }
    }
}
