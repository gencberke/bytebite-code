//! Readable projections of captured fields. Clipboard actions always resolve
//! the original revision again, never the rendered or abbreviated text.
use std::borrow::Cow;

pub fn terminal(text: &str, command: bool) -> Cow<'_, str> {
    if !text.contains(['\x1b', '\x08', '\r']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' => match chars.next() {
                Some('[') => {
                    while let Some(&ch) = chars.peek() {
                        if !(' '..='~').contains(&ch) {
                            break;
                        }
                        chars.next();
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(op @ (']' | 'P' | 'X' | '^' | '_')) => {
                    while let Some(&ch) = chars.peek() {
                        if ch == '\n' {
                            break;
                        }
                        chars.next();
                        if (op == ']' && ch == '\x07')
                            || (ch == '\x1b' && chars.next_if_eq(&'\\').is_some())
                        {
                            break;
                        }
                    }
                }
                Some(ch) if !ch.is_ascii() || ch == '\n' => out.push(ch),
                _ => {}
            },
            '\x08' => {
                if !out.ends_with('\n') {
                    out.pop();
                }
            }
            _ => out.push(ch),
        }
    }
    if command && out.contains('\r') {
        let mut settled = String::with_capacity(out.len());
        for line in out.split_inclusive('\n') {
            let body = line.strip_suffix('\n').unwrap_or(line);
            let mut states = body.split('\r').filter(|s| !s.is_empty()).rev();
            if let Some(last) = states.next()
                && states.next().is_some()
            {
                settled.push_str(last);
                if body.ends_with('\r') {
                    settled.push('\r');
                }
                if line.ends_with('\n') {
                    settled.push('\n');
                }
            } else {
                settled.push_str(line);
            }
        }
        return Cow::Owned(settled);
    }
    Cow::Owned(out)
}

/// Add only whitespace. Serializing a parsed value would round numbers,
/// reorder fields and collapse duplicate keys.
pub fn readable_json(text: &str) -> Cow<'_, str> {
    let source = text.trim();
    if source.len() > 256 * 1024
        || !source.starts_with(['{', '['])
        || source.contains('\n')
        || serde_json::from_str::<serde::de::IgnoredAny>(source).is_err()
    {
        return Cow::Borrowed(text);
    }
    let mut depth = 0usize;
    let mut out = String::with_capacity(source.len());
    let mut quoted = false;
    let mut escaped = false;
    let mut previous = ' ';
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    for ch in source.chars() {
        if out.len() > 1024 * 1024 {
            return Cow::Borrowed(text);
        }
        if quoted {
            out.push(ch);
            if !escaped && ch == '"' {
                quoted = false;
            }
            escaped = !escaped && ch == '\\';
            continue;
        }
        if ch.is_ascii_whitespace() {
            continue;
        }
        match ch {
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                if !matches!(previous, '{' | '[') {
                    newline(&mut out, depth);
                }
            }
            _ if matches!(previous, '{' | '[' | ',') => newline(&mut out, depth),
            _ => {}
        }
        match ch {
            '{' | '[' => {
                depth += 1;
                if depth > 32 {
                    return Cow::Borrowed(text);
                }
            }
            '"' => quoted = true,
            _ => {}
        }
        out.push(ch);
        if ch == ':' {
            out.push(' ');
        }
        previous = ch;
    }
    Cow::Owned(out)
}

#[derive(Default, Debug, PartialEq)]
pub struct Summary {
    pub added: usize,
    pub removed: usize,
    pub rows: usize,
}

fn range(text: &str) -> Option<(u64, u64)> {
    let (start, count) = text.split_once(',').unwrap_or((text, "1"));
    Some((start.parse().ok()?, count.parse().ok()?))
}

fn hunk(line: &str) -> Option<((u64, u64), (u64, u64))> {
    let (old, new) = line.strip_prefix("@@ -")?.split_once(" +")?;
    Some((range(old)?, range(new.split_once(" @@")?.0)?))
}

