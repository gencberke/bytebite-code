use super::*;
use bytebite_code_checkpoint::workspace_tree::walk_directory;
use std::collections::HashSet;

use WorkspaceDirectoryEntryKind as Kind;
use WorkspaceDirectoryOutcome as Outcome;
use WorkspaceIgnoreState as Ignored;
const PAGE: usize = 250;

type Page = (String, Vec<WorkspaceDirectoryEntry>, Option<String>, u32);

pub(super) fn read(
    reads: &WorkspaceReads,
    root: &Path,
    identity: &ReadIdentity,
    cursor: Option<&str>,
    deadline: Instant,
) -> Result<Page, Outcome> {
    let workspace = reads.open(&identity.session, root).map_err(outcome)?;
    let path = Path::new(&identity.path);
    let mut directory = workspace.entry(path, true).map_err(|error| {
        if cursor.is_some() {
            Outcome::StaleCursor
        } else {
            outcome(error)
        }
    })?;
    let stamp = directory.revision;
    let (revision, entries, offset) = if let Some(cursor) = cursor {
        match reads.continuation(cursor, identity, stamp) {
            Some(Next::Directory {
                revision,
                entries,
                offset,
            }) => (revision, entries, offset),
            _ => return Err(Outcome::StaleCursor),
        }
    } else {
        let mut children = Vec::new();
        let mut bytes = 0;
        walk_directory(&directory, deadline, |name, kind| {
            // Workspace-relative paths are joined with `/` on every platform.
            let path = if identity.path.is_empty() {
                name.to_owned()
            } else {
                format!("{}/{name}", identity.path)
            };
            bytes += path.len() + name.len() + std::mem::size_of::<WorkspaceDirectoryEntry>();
            if bytes > 32 * 1024 * 1024 {
                return Err(WorkspaceEntryError::Limit);
            }
            children.push(WorkspaceDirectoryEntry {
                name: name.into(),
                path,
                kind,
                ignored: Ignored::Unknown,
            });
            Ok(())
        })
        .map_err(outcome)?;

        // An open folder keeps every folder above it from being renamed on
        // Windows, so it is closed while Git runs and opened again after,
        // where any change to it since the listing shows in its revision.
        drop(directory);
        let git = workspace
            .git_marks(
                &identity.path,
                children
                    .iter()
                    .map(|entry| (entry.path.clone(), entry.kind == Kind::Directory)),
                deadline,
            )
            .unwrap_or_default();
        directory = workspace
            .entry(path, true)
            .ok()
            .filter(|reopened| reopened.revision == stamp)
            .ok_or(Outcome::StaleCursor)?;
        if let Some(ignored) = git.ignored {
            for entry in &mut children {
                entry.ignored = if ignored.contains(&entry.path) {
                    Ignored::Ignored
                } else {
                    Ignored::NotIgnored
                };
            }
        }
        let mut present: HashSet<_> = children.iter().map(|entry| entry.path.as_str()).collect();
        let deleted: Vec<_> = git
            .deleted
            .iter()
            .filter(|path| present.insert(path))
            .collect();
        drop(present);
        for path in deleted {
            let name = Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or(Outcome::IoError)?;
            if !name.eq_ignore_ascii_case(".git") && !directory.has_child(name).map_err(outcome)? {
                children.push(WorkspaceDirectoryEntry {
                    name: name.into(),
                    path: path.clone(),
                    kind: Kind::Deleted,
                    ignored: Ignored::NotIgnored,
                });
            }
        }
        if children.len() > 100_000 {
            return Err(Outcome::FolderLimit);
        }
        children.sort_by_cached_key(|entry| {
            (
                entry.kind != Kind::Directory,
                entry.name.to_lowercase(),
                entry.name.clone(),
            )
        });
        (uuid::Uuid::new_v4().to_string(), Arc::new(children), 0)
    };
    if Instant::now() >= deadline {
        return Err(Outcome::TimedOut);
    }
    workspace
        .verify_entry(path, true, &directory)
        .map_err(outcome)?;
    let end = (offset + PAGE).min(entries.len());
    let page = entries[offset..end].to_vec();
    let total = entries.len() as u32;
    let next_cursor = (end < entries.len()).then(|| {
        reads.remember(
            identity,
            stamp,
            Next::Directory {
                revision: revision.clone(),
                entries,
                offset: end,
            },
        )
    });
    Ok((revision, page, next_cursor, total))
}

fn outcome(error: WorkspaceEntryError) -> Outcome {
    match error {
        WorkspaceEntryError::Unavailable => Outcome::WorkspaceUnavailable,
        WorkspaceEntryError::Missing => Outcome::Missing,
        WorkspaceEntryError::NotDirectory
        | WorkspaceEntryError::Symlink
        | WorkspaceEntryError::Special
        | WorkspaceEntryError::IsDirectory => Outcome::NotDirectory,
        WorkspaceEntryError::Changed => Outcome::StaleCursor,
        WorkspaceEntryError::Limit => Outcome::FolderLimit,
        WorkspaceEntryError::TimedOut => Outcome::TimedOut,
        WorkspaceEntryError::Io => Outcome::IoError,
        // As a listing of `.git` by its own name answers.
        WorkspaceEntryError::Restricted => Outcome::OutsideWorkspace,
    }
}
