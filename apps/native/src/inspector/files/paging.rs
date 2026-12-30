//! Continue a directory snapshot or rebuild the requested pages once.
//! Never splice a new revision onto rows from the previous listing.
use super::*;

const CHANGED: &str = "The folder changed again. Retry to read it from the start.";
const LIMIT: &str = "Too many files are open. Collapse a folder to load more.";

struct Listing {
    replace: bool,
    rows: Vec<Row>,
}

async fn load(
    id: &str,
    more: &More,
    depth: usize,
    mut fetch: impl AsyncFnMut(ListWorkspaceDirectoryRequest) -> WorkspaceDirectoryPage,
) -> Result<Listing, String> {
    // The engine pages 250 entries at a time. Keep even malformed replies
    // bounded by the same read budget used when refreshing the tree.
    if !(2..=64).contains(&more.page) {
        return Err(LIMIT.into());
    }
    let mut replace = more.retry;
    let mut next = (!replace).then(|| more.clone());
    let mut rows = Vec::new();
    loop {
        let page = fetch(ListWorkspaceDirectoryRequest {
            session_id: id.into(),
            path: more.path.clone(),
            cursor: next.as_ref().map(|m| m.cursor.clone()),
        })
        .await;
        if page.session_id != id || page.path != more.path || page.workspace_binding != more.binding
        {
            return Err("The workspace changed. Refresh Files to read it again.".into());
        }
        if page.outcome == Outcome::StaleCursor
            || (page.outcome == Outcome::Ready
                && next.as_ref().is_some_and(|m| m.revision != page.revision))
        {
            if replace {
                return Err(CHANGED.into());
            }
            replace = true;
            next = None;
            continue;
        }
        let number = next.as_ref().map_or(1, |m| m.page);
        let (_, mut chunk) = checked_directory(page, id, &more.path, next.as_ref(), depth)?;
        if rows.len() + chunk.len() > TREE_LIMIT {
            return Err(LIMIT.into());
        }
        let continuation = chunk.last().and_then(|r| r.action.as_ref());
        match continuation {
            Some(Action::More(cursor)) if number < more.page => {
                next = Some(cursor.clone());
                chunk.pop();
                rows.extend(chunk);
            }
            _ => {
                rows.extend(chunk);
                return Ok(Listing { replace, rows });
            }
        }
    }
}

impl Page {
    fn install_listing(
        &mut self,
        index: usize,
        more: &More,
        listing: Listing,
    ) -> Result<(), String> {
        let depth = self.rows[index].depth;
        let start = if !listing.replace {
            index
        } else if more.path.is_empty() && depth == 0 {
            0
        } else {
            let parent = self.rows[..index]
                .iter()
                .rposition(|row| row.depth < depth)
                .ok_or(CHANGED)?;
            if !matches!(&self.rows[parent].action, Some(Action::Folder {path, expanded:true}) if path == &more.path)
            {
                return Err(CHANGED.into());
            }
            parent + 1
        };
        if self.rows.len() - (index + 1 - start) + listing.rows.len() > TREE_LIMIT {
            return Err(LIMIT.into());
        }
        // Only the changed branch is replaced. A child directory may have
        // been replaced at the same path, so never transplant its old rows.
        let offset = self.rows[start..index]
            .iter()
            .filter(|r| r.depth == depth)
            .count();
        let focus = start + offset.min(listing.rows.len().saturating_sub(1));
        self.rows.splice(start..=index, listing.rows);
        self.tree_focus = Some(focus);
        Ok(())
    }
}

