use super::{
    Action, Context, Inspector, LocalWorkspace, Location, Page, Row, Style, Window, worker,
};
use base64::Engine as _;
use bytebite_code_contracts::{
    ListWorkspaceDirectoryRequest, ReadWorkspaceFileRequest, WorkspaceDirectoryEntryKind as Kind,
    WorkspaceDirectoryOutcome as Outcome, WorkspaceDirectoryPage, WorkspaceFileContent as Content,
    WorkspaceIgnoreState, WorkspaceImageFailure, WorkspacePreviewFormat as Format,
};
use gpui::{Image, ImageFormat};
use std::time::{Duration, Instant};

const STALE: &str = "The file changed while it was being read. Refresh Files to read it again.";
const TREE_LIMIT: usize = 10_000;
const FILE_LIMIT: usize = 1024 * 1024;
const TYPEAHEAD_WINDOW: Duration = Duration::from_millis(600);

#[derive(Clone, PartialEq, Eq)]
pub(super) struct More {
    pub path: String,
    cursor: String,
    page: usize,
    retry: bool,
    binding: Option<String>,
    revision: Option<String>,
}

async fn directory(
    engine: LocalWorkspace,
    id: String,
    path: String,
    more: Option<More>,
    depth: usize,
) -> Result<(String, Vec<Row>), String> {
    let request = ListWorkspaceDirectoryRequest {
        session_id: id.clone(),
        path: path.clone(),
        cursor: more.as_ref().map(|m| m.cursor.clone()),
    };
    let page = engine.read_workspace_directory(request).await;
    checked_directory(page, &id, &path, more.as_ref(), depth)
}

fn checked_directory(
    page: WorkspaceDirectoryPage,
    id: &str,
    path: &str,
    more: Option<&More>,
    depth: usize,
) -> Result<(String, Vec<Row>), String> {
    if page.session_id != id
        || page.path != path
        || more.is_some_and(|m| m.binding != page.workspace_binding || m.revision != page.revision)
    {
        return Err("The folder changed. Refresh Files to read it again.".into());
    }
    match page.outcome {
        Outcome::Ready => {
            let binding = page
                .workspace_binding
                .clone()
                .filter(|s| !s.is_empty())
                .ok_or("The session workspace is unavailable.")?;
            if page.revision.as_deref().is_none_or(str::is_empty)
                || page.entries.len() > TREE_LIMIT
                || (page.next_cursor.is_some() && page.entries.is_empty())
                || page
                    .entries
                    .iter()
                    .any(|entry| !child_of(path, &entry.name, &entry.path))
            {
                return Err("The folder changed. Refresh Files to read it again.".into());
            }
            Ok((binding, entries(page, depth, more.map_or(1, |m| m.page))))
        }
        Outcome::WorkspaceUnavailable | Outcome::SessionUnavailable => {
            Err("The session workspace is unavailable.".into())
        }
        Outcome::FolderLimit => Err("This folder has too many entries to list.".into()),
        Outcome::StaleCursor => Err("The folder changed. Refresh Files to read it again.".into()),
        Outcome::TimedOut => Err("The folder read timed out.".into()),
        Outcome::Missing => Err("This folder could not be found.".into()),
        _ => Err("Could not read this folder.".into()),
    }
}

fn child_of(parent: &str, name: &str, path: &str) -> bool {
    if matches!(name, "" | "." | "..")
        || name.contains(['/', '\0'])
        || (cfg!(windows) && name.contains('\\'))
    {
        return false;
    }
    match path.rsplit_once('/') {
        Some((dir, leaf)) => !parent.is_empty() && dir == parent && leaf == name,
        None => parent.is_empty() && path == name,
    }
}

