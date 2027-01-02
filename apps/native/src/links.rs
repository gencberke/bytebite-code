//! Splits an assistant reply into native workspace link blocks and Markdown.
//!
//! Only a top-level paragraph that is exactly one safe workspace link block is
//! lifted out of the Markdown. Returned paths are normalized workspace-relative
//! candidates; the engine still validates them before any read.

use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::{collections::HashSet, ops::Range};

/// One rendered piece of an assistant reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Markdown(String),
    Page { label: String, path: String },
    Audio { label: String, path: String },
    Image { label: String, path: String },
    File { label: String, path: String },
}

/// Split `text` into blocks. `workspace` is the Session's workspace root.
pub fn blocks(text: &str, workspace: &str) -> Vec<Block> {
    cards(text, workspace).unwrap_or_else(|| markdown_only(text))
}

/// The same, or None when all of `text` is one Markdown document.
pub fn cards(text: &str, workspace: &str) -> Option<Vec<Block>> {
    Workspace::new(workspace)
        .filter(|_| has_link_candidate(text))
        .and_then(|ws| split_cards(text, &ws))
}

fn split_cards(text: &str, ws: &Workspace) -> Option<Vec<Block>> {
    let options = Options::ENABLE_GFM | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES;
    let (mut depth, mut collecting) = (0usize, false);
    let (mut range, mut markdown_start) = (0..0, 0usize);
    let (mut tokens, mut labels, mut result) = (Vec::new(), Vec::new(), Vec::new());
    let mut parser = Parser::new_ext(text, options).into_offset_iter();
    let mut references = Vec::new();
    // A short reference may point to a long definition in many views.
    // Bound the extra Markdown copied and parsed across the entire reply.
    let mut budget = 64 * 1024;
    while let Some((event, span)) = parser.next() {
        match event {
            Event::Start(tag) => {
                // Keep the original parser's choice of definition, including
                // case folding, shortcuts and references inside tables.
                if let Tag::Link { id, .. } | Tag::Image { id, .. } = &tag
                    && !id.is_empty()
                    && !id.starts_with('^')
                    && let Some(definition) = parser.reference_definitions().get(id)
                {
                    references.push((span.start, definition.span.clone()));
                }
                let top = depth == 0 && matches!(&tag, Tag::Paragraph);
                depth += 1;
                if top {
                    collecting = true;
                    range = span;
                    tokens.clear();
                    labels.clear();
                } else if collecting {
                    if labels.is_empty() {
                        match &tag {
                            Tag::Strong | Tag::Emphasis => tokens.push(Tok::WrapStart),
                            Tag::Link { .. } | Tag::Image { .. } => {}
                            _ => tokens.push(Tok::Other),
                        }
                    }
                    match &tag {
                        Tag::Link { dest_url, .. } => labels.push(Label::new(false, dest_url)),
                        Tag::Image { dest_url, .. } => labels.push(Label::new(true, dest_url)),
                        _ => {}
                    }
                }
            }
            Event::End(end) => {
                depth = depth.saturating_sub(1);
                if !collecting {
                    continue;
                }
                match end {
                    TagEnd::Paragraph if depth == 0 => {
                        collecting = false;
                        if let Some(block) = classify_paragraph(&tokens, ws) {
                            push_markdown(
                                &mut result,
                                text,
                                markdown_start..range.start,
                                &mut references,
                                &mut budget,
                            )?;
                            result.push(block);
                            markdown_start = range.end;
                        }
                    }
                    TagEnd::Link | TagEnd::Image => {
                        if let Some(label) = labels.pop() {
                            if let Some(parent) = labels.last_mut() {
                                parent.text.push_str(&label.text);
                            } else {
                                tokens.push(label.into_token());
                            }
                        }
                    }
                    TagEnd::Strong | TagEnd::Emphasis if labels.is_empty() => {
                        tokens.push(Tok::WrapEnd);
                    }
                    _ => {}
                }
            }
            other if collecting => {
                if let Some(label) = labels.last_mut() {
                    label.push(&other);
                } else {
                    push_event(&mut tokens, other);
                }
            }
            _ => {}
        }
    }
    if result.is_empty() {
        return None;
    }
    push_markdown(
        &mut result,
        text,
        markdown_start..text.len(),
        &mut references,
        &mut budget,
    )?;
    Some(result)
}

struct Label {
    image: bool,
    target: String,
    text: String,
}

