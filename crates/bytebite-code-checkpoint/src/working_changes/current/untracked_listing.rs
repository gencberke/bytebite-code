//! Untracked entries of a Windows workspace, listed by the read itself
//! (platform seam 8).
//!
//! Git for Windows enters a junction as if it were a folder, so its own
//! untracked walk lists, and can spend its time on, whatever a junction
//! names. An exclude pathspec does not stop it entering a tracked folder that
//! was replaced by one. So Git lists no untracked files here
//! (`--untracked-files=no`), which keeps it to the names in the index, and
//! this module lists the folders through pinned, no-follow handles instead:
//! the tracked folders the index names, then, round by round, each untracked
//! folder Git's own ignore rules (`git check-ignore`) leave in. A junction or
//! any other reparse point is one entry and is never entered.
use super::{
    CheckpointError, Entry, Layer, ReadContext, Result, changed, file, git_read, invalid, mark,
    text, working_file,
};
use crate::pinned_folder::{self, EntryKind, FolderEntry, OpenError, Stamp};
use bytebite_code_contracts::{
    WorkspaceChangeKind as Kind, WorkspacePatchAvailability as Availability,
};
use std::{collections::HashSet, ffi::OsStr, fs::File, path::Path, time::Instant};

/// The largest index listing read.
const INDEX_BYTES: usize = 64 * 1024 * 1024;
/// The largest input of one ignore query.
const IGNORE_BYTES: usize = 8 * 1024 * 1024;
/// Entries listed across all folders before the listing stops, truncated.
const LISTED: usize = 200_000;

pub(super) struct Untracked {
    /// Untracked rows, at most the limit given.
    pub entries: Vec<Entry>,
    /// Some untracked rows were left out.
    pub truncated: bool,
    /// Tracked folders that are now a link or another reparse point, by
    /// their path from the worktree.
    pub linked_folders: Vec<String>,
    /// Each folder listed, from the workspace, with its stamp before it was
    /// listed: adding, removing or renaming an entry changes it.
    folders: Vec<(String, Stamp)>,
}

/// A listed entry Git's ignore rules decide on.
struct Candidate {
    /// From the worktree, joined with `/`.
    path: String,
    /// A plain folder, listed itself when it is not ignored.
    folder: bool,
    /// Matched as a folder (`name/`), as Git for Windows matches a junction.
    folder_name: bool,
}

impl Candidate {
    fn of(path: String, item: &FolderEntry) -> Self {
        Self {
            path,
            folder: item.kind == EntryKind::Directory,
            folder_name: item.names_folder(),
        }
    }
}

/// The index's names below the workspace, without letter case as Windows
/// opens names.
struct Index {
    files: HashSet<String>,
    folders: HashSet<String>,
}

struct Listing<'a> {
    index: Index,
    /// The workspace folder, pinned by the caller; `scope` is its path from
    /// the worktree, empty at the worktree itself.
    workspace: &'a File,
    scope: &'a str,
    limit: usize,
    listed: usize,
    deadline: Instant,
    result: Untracked,
}

/// List the untracked entries below the pinned `workspace` folder, at most
/// `limit` rows. `scope` is its path from the worktree, joined with `/`.
pub(super) fn list(
    git: &ReadContext,
    workspace: &File,
    scope: &str,
    limit: usize,
    deadline: Instant,
) -> Result<Untracked> {
    let names = git_read::checked(git.run(
        &[
            "ls-files",
            "-z",
            "--cached",
            "--",
            if scope.is_empty() { "." } else { scope },
        ],
        None,
        INDEX_BYTES,
        deadline,
    )?)?;
    let mut index = Index {
        files: HashSet::new(),
        folders: HashSet::new(),
    };
    for name in names
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
    {
        let name = text(name)?.to_lowercase();
        for (end, _) in name.match_indices('/') {
            index.folders.insert(name[..end].to_owned());
        }
        index.files.insert(name);
    }
    let mut listing = Listing {
        index,
        workspace,
        scope,
        limit,
        listed: 0,
        deadline,
        result: Untracked {
            entries: Vec::new(),
            truncated: false,
            linked_folders: Vec::new(),
            folders: Vec::new(),
        },
    };
    let mut pending = Vec::new();
    listing.tracked(&mut pending)?;
    while !pending.is_empty() && !listing.result.truncated {
        let mut next = Vec::new();
        for candidate in not_ignored(git, pending, deadline)? {
            if listing.result.truncated {
                break;
            }
            if candidate.folder {
                listing.untracked(&candidate.path, &mut next)?;
            } else {
                listing.row(candidate.path)?;
            }
        }
        pending = next;
    }
    Ok(listing.result)
}

