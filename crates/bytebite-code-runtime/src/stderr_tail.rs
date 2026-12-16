use bytebite_code_provider::protocol::MAX_FAILURE_DETAIL_BYTES;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    task::JoinHandle,
    time::timeout,
};

const TAIL_LIMIT: usize = 8 * 1024;
const DRAIN_DEADLINE: Duration = Duration::from_millis(250);

pub(super) struct StderrCapture {
    tail: Arc<Mutex<Tail>>,
    drain: JoinHandle<()>,
}

impl StderrCapture {
    /// Drain `socket`, the provider's stderr (a Unix socket on macOS, a pipe
    /// on Windows), into the bounded tail.
    pub(super) fn start<S: AsyncRead + Unpin + Send + 'static>(mut socket: S) -> Self {
        let tail = Arc::new(Mutex::new(Tail(VecDeque::with_capacity(TAIL_LIMIT))));
        let buffer = tail.clone();
        let drain = tokio::spawn(async move {
            let mut chunk = [0; 4096];
            while let Ok(size) = socket.read(&mut chunk).await {
                if size == 0 {
                    break;
                }
                buffer.lock().unwrap().append(&chunk[..size]);
            }
        });
        Self { tail, drain }
    }

    pub(super) fn latest(&self) -> Option<String> {
        self.tail
            .lock()
            .unwrap()
            .lines()
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .map(|line| bounded(line.trim()))
    }

    pub(super) async fn finish(mut self) -> Option<String> {
        // A child can retain stderr after the provider itself exits.
        let _ = timeout(DRAIN_DEADLINE, &mut self.drain).await;
        self.tail.lock().unwrap().excerpt()
    }
}

impl Drop for StderrCapture {
    fn drop(&mut self) {
        self.drain.abort();
    }
}

struct Tail(VecDeque<u8>);

impl Tail {
    fn append(&mut self, bytes: &[u8]) {
        let bytes = &bytes[bytes.len().saturating_sub(TAIL_LIMIT)..];
        self.0
            .drain(..(self.0.len() + bytes.len()).saturating_sub(TAIL_LIMIT));
        self.0.extend(bytes);
    }

    fn lines(&self) -> String {
        let bytes: Vec<_> = self
            .0
            .iter()
            .copied()
            .skip_while(|byte| byte & 0xc0 == 0x80)
            .collect();
        let text = String::from_utf8_lossy(&bytes);
        // A provider can print the agent endpoint credential it was given.
        bytebite_code_provider::redact_agent_credentials(&terminal_text(&text)).into_owned()
    }

    fn excerpt(&self) -> Option<String> {
        let text = self.lines();
        let mut lines = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .rev();
        let last = lines.next()?;
        let line = if actionable_error(last) {
            last
        } else {
            lines.find(|line| actionable_error(line)).unwrap_or(last)
        };
        Some(bounded(line))
    }
}

fn bounded(line: &str) -> String {
    let mut excerpt = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if excerpt.len() > MAX_FAILURE_DETAIL_BYTES {
        let end = excerpt.floor_char_boundary(MAX_FAILURE_DETAIL_BYTES - '…'.len_utf8());
        excerpt.truncate(end);
        excerpt.push('…');
    }
    excerpt
}

fn actionable_error(line: &str) -> bool {
    let Some((prefix, reason)) = line.split_once(':') else {
        return false;
    };
    let kind = prefix
        .split('[')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    !reason.trim().is_empty()
        && kind.bytes().all(|byte| byte.is_ascii_alphabetic())
        && (kind == "fatal" || kind.ends_with("error"))
}

pub(super) fn terminal_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' => match chars.next() {
                Some('[') => {
                    // CSI sequences include color and cursor controls.
                    for ch in chars.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']' | 'P' | '^' | '_') => {
                    // Terminal strings can carry labels or hyperlink metadata.
                    let mut escape = false;
                    for ch in chars.by_ref() {
                        if ch == '\x07' || ch == '\u{9c}' || (escape && ch == '\\') {
                            break;
                        }
                        escape = ch == '\x1b';
                    }
                }
                _ => {}
            },
            '\r' | '\n' | '\t' => output.push(ch),
            ch if !ch.is_control() => output.push(ch),
            _ => {}
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_bounded_suffix_and_prefers_the_last_error() {
        let mut tail = Tail(VecDeque::new());
        tail.append(b"Error: this text must be evicted\n");
        tail.append("é".repeat(TAIL_LIMIT).as_bytes());
        tail.append(b"\n\x1b[31mTypeError [ERR_TEST]: fix the folder\x1b[0m\n    at startup");
        assert_eq!(tail.0.len(), TAIL_LIMIT);
        assert_eq!(
            tail.excerpt().as_deref(),
            Some("TypeError [ERR_TEST]: fix the folder")
        );
    }

    #[test]
    fn an_agent_endpoint_credential_never_leaves_the_tail() {
        let token = format!("bbc_{}", "x".repeat(43));
        let mut tail = Tail(VecDeque::new());
        tail.append(format!("Error: sent Authorization: Bearer {token}\n").as_bytes());
        assert_eq!(
            tail.excerpt().as_deref(),
            Some("Error: sent Authorization: Bearer bbc_[redacted]")
        );
        tail.append(format!("note {token}").as_bytes());
        assert!(!tail.lines().contains(&token));
    }

    #[test]
    fn bounds_multibyte_excerpts_and_removes_terminal_links() {
        let mut tail = Tail(VecDeque::new());
        tail.append("é".repeat(TAIL_LIMIT).as_bytes());
        let excerpt = tail.excerpt().unwrap();
        assert!(excerpt.len() <= MAX_FAILURE_DETAIL_BYTES);
        assert!(!excerpt.contains('�'));
        assert!(excerpt.ends_with('…'));
        tail.append(b"\n \x1b]8;;https://example.invalid/\x1b\\help\x1b]8;;\x1b\\  here\t \n");
        assert_eq!(tail.excerpt().as_deref(), Some("help here"));
    }
}