fn entries(page: WorkspaceDirectoryPage, depth: usize, number: usize) -> Vec<Row> {
    let mut rows = Vec::with_capacity(page.entries.len() + 1);
    for entry in page.entries {
        let mut row = Row {
            text: entry.name,
            depth,
            ..Default::default()
        };
        if entry.ignored == WorkspaceIgnoreState::Ignored {
            row.ignored = true
        }
        match entry.kind {
            Kind::Directory => {
                row.style = Style::Folder;
                row.action = Some(Action::Folder {
                    path: entry.path,
                    expanded: false,
                });
            }
            Kind::File | Kind::Deleted => {
                row.style = if entry.kind == Kind::Deleted {
                    Style::Deleted
                } else {
                    Style::File
                };
                row.action = Some(Action::Open(Location::File {
                    path: entry.path,
                    line: None,
                    end_line: None,
                    column: None,
                }));
            }
            Kind::Symlink | Kind::Other => {
                row.note = match entry.kind {
                    Kind::Symlink => "Unavailable symlink",
                    _ => "Unavailable",
                }
                .into();
                row.style = Style::Muted;
            }
        }
        rows.push(row);
    }
    if let Some(cursor) = page.next_cursor {
        let mut row = Row::new("Load more", Style::Normal).action(Action::More(More {
            path: page.path,
            cursor,
            page: number + 1,
            retry: false,
            binding: page.workspace_binding,
            revision: page.revision,
        }));
        row.depth = depth;
        rows.push(row);
    } else if rows.is_empty() && depth > 0 {
        rows.push(Row {
            text: "Empty folder".into(),
            style: Style::Muted,
            depth,
            ..Default::default()
        });
    }
    rows
}

mod git_marks;
pub(super) use git_marks::GitMarks;
mod paging;
mod position;
mod search;
mod tree;
pub(super) use search::Search;
pub(super) use tree::{TreeAnchor, root};

