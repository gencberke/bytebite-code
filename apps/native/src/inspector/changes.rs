//! The workspace's current uncommitted changes, read from Git on request.
use super::{Instant, LocalWorkspace, Page, WorkspaceFileChange, worker};
use bytebite_code_contracts::{WorkspaceChangeLayer as Layer, WorkspaceChangesData};
use std::{collections::HashSet, sync::Arc};

mod comment;
mod panel;
mod patch;
mod review;
mod sections;
pub(super) use comment::{CommentEditor, DraftCheck, Shown};
pub use panel::change_counts;
pub(super) use sections::Sections;

/// The changed files of one read, by Git layer in the order shown.
#[derive(Default)]
pub(super) struct Listing {
    pub files: Vec<Arc<WorkspaceFileChange>>,
    pub truncated: bool,
    pub branch: Option<String>,
    /// Paths, counted once per read. A path can be listed in two layers.
    count: usize,
}

impl Listing {
    fn new(mut files: Vec<WorkspaceFileChange>, truncated: bool) -> Self {
        files.sort_by_key(|file| match file.layer {
            Layer::Conflict => 0,
            Layer::Staged => 1,
            Layer::Unstaged => 2,
            Layer::Untracked => 3,
        });
        let count = files
            .iter()
            .map(|file| &file.path)
            .collect::<HashSet<_>>()
            .len();
        Self {
            files: files.into_iter().map(Arc::new).collect(),
            truncated,
            branch: None,
            count,
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn label(&self) -> String {
        match (self.count(), self.truncated) {
            (0, false) => "No changes".into(),
            (0, true) => "Incomplete changes".into(),
            (count, truncated) => format!(
                "{}{count} {}",
                if truncated { "At least " } else { "" },
                if count == 1 { "file" } else { "files" }
            ),
        }
    }

    fn page(self) -> Page {
        let mut page = Page::new(self.label());
        if let Some((additions, deletions)) = self.totals().filter(|_| !self.files.is_empty()) {
            page.subtitle = format!("+{additions}   −{deletions}");
        }
        page.changes = self;
        page
    }
}

/// Stable across reads. A path can occur twice, staged and unstaged.
pub(super) fn file_id(file: &WorkspaceFileChange) -> String {
    format!("{}:{}", layer(&file.layer), file.path)
}

fn layer(layer: &Layer) -> &'static str {
    match layer {
        Layer::Conflict => "Conflict",
        Layer::Staged => "Staged",
        Layer::Unstaged => "Unstaged",
        Layer::Untracked => "Untracked",
    }
}

fn heading(of: &Layer) -> &'static str {
    match of {
        Layer::Conflict => "Conflicts",
        other => layer(other),
    }
}

impl super::Inspector {
    /// The patch itself, which can hold more than the rows on screen.
    fn copy_diff(&mut self, index: usize, cx: &mut gpui::Context<Self>) {
        let Some(file) = self.screen.page.changes.files.get(index) else {
            return;
        };
        let Some(patch) = file.patch.clone() else {
            return;
        };
        self.copy_confirmed(file_id(file), patch, cx);
    }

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
                let input = editor.read(cx).input().read(cx);
                let text = input.value();
                let composing = input.is_composing();
                (!text.is_empty() || composing)
                    .then_some((editor.read(cx).input().entity_id(), (text, composing)))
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
        let counts_only = matches!(read, Read::Summary);
        let snapshot = engine.read_workspace_changes_until(&id, deadline, counts_only)?;
        if snapshot.session_id != id || snapshot.workspace != workspace {
            return Err("The session workspace changed. Refresh to try again.".into());
        }
        match snapshot.data {
            WorkspaceChangesData::Ready { files, truncated } => {
                let mut listing = Listing::new(files, truncated);
                if !counts_only && !listing.files.is_empty() {
                    let control = engine.read_session_control(&id).ok();
                    listing.branch = control
                        .and_then(|control| control.checkout)
                        .map(|checkout| checkout.label)
                        .filter(|label| !label.trim().is_empty());
                }
                Ok(listing.page())
            }
            WorkspaceChangesData::NoGit => {
                let mut page = Page::new("No Git");
                page.message("This folder is not a Git repository.");
                Ok(page)
            }
            // Nothing to retry, so it reads as plainly as No Git.
            WorkspaceChangesData::PlatformUnavailable { message } => {
                let mut page = Page::new("Changes unavailable");
                page.message(message);
                Ok(page)
            }
            WorkspaceChangesData::Unavailable { message } => Err(message),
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

#[cfg(test)]
mod tests;
