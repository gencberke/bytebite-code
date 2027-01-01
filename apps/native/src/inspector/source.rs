//! The text of an open file with what changed in it since the last commit.
use super::{
    changes::{self, FileChange, Place, Tone},
    code::{Change, Code, CodeLine},
};
use gpui::SharedString;

pub(super) struct Source {
    pub code: Code,
    /// The lines of `code` that are still in the file.
    kept: Vec<u32>,
    /// The file as it was read.
    pub text: SharedString,
    first: u32,
    last: u32,
    path: String,
    /// The longest row, with the removed lines and without them.
    widest: [Option<usize>; 2],
    /// A part of a large file. It stays plain and without its changes.
    pub part: bool,
}

/// Lines to comment on, frozen. Reading the file again cannot move them.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Excerpt {
    pub label: String,
    pub diff: String,
    /// The lines before it, in the old file and the new one.
    before: (u32, u32),
    /// Whether the removed lines were on screen. If not, none is quoted.
    removed: bool,
}

fn lines(text: &str, count: usize) -> Vec<&str> {
    // Git knows only "\n". A file with single returns matches no patch.
    let mut lines = Vec::with_capacity(count);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        lines.extend(line.split('\r'));
    }
    lines.truncate(count);
    lines
}

type Entry<'a> = Option<(&'a str, Option<u32>, Option<Change>)>;

/// The file with its removed lines in place. None when the patch is about
/// another state of the file.
fn merge<'a>(file: &[&'a str], patch: &'a str) -> Option<Vec<Entry<'a>>> {
    let changes = changes::parse(patch)?;
    let mut merged = Vec::with_capacity(file.len() + changes.len());
    let mut next = 0;
    let plain = |at: usize| Some((file[at], Some(at as u32 + 1), None));
    for line in changes {
        let at = (line.at as usize).checked_sub(1)?;
        if at < next || at > file.len() {
            return None;
        }
        merged.extend((next..at).map(plain));
        next = at;
        let text = patch[line.text].trim_end_matches('\r');
        if line.tone == Tone::Removed {
            merged.push(Some((text, None, Some(Change::Removed))));
            continue;
        }
        if *file.get(at)? != text {
            return None;
        }
        let change = (line.tone == Tone::Added).then_some(Change::Added);
        merged.push(Some((text, Some(line.at), change)));
        next += 1;
    }
    merged.extend((next..file.len()).map(plain));
    Some(merged)
}

impl Source {
    pub fn new(
        path: &str,
        text: SharedString,
        (first, last): (u32, u32),
        part: bool,
        change: Option<&FileChange>,
    ) -> Self {
        let file = lines(&text, (last + 1).saturating_sub(first) as usize);
        let merged = change
            .filter(|_| !part)
            .and_then(|change| merge(&file, &change.patch));
        let entries = merged.unwrap_or_else(|| {
            (first..)
                .zip(&file)
                .map(|(number, text)| Some((*text, Some(number), None)))
                .collect()
        });
        // A part has no start to read its colors from.
        let code = Code::new(if part { "" } else { path }, entries);
        Self::of(path, text.clone(), (first, last), part, code)
    }

    /// A deleted file, which is only its removed lines.
    pub fn deleted(path: &str, change: &FileChange) -> Option<Self> {
        let entries = merge(&[], &change.patch).filter(|entries| !entries.is_empty())?;
        let code = Code::new(path, entries);
        Some(Self::of(path, Default::default(), (1, 0), false, code))
    }

    /// The same text with other changes.
    pub fn with(&self, change: Option<&FileChange>) -> Self {
        let text = self.text.clone();
        Self::new(&self.path, text, (self.first, self.last), self.part, change)
    }

    fn of(
        path: &str,
        text: SharedString,
        (first, last): (u32, u32),
        part: bool,
        code: Code,
    ) -> Self {
        let kept: Vec<_> = (code.lines.iter().enumerate())
            .filter(|(_, line)| line.change != Some(Change::Removed))
            .map(|(at, _)| at as u32)
            .collect();
        let length = |at: usize| code.lines[at].text().len();
        let widest = [
            (0..kept.len()).max_by_key(|row| length(kept[*row] as usize)),
            (0..code.lines.len()).max_by_key(|at| length(*at)),
        ];
        Self {
            code,
            kept,
            text,
            first,
            last,
            path: path.to_owned(),
            widest,
            part,
        }
    }

    pub fn widest(&self, removed: bool) -> Option<usize> {
        self.widest[usize::from(removed)]
    }

    #[cfg(test)]
    pub fn changed(&self) -> bool {
        self.code.lines.iter().any(|line| line.change.is_some())
    }