impl Inspector {
    pub(super) fn folder(
        &mut self,
        index: usize,
        path: String,
        expanded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = &mut self.screen.page.rows;
        let depth = rows[index].depth;
        if expanded {
            let start = index + 1;
            let count = rows[start..].iter().take_while(|r| r.depth > depth).count();
            rows.drain(start..start + count);
            rows[index].action = Some(Action::Folder {
                path,
                expanded: false,
            });
            self.invalidate(cx);
            cx.notify();
            return;
        }
        let Some(session) = &self.session else { return };
        let children = directory(
            self.engine.clone(),
            session.id.clone(),
            path.clone(),
            None,
            depth + 1,
        );
        self.run(window, cx, children, move |view, (binding, children)| {
            if view.screen.page.binding.as_ref() != Some(&binding) {
                view.error = Some("The workspace changed. Refresh Files to read it again.".into());
                return;
            }
            let rows = &mut view.screen.page.rows;
            if rows.len() + children.len() > TREE_LIMIT {
                view.error =
                    Some("Too many files are open. Collapse a folder to load more.".into());
                return;
            }
            rows[index].action = Some(Action::Folder {
                path,
                expanded: true,
            });
            rows.splice(index + 1..index + 1, children);
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Unknown,
    Seen,
    Deleted,
}

pub(super) enum Read {
    Open(Status),
    Window(String),
}

fn check_read(
    request: &ReadWorkspaceFileRequest,
    binding: Option<&str>,
    read: &Read,
    result: &bytebite_code_contracts::WorkspaceFileRead,
) -> Result<Option<Page>, String> {
    if result.session_id != request.session_id
        || binding.is_some_and(|b| result.workspace_binding.as_deref() != Some(b))
        || matches!(read, Read::Window(r) if result.revision.as_ref() != Some(r) || result.path != request.path)
        || matches!(read, Read::Open(Status::Deleted))
            && (binding.is_none_or(str::is_empty) || result.path != request.path)
    {
        return Err(STALE.into());
    }
    if !matches!(result.content, Content::Missing) {
        return Ok(None);
    }
    match read {
        Read::Open(Status::Deleted) => {
            let mut page = Page::new(&result.path);
            page.deleted = true;
            page.message("Deleted from the workspace.");
            Ok(Some(page))
        }
        Read::Open(Status::Seen) => Err("This file is no longer in the workspace.".into()),
        _ => Err("This file could not be found.".into()),
    }
}

pub(super) async fn read(
    engine: LocalWorkspace,
    id: String,
    path: String,
    (line, end_line): (Option<u32>, Option<u32>),
    binding: Option<String>,
    read: Read,
) -> Result<Page, String> {
    // Positioned links still see the whole file when it fits. Only bounded
    // windows need a second, positioned request.
    let mut request = ReadWorkspaceFileRequest {
        session_id: id.clone(),
        path,
        line: None,
        end_line: None,
        cursor: None,
        known_image_sha256: None,
        table_source: line.map(|_| true),
    };
    let mut result = engine.read_workspace_file(request.clone()).await;
    if let Some(page) = check_read(&request, binding.as_deref(), &read, &result)? {
        return Ok(page);
    }
    if let Some(number) = line
        && let Content::TextWindow { end_line: last, .. } = &result.content
        && (number > 1 || end_line.is_some_and(|end| end > *last))
    {
        request.line = Some(number);
        request.end_line = end_line;
        let window = engine.read_workspace_file(request.clone()).await;
        if window.session_id != id
            || window.path != result.path
            || window.workspace_binding != result.workspace_binding
            || window.revision != result.revision
            || window.size_bytes != result.size_bytes
        {
            return Err(STALE.into());
        }
        result = window;
    }
    let mut page = Page::new(&result.path);
    page.checked = result
        .workspace_binding
        .as_deref()
        .is_some_and(|s| !s.is_empty())
        && result.revision.as_deref().is_some_and(|s| !s.is_empty())
        && result.size_bytes.is_some()
        && matches!(
            &result.content,
            Content::Image { .. }
                | Content::UnsupportedImage { .. }
                | Content::TextComplete { .. }
                | Content::TextWindow { .. }
                | Content::Table { .. }
                | Content::Preview { .. }
                | Content::UnsupportedEncoding
                | Content::Binary
        );
    if let Some(bytes) = result.size_bytes {
        page.subtitle = file_size(bytes)
    }
    if page.checked {
        page.binding = result.workspace_binding.clone();
        page.revision = result.revision.clone();
    }
    match result.content {
        Content::TextComplete {
            mut text,
            start_line,
            end_line,
            start_byte,
            mut end_byte,
            mut next_cursor,
            total_lines,
            ..
        } => {
            if !page.checked
                || !matches!(start_byte, 0 | 3)
                || start_line != 1
                || end_byte.checked_sub(start_byte).map(|n| n as usize) != Some(text.len())
                || text.len() > FILE_LIMIT
            {
                return Err(STALE.into());
            }
            let mut last = end_line;
            // The engine returns complete previews in pieces up to 64 KiB.
            // A continuation can split a source line. Join bytes before splitting rows.
            let mut pieces = 1;
            while let Some(cursor) = next_cursor.take() {
                if pieces >= 18 {
                    return Err("This file exceeded the text preview limit.".into());
                }
                pieces += 1;
                request.cursor = Some(cursor);
                let part = engine.read_workspace_file(request.clone()).await;
                if part.session_id != id
                    || part.path != result.path
                    || part.size_bytes != result.size_bytes
                    || part.workspace_binding != result.workspace_binding
                    || part.revision != result.revision
                {
                    return Err("The file changed while it was being read.".into());
                }
                match part.content {
                    Content::TextComplete {
                        text: part,
                        start_byte,
                        end_byte: end,
                        end_line,
                        next_cursor: next,
                        ..
                    } if start_byte == end_byte
                        && end > start_byte
                        && (end - start_byte) as usize == part.len()
                        && text.len() + part.len() <= FILE_LIMIT =>
                    {
                        text.push_str(&part);
                        end_byte = end;
                        next_cursor = next;
                        last = end_line;
                    }
                    _ => return Err("The file changed while it was being read.".into()),
                }
            }
            if Some(u64::from(end_byte)) != result.size_bytes
                || total_lines.is_some_and(|n| n != last)
            {
                return Err(STALE.into());
            }
            return worker(move || {
                page.html_digest = super::html::complete_digest(&page.title, &text);
                if markdown(&page.title) {
                    page.markdown = Some(gpui::SharedString::from(text.clone()));
                }
                Ok(source(page, text, start_line, last, true, false))
            })
            .await;
        }
        Content::TextWindow {
            text,
            start_line,
            end_line,
            eof,
            partial_line,
            clamped_line,
            beyond_scan_limit,
            ..
        } => {
            if !page.checked || text.len() > 256 * 1024 {
                return Err(STALE.into());
            }
            if beyond_scan_limit {
                page.notice="The requested line is beyond the preview scan limit. Open the file in your editor.".into();
                return Ok(page);
            }
            if start_line == 0 || start_line > end_line || end_line - start_line >= 401 {
                return Err(STALE.into());
            }
            if partial_line {
                page.notice = "Only part of a long line is shown.".into();
            }
            // A clipped final line may have eof=false even after the engine
            // reached the end while locating a requested line.
            let exhausted = clamped_line == Some(end_line);
            return worker(move || {
                Ok(source(
                    page,
                    text,
                    start_line,
                    end_line,
                    eof || exhausted,
                    partial_line,
                ))
            })
            .await;
        }
        Content::Image {
            mime_type,
            data_base64,
            width,
            height,
            animated,
            ..
        } => {
            const ENCODED: usize = 8 * 1024 * 1024;
            if !page.checked
                || width == 0
                || height == 0
                || u64::from(width) * u64::from(height) > 16_000_000
                || data_base64.len() > ENCODED.div_ceil(3) * 4
            {
                return Err("This image exceeds the preview limit.".into());
            }
            page.image_size = (width, height);
            let format = match mime_type.as_str() {
                "image/png" => ImageFormat::Png,
                "image/jpeg" => ImageFormat::Jpeg,
                "image/webp" => ImageFormat::Webp,
                "image/gif" => ImageFormat::Gif,
                _ => return Err("Unsupported image format.".into()),
            };
            page.subtitle = format!(
                "{} · {width} × {height} · {}{}",
                mime_type.trim_start_matches("image/").to_ascii_uppercase(),
                page.subtitle,
                if animated { " · Still frame" } else { "" }
            );
            return worker(move || {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data_base64)
                    .map_err(|_| "Could not decode the image preview.")?;
                if bytes.is_empty() || bytes.len() > ENCODED {
                    return Err("Invalid image preview.".into());
                }
                page.image = Some(super::picture::Picture::encoded(Image::from_bytes(
                    format, bytes,
                )));
                Ok(page)
            })
            .await;
        }
        Content::Preview {
            format: Format::Audio,
        } => {
            if page.checked && crate::media::audio_path(&result.path) {
                page.audio = true;
            } else {
                page.notice = "Could not verify this recording. Refresh to try again.".into();
            }
        }
        Content::Preview {
            format: Format::Video,
        } => {
            page.video = super::html::Video::checked(&page.title, result.size_bytes, page.checked);
            page.notice = if page.video.is_some() {
                "Open the video preview to play this file."
            } else {
                "Preview requires a checked, supported video up to 32 MiB."
            }
            .into();
        }
        Content::Preview { format } => {
            let preview = match super::document::Position::first(result, format) {
                Ok(doc) => doc.read(engine, 0).await,
                Err(error) => Err(error),
            };
            match preview {
                Ok(preview) => return Ok(preview),
                Err(error) => {
                    page.notice = error;
                    // Busy workers can refuse an unchanged document. Without
                    // its revision the next refresh opens the file again.
                    page.revision = None;
                }
            }
        }
        Content::Table { rows, truncated } => {
            if !page.checked {
                return Err(STALE.into());
            }
            let archive = page.title.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(ext.to_ascii_lowercase().as_str(), "zip" | "jar" | "epub")
            });
            if archive {
                // The engine already read the index. Treat every name as a
                // literal cell, never a file action or extraction target.
                if rows.len() > 501
                    || rows.iter().any(|row| row.len() != 1)
                    || rows.iter().skip(1).map(|r| r[0].len()).sum::<usize>() > 128 * 1024
                {
                    return Err("This archive exceeds the safe preview limit.".into());
                }
                if truncated {
                    page.notice = format!(
                        "Showing the first {} archive entries.",
                        rows.len().saturating_sub(1)
                    );
                }
            } else if truncated {
                page.notice = format!("Showing the first {} rows.", rows.len());
            }
            for (index, row) in rows.into_iter().enumerate() {
                page.table_row((index + 1).to_string(), row);
            }
        }
        Content::Binary if page.checked => page.message(format!("Binary file, {}.", page.subtitle)),
        Content::Binary => return Err("Could not read this file.".into()),
        Content::UnsupportedEncoding => page.message("This file is not supported UTF-8 text."),
        Content::UnsupportedImage { reason } => {
            page.notice = match reason {
                WorkspaceImageFailure::Svg => "This SVG cannot be displayed safely.",
                WorkspaceImageFailure::EncodedLimit => "This image is too large to preview.",
                WorkspaceImageFailure::PixelLimit => "This image has too many pixels to preview.",
                WorkspaceImageFailure::DecodeFailed => {
                    "This image is corrupt or uses an unsupported format."
                }
            }
            .into()
        }
        Content::Symlink => page.message("Symbolic links are unavailable for preview."),
        Content::OutsideWorkspace => {
            return Err("This path is outside the session workspace.".into());
        }
        Content::IsDirectory => page.message("This path is a folder."),
        Content::RestrictedPath => page.message("This path is restricted."),
        Content::InvalidPosition => return Err("This file position is invalid.".into()),
        Content::Missing => return Err("This file could not be found.".into()),
        Content::WorkspaceUnavailable => return Err("The session workspace is unavailable.".into()),
        Content::TimedOut => return Err("The file read timed out.".into()),
        Content::StaleCursor => return Err("The file changed while it was being read.".into()),
        Content::ImageUnchanged { .. } | Content::IoError => {
            return Err("Could not read this file.".into());
        }
    }
    Ok(page)
}

