use super::*;

const WINDOW_BYTES: usize = 256 * 1024;
const SCAN_BYTES: u64 = 64 * 1024 * 1024;
const CONTEXT: u32 = 200;
const WINDOW_LINES: u32 = 401;

struct Line {
    number: u32,
    text: String,
    partial: bool,
}

struct Window {
    requested: u32,
    requested_end: u32,
    first: u32,
    last: u32,
    lines: VecDeque<Line>,
    bytes: usize,
    number: u32,
    current: String,
    partial: bool,
    cr: bool,
}

impl Window {
    fn push_text(&mut self, text: &str) {
        if self.partial {
            return;
        }
        let mut end = text.len().min(WINDOW_BYTES - self.current.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.current.push_str(&text[..end]);
        self.partial = end < text.len();
    }

    fn finish_line(&mut self) {
        let mut line = Line {
            number: self.number,
            text: std::mem::take(&mut self.current),
            partial: std::mem::take(&mut self.partial),
        };
        self.number += 1;
        // A truncated line has no source terminator. Keep it as the last
        // visible line, or discard its context before retaining newer lines.
        if self.lines.back().is_some_and(|previous| previous.partial) {
            if line.number <= self.requested_end
                && self.lines.back().unwrap().number < self.requested
            {
                self.lines.clear();
                self.bytes = 0;
            } else {
                self.last = line.number - 1;
                return;
            }
        }
        if line.number == self.requested {
            while self
                .lines
                .front()
                .is_some_and(|first| first.number < self.first)
            {
                self.bytes -= self.lines.pop_front().unwrap().text.len();
            }
        }
        if line.number <= self.requested_end {
            while self
                .lines
                .front()
                .is_some_and(|first| first.number < self.requested)
                && ((line.number <= self.requested && self.lines.len() > CONTEXT as usize)
                    || self.bytes + line.text.len() > WINDOW_BYTES)
            {
                self.bytes -= self.lines.pop_front().unwrap().text.len();
            }
        }
        if self.bytes + line.text.len() > WINDOW_BYTES {
            let mut end = WINDOW_BYTES - self.bytes;
            while !line.text.is_char_boundary(end) {
                end -= 1;
            }
            if end == 0 {
                self.last = line.number - 1;
                return;
            }
            if line.text.as_bytes()[end - 1] == b'\r' && line.text.as_bytes()[end] == b'\n' {
                end -= 1;
            }
            line.text.truncate(end);
            line.partial = true;
            self.last = line.number;
        }
        self.bytes += line.text.len();
        self.lines.push_back(line);
    }

    fn scan(&mut self, text: &str) {
        // Byte searches handle long lines without decoding every character
        // again after the buffer has already passed UTF-8 validation.
        if !self.cr && !text.as_bytes().contains(&b'\r') && !text.as_bytes().contains(&b'\n') {
            self.push_text(text);
            return;
        }
        for mut part in text.split_inclusive(['\r', '\n']) {
            if self.cr {
                if let Some(rest) = part.strip_prefix('\n') {
                    self.push_text("\n");
                    part = rest;
                }
                self.cr = false;
                self.finish_line();
                if self.number > self.last {
                    break;
                }
            }
            if part.is_empty() {
                continue;
            }
            self.push_text(part);
            if part.ends_with('\r') {
                self.cr = true;
            } else if part.ends_with('\n') {
                self.finish_line();
                if self.number > self.last {
                    break;
                }
            }
        }
    }

    fn into_content(mut self, eof: bool, beyond_scan_limit: bool, limit_reason: Limit) -> Content {
        if beyond_scan_limit {
            return Content::TextWindow {
                text: String::new(),
                start_line: 0,
                end_line: 0,
                eof: false,
                partial_line: false,
                clamped_line: None,
                beyond_scan_limit,
                limit_reason,
            };
        }
        let clamped_line = (eof && self.requested >= self.number).then(|| self.number - 1);
        let desired = clamped_line.unwrap_or(self.requested);
        while self
            .lines
            .front()
            .is_some_and(|line| line.number < desired.saturating_sub(CONTEXT))
        {
            self.lines.pop_front();
        }
        let start_line = self.lines.front().map_or(0, |line| line.number);
        let end_line = self.lines.back().map_or(0, |line| line.number);
        let partial_line = self.lines.iter().any(|line| line.partial);
        let text = self
            .lines
            .into_iter()
            .map(|line| line.text)
            .collect::<String>();
        Content::TextWindow {
            text,
            start_line,
            end_line,
            eof: eof && end_line + 1 == self.number && !partial_line,
            partial_line,
            clamped_line,
            beyond_scan_limit,
            limit_reason,
        }
    }
}

pub(super) fn read(
    reader: &mut impl Read,
    size: u64,
    bom: usize,
    request: &ReadWorkspaceFileRequest,
    limit: Limit,
    deadline: Instant,
) -> Result<Content, Content> {
    let requested = request.line.unwrap_or(1);
    let requested_end = request.end_line.unwrap_or(requested);
    let first = requested
        .saturating_sub(CONTEXT)
        .max(
            requested_end
                .min(requested.saturating_add(WINDOW_LINES - 1))
                .saturating_sub(WINDOW_LINES - 1),
        )
        .max(1);
    let last = if request.line.is_none() {
        WINDOW_LINES
    } else {
        requested
            .saturating_add(CONTEXT)
            .max(request.end_line.unwrap_or(requested))
            .min(first.saturating_add(WINDOW_LINES - 1))
    };
    let mut window = Window {
        requested,
        requested_end,
        first,
        last,
        lines: VecDeque::new(),
        bytes: 0,
        number: 1,
        current: String::new(),
        partial: false,
        cr: false,
    };
    let mut left = size.min(SCAN_BYTES - bom as u64);
    let can_reach_eof = size == left;
    let mut buffer = [0; BUFFER_BYTES + 3];
    let mut carry = 0;
    while left > 0 && window.number <= window.last {
        let to_read = left.min(BUFFER_BYTES as u64) as usize;
        let count = read_up_to(reader, &mut buffer[carry..carry + to_read], deadline)?;
        if count != to_read {
            return Err(Content::StaleCursor);
        }
        left -= count as u64;
        let bytes = &buffer[..carry + count];
        if bytes.contains(&0) {
            return Err(Content::Binary);
        }
        match std::str::from_utf8(bytes) {
            Ok(text) => {
                window.scan(text);
                carry = 0;
            }
            Err(error) if error.error_len().is_none() && (left > 0 || !can_reach_eof) => {
                let valid = error.valid_up_to();
                window.scan(decode(&bytes[..valid])?);
                carry = bytes.len() - valid;
                buffer.copy_within(valid..valid + carry, 0);
            }
            Err(_) => return Err(Content::UnsupportedEncoding),
        }
        // A giant line whose prefix is already retained only needs to be
        // traversed further when locating a later requested line.
        if window.partial && window.number >= requested && left > 0 {
            break;
        }
    }
    let mut eof = can_reach_eof && left == 0 && window.number <= window.last;
    if window.number <= window.last && (!window.current.is_empty() || eof) {
        window.partial |= !eof && !window.cr;
        if window.cr {
            window.finish_line();
            // A final CR ends this line. The empty line after it may be outside the window.
            eof &= window.number <= window.last;
        }
        if eof || !window.current.is_empty() {
            window.finish_line();
        }
    }
    let beyond = !can_reach_eof
        && left == 0
        && window
            .lines
            .back()
            .is_none_or(|line| line.number < requested);
    Ok(window.into_content(eof, beyond, limit))
}
