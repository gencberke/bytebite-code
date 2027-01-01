//! One file's patch as display lines. A line keeps offsets into the patch, so
//! its text exists once however often the diff is drawn.
use bytebite_code_contracts::WorkspaceFileChange;
use std::{ops::RangeInclusive, sync::Arc};

/// Never ask the text shaper for a megabyte-long source line.
const CHUNK: usize = 4096;
pub(super) const UNREADABLE: &str = "Line diff unavailable.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Line,
    /// The rest of a very long line. It has no number of its own.
    Joined,
    /// Lines between two hunks that the patch leaves out.
    Gap,
    NoNewline,
}

/// Coordinates are one-based. Zero means the line is not on that side.
#[derive(Clone, Copy)]
pub(super) struct Line {
    pub kind: Kind,
    pub tone: Tone,
    old: u32,
    next: u32,
    // The line before an edit, for the empty side of a one-sided excerpt.
    anchors: (u32, u32),
    section: u32,
    start: u32,
    end: u32,
}

impl Line {
    pub fn number(&self) -> Option<u32> {
        let number = match self.tone {
            Tone::Removed => self.old,
            _ => self.next,
        };
        (number > 0).then_some(number)
    }

    fn label(&self) -> String {
        match self.tone {
            Tone::Removed => format!("−{}", self.old),
            Tone::Added => format!("+{}", self.next),
            Tone::Context => self.next.to_string(),
        }
    }
}

/// An excerpt frozen from the patch on screen. Refreshing cannot move it.
#[derive(Clone)]
pub(in crate::inspector) struct Excerpt {
    pub section: u64,
    pub label: String,
    pub diff: String,
}

pub(super) struct Diff {
    pub file: Arc<WorkspaceFileChange>,
    pub lines: Vec<Line>,
    /// Digits of the widest line number.
    pub digits: usize,
    pub widest: Option<usize>,
}

impl Diff {
    /// A patch that cannot be read safely has no lines, never some of them.
    pub fn new(file: Arc<WorkspaceFileChange>) -> Self {
        let lines = file.patch.as_deref().and_then(parse).unwrap_or_default();
        let last = lines.iter().filter_map(Line::number).max().unwrap_or(1);
        let widest = lines
            .iter()
            .enumerate()
            .max_by_key(|(_, line)| line.end - line.start)
            .map(|(index, _)| index);
        Self {
            digits: last.to_string().len(),
            widest,
            lines,
            file,
        }
    }

    pub fn text(&self, index: usize) -> &str {
        let line = &self.lines[index];
        match line.kind {
            Kind::Gap => "",
            Kind::NoNewline => "No newline at end of file",
            Kind::Line => self.raw(line)[1..].trim_end_matches('\r'),
            Kind::Joined => self.raw(line).trim_end_matches('\r'),
        }
    }

    fn raw(&self, line: &Line) -> &str {
        let patch = self.file.patch.as_deref().unwrap_or_default();
        &patch[line.start as usize..line.end as usize]
    }

    pub fn sections(&self) -> usize {
        self.lines
            .last()
            .map_or(0, |line| line.section as usize + 1)
    }

    /// The numbered line a drawn row belongs to.
    pub fn owner(&self, index: usize) -> Option<usize> {
        let kind = self.lines.get(index)?.kind;
        match kind {
            Kind::Line => Some(index),
            Kind::Joined => self.before(index),
            Kind::Gap | Kind::NoNewline => None,
        }
    }

    pub fn before(&self, index: usize) -> Option<usize> {
        let lines = self.lines.get(..index)?;
        lines.iter().rposition(|line| line.kind == Kind::Line)
    }

    pub fn after(&self, index: usize) -> Option<usize> {
        let rest = self.lines.get(index + 1..)?;
        let next = rest.iter().position(|line| line.kind == Kind::Line)?;
        Some(index + 1 + next)
    }

    /// The one displayed line with this number, on the side it is named by.
    pub fn find(&self, section: usize, removed: bool, number: u32) -> Option<usize> {
        let mut found = self.lines.iter().enumerate().filter(|(_, line)| {
            line.kind == Kind::Line
                && line.section as usize == section
                && (line.tone == Tone::Removed) == removed
                && line.number() == Some(number)
        });
        let (index, _) = found.next()?;
        found.next().is_none().then_some(index)
    }