fn source(mut page: Page, text: String, start: u32, end: u32, eof: bool, partial: bool) -> Page {
    page.code = true;
    page.previous = (start > 1).then_some(start.saturating_sub(1));
    page.next = (!eof).then_some(end.saturating_add(1));
    page.subtitle = format!(
        "Lines {start}–{end}{}",
        if partial { " · Partial line" } else { "" }
    );
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    // A window of a large file stays plain, as in the beta.
    let tokens = if start == 1 && eof {
        crate::message::syntax::file_tokens(&page.title, &text)
    } else {
        Vec::new()
    };
    let (mut at, mut first) = (0, 0);
    for (index, line) in text
        .split('\n')
        .take((end.saturating_sub(start) + 1) as usize)
        .enumerate()
    {
        let number = start + index as u32;
        page.source_line(line, number.to_string());
        let end = at + line.len();
        while tokens.get(first).is_some_and(|(span, _)| span.end <= at) {
            first += 1;
        }
        // A line that was broken into rows stays plain.
        if line.len() <= super::MAX_ROW
            && let Some(row) = page.rows.last_mut()
        {
            row.tokens = tokens[first..]
                .iter()
                .take_while(|(span, _)| span.start < end)
                .map(|(span, token)| (span.start.max(at) - at..span.end.min(end) - at, *token))
                .collect();
        }
        at = end + 1;
    }
    page
}

