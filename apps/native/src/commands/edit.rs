//! Byte offsets at the native editor boundary. Preserve the beta's reserved
//! trailing Session references even when the caret is at the visible end.
use super::{Choice, CommandsEvent, Target};
use bytebite_code_contracts::{ProviderCommandKind, SkillSelection};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub start: usize,
    pub end: usize,
    pub files: bool,
    pub query: String,
}

impl Token {
    pub fn at(text: &str, cursor: usize) -> Option<Self> {
        let before = text.get(..cursor)?;
        let word = before.rsplit(char::is_whitespace).next()?;
        let (files, query) = if let Some(query) = word.strip_prefix('@') {
            (true, query)
        } else {
            let query = word.strip_prefix('/')?;
            if query.contains('/') {
                return None;
            }
            (false, query)
        };
        Some(Self {
            start: cursor - word.len(),
            end: cursor,
            files,
            query: query.into(),
        })
    }

    pub fn extends(&self, dismissed: &Self) -> bool {
        self.start == dismissed.start
            && self.files == dismissed.files
            && self.query.starts_with(&dismissed.query)
    }

    pub fn replace(&self, text: &str, choice: &Choice, target: &Target) -> Option<CommandsEvent> {
        let (body, ids) = split_session_references(text);
        if Self::at(body, self.end).as_ref() != Some(self) {
            return None;
        }
        let mut next = body[..self.start].to_owned();
        let after = &body[self.end..];
        let mut skill = None;
        let suffix = match choice {
            Choice::File { path, .. } if self.files => {
                next.push_str(&file_mention(path));
                after.strip_prefix(' ').unwrap_or(after)
            }
            Choice::Entry(entry)
                if !self.files && entry.kind == ProviderCommandKind::Command && self.start == 0 =>
            {
                next.push('/');
                next.push_str(&entry.name);
                next.push(' ');
                after.trim_start()
            }
            Choice::Entry(entry) if !self.files && entry.kind == ProviderCommandKind::Skill => {
                skill = Some(SkillSelection {
                    provider_instance: target.instance.clone(),
                    workspace: target.workspace.clone(),
                    name: entry.name.clone(),
                    source: entry.source,
                    path: entry.skill_path.clone(),
                    user_invocation_only: entry.user_invocation_only,
                });
                if self.start == 0 {
                    after.trim_start()
                } else {
                    after
                }
            }
            _ => return None,
        };
        let cursor_byte = next.len();
        next.push_str(suffix);
        for id in ids {
            append_reference(&mut next, id);
        }
        Some(CommandsEvent::Replace {
            expected: text.to_owned(),
            range: self.start..body.len() - suffix.len(),
            text: next,
            cursor_byte,
            skill,
        })
    }
}

// encodeURI(path), additionally escaping parentheses, fragments, queries and
// colons, exactly as the beta's Markdown file mentions do.
fn file_mention(path: &str) -> String {
    use std::fmt::Write;
    let mut link = String::from("[");
    for c in path.rsplit('/').next().unwrap_or_default().chars() {
        if matches!(c, '\\' | '[' | ']') {
            link.push('\\');
        }
        link.push(c);
    }
    link.push_str("](");
    for &b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || b";,/=@&+$-_.!~*'".contains(&b) {
            link.push(b as char);
        } else {
            let _ = write!(link, "%{b:02X}");
        }
    }
    link.push_str(") ");
    link
}

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
}

pub fn split_session_references(mut text: &str) -> (&str, Vec<&str>) {
    let mut ids = vec![];
    while text.ends_with("]]") {
        let (body, tail) = text.rsplit_once("\n\n").unwrap_or(("", text));
        let Some(id) = tail
            .strip_prefix("[[read_session session_id=\"")
            .and_then(|s| s.strip_suffix("\"]]"))
            .filter(|id| valid_id(id))
        else {
            break;
        };
        ids.push(id);
        text = body;
    }
    ids.reverse();
    (text, ids)
}

fn append_reference(text: &mut String, id: &str) {
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str("[[read_session session_id=\"");
    text.push_str(id);
    text.push_str("\"]]");
}

/// The drop target must also check that the id is in its own visible Session list.
pub fn with_session_reference(text: &str, id: &str) -> Option<String> {
    if !valid_id(id) || split_session_references(text).1.contains(&id) {
        return None;
    }
    let mut next = text.to_owned();
    append_reference(&mut next, id);
    Some(next)
}