    pub fn excerpt(&self, range: RangeInclusive<usize>) -> Result<Excerpt, &'static str> {
        const INVALID: &str = "Select lines in one patch section.";
        let (from, mut to) = range.into_inner();
        while self
            .lines
            .get(to + 1)
            .is_some_and(|l| l.kind == Kind::Joined)
        {
            to += 1;
        }
        let lines = self.lines.get(from..=to).ok_or(INVALID)?;
        let mut numbered = lines.iter().filter(|line| line.kind == Kind::Line);
        let first = numbered.next().ok_or(INVALID)?;
        let last = numbered.next_back().unwrap_or(first);
        let path = &self.file.path;
        if first.section != last.section
            || path.encode_utf16().count() > 2048
            || path.contains(['\n', '\r', '\0'])
        {
            return Err(INVALID);
        }
        let mut diff = String::new();
        for hunk in lines.split(|line| line.kind == Kind::Gap) {
            let numbered = || hunk.iter().filter(|line| line.kind == Kind::Line);
            let Some(start) = numbered().next() else {
                continue;
            };
            let side = |number: fn(&Line) -> u32, anchor: u32| {
                let mut numbers = numbered().map(number).filter(|n| *n > 0);
                let first = numbers.next();
                (
                    first.unwrap_or(anchor),
                    first.iter().count() + numbers.count(),
                )
            };
            let (old, old_count) = side(|line| line.old, start.anchors.0);
            let (next, next_count) = side(|line| line.next, start.anchors.1);
            if !diff.is_empty() {
                diff.push('\n');
            }
            diff.push_str(&format!("@@ -{old},{old_count} +{next},{next_count} @@"));
            for line in hunk {
                match line.kind {
                    Kind::Line => diff.push('\n'),
                    Kind::Joined => {}
                    Kind::Gap | Kind::NoNewline => continue,
                }
                diff.push_str(self.raw(line));
            }
        }
        if diff.encode_utf16().count() > 32_000 {
            return Err("Select fewer lines to add a comment.");
        }
        Ok(Excerpt {
            section: first.section.into(),
            label: if std::ptr::eq(first, last) {
                first.label()
            } else {
                format!("{}–{}", first.label(), last.label())
            },
            diff,
        })
    }
}

struct Hunk {
    old: u32,
    next: u32,
    old_count: u32,
    next_count: u32,
    anchors: (u32, u32),
}

impl Hunk {
    fn parse(line: &str) -> Option<Self> {
        fn range(value: &str) -> Option<(u32, u32)> {
            let (start, count) = value.split_once(',').unwrap_or((value, "1"));
            Some((start.parse().ok()?, count.parse().ok()?))
        }
        let (header, _) = line.strip_prefix("@@ -")?.split_once(" @@")?;
        let (left, right) = header.split_once(" +")?;
        let (old, old_count) = range(left)?;
        let (next, next_count) = range(right)?;
        Some(Self {
            old,
            next,
            old_count,
            next_count,
            anchors: (
                old.saturating_sub(u32::from(old_count > 0)),
                next.saturating_sub(u32::from(next_count > 0)),
            ),
        })
    }

    fn complete(&self) -> bool {
        (self.old_count, self.next_count) == (0, 0)
    }

    fn line(&mut self, text: &str, section: u32, start: u32) -> Option<Line> {
        let tone = match text.as_bytes().first()? {
            b'+' => Tone::Added,
            b'-' => Tone::Removed,
            b' ' => Tone::Context,
            _ => return None,
        };
        let anchors = self.anchors;
        let step = |number: &mut u32, count: &mut u32| {
            let current = (*number > 0).then_some(*number)?;
            *number = current.checked_add(1)?;
            *count = count.checked_sub(1)?;
            Some(current)
        };
        let old = match tone {
            Tone::Added => 0,
            _ => step(&mut self.old, &mut self.old_count)?,
        };
        let next = match tone {
            Tone::Removed => 0,
            _ => step(&mut self.next, &mut self.next_count)?,
        };
        if tone == Tone::Context {
            self.anchors = (old, next);
        }
        Some(Line {
            kind: Kind::Line,
            tone,
            old,
            next,
            anchors,
            section,
            start,
            end: start + text.len() as u32,
        })
    }
}

