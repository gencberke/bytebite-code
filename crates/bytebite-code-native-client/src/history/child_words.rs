//! The words of a subagent's line: its title, and what it did last.
use bytebite_code_contracts::{Subagent, SubagentLoss, SubagentState as State};

/// Finds a short heading in the brief of a child with a one-word native name.
pub fn title(title: &str, brief: Option<&str>) -> String {
    let heading = || {
        let brief = brief?;
        if title.contains(char::is_whitespace) {
            return None;
        }
        let text = brief.trim_start();
        let mut chars = text.char_indices().peekable();
        let mut end = text.len();
        while let Some((at, ch)) = chars.next() {
            let closes = chars.peek().is_none_or(|(_, next)| next.is_whitespace());
            if ch == '\n' || (matches!(ch, '.' | '!' | '?') && closes) {
                end = at;
                break;
            }
        }
        let first = text[..end].trim();
        let hashes = first.trim_start_matches('#');
        let level = first.len() - hashes.len();
        let heading = if (1..=6).contains(&level) && hashes.starts_with(char::is_whitespace) {
            hashes.trim_start()
        } else {
            first
                .split_once(':')
                .filter(|(label, _)| {
                    matches!(
                        label.to_lowercase().as_str(),
                        "task" | "title" | "görev" | "başlık"
                    )
                })
                .map_or(first, |(_, rest)| rest.trim_start())
        };
        let words = heading.split_whitespace().count();
        let plain = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '\'' | '’' | '_' | '-');
        if heading.chars().count() > 52 || !(2..=6).contains(&words) || !heading.chars().all(plain)
        {
            return None;
        }
        let named = heading
            .split_whitespace()
            .next()
            .is_some_and(|word| word.to_lowercase() == title.to_lowercase());
        if named {
            return Some(heading.to_owned());
        }
        if heading == first {
            return None;
        }
        Some(if title == "Subagent" {
            heading.to_owned()
        } else {
            format!("{title} · {heading}")
        })
    };
    heading().unwrap_or_else(|| title.to_owned())
}

/// Markdown links, code marks and line breaks dropped, and cut after 240 characters.
pub fn plain_line(text: &str) -> String {
    let mut line = String::new();
    let mut count = 0;
    let mut space = false;
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if ch == '['
            && let Some(close) = rest.find("](")
            && let label = &rest[1..close]
            && !label.is_empty()
            && !label.contains([']', '\n'])
            && let Some(end) = rest[close..].find(')')
        {
            let whole = plain_line(label);
            if space && !line.is_empty() {
                line.push(' ');
            }
            space = false;
            count += whole.chars().count();
            line.push_str(&whole);
            rest = &rest[close + end + 1..];
            continue;
        }
        rest = &rest[ch.len_utf8()..];
        if ch.is_whitespace() {
            space = true;
        } else if ch != '`' {
            if space && !line.is_empty() {
                line.push(' ');
                count += 1;
            }
            space = false;
            if count >= 240 {
                line.push('…');
                break;
            }
            line.push(ch);
            count += 1;
        }
    }
    line
}

pub fn outcome(child: &Subagent) -> Option<&'static str> {
    match child.state {
        State::Stopped => Some("Stopped before finishing."),
        State::Unknown => child.lost_at.map(|lost| match lost {
            SubagentLoss::Restart => {
                "The app lost track of this subagent at a restart, before it reported an end."
            }
            SubagentLoss::Turn => "Its turn ended before this subagent reported an end.",
            SubagentLoss::Process => {
                "Its provider process ended before this subagent reported an end."
            }
        }),
        State::Ended if child.unreported.is_empty() => Some("Ended without a reported outcome."),
        _ => None,
    }
}

/// What a child did last, in one line.
pub fn preview(child: &Subagent) -> Option<String> {
    fn present(text: &Option<String>) -> Option<&str> {
        text.as_deref().filter(|text| !text.trim().is_empty())
    }
    let text = if child.state == State::Running {
        match present(&child.last_message) {
            Some(text) => plain_line(text),
            None => format!("Brief · {}", plain_line(present(&child.brief)?)),
        }
    } else {
        plain_line(
            present(&child.failure)
                .or_else(|| present(&child.result))
                .or_else(|| {
                    if child.state == State::Completed {
                        present(&child.last_message)
                    } else {
                        outcome(child)
                    }
                })?,
        )
    };
    Some(text)
}
