//! Selected workspace paths in their spelling on disk, and the untracked
//! entries a Turn checkpoint selects, found through pinned, no-follow handles
//! (platform seams 8 and 10, on Windows).
//!
//! Unix asks the file system for each name and lets `git ls-files --others`
//! list the untracked files. Git for Windows enters a junction as if it were
//! a folder, so here no Git walks the working tree: each folder a selected
//! path passes through is listed once, reached one name at a time from the
//! workspace root the operation keeps pinned, never through a reparse point,
//! and closed before the next is opened. Names match without letter case, as
//! Windows opens them; the listing gives their spelling on disk.
//!
//! What a checkpoint selects follows `git ls-files --others
//! --exclude-standard` and the Unix scan (`workspace_scan.rs`): untracked
//! files and links in folders that Git's ignore rules leave in, tracked
//! folders listed whether ignored or not, a nested repository refused. A
//! junction, symbolic link or mount point is one entry, recorded as a link
//! and never entered, as a symbolic link is on Unix. Any other reparse point
//! (a cloud placeholder, a socket) is a special entry and fails a capture
//! that selects it.
use crate::{
    CheckpointError, GitRepository, IgnoredFiles, Result,
    git_process::{self, Location},
    pinned_folder::{self, EntryKind, OpenError},
    turn_budget,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    ffi::OsStr,
    fs::File,
    ops::Bound,
    path::Path,
};

/// The largest input of one ignore query.
const IGNORE_BYTES: usize = 4 * 1024 * 1024;
/// The deepest folder listed, as on Unix.
const DEPTH: usize = 64;

pub(crate) struct PathSpellings<'a> {
    repository: &'a GitRepository,
    /// Each listed folder by its path from the workspace in its spelling on
    /// disk, joined with `/`; the workspace itself is empty.
    folders: BTreeMap<String, Vec<Listed>>,
}

/// One child of a listed folder.
#[derive(Clone)]
struct Listed {
    name: String,
    kind: EntryKind,
    /// A folder, or a link Git for Windows would take for one.
    names_folder: bool,
}

/// A folder the selection lists, and whether Git's ignore rules exclude it.
struct Folder {
    path: String,
    ignored: bool,
}

/// An entry of a listed folder that the ignore rules decide on.
struct Candidate {
    path: String,
    kind: EntryKind,
    names_folder: bool,
    /// A tracked path lies below it.
    tracked: bool,
    parent_ignored: bool,
}

impl Candidate {
    /// The path as `git check-ignore` is asked about it: `./` keeps a name
    /// starting with `:` literal, and a trailing `/` matches folder rules.
    fn query(&self) -> String {
        let mut query = format!("./{}", self.path);
        if self.names_folder && self.kind != EntryKind::Directory {
            query.push('/');
        }
        query
    }
}

fn changed(path: &str) -> CheckpointError {
    CheckpointError::WorkspaceChanged(format!("Workspace entry changed while capturing: {path}"))
}

impl<'a> PathSpellings<'a> {
    pub(crate) fn new(repository: &'a GitRepository) -> Self {
        Self {
            repository,
            folders: BTreeMap::new(),
        }
    }

    /// The children of the folder at `folder`, listed once.
    fn list(&mut self, folder: &str) -> Result<&[Listed]> {
        if !self.folders.contains_key(folder) {
            if folder.split('/').count() > DEPTH {
                return Err(turn_budget::limit("directory depth"));
            }
            let root = self.repository.identity.pinned_root()?;
            let handle = open_folder(&root, folder)?;
            let mut listed = Vec::new();
            for entry in pinned_folder::entries(&handle) {
                turn_budget::visit()?;
                let entry = entry.map_err(|source| CheckpointError::Io {
                    operation: format!("read workspace directory {folder}"),
                    source,
                })?;
                let names_folder = entry.names_folder();
                let name = entry.name.into_string().map_err(|_| {
                    CheckpointError::Invalid(format!("A name in {folder} is not Unicode"))
                })?;
                listed.push(Listed {
                    name,
                    kind: entry.kind,
                    names_folder,
                });
            }
            self.folders.insert(folder.to_owned(), listed);
        }
        Ok(&self.folders[folder])
    }