impl Label {
    fn new(image: bool, target: &str) -> Self {
        Self {
            image,
            target: target.to_owned(),
            text: String::new(),
        }
    }
    fn push(&mut self, event: &Event<'_>) {
        match event {
            Event::Text(t) => self.text.push_str(t),
            Event::Code(c) => self.text.push_str(c),
            Event::SoftBreak | Event::HardBreak => self.text.push('\n'),
            Event::InlineHtml(h) if is_br(h) => self.text.push('\n'),
            _ => {}
        }
    }
    fn into_token(self) -> Tok {
        if self.image {
            Tok::Image(self.target, self.text)
        } else {
            Tok::Link(self.target, self.text)
        }
    }
}

fn is_br(value: &str) -> bool {
    ["<br>", "<br/>", "<br />"]
        .iter()
        .any(|tag| value.trim().eq_ignore_ascii_case(tag))
}

fn push_event(tokens: &mut Vec<Tok>, event: Event<'_>) {
    match event {
        Event::Text(t) => tokens.push(Tok::Text(t.into_string())),
        Event::Code(c) => tokens.push(Tok::Code(c.into_string())),
        Event::SoftBreak => tokens.push(Tok::Text("\n".into())),
        Event::HardBreak => tokens.push(Tok::Break),
        Event::InlineHtml(h) if is_br(&h) => tokens.push(Tok::Break),
        Event::InlineHtml(_) | Event::Html(_) => tokens.push(Tok::Other),
        _ => {}
    }
}

fn has_link_candidate(text: &str) -> bool {
    let b = text.as_bytes();
    let mut angle = false;
    for (i, &c) in b.iter().enumerate() {
        if c == b']' && matches!(b.get(i + 1).copied(), Some(b'(' | b'[' | b':')) {
            return true;
        }
        if c == b'<' {
            angle = true;
        } else if c == b'>' && angle {
            return true;
        }
    }
    false
}

fn markdown_only(text: &str) -> Vec<Block> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![Block::Markdown(text.to_owned())]
    }
}

fn push_markdown(
    out: &mut Vec<Block>,
    text: &str,
    range: Range<usize>,
    references: &mut Vec<(usize, Range<usize>)>,
    budget: &mut usize,
) -> Option<()> {
    // A card splits one document into independent Markdown views. Prepend
    // only definitions used in this piece and defined outside it. Appending
    // would let a trailing open code fence swallow them.
    let mut markdown = String::new();
    let mut seen = HashSet::new();
    for (at, definition) in references.drain(..) {
        if !range.contains(&at)
            || range.contains(&definition.start)
            || !seen.insert(definition.start)
        {
            continue;
        }
        let raw = text.get(definition)?;
        *budget = budget.checked_sub(raw.len() + 2)?;
        // A multiline definition lifted out of a quote may expose its
        // container markers as text. Keep one document if it is not inert.
        if raw.contains(['\r', '\n']) && Parser::new(raw).next().is_some() {
            return None;
        }
        markdown.push_str(raw);
        markdown.push_str("\n\n");
    }
    let chunk = &text[range];
    let blank = |s: &str| {
        s.trim_end_matches('\r')
            .bytes()
            .all(|b| b == b' ' || b == b'\t')
    };
    let (mut lines, mut pos) = (Vec::new(), 0usize);
    for line in chunk.split_inclusive('\n') {
        let end = pos + line.len();
        lines.push((pos, end - usize::from(line.ends_with('\n'))));
        pos = end;
    }
    let Some(first) = lines.iter().position(|&(s, e)| !blank(&chunk[s..e])) else {
        return Some(());
    };
    let last = lines
        .iter()
        .rposition(|&(s, e)| !blank(&chunk[s..e]))
        .unwrap();
    let mut end = lines[last].1;
    if end > lines[last].0 && chunk.as_bytes()[end - 1] == b'\r' {
        end -= 1;
    }
    markdown.push_str(&chunk[lines[first].0..end]);
    out.push(Block::Markdown(markdown));
    Some(())
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Text(String),
    Break,
    Code(String),
    Link(String, String),
    Image(String, String),
    WrapStart,
    WrapEnd,
    Other,
}

fn wrap_end(tokens: &[Tok]) -> Option<usize> {
    let mut depth = 0usize;
    for (i, token) in tokens.iter().enumerate() {
        match token {
            Tok::WrapStart => depth += 1,
            Tok::WrapEnd if depth == 0 => return Some(i),
            Tok::WrapEnd => depth -= 1,
            _ => {}
        }
    }
    None
}

fn lone_link(tokens: &[Tok]) -> Option<(String, String)> {
    let (mut found, mut i) = (None, 0usize);
    while i < tokens.len() {
        match &tokens[i] {
            Tok::Text(s) if s.trim().is_empty() => {}
            Tok::Link(h, l) if found.is_none() => found = Some((h.clone(), l.clone())),
            Tok::WrapStart => {
                let end = wrap_end(&tokens[i + 1..])?;
                let link = lone_link(&tokens[i + 1..i + 1 + end])?;
                if found.is_some() {
                    return None;
                }
                found = Some(link);
                i += end + 1;
            }
            _ => return None,
        }
        i += 1;
    }
    found
}

