use super::*;
use base64::Engine as _;
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits,
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};

use WorkspaceImageFailure as Failure;

const ENCODED_LIMIT: usize = 8 * 1024 * 1024;
const PIXEL_LIMIT: u64 = 16_000_000;

pub(super) enum Format {
    Raster(ImageFormat),
    Svg,
}

pub(super) fn format(path: &Path, head: &[u8]) -> Option<Format> {
    use ImageFormat::*;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    let svg = std::str::from_utf8(head).ok().is_some_and(|text| {
        let text = text.trim_start_matches('\u{feff}').trim_start();
        text.starts_with("<svg") || text.starts_with("<?xml") && text.contains("<svg")
    });
    if extension.eq_ignore_ascii_case("svg") || extension.eq_ignore_ascii_case("svgz") || svg {
        return Some(Format::Svg);
    }
    if let Ok(format @ (Png | Jpeg | Gif | WebP)) = image::guess_format(head) {
        return Some(Format::Raster(format));
    }
    let format = match extension.to_ascii_lowercase().as_str() {
        "png" | "apng" => Png,
        "jpg" | "jpeg" => Jpeg,
        "gif" => Gif,
        "webp" => WebP,
        _ => return None,
    };
    Some(Format::Raster(format))
}

pub(super) fn read(
    format: Format,
    file: &mut File,
    size: u64,
    known_image_sha256: Option<&str>,
    deadline: Instant,
) -> Result<Content, Content> {
    if size > ENCODED_LIMIT as u64 || (matches!(format, Format::Svg) && size > 1024 * 1024) {
        return Ok(Content::UnsupportedImage {
            reason: Failure::EncodedLimit,
        });
    }
    file.rewind().map_err(|_| Content::IoError)?;
    let bytes = read_known(file, size as usize, deadline)?;
    // Hash the bounded source, including every frame. Matching bytes need no
    // second decode or base64 transfer. The caller still verifies the open entry.
    let source_sha256 = format!("{:x}", Sha256::digest(&bytes));
    check_deadline(deadline)?;
    if known_image_sha256 == Some(source_sha256.as_str()) {
        return Ok(Content::ImageUnchanged { source_sha256 });
    }
    let content = match format {
        Format::Raster(format) => verify(format, bytes, source_sha256, deadline),
        Format::Svg => render_svg(&bytes, source_sha256, deadline),
    }
    .unwrap_or_else(|reason| Content::UnsupportedImage { reason });
    check_deadline(deadline)?;
    Ok(content)
}

fn verify(
    format: ImageFormat,
    bytes: Vec<u8>,
    source_sha256: String,
    deadline: Instant,
) -> Result<Content, Failure> {
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    let limits = limits_for_decode();
    reader.limits(limits.clone());
    let (width, height) = reader
        .into_dimensions()
        .map_err(|_| Failure::DecodeFailed)?;
    if width == 0 || height == 0 {
        return Err(Failure::DecodeFailed);
    }
    if u64::from(width) * u64::from(height) > PIXEL_LIMIT {
        return Err(Failure::PixelLimit);
    }

    let mime_type = format.to_mime_type();
    let data = Cursor::new(&bytes);
    let invalid = |_| Failure::DecodeFailed;
    let first = match format {
        ImageFormat::Png => {
            let decoder = PngDecoder::with_limits(data, limits).map_err(invalid)?;
            if decoder.is_apng().map_err(invalid)? {
                let frame = decoder
                    .apng()
                    .map_err(invalid)?
                    .into_frames()
                    .next()
                    .ok_or(Failure::DecodeFailed)?
                    .map_err(invalid)?;
                Some(frame.into_buffer())
            } else {
                DynamicImage::from_decoder(decoder).map_err(invalid)?;
                None
            }
        }
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(data).map_err(invalid)?;
            decoder.set_limits(limits).map_err(invalid)?;
            let mut frames = decoder.into_frames();
            let first = frames
                .next()
                .ok_or(Failure::DecodeFailed)?
                .map_err(invalid)?;
            frames
                .next()
                .transpose()
                .map_err(invalid)?
                .map(|_| first.into_buffer())
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(data).map_err(invalid)?;
            decoder.set_limits(limits).map_err(invalid)?;
            if decoder.has_animation() {
                let frame = decoder
                    .into_frames()
                    .next()
                    .ok_or(Failure::DecodeFailed)?
                    .map_err(invalid)?;
                Some(frame.into_buffer())
            } else {
                DynamicImage::from_decoder(decoder).map_err(invalid)?;
                None
            }
        }
        ImageFormat::Jpeg => {
            let mut reader = ImageReader::with_format(data, format);
            reader.limits(limits);
            reader.decode().map_err(invalid)?;
            None
        }
        _ => return Err(Failure::DecodeFailed),
    };
    let animated = first.is_some();
    let (mime_type, bytes) = if let Some(frame) = first {
        use image::ImageEncoder;
        let mut still = StillImage {
            bytes: Vec::new(),
            deadline,
            exceeded: false,
        };
        let encoded = image::codecs::png::PngEncoder::new(&mut still).write_image(
            frame.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        );
        if still.exceeded {
            return Err(Failure::EncodedLimit);
        }
        encoded.map_err(invalid)?;
        ("image/png", still.bytes)
    } else {
        (mime_type, bytes)
    };
    Ok(Content::Image {
        source_sha256,
        mime_type: mime_type.into(),
        data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        width,
        height,
        animated,
    })
}

