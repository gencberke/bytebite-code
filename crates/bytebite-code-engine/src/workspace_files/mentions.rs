use super::*;
use WorkspaceDirectoryEntryKind as Kind;
use bytebite_code_checkpoint::workspace_tree::walk_directory;

impl Engine {
    fn mention_binding(&self, session: Option<&str>) -> Option<Binding> {
        if let Some(id) = session {
            return self.workspace_read_binding(id);
        }
        let state = self.0.lock_state().ok()?;
        let draft = state.draft.as_ref()?;
        Some(Binding {
            epoch: state.epoch.clone(),
            root: draft
                .launch_workspace
                .clone()
                .unwrap_or_else(|| draft.workspace.clone()),
        })
    }

    /// The renderer can reject a stale target, never authorize a path.
    pub async fn read_workspace_mentions(
        &self,
        session_id: Option<String>,
        workspace: String,
    ) -> Option<WorkspaceMentionIndex> {
        let binding = self.mention_binding(session_id.as_deref())?;
        if workspace.is_empty() || binding.root != workspace {
            return None;
        }
        let stop = tokio::time::Instant::now() + DEADLINE;
        let owner = session_id.clone();
        let result = self
            .workspace_read(
                session_id.clone().unwrap_or_default(),
                workspace.clone(),
                stop,
                move |engine, deadline| {
                    let path = Path::new(&workspace);
                    let root = match owner {
                        Some(id) => engine.0.workspace_reads.open(&id, path),
                        None => OpenWorkspace::open(path),
                    }
                    .ok()?;
                    collect(&root, deadline).ok()
                },
            )
            .await
            .ok()?;
        if self.mention_binding(session_id.as_deref())? != binding {
            return None;
        }
        result
    }
}

// Breadth first, so one generated subtree cannot starve the workspace root.
// Batch ignore checks by depth. Reopening every directory through the root
// keeps symlinks and Windows reparse points out of the walk.
fn collect(
    root: &OpenWorkspace,
    deadline: Instant,
) -> Result<WorkspaceMentionIndex, WorkspaceEntryError> {
    const MAX_PATHS: usize = 50_000;
    const MAX_BYTES: usize = 4 * 1024 * 1024;
    let mut result = WorkspaceMentionIndex::default();
    let mut level = vec![String::new()];
    let mut bytes = 0;
    let mut count = 0;
    let git = root.entry(Path::new(""), true)?.has_child(".git")?;
    while !level.is_empty() {
        let mut children = Vec::new();
        for folder in level.drain(..) {
            if Instant::now() >= deadline {
                return Err(WorkspaceEntryError::TimedOut);
            }
            let path = Path::new(&folder);
            let directory = match root.entry(path, true) {
                Ok(entry) => entry,
                Err(error) if folder.is_empty() => return Err(error),
                Err(_) => {
                    result.partial = true;
                    continue;
                }
            };
            let start = children.len();
            let walked = walk_directory(&directory, deadline, |name, kind| {
                if !matches!(kind, Kind::Directory | Kind::File) || name.contains(['\r', '\n']) {
                    return Ok(());
                }
                let child = if folder.is_empty() {
                    name.to_owned()
                } else {
                    format!("{folder}/{name}")
                };
                count += 1;
                bytes += child.len();
                if count > MAX_PATHS || bytes > MAX_BYTES {
                    return Err(WorkspaceEntryError::Limit);
                }
                children.push((child, kind == Kind::Directory));
                Ok(())
            });
            if root.verify_entry(path, true, &directory).is_err() {
                children.truncate(start);
                result.partial = true;
            }
            match walked {
                Ok(()) => {}
                Err(WorkspaceEntryError::Limit) => {
                    result.partial = true;
                    break;
                }
                Err(error) if folder.is_empty() => return Err(error),
                Err(_) => result.partial = true,
            }
        }
        children.sort_unstable();
        let ignored = if git {
            root.git_marks("", children.iter().cloned(), deadline)
                .ok()
                .and_then(|marks| marks.ignored)
                .ok_or(WorkspaceEntryError::Io)?
        } else {
            Default::default()
        };
        for (child, directory) in children {
            if ignored.contains(&child) {
                continue;
            }
            if directory {
                level.push(child.clone());
                result.folders.push(child);
            } else {
                result.files.push(child);
            }
        }
        if count > MAX_PATHS || bytes > MAX_BYTES {
            break;
        }
    }
    root.verify()?;
    Ok(result)
}