fn lone_image(tokens: &[Tok]) -> Option<(String, String)> {
    let mut found = None;
    for token in tokens {
        match token {
            Tok::Text(s) if s.trim().is_empty() => {}
            Tok::Image(src, alt) if found.is_none() => found = Some((src.clone(), alt.clone())),
            _ => return None,
        }
    }
    found
}

fn linked_recording(tokens: &[Tok]) -> Option<(String, String)> {
    let (mut recording, mut label, mut paths) = (None, String::new(), Vec::new());
    let mut i = 0usize;
    while i < tokens.len() {
        match &tokens[i] {
            Tok::Text(s) if s.chars().any(|c| c.is_alphanumeric()) => return None,
            Tok::Text(_) | Tok::Break => {}
            Tok::Code(code) => paths.push(code.as_str()),
            Tok::Link(href, l) => {
                if recording.is_some() {
                    return None;
                }
                recording = Some(recording_target(href)?);
                label = l.clone();
            }
            Tok::WrapStart => {
                let end = wrap_end(&tokens[i + 1..])?;
                let (href, l) = lone_link(&tokens[i + 1..i + 1 + end])?;
                if recording.is_some() {
                    return None;
                }
                recording = Some(recording_target(&href)?);
                label = l;
                i += end + 1;
            }
            _ => return None,
        }
        i += 1;
    }
    let path = recording?;
    if paths.is_empty() {
        return Some((label, path));
    }
    let name = file_name_of(&path);
    let drive = windows_drive_path(&path).then(|| path.replace('\\', "/"));
    for code in paths {
        if code != name
            && code != path
            && !drive
                .as_deref()
                .is_some_and(|d| code.replace('\\', "/") == d)
        {
            return None;
        }
    }
    Some((label, path))
}

fn recording_target(href: &str) -> Option<String> {
    parse_file_path(href).filter(|p| has_extension(p, &["mp3", "wav", "m4a"]))
}

fn classify_paragraph(tokens: &[Tok], ws: &Workspace) -> Option<Block> {
    let link = lone_link(tokens);
    if let Some((href, label)) = &link
        && let Some(path) = parse_file_path(href)
        && has_extension(&path, &["html", "htm"])
    {
        let label = label_or(label, &path);
        return Some(Block::Page {
            label,
            path: ws.relative(&path)?,
        });
    }
    if let Some((label, path)) = linked_recording(tokens)
        && let Some(path) = ws.relative(&path)
    {
        let name = file_name_of(&path);
        let label = if name.is_empty() {
            label_or(&label, &path)
        } else {
            name
        };
        return Some(Block::Audio { label, path });
    }
    if let Some((src, alt)) = lone_image(tokens)
        && let Some(path) = image_path(&src).and_then(|p| ws.relative(&p))
    {
        let alt = alt.trim();
        let label = if alt.is_empty() {
            let name = file_name_of(&path);
            if name.is_empty() {
                "Image".into()
            } else {
                name
            }
        } else {
            alt.to_owned()
        };
        return Some(Block::Image { label, path });
    }
    if let Some((href, label)) = link
        && let Some(path) = parse_file_path(&href)
        && !has_extension(&path, &["html", "htm"])
    {
        let label = label_or(&label, &path);
        return Some(Block::File {
            label,
            path: ws.relative(&path)?,
        });
    }
    None
}

fn label_or(label: &str, path: &str) -> String {
    let label = label.trim();
    if !label.is_empty() {
        return label.to_owned();
    }
    let name = file_name_of(path);
    if name.is_empty() {
        path.to_owned()
    } else {
        name
    }
}

fn has_extension(path: &str, exts: &[&str]) -> bool {
    path.rsplit_once('.').is_some_and(|(_, e)| {
        !e.is_empty()
            && e.bytes().all(|b| b.is_ascii_alphanumeric())
            && exts.iter().any(|x| e.eq_ignore_ascii_case(x))
    })
}

/// A clicked Markdown destination. Positions are one-based. Ranges are
/// retained for labeling, and navigation starts at the first line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileReference {
    pub path: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub end_line: Option<u32>,
}

impl FileReference {
    pub fn at_path(path: String) -> Self {
        Self {
            path,
            line: None,
            column: None,
            end_line: None,
        }
    }
}

fn position(value: &str) -> Option<u32> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|n| *n > 0)
}

/// Adapter paths are literal filesystem names, even when they look like links.
pub fn tool_reference(path: &str, workspace: &str) -> Option<FileReference> {
    Workspace::new(workspace)?
        .relative(path)
        .map(FileReference::at_path)
}