    /// How many rows there are with the removed lines, or without them.
    pub fn rows(&self, removed: bool) -> usize {
        if removed {
            self.code.lines.len()
        } else {
            self.kept.len()
        }
    }

    /// The line of `code` in a row.
    pub fn line(&self, row: usize, removed: bool) -> usize {
        if removed {
            row
        } else {
            self.kept[row] as usize
        }
    }

    /// The row of a line of `code`, or of the one that follows a hidden one.
    pub fn row(&self, line: usize, removed: bool) -> usize {
        if removed {
            line
        } else {
            self.kept.partition_point(|at| (*at as usize) < line)
        }
    }

    pub fn number(&self, line: usize) -> Option<u32> {
        self.code.lines.get(line)?.number
    }

    pub fn find(&self, number: u32) -> Option<usize> {
        // The rest of a long line has no number, so it has the one before it.
        let row = (self.kept).partition_point(|line| {
            let start = self.start(*line as usize);
            self.number(start) < Some(number)
        });
        let line = *self.kept.get(row)? as usize;
        (self.number(line) == Some(number)).then_some(line)
    }

    pub fn last_number(&self) -> Option<u32> {
        self.code.lines.iter().rev().find_map(|line| line.number)
    }

    /// The first part of the line that `line` belongs to.
    pub fn start(&self, mut line: usize) -> usize {
        while line > 0 && self.code.lines[line].rest {
            line -= 1;
        }
        line
    }

    pub fn end(&self, line: usize) -> usize {
        let rest = self.code.lines[line + 1..].iter();
        line + rest.take_while(|line| line.rest).count()
    }

    /// These lines as they are on screen, with the removed ones or without.
    fn shown(&self, from: usize, to: usize, removed: bool) -> impl Iterator<Item = &CodeLine> {
        let lines = self.code.lines[from..=self.end(to)].iter();
        lines.filter(move |line| removed || line.change != Some(Change::Removed))
    }

