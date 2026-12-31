//! ACP agents report an edit as the old and the new text (Antigravity, OpenCode).
//! The transcript shows a patch, so the two are compared line by line here.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex, PoisonError},
};

const CONTEXT: usize = 3;
/// Largest table of line pairs compared exactly; a larger edit is shown as
/// one replacement.
const EXACT_CELLS: usize = 4_000_000;

#[derive(Clone, Copy, PartialEq)]
enum Line<'a> {
    Same(&'a str),
    Removed(&'a str),
    Added(&'a str),
}

/// The patches of one tool call, by the place of each edit in it. An agent
/// repeats the whole edit with every change of the call's status or output,
/// so only an edit whose texts changed is compared again.
#[derive(Clone, Debug, Default)]
pub struct Patches(Arc<Mutex<HashMap<usize, (u64, String)>>>);

impl Patches {
    pub(crate) fn patch(&self, place: usize, old: &str, new: &str) -> String {
        let mut hasher = DefaultHasher::new();
        (old, new).hash(&mut hasher);
        let texts = hasher.finish();
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match known.get(&place) {
            Some((of, patch)) if *of == texts => patch.clone(),
            _ => {
                let patch = patch(old, new);
                known.insert(place, (texts, patch.clone()));
                patch
            }
        }
    }
}

/// A unified patch from `old` to `new`, without file headers. Line numbers
/// count from the start of the texts given. Empty when nothing changed.
fn patch(old: &str, new: &str) -> String {
    let (old, new): (Vec<&str>, Vec<&str>) = (
        old.split_inclusive('\n').collect(),
        new.split_inclusive('\n').collect(),
    );
    let lines = compare(&old, &new);
    let mut text = String::new();
    let mut start = 0;
    while let Some(first) = (start..lines.len()).find(|&at| !matches!(lines[at], Line::Same(_))) {
        // A hunk runs until more unchanged lines follow than two contexts hold.
        let mut end = first + 1;
        let mut last = first;
        while end < lines.len() && end - last <= 2 * CONTEXT {
            if !matches!(lines[end], Line::Same(_)) {
                last = end;
            }
            end += 1;
        }
        let from = first.saturating_sub(CONTEXT).max(start);
        let to = (last + 1 + CONTEXT).min(lines.len());
        let before = &lines[..from];
        let old_start = before
            .iter()
            .filter(|line| !matches!(line, Line::Added(_)))
            .count();
        let new_start = before
            .iter()
            .filter(|line| !matches!(line, Line::Removed(_)))
            .count();
        let hunk = &lines[from..to];
        let old_count = hunk
            .iter()
            .filter(|line| !matches!(line, Line::Added(_)))
            .count();
        let new_count = hunk
            .iter()
            .filter(|line| !matches!(line, Line::Removed(_)))
            .count();
        // An empty side starts at the line before it, as `diff -u` writes it.
        let position = |start: usize, count: usize| if count == 0 { start } else { start + 1 };
        text.push_str(&format!(
            "@@ -{},{old_count} +{},{new_count} @@\n",
            position(old_start, old_count),
            position(new_start, new_count)
        ));
        for line in hunk {
            let (sign, line) = match line {
                Line::Same(line) => (' ', line),
                Line::Removed(line) => ('-', line),
                Line::Added(line) => ('+', line),
            };
            text.push(sign);
            text.push_str(line);
            if !line.ends_with('\n') {
                text.push_str("\n\\ No newline at end of file\n");
            }
        }
        start = to;
    }
    text
}

fn compare<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Line<'a>> {
    let prefix = old
        .iter()
        .zip(new)
        .take_while(|(old, new)| old == new)
        .count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    let (old_middle, new_middle) = (
        &old[prefix..old.len() - suffix],
        &new[prefix..new.len() - suffix],
    );
    let mut lines: Vec<Line> = old[..prefix].iter().copied().map(Line::Same).collect();
    let (rows, columns) = (old_middle.len(), new_middle.len());
    if rows == 0 || columns == 0 || rows.saturating_mul(columns) > EXACT_CELLS {
        lines.extend(old_middle.iter().copied().map(Line::Removed));
        lines.extend(new_middle.iter().copied().map(Line::Added));
    } else {
        // Longest common subsequence, filled from the end so the walk runs forward.
        let width = columns + 1;
        let mut common = vec![0u32; (rows + 1) * width];
        // Each distinct line gets a number, so a cell compares two integers.
        let mut numbers = HashMap::new();
        let mut number = |lines: &[&'a str]| -> Vec<usize> {
            lines
                .iter()
                .map(|line| {
                    let next = numbers.len();
                    *numbers.entry(*line).or_insert(next)
                })
                .collect()
        };
        let (old_numbers, new_numbers) = (number(old_middle), number(new_middle));
        for row in (0..rows).rev() {
            for column in (0..columns).rev() {
                common[row * width + column] = if old_numbers[row] == new_numbers[column] {
                    common[(row + 1) * width + column + 1] + 1
                } else {
                    common[(row + 1) * width + column].max(common[row * width + column + 1])
                };
            }
        }
        let (mut row, mut column) = (0, 0);
        while row < rows && column < columns {
            if old_numbers[row] == new_numbers[column] {
                lines.push(Line::Same(old_middle[row]));
                row += 1;
                column += 1;
            } else if common[(row + 1) * width + column] >= common[row * width + column + 1] {
                lines.push(Line::Removed(old_middle[row]));
                row += 1;
            } else {
                lines.push(Line::Added(new_middle[column]));
                column += 1;
            }
        }
        lines.extend(old_middle[row..].iter().copied().map(Line::Removed));
        lines.extend(new_middle[column..].iter().copied().map(Line::Added));
    }
    lines.extend(old[old.len() - suffix..].iter().copied().map(Line::Same));
    lines
}

#[cfg(test)]
mod tests {
    use super::{Patches, patch};

    /// A status or output update repeats the edit and reuses its patch; only
    /// a changed text is compared again.
    #[test]
    fn a_repeated_edit_reuses_its_patch() {
        let patches = Patches::default();
        assert_eq!(patches.patch(0, "a\n", "b\n"), patch("a\n", "b\n"));
        // Marked, to see which later answers come from what was kept.
        patches.0.lock().unwrap().get_mut(&0).unwrap().1.push('!');
        for _ in 0..20 {
            assert!(patches.patch(0, "a\n", "b\n").ends_with('!'));
        }
        assert_eq!(patches.patch(1, "a\n", "b\n"), patch("a\n", "b\n"));
        assert_eq!(patches.patch(0, "a\n", "c\n"), patch("a\n", "c\n"));
        assert_eq!(patches.0.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_change_to_line_endings_is_visible() {
        assert_eq!(
            patch("a", "a\n"),
            "@@ -1,1 +1,1 @@\n-a\n\\ No newline at end of file\n+a\n"
        );
        assert_eq!(
            patch("a\n", "a"),
            "@@ -1,1 +1,1 @@\n-a\n+a\n\\ No newline at end of file\n"
        );
        assert_eq!(patch("a\n", "a\r\n"), "@@ -1,1 +1,1 @@\n-a\n+a\r\n");
        assert_eq!(patch("a", "a"), "");
    }

    #[test]
    fn a_changed_line_keeps_its_context_and_line_numbers() {
        let old = "a\nb\nc\nd\ne\nf\ng\nh\n";
        let new = "a\nb\nc\nd\nE\nf\ng\nh\n";
        assert_eq!(
            patch(old, new),
            "@@ -2,7 +2,7 @@\n b\n c\n d\n-e\n+E\n f\n g\n h\n"
        );
    }

    #[test]
    fn distant_changes_get_their_own_hunks() {
        let old: String = (1..=20).map(|n| format!("{n}\n")).collect();
        let new = old.replace("2\n3\n", "two\n3\n").replace("19\n", "");
        assert_eq!(
            patch(&old, &new),
            "@@ -1,5 +1,5 @@\n 1\n-2\n+two\n 3\n 4\n 5\n\
             @@ -16,5 +16,4 @@\n 16\n 17\n 18\n-19\n 20\n"
        );
    }

    #[test]
    fn added_and_removed_text_count_from_the_empty_side() {
        assert_eq!(patch("", "x\ny\n"), "@@ -0,0 +1,2 @@\n+x\n+y\n");
        assert_eq!(patch("x\n", ""), "@@ -1,1 +0,0 @@\n-x\n");
        assert_eq!(patch("same\n", "same\n"), "");
    }
}