    /// The index path `path` in its spelling on disk, and whether it is
    /// there. A name that differs only in letter case matches; two that
    /// both match, which a case-sensitive folder can hold, are ambiguous.
    pub(crate) fn resolve(&mut self, path: &[u8]) -> Result<(Vec<u8>, bool)> {
        let text = std::str::from_utf8(path)
            .map_err(|_| CheckpointError::Invalid("Git returned a non-UTF-8 path".into()))?;
        let parts: Vec<&str> = text.split('/').collect();
        if parts.iter().any(|part| matches!(*part, "" | "." | ".."))
            || parts[0].eq_ignore_ascii_case(".git")
        {
            return Err(CheckpointError::Invalid(format!("Unsafe Git path: {text}")));
        }
        let mut physical = String::new();
        for (position, part) in parts.iter().enumerate() {
            turn_budget::visit()?;
            // A name no Windows folder can hold is not in the working tree.
            if !holdable(part) {
                return Ok(unresolved(physical, &parts[position..]));
            }
            let names = self.list(&physical)?;
            let spelling = match names.iter().find(|entry| entry.name == *part) {
                Some(exact) => exact.clone(),
                None => {
                    let folded = part.to_lowercase();
                    let mut matches = names
                        .iter()
                        .filter(|entry| entry.name.to_lowercase() == folded);
                    match (matches.next(), matches.next()) {
                        (None, _) => return Ok(unresolved(physical, &parts[position..])),
                        (Some(only), None) => only.clone(),
                        _ => {
                            return Err(CheckpointError::WorkspaceChanged(format!(
                                "Cannot determine the physical spelling of {text}"
                            )));
                        }
                    }
                }
            };
            physical = join(&physical, &spelling.name);
            if position + 1 < parts.len() && spelling.kind != EntryKind::Directory {
                return Ok(unresolved(physical, &parts[position + 1..]));
            }
        }
        Ok((physical.into_bytes(), true))
    }

    /// The untracked files and links a checkpoint selects, in their spelling
    /// on disk, each followed by a NUL as `git ls-files -z` prints them.
    /// `tracked` holds the tracked paths in their spelling on disk.
    pub(crate) fn untracked(
        &mut self,
        index: &Path,
        ignored: IgnoredFiles,
        tracked: &BTreeSet<&[u8]>,
    ) -> Result<Vec<u8>> {
        let mut selected = Vec::new();
        let mut pending = vec![Folder {
            path: String::new(),
            ignored: false,
        }];
        while !pending.is_empty() {
            let mut candidates = Vec::new();
            for folder in pending {
                for entry in self.list(&folder.path)?.to_vec() {
                    if entry.name.eq_ignore_ascii_case(".git") {
                        if folder.path.is_empty() {
                            continue;
                        }
                        return Err(CheckpointError::Unsupported(format!(
                            "Cannot capture a nested Git repository: {}",
                            folder.path
                        )));
                    }
                    let path = join(&folder.path, &entry.name);
                    let exact = tracked.contains(path.as_bytes());
                    let below = has_tracked_below(tracked, &path);
                    if folder.ignored && !exact && !below {
                        continue;
                    }
                    // A tracked file is read as itself; one now a folder
                    // holds untracked entries, as Git lists them.
                    if exact && entry.kind != EntryKind::Directory {
                        continue;
                    }
                    candidates.push(Candidate {
                        path,
                        kind: entry.kind,
                        names_folder: entry.names_folder,
                        tracked: below,
                        parent_ignored: folder.ignored,
                    });
                }
            }
            let excluded = match ignored {
                IgnoredFiles::RespectGitExcludes => self.excluded(index, &candidates)?,
                IgnoredFiles::Include => HashSet::new(),
            };
            let mut next = Vec::new();
            for candidate in candidates {
                let excluded = candidate.parent_ignored || excluded.contains(&candidate.query());
                match candidate.kind {
                    EntryKind::Directory if excluded && !candidate.tracked => {}
                    EntryKind::Directory => next.push(Folder {
                        path: candidate.path,
                        ignored: excluded,
                    }),
                    EntryKind::File | EntryKind::Link if !excluded => {
                        selected.extend_from_slice(candidate.path.as_bytes());
                        selected.push(0);
                    }
                    EntryKind::File | EntryKind::Link => {}
                    EntryKind::Other if excluded && !candidate.tracked => {}
                    EntryKind::Other => {
                        return Err(CheckpointError::Unsupported(format!(
                            "Cannot capture non-file workspace entry {}",
                            candidate.path
                        )));
                    }
                }
            }
            pending = next;
        }
        Ok(selected)
    }

