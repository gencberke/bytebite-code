//! What the workspace holds that is not committed, read from Git on request.
//! Each path is listed once, whatever part of its change is staged.
use super::{Inspector, Instant, LocalWorkspace, worker};
use crate::theme::Palette;
use bytebite_code_contracts::{
    WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceChangesData,
    WorkspaceFileChange, WorkspacePatchAvailability as Availability,
};
use gpui::{Div, div, prelude::*, px};
use std::collections::{BTreeMap, HashSet};

mod comment;
mod patch;
pub(super) use comment::{CommentEditor, DraftCheck, Place};
pub(super) use patch::{Tone, parse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Staged {
    No,
    Partly,
    Yes,
}

pub(super) struct ChangedFile {
    pub path: String,
    pub change: Kind,
    pub staged: Staged,
    /// Added and removed lines, where Git can count them.
    pub lines: Option<(u32, u32)>,
    /// Stands for the counts that are missing, and says why.
    pub reason: Option<(&'static str, String)>,
}

impl ChangedFile {
    pub fn letter(&self) -> &'static str {
        match self.change {
            Kind::Added => "A",
            Kind::Modified => "M",
            Kind::Deleted => "D",
        }
    }

    pub fn word(&self) -> &'static str {
        match self.change {
            Kind::Added => "Added",
            Kind::Modified => "Modified",
            Kind::Deleted => "Deleted",
        }
    }
}

impl From<WorkspaceFileChange> for ChangedFile {
    fn from(file: WorkspaceFileChange) -> Self {
        let word = match file.availability {
            Availability::Ready => None,
            Availability::Binary => Some("Binary"),
            Availability::Large => Some("Large"),
            Availability::Conflict => Some("Conflict"),
            Availability::Unsupported => Some("Not shown"),
            Availability::Metadata => Some("No lines"),
        };
        Self {
            path: file.path,
            change: file.change,
            staged: match file.layer {
                Layer::Staged => Staged::Yes,
                _ => Staged::No,
            },
            lines: word.is_none().then_some((file.additions, file.deletions)),
            reason: word.map(|word| (word, file.message.unwrap_or_default())),
        }
    }
}

/// The changed files of one read, in the order Files lists them.
#[derive(Default)]
pub(super) struct Listing {
    pub files: Vec<ChangedFile>,
    /// Git listed more than one read takes.
    pub truncated: bool,
    /// Why this workspace has no list at all.
    pub missing: Option<(&'static str, String)>,
    /// Where a path is in `files`. Folders find what is below them in it.
    places: BTreeMap<String, usize>,
    read_at: Option<Instant>,
}

impl Listing {
    pub fn new(
        files: Vec<WorkspaceFileChange>,
        partly_staged: HashSet<String>,
        truncated: bool,
    ) -> Self {
        let mut files: Vec<_> = files.into_iter().map(ChangedFile::from).collect();
        for file in &mut files {
            if partly_staged.contains(&file.path) {
                file.staged = Staged::Partly;
            }
        }
        // Folder by folder, and the workspace's own files after them.
        files.sort_by(|a, b| {
            let key = |file: &ChangedFile| {
                let folder = super::names::split_path(&file.path).0.to_owned();
                (folder.is_empty(), folder)
            };
            key(a).cmp(&key(b)).then_with(|| a.path.cmp(&b.path))
        });
        let places = (files.iter().enumerate())
            .map(|(at, file)| (file.path.clone(), at))
            .collect();
        Self {
            files,
            truncated,
            missing: None,
            places,
            read_at: Some(Instant::now()),
        }
    }

    fn missing(title: &'static str, reason: String) -> Self {
        Self {
            missing: Some((title, reason)),
            read_at: Some(Instant::now()),
            ..Default::default()
        }
    }

    pub fn recent(&self) -> bool {
        self.read_at
            .is_some_and(|read| read.elapsed() < Inspector::CHANGES_FRESH_FOR)
    }

    pub fn place(&self, path: &str) -> Option<usize> {
        self.places.get(path).copied()
    }

