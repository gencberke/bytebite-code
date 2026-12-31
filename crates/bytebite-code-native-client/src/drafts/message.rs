use super::{Command, SkillSelection, target};
use bytebite_code_contracts::AttachedMessageTarget;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Draft {
    pub text: String,
    pub skills: Vec<SkillSelection>,
    pub comments: Vec<ReviewComment>,
    /// Outstanding file handles, including ones that no longer resolve after
    /// restart. Never silently downgrade such a draft to a text-only message.
    pub attachment_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum ReviewComment {
    Reply {
        quote: String,
        comment: String,
    },
    Diff {
        path: String,
        layer: String,
        section_index: u64,
        label: String,
        diff: String,
        comment: String,
    },
}

fn normalized(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

// A reserved paragraph at the end of a draft is an opaque Session reference.
// Keep it trailing when rendering comments or joining follow-up text.
fn split_references(mut text: &str) -> (&str, Vec<&str>) {
    let mut refs = Vec::new();
    while text.ends_with("]]") {
        let (body, last) = text.rsplit_once("\n\n").unwrap_or(("", text));
        let Some(id) = last
            .strip_prefix("[[read_session session_id=\"")
            .and_then(|s| s.strip_suffix("\"]]"))
        else {
            break;
        };
        if !(1..=128).contains(&id.len())
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        {
            break;
        }
        refs.push(last);
        text = body;
    }
    refs.reverse();
    (text, refs)
}

fn paragraphs<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

impl Draft {
    pub fn outgoing_text(&self) -> String {
        if self.comments.is_empty() {
            return self.text.clone();
        }
        let (text, refs) = split_references(&self.text);
        let mut parts = vec![text.to_owned()];
        let mut diffs = Vec::new();
        for comment in &self.comments {
            match comment {
                ReviewComment::Reply { quote, comment } => {
                    parts.push(format!("> {}", normalized(quote).replace('\n', "\n> ")));
                    parts.push(comment.clone());
                }
                ReviewComment::Diff {
                    path,
                    layer,
                    section_index,
                    label,
                    diff,
                    comment,
                } => {
                    let note = normalized(comment).replace('\n', "\n    ");
                    let body = format!(
                        "{path} ({layer}, section {}, {label})\n    {note}\n\n{diff}",
                        section_index.saturating_add(1)
                    );
                    let mut width = 3;
                    let mut run = 0;
                    for b in body.bytes() {
                        run = if b == b'`' { run + 1 } else { 0 };
                        width = width.max(run + 1);
                    }
                    let fence = "`".repeat(width);
                    diffs.push(format!("{fence}\n{body}\n{fence}"));
                }
            }
        }
        if !diffs.is_empty() {
            parts.push("Review comments".into());
            parts.extend(diffs);
        }
        paragraphs(parts.iter().map(String::as_str).chain(refs))
    }

    pub fn append_text(&mut self, extra: &str) {
        let (first, mut refs) = split_references(&self.text);
        let (second, extra_refs) = split_references(extra);
        for reference in extra_refs {
            if !refs.contains(&reference) {
                refs.push(reference);
            }
        }
        self.text = paragraphs([first, second].into_iter().chain(refs));
    }

    /// Follow-up context moves to the new Session. File handles stay
    /// with the draft to which the engine granted access.
    pub(super) fn take_context(&mut self, rest: &mut Self) {
        if !rest.text.is_empty() {
            self.append_text(&rest.text);
            rest.text.clear();
        }
        self.comments.append(&mut rest.comments);
        for skill in rest.skills.drain(..) {
            if !self.skills.contains(&skill) {
                self.skills.push(skill);
            }
        }
    }

    pub(super) fn continues(&self, sent: &Self) -> bool {
        // First sends with unresolved files can acquire a second, distinct
        // file. Reusing the old command would silently omit the addition.
        (sent.attachment_ids.is_empty() || self.attachment_ids == sent.attachment_ids)
            && self.comments.starts_with(&sent.comments)
            && self.skills.starts_with(&sent.skills)
            && self.remaining_text(sent).is_some()
    }

    /// Only consume a sent prefix when there is a word boundary and none of
    /// its references or selected context has been replaced.
    fn remaining_text<'a>(&'a self, sent: &Self) -> Option<(&'a str, Vec<&'a str>)> {
        let (now, refs) = split_references(&self.text);
        let (before, old_refs) = split_references(&sent.text);
        let added = now.strip_prefix(before)?;
        if (before.ends_with(|c: char| !c.is_whitespace())
            && added.starts_with(|c: char| !c.is_whitespace()))
            || old_refs.iter().any(|r| !refs.contains(r))
        {
            return None;
        }
        // Remove the separating blank lines while retaining indentation on the first new line.
        let leading = &added[..added.len() - added.trim_start().len()];
        let rest = if added.trim().is_empty() {
            ""
        } else if let Some(i) = leading.rfind('\n') {
            &added[i + 1..]
        } else if before.ends_with('\n') {
            added
        } else {
            added.trim_start()
        };
        Some((
            rest,
            refs.into_iter().filter(|r| !old_refs.contains(r)).collect(),
        ))
    }

    pub(super) fn after_acceptance(&self, sent: &Self) -> Option<Self> {
        let (rest, refs) = self.remaining_text(sent)?;
        Some(Self {
            text: paragraphs(std::iter::once(rest).chain(refs)),
            comments: self
                .comments
                .strip_prefix(sent.comments.as_slice())?
                .to_vec(),
            skills: self.skills.strip_prefix(sent.skills.as_slice())?.to_vec(),
            attachment_ids: self
                .attachment_ids
                .strip_prefix(sent.attachment_ids.as_slice())?
                .to_vec(),
        })
    }
}

/// Only these message variants may be restored or committed for retry.
pub(super) struct Submission<'a> {
    pub mode: &'static str,
    pub turn: Option<&'a str>,
    pub text: &'a str,
    pub files: &'a [String],
    pub skills: &'a [SkillSelection],
}