    /// The queries of `candidates` that Git's ignore rules exclude.
    fn excluded(&self, index: &Path, candidates: &[Candidate]) -> Result<HashSet<String>> {
        let mut excluded = HashSet::new();
        let mut input = Vec::new();
        for candidate in candidates.iter().filter(|item| !item.parent_ignored) {
            let query = candidate.query();
            if input.len() + query.len() + 1 > IGNORE_BYTES {
                self.ask(index, std::mem::take(&mut input), &mut excluded)?;
            }
            input.extend_from_slice(query.as_bytes());
            input.push(0);
        }
        if !input.is_empty() {
            self.ask(index, input, &mut excluded)?;
        }
        Ok(excluded)
    }

    fn ask(&self, index: &Path, input: Vec<u8>, excluded: &mut HashSet<String>) -> Result<()> {
        let args = ["check-ignore", "--no-index", "-z", "--stdin"];
        let command = git_process::command(self.repository, Location::Worktree, Some(index))?;
        let output = turn_budget::git(command, &args, Some(input))?;
        self.repository.identity.verify()?;
        let warning = String::from_utf8_lossy(&output.stderr).trim().to_string();
        match output.status.code() {
            Some(0 | 1) if !warning.is_empty() => Err(CheckpointError::Incomplete(format!(
                "Git could not evaluate ignore rules without warnings: {warning}"
            ))),
            // 1: nothing was excluded.
            Some(0 | 1) => {
                for path in output.stdout.split(|byte| *byte == 0) {
                    if !path.is_empty() {
                        excluded.insert(String::from_utf8_lossy(path).into_owned());
                    }
                }
                Ok(())
            }
            status => Err(CheckpointError::Git {
                operation: "check-ignore".into(),
                status,
                stderr: warning,
            }),
        }
    }
}

/// The folder at `path` below the pinned `root`, reached one plain folder at
/// a time. Each was a plain folder when its parent was listed.
fn open_folder(root: &File, path: &str) -> Result<File> {
    let mut folder = root.try_clone().map_err(|source| CheckpointError::Io {
        operation: "open workspace".into(),
        source,
    })?;
    for part in path.split('/').filter(|part| !part.is_empty()) {
        folder = match pinned_folder::open_entry(&folder, OsStr::new(part)) {
            Ok((inner, EntryKind::Directory)) => inner,
            Ok(_) | Err(OpenError::Missing | OpenError::Refused) => return Err(changed(path)),
            Err(OpenError::Io(source)) => {
                return Err(CheckpointError::Io {
                    operation: format!("open workspace directory {path}"),
                    source,
                });
            }
            Err(_) => return Err(changed(path)),
        };
    }
    Ok(folder)
}

/// Whether a tracked path lies below the folder `path`.
fn has_tracked_below(tracked: &BTreeSet<&[u8]>, path: &str) -> bool {
    let mut prefix = path.as_bytes().to_vec();
    prefix.push(b'/');
    tracked
        .range::<[u8], _>((Bound::Included(prefix.as_slice()), Bound::Unbounded))
        .next()
        .is_some_and(|candidate| candidate.starts_with(&prefix))
}

/// Whether a Windows folder can hold the name: no separator, stream colon or
/// NUL, which the system would read as more than a name.
fn holdable(name: &str) -> bool {
    !name.contains(['\\', ':', '\0'])
}

fn unresolved(physical: String, remaining: &[&str]) -> (Vec<u8>, bool) {
    let mut path = physical;
    for part in remaining {
        path = join(&path, part);
    }
    (path.into_bytes(), false)
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}