    pub fn file(&self, path: &str) -> Option<&ChangedFile> {
        self.files.get(self.place(path)?)
    }

    /// Whether anything below this folder changed, deleted files included.
    pub fn below(&self, folder: &str) -> bool {
        let prefix = format!("{folder}/");
        self.places
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(path, _)| path.starts_with(&prefix))
    }

    pub fn label(&self) -> String {
        if let Some((title, _)) = self.missing {
            return title.into();
        }
        match (self.files.len(), self.truncated) {
            (0, false) => "No changes".into(),
            (0, true) => "Incomplete changes".into(),
            (count, truncated) => format!(
                "{}{count} {}",
                if truncated { "At least " } else { "" },
                if count == 1 { "file" } else { "files" }
            ),
        }
    }

    /// Totals of a complete read. Unknown counts must not read as zero.
    pub fn totals(&self) -> Option<(u64, u64)> {
        if self.truncated || self.missing.is_some() {
            return None;
        }
        self.files.iter().try_fold((0, 0), |(more, less), file| {
            let (added, removed) = file.lines?;
            Some((more + u64::from(added), less + u64::from(removed)))
        })
    }
}

/// "+12 −3" in the diff colors. A zero side is left out.
pub fn change_counts(additions: u64, deletions: u64, p: Palette) -> Div {
    let side = |sign, count: u64, color| {
        (count > 0).then(|| div().text_color(color).child(format!("{sign}{count}")))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .text_size(px((p.ui_size - 2.).max(10.)))
        .children(side("+", additions, p.diff_added()))
        .children(side("−", deletions, p.diff_removed()))
}

/// How one file differs from the last commit.
#[derive(Clone, PartialEq)]
pub(super) struct FileChange {
    pub additions: u32,
    pub deletions: u32,
    pub patch: String,
}

fn snapshot(
    engine: &LocalWorkspace,
    id: &str,
    workspace: &str,
    path: Option<&str>,
    deadline: Instant,
) -> Result<(WorkspaceChangesData, HashSet<String>), String> {
    let (snapshot, partly) = engine.read_uncommitted_changes_until(id, path, deadline)?;
    if snapshot.session_id != id || snapshot.workspace != workspace {
        return Err("The session workspace changed. Refresh to try again.".into());
    }
    Ok((snapshot.data, partly))
}

async fn within<T: Send + 'static>(
    deadline: Instant,
    read: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::time::timeout_at(deadline.into(), worker(read))
        .await
        .map_err(|_| LocalWorkspace::WORKSPACE_CHANGES_TIMED_OUT.to_owned())?
}

pub(super) async fn load(
    engine: LocalWorkspace,
    id: String,
    workspace: String,
    deadline: Instant,
) -> Result<Listing, String> {
    within(deadline, move || {
        let (data, partly) = snapshot(&engine, &id, &workspace, None, deadline)?;
        match data {
            WorkspaceChangesData::Ready { files, truncated } => {
                Ok(Listing::new(files, partly, truncated))
            }
            WorkspaceChangesData::NoGit => Ok(Listing::missing(
                "No Git",
                "This folder is not a Git repository.".into(),
            )),
            // Nothing to retry, so it reads as plainly as No Git.
            WorkspaceChangesData::PlatformUnavailable { message } => {
                Ok(Listing::missing("Changes unavailable", message))
            }
            WorkspaceChangesData::Unavailable { message } => Err(message),
        }
    })
    .await
}

/// None for a file without changed lines.
pub(super) async fn read_file(
    engine: LocalWorkspace,
    id: String,
    workspace: String,
    path: String,
) -> Result<Option<FileChange>, String> {
    let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
    within(deadline, move || {
        let (data, _) = snapshot(&engine, &id, &workspace, Some(&path), deadline)?;
        let WorkspaceChangesData::Ready { files, .. } = data else {
            return Ok(None);
        };
        Ok(files.into_iter().next().and_then(|file| {
            Some(FileChange {
                additions: file.additions,
                deletions: file.deletions,
                patch: file.patch?,
            })
        }))
    })
    .await
}

