use image::{ImageFormat, ImageReader, Limits};
use quick_xml::{Reader, events::Event};
use sphyrna_contracts::MessageAttachmentKind;
use std::io::{Cursor, Read};

pub(super) const FILE_LIMIT: usize = 8 * 1024 * 1024;
pub(super) const IMAGE_LIMIT: usize = 4 * 1024 * 1024;
pub(super) const TEXT_LIMIT: usize = 128 * 1024;
const XML_LIMIT: usize = 4 * 1024 * 1024;
const PDF_PAGE_LIMIT: usize = 100;
const PDF_STREAM_LIMIT: usize = 1024 * 1024;

pub(super) fn prepare(
    name: &str,
    bytes: &[u8],
) -> Result<(MessageAttachmentKind, &'static str, Option<String>), String> {
    if name.trim().is_empty()
        || name.len() > 255
        || name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return Err("Choose a file with a valid name.".into());
    }
    if bytes.is_empty() || bytes.len() > FILE_LIMIT {
        return Err("Attachments must contain between one byte and 8 MiB.".into());
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let extension = extension.as_deref().unwrap_or("");
    if matches!(
        extension,
        "csv" | "tsv" | "xls" | "xlsx" | "xlsm" | "ods" | "ppt" | "pptx" | "odp"
    ) {
        return Err("Spreadsheet and presentation attachments are unsupported.".into());
    }
    let image_format = image::guess_format(bytes).ok();
    if let Some(format) = image_format {
        let mime = match format {
            ImageFormat::Gif => "image/gif",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Png => "image/png",
            ImageFormat::WebP => "image/webp",
            _ => return Err("Choose a PNG, JPEG, GIF or WebP image.".into()),
        };
        if bytes.len() > IMAGE_LIMIT {
            return Err("The image exceeds 4 MiB.".into());
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        reader
            .decode()
            .map_err(|_| "The image is unreadable or exceeds the supported dimensions.")?;
        return Ok((MessageAttachmentKind::Image, mime, None));
    }

    let (kind, mime, text) = if extension == "pdf" || bytes.starts_with(b"%PDF-") {
        (MessageAttachmentKind::Pdf, "application/pdf", pdf(bytes)?)
    } else if extension == "docx" {
        (
            MessageAttachmentKind::Docx,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            docx(bytes)?,
        )
    } else {
        if matches!(
            extension,
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "doc" | "docm"
        ) {
            return Err("The file could not be read in its selected format.".into());
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "Choose a supported attachment or UTF-8 text file.")?;
        if text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{000c}'))
        {
            return Err("Choose a supported attachment or UTF-8 text file.".into());
        }
        if text.len() > TEXT_LIMIT {
            return Err("The attachment text exceeds 128 KiB.".into());
        }
        (MessageAttachmentKind::Text, "text/plain", text.into())
    };
    if text.trim().is_empty() {
        return Err("The attachment contains no readable text. Scanned pages require OCR.".into());
    }
    Ok((kind, mime, Some(text)))
}

fn append(output: &mut String, text: &str) -> Result<(), String> {
    if output.len() + text.len() > TEXT_LIMIT {
        return Err("The attachment text exceeds 128 KiB.".into());
    }
    output.push_str(text);
    Ok(())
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
    .map_err(|_| "The PDF is unreadable, encrypted or exceeds the extraction limits.")?;
    if document.is_encrypted() || document.was_encrypted() {
        return Err("Encrypted PDFs cannot be attached.".into());
    }
    if document.objects.len() > 10_000 {
        return Err("The PDF exceeds the extraction limits.".into());
    }
    let count = document.page_iter().take(PDF_PAGE_LIMIT + 1).count();
    if count == 0 || count > PDF_PAGE_LIMIT {
        return Err("The PDF must contain between 1 and 100 pages.".into());
    }
    let mut text = String::new();
    for page in 1..=count as u32 {
        let page_text = document
            .extract_text_with_limit(&[page], PDF_STREAM_LIMIT)
            .map_err(|_| "Some PDF text could not be extracted within the supported limits.")?;
        append(&mut text, &page_text)?;
    }
    Ok(text)
}

fn docx(bytes: &[u8]) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| "The DOCX archive is unreadable or encrypted.")?;
    if archive.len() > 512 {
        return Err("The DOCX has too many archive entries.".into());
    }
    let document = archive
        .by_name("word/document.xml")
        .map_err(|_| "The DOCX is missing readable document text.")?;
    if document.size() > XML_LIMIT as u64 {
        return Err("The DOCX document XML exceeds 4 MiB.".into());
    }
    let mut xml = Vec::new();
    document
        .take(XML_LIMIT as u64 + 1)
        .read_to_end(&mut xml)
        .map_err(|_| "The DOCX document XML is unreadable.")?;
    if xml.len() > XML_LIMIT {
        return Err("The DOCX document XML exceeds 4 MiB.".into());
    }
    let xml = std::str::from_utf8(&xml).map_err(|_| "The DOCX document XML is unreadable.")?;
    let mut reader = Reader::from_str(xml);
    let mut depth = 0;
    let mut in_text = false;
    let mut text = String::new();
    loop {
        match reader
            .read_event()
            .map_err(|_| "The DOCX contains malformed XML.")?
        {
            Event::Start(node) => {
                depth += 1;
                if depth == 1 && node.local_name().as_ref() != "document" {
                    return Err("The DOCX has no Word document root.".into());
                }
                if depth > 64 {
                    return Err("The DOCX XML exceeds the nesting limit.".into());
                }
                if node.local_name().as_ref() == "t" {
                    in_text = true;
                }
            }
            Event::End(node) => {
                depth -= 1;
                match node.local_name().as_ref() {
                    "t" => in_text = false,
                    "p" => append(&mut text, "\n")?,
                    _ => {}
                }
            }
            Event::Empty(node) if depth > 0 => match node.local_name().as_ref() {
                "tab" => append(&mut text, "\t")?,
                "br" => append(&mut text, "\n")?,
                _ => {}
            },
            Event::Text(value) if in_text => append(&mut text, value.as_ref())?,
            Event::CData(value) if in_text => append(&mut text, value.as_ref())?,
            Event::GeneralRef(reference) if in_text => {
                if let Some(character) = reference
                    .resolve_char_ref()
                    .map_err(|_| "The DOCX has an invalid text entity.")?
                {
                    append(&mut text, character.encode_utf8(&mut [0; 4]))?;
                } else {
                    let value = quick_xml::escape::resolve_predefined_entity(reference.as_ref())
                        .ok_or("The DOCX has an unsupported text entity.")?;
                    append(&mut text, value)?;
                }
            }
            Event::DocType(_) => {
                return Err("The DOCX contains an unsupported XML document type.".into());
            }
            Event::Eof if depth == 0 => break,
            Event::Eof => return Err("The DOCX contains truncated XML.".into()),
            _ => {}
        }
    }
    Ok(text)
}