/// Unix Git reads a tracked file below a folder replaced by a symbolic link
/// as deleted. Git for Windows looks through a junction instead, so its
/// unstaged rows there are made deletions without content, and no Git diff
/// reads through the link.
pub(super) fn below_links(entries: &mut [Entry], linked_folders: &[String]) {
    for entry in entries {
        let below = linked_folders.iter().any(|folder| {
            entry
                .path
                .strip_prefix(folder.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        });
        if below && entry.file.layer == Layer::Unstaged {
            entry.file.change = Kind::Deleted;
            entry.new = None;
            mark(
                &mut entry.file,
                Availability::Unsupported,
                "A folder on this path is now a link; its files are not read.",
            );
        }
    }
}

impl Untracked {
    /// Whether every listed folder still has the stamp it was listed with.
    /// Each folder is opened by its path, one at a time, and closed again.
    pub(super) fn unchanged(&self, workspace: &File) -> Result<bool> {
        for (path, stamp) in &self.folders {
            let Ok(folder) = open_folder(workspace, path) else {
                return Ok(false);
            };
            if pinned_folder::stamp(&folder).ok().as_ref() != Some(stamp) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Listing<'_> {
    /// `path` from the worktree, as the row shows it: from the workspace.
    fn relative<'p>(&self, path: &'p str) -> &'p str {
        below(self.scope, path).unwrap_or(path)
    }

    /// Count one listed entry against the budget and the read's deadline.
    fn count(&mut self) -> Result<bool> {
        if Instant::now() >= self.deadline {
            return Err(CheckpointError::Incomplete(
                "Listing the workspace timed out. Refresh to try again.".into(),
            ));
        }
        self.listed += 1;
        if self.listed > LISTED {
            self.result.truncated = true;
        }
        Ok(!self.result.truncated)
    }

    /// Stamp and list `folder`, which `path` names.
    fn entries(&mut self, folder: &File, path: &str) -> Result<Vec<FolderEntry>> {
        let stamp = pinned_folder::stamp(folder).map_err(io)?;
        self.result
            .folders
            .push((self.relative(path).to_owned(), stamp));
        let mut items = Vec::new();
        for item in pinned_folder::entries(folder) {
            if !self.count()? {
                break;
            }
            let item = item.map_err(io)?;
            // Git never lists its own folder, at any depth.
            if !item.name.eq_ignore_ascii_case(".git") {
                items.push(item);
            }
        }
        Ok(items)
    }

    /// List the tracked folders, depth first from the workspace, and collect
    /// what the index does not name. Each folder is opened by its path and
    /// closed once listed, so no folder inside the workspace stays open while
    /// the next is read.
    fn tracked(&mut self, pending: &mut Vec<Candidate>) -> Result<()> {
        let mut folders = vec![self.scope.to_owned()];
        while let Some(path) = folders.pop() {
            if self.result.truncated {
                break;
            }
            // It was a plain folder when its parent was listed a moment ago.
            let folder =
                open_folder(self.workspace, self.relative(&path)).map_err(|_| changed())?;
            let items = self.entries(&folder, &path)?;
            drop(folder);
            for item in items {
                let child = join(&path, name(&item.name)?);
                let key = child.to_lowercase();
                // A tracked file now a plain folder holds untracked entries,
                // as Git lists them; replaced by anything else it is Git's
                // deleted row alone.
                if self.index.files.contains(&key) && item.kind != EntryKind::Directory {
                    continue;
                }
                if self.index.folders.contains(&key) {
                    if item.kind == EntryKind::Directory {
                        folders.push(child);
                        continue;
                    }
                    if matches!(item.kind, EntryKind::Link | EntryKind::Other) {
                        self.result.linked_folders.push(child.clone());
                    }
                }
                pending.push(Candidate::of(child, &item));
            }
        }
        Ok(())
    }

    /// List the untracked, not ignored folder at `path`: a repository of its
    /// own is one row, as Git shows it; otherwise its entries go to the next
    /// ignore query.
    fn untracked(&mut self, path: &str, next: &mut Vec<Candidate>) -> Result<()> {
        let folder = open_folder(self.workspace, self.relative(path)).map_err(|_| changed())?;
        let items = self.entries(&folder, path)?;
        let repository = pinned_folder::has_entry(&folder, OsStr::new(".git")).unwrap_or(false);
        drop(folder);
        if repository {
            return self.row(path.to_owned());
        }
        for item in items {
            next.push(Candidate::of(join(path, name(&item.name)?), &item));
        }
        Ok(())
    }

    fn row(&mut self, path: String) -> Result<()> {
        if self.result.entries.len() >= self.limit {
            self.result.truncated = true;
            return Ok(());
        }
        working_file::validate(Path::new(&path))?;
        let display = self.relative(&path).to_owned();
        self.result.entries.push(Entry {
            file: file(display, Layer::Untracked, b'?'),
            path,
            old: None,
            new: None,
            type_changed: false,
            unchanged: false,
            base: None,
        });
        Ok(())
    }
}

/// The candidates Git's ignore rules leave in, in their order.
fn not_ignored(
    git: &ReadContext,
    candidates: Vec<Candidate>,
    deadline: Instant,
) -> Result<Vec<Candidate>> {
    let mut ignored = HashSet::new();
    let mut input = Vec::new();
    let mut query = |input: &mut Vec<u8>| -> Result<()> {
        if input.is_empty() {
            return Ok(());
        }
        let output = git.run(
            &[
                "--no-literal-pathspecs",
                "check-ignore",
                "--no-index",
                "-z",
                "--stdin",
            ],
            Some(std::mem::take(input)),
            IGNORE_BYTES,
            deadline,
        )?;
        // 1: nothing was ignored.
        if !matches!(output.status.code(), Some(0 | 1)) || !output.stderr.is_empty() {
            return git_read::checked(output).map(drop);
        }
        if output.limited {
            return Err(CheckpointError::Incomplete(
                "Git preview output limit exceeded".into(),
            ));
        }
        for path in text(&output.stdout)?.split_terminator('\0') {
            ignored.insert(
                path.strip_prefix("./")
                    .unwrap_or(path)
                    .trim_end_matches('/')
                    .to_owned(),
            );
        }
        Ok(())
    };
    for candidate in &candidates {
        if input.len() + candidate.path.len() + 4 > IGNORE_BYTES {
            query(&mut input)?;
        }
        // check-ignore does not accept Git's literal-pathspec mode. Prefix
        // ./ so even a name starting with : cannot introduce magic.
        input.extend_from_slice(b"./");
        input.extend_from_slice(candidate.path.as_bytes());
        // Git sees a plain folder itself, and a slash there would make a rule
        // such as `folder/*` match the folder too.
        if candidate.folder_name && !candidate.folder {
            input.push(b'/');
        }
        input.push(0);
    }
    query(&mut input)?;
    Ok(candidates
        .into_iter()
        .filter(|candidate| !ignored.contains(&candidate.path))
        .collect())
}

/// The folder at `path` below `start`, reached one plain folder at a time.
fn open_folder(start: &File, path: &str) -> std::result::Result<File, OpenError> {
    let mut folder = start.try_clone()?;
    for part in path.split('/').filter(|part| !part.is_empty()) {
        folder = match pinned_folder::open_entry(&folder, OsStr::new(part))? {
            (inner, EntryKind::Directory) => inner,
            (_, kind) => return Err(OpenError::Reparse(kind)),
        };
    }
    Ok(folder)
}

/// `path` below `parent`, both from the same folder and joined with `/`.
fn below<'p>(parent: &str, path: &'p str) -> Option<&'p str> {
    if parent.is_empty() {
        return Some(path);
    }
    match path.strip_prefix(parent)? {
        "" => Some(""),
        rest => rest.strip_prefix('/'),
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

fn name(name: &OsStr) -> Result<&str> {
    name.to_str()
        .ok_or_else(|| invalid("Non-UTF-8 workspace path"))
}

fn io(source: std::io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: "list workspace folder".into(),
        source,
    }
}
