//! Counts the lines that an edit added and removed from what its provider sent.
use bytebite_code_contracts::{ChangedLines, FileChange};

/// None without a file, or when one of them has no lines to count.
pub(super) fn of(changes: &[FileChange]) -> Option<ChangedLines> {
    let mut total = (!changes.is_empty()).then(ChangedLines::default)?;
    for change in changes {
        let lines = of_file(change)?;
        total.additions = total.additions.checked_add(lines.additions)?;
        total.deletions = total.deletions.checked_add(lines.deletions)?;
    }
    Some(total)
}

fn of_file(change: &FileChange) -> Option<ChangedLines> {
    // A new and a deleted file come whole, an update as a patch.
    let whole = || u32::try_from(change.diff.lines().count()).ok();
    match change.change.as_str() {
        "add" => Some(ChangedLines {
            additions: whole()?,
            deletions: 0,
        }),
        "delete" => Some(ChangedLines {
            additions: 0,
            deletions: whole()?,
        }),
        _ => of_patch(&change.diff),
    }
}

/// The lengths in a hunk's header say which lines are its own, so that a file
/// header or a provider's note never counts as a changed line. A hunk that is cut
/// short leaves the count unknown.
fn of_patch(patch: &str) -> Option<ChangedLines> {
    let mut lines = ChangedLines::default();
    let (mut old, mut new) = (0u32, 0u32);
    let mut read = false;
    for line in patch.split_terminator('\n') {
        if old == 0 && new == 0 {
            if let Some(rest) = hunk(line) {
                (old, new) = rest;
                read = true;
            }
            continue;
        }
        match line.as_bytes().first() {
            Some(b'+') if new > 0 => {
                lines.additions += 1;
                new -= 1;
            }
            Some(b'-') if old > 0 => {
                lines.deletions += 1;
                old -= 1;
            }
            // Some patches drop the space of an empty line that stays.
            Some(b' ') | None if old > 0 && new > 0 => (old, new) = (old - 1, new - 1),
            // Git's note that the line above has no newline.
            Some(b'\\') => {}
            _ => return None,
        }
    }
    (read && old == 0 && new == 0).then_some(lines)
}

fn hunk(line: &str) -> Option<(u32, u32)> {
    let (header, _) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = header.split_once(" +")?;
    let count = |side: &str| match side.split_once(',') {
        Some((_, count)) => count.parse().ok(),
        None => Some(1),
    };
    Some((count(old)?, count(new)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_come_from_every_file_or_are_not_known() {
        let change = |kind: &str, diff: &str| FileChange {
            path: "a".into(),
            change: kind.into(),
            diff: diff.into(),
        };
        let edit = "--- a\n+++ b\n@@ -1,2 +1,3 @@\n same\n--- old\n+++ new\n+more\n\\ No newline\n";
        let new = change("add", "one\n+two\n");
        let counted = |lines: Option<ChangedLines>| lines.map(|l| (l.additions, l.deletions));
        assert_eq!(counted(of(&[change("update", edit)])), Some((2, 1)));
        assert_eq!(
            counted(of(&[new.clone(), change("delete", "x")])),
            Some((2, 1))
        );
        assert_eq!(of(&[new, change("update", "")]), None);
        assert_eq!(of(&[]), None);
        for cut in [
            "@@ -1,2 +1,2 @@\n-old\n+new\n",
            "@@ -1,2 +1,2 @@\n-old\n+new\n@@ -9 +9 @@\n-x\n+y\n",
        ] {
            assert_eq!(of(&[change("update", cut)]), None);
        }
    }
}