impl Inspector {
    pub(in crate::inspector) fn load_more(
        &mut self,
        index: usize,
        more: More,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = &self.session else { return };
        let id = session.id.clone();
        let engine = self.engine.clone();
        let depth = self.screen.page.rows[index].depth;
        let request = more.clone();
        let work = async move {
            Ok(load(&id, &request, depth, async |query| {
                engine.read_workspace_directory(query).await
            })
            .await)
        };
        // run fences the session and generation, including collapse and tab changes.
        self.run(window, cx, work, move |view, result| {
            let page = &mut view.screen.page;
            if page.binding != more.binding
                || !matches!(page.rows.get(index).and_then(|row| row.action.as_ref()), Some(Action::More(current)) if current == &more)
            {
                return;
            }
            if let Err(error) = result.and_then(|listing| page.install_listing(index, &more, listing)) {
                page.rows[index].text = "Retry".into();
                page.rows[index].action = Some(Action::More(More { retry: true, ..more }));
                view.error = Some(error);
            } else if let Some(i) = page.tree_focus {
                view.screen.scroll.scroll_to_item(i, gpui::ScrollStrategy::Nearest);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::WorkspaceDirectoryEntry;

    fn page(name: &str, cursor: Option<&str>) -> WorkspaceDirectoryPage {
        WorkspaceDirectoryPage {
            session_id: "session".into(),
            path: "src".into(),
            workspace_binding: Some("bound".into()),
            revision: Some("new".into()),
            outcome: Outcome::Ready,
            entries: vec![WorkspaceDirectoryEntry {
                name: name.into(),
                path: format!("src/{name}"),
                kind: Kind::File,
                ignored: WorkspaceIgnoreState::Unknown,
            }],
            next_cursor: cursor.map(str::to_owned),
            total_known: None,
        }
    }

    fn request() -> More {
        More {
            path: "src".into(),
            cursor: "expired".into(),
            page: 2,
            retry: false,
            binding: Some("bound".into()),
            revision: Some("old".into()),
        }
    }

    #[tokio::test]
    async fn expired_cursor_replaces_only_its_branch_through_the_requested_page() {
        let more = request();
        let mut stale = page("obsolete", None);
        stale.outcome = Outcome::StaleCursor;
        stale.revision = None;
        let mut responses = [
            (Some("expired"), stale),
            (None, page("a", Some("second"))),
            (Some("second"), page("b", Some("third"))),
        ]
        .into_iter();
        let listing = load("session", &more, 1, async |request| {
            let (cursor, response) = responses.next().unwrap();
            assert_eq!(request.cursor.as_deref(), cursor);
            response
        })
        .await
        .unwrap();
        let mut tree = Page::new("Files");
        tree.rows = vec![
            Row::new("src", Style::Folder).action(Action::Folder {
                path: "src".into(),
                expanded: true,
            }),
            Row {
                depth: 1,
                ..Row::new("old", Style::File)
            },
            Row {
                depth: 1,
                ..Row::new("Load more", Style::Normal).action(Action::More(more.clone()))
            },
            Row::new("sibling", Style::File),
        ];
        tree.install_listing(2, &more, listing).unwrap();
        assert_eq!(
            tree.rows
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>(),
            ["src", "a", "b", "Load more", "sibling"]
        );
        assert_eq!(tree.tree_focus, Some(2));
        assert!(
            matches!(&tree.rows[3].action, Some(Action::More(m)) if m.cursor=="third" && m.page == 3)
        );
    }

    #[tokio::test]
    async fn a_second_change_stops_and_manual_retry_never_reuses_the_old_cursor() {
        let mut more = request();
        let mut calls = 0;
        let result = load("session", &more, 1, async |_| {
            calls += 1;
            assert!(calls <= 2);
            WorkspaceDirectoryPage {
                outcome: Outcome::StaleCursor,
                ..page("old", None)
            }
        })
        .await;
        assert_eq!(result.err().as_deref(), Some(CHANGED));
        assert_eq!(calls, 2);
        more.retry = true;
        let result = load("session", &more, 1, async |request| {
            assert!(request.cursor.is_none());
            WorkspaceDirectoryPage {
                workspace_binding: Some("replaced".into()),
                ..page("new", None)
            }
        })
        .await;
        assert!(result.is_err());
    }
}
