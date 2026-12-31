//! Read status independently so a slow Git query never delays browsing.
use super::*;
use bytebite_code_contracts::{
    WorkspaceChangeKind as Change, WorkspaceChangeLayer as Layer, WorkspaceChangesData,
    WorkspaceFileChange,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(in crate::inspector) struct GitMarks(BTreeMap<String, Option<&'static str>>, Option<Instant>);

impl GitMarks {
    pub(in crate::inspector) fn from_changes(files: Vec<WorkspaceFileChange>) -> Self {
        let mut marks = Self::default();
        for file in files {
            // Deleted descendants still mark a folder. A staged deletion
            // must never mask a replacement on the working tree.
            let mark = marks.0.entry(file.path).or_default();
            if file.change != Change::Deleted {
                *mark = Some(if file.layer == Layer::Untracked {
                    "U"
                } else if file.change == Change::Added {
                    "A"
                } else {
                    "M"
                });
            }
        }
        marks.1 = Some(Instant::now());
        marks
    }

    pub(in crate::inspector) fn recent(&self) -> bool {
        self.1
            .is_some_and(|read| read.elapsed() < Inspector::CHANGES_FRESH_FOR)
    }

    pub(in crate::inspector) fn mark(&self, row: &Row) -> Option<&'static str> {
        match &row.action {
            _ if matches!(row.style, Style::Deleted) => Some("D"),
            Some(Action::Open(Location::File { path, .. })) => self.0.get(path).copied().flatten(),
            Some(Action::Folder { path, .. }) => {
                let prefix = format!("{path}/");
                self.0
                    .range(prefix.clone()..)
                    .next()
                    .filter(|(key, _)| key.starts_with(&prefix))
                    .map(|_| "•")
            }
            _ => None,
        }
    }
}

impl Inspector {
    pub(in crate::inspector) fn read_git_marks(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let id = session.id.clone();
        let workspace = session.workspace.clone();
        let engine = self.engine.clone();
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        // A new root read drops this task. Expansion and pagination keep
        // the current snapshot and look up marks as rows become visible.
        self.git_read = Some(cx.spawn(async move |this, cx| {
            let result = worker(move || {
                let snapshot = engine.read_workspace_changes_until(&id, deadline, true)?;
                if snapshot.session_id == id
                    && snapshot.workspace == workspace
                    && let WorkspaceChangesData::Ready { files, .. } = snapshot.data
                {
                    return Ok(GitMarks::from_changes(files));
                }
                Ok(GitMarks::default())
            })
            .await;
            if let Ok(marks) = result {
                let _ = this.update(cx, |view, cx| {
                    if view.visible
                        && matches!(
                            view.screen.location,
                            Location::Root(crate::inspector::Tab::Files)
                        )
                    {
                        view.screen.page.git_marks = marks;
                        cx.notify();
                    }
                });
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_ancestors_include_deletions_and_recreated_files_keep_their_present_mark() {
        let file = |path: &str, change, layer| WorkspaceFileChange {
            path: path.into(),
            change,
            layer,
            additions: 0,
            deletions: 0,
            availability: bytebite_code_contracts::WorkspacePatchAvailability::Ready,
            patch: None,
            message: None,
        };
        let marks = GitMarks::from_changes(vec![
            file("src/sub/gone", Change::Deleted, Layer::Unstaged),
            file("new", Change::Added, Layer::Untracked),
            file("new", Change::Deleted, Layer::Staged),
            file("added", Change::Added, Layer::Staged),
            file("modified", Change::Modified, Layer::Unstaged),
        ]);
        let folder = |path: &str| {
            Row::default().action(Action::Folder {
                path: path.into(),
                expanded: false,
            })
        };
        let present = |path: &str| {
            Row::default().action(Action::Open(Location::File {
                path: path.into(),
                line: None,
                end_line: None,
                column: None,
            }))
        };
        assert_eq!(marks.mark(&folder("src")), Some("•"));
        assert_eq!(marks.mark(&folder("src/sub")), Some("•"));
        assert_eq!(marks.mark(&folder("sr")), None);
        assert_eq!(marks.mark(&present("src/sub/gone")), None);
        assert_eq!(marks.mark(&present("new")), Some("U"));
        assert_eq!(marks.mark(&present("modified")), Some("M"));
        assert_eq!(marks.mark(&present("added")), Some("A"));
    }
}
