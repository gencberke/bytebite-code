use bytebite_code_contracts::MessageAttachmentKind;
use image::{ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder, imageops::FilterType};
use quick_xml::{Reader, events::Event};
use std::io::{Cursor, Read};

pub(super) const FILE_LIMIT: usize = 50 * 1024 * 1024;
// Reserve 768 KiB for text, paths, Skills and protocol fields after base64.
pub(super) const IMAGE_LIMIT: usize = (bytebite_code_runtime::FRAME_LIMIT - 768 * 1024) / 4 * 3;
pub(super) const IMAGE_MAX_EDGE: u32 = 2000;
pub(super) const PREVIEW_LIMIT: usize = 64 * 1024;
const XML_LIMIT: usize = 4 * 1024 * 1024;
const PDF_PAGE_LIMIT: usize = 100;
const PDF_STREAM_LIMIT: usize = 1024 * 1024;

pub(super) struct PreparedContent {
    pub kind: MessageAttachmentKind,
    pub mime_type: &'static str,
    pub bytes: Vec<u8>,
    pub preview_text: Option<String>,
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 255
        && !name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
}

pub(super) fn prepare(name: &str, bytes: Vec<u8>) -> Result<PreparedContent, String> {
    if !valid_name(name) {
        return Err("Choose a file with a valid name.".into());
    }
    if bytes.len() > FILE_LIMIT {
        return Err("Choose a file up to 50 MiB.".into());
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let extension = extension.as_deref().unwrap_or("");

    if let Some(format) = image::guess_format(&bytes).ok().filter(|format| {
        matches!(
            format,
            ImageFormat::Gif | ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
        )
    }) && let Some((mime, prepared_bytes)) = prepare_image(format, &bytes)
    {
        return Ok(PreparedContent {
            kind: MessageAttachmentKind::Image,
            mime_type: mime,
            bytes: prepared_bytes,
            preview_text: None,
        });
    }

    if extension == "pdf" || bytes.starts_with(b"%PDF-") {
        let preview_text = pdf(&bytes).ok().filter(|text| !text.trim().is_empty());
        return Ok(PreparedContent {
            kind: MessageAttachmentKind::Pdf,
            mime_type: "application/pdf",
            bytes,
            preview_text,
        });
    }

    if extension == "docx" {
        let preview_text = docx(&bytes).ok().filter(|text| !text.trim().is_empty());
        return Ok(PreparedContent {
            kind: MessageAttachmentKind::Docx,
            mime_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            bytes,
            preview_text,
        });
    }

    if !bytes.contains(&0)
        && let Ok(text) = std::str::from_utf8(&bytes)
    {
        let preview_text = (!text.is_empty()).then(|| truncate_utf8(text, PREVIEW_LIMIT));
        return Ok(PreparedContent {
            kind: MessageAttachmentKind::Text,
            mime_type: text_mime(extension),
            bytes,
            preview_text,
        });
    }

    Ok(PreparedContent {
        kind: MessageAttachmentKind::File,
        mime_type: binary_mime(extension),
        bytes,
        preview_text: None,
    })
}

fn prepare_image(format: ImageFormat, bytes: &[u8]) -> Option<(&'static str, Vec<u8>)> {
    let original_mime = match format {
        ImageFormat::Gif => "image/gif",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Png => "image/png",
        ImageFormat::WebP => "image/webp",
        _ => return None,
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().ok()?;
    let longest = decoded.width().max(decoded.height());
    if longest <= IMAGE_MAX_EDGE && bytes.len() <= IMAGE_LIMIT {
        return Some((original_mime, bytes.to_vec()));
    }
    let resized = if longest > IMAGE_MAX_EDGE {
        decoded.resize(IMAGE_MAX_EDGE, IMAGE_MAX_EDGE, FilterType::Triangle)
    } else {
        decoded
    };
    if format != ImageFormat::Jpeg {
        let mut png_bytes = Vec::new();
        if resized
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .is_ok()
            && png_bytes.len() <= IMAGE_LIMIT
        {
            return Some(("image/png", png_bytes));
        }
    }
    for (edge, quality) in [(IMAGE_MAX_EDGE, 88u8), (1280, 82u8)] {
        let candidate = if resized.width().max(resized.height()) > edge {
            resized.resize(edge, edge, FilterType::Triangle)
        } else {
            resized.clone()
        };
        let mut jpg_bytes = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut jpg_bytes, quality);
        if candidate.to_rgb8().write_with_encoder(encoder).is_ok() && jpg_bytes.len() <= IMAGE_LIMIT
        {
            return Some(("image/jpeg", jpg_bytes));
        }
    }
    None
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn text_mime(extension: &str) -> &'static str {
    match extension {
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "json" | "jsonl" => "application/json",
        "md" | "markdown" => "text/markdown",
        "html" | "htm" => "text/html",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "yaml" | "yml" => "application/yaml",
        "toml" => "application/toml",
        "css" => "text/css",
        "js" | "mjs" | "cjs" => "text/javascript",
        "ts" | "tsx" => "text/typescript",
        _ => "text/plain",
    }
}

fn binary_mime(extension: &str) -> &'static str {
    match extension {
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsm" => "application/vnd.ms-excel.sheet.macroEnabled.12",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "doc" => "application/msword",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "tar" => "application/x-tar",
        "sqlite" | "sqlite3" | "db" => "application/vnd.sqlite3",
        "heic" => "image/heic",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn append_preview(output: &mut String, text: &str) -> bool {
    if output.len() >= PREVIEW_LIMIT {
        return false;
    }
    let remaining = PREVIEW_LIMIT - output.len();
    if text.len() <= remaining {
        output.push_str(text);
        true
    } else {
        output.push_str(&truncate_utf8(text, remaining));
        false
    }
}

fn pdf(bytes: &[u8]) -> Result<String, String> {
    let document = lopdf::Document::load_mem_with_options(
        bytes,
        lopdf::LoadOptions {
            strict: true,
            max_decompressed_size: Some(PDF_STREAM_LIMIT),
            ..Default::default()
        },
    )
    .map_err(|_| "unreadable pdf")?;
    if document.is_encrypted() || document.was_encrypted() {
        return Err("encrypted pdf".into());
    }
    if document.objects.len() > 10_000 {
        return Err("large pdf".into());
    }
    let count = document.page_iter().take(PDF_PAGE_LIMIT).count();
    if count == 0 {
        return Err("empty pdf".into());
    }
    let mut text = String::new();
    for page in 1..=count as u32 {
        let Ok(page_text) = document.extract_text_with_limit(&[page], PDF_STREAM_LIMIT) else {
            break;
        };
        if !append_preview(&mut text, &page_text) {
            break;
        }
    }
    Ok(text)
}

fn docx(bytes: &[u8]) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "unreadable docx")?;
    if archive.len() > 512 {
        return Err("large docx".into());
    }
    let document = archive
        .by_name("word/document.xml")
        .map_err(|_| "missing docx xml")?;
    if document.size() > XML_LIMIT as u64 {
        return Err("large docx xml".into());
    }
    let mut xml = Vec::new();
    document
        .take(XML_LIMIT as u64 + 1)
        .read_to_end(&mut xml)
        .map_err(|_| "unreadable docx xml")?;
    if xml.len() > XML_LIMIT {
        return Err("large docx xml".into());
    }
    let xml = std::str::from_utf8(&xml).map_err(|_| "invalid utf8 docx xml")?;
    let mut reader = Reader::from_str(xml);
    let mut depth = 0;
    let mut in_text = false;
    let mut text = String::new();
    loop {
        match reader.read_event().map_err(|_| "malformed docx xml")? {
            Event::Start(node) => {
                depth += 1;
                if depth == 1 && node.local_name().as_ref() != "document" {
                    return Err("invalid docx root".into());
                }
                if depth > 64 {
                    return Err("deep docx xml".into());
                }
                if node.local_name().as_ref() == "t" {
                    in_text = true;
                }
            }
            Event::End(node) => {
                depth -= 1;
                match node.local_name().as_ref() {
                    "t" => in_text = false,
                    "p" if !append_preview(&mut text, "\n") => break,
                    _ => {}
                }
            }
            Event::Empty(node) if depth > 0 => match node.local_name().as_ref() {
                "tab" if !append_preview(&mut text, "\t") => break,
                "br" if !append_preview(&mut text, "\n") => break,
                _ => {}
            },
            Event::Text(value) if in_text => {
                if !append_preview(&mut text, value.as_ref()) {
                    break;
                }
            }
            Event::CData(value) if in_text => {
                if !append_preview(&mut text, value.as_ref()) {
                    break;
                }
            }
            Event::GeneralRef(reference) if in_text => {
                let piece = if let Some(character) =
                    reference.resolve_char_ref().map_err(|_| "invalid entity")?
                {
                    let mut buf = [0u8; 4];
                    append_preview(&mut text, character.encode_utf8(&mut buf))
                } else {
                    let value = quick_xml::escape::resolve_predefined_entity(reference.as_ref())
                        .ok_or("unsupported entity")?;
                    append_preview(&mut text, value)
                };
                if !piece {
                    break;
                }
            }
            Event::DocType(_) => return Err("unsupported doctype".into()),
            Event::Eof if depth == 0 => break,
            Event::Eof => return Err("truncated docx xml".into()),
            _ => {}
        }
    }
    Ok(text)
}
