use super::{
    Action, Instant, LocalWorkspace, Location, Page, ReviewComment, Row, Style, Tab,
    WorkspaceFileChange, tabs, worker,
};
use bytebite_code_contracts::{
    WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceChangesData,
    WorkspacePatchAvailability as Availability,
};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, sync::Arc};

mod review;
pub(super) use review::Range;

impl super::Inspector {
    // The selected patch and the list behind Back share one Git read.
    pub(super) fn refresh_diff(
        &mut self,
        old: Arc<WorkspaceFileChange>,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(session) = &self.session else { return };
        let id = session.id.clone();
        let workspace = session.workspace.clone();
        let engine = self.engine.clone();
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        let read = async move {
            let list = load(engine, id, workspace, deadline, Read::List).await?;
            worker(move || {
                let selected = selected_diff(&list, &old);
                Ok((list, selected))
            })
            .await
        };
        self.run(window, cx, read, |view, (list, selected)| {
            if matches!(view.screen.location, Location::Root(Tab::Changes)) {
                view.install_page(list);
                return;
            }
            view.remember_changes(&list);
            if let Some(parent) = view.back.last_mut()
                && matches!(parent.location, Location::Root(Tab::Changes))
            {
                parent.page = list;
            }
            view.screen.release_wrapped();
            match selected {
                Ok((file, page)) => {
                    view.screen.location = Location::Diff(file);
                    view.install_page(page);
                }
                Err(message) => {
                    tabs::clear_body(&mut view.screen);
                    view.error = Some(message);
                }
            }
        });
        self.refreshing_diff = true;
    }

    /// The patch itself, which can hold more than the rows on screen.
    pub(super) fn copy_diff(&mut self, cx: &mut gpui::Context<Self>) {
        let Location::Diff(file) = &self.screen.location else {
            return;
        };
        let Some(patch) = file.patch.clone() else {
            return;
        };
        let copied = crate::clipboard::CopyIntent::begin(cx).write(patch, cx);
        let fade = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            });
        });
        self.copied = Some((copied.is_ok(), fade));
        cx.notify();
    }

    /// Switching sessions parks the editor with its original selection. Both
    /// that parked input and the visible one are volatile until added to a draft.
    pub fn pending_comments(
        &self,
        cx: &gpui::App,
    ) -> impl Iterator<Item = (gpui::EntityId, (gpui::SharedString, bool))> {
        self.editor
            .iter()
            .chain(self.suspended.values())
            .filter_map(move |editor| {
                let input = editor.input.read(cx);
                let text = input.value();
                let composing = input.is_composing();
                (!text.is_empty() || composing)
                    .then_some((editor.input.entity_id(), (text, composing)))
            })
    }
}

pub(super) enum Read {
    Summary,
    List,
}

pub(super) async fn load(
    engine: LocalWorkspace,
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
            WorkspaceChangesData::Ready { files, truncated } => Ok(list(files, truncated)),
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
        .map_err(|_| LocalWorkspace::WORKSPACE_CHANGES_TIMED_OUT.to_owned())?
        .map(|mut page| {
            page.changes_read_at = Some(Instant::now());
            page
        })
}

