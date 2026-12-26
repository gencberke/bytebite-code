use super::*;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};

mod image_preview;
mod structured_preview;
mod text_window;

use WorkspaceFileContent as Content;
use WorkspaceTextLimit as Limit;

const COMPLETE_BYTES: usize = 1024 * 1024;
const COMPLETE_LINES: usize = 20_000;
const PIECE_BYTES: usize = 64 * 1024;
const BUFFER_BYTES: usize = 32 * 1024;
const BOM: &[u8] = b"\xef\xbb\xbf";

pub(super) fn read(
    reads: &WorkspaceReads,
    root: &Path,
    identity: &ReadIdentity,
    request: &ReadWorkspaceFileRequest,
    deadline: Instant,
) -> Result<(String, u64, Content), Content> {
    let workspace = reads.open(&identity.session, root).map_err(error_content)?;
    let path = Path::new(&identity.path);
    let mut entry = workspace.entry(path, false).map_err(|error| {
        if request.cursor.is_some() {
            Content::StaleCursor
        } else {
            error_content(error)
        }
    })?;
    let stamp = entry.revision;
    let size = entry.size;
    let (mut content, pieces) = if let Some(cursor) = &request.cursor {
        let Some(Next::File {
            mut pieces,
            line,
            end_line,
        }) = reads.continuation(cursor, identity, stamp)
        else {
            return Err(Content::StaleCursor);
        };
        if (line, end_line) != (request.line, request.end_line) {
            return Err(Content::StaleCursor);
        }
        #[cfg(test)]
        if let Some(edit) = BEFORE_PAGE.take() {
            edit(&root.join(path));
        }
        let piece = pieces.pop_front().ok_or(Content::StaleCursor)?;
        entry
            .file
            .seek(SeekFrom::Start(piece.start as u64))
            .map_err(|_| Content::IoError)?;
        let bytes = read_known(&mut entry.file, piece.end - piece.start, deadline)?;
        // A previously valid text page can split a new UTF-8 character
        // after an in-place edit. Restart the view instead of reporting a
        // different file kind from one isolated piece.
        let text = decode(&bytes).map_err(|_| Content::StaleCursor)?;
        (piece.content(text), pieces)
    } else {
        first_piece(&mut entry.file, path, size, request, deadline)?
    };
    workspace
        .verify_entry(path, false, &entry)
        .map_err(error_content)?;
    check_deadline(deadline)?;
    if let Content::TextComplete { next_cursor, .. } = &mut content {
        *next_cursor = (!pieces.is_empty()).then(|| {
            reads.remember(
                identity,
                stamp,
                Next::File {
                    pieces,
                    line: request.line,
                    end_line: request.end_line,
                },
            )
        });
    }
    Ok((revision_token(identity, stamp), size, content))
}

/// Read a confined workspace text file in one pass within the complete-text
/// size and line limits (for isolated HTML page previews, avoiding multi-piece
/// cursor round trips and mid-read `StaleCursor` failures).
pub(super) fn read_complete(
    reads: &WorkspaceReads,
    root: &Path,
    identity: &ReadIdentity,
    deadline: Instant,
) -> Result<String, Content> {
    let workspace = reads.open(&identity.session, root).map_err(error_content)?;
    let path = Path::new(&identity.path);
    let mut entry = workspace.entry(path, false).map_err(error_content)?;
    let size = entry.size;
    let mut signature = [0; 512];
    let head = read_up_to(&mut entry.file, &mut signature, deadline)?;
    if head as u64 > size {
        return Err(Content::IoError);
    }
    let head = &signature[..head];
    if image_preview::format(path, head).is_some()
        || binary_magic(head.strip_prefix(BOM).unwrap_or(head))
    {
        return Err(Content::Binary);
    }
    if head.starts_with(b"\xff\xfe") || head.starts_with(b"\xfe\xff") {
        return Err(Content::UnsupportedEncoding);
    }
    if size > COMPLETE_BYTES as u64 {
        return Err(Content::TextWindow {
            text: String::new(),
            start_line: 1,
            end_line: 0,
            eof: false,
            partial_line: false,
            clamped_line: None,
            beyond_scan_limit: false,
            limit_reason: Limit::SizeLimit,
        });
    }
    let bom = usize::from(head.starts_with(BOM)) * BOM.len();
    entry
        .file
        .seek(SeekFrom::Start(bom as u64))
        .map_err(|_| Content::IoError)?;
    let bytes = read_known(&mut entry.file, size as usize - bom, deadline)?;
    let decoded = decode(&bytes)?;
    if line_starts(decoded.as_bytes()).len() > COMPLETE_LINES {
        return Err(Content::TextWindow {
            text: String::new(),
            start_line: 1,
            end_line: 0,
            eof: false,
            partial_line: false,
            clamped_line: None,
            beyond_scan_limit: false,
            limit_reason: Limit::LineLimit,
        });
    }
    let text = decoded.to_owned();
    workspace
        .verify_entry(path, false, &entry)
        .map_err(error_content)?;
    check_deadline(deadline)?;
    Ok(text)
}