fn markdown(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "md" | "markdown" | "mdx"
        )
    })
}

fn file_size(size: u64) -> String {
    if size < 1024 {
        return format!("{size} B");
    }
    let kb = size / 1024 + u64::from(size % 1024 >= 512);
    let digits = kb.to_string();
    let mut result = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            result.push(',')
        }
        result.push(digit);
    }
    format!("{result} KB")
}

impl Inspector {
    /// Replace the window only after a read of the same file revision succeeds.
    /// On failure keep the old rows and the reading anchor available.
    pub(super) fn file_window(
        &mut self,
        line: Option<u32>,
        table_source: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading || !self.visible || !matches!(self.screen.location, Location::File { .. }) {
            return;
        }
        let Some(session) = &self.session else { return };
        let old = &self.screen.page;
        let (Some(binding), Some(revision)) = (old.binding.clone(), old.revision.clone()) else {
            return;
        };
        let path = old.title.clone();
        let load = read(
            self.engine.clone(),
            session.id.clone(),
            path,
            (line, None),
            Some(binding),
            Read::Window(revision),
        );
        self.run(window, cx, load, move |this, page| {
            this.screen.location = Location::File {
                path: page.title.clone(),
                line,
                end_line: None,
                column: None,
            };
            this.screen.reveal = line.is_some();
            this.screen.table_source = table_source;
            this.screen.wrapped = None;
            this.screen.scroll = gpui::UniformListScrollHandle::new();
            this.install_page(page);
        });
    }