impl Inspector {
    /// Copies, and says so on the button named by `id` for a moment.
    pub(super) fn copy_confirmed(
        &mut self,
        id: String,
        text: String,
        cx: &mut gpui::Context<Self>,
    ) {
        let copied = crate::clipboard::CopyIntent::begin(cx).write(text, cx);
        let fade = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            });
        });
        self.copied = Some((id, copied.is_ok(), fade));
        cx.notify();
    }

    /// Switching sessions parks the editor with its lines. Both that parked
    /// input and the visible one are volatile until added to a draft.
    pub fn pending_comments(
        &self,
        cx: &gpui::App,
    ) -> impl Iterator<Item = (gpui::EntityId, (gpui::SharedString, bool))> {
        self.editor
            .iter()
            .chain(self.suspended.values())
            .filter_map(move |editor| {
                let input = editor.read(cx).input().read(cx);
                let text = input.value();
                let composing = input.is_composing();
                (!text.is_empty() || composing)
                    .then_some((editor.read(cx).input().entity_id(), (text, composing)))
            })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn file(path: &str, layer: Layer, change: Kind) -> WorkspaceFileChange {
        WorkspaceFileChange {
            path: path.into(),
            layer,
            change,
            additions: 2,
            deletions: 1,
            availability: Availability::Ready,
            patch: None,
            message: None,
        }
    }

    pub(in crate::inspector) fn listing(paths: &[&str]) -> Listing {
        let files = paths.iter();
        list(
            files
                .map(|path| file(path, Layer::Unstaged, Kind::Modified))
                .collect(),
            false,
        )
    }

    #[cfg(target_os = "macos")]
    pub(in crate::inspector) fn listing_of(files: &[(&str, Kind, u32, u32)]) -> Listing {
        let files = files.iter().map(|(path, change, additions, deletions)| {
            let (additions, deletions) = (*additions, *deletions);
            WorkspaceFileChange {
                additions,
                deletions,
                ..file(path, Layer::Unstaged, change.clone())
            }
        });
        list(files.collect(), false)
    }

    fn list(files: Vec<WorkspaceFileChange>, truncated: bool) -> Listing {
        Listing::new(files, ["new".to_owned()].into(), truncated)
    }

    #[test]
    fn files_stand_under_their_folder_and_the_root_comes_last() {
        let files = vec![
            file("a.rs", Layer::Staged, Kind::Modified),
            file("new", Layer::Untracked, Kind::Modified),
            file("src/gone.rs", Layer::Unstaged, Kind::Deleted),
            file("src/ui/a.rs", Layer::Staged, Kind::Added),
            file("src/z.rs", Layer::Unstaged, Kind::Modified),
        ];
        let listing = list(files, false);
        let rows: Vec<_> = (listing.files.iter())
            .map(|file| (file.path.as_str(), file.letter(), file.staged))
            .collect();
        assert_eq!(
            rows,
            [
                ("src/gone.rs", "D", Staged::No),
                ("src/z.rs", "M", Staged::No),
                ("src/ui/a.rs", "A", Staged::Yes),
                ("a.rs", "M", Staged::Yes),
                ("new", "M", Staged::Partly),
            ]
        );
        assert!(listing.below("src") && listing.below("src/ui") && !listing.below("sr"));
        assert_eq!(listing.label(), "5 files");
    }

    #[test]
    fn a_count_that_is_not_known_never_reads_as_zero() {
        let mut binary = file("a.png", Layer::Unstaged, Kind::Modified);
        binary.availability = Availability::Binary;
        let known = || file("b", Layer::Unstaged, Kind::Modified);
        assert_eq!(list(vec![known()], false).totals(), Some((2, 1)));
        assert_eq!(list(vec![known()], true).totals(), None);
        let listing = list(vec![known(), binary], false);
        assert_eq!(listing.totals(), None);
        assert_eq!(
            listing.file("a.png").unwrap().reason.as_ref().unwrap().0,
            "Binary"
        );
    }
}
