use super::{
    Action, Engine, Instant, Location, Page, ReviewComment, Row, Style, WorkspaceFileChange, worker,
};
use bytebite_code_contracts::{
    WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceChangesData,
    WorkspacePatchAvailability as Availability,
};
use std::{collections::HashSet, sync::Arc};

pub(super) enum Read {
    Summary,
    List,
    Diff(Arc<WorkspaceFileChange>),
}

pub(super) async fn load(
    engine: Engine,
    id: String,
    workspace: String,
    deadline: Instant,
    read: Read,
) -> Result<Page, String> {
    let read = worker(move || {
        let snapshot =
            engine.read_workspace_changes_until(&id, deadline, matches!(read, Read::Summary))?;
        if snapshot.session_id != id || snapshot.workspace != workspace {
            return Err("The session workspace changed. Refresh to try again.".into());
        }
        match snapshot.data {
            WorkspaceChangesData::Ready { files, truncated } => {
                if let Read::Diff(old) = read {
                    let file = files
                        .iter()
                        .find(|f| f.path == old.path && f.layer == old.layer)
                        .ok_or("This change is no longer available. Refresh Changes.")?;
                    diff(file)
                } else {
                    Ok(list(files, truncated))
                }
            }
            WorkspaceChangesData::NoGit => {
                let mut page = Page::new("No Git");
                page.message("This workspace is not a Git repository.");
                Ok(page)
            }
            WorkspaceChangesData::Unavailable { message }
            | WorkspaceChangesData::PlatformUnavailable { message } => Err(message),
        }
    });
    tokio::time::timeout_at(deadline.into(), read)
        .await
        .map_err(|_| Engine::WORKSPACE_CHANGES_TIMED_OUT.to_owned())?
}

fn layer(layer: &Layer) -> &'static str {
    match layer {
        Layer::Conflict => "Conflict",
        Layer::Staged => "Staged",
        Layer::Unstaged => "Unstaged",
        Layer::Untracked => "Untracked",
    }
}

fn list(mut files: Vec<WorkspaceFileChange>, truncated: bool) -> Page {
    let count = files.iter().map(|f| &f.path).collect::<HashSet<_>>().len();
    let mut page = Page::new(match (count, truncated) {
        (0, false) => "No changes".into(),
        (0, true) => "Incomplete changes".into(),
        _ => format!(
            "{}{} {}",
            if truncated { "At least " } else { "" },
            count,
            if count == 1 { "file" } else { "files" }
        ),
    });
    if count == 0 && !truncated {
        page.message("There are no uncommitted changes.");
        return page;
    }
    if !truncated
        && files
            .iter()
            .all(|file| file.availability == Availability::Ready)
    {
        let additions: u64 = files.iter().map(|f| u64::from(f.additions)).sum();
        let deletions: u64 = files.iter().map(|f| u64::from(f.deletions)).sum();
        page.subtitle = format!("+{additions}   −{deletions}");
    }
    files.sort_by_key(|file| match file.layer {
        Layer::Conflict => 0,
        Layer::Staged => 1,
        Layer::Unstaged => 2,
        Layer::Untracked => 3,
    });
    let mut section = "";
    for file in files {
        let label = layer(&file.layer);
        if section != label {
            section = label;
            page.rows.push(Row::new(
                if section == "Conflict" {
                    "Conflicts"
                } else {
                    section
                },
                Style::Heading,
            ));
        }
        let style = if file.availability == Availability::Ready {
            Style::Change {
                additions: file.additions,
                deletions: file.deletions,
            }
        } else {
            Style::File
        };
        let mark = match file.change {
            Kind::Added => "A",
            Kind::Deleted => "D",
            Kind::Modified => "M",
        };
        page.rows.push(
            Row::new(file.path.clone(), style)
                .note(mark)
                .action(Action::Open(Location::Diff(Arc::new(file)))),
        );
    }
    if truncated {
        page.message("Only part of the workspace changes could be read.")
    }
    page
}

/// The captured line and both coordinates belong to the patch the user
/// actually reviewed, even after a refresh replaces that patch.
#[derive(Clone)]
pub(super) struct Selection {
    pub path: Arc<str>,
    layer: &'static str,
    section: u64,
    pub label: String,
    pub diff: String,
}