/// Read at most `limit` bytes from `start`, so a player can seek in a long
/// recording without the whole file in memory.
pub(super) fn read_range(
    reads: &WorkspaceReads,
    root: &Path,
    identity: &ReadIdentity,
    start: u64,
    limit: usize,
    revision: Option<&str>,
    deadline: Instant,
) -> Result<(Vec<u8>, u64), Content> {
    let workspace = reads.open(&identity.session, root).map_err(error_content)?;
    let path = Path::new(&identity.path);
    let mut entry = workspace.entry(path, false).map_err(error_content)?;
    let size = entry.size;
    if revision.is_some_and(|expected| revision_token(identity, entry.revision) != expected) {
        return Err(Content::StaleCursor);
    }
    let length = size.saturating_sub(start).min(limit as u64) as usize;
    let bytes = if length == 0 {
        Vec::new()
    } else {
        entry
            .file
            .seek(SeekFrom::Start(start))
            .map_err(|_| Content::IoError)?;
        read_known(&mut entry.file, length, deadline)?
    };
    workspace
        .verify_entry(path, false, &entry)
        .map_err(error_content)?;
    Ok((bytes, size))
}

type Preview = (Content, VecDeque<Piece>);

fn first_piece(
    file: &mut File,
    path: &Path,
    size: u64,
    request: &ReadWorkspaceFileRequest,
    deadline: Instant,
) -> Result<Preview, Content> {
    let mut signature = [0; 512];
    let head = read_up_to(file, &mut signature, deadline)?;
    if head as u64 > size {
        return Err(Content::StaleCursor);
    }
    let head = &signature[..head];
    let preview = if let Some(image) = image_preview::format(path, head) {
        (
            image_preview::read(
                image,
                file,
                size,
                request.known_image_sha256.as_deref(),
                deadline,
            )?,
            VecDeque::new(),
        )
    } else if let Some(content) =
        structured_preview::inspect(file, path, head, size, request, deadline)?
    {
        (content, VecDeque::new())
    } else if head.starts_with(b"\xff\xfe") || head.starts_with(b"\xfe\xff") {
        (Content::UnsupportedEncoding, VecDeque::new())
    } else if binary_magic(head.strip_prefix(BOM).unwrap_or(head)) {
        (Content::Binary, VecDeque::new())
    } else {
        let bom = usize::from(head.starts_with(BOM)) * BOM.len();
        file.seek(SeekFrom::Start(bom as u64))
            .map_err(|_| Content::IoError)?;
        match text(file, size, bom, request, deadline) {
            Ok(result) => result,
            Err(Content::Binary) => (Content::Binary, VecDeque::new()),
            Err(Content::UnsupportedEncoding) => (Content::UnsupportedEncoding, VecDeque::new()),
            Err(error) => return Err(error),
        }
    };

    Ok(preview)
}

fn text(
    file: &mut File,
    size: u64,
    bom: usize,
    request: &ReadWorkspaceFileRequest,
    deadline: Instant,
) -> Result<Preview, Content> {
    if size <= COMPLETE_BYTES as u64 {
        let bytes = read_known(file, size as usize - bom, deadline)?;
        let text = decode(&bytes)?;
        let starts = line_starts(text.as_bytes());
        if starts.len() <= COMPLETE_LINES {
            return Ok(complete(text, &starts, bom, request));
        }
        return Ok((
            text_window::read(
                &mut bytes.as_slice(),
                size - bom as u64,
                bom,
                request,
                Limit::LineLimit,
                deadline,
            )?,
            VecDeque::new(),
        ));
    }
    Ok((
        text_window::read(
            file,
            size - bom as u64,
            bom,
            request,
            Limit::SizeLimit,
            deadline,
        )?,
        VecDeque::new(),
    ))
}

fn decode(bytes: &[u8]) -> Result<&str, Content> {
    if bytes.contains(&0) {
        return Err(Content::Binary);
    }
    std::str::from_utf8(bytes).map_err(|_| Content::UnsupportedEncoding)
}

fn binary_magic(bytes: &[u8]) -> bool {
    [
        b"%PDF-".as_slice(),
        b"PK\x03\x04",
        b"PK\x05\x06",
        b"\x7fELF",
        b"\x1f\x8b",
        b"\0asm",
        b"!<arch>\n",
        b"\xca\xfe\xba\xbe",
    ]
    .iter()
    .any(|magic| bytes.starts_with(magic))
}

fn line_starts(bytes: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes[index], b'\r' | b'\n') {
            index += usize::from(bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n'));
            starts.push(index + 1);
            if starts.len() > COMPLETE_LINES {
                break;
            }
        }
        index += 1;
    }
    starts
}