fn limits_for_decode() -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(192 * 1024 * 1024);
    limits
}

struct StillImage {
    bytes: Vec<u8>,
    deadline: Instant,
    exceeded: bool,
}

impl Write for StillImage {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if Instant::now() >= self.deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if self.bytes.len() + bytes.len() > ENCODED_LIMIT {
            self.exceeded = true;
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Rasterize static vectors without handing any markup or referenced files to the webview.
fn render_svg(bytes: &[u8], source_sha256: String, deadline: Instant) -> Result<Content, Failure> {
    use resvg::{tiny_skia, usvg};
    static FONTS: std::sync::LazyLock<usvg::FontdbResolver> =
        std::sync::LazyLock::new(usvg::FontdbResolver::system);
    let xml = std::str::from_utf8(bytes).map_err(|_| Failure::Svg)?;
    // Reject DTDs and bound the XML before expanding styles or references.
    // Patterns and filters allocate their own intermediate surfaces. A cap
    // on the final raster alone cannot bound those allocations.
    let doc = usvg::roxmltree::Document::parse_with_options(
        xml,
        usvg::roxmltree::ParsingOptions {
            nodes_limit: 8192,
            ..Default::default()
        },
    )
    .map_err(|_| Failure::Svg)?;
    if doc.descendants().any(|node| {
        matches!(
            node.tag_name().name(),
            "pattern" | "filter" | "use" | "image" | "mask" | "marker" | "clipPath"
        )
    }) {
        return Err(Failure::Svg);
    }
    let resolvers = usvg::Resolvers {
        font: &*FONTS,
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let options = usvg::Options {
        max_depth: 64,
        ..Default::default()
    };
    let tree = usvg::Tree::from_xmltree(&doc, &options, &resolvers).map_err(|_| Failure::Svg)?;
    if tree.root().children().is_empty()
        || !tree.filters().is_empty()
        || !tree.patterns().is_empty()
        || Instant::now() >= deadline
    {
        return Err(Failure::Svg);
    }
    let size = tree.size();
    let scale = (2048. / size.width().max(size.height())).min(2.);
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;
    let mut pixels = tiny_skia::Pixmap::new(width, height).ok_or(Failure::PixelLimit)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    let mut still = StillImage {
        bytes: Vec::new(),
        deadline,
        exceeded: false,
    };
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(&mut still)
        .write_image(
            &pixels.take_demultiplied(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| {
            if still.exceeded {
                Failure::EncodedLimit
            } else {
                Failure::DecodeFailed
            }
        })?;
    Ok(Content::Image {
        source_sha256,
        mime_type: "image/png".into(),
        width,
        height,
        animated: false,
        data_base64: base64::engine::general_purpose::STANDARD.encode(still.bytes),
    })
}
