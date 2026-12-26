use super::*;
use WorkspacePreviewFormat as Format;

/// Only return a descriptor for a document or media stream. The active
/// viewer will ask for the bytes it needs against this exact revision.
pub(super) fn inspect(
    file: &mut File,
    path: &Path,
    head: &[u8],
    size: u64,
    request: &ReadWorkspaceFileRequest,
    deadline: Instant,
) -> Result<Option<Content>, Content> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let zip = head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06");
    let format = match ext.as_str() {
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "aac" => Format::Audio,
        "mp4" | "mov" | "m4v" | "webm" | "ogv" => Format::Video,
        "pdf" if head.starts_with(b"%PDF-") => Format::Pdf,
        "docx" if zip => Format::Docx,
        "pptx" if zip => Format::Pptx,
        "xlsx" if zip => Format::Xlsx,
        "csv" | "tsv"
            if !request.table_source.unwrap_or(request.line.is_some())
                && size <= COMPLETE_BYTES as u64
                && !head.contains(&0) =>
        {
            file.rewind().map_err(|_| Content::IoError)?;
            let bytes = read_known(file, size as usize, deadline)?;
            let first = head.split(|b| *b == b'\n').next().unwrap_or_default();
            let delimiter = if ext == "tsv" {
                b'\t'
            } else if first.contains(&b';') && !first.contains(&b',') {
                b';'
            } else {
                b','
            };
            let mut records = csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .flexible(true)
                .has_headers(false)
                .from_reader(bytes.as_slice());
            let mut rows = Vec::new();
            let mut cells = 0;
            for record in records.records() {
                check_deadline(deadline)?;
                let Ok(record) = record else { return Ok(None) };
                if record.len() > 128 || record.iter().any(|v| v.len() > 4096 || v.contains('\0')) {
                    return Ok(None);
                }
                cells += record.len();
                if cells > 4000 || rows.len() >= 500 {
                    return Ok(Some(Content::Table {
                        rows,
                        truncated: true,
                    }));
                }
                rows.push(record.iter().map(str::to_owned).collect());
            }
            return Ok((!rows.is_empty()).then_some(Content::Table {
                rows,
                truncated: false,
            }));
        }
        "zip" | "jar" | "epub" if zip && size <= 16 * 1024 * 1024 => {
            // Index names only. Never extract a path, open a member or inflate its data.
            file.rewind().map_err(|_| Content::IoError)?;
            let Ok(archive) = zip::ZipArchive::new(file) else {
                return Ok(Some(Content::Binary));
            };
            let mut rows = vec![vec!["Archive contents".into()]];
            let mut bytes = 0;
            for name in archive.file_names() {
                check_deadline(deadline)?;
                bytes += name.len();
                if rows.len() > 500 || bytes > 128 * 1024 {
                    return Ok(Some(Content::Table {
                        rows,
                        truncated: true,
                    }));
                }
                rows.push(vec![name.to_owned()]);
            }
            return Ok(Some(Content::Table {
                rows,
                truncated: false,
            }));
        }
        _ => return Ok(None),
    };
    Ok(Some(Content::Preview { format }))
}
