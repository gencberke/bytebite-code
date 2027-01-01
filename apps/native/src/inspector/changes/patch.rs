//! Reads one file's patch. Lines keep offsets into it.
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::inspector) enum Tone {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::inspector) struct Line {
    pub tone: Tone,
    /// The line of the file that this one is, or that a removed one was before.
    pub at: u32,
    /// Without the sign.
    pub text: Range<usize>,
}

struct Hunk {
    next: u32,
    rest: (u32, u32),
}

impl Hunk {
    fn parse(line: &str) -> Option<Self> {
        fn range(value: &str) -> Option<(u32, u32)> {
            let (start, count) = value.split_once(',').unwrap_or((value, "1"));
            let (start, count) = (start.parse().ok()?, count.parse().ok()?);
            // An empty side names the line before it.
            Some((if count == 0 { start + 1 } else { start }, count))
        }
        let (header, _) = line.strip_prefix("@@ -")?.split_once(" @@")?;
        let (left, right) = header.split_once(" +")?;
        let ((_, before), (next, after)) = (range(left)?, range(right)?);
        Some(Self {
            next,
            rest: (before, after),
        })
    }

    fn done(&self) -> bool {
        self.rest == (0, 0)
    }

    fn line(&mut self, line: &str, start: usize) -> Option<Line> {
        let tone = match line.as_bytes().first()? {
            b'+' => Tone::Added,
            b'-' => Tone::Removed,
            b' ' => Tone::Context,
            _ => return None,
        };
        let at = self.next;
        if tone != Tone::Added {
            self.rest.0 = self.rest.0.checked_sub(1)?;
        }
        if tone != Tone::Removed {
            self.rest.1 = self.rest.1.checked_sub(1)?;
            self.next = self.next.checked_add(1)?;
        }
        Some(Line {
            tone,
            at,
            text: start + 1..start + line.len(),
        })
    }
}

/// None for a patch that cannot be read whole, never some of its lines.
pub(in crate::inspector) fn parse(patch: &str) -> Option<Vec<Line>> {
    let mut lines = Vec::new();
    let mut hunk: Option<Hunk> = None;
    let (mut files, mut at) = (0, 0);
    for text in patch.split_terminator('\n') {
        let start = at;
        at += text.len() + 1;
        let inside = hunk.as_ref().is_some_and(|hunk| !hunk.done());
        if inside && !text.starts_with("\\ ") {
            lines.push(hunk.as_mut()?.line(text, start)?);
        } else if text.starts_with("@@ ") {
            hunk = Some(Hunk::parse(text)?);
        } else if text.starts_with("diff --git ") {
            // A link that became a file has a second header: no common lines.
            files += 1;
            if files > 1 {
                return None;
            }
        } else if hunk.is_some() && !text.starts_with("\\ ") {
            return None;
        }
    }
    hunk.is_some_and(|hunk| hunk.done()).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_that_does_not_add_up_has_no_lines() {
        assert_eq!(parse("@@ -1,2 +1,2 @@\n-a\n+b\n c\n").unwrap().len(), 3);
        for broken in [
            "@@ -1,2 +1,2 @@\n-a\n+b\n",
            "@@ -1 +1 @@\n-old\n+new\n+extra",
            "@@ -1,2 +1,2 @@\n-a\n+b\n@@ -9 +9 @@\n-c\n+d\n",
            "diff --git a b\n@@ -1 +0,0 @@\n-a\ndiff --git a b\n@@ -0,0 +1 @@\n+b\n",
        ] {
            assert!(parse(broken).is_none(), "{broken}");
        }
    }

    #[test]
    fn a_removed_line_stands_before_the_line_that_follows_it() {
        let patch = "@@ -5,2 +4,0 @@\n-a\n-b\n@@ -40,0 +39 @@\n+c";
        let lines = parse(patch).unwrap();
        let read: Vec<_> = (lines.iter())
            .map(|line| (line.at, &patch[line.text.clone()]))
            .collect();
        assert_eq!(read, [(5, "a"), (5, "b"), (39, "c")]);
    }
}