// Resolve from the very same snapshot that Back will expose. A path may
// occur twice when it has both staged and unstaged changes.
fn selected_diff(
    list: &Page,
    old: &WorkspaceFileChange,
) -> Result<(Arc<WorkspaceFileChange>, Page), String> {
    let file = list
        .rows
        .iter()
        .find_map(|row| match &row.action {
            Some(Action::Open(Location::Diff(file)))
                if file.path == old.path && file.layer == old.layer =>
            {
                Some(file)
            }
            _ => None,
        })
        .ok_or("This change is no longer available. Refresh Changes.")?;
    Ok((file.clone(), diff(file)?))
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

#[derive(Clone, Copy)]
pub(super) struct Point {
    section: u64,
    old: Option<u32>,
    next: Option<u32>,
    anchors: (u32, u32),
}

pub(super) struct Selection {
    pub path: String,
    pub layer: String,
    pub section: u64,
    pub label: String,
    pub diff: String,
    pub patch_id: [u8; 32],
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

    fn row(&mut self, line: &str, section: u64) -> Option<Row> {
        let (old, next) = (self.old, self.next);
        let anchors = self.anchors;
        let (style, old, next, numbers) = match line.as_bytes().first()? {
            b'+' if self.next_count > 0 && next > 0 => {
                self.next = next.checked_add(1)?;
                self.next_count -= 1;
                (
                    Style::Addition,
                    None,
                    Some(next),
                    format!("       {next:>5}"),
                )
            }
            b'-' if self.old_count > 0 && old > 0 => {
                self.old = old.checked_add(1)?;
                self.old_count -= 1;
                (Style::Deletion, Some(old), None, format!("{old:>5}       "))
            }
            b' ' if self.old_count > 0 && self.next_count > 0 && old > 0 && next > 0 => {
                self.old = old.checked_add(1)?;
                self.next = next.checked_add(1)?;
                self.old_count -= 1;
                self.next_count -= 1;
                self.anchors = (old, next);
                (
                    Style::Code,
                    Some(old),
                    Some(next),
                    format!("{old:>5}  {next:>5}"),
                )
            }
            _ => return None,
        };
        Some(
            Row::new(line, style)
                .note(numbers)
                .action(Action::Comment(Point {
                    section,
                    old,
                    next,
                    anchors,
                })),
        )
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
    page.patch_id = Some(Sha256::digest(patch).into());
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
            if let Some(row) = block.row(line, section) {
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

    #[gpui::test]
    fn copy_diff_takes_the_whole_patch(cx: &mut gpui::TestAppContext) {
        use crate::inspector::{Inspector, Screen};
        use gpui::AppContext;
        cx.update(gpui_component::init);
        let folder = tempfile::tempdir().unwrap();
        let engine = LocalWorkspace::fixture(folder.path());
        let patch = "diff --git a/file b/file\n@@ -0,0 +1 @@\n+new\n";
        let file = WorkspaceFileChange {
            path: "file".into(),
            layer: Layer::Untracked,
            change: Kind::Added,
            additions: 1,
            deletions: 0,
            availability: Availability::Ready,
            patch: Some(patch.into()),
            message: None,
        };
        let cx = cx.add_empty_window();
        let view = cx.update(|window, cx| cx.new(|cx| Inspector::new(engine, window, cx)));
        view.update(cx, |view, cx| {
            view.screen = Screen::new(Location::Diff(Arc::new(file)));
            view.copy_diff(cx);
            assert!(matches!(view.copied, Some((true, _))));
        });
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(text.as_deref(), Some(patch));
    }

    #[::core::prelude::v1::test]
    fn review_keeps_the_original_edit_anchor_across_deletions_and_separate_hunks() {
        let file=WorkspaceFileChange {path:"src/main.rs".into(),layer:Layer::Unstaged,change:Kind::Modified,additions:2,deletions:1,
            availability:Availability::Ready,patch:Some("diff --git a/file b/file\n@@ -10,2 +10,2 @@\n same\n-old\n+new\n@@ -40,0 +41 @@\n+another".into()),message:None};
        let page = diff(&file).unwrap();
        drop(file);
        let snapshot = |i: usize| page.excerpt(i).unwrap().diff;
        assert_eq!(snapshot(2), "@@ -11,1 +10,0 @@\n-old");
        assert_eq!(snapshot(3), "@@ -10,0 +11,1 @@\n+new");
        assert_eq!(snapshot(5), "@@ -40,0 +41,1 @@\n+another");
    }

    #[test]
    fn upward_range_quotes_only_displayed_hunks_and_freezes_before_refresh() {
        let mut file = WorkspaceFileChange {
            path: "src/main.rs".into(),
            layer: Layer::Staged,
            change: Kind::Modified,
            additions: 2,
            deletions: 1,
            availability: Availability::Ready,
            patch: Some("@@ -10,2 +10,2 @@\n same\n-old\n+new\n@@ -40,0 +41 @@\n+another".into()),
            message: None,
        };
        let mut page = diff(&file).unwrap();
        page.select_diff(5, false, true);
        page.select_diff(2, true, true);
        let quote = page.excerpt(2).unwrap();
        assert_eq!(quote.label, "−11–+41");
        assert!(quote.matches_page(&page));
        file.patch =
            Some("@@ -10,2 +10,2 @@\n same\n-old\n+edited\n@@ -40,0 +41 @@\n+another".into());
        let refreshed = diff(&file).unwrap();
        assert!(refreshed.diff_range.is_none());
        assert!(!quote.matches_page(&refreshed));
        let ReviewComment::Diff { diff, layer, .. } = quote.comment("Check this".into()) else {
            panic!()
        };
        assert_eq!(layer, "staged");
        assert_eq!(
            diff,
            "@@ -11,1 +11,1 @@\n-old\n+new\n@@ -40,0 +41,1 @@\n+another"
        );
    }

    #[test]
    fn review_rejects_cross_section_and_oversized_utf16_excerpts() {
        let file = WorkspaceFileChange {
            path: "link".into(),
            layer: Layer::Unstaged,
            change: Kind::Modified,
            additions: 2,
            deletions: 1,
            availability: Availability::Ready,
            patch: Some(format!(
                "@@ -1 +0,0 @@\n-old\ndiff --git a/link b/link\n@@ -0,0 +1,2 @@\n+ok\n+{}",
                "😀".repeat(16000)
            )),
            message: None,
        };
        let mut page = diff(&file).unwrap();
        page.select_diff(1, false, false);
        page.select_diff(3, true, false);
        assert!(page.excerpt(3).is_err());
        page.select_diff(3, false, false);
        assert_eq!(page.excerpt(3).unwrap().section, 1);
        page.select_diff(4, true, false);
        assert!(page.excerpt(4).is_err());
    }
}