// Store only page coordinates on the cursor. Even a full 1 MiB preview
// needs at most 17 pieces. Each continuation reopens and verifies the same
// revision, without retaining the body or rescanning its line boundaries.
#[derive(Clone)]
pub(super) struct Piece {
    start: usize,
    end: usize,
    start_line: u32,
    end_line: u32,
    total: u32,
    eof: bool,
    clamped_line: Option<u32>,
}

impl Piece {
    fn content(&self, text: &str) -> Content {
        Content::TextComplete {
            text: text.into(),
            start_byte: self.start as u32,
            end_byte: self.end as u32,
            start_line: self.start_line,
            end_line: self.end_line,
            total_lines: Some(self.total),
            eof: self.eof,
            clamped_line: self.clamped_line,
            next_cursor: None,
        }
    }
}

fn complete(
    text: &str,
    starts: &[usize],
    bom: usize,
    request: &ReadWorkspaceFileRequest,
) -> Preview {
    let total = starts.len() as u32;
    let requested = request.line.unwrap_or(1);
    let line = requested.min(total);
    let mut start = starts[line as usize - 1];
    let last_in_view = request.end_line.unwrap_or(total).min(total);
    let view_end = starts
        .get(last_in_view as usize)
        .copied()
        .unwrap_or(text.len());
    let mut pieces = VecDeque::new();
    loop {
        let mut end = (start + PIECE_BYTES).min(view_end);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end < view_end && text.as_bytes()[end - 1] == b'\r' && text.as_bytes()[end] == b'\n' {
            end -= 1;
        }
        pieces.push_back(Piece {
            start: start + bom,
            end: end + bom,
            start_line: starts.partition_point(|&line| line <= start) as u32,
            end_line: if end == view_end {
                last_in_view
            } else {
                starts.partition_point(|&line| line < end) as u32
            },
            total,
            eof: end == text.len(),
            clamped_line: (requested > total).then_some(total),
        });
        if end == view_end {
            break;
        }
        start = end;
    }
    let first = pieces.pop_front().expect("even empty text has one piece");
    (
        first.content(&text[first.start - bom..first.end - bom]),
        pieces,
    )
}

fn error_content(error: WorkspaceEntryError) -> Content {
    match error {
        WorkspaceEntryError::Unavailable => Content::WorkspaceUnavailable,
        WorkspaceEntryError::Missing | WorkspaceEntryError::NotDirectory => Content::Missing,
        WorkspaceEntryError::Symlink => Content::Symlink,
        WorkspaceEntryError::Special | WorkspaceEntryError::Restricted => Content::RestrictedPath,
        WorkspaceEntryError::IsDirectory => Content::IsDirectory,
        WorkspaceEntryError::TimedOut => Content::TimedOut,
        WorkspaceEntryError::Changed => Content::StaleCursor,
        WorkspaceEntryError::Io | WorkspaceEntryError::Limit => Content::IoError,
    }
}

fn check_deadline(deadline: Instant) -> Result<(), Content> {
    if Instant::now() >= deadline {
        Err(Content::TimedOut)
    } else {
        Ok(())
    }
}

fn read_up_to(
    reader: &mut impl Read,
    target: &mut [u8],
    deadline: Instant,
) -> Result<usize, Content> {
    let mut filled = 0;
    while filled < target.len() {
        check_deadline(deadline)?;
        let end = target.len().min(filled + BUFFER_BYTES);
        match reader.read(&mut target[filled..end]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Content::IoError),
        }
    }
    Ok(filled)
}

fn read_known(
    reader: &mut impl Read,
    length: usize,
    deadline: Instant,
) -> Result<Vec<u8>, Content> {
    let mut bytes = vec![0; length];
    if read_up_to(reader, &mut bytes, deadline)? != length {
        return Err(Content::StaleCursor);
    }
    Ok(bytes)
}

#[cfg(test)]
thread_local! {
    static BEFORE_PAGE: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
}

#[test]
fn a_changed_utf8_boundary_restarts_the_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("text"), vec![b'x'; PIECE_BYTES + 1]).unwrap();
    let reads = WorkspaceReads::default();
    let identity = ReadIdentity {
        session: "session".into(),
        binding: "workspace".into(),
        path: "text".into(),
    };
    let mut request = ReadWorkspaceFileRequest {
        table_source: None,
        known_image_sha256: None,
        session_id: identity.session.clone(),
        path: identity.path.clone(),
        line: None,
        end_line: None,
        cursor: None,
    };
    let deadline = Instant::now() + DEADLINE;
    let (
        _,
        _,
        Content::TextComplete {
            next_cursor: Some(cursor),
            ..
        },
    ) = read(&reads, &root, &identity, &request, deadline).unwrap()
    else {
        panic!()
    };
    request.cursor = Some(cursor);
    BEFORE_PAGE.set(Some(|path| {
        // Valid text, but the old page starts inside the new final character.
        std::fs::write(path, "x".repeat(PIECE_BYTES - 1) + "ç").unwrap();
    }));
    assert!(matches!(
        read(&reads, &root, &identity, &request, deadline),
        Err(Content::StaleCursor)
    ));
}