impl Selection {
    pub fn comment(&self, comment: String) -> ReviewComment {
        ReviewComment::Diff {
            path: self.path.to_string(),
            layer: self.layer.to_ascii_lowercase(),
            section_index: self.section,
            label: self.label.clone(),
            diff: self.diff.clone(),
            comment,
        }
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

    fn row(
        &mut self,
        line: &str,
        path: &Arc<str>,
        layer: &'static str,
        section: u64,
    ) -> Option<Row> {
        let (old, next) = (self.old, self.next);
        let anchors = self.anchors;
        let (style, label, header, numbers) = match line.as_bytes().first()? {
            b'+' if self.next_count > 0 && next > 0 => {
                self.next = next.checked_add(1)?;
                self.next_count -= 1;
                (
                    Style::Addition,
                    format!("+{next}"),
                    format!("@@ -{},0 +{next},1 @@", anchors.0),
                    format!("       {next:>5}"),
                )
            }
            b'-' if self.old_count > 0 && old > 0 => {
                self.old = old.checked_add(1)?;
                self.old_count -= 1;
                (
                    Style::Deletion,
                    format!("−{old}"),
                    format!("@@ -{old},1 +{},0 @@", anchors.1),
                    format!("{old:>5}       "),
                )
            }
            b' ' if self.old_count > 0 && self.next_count > 0 && old > 0 && next > 0 => {
                self.old = old.checked_add(1)?;
                self.next = next.checked_add(1)?;
                self.old_count -= 1;
                self.next_count -= 1;
                self.anchors = (old, next);
                (
                    Style::Code,
                    next.to_string(),
                    format!("@@ -{old},1 +{next},1 @@"),
                    format!("{old:>5}  {next:>5}"),
                )
            }
            _ => return None,
        };
        let mut row = Row::new(line, style).note(numbers);
        let diff = format!("{header}\n{line}");
        if diff.encode_utf16().count() <= 32_000
            && path.encode_utf16().count() <= 2048
            && !path.contains(['\n', '\r', '\0'])
        {
            row.action = Some(Action::Comment(Selection {
                path: path.clone(),
                layer,
                section,
                label,
                diff,
            }));
        }
        Some(row)
    }
}

pub(super) fn diff(file: &WorkspaceFileChange) -> Result<Page, String> {
    let mut page = Page::new(&file.path);
    let layer = layer(&file.layer);
    page.subtitle = layer.into();
    if file.change != Kind::Deleted {
        page.file = Some(file.path.clone())
    }
    let Some(patch) = file.patch.as_deref() else {
        page.message(file.message.as_deref().unwrap_or(match file.availability {
            Availability::Binary => "Binary file",
            Availability::Large => "This change is too large to preview.",
            Availability::Conflict => "Resolve this conflict in your editor.",
            Availability::Metadata => "Only file metadata changed.",
            _ => "No diff preview available.",
        }));
        return Ok(page);
    };
    page.code = true;
    let path: Arc<str> = file.path.as_str().into();
    let mut hunk = None;
    let mut section = 0;
    let mut has_hunk = false;
    for line in patch.split_terminator('\n') {
        if page.rows.len() >= 20_000 {
            page.message("Only the first 20,000 diff rows are shown.");
            break;
        }
        if line.starts_with("diff --git ") {
            if has_hunk {
                section += 1;
                has_hunk = false;
            }
            hunk = None;
        } else if line.starts_with("@@ ") {
            hunk = Some(Hunk::parse(line).ok_or("This diff has an invalid hunk header.")?);
            has_hunk = true;
            page.rows.push(Row::new(line, Style::Hunk));
        } else if let Some(block) = &mut hunk {
            if line.starts_with("\\ ") {
                page.rows.push(Row::new(line, Style::Muted));
                continue;
            }
            if let Some(row) = block.row(line, &path, layer, section) {
                page.rows.push(row);
            } else {
                return Err("The patch could not be read safely. Refresh Changes.".into());
            }
        }
    }
    if page.rows.is_empty() {
        page.message("No text changes to show.")
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn review_keeps_the_original_edit_anchor_across_deletions_and_separate_hunks() {
        let file=WorkspaceFileChange {path:"src/main.rs".into(),layer:Layer::Unstaged,change:Kind::Modified,additions:2,deletions:1,
            availability:Availability::Ready,patch:Some("diff --git a/file b/file\n@@ -10,2 +10,2 @@\n same\n-old\n+new\n@@ -40,0 +41 @@\n+another".into()),message:None};
        let rows = diff(&file).unwrap().rows;
        drop(file);
        let snapshot = |i: usize| match &rows[i].action {
            Some(Action::Comment(selection)) => selection.diff.clone(),
            _ => panic!("missing comment target"),
        };
        assert_eq!(snapshot(2), "@@ -11,1 +10,0 @@\n-old");
        assert_eq!(snapshot(3), "@@ -10,0 +11,1 @@\n+new");
        assert_eq!(snapshot(5), "@@ -40,0 +41,1 @@\n+another");
    }
}
