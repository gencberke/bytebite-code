//! Only static PNG and JPEG parts in this Office package. Never resolve a relationship here.
use super::super::{Budget, INVALID, LIMIT, Result};
use image::{
    DynamicImage, Frame, ImageDecoder, ImageError, Limits,
    codecs::{jpeg::JpegDecoder, png::PngDecoder},
};
use std::{
    io::{Cursor, Read, Seek},
    sync::Arc,
};
use zip::ZipArchive;

const ENCODED: u64 = 8 * 1024 * 1024;
const DECODED: usize = 8 * 1024 * 1024;

fn decode_error(error: ImageError) -> &'static str {
    match error {
        ImageError::Limits(_) => LIMIT,
        _ => INVALID,
    }
}

pub(in crate::inspector::document::office) fn read<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
    part: &str,
    remaining: &mut usize,
) -> Result<Arc<gpui::RenderImage>> {
    budget.check()?;
    let name = part
        .strip_prefix("ppt/media/")
        .or_else(|| part.strip_prefix("word/media/"))
        .ok_or(INVALID)?;
    let (stem, ext) = name.rsplit_once('.').ok_or(INVALID)?;
    if stem.is_empty() || name.contains(['/', '\\', ':', '\0']) {
        return Err(INVALID.into());
    }
    let jpeg = ext.eq_ignore_ascii_case("jpeg") || ext.eq_ignore_ascii_case("jpg");
    if !jpeg && !ext.eq_ignore_ascii_case("png") {
        return Err(INVALID.into());
    }
    if *remaining < 4 {
        return Err(LIMIT.into());
    }
    let mut file = archive.by_name(part).map_err(|_| INVALID)?;
    if file.encrypted()
        || !file.is_file()
        || file.is_symlink()
        || file
            .unix_mode()
            .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000))
    {
        return Err(INVALID.into());
    }
    let size = file.size();
    if size > ENCODED || file.compressed_size() > ENCODED {
        return Err(LIMIT.into());
    }
    // Do not let a forged ZIP length grow the buffer. Probe EOF for both
    // excess output and a CRC error after the final advertised byte.
    let mut encoded = Vec::new();
    encoded
        .try_reserve_exact(size as usize)
        .map_err(|_| LIMIT)?;
    encoded.resize(size as usize, 0);
    for chunk in encoded.chunks_mut(64 * 1024) {
        budget.check()?;
        file.read_exact(chunk).map_err(|_| INVALID)?;
    }
    if file.read(&mut [0]).map_err(|_| INVALID)? != 0 {
        return Err(LIMIT.into());
    }
    drop(file);
    budget.check()?;

    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(16 * 1024 * 1024);
    let input = Cursor::new(encoded);
    let mut decoder: Box<dyn ImageDecoder> = if jpeg {
        let mut decoder = JpegDecoder::new(input).map_err(decode_error)?;
        decoder.set_limits(limits).map_err(decode_error)?;
        Box::new(decoder)
    } else {
        let decoder = PngDecoder::with_limits(input, limits).map_err(decode_error)?;
        if decoder.is_apng().map_err(decode_error)? {
            return Err(INVALID.into());
        }
        Box::new(decoder)
    };
    let (width, height) = decoder.dimensions();
    let bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(LIMIT)?;
    let available = (*remaining).min(DECODED);
    if bytes == 0 || bytes > available || decoder.total_bytes() > available as u64 {
        return Err(LIMIT.into());
    }
    budget.check()?;
    let orientation = decoder.orientation().map_err(decode_error)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    image.apply_orientation(orientation);
    let mut pixels = image.into_rgba8();
    budget.check()?;
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    budget.check()?;
    *remaining -= bytes;
    Ok(Arc::new(gpui::RenderImage::new(vec![Frame::new(pixels)])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        sync::atomic::AtomicBool,
        time::{Duration, Instant},
    };

    #[test]
    fn picture_charges_only_successful_bgra_frames_to_the_slide() {
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 1, image::Rgba([12, 34, 56, 78]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let part = "ppt/media/image1.png";
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(part, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(png.get_ref()).unwrap();
        let mut archive = ZipArchive::new(zip.finish().unwrap()).unwrap();
        let budget = Budget {
            cancel: Arc::new(AtomicBool::new(false)),
            deadline: Instant::now() + Duration::from_secs(5),
        };
        let mut remaining = 15;
        let frame = read(&mut archive, &budget, part, &mut remaining).unwrap();
        assert_eq!(
            frame.as_bytes(0).unwrap(),
            &[56, 34, 12, 78, 56, 34, 12, 78]
        );
        assert_eq!(remaining, 7);
        assert!(matches!(read(&mut archive, &budget, part, &mut remaining), Err(e) if e == LIMIT));
        assert_eq!(remaining, 7);
    }
}