/// Split literal position syntax before decoding. An encoded colon or hash
/// is part of the filename, even if digits follow it.
pub fn reference(href: &str, workspace: &str) -> Option<FileReference> {
    let (raw, line, column, end_line) = if anchor_conflict(href) {
        let (path, range) = href.rsplit_once("#L")?;
        let (start, end) = match range.split_once('-') {
            Some((a, b)) => (a, Some(position(b.strip_prefix('L').unwrap_or(b))?)),
            None => (range, None),
        };
        let line = position(start)?;
        if end.is_some_and(|n| n < line) {
            return None;
        }
        (path, Some(line), None, end)
    } else if has_line_suffix(href) {
        let (base, last) = href.rsplit_once(':')?;
        let n = position(last)?;
        let (path, line, column) = if has_line_suffix(base) {
            let (path, line) = base.rsplit_once(':')?;
            (path, position(line)?, Some(n))
        } else {
            (base, n, None)
        };
        if has_url_scheme(href)
            && !windows_drive_href(href)
            && !path.contains('.')
            && !path.contains('/')
        {
            return None;
        }
        (path, Some(line), column, None)
    } else {
        (href, None, None, None)
    };
    let path = Workspace::new(workspace)?.relative(&parse_file_path(raw)?)?;
    Some(FileReference {
        path,
        line,
        column,
        end_line,
    })
}

fn parse_file_path(destination: &str) -> Option<String> {
    let href = strip_file_url_prefix(destination);
    if href.is_empty()
        || href.trim_start().starts_with('#')
        || non_local(href)
        || anchor_conflict(href)
        || has_line_suffix(href)
        || (has_url_scheme(href) && !windows_drive_href(href))
    {
        return None;
    }
    let path = percent_decode(href)?;
    if path.is_empty()
        || non_local(&path)
        || path.contains('\0')
        || (windows_drive_href(href) && !windows_drive_path(&path))
    {
        return None;
    }
    Some(path)
}

fn anchor_conflict(href: &str) -> bool {
    let b = href.as_bytes();
    (0..b.len().saturating_sub(1)).any(|i| {
        &b[i..i + 2] == b"#L" && {
            let mut j = i + 2;
            if j == b.len() {
                true
            } else {
                if matches!(b[j], b'+' | b'-') {
                    j += 1;
                }
                b.get(j).is_some_and(|c| c.is_ascii_digit())
            }
        }
    })
}

fn has_line_suffix(href: &str) -> bool {
    let digits = href
        .bytes()
        .rev()
        .take_while(|b| b.is_ascii_digit())
        .count();
    digits > 0 && href.as_bytes()[..href.len() - digits].ends_with(b":")
}

fn strip_file_url_prefix(d: &str) -> &str {
    let b = d.as_bytes();
    if b.len() < 7 || !b[..7].eq_ignore_ascii_case(b"file://") {
        return d;
    }
    let after = &d[7..];
    if let Some(rest) = after.strip_prefix('/') {
        if windows_drive_path(rest) || windows_drive_href(rest) {
            return rest;
        }
        return after;
    }
    d
}

fn windows_drive_path(v: &str) -> bool {
    let b = v.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && is_slash(b[2])
}

fn windows_drive_href(v: &str) -> bool {
    if windows_drive_path(v) {
        return true;
    }
    let b = v.as_bytes();
    b.len() >= 5
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && b[2] == b'%'
        && is_slash_encoded(&b[3..5])
}

fn is_slash(c: u8) -> bool {
    matches!(c, b'/' | b'\\')
}

fn is_slash_encoded(pair: &[u8]) -> bool {
    pair.eq_ignore_ascii_case(b"5c") || pair.eq_ignore_ascii_case(b"2f")
}

fn has_url_scheme(v: &str) -> bool {
    let b = v.as_bytes();
    if !b.first().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for &c in &b[1..] {
        if c == b':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.')) {
            return false;
        }
    }
    false
}

fn non_local(v: &str) -> bool {
    let b = v.trim_start().as_bytes();
    (b.len() >= 2 && is_slash(b[0]) && is_slash(b[1])) || v.contains("://")
}

fn percent_decode(s: &str) -> Option<String> {
    if s.match_indices('%').any(|(i, _)| {
        !s.as_bytes()
            .get(i + 1..i + 3)
            .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
    }) {
        return None;
    }
    percent_decode_str(s)
        .decode_utf8()
        .ok()
        .map(|t| t.into_owned())
}