/// Add and delete payloads are whole files. Updates are unified patches.
/// Respect hunk lengths so metadata never becomes a false line addition.
pub fn scan_diff(kind: &str, diff: &str, mut row: impl FnMut(char, u64, &str)) -> Summary {
    let mut totals = Summary::default();
    let mut old = (1u64, 0u64);
    let mut new = (1u64, 0u64);
    let mut gap = false;
    for line in diff.split_terminator('\n') {
        let (sign, text) = match kind {
            "add" => ('+', line),
            "delete" => ('-', line),
            _ => {
                if let Some(header) = hunk(line) {
                    (old, new) = header;
                    gap = totals.rows != 0;
                    continue;
                }
                match line.as_bytes().first() {
                    Some(b'+') if new.1 > 0 => ('+', &line[1..]),
                    Some(b'-') if old.1 > 0 => ('-', &line[1..]),
                    Some(b' ') if new.1 > 0 && old.1 > 0 => (' ', &line[1..]),
                    _ => continue,
                }
            }
        };
        if gap {
            row('…', 0, "");
            gap = false;
        }
        row(sign, if sign == '-' { old.0 } else { new.0 }, text);
        totals.rows += 1;
        if sign != '+' {
            old.0 = old.0.saturating_add(1);
            old.1 = old.1.saturating_sub(1);
        }
        if sign != '-' {
            new.0 = new.0.saturating_add(1);
            new.1 = new.1.saturating_sub(1);
        }
        totals.added += usize::from(sign == '+');
        totals.removed += usize::from(sign == '-');
    }
    totals
}

pub fn copy_diff(kind: &str, diff: &str) -> String {
    let mut text = String::new();
    scan_diff(kind, diff, |sign, _, line| {
        if !text.is_empty() {
            text.push('\n');
        }
        if sign == '…' {
            text.push_str("...");
        } else {
            text.push(sign);
            text.push_str(line);
        }
    });
    text
}

/// A page can start in the middle of a hunk. Only format a fully read diff.
pub fn copy_paged_diff(kind: &str, diff: &str) -> Result<String, String> {
    let text = copy_diff(kind, diff);
    if text.is_empty() {
        return Err("Line diff unavailable.".into());
    }
    if text.len() > super::BYTE_LIMIT {
        return Err("Diff exceeds the 16 MiB clipboard limit.".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_formatting_preserves_literals_and_duplicates() {
        assert_eq!(
            readable_json(r#"{"a":123456789012345678901234,"a":"x,y","empty":[]}"#),
            "{\n  \"a\": 123456789012345678901234,\n  \"a\": \"x,y\",\n  \"empty\": []\n}"
        );
        assert_eq!(readable_json("{oops}"), "{oops}");
    }
    #[test]
    fn command_progress_and_controls_only_affect_display() {
        assert_eq!(
            terminal("0%\r\x1b[31m90%\x1b[0m\r\n🦈\x08ok\x1b[", true),
            "90%\r\nok"
        );
        assert_eq!(terminal("a\rb", false), "a\rb");
    }
    #[test]
    fn a_paged_diff_is_copied_from_the_whole_hunk_or_not_at_all() {
        let line = "🦈".repeat(524_289);
        let diff = format!("@@ -1 +1 @@\n-old\n+{line}\n");
        assert_eq!(
            copy_paged_diff("update", &diff).unwrap(),
            format!("-old\n+{line}")
        );
        assert!(copy_paged_diff("update", "no hunk").is_err());
    }

    #[test]
    fn file_bodies_and_hunks_have_different_line_semantics() {
        let patch =
            "--- old\n+++ new\n@@ -4 +10 @@\n--- old\n+++ new\n+extra\n@@ -20,0 +21 @@\n+last\n";
        let mut lines = vec![];
        let totals = scan_diff("update", patch, |sign, line, _| lines.push((sign, line)));
        assert_eq!(lines, [('-', 4), ('+', 10), ('…', 0), ('+', 21)]);
        assert_eq!(
            totals,
            Summary {
                added: 2,
                removed: 1,
                rows: 3
            }
        );
        assert_eq!(copy_diff("update", patch), "--- old\n+++ new\n...\n+last");
        assert_eq!(copy_diff("add", "x\n\ny\n"), "+x\n+\n+y");
        assert_eq!(copy_diff("delete", "+header"), "-+header");
    }
}