    pub(super) fn markdown_view(&self) -> Option<gpui::AnyElement> {
        use gpui::prelude::*;
        use gpui_base::text::{MarkdownExtensions, TextView};
        use std::sync::OnceLock;
        static EXTENSIONS: OnceLock<MarkdownExtensions> = OnceLock::new();
        let page = &self.screen.page;
        if !page.preview_markdown {
            return None;
        }
        let source = page.markdown.as_ref()?;
        // No task-toggle handler, links, raw HTML or image resolution. All
        // content is confined to the same verified source snapshot.
        // The key outlives a reread, so new text keeps the reading position.
        let session = &self.session.as_ref()?.id;
        let key = gpui::SharedString::from(format!("file-markdown-{session}-{}", page.title));
        let view = TextView::markdown(key, source.clone())
            .markdown_extensions(
                EXTENSIONS
                    .get_or_init(|| MarkdownExtensions::default().raw_html(false))
                    .clone(),
            )
            .link(|_, _| None)
            .image_source(|_| gpui::ImageSource::from(|_: &mut Window, _: &mut gpui::App| None))
            .scrollable(true)
            .size_full();
        Some(
            gpui::div()
                .p_3()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .child(view)
                .into_any_element(),
        )
    }
}

#[derive(Debug, PartialEq)]
enum TreeKey {
    Focus(usize),
    Activate,
}

#[derive(Debug, Default)]
pub(super) struct TreeTypeAhead {
    text: String,
    at: Option<Instant>,
}

impl TreeTypeAhead {
    fn press(&mut self, key: &str, now: Instant) -> &str {
        let key = key.to_lowercase();
        let append = self
            .at
            .is_some_and(|at| now.saturating_duration_since(at) < TYPEAHEAD_WINDOW)
            && self.text != key;
        if append {
            self.text.push_str(&key);
        } else {
            self.text = key;
        }
        self.at = Some(now);
        &self.text
    }
}

