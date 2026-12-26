//! Fit image blocks to one provider message without changing saved attachments.
use super::{Saved, saved_bytes, sends_as_image};
use crate::attachment_content::{IMAGE_LIMIT, IMAGE_MAX_EDGE};
use image::{
    ImageDecoder, ImageFormat, Limits,
    codecs::{
        jpeg::{JpegDecoder, JpegEncoder},
        png::PngDecoder,
        webp::WebPDecoder,
    },
    imageops::FilterType,
};
use std::{collections::HashMap, io::Cursor};

/// Copies live only for one command, including its provider admission recheck.
/// The locked load still verifies ownership, disk files and the final budget.
#[derive(Default)]
pub(crate) struct ImageCopies(HashMap<String, (&'static str, Vec<u8>)>);

pub(super) fn image_budget(text: &str, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    // JSON escaping expands a byte by at most 6x. Avoid serializing ordinary
    // prompts; the existing 768 KiB reserve already covers those.
    if text.len() <= 100 * 1024 {
        return IMAGE_LIMIT;
    }
    let encoded = serde_json::to_string(text).map_or(usize::MAX, |s| s.len());
    let available =
        bytebite_code_runtime::FRAME_LIMIT.saturating_sub(encoded.saturating_add(128 * 1024));
    // Base64 pads each image separately.
    IMAGE_LIMIT.min((available / 4 * 3).saturating_sub(2 * count))
}

impl ImageCopies {
    pub(super) fn get(&self, id: &str) -> Option<&(&'static str, Vec<u8>)> {
        self.0.get(id)
    }

    pub(super) fn prepare(mut files: Vec<Saved>, mut budget: usize) -> Self {
        files.retain(|(meta, _, _)| sends_as_image(meta));
        let mut total: usize = files.iter().map(|(m, _, _)| m.size_bytes as usize).sum();
        let mut copies = Self::default();
        if total <= budget {
            return copies;
        }
        // Largest first, stopping as soon as the batch fits. Recompute
        // shares if an animation must keep its original size.
        files.sort_by_key(|(m, _, _)| m.size_bytes);
        while total > budget && budget > 0 {
            let mut available = budget;
            let mut share = 0;
            for (i, (meta, _, _)) in files.iter().enumerate() {
                share = available / (files.len() - i);
                if meta.size_bytes as usize > share {
                    break;
                }
                available -= meta.size_bytes as usize;
            }
            let (meta, _, file) = files.pop().unwrap();
            let Ok(bytes) = saved_bytes(file, &meta) else {
                break;
            };
            total -= bytes.len();
            if let Some((mime, data)) = delivery_image(&bytes, share) {
                budget -= data.len();
                copies.0.insert(meta.id, (mime, data));
            } else {
                // Keep unsupported formats intact. Other images may still
                // free enough space; final admission checks the whole batch.
                budget = budget.saturating_sub(bytes.len());
            }
        }
        copies
    }
}

/// A provider-only copy. Keep screenshot text at its saved resolution if
/// possible. Transparent images need PNG to avoid losing their background.
fn delivery_image(bytes: &[u8], budget: usize) -> Option<(&'static str, Vec<u8>)> {
    if budget == 0 {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(IMAGE_MAX_EDGE);
    limits.max_image_height = Some(IMAGE_MAX_EDGE);
    limits.max_alloc = Some(64 * 1024 * 1024);
    let input = Cursor::new(bytes);
    // A single decoded frame must never silently replace an animation.
    let mut decoder: Box<dyn ImageDecoder + '_> = match image::guess_format(bytes).ok()? {
        ImageFormat::Png => {
            let png = PngDecoder::with_limits(input, limits.clone()).ok()?;
            if png.is_apng().ok()? {
                return None;
            }
            Box::new(png)
        }
        ImageFormat::WebP => {
            let webp = WebPDecoder::new(input).ok()?;
            if webp.has_animation() {
                return None;
            }
            Box::new(webp)
        }
        ImageFormat::Jpeg => Box::new(JpegDecoder::new(input).ok()?),
        _ => return None,
    };
    limits.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(limits).ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut decoded = image::DynamicImage::from_decoder(decoder).ok()?;
    decoded.apply_orientation(orientation);
    let transparent =
        decoded.color().has_alpha() && decoded.to_rgba8().pixels().any(|p| p[3] != 255);
    let longest = decoded.width().max(decoded.height());
    let mut edge = longest.min(IMAGE_MAX_EDGE);
    loop {
        let resized;
        let candidate = if edge < longest {
            resized = decoded.resize(edge, edge, FilterType::Triangle);
            &resized
        } else {
            &decoded
        };
        let mut data = Vec::new();
        let mime = if transparent {
            candidate
                .write_to(&mut Cursor::new(&mut data), ImageFormat::Png)
                .ok()?;
            "image/png"
        } else {
            let encoder = JpegEncoder::new_with_quality(&mut data, 90);
            candidate.to_rgb8().write_with_encoder(encoder).ok()?;
            "image/jpeg"
        };
        if data.len() <= budget {
            return Some((mime, data));
        }
        if edge <= 256 {
            return None;
        }
        // Area roughly tracks bytes. Always shrink, even for incompressible input.
        let scale = (budget as f64 / data.len() as f64).sqrt().min(0.85);
        edge = ((edge as f64 * scale) as u32).max(256);
    }
}