fn image_path(src: &str) -> Option<String> {
    let local = |v: &str| {
        let t = v.trim_start().as_bytes();
        !(has_url_scheme(v.trim_start()) && !windows_drive_href(v))
            && !(t.len() >= 2 && is_slash(t[0]) && is_slash(t[1]))
    };
    if !local(src) || src.trim_start().starts_with('#') {
        return None;
    }
    let path = percent_decode(src)?;
    (!path.is_empty() && local(&path) && !path.contains('\0') && !path.contains("://"))
        .then_some(path)
}

fn file_name_of(path: &str) -> String {
    let b = path.as_bytes();
    let mut root = 0usize;
    if windows_drive_path(path) {
        root = 3;
    } else if b.starts_with(b"\\\\") {
        let mut i = 2;
        while i < b.len() && !is_slash(b[i]) {
            i += 1;
        }
        if i < b.len() {
            i += 1;
            let start = i;
            while i < b.len() && !is_slash(b[i]) {
                i += 1;
            }
            if i == start {
                i -= 1;
            }
        }
        root = i;
    }
    let windows = root > 0 || path.starts_with("\\\\");
    path[root..]
        .split(|c| c == '/' || (windows && c == '\\'))
        .rfind(|p| !p.is_empty())
        .unwrap_or("")
        .to_owned()
}

struct Workspace {
    windows: bool,
    drive: Option<u8>,
    root: Vec<String>,
}

impl Workspace {
    fn new(raw: &str) -> Option<Self> {
        if raw.is_empty() || raw.chars().any(|c| c == '\0' || c.is_control()) {
            return None;
        }
        let unc = raw.starts_with("\\\\") || raw.starts_with("//");
        let (windows, drive, rest) = if windows_drive_path(raw) {
            (
                true,
                Some(raw.as_bytes()[0].to_ascii_lowercase()),
                &raw[2..],
            )
        } else if unc {
            (true, None, raw)
        } else if raw.starts_with('/') {
            (false, None, raw)
        } else {
            return None;
        };
        let root = normalize_root(rest, windows)?;
        if unc && root.len() < 2 {
            return None;
        }
        Some(Self {
            windows,
            drive,
            root,
        })
    }

    fn relative(&self, path: &str) -> Option<String> {
        if path.is_empty() || non_local(path) || path.chars().any(|c| c == '\0' || c.is_control()) {
            return None;
        }
        let finish = |parts: &[&str]| -> Option<String> {
            if parts.len() < self.root.len() {
                return None;
            }
            for (i, root) in self.root.iter().enumerate() {
                let ok = if self.windows {
                    parts[i].eq_ignore_ascii_case(root.as_str())
                } else {
                    parts[i] == root.as_str()
                };
                if !ok {
                    return None;
                }
            }
            normalize(&parts[self.root.len()..])
        };
        if windows_drive_path(path) {
            if !self.windows || self.drive != Some(path.as_bytes()[0].to_ascii_lowercase()) {
                return None;
            }
            return finish(&split_parts(&path[2..]));
        }
        if self.windows && matches!(path.as_bytes().first().copied(), Some(b'/' | b'\\')) {
            return None;
        }
        if path.starts_with('/') {
            return if self.windows {
                None
            } else {
                finish(&split_parts(path))
            };
        }
        if has_url_scheme(path) {
            return None;
        }
        let mut parts: Vec<&str> = self.root.iter().map(String::as_str).collect();
        parts.extend(split_parts(path));
        finish(&parts)
    }
}

fn split_parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect()
}

fn normalize_root(path: &str, windows: bool) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for part in path
        .split(|c| c == '/' || (windows && c == '\\'))
        .filter(|p| !p.is_empty() && *p != ".")
    {
        if part == ".." {
            out.pop()?;
        } else {
            out.push(part.to_owned());
        }
    }
    Some(out)
}

fn normalize(parts: &[&str]) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for &part in parts {
        match part {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            other if other.eq_ignore_ascii_case(".git") => return None,
            other => out.push(other),
        }
    }
    (!out.is_empty()).then(|| out.join("/"))
}

/// What a reader calls a file of this name, and its mark. "File" has no
/// viewer of its own.
pub fn file_kind(name: &str) -> (&'static str, &'static str) {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    let kind = match ext.to_ascii_lowercase().as_str() {
        "pdf" => "PDF",
        "docx" => "Word",
        "pptx" => return ("PowerPoint", "bar-chart"),
        "xlsx" => "Excel",
        "csv" | "tsv" => "Table",
        "png" | "apng" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "Image",
        "mp4" | "mov" | "m4v" | "webm" | "ogv" => "Video",
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "aac" => "Audio",
        _ => "File",
    };
    (kind, file_glyph(name))
}