fn tree_key(
    rows: &[Row],
    index: usize,
    key: &str,
    typed: &mut TreeTypeAhead,
    now: Instant,
) -> Option<TreeKey> {
    let row = rows.get(index)?;
    let last = rows.len() - 1;
    let expanded = matches!(row.action, Some(Action::Folder { expanded: true, .. }));
    let next = match key {
        "up" => index.saturating_sub(1),
        "down" => (index + 1).min(last),
        "home" => 0,
        "end" => last,
        "enter" | "space" => return Some(TreeKey::Activate),
        "left" if expanded => return Some(TreeKey::Activate),
        "left" => rows[..index]
            .iter()
            .rposition(|r| r.depth < row.depth)
            .unwrap_or(index),
        "right" if expanded => {
            if rows.get(index + 1).is_some_and(|r| r.depth > row.depth) {
                index + 1
            } else {
                index
            }
        }
        "right" if matches!(row.action, Some(Action::Folder { .. })) => {
            return Some(TreeKey::Activate);
        }
        "right" => index,
        _ if key.chars().count() == 1 => {
            let text = typed.press(key, now);
            (1..=rows.len())
                .map(|offset| (index + offset) % rows.len())
                .find(|i| {
                    let name = &rows[*i].text;
                    // Avoid a lowercase allocation per row in large ASCII trees.
                    if name.is_ascii() {
                        name.get(..text.len())
                            .is_some_and(|s| s.eq_ignore_ascii_case(text))
                    } else {
                        name.to_lowercase().starts_with(text)
                    }
                })
                .unwrap_or(index)
        }
        _ => return None,
    };
    Some(TreeKey::Focus(next))
}

fn typed_key(event: &gpui::KeyDownEvent) -> Option<&str> {
    let stroke = &event.keystroke;
    let mods = stroke.modifiers;
    if mods.control || mods.alt || mods.platform || mods.function {
        return None;
    }
    if matches!(
        stroke.key.as_str(),
        "up" | "down" | "home" | "end" | "enter" | "space" | "left" | "right"
    ) {
        return (!mods.shift).then_some(stroke.key.as_str());
    }
    let text = stroke.key_char.as_deref().unwrap_or(&stroke.key);
    (text.chars().count() == 1 && !text.contains(char::is_control)).then_some(text)
}

