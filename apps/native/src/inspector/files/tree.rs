//! Reconstruct a bounded tree from fresh directory pages. A saved path is only
//! a hint: never request a child that its parent did not return this time.
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone)]
pub(in crate::inspector) struct TreeAnchor {
    expanded: HashSet<String>,
    counts: HashMap<String, usize>,
    pub(in crate::inspector) files: Vec<String>,
    focus: Option<String>,
    binding: Option<String>,
}

fn path(row: &Row) -> Option<&str> {
    match &row.action {
        Some(Action::Folder { path, .. } | Action::Open(Location::File { path, .. })) => Some(path),
        _ => None,
    }
}

impl TreeAnchor {
    pub(in crate::inspector) fn capture(page: &Page) -> Self {
        let mut anchor = Self {
            binding: page.binding.clone(),
            ..Default::default()
        };
        for (i, row) in page.rows.iter().enumerate() {
            let Some(name) = path(row) else {
                continue;
            };
            let parent = name.rsplit_once('/').map_or("", |(parent, _)| parent);
            *anchor.counts.entry(parent.to_owned()).or_default() += 1;
            if page.tree_focus == Some(i) {
                anchor.focus = Some(name.to_owned());
            }
            match row.action {
                Some(Action::Folder { expanded: true, .. }) => {
                    anchor.expanded.insert(name.to_owned());
                }
                Some(Action::Open(Location::File { .. })) => anchor.files.push(name.to_owned()),
                _ => {}
            }
        }
        anchor
    }
    fn restore_focus(&self, rows: &[Row]) -> Option<usize> {
        let mut target = self.focus.as_deref()?;
        loop {
            if let Some(i) = rows.iter().position(|row| path(row) == Some(target)) {
                return Some(i);
            }
            target = target.rsplit_once('/')?.0;
        }
    }
}

pub(in crate::inspector) async fn root(
    engine: Engine,
    id: String,
    anchor: TreeAnchor,
) -> Result<Page, String> {
    let mut page = Page::new("Workspace files");
    let (binding, mut rows) = directory(engine.clone(), id.clone(), String::new(), None, 0).await?;
    page.binding = Some(binding.clone());
    if anchor.binding.as_ref() == Some(&binding) {
        let mut i = 0;
        let mut loaded: HashMap<String, usize> = HashMap::new();
        let mut remaining = 64;
        while i < rows.len() {
            let row = &rows[i];
            if let Some(name) = path(row) {
                let parent = name.rsplit_once('/').map_or("", |(p, _)| p);
                *loaded.entry(parent.into()).or_default() += 1;
            }
            let (folder, more) = match &row.action {
                Some(Action::Folder { path, .. }) if anchor.expanded.contains(path) => {
                    (path.clone(), None)
                }
                Some(Action::More(m))
                    if loaded.get(&m.path).copied().unwrap_or(0)
                        < anchor.counts.get(&m.path).copied().unwrap_or(0) =>
                {
                    (m.path.clone(), Some(m.clone()))
                }
                _ => {
                    i += 1;
                    continue;
                }
            };
            if remaining == 0 {
                page.notice = "Some folders are collapsed. Open them to load more.".into();
                break;
            }
            remaining -= 1;
            let paging = more.is_some();
            let depth = row.depth + usize::from(!paging);
            let Ok((bound, children)) =
                directory(engine.clone(), id.clone(), folder.clone(), more, depth).await
            else {
                page.notice = "Some folders could not be refreshed. Open them to retry.".into();
                i += 1;
                continue;
            };
            if bound != binding {
                return Err("The workspace changed. Refresh Files to read it again.".into());
            }
            if rows.len() + children.len() - usize::from(paging) > TREE_LIMIT {
                page.notice = "Collapse a folder to load more files.".into();
                break;
            }
            if paging {
                rows.splice(i..=i, children);
            } else {
                rows[i].action = Some(Action::Folder {
                    path: folder,
                    expanded: true,
                });
                i += 1;
                rows.splice(i..i, children);
            }
        }
        page.tree_focus = anchor.restore_focus(&rows);
    }
    page.rows = rows;
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_tracks_paths_after_insertion_and_falls_back_to_the_closest_folder() {
        let parent = || {
            Row::new("src", Style::Folder).action(Action::Folder {
                path: "src".into(),
                expanded: true,
            })
        };
        let file = || {
            Row::new("file", Style::File).action(Action::Open(Location::File {
                path: "src/file".into(),
                line: None,
                column: None,
            }))
        };
        let mut page = Page::new("Files");
        page.rows = vec![parent(), file()];
        page.tree_focus = Some(1);
        let anchor = TreeAnchor::capture(&page);
        assert_eq!(
            anchor.restore_focus(&[Row::default(), parent(), file()]),
            Some(2)
        );
        assert_eq!(anchor.restore_focus(&[parent()]), Some(0));
        assert_eq!(anchor.restore_focus(&[]), None);
    }
}