    /// The text of these lines, which is what a copy takes.
    pub fn plain(&self, from: usize, to: usize, removed: bool) -> String {
        let mut text = String::new();
        for line in self.shown(from, to, removed) {
            if !line.rest && !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line.text());
        }
        text
    }

    /// The old and the new number of a line. A side it is not on has the one
    /// of the line before.
    fn sides(&self, line: usize) -> (u32, u32) {
        let base = self.first - 1;
        let lines = self.code.lines[..=line].iter().filter(|line| !line.rest);
        lines.fold((base, base), |(old, new), line| match line.change {
            Some(Change::Removed) => (old + 1, new),
            Some(Change::Added) => (old, new + 1),
            None => (old + 1, new + 1),
        })
    }

    fn label(&self, line: usize) -> String {
        let (old, new) = self.sides(line);
        match self.code.lines[line].change {
            Some(Change::Removed) => format!("−{old}"),
            Some(Change::Added) => format!("+{new}"),
            None => new.to_string(),
        }
    }

    /// "Line 14" and "Lines 12–14", with a minus at a line that is gone.
    pub fn spoken(&self, from: usize, to: usize) -> String {
        let name = |line| self.label(line).trim_start_matches('+').to_owned();
        if from == to {
            format!("Line {}", name(from))
        } else {
            format!("Lines {}–{}", name(from), name(to))
        }
    }

    pub fn excerpt(&self, from: usize, to: usize, removed: bool) -> Result<Excerpt, &'static str> {
        if self.path.encode_utf16().count() > 2048 || self.path.contains(['\n', '\r', '\0']) {
            return Err("This path cannot be part of a comment.");
        }
        let before @ (old, new) = match from.checked_sub(1) {
            Some(before) => self.sides(before),
            None => (self.first - 1, self.first - 1),
        };
        let count = |gone| {
            let on = self.shown(from, to, removed).filter(|line| !line.rest);
            on.filter(|line| line.change != Some(gone)).count() as u32
        };
        let side = |before: u32, count: u32| (before + u32::from(count > 0), count);
        let (old, olds) = side(old, count(Change::Added));
        let (new, news) = side(new, count(Change::Removed));
        if olds + news == 0 {
            return Err("Show the changes to comment on these lines.");
        }
        let mut diff = format!("@@ -{old},{olds} +{new},{news} @@");
        for line in self.shown(from, to, removed) {
            if !line.rest {
                diff.push_str(match line.change {
                    Some(Change::Added) => "\n+",
                    Some(Change::Removed) => "\n-",
                    None => "\n ",
                });
            }
            diff.push_str(line.text());
        }
        if diff.encode_utf16().count() > 32_000 {
            return Err("Select fewer lines to add a comment.");
        }
        Ok(Excerpt {
            label: if from == to {
                self.label(from)
            } else {
                format!("{}–{}", self.label(from), self.label(to))
            },
            diff,
            before,
            removed,
        })
    }

    /// Whether the line that starts here reads as this quoted one. A commit
    /// makes an added line an ordinary one, which is still the same line.
    fn reads(&self, line: usize, (gone, mut text): (bool, &str)) -> bool {
        if gone != (self.code.lines[line].change == Some(Change::Removed)) {
            return false;
        }
        for part in &self.code.lines[line..=self.end(line)] {
            let Some(rest) = text.strip_prefix(part.text().as_ref()) else {
                return false;
            };
            text = rest;
        }
        text.is_empty()
    }

    /// Where quoted lines are now, and whether they still read the same. Lines
    /// that are gone leave the comment about where it was.
    pub fn trace(&self, place: Place, quoted: &Excerpt) -> (Place, bool) {
        let wanted: Vec<_> = (quoted.diff.split('\n').skip(1))
            .map(|line| (line.starts_with('-'), line.get(1..).unwrap_or_default()))
            .collect();
        // How much of the quote's start stands again at the end of each part of
        // it. With that no line is compared from the beginning again, however
        // often the same lines repeat (Knuth, Morris and Pratt).
        let mut again = vec![0; wanted.len()];
        let mut have = 0;
        for at in 1..wanted.len() {
            while have > 0 && wanted[at] != wanted[have] {
                have = again[have - 1];
            }
            have += usize::from(wanted[at] == wanted[have]);
            again[at] = have;
        }

        let mut before = (self.first - 1, self.first - 1);
        let (mut near, mut elsewhere) = (None, vec![]);
        let mut seen = Vec::with_capacity(self.code.lines.len());
        have = 0;
        for (at, line) in self.code.lines.iter().enumerate() {
            if line.rest {
                continue;
            }
            let sides = before;
            before.0 += u32::from(line.change != Some(Change::Added));
            before.1 += u32::from(line.change != Some(Change::Removed));
            if !quoted.removed && line.change == Some(Change::Removed) {
                continue;
            }
            seen.push((at, sides));
            while have > 0 && !self.reads(at, wanted[have]) {
                have = again[have - 1];
            }
            have += usize::from(self.reads(at, wanted[have]));
            if have < wanted.len() {
                continue;
            }
            have = again[have - 1];
            let (from, (old, new)) = seen[seen.len() - wanted.len()];
            let found = Place { from, to: at };
            // Edits that are not committed leave the old side alone. The same
            // words may stand there more than once.
            if old == quoted.before.0 {
                let away = new.abs_diff(quoted.before.1);
                if near.is_none_or(|(_, least)| away < least) {
                    near = Some((found, away));
                }
            } else {
                elsewhere.push(found);
            }
        }
        // Without that, only words that stand once in the file are surely them.
        let found = near.map(|(found, _)| found).or(match elsewhere[..] {
            [found] => Some(found),
            _ => None,
        });
        if let Some(found) = found {
            return (found, true);
        }
        let last = self.code.lines.len().saturating_sub(1);
        let to = self.start(place.to.min(last));
        let from = self.start(place.from.min(to));
        (Place { from, to }, false)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::inspector) fn change(patch: &str) -> FileChange {
        FileChange {
            additions: 1,
            deletions: 1,
            patch: patch.into(),
        }
    }

    fn edited() -> Source {
        let patch = "@@ -2,2 +2,2 @@\n two\n-old\n+new\n@@ -5,0 +6 @@\n+six\n";
        let text = "one\r\ntwo\nnew\nfour\nfive\nsix\n";
        Source::new("a.txt", text.into(), (1, 6), false, Some(&change(patch)))
    }

    #[test]
    fn removed_lines_stand_where_they_were_and_can_be_left_out() {
        let source = edited();
        let text = |removed| {
            (0..source.rows(removed))
                .map(|row| source.code.lines[source.line(row, removed)].text().as_ref())
                .collect::<Vec<&str>>()
        };
        assert_eq!(
            text(true),
            ["one", "two", "old", "new", "four", "five", "six"]
        );
        assert_eq!(text(false), ["one", "two", "new", "four", "five", "six"]);
        assert_eq!(source.find(3), Some(3));
        assert_eq!((source.row(3, false), source.row(2, false)), (2, 2));
        // The file moved on after Git was read.
        let stale = Source::new(
            "a.txt",
            "one\nother\nnew".into(),
            (1, 3),
            false,
            Some(&change("@@ -2 +2 @@\n-old\n+two\n")),
        );
        assert!(!stale.changed());
        assert_eq!(stale.rows(true), 3);
    }

    #[test]
    fn an_excerpt_names_both_sides_of_what_it_quotes() {
        let source = edited();
        let quote = |from, to| source.excerpt(from, to, true).unwrap();
        assert_eq!(quote(2, 2).diff, "@@ -3,1 +2,0 @@\n-old");
        assert_eq!(quote(3, 3).diff, "@@ -3,0 +3,1 @@\n+new");
        assert_eq!(quote(4, 4).diff, "@@ -4,1 +4,1 @@\n four");
        let across = quote(2, 4);
        assert_eq!(across.diff, "@@ -3,2 +3,2 @@\n-old\n+new\n four");
        assert_eq!(across.label, "−3–4");
        assert_eq!(source.spoken(3, 3), "Line 3");
    }

    #[test]
    fn a_hidden_line_is_neither_copied_nor_quoted() {
        let source = edited();
        assert_eq!(source.plain(1, 3, true), "two\nold\nnew");
        assert_eq!(source.plain(1, 3, false), "two\nnew");
        let quoted = source.excerpt(1, 3, false).unwrap();
        assert_eq!(quoted.diff, "@@ -2,1 +2,2 @@\n two\n+new");
        // The hidden line between them does not make them other lines.
        let place = Place { from: 1, to: 3 };
        assert_eq!(source.trace(place, &quoted), (place, true));
    }

    #[test]
    fn many_equal_lines_are_told_apart_at_once() {
        let count = 18_000;
        let file = |above: usize| {
            let text = "new\n".repeat(above) + &"x\n".repeat(count);
            let patch = format!("@@ -0,0 +1,{above} @@\n{}", "+new\n".repeat(above));
            let lines = (1, (above + count) as u32);
            let change = (above > 0).then(|| change(&patch));
            Source::new("a", text.into(), lines, false, change.as_ref())
        };
        let place = Place {
            from: 5_000,
            to: 12_999,
        };
        let quoted = file(0).excerpt(place.from, place.to, true).unwrap();
        let moved = Place {
            from: 5_002,
            to: 13_001,
        };
        let grown = file(2);
        let start = std::time::Instant::now();
        assert_eq!(grown.trace(place, &quoted), (moved, true));
        // Comparing the quote at every line takes many seconds here.
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn a_very_long_line_is_quoted_whole_and_not_beyond_the_limit() {
        let long = "x".repeat(5000);
        let source = Source::new("a", long.clone().into(), (7, 7), true, None);
        assert_eq!(source.rows(false), 2);
        assert_eq!(source.start(1), 0);
        assert_eq!(source.plain(0, 0, true), long);
        let diff = source.excerpt(0, 0, true).unwrap().diff;
        assert_eq!(diff, format!("@@ -7,1 +7,1 @@\n {long}"));
        let huge = "x".repeat(40_000);
        let source = Source::new("a", huge.into(), (1, 1), false, None);
        assert!(source.excerpt(0, 0, true).is_err());
    }

    #[test]
    fn a_comment_follows_its_lines_and_notices_when_they_change() {
        let source = edited();
        let place = Place { from: 3, to: 4 };
        let quoted = source.excerpt(3, 4, true).unwrap();
        let moved = Place { from: 1, to: 2 };
        assert_eq!(source.trace(moved, &quoted), (place, true));
        let plain = Source::new("a.txt", "one\ntwo".into(), (1, 2), false, None);
        let end = Place { from: 1, to: 1 };
        assert_eq!(plain.trace(place, &quoted), (end, false));

        let read = |text: &str, patch: Option<&str>| {
            let count = text.lines().count() as u32;
            let change = patch.map(change);
            Source::new("a", text.into(), (1, count), false, change.as_ref())
        };
        let at = |line| Place {
            from: line,
            to: line,
        };
        // The file grew above them, where the same words stand twice.
        let quoted = read("a\n}\nb\n}", None).excerpt(3, 3, true).unwrap();
        let grown = read("new\na\n}\nb\n}", Some("@@ -0,0 +1 @@\n+new"));
        assert_eq!(grown.trace(at(3), &quoted), (at(4), true));
        // Nothing tells which of the two it was.
        let other = read("new\na\n}\nb\n}", None);
        assert_eq!(other.trace(at(3), &quoted), (at(3), false));
        // A commit made the added line an ordinary one.
        let added = source.excerpt(3, 3, true).unwrap();
        let committed = read("zero\none\ntwo\nnew\nfour", None);
        assert_eq!(committed.trace(at(3), &added), (at(3), true));
    }

    #[test]
    fn a_deleted_file_is_its_removed_lines() {
        let gone = Source::deleted("a", &change("@@ -1,2 +0,0 @@\n-a\n-b\n")).unwrap();
        assert_eq!((gone.rows(true), gone.rows(false)), (2, 0));
        assert_eq!(
            gone.excerpt(1, 1, true).unwrap().diff,
            "@@ -2,1 +0,0 @@\n-b"
        );
    }
}