impl Inspector {
    pub(super) fn tree_key_down(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.visible || !matches!(self.screen.location, Location::Root(super::Tab::Files)) {
            return;
        }
        let Some(key) = typed_key(event) else {
            return;
        };
        if key == "/" {
            self.focus_file_search(window, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        // Do not feed discarded keys into the next prefix. A held letter
        // should not append or rescan the entire tree on every OS repeat.
        if self.loading || (event.is_held && key.chars().count() == 1) {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        let index = self.screen.page.tree_focus.unwrap_or(0);
        let page = &mut self.screen.page;
        let Some(action) = tree_key(
            &page.rows,
            index,
            key,
            &mut page.tree_typeahead,
            Instant::now(),
        ) else {
            return;
        };
        cx.stop_propagation();
        window.prevent_default();
        match action {
            TreeKey::Activate if !event.is_held => {
                self.activate(index, window, cx);
                // Opening a file removes the focused tree. Folder navigation
                // and a rejected open must leave keyboard focus in the tree.
                if matches!(self.screen.location, Location::File { .. }) {
                    self.focus_current_tab(window, cx);
                }
            }
            TreeKey::Activate => {}
            TreeKey::Focus(target) => {
                self.screen.page.tree_focus = Some(target);
                self.screen
                    .scroll
                    .scroll_to_item(target, gpui::ScrollStrategy::Nearest);
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bound_missing_deletion_opens_the_deleted_view() {
        let request = ReadWorkspaceFileRequest {
            session_id: "s".into(),
            path: "src/gone".into(),
            line: None,
            end_line: None,
            cursor: None,
            known_image_sha256: None,
            table_source: None,
        };
        let mut result = bytebite_code_contracts::WorkspaceFileRead {
            session_id: request.session_id.clone(),
            path: request.path.clone(),
            workspace_binding: Some("workspace".into()),
            revision: None,
            size_bytes: None,
            content: Content::Missing,
        };
        let deleted = Read::Open(Status::Deleted);
        let check = |response: &bytebite_code_contracts::WorkspaceFileRead| {
            check_read(&request, Some("workspace"), &deleted, response)
        };
        let page = check(&result).unwrap().unwrap();
        assert!(page.deleted && !page.checked);
        assert_eq!(page.rows[0].text, "Deleted from the workspace.");
        for status in [Status::Unknown, Status::Seen] {
            assert!(check_read(&request, Some("workspace"), &Read::Open(status), &result).is_err());
        }
        assert!(check_read(&request, Some("other"), &deleted, &result).is_err());
        result.session_id = "other".into();
        assert!(check(&result).is_err());
        result.session_id.clone_from(&request.session_id);
        result.path = "other/gone".into();
        assert!(check(&result).is_err());
        result.path.clone_from(&request.path);
        // Continue through the ordinary content and error handling.
        for content in [Content::IoError, Content::TimedOut, Content::Binary] {
            result.content = content;
            assert!(check(&result).unwrap().is_none());
        }
    }

    #[test]
    fn nested_tree_navigation_returns_to_the_direct_parent_and_wraps_typeahead() {
        let folder = |depth, expanded| Row {
            depth,
            action: Some(Action::Folder {
                path: "src".into(),
                expanded,
            }),
            ..Default::default()
        };
        let rows = [
            folder(0, true),
            folder(1, true),
            Row {
                depth: 2,
                ..Row::new("main.rs", Style::File)
            },
            Row {
                depth: 1,
                ..Row::new("mod.rs", Style::File)
            },
            folder(0, false),
        ];
        let now = Instant::now();
        let mut typed = TreeTypeAhead::default();
        let mut press = |index, key| tree_key(&rows, index, key, &mut typed, now);
        assert_eq!(press(2, "left"), Some(TreeKey::Focus(1)));
        assert_eq!(press(3, "left"), Some(TreeKey::Focus(0)));
        assert_eq!(press(0, "right"), Some(TreeKey::Focus(1)));
        assert_eq!(press(4, "right"), Some(TreeKey::Activate));
        assert_eq!(press(3, "m"), Some(TreeKey::Focus(2)));
    }

    #[test]
    fn typeahead_combines_letters_cycles_and_expires_at_the_next_key() {
        let rows = ["main.rs", "mod.rs", "more.rs", "readme.md", "\u{00c9}clair"]
            .map(|name| Row::new(name, Style::File));
        let start = Instant::now();
        let mut typed = TreeTypeAhead::default();
        let mut index = 4;
        for (ms, key, expected) in [
            (0, "m", 0),
            (599, "o", 1),  // "mo", not a fresh "o"
            (1199, "r", 3), // 600 ms breaks the prefix
            (1800, "m", 0),
            (1850, "M", 1),
            (1900, "m", 2),
            (1950, "m", 0),
            (2550, "\u{00e9}", 4),
        ] {
            let now = start + Duration::from_millis(ms);
            assert_eq!(
                tree_key(&rows, index, key, &mut typed, now),
                Some(TreeKey::Focus(expected)),
                "{key} at {ms} ms",
            );
            index = expected;
        }
    }

    #[test]
    fn a_directory_page_cannot_offer_a_sibling_or_escape() {
        assert!(child_of("src", "lib.rs", "src/lib.rs"));
        assert!(!child_of("src", "lib.rs", "other/lib.rs"));
        assert!(!child_of("src", "../secret", "src/../secret"));
        assert!(!child_of("src", "..", "src/.."));
        assert!(!child_of("", "secret", "/secret"));
    }

    #[test]
    fn source_windows_preserve_line_breaks_and_step_across_byte_limited_windows() {
        let page = source(
            Page::new("file"),
            "one\r\ntwo\rthree\n".into(),
            550,
            552,
            false,
            true,
        );
        assert_eq!(page.previous, Some(549));
        assert_eq!(page.next, Some(553));
        assert_eq!(
            page.rows
                .iter()
                .map(|r| (r.note.as_str(), r.text.as_str()))
                .collect::<Vec<_>>(),
            vec![("550", "one"), ("551", "two"), ("552", "three")]
        );
    }
}