/// The mark of a file by its name, as the beta draws it.
pub fn file_glyph(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or_default();
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "apng" => "image-square",
        "mp4" | "mov" | "m4v" | "webm" | "ogv" => "play-sm",
        "wav" | "mp3" | "m4a" | "ogg" | "opus" | "flac" | "aac" => "sound-on",
        "xlsx" | "csv" | "tsv" => "grid",
        "zip" | "jar" | "epub" => "archive",
        "js" | "jsx" | "ts" | "tsx" | "py" | "rs" | "go" | "json" | "css" | "html" | "java"
        | "cpp" | "sh" => "code-square-slash",
        _ => "file-document",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_paths_keep_literal_escapes_and_anchors_inside_the_workspace() {
        for path in ["src/100%25.rs", "src/file#L12", "src/file:42"] {
            assert_eq!(
                tool_reference(path, "/repo"),
                Some(FileReference::at_path(path.into()))
            );
        }
        assert!(tool_reference("../outside", "/repo").is_none());
        assert!(tool_reference(r"D:\outside", r"C:\repo").is_none());
    }

    fn markdown(text: &str) -> Block {
        Block::Markdown(text.to_owned())
    }

    #[test]
    fn cards_preserve_references_across_independent_markdown_views() {
        // Exercise the public splitter and the destinations each independent
        // Markdown document can resolve, without depending on its spelling.
        let options = Options::ENABLE_TABLES;
        for card in [
            "[clip](clip.wav)",
            "[report](report.html)",
            "![plot](plot.png)",
            "[file](notes.md)",
        ] {
            let text = format!(
                "[early]: https://example.org/early\n\nRead [guide][G] and [g].\n\n{card}\n\n| Link |\n| --- |\n| [early][] |\n\n[g]: https://example.org/guide \"Guide\""
            );
            let parts = blocks(&text, "/work");
            assert_eq!(parts.len(), 3, "{card}");
            assert!(
                matches!(
                    (&parts[1], card),
                    (Block::Audio { .. }, "[clip](clip.wav)")
                        | (Block::Page { .. }, "[report](report.html)")
                        | (Block::Image { .. }, "![plot](plot.png)")
                        | (Block::File { .. }, "[file](notes.md)")
                ),
                "{card}"
            );
            let mut urls = Vec::new();
            for block in &parts {
                if let Block::Markdown(chunk) = block {
                    for event in Parser::new_ext(chunk, options) {
                        if let Event::Start(Tag::Link { dest_url, .. }) = event {
                            urls.push(dest_url.into_string());
                        }
                    }
                }
            }
            assert_eq!(
                urls,
                [
                    "https://example.org/guide",
                    "https://example.org/guide",
                    "https://example.org/early"
                ],
                "{card}"
            );
        }
    }

    #[test]
    fn repeated_cross_card_definitions_cannot_multiply_the_document_without_bound() {
        let text = format!(
            "{}[g]: https://example.org/{}",
            "Read [g].\n\n[clip](clip.wav)\n\n".repeat(10),
            "x".repeat(8192)
        );
        assert_eq!(blocks(&text, "/work"), [markdown(&text)]);
    }

    #[test]
    fn standalone_page_audio_image_and_file_blocks() {
        let text = "Before\n\n\
[**Layouts**](out/my%20page.html)\n\n\
[Recording](out/a.mp3)\n\n\
![App chart](assets/chart%20one.png)\n\n\
[Details](docs/details.md)\n\n\
After";
        assert_eq!(
            blocks(text, "/work"),
            vec![
                markdown("Before"),
                Block::Page {
                    label: "Layouts".into(),
                    path: "out/my page.html".into(),
                },
                Block::Audio {
                    label: "a.mp3".into(),
                    path: "out/a.mp3".into(),
                },
                Block::Image {
                    label: "App chart".into(),
                    path: "assets/chart one.png".into(),
                },
                Block::File {
                    label: "Details".into(),
                    path: "docs/details.md".into(),
                },
                markdown("After"),
            ]
        );
    }

    #[test]
    fn workspace_links_keep_positions_without_decoding_control_syntax() {
        let r = reference("file:///C:/work/%C4%B1%C5%9F%20a.rs:12:7", r"C:\work").unwrap();
        assert_eq!(
            (r.path.as_str(), r.line, r.column),
            ("ış a.rs", Some(12), Some(7))
        );
        let r = reference("/tmp/c/a%23L3.md#L23-L45", "/tmp/c").unwrap();
        assert_eq!(
            (r.path.as_str(), r.line, r.end_line),
            ("a#L3.md", Some(23), Some(45))
        );
        assert_eq!(reference("a.rs:8", "/tmp/c").unwrap().line, Some(8));
        for raw in [
            "../x",
            "%2e%2e/x",
            "/tmp/c2/x:5",
            "x:0",
            "a.rs#L-3",
            "a.rs#L10-9",
            "a.rs:1:4294967296",
            "foo%ZZ",
            "file://other/tmp/c/x",
            "data:20",
            "https://host/foo:1",
            "file:///%00",
            "a.rs#L2:5",
            "work/.git/config",
        ] {
            assert!(reference(raw, "/tmp/c").is_none(), "{raw}");
        }
    }

    #[test]
    fn inline_and_external_links_stay_markdown() {
        let text = "See [Details](docs/details.md) and [Docs](https://example.org/a.html).";
        assert_eq!(blocks(text, "/work"), vec![markdown(text)]);
        let external = "[Docs](https://example.org/a.html)";
        assert_eq!(blocks(external, "/work"), vec![markdown(external)]);
        let file_sentence = "Read [Details](docs/details.md) now.";
        assert_eq!(
            blocks(file_sentence, "/work"),
            vec![markdown(file_sentence)]
        );
        let positioned = "[Details](docs/details.md#L3)";
        assert_eq!(blocks(positioned, "/work"), vec![markdown(positioned)]);
    }

    #[test]
    fn ordinary_file_links_and_blank_lines_follow_the_desktop_markdown_parser() {
        assert_eq!(
            blocks("[Layouts](out/page.md)", "/work"),
            vec![Block::File {
                label: "Layouts".into(),
                path: "out/page.md".into()
            }]
        );
        // CommonMark ends a type-6 HTML block on a blank line. In a script
        // block the same text is raw HTML and never mounts a page.
        assert_eq!(
            blocks("<div>\n\n[Page](a.html)\n\n</div>", "/work"),
            vec![
                markdown("<div>"),
                Block::Page {
                    label: "Page".into(),
                    path: "a.html".into()
                },
                markdown("</div>"),
            ]
        );
    }

    #[test]
    fn beta_page_rules_keep_invalid_pages_in_markdown() {
        for text in [
            "See [Layouts](out/page.html)",
            "[Layouts](out/page.html:4)",
            "[Layouts](https://example.org/page.html)",
            "[Layouts](file://host/out/page.html)",
            "[Layouts](/outside/page.html)",
            "[Layouts](../outside/page.html)",
        ] {
            assert_eq!(blocks(text, "/work"), vec![markdown(text)], "{text}");
        }
        assert_eq!(
            blocks("[Page](file:///work/out/my%20page.htm)", "/work"),
            vec![Block::Page {
                label: "Page".into(),
                path: "out/my page.htm".into(),
            }]
        );
        assert_eq!(
            blocks("[Layouts](<out/my page.html>)", "/work"),
            vec![Block::Page {
                label: "Layouts".into(),
                path: "out/my page.html".into(),
            }]
        );
        assert_eq!(
            blocks("[Layouts][page]\n\n[page]: out/page.html", "/work"),
            vec![
                Block::Page {
                    label: "Layouts".into(),
                    path: "out/page.html".into(),
                },
                markdown("[page]: out/page.html"),
            ]
        );
    }

    #[test]
    fn beta_audio_rules_match_symbols_paths_and_workspace() {
        let workspace = r"C:\work";
        let link = "[a.mp3](file:///C:/work/a.mp3)";
        for text in [
            "🎧 [a.mp3](file:///C:/work/a.mp3)".to_owned(),
            "▶️ **[a.mp3](file:///C:/work/a.mp3)** →".to_owned(),
            format!("🎧 {link}\n`C:\\work\\a.mp3`"),
            format!("{link} `a.mp3`"),
            "[](file:///C:/work/a.mp3) `C:/work/a.mp3`".to_owned(),
        ] {
            let blocks = blocks(&text, workspace);
            assert_eq!(
                blocks,
                vec![Block::Audio {
                    label: "a.mp3".into(),
                    path: "a.mp3".into(),
                }],
                "{text}"
            );
        }
        for text in [
            "🎧 Take 2 [a.mp3](file:///C:/work/a.mp3)".to_owned(),
            format!("{link} `ffplay a.mp3 -loop`"),
            format!("{link} `D:\\other\\a.mp3`"),
            format!("{link} {link}"),
            format!("{link} [b](b.md)"),
            format!("- 🎧 {link}"),
            format!("{link} **x**"),
        ] {
            let result = blocks(&text, workspace);
            assert!(
                !result
                    .iter()
                    .any(|block| matches!(block, Block::Audio { .. })),
                "{text}: {result:?}"
            );
        }
        assert_eq!(
            blocks("[a](out/a.mp3)", "/work"),
            vec![Block::Audio {
                label: "a.mp3".into(),
                path: "out/a.mp3".into(),
            }]
        );
        assert_eq!(
            blocks("[a](a.flac)", "/work"),
            vec![Block::File {
                label: "a".into(),
                path: "a.flac".into(),
            }]
        );
    }

    #[test]
    fn images_follow_workspace_image_path_rules() {
        assert_eq!(
            blocks("![Alt](assets/a%20b.png \"Title\")", "/work"),
            vec![Block::Image {
                label: "Alt".into(),
                path: "assets/a b.png".into(),
            }]
        );
        assert_eq!(
            blocks("![](assets/a.png)", "/work"),
            vec![Block::Image {
                label: "a.png".into(),
                path: "assets/a.png".into(),
            }]
        );
        for text in [
            "![Remote](https://example.invalid/e.png)",
            "![Data](data:image/png;base64,AAAA)",
            "![File](file:///work/a.png)",
            "![Outside](/outside/a.png)",
            "See ![Alt](assets/a.png)",
            "![Alt](assets/a.png) and text",
        ] {
            assert_eq!(blocks(text, "/work"), vec![markdown(text)], "{text}");
        }
    }

    #[test]
    fn workspace_checks_are_lexical_and_platform_aware() {
        assert_eq!(
            blocks("[P](a.html)", "relative"),
            vec![markdown("[P](a.html)")]
        );
        assert_eq!(blocks("[P](a.html)", ""), vec![markdown("[P](a.html)")]);
        assert_eq!(
            blocks("[P](a.html)", "/"),
            vec![Block::Page {
                label: "P".into(),
                path: "a.html".into(),
            }]
        );
        for text in [
            "[P](../../etc/passwd.html)",
            "[P](a/../../outside.html)",
            "[P](.git/config.html)",
            "[P](sub/.git/a.html)",
            "[P](C:/work/a.html)",
        ] {
            assert_eq!(blocks(text, "/work"), vec![markdown(text)], "{text}");
        }
        assert_eq!(
            blocks("[P](/work/sub/../a.html)", "/work"),
            vec![Block::Page {
                label: "P".into(),
                path: "a.html".into(),
            }]
        );
        assert_eq!(
            blocks("[P](C:/work/out/a.html)", r"C:\work"),
            vec![Block::Page {
                label: "P".into(),
                path: "out/a.html".into(),
            }]
        );
        assert_eq!(
            blocks("[P](C:\\work\\out\\a.html)", r"C:\work"),
            vec![Block::Page {
                label: "P".into(),
                path: "out/a.html".into(),
            }]
        );
        assert_eq!(
            blocks("![A](C:/work/a%20b.png)", r"C:\work"),
            vec![Block::Image {
                label: "A".into(),
                path: "a b.png".into(),
            }]
        );
        assert_eq!(
            blocks("[P](C:/other/a.html)", r"C:\work"),
            vec![markdown("[P](C:/other/a.html)")]
        );
        assert_eq!(
            blocks("[P](file:///C:/work/out/a.html)", r"C:\work"),
            vec![Block::Page {
                label: "P".into(),
                path: "out/a.html".into(),
            }]
        );
        assert_eq!(
            blocks("[P](C:%5Cwork%5Ca.html)", r"C:\work"),
            vec![Block::Page {
                label: "P".into(),
                path: "a.html".into(),
            }]
        );
    }

    #[test]
    fn fences_escapes_and_non_paragraphs_stay_markdown() {
        for text in [
            "```md\n[Page](a.html)\n```\n\nAfter",
            "~~~\n[l](a.mp3)\n~~~",
            "    [Page](a.html)",
            "`[Page](a.html)`",
            r"\[Page\](a.html)",
            r"\![Alt](a.png)",
            "> [Page](a.html)",
            "- [Page](a.html)",
            "[Page](a.html)\n---",
            "<script>\n\n[Page](a.html)\n\n</script>",
        ] {
            assert_eq!(blocks(text, "/work"), vec![markdown(text)], "{text}");
        }
    }

    #[test]
    fn markdown_escapes_in_destinations_and_labels_are_decoded() {
        assert_eq!(
            blocks(r"[A \[1\]](out/a\(1\).html)", "/work"),
            vec![Block::Page {
                label: "A [1]".into(),
                path: "out/a(1).html".into(),
            }]
        );
        assert_eq!(
            blocks("[Page](out/a.html)\n# Next", "/work"),
            vec![
                Block::Page {
                    label: "Page".into(),
                    path: "out/a.html".into(),
                },
                markdown("# Next"),
            ]
        );
    }

    #[test]
    fn special_block_inside_fence_is_not_converted_and_real_block_after_it_is() {
        let text = "```\n[Page](bad.html)\n```\n\n[Page](good.html)";
        assert_eq!(
            blocks(text, "/work"),
            vec![
                markdown("```\n[Page](bad.html)\n```"),
                Block::Page {
                    label: "Page".into(),
                    path: "good.html".into(),
                },
            ]
        );
    }
}
