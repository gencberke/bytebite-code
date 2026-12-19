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
                    // Leave time for Git process cleanup, the workspace identity
                    // check and the reply before workspace_read stops waiting.
                    let until = deadline.checked_sub(Duration::from_millis(250))?;
                    collect(&root, until, Instant::now).ok()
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
    mut now: impl FnMut() -> Instant,
) -> Result<WorkspaceMentionIndex, WorkspaceEntryError> {
    const MAX_PATHS: usize = 50_000;
    const MAX_BYTES: usize = 4 * 1024 * 1024;
    let mut result = WorkspaceMentionIndex::default();
    let mut level = vec![String::new()];
    let mut bytes = 0;
    let mut count = 0;
    let git = root.entry(Path::new(""), true)?.has_child(".git")?;
    while !level.is_empty() {
        let at_root = level[0].is_empty();
        let mut children = Vec::new();
        for folder in level.drain(..) {
            if now() >= deadline {
                if at_root {
                    return Err(WorkspaceEntryError::TimedOut);
                }
                result.partial = true;
                break;
            }
            let path = Path::new(&folder);
            let directory = match root.entry(path, true) {
                Ok(entry) => entry,
                Err(error) if at_root => return Err(error),
                Err(_) => {
                    result.partial = true;
                    continue;
                }
            };
            // Ignore decisions from the outer repository do not apply inside
            // another worktree. Keep its folder, never suggest its contents.
            if !at_root && !matches!(directory.has_child(".git"), Ok(false)) {
                result.partial = true;
                continue;
            }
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
            if let Err(error) = root.verify_entry(path, true, &directory) {
                if at_root {
                    return Err(error);
                }
                children.truncate(start);
                result.partial = true;
            }
            match walked {
                Ok(()) => {}
                Err(WorkspaceEntryError::Limit) => {
                    result.partial = true;
                    break;
                }
                Err(error) if at_root => return Err(error),
                Err(WorkspaceEntryError::TimedOut) => {
                    result.partial = true;
                    break;
                }
                Err(_) => result.partial = true,
            }
        }
        if git && !at_root && now() >= deadline {
            result.partial = true;
            break;
        }
        children.sort_unstable();
        let ignored = if git {
            // Each depth is one ignore batch. On expiry keep only earlier,
            // classified batches. A failed root check never yields a list.
            let marks = root
                .git_marks("", children.iter().cloned(), deadline)
                .ok()
                .and_then(|marks| marks.ignored);
            match marks {
                Some(ignored) => ignored,
                None if !at_root && now() >= deadline => {
                    result.partial = true;
                    break;
                }
                None => return Err(WorkspaceEntryError::Io),
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn mention_timeout_preserves_only_verified_git_batches() {
        let temp = tempfile::tempdir().unwrap();
        let path = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        assert!(
            Command::new("git")
                .current_dir(&path)
                .args(["init", "-q"])
                .status()
                .unwrap()
                .success()
        );
        fs::write(path.join(".gitignore"), "*.tmp\n").unwrap();
        fs::write(path.join("visible"), "").unwrap();
        fs::write(path.join("hidden.tmp"), "").unwrap();
        fs::create_dir(path.join("src")).unwrap();
        fs::write(path.join("src/pending"), "").unwrap();
        let root = OpenWorkspace::open(&path).unwrap();

        // Expire at the first subtree without relying on filesystem speed.
        let start = Instant::now();
        let deadline = start + DEADLINE;
        let mut clock = std::iter::once(start);
        let index = collect(&root, deadline, || clock.next().unwrap_or(deadline)).unwrap();
        assert!(index.partial);
        assert_eq!(index.files, [".gitignore", "visible"]);
        assert_eq!(index.folders, ["src"]);
        assert!(matches!(
            collect(&root, deadline, || deadline),
            Err(WorkspaceEntryError::TimedOut)
        ));

        // Unclassified names must never be offered, even at the root.
        fs::remove_file(path.join(".git/config")).unwrap();
        assert!(collect(&root, Instant::now() + DEADLINE, Instant::now).is_err());
    }
}