impl<'a> Submission<'a> {
    pub fn inspect(key: &str, command: &'a Command) -> Result<Self, String> {
        Self::inspect_target(&target(key)?, command)
    }

    pub(super) fn inspect_target(
        [kind, id]: &[String; 2],
        command: &'a Command,
    ) -> Result<Self, String> {
        use AttachedMessageTarget as Target;
        let mut files: &[String] = &[];
        let mut selected = None;
        let (mode, session, turn, text) = match command {
            Command::SendMessage {
                session_id, text, ..
            } => ("send", Some(session_id), None, text),
            Command::StartSession { text, .. } => ("send", None, None, text),
            Command::QueueMessage {
                session_id, text, ..
            } => ("queue", Some(session_id), None, text),
            Command::SteerTurn {
                session_id,
                expected_turn_id,
                text,
                skills,
                ..
            } => {
                selected = skills.as_deref();
                (
                    "steer",
                    Some(session_id),
                    Some(expected_turn_id.as_str()),
                    text,
                )
            }
            Command::SubmitAttachedMessage {
                target,
                text,
                attachment_ids,
                skills,
                ..
            } => {
                files = attachment_ids;
                selected = skills.as_deref();
                match target {
                    Target::Draft { .. } => ("send", None, None, text),
                    Target::Session { session_id } => ("send", Some(session_id), None, text),
                    Target::Queue { session_id, .. } => ("queue", Some(session_id), None, text),
                    Target::Steer {
                        session_id,
                        expected_turn_id,
                        ..
                    } => (
                        "steer",
                        Some(session_id),
                        Some(expected_turn_id.as_str()),
                        text,
                    ),
                }
            }
            _ => return Err("Expected a message command.".into()),
        };
        if command.id().is_empty()
            || turn == Some("")
            || files.iter().any(String::is_empty)
            || session != (kind == "session").then_some(id)
        {
            return Err("Invalid message identity or composer target.".into());
        }
        Ok(Self {
            mode,
            turn,
            text,
            files,
            skills: selected.unwrap_or_default(),
        })
    }
}