fn parse(patch: &str) -> Option<Vec<Line>> {
    u32::try_from(patch.len()).ok()?;
    let mut lines: Vec<Line> = Vec::new();
    let mut hunk: Option<Hunk> = None;
    let (mut section, mut started, mut at) = (0, false, 0);
    for text in patch.split_terminator('\n') {
        let start = at as u32;
        at += text.len() + 1;
        let header = text.starts_with("diff --git ") || text.starts_with("@@ ");
        if header && hunk.as_ref().is_some_and(|hunk| !hunk.complete()) {
            return None;
        }
        if text.starts_with("diff --git ") {
            // A changed file type repeats the header in the same patch.
            section += u32::from(std::mem::take(&mut started));
            hunk = None;
        } else if text.starts_with("@@ ") {
            hunk = Some(Hunk::parse(text)?);
            if std::mem::replace(&mut started, true) {
                let last = *lines.last()?;
                lines.push(Line {
                    kind: Kind::Gap,
                    tone: Tone::Context,
                    old: 0,
                    next: 0,
                    end: last.start,
                    ..last
                });
            }
        } else if let Some(hunk) = &mut hunk {
            if text.starts_with("\\ ") {
                let last = *lines.last()?;
                lines.push(Line {
                    kind: Kind::NoNewline,
                    old: 0,
                    next: 0,
                    end: last.start,
                    ..last
                });
                continue;
            }
            let whole = hunk.line(text, section, start)?;
            let mut from = 0;
            while from < text.len() {
                let to = text.floor_char_boundary(from + CHUNK);
                lines.push(Line {
                    kind: if from == 0 { Kind::Line } else { Kind::Joined },
                    old: if from == 0 { whole.old } else { 0 },
                    next: if from == 0 { whole.next } else { 0 },
                    start: start + from as u32,
                    end: start + to as u32,
                    ..whole
                });
                from = to;
            }
        }
    }
    hunk.is_none_or(|hunk| hunk.complete()).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_cut_short_shows_no_lines() {
        assert_eq!(diff("@@ -1,2 +1,2 @@\n-a\n+b\n c\n").lines.len(), 3);
        assert!(diff("@@ -1,2 +1,2 @@\n-a\n+b\n").lines.is_empty());
        let next = "@@ -1,2 +1,2 @@\n-a\n+b\n@@ -9 +9 @@\n-c\n+d\n";
        assert!(diff(next).lines.is_empty());
    }

    use bytebite_code_contracts::{
        WorkspaceChangeKind, WorkspaceChangeLayer, WorkspacePatchAvailability,
    };

    fn diff(patch: &str) -> Diff {
        Diff::new(Arc::new(WorkspaceFileChange {
            path: "src/main.rs".into(),
            layer: WorkspaceChangeLayer::Unstaged,
            change: WorkspaceChangeKind::Modified,
            additions: 2,
            deletions: 1,
            availability: WorkspacePatchAvailability::Ready,
            patch: Some(patch.into()),
            message: None,
        }))
    }

    const TWO_HUNKS: &str =
        "diff --git a/file b/file\n@@ -10,2 +10,2 @@\n same\n-old\n+new\n@@ -40,0 +41 @@\n+another";

    #[test]
    fn an_excerpt_keeps_the_edit_anchor_across_deletions_and_hunks() {
        let diff = diff(TWO_HUNKS);
        let only = |index: usize| diff.excerpt(index..=index).unwrap().diff;
        assert_eq!(only(1), "@@ -11,1 +10,0 @@\n-old");
        assert_eq!(only(2), "@@ -10,0 +11,1 @@\n+new");
        assert_eq!(only(4), "@@ -40,0 +41,1 @@\n+another");
        let across = diff.excerpt(1..=4).unwrap();
        assert_eq!(across.label, "−11–+41");
        assert_eq!(
            across.diff,
            "@@ -11,1 +11,1 @@\n-old\n+new\n@@ -40,0 +41,1 @@\n+another"
        );
        assert_eq!(diff.find(0, true, 11), Some(1));
        assert_eq!(diff.find(0, false, 12), None);
    }

    #[test]
    fn an_excerpt_stays_in_one_section_and_within_its_limit() {
        let diff = diff(&format!(
            "@@ -1 +0,0 @@\n-old\ndiff --git a/link b/link\n@@ -0,0 +1,2 @@\n+ok\n+{}",
            "😀".repeat(16_000)
        ));
        assert!(diff.excerpt(0..=1).is_err());
        assert_eq!(diff.excerpt(1..=1).unwrap().section, 1);
        // The long line is drawn in parts but quoted whole, so it is too long.
        assert!(diff.lines.len() > 3);
        assert!(diff.excerpt(1..=2).is_err());
        assert_eq!(diff.owner(4), Some(2));
    }

    #[test]
    fn a_patch_that_does_not_add_up_shows_no_lines() {
        assert!(diff("@@ -1 +1 @@\n-old\n+new\n+extra").lines.is_empty());
    }
}
