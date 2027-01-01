//! Current Git state; independent of checkpoint capture and publication.
use crate::{
    CheckpointError, Result, git_read,
    read_context::{self, Prepared},
    working_file,
};
use bytebite_code_contracts::{
    WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceChangesData,
    WorkspaceFileChange, WorkspacePatchAvailability as Availability,
};
use std::{
    fs::File,
    path::Path,
    time::{Duration, Instant},
};

/// How long one Workspace Changes read may take, measured from its admission.
pub const WORKSPACE_CHANGES_LIMIT: Duration = Duration::from_secs(15);

pub fn read_workspace_changes(workspace: &Path) -> Result<WorkspaceChangesData> {
    #[cfg(any(unix, windows))]
    {
        current::read(
            workspace,
            false,
            true,
            Instant::now() + WORKSPACE_CHANGES_LIMIT,
        )
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = workspace;
        Ok(WorkspaceChangesData::PlatformUnavailable {
            message: "Workspace changes are not available on this platform yet.".into(),
        })
    }
}

/// Read a persisted Session workspace, whose path was saved in canonical form.
pub fn read_saved_session_workspace_changes(workspace: &Path) -> Result<WorkspaceChangesData> {
    read_saved_session_workspace_changes_until(workspace, Instant::now() + WORKSPACE_CHANGES_LIMIT)
}

/// Read the same workspace counts and availability without retaining patch bodies.
pub fn read_saved_session_workspace_change_counts(
    workspace: &Path,
) -> Result<WorkspaceChangesData> {
    read_saved_session_workspace_change_counts_until(
        workspace,
        Instant::now() + WORKSPACE_CHANGES_LIMIT,
    )
}

/// [`read_saved_session_workspace_changes`] under a deadline the caller fixed
/// when it admitted the read, so time spent queued counts against the limit.
pub fn read_saved_session_workspace_changes_until(
    workspace: &Path,
    deadline: Instant,
) -> Result<WorkspaceChangesData> {
    #[cfg(any(unix, windows))]
    {
        current::read(workspace, true, true, deadline)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = deadline;
        read_workspace_changes(workspace)
    }
}

/// [`read_saved_session_workspace_change_counts`] under an admission deadline.
pub fn read_saved_session_workspace_change_counts_until(
    workspace: &Path,
    deadline: Instant,
) -> Result<WorkspaceChangesData> {
    #[cfg(any(unix, windows))]
    {
        current::read(workspace, true, false, deadline)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = deadline;
        read_workspace_changes(workspace)
    }
}

/// What a workspace holds that its last commit does not, with each path once.
/// A file's layer says where the change is. One with a staged and an unstaged
/// part is listed as unstaged and named in `partly_staged`.
pub struct UncommittedChanges {
    pub data: WorkspaceChangesData,
    pub partly_staged: std::collections::HashSet<String>,
}

/// Every uncommitted path with its counts, or only `path` and then its patch.
pub fn read_saved_session_uncommitted_until(
    workspace: &Path,
    path: Option<&str>,
    deadline: Instant,
) -> Result<UncommittedChanges> {
    #[cfg(any(unix, windows))]
    {
        current::read_uncommitted(workspace, path, deadline)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, deadline);
        Ok(UncommittedChanges {
            data: read_workspace_changes(workspace)?,
            partly_staged: Default::default(),
        })
    }
}

#[derive(Default)]
pub struct WorkspaceGitMarks {
    pub ignored: Option<std::collections::HashSet<String>>,
    pub deleted: Vec<String>,
}

const META: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 200;

struct Entry {
    file: WorkspaceFileChange,
    path: String,
    old: Option<String>,
    new: Option<String>,
    type_changed: bool,
    /// Listed by status, but equal to the index once Git converts it.
    unchanged: bool,
    /// What to compare the file with, past what is staged.
    base: Option<Base>,
}

/// The state of a partly staged file in the last commit.
enum Base {
    Head,
    /// It has none: the file is new, or nothing is committed yet.
    Empty(&'static str),
    /// Git no longer tracks the path, so its content is named by itself.
    Blob(String),
}

/// The empty tree, which Git knows without storing it, for SHA-1 and SHA-256.
const EMPTY_TREES: [&str; 2] = [
    "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
    "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321",
];

fn invalid(message: &str) -> CheckpointError {
    CheckpointError::Invalid(message.into())
}

fn text(value: &[u8]) -> Result<&str> {
    std::str::from_utf8(value).map_err(|_| invalid("Git returned a non-UTF-8 path or patch"))
}

fn oid(value: &[u8]) -> Result<Option<String>> {
    if !matches!(value.len(), 40 | 64) || !value.iter().all(u8::is_ascii_hexdigit) {
        return Err(invalid("Invalid Git object identity"));
    }
    Ok((!value.iter().all(|byte| *byte == b'0'))
        .then(|| String::from_utf8(value.to_vec()).unwrap()))
}

fn file(path: String, layer: Layer, code: u8) -> WorkspaceFileChange {
    WorkspaceFileChange {
        path,
        layer,
        change: match code {
            b'A' | b'?' => Kind::Added,
            b'D' => Kind::Deleted,
            _ => Kind::Modified,
        },
        additions: 0,
        deletions: 0,
        availability: Availability::Ready,
        patch: None,
        message: None,
    }
}

/// Escape `path` so a `glob` pathspec matches it literally.
fn glob_literal(path: &str) -> String {
    let mut pattern = String::new();
    for character in path.chars() {
        if matches!(character, '*' | '?' | '[' | '\\') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern
}

/// The rows of `git status --porcelain=v2 -z`, at most `limit` of them; the
/// flag says some were left out.
fn status_entries(bytes: &[u8], scope: &Path, limit: usize) -> Result<(Vec<Entry>, bool)> {
    let mut result = Vec::new();
    let mut truncated = false;
    for record in bytes
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
    {
        if result.len() >= limit {
            truncated = true;
            break;
        }
        let (path, xy, old, index, submodule, conflict) =
            if let Some(path) = record.strip_prefix(b"? ") {
                (path, &b"??"[..], None, None, false, false)
            } else if record.starts_with(b"1 ") {
                let fields: Vec<_> = record.splitn(9, |byte| *byte == b' ').collect();
                if fields.len() != 9 || fields[1].len() != 2 {
                    return Err(invalid("Invalid Git status record"));
                }
                (
                    fields[8],
                    fields[1],
                    oid(fields[6])?,
                    oid(fields[7])?,
                    fields[3..6].contains(&&b"160000"[..]),
                    false,
                )
            } else if record.starts_with(b"u ") {
                let fields: Vec<_> = record.splitn(11, |byte| *byte == b' ').collect();
                if fields.len() != 11 {
                    return Err(invalid("Invalid conflict record"));
                }
                (fields[10], &b"UU"[..], None, None, false, true)
            } else {
                return Err(invalid("Unsupported Git status record"));
            };
        let path = Path::new(text(path)?);
        working_file::validate(path)?;
        let display = path
            .strip_prefix(scope)
            .map_err(|_| invalid("Git returned a path outside the workspace"))?;
        let display = display
            .to_str()
            .ok_or_else(|| invalid("Non-UTF-8 workspace path"))?
            .to_owned();
        let mut push = |layer, code, old: Option<String>, new: Option<String>| {
            if result.len() >= limit {
                truncated = true;
                return;
            }
            let mut value = file(display.clone(), layer, code);
            if conflict {
                value.availability = Availability::Conflict;
                value.message = Some("Resolve the file conflict to view a line diff.".into());
            }
            if submodule {
                value.availability = Availability::Unsupported;
                value.message = Some("Submodule contents are not included in this preview.".into());
            }
            result.push(Entry {
                file: value,
                path: path.to_str().unwrap().into(),
                old: if submodule { None } else { old },
                new: if submodule { None } else { new },
                type_changed: code == b'T',
                unchanged: false,
                base: None,
            });
        };
        if conflict {
            push(Layer::Conflict, b'M', None, None);
        } else if xy == b"??" {
            push(Layer::Untracked, b'?', None, None);
        } else {
            if xy[0] != b'.' {
                push(Layer::Staged, xy[0], old, index.clone());
            }
            if xy[1] != b'.' {
                push(Layer::Unstaged, xy[1], index, None);
            }
        }
    }
    Ok((result, truncated))
}

pub(crate) fn tree_ignored(
    git: &read_context::ReadContext<'_>,
    names: impl Iterator<Item = impl AsRef<str>>,
    deadline: Instant,
) -> Result<Option<std::collections::HashSet<String>>> {
    let mut input = Vec::new();
    const IGNORE_BYTES: usize = 32 * 1024 * 1024;
    // Git matches composed names on macOS, but takes the paths given to
    // check-ignore as they are. Answers are given under the names on disk.
    let mut on_disk = std::collections::HashMap::new();
    #[cfg(target_os = "macos")]
    let mut composer = crate::workspace_scan::precomposed::Composer::default();
    for name in names {
        let name = name.as_ref();
        #[cfg(target_os = "macos")]
        let composed = if git.composes_names {
            composer
                .path(name.as_bytes())?
                .and_then(|path| String::from_utf8(path).ok())
        } else {
            None
        };
        #[cfg(not(target_os = "macos"))]
        let composed = None::<String>;
        let path = composed.as_deref().unwrap_or(name);
        if input.len() + path.len() + 3 > IGNORE_BYTES {
            return Err(invalid("Directory ignore input exceeds its budget"));
        }
        // check-ignore does not accept Git's literal-pathspec mode.
        // Prefix ./ so even a name starting with : cannot introduce magic.
        // Git looks at the entry itself to see a folder: a trailing slash
        // would make a rule such as `folder/*` hide the folder and with it
        // what a later `!folder/kept` keeps.
        input.extend_from_slice(b"./");
        input.extend_from_slice(path.as_bytes());
        input.push(0);
        if let Some(composed) = composed {
            on_disk.insert(composed, name.to_owned());
        }
    }
    let ignored = if input.is_empty() {
        Some(Default::default())
    } else {
        git.run(
            &[
                "--no-literal-pathspecs",
                "check-ignore",
                "--no-index",
                "-z",
                "--stdin",
            ],
            Some(input),
            IGNORE_BYTES,
            deadline,
        )
        .ok()
        .filter(|out| {
            matches!(out.status.code(), Some(0 | 1)) && out.stderr.is_empty() && !out.limited
        })
        .and_then(|out| {
            Some(
                std::str::from_utf8(&out.stdout)
                    .ok()?
                    .split_terminator('\0')
                    .map(|path| path.strip_prefix("./").unwrap_or(path))
                    .map(|path| on_disk.remove(path).unwrap_or_else(|| path.to_owned()))
                    .collect(),
            )
        })
    };
    Ok(ignored)
}

pub(crate) fn directory_git_marks(
    root: &File,
    workspace: &Path,
    folder: &str,
    names: impl Iterator<Item = String>,
    deadline: Instant,
) -> Result<WorkspaceGitMarks> {
    let Some(dirs) = crate::tree_git_directories::TreeGitDirectories::open(workspace, root)? else {
        return Ok(WorkspaceGitMarks::default());
    };
    let Prepared::Ready(git) = read_context::prepare_tree(root, &dirs, deadline)? else {
        return Ok(WorkspaceGitMarks::default());
    };
    let ignored = tree_ignored(&git, names, deadline)?;
    // Reuse the Changes parser, without its row cap: a mark must not depend
    // on how many other changes sort before it. Only the folder's own
    // children are asked for, and this metadata query loads no patches.
    const MARKS_BYTES: usize = 32 * 1024 * 1024;
    let children = if folder.is_empty() {
        ":(glob)*".to_owned()
    } else {
        format!(":(glob){}/*", glob_literal(folder))
    };
    let args = [
        "--no-literal-pathspecs",
        "status",
        "--porcelain=v2",
        "-z",
        "--untracked-files=no",
        "--no-renames",
        "--ignore-submodules=all",
        "--",
        &children,
    ];
    // Git follows a symlinked index, which could name another repository's
    // files. Deleted rows come only from a regular index file in the Git
    // directory itself, the same one before and after the query.
    #[cfg(unix)]
    let index = || {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(dirs.git_path.join("index"))
            .ok()
            .filter(|index| index.file_type().is_file())
            .map(|index| (index.dev(), index.ino()))
    };
    #[cfg(windows)]
    let index = || {
        crate::pinned_folder::status(&dirs.git_path.join("index"))
            .ok()
            .filter(|(kind, _)| *kind == crate::pinned_folder::EntryKind::File)
            .map(|(_, identity)| identity)
    };
    let index_before = index();
    let deleted = index_before
        .ok_or_else(|| invalid("Git index is not a regular file"))
        .and_then(|_| git.run(&args, None, MARKS_BYTES, deadline))
        .and_then(git_read::checked)
        .and_then(|bytes| status_entries(&bytes, Path::new(""), usize::MAX))
        .map(|(entries, _)| {
            entries
                .into_iter()
                .filter(|entry| {
                    entry.file.change == Kind::Deleted
                        && Path::new(&entry.file.path).parent() == Some(Path::new(folder))
                })
                .map(|entry| entry.file.path)
                .collect()
        })
        .ok()
        .filter(|_| index() == index_before)
        .unwrap_or_default();
    dirs.verify(workspace, root)?;
    Ok(WorkspaceGitMarks { ignored, deleted })
}

/// The read itself is the same on every platform. Opening and identifying a
/// folder differ (platform seam 8): descriptors in `current/unix.rs`, pinned
/// folders in `current/windows.rs`.
#[cfg(any(unix, windows))]
mod current {
    mod diff_batch;
    #[cfg(unix)]
    mod unix;
    #[cfg(windows)]
    mod untracked_listing;
    #[cfg(windows)]
    mod windows;

    use super::*;
    use crate::{
        CheckpointError,
        git_read::{self, ReadOutput},
        read_context::{self, Prepared, ReadContext},
        working_file,
    };
    use bytebite_code_contracts::{
        WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceFileChange,
        WorkspacePatchAvailability as Availability,
    };
    use diff_batch::{DIFF_BATCH, batchable, read_batch};
    use std::{
        collections::{BTreeSet, HashMap, HashSet},
        fs::File,
        path::PathBuf,
        time::Instant,
    };
    #[cfg(unix)]
    use unix::{Identity, folder_identity, open_directory, path_identity, pathspec, worktree_root};
    #[cfg(windows)]
    use windows::{
        Identity, folder_identity, open_directory, path_identity, pathspec, worktree_root,
    };

    const FILE_BYTES: usize = 1024 * 1024;
    const PATCH_BYTES: usize = 256 * 1024;
    const TOTAL_BYTES: usize = 2 * 1024 * 1024;
    /// Git for Windows enters a junction as if it were a folder, so there
    /// the read lists untracked entries itself (`untracked_listing.rs`).
    #[cfg(unix)]
    const UNTRACKED_FILES: &str = "--untracked-files=all";
    #[cfg(windows)]
    const UNTRACKED_FILES: &str = "--untracked-files=no";
    const STATUS: &[&str] = &[
        "status",
        "--porcelain=v2",
        "-z",
        UNTRACKED_FILES,
        "--no-renames",
        "--ignore-submodules=dirty",
        "--ignored=no",
        "--",
    ];

    fn changed() -> CheckpointError {
        CheckpointError::WorkspaceChanged(
            "Workspace changed while reading. Refresh to try again.".into(),
        )
    }
    const DIRECTORIES: [&str; 2] = ["--absolute-git-dir", "--git-common-dir"];

    fn git_directory(printed: &[u8]) -> Result<(PathBuf, Identity)> {
        let path = bytebite_code_contracts::path_spelling::canonical(text(printed)?)
            .map_err(|_| invalid("Git directory is unavailable"))?;
        let identity = path_identity(&path).map_err(|_| invalid("Git directory is unavailable"))?;
        Ok((path, identity))
    }

    fn git_directories(root: &File, deadline: Instant) -> Result<Vec<(PathBuf, Identity)>> {
        let discover =
            |args: &[&str]| git_read::checked(git_read::discover(root, args, META, deadline)?);
        let paths = discover(&[
            "rev-parse",
            "--path-format=absolute",
            DIRECTORIES[0],
            DIRECTORIES[1],
        ])?;
        if let [git, common, []] = *paths.split(|byte| *byte == b'\n').collect::<Vec<_>>() {
            return Ok(vec![git_directory(git)?, git_directory(common)?]);
        }
        // A newline inside either directory makes the combined output ambiguous.
        DIRECTORIES
            .into_iter()
            .map(|arg| {
                let value = discover(&["rev-parse", "--path-format=absolute", arg])?;
                git_directory(value.strip_suffix(b"\n").unwrap_or(&value))
            })
            .collect()
    }
    fn status(git: &ReadContext, scope: &str, deadline: Instant) -> Result<(Vec<u8>, bool)> {
        let mut args = STATUS.to_vec();
        args.push(scope);
        git.status_prefix(&args, META, deadline)
    }

    fn complete_records(bytes: &[u8], truncated: bool) -> Result<&[u8]> {
        if bytes.is_empty() || bytes.ends_with(&[0]) {
            return Ok(bytes);
        }
        if truncated && let Some(end) = bytes.iter().rposition(|byte| *byte == 0) {
            return Ok(&bytes[..=end]);
        }
        Err(invalid("Incomplete Git status record"))
    }

    fn sizes(
        git: &ReadContext,
        entries: &[Entry],
        deadline: Instant,
    ) -> Result<HashMap<String, u64>> {
        let ids: BTreeSet<_> = entries
            .iter()
            .flat_map(|entry| [&entry.old, &entry.new])
            .flatten()
            .cloned()
            .collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let input = ids
            .into_iter()
            .map(|id| id + "\n")
            .collect::<String>()
            .into_bytes();
        let bytes = git_read::checked(git.run(
            &["cat-file", "--batch-check"],
            Some(input),
            META,
            deadline,
        )?)?;
        let mut result = HashMap::new();
        for line in text(&bytes)?.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() != 3 || fields[1] != "blob" {
                return Err(invalid("A Git file object is unavailable"));
            }
            result.insert(
                fields[0].into(),
                fields[2]
                    .parse()
                    .map_err(|_| invalid("Invalid Git file size"))?,
            );
        }
        Ok(result)
    }
    fn mark(value: &mut WorkspaceFileChange, state: Availability, message: &str) {
        value.availability = state;
        value.message = Some(message.into());
        value.patch = None;
    }
    fn exclude_descendants(path: &str) -> String {
        // Git's literal pathspec also matches descendants. Exclude everything
        // below the exact path before Git loads any of those file bodies.
        format!(":(top,exclude,glob){}/**", glob_literal(path))
    }

    fn type_change_counts(body: &str) -> Option<(u32, u32)> {
        // Git emits a deletion and an addition but computes numstat by comparing
        // the two blobs directly. Count the actual hunk lines across both sections.
        let (mut additions, mut deletions) = (0, 0);
        let mut in_hunk = false;
        for line in body.split('\n') {
            if line.starts_with("diff --git ") {
                in_hunk = false;
            } else if line.starts_with("@@ ") {
                in_hunk = true;
            } else if in_hunk {
                additions += u32::from(line.starts_with('+'));
                deletions += u32::from(line.starts_with('-'));
            } else if line.starts_with("Binary files ") {
                return None;
            }
        }
        Some((additions, deletions))
    }

    struct Patch<'a> {
        stats: &'a [u8],
        body: &'a [u8],
    }

    fn patch_limit(entry: &mut Entry) {
        mark(
            &mut entry.file,
            Availability::Large,
            "This diff exceeds the preview limit.",
        );
    }

    fn single_patch(entry: &mut Entry, output: ReadOutput, include_patch: bool) -> Result<usize> {
        if output.limited {
            patch_limit(entry);
            return Ok(0);
        }
        let data = git_read::checked(output)?;
        if data.is_empty() && matches!(entry.base, Some(Base::Blob(_))) {
            entry.unchanged = true;
            return Ok(0);
        }
        if data.is_empty() {
            mark(
                &mut entry.file,
                Availability::Metadata,
                "No line diff for this file metadata change.",
            );
            return Ok(0);
        }
        let mut parts = data.splitn(2, |byte| *byte == 0);
        let stats = parts.next().unwrap_or_default();
        let rest = parts.next();
        // Status lists a file whose size changed without comparing contents.
        // When Git's own line-ending conversion makes it equal to the index,
        // the diff lists no file, only the separator before the patches.
        if stats.is_empty() && rest == Some(&[][..]) {
            entry.unchanged = true;
            return Ok(0);
        }
        let body = rest
            .and_then(|body| body.strip_prefix(&[0]))
            .ok_or_else(|| invalid("Missing Git diff counts"))?;
        patch(entry, Patch { stats, body }, include_patch)
    }

    fn patch(entry: &mut Entry, patch: Patch<'_>, include_patch: bool) -> Result<usize> {
        let Patch { stats, body } = patch;
        let mut stats = stats.splitn(3, |byte| *byte == b'\t');
        let added = stats
            .next()
            .ok_or_else(|| invalid("Invalid Git diff counts"))?;
        let removed = stats
            .next()
            .ok_or_else(|| invalid("Invalid Git diff counts"))?;
        if stats.next() != Some(entry.path.as_bytes()) {
            return Err(invalid("Git returned a diff for an unexpected path"));
        }
        if added == b"-" || removed == b"-" {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary file changed.",
            );
            return Ok(0);
        }
        let Ok(body) = std::str::from_utf8(body) else {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary or non-UTF-8 file.",
            );
            return Ok(0);
        };
        (entry.file.additions, entry.file.deletions) = if entry.type_changed {
            let Some(counts) = type_change_counts(body) else {
                mark(
                    &mut entry.file,
                    Availability::Binary,
                    "Binary file changed.",
                );
                return Ok(0);
            };
            counts
        } else {
            (
                text(added)?
                    .parse()
                    .map_err(|_| invalid("Invalid Git addition count"))?,
                text(removed)?
                    .parse()
                    .map_err(|_| invalid("Invalid Git deletion count"))?,
            )
        };
        if entry.file.additions == 0 && entry.file.deletions == 0 {
            mark(
                &mut entry.file,
                Availability::Metadata,
                "Only file metadata changed.",
            );
            return Ok(0);
        }
        if include_patch {
            entry.file.patch = Some(body.to_owned());
        }
        Ok(body.len())
    }
    fn untracked(
        entry: &mut Entry,
        file: working_file::WorkingFile,
        remaining: usize,
        include_patch: bool,
    ) -> Result<usize> {
        let bytes = file.bytes;
        let Ok(body) = std::str::from_utf8(&bytes) else {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary or non-UTF-8 file.",
            );
            return Ok(0);
        };
        if bytes.contains(&0) {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary file changed.",
            );
            return Ok(0);
        }
        let lines = body.split_terminator('\n');
        let line_count = lines.clone().count();
        entry.file.additions = line_count
            .try_into()
            .map_err(|_| invalid("File has too many lines"))?;
        if line_count == 0 {
            mark(&mut entry.file, Availability::Metadata, "Empty new file.");
            return Ok(0);
        }
        let name = entry
            .path
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\t', "\\t")
            .replace('\r', "\\r")
            .replace('\n', "\\n");
        let header = format!(
            "diff --git \"a/{name}\" \"b/{name}\"\nnew file mode {:o}\n--- /dev/null\n+++ \"b/{name}\"\n@@ -0,0 +1,{line_count} @@\n",
            file.mode
        );
        const NO_NEWLINE: &str = "\\ No newline at end of file\n";
        let tail_bytes = if body.ends_with('\n') {
            0
        } else {
            1 + NO_NEWLINE.len()
        };
        let patch_size = header.len() + body.len() + line_count + tail_bytes;
        if patch_size > remaining {
            mark(
                &mut entry.file,
                Availability::Large,
                "Workspace preview limit reached.",
            );
            return Ok(0);
        }
        if !include_patch {
            return Ok(patch_size);
        }
        let mut patch = String::with_capacity(patch_size);
        patch.push_str(&header);
        for line in lines {
            patch.push('+');
            patch.push_str(line);
            patch.push('\n');
        }
        if tail_bytes != 0 {
            patch.push_str(NO_NEWLINE);
        }
        entry.file.patch = Some(patch);
        Ok(patch_size)
    }

    /// One entry for each path: the staged and the unstaged part of a file
    /// become its change since the last commit. Returns the paths that had both.
    fn join_layers(entries: &mut Vec<Entry>) -> HashSet<String> {
        let mut both = HashSet::new();
        let mut joined: Vec<Entry> = Vec::with_capacity(entries.len());
        // Sorted by path, a file's staged part comes right before the rest of it.
        for mut entry in entries.drain(..) {
            let staged =
                joined.pop_if(|last| last.path == entry.path && last.file.layer == Layer::Staged);
            let Some(staged) = staged else {
                joined.push(entry);
                continue;
            };
            match (&staged.file.change, &entry.file.change) {
                // It is neither in the commit nor in the folder.
                (Kind::Added, Kind::Deleted) => continue,
                (Kind::Added, _) => entry.file.change = Kind::Added,
                (_, Kind::Deleted) => {}
                _ => entry.file.change = Kind::Modified,
            }
            both.insert(entry.file.path.clone());
            entry.base = match &staged.old {
                None => {
                    // An object name tells which hash the repository uses.
                    let sha256 = staged.new.as_ref().is_some_and(|new| new.len() == 64);
                    Some(Base::Empty(EMPTY_TREES[usize::from(sha256)]))
                }
                // Made again after its staged deletion.
                Some(old) if entry.file.layer == Layer::Untracked => {
                    entry.file.layer = Layer::Unstaged;
                    Some(Base::Blob(old.clone()))
                }
                Some(_) => Some(Base::Head),
            };
            entry.old = staged.old;
            entry.type_changed |= staged.type_changed;
            joined.push(entry);
        }
        *entries = joined;
        both
    }

    fn tracked_diff(git: &ReadContext, entries: &[Entry], deadline: Instant) -> Result<ReadOutput> {
        let mut args = vec!["--no-literal-pathspecs", "diff"];
        match &entries[0].base {
            Some(Base::Head) => args.push("HEAD"),
            Some(Base::Blob(blob)) => args.push(blob),
            Some(Base::Empty(tree)) => args.push(tree),
            None if entries[0].file.layer == Layer::Staged => args.push("--cached"),
            None => {}
        }
        args.extend([
            "--numstat",
            "-z",
            "--patch",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-renames",
            "--ignore-submodules=dirty",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--",
        ]);
        let pathspecs: Vec<_> = entries
            .iter()
            .flat_map(|entry| {
                // Beside a blob Git takes the one file and nothing else.
                let descendants = (!matches!(entry.base, Some(Base::Blob(_))))
                    .then(|| exclude_descendants(&entry.path));
                [Some(format!(":(top,literal){}", entry.path)), descendants]
            })
            .flatten()
            .collect();
        args.extend(pathspecs.iter().map(String::as_str));
        git.run(&args, None, PATCH_BYTES * entries.len(), deadline)
    }

    fn blobs_fit(entry: &Entry, sizes: &HashMap<String, u64>) -> bool {
        [&entry.old, &entry.new]
            .into_iter()
            .flatten()
            .all(|id| sizes.get(id).is_none_or(|size| *size <= FILE_BYTES as u64))
    }

    fn needs_stamp(entry: &Entry) -> bool {
        entry.file.layer == Layer::Unstaged && entry.file.change != Kind::Deleted
    }

    fn verify_stamp(root: &File, entry: &Entry, before: Option<working_file::Stamp>) -> Result<()> {
        if let Some(before) = before
            && working_file::stamp(root, Path::new(&entry.path)).ok() != Some(before)
        {
            return Err(changed());
        }
        Ok(())
    }

    pub(super) fn read(
        workspace: &Path,
        saved_session: bool,
        include_patch: bool,
        deadline: Instant,
    ) -> Result<WorkspaceChangesData> {
        let wanted = Wanted {
            saved_session,
            include_patch,
            joined: false,
            path: None,
        };
        read_wanted(workspace, wanted, deadline).map(|(data, _)| data)
    }

    pub(super) fn read_uncommitted(
        workspace: &Path,
        path: Option<&str>,
        deadline: Instant,
    ) -> Result<UncommittedChanges> {
        let wanted = Wanted {
            saved_session: true,
            include_patch: path.is_some(),
            joined: true,
            path,
        };
        let (data, partly_staged) = read_wanted(workspace, wanted, deadline)?;
        Ok(UncommittedChanges {
            data,
            partly_staged,
        })
    }

    struct Wanted<'a> {
        saved_session: bool,
        include_patch: bool,
        /// Each path once, compared with the last commit.
        joined: bool,
        /// Only this path of the workspace.
        path: Option<&'a str>,
    }

    fn read_wanted(
        workspace: &Path,
        wanted: Wanted<'_>,
        deadline: Instant,
    ) -> Result<(WorkspaceChangesData, HashSet<String>)> {
        let Wanted {
            saved_session,
            include_patch,
            joined,
            path,
        } = wanted;
        let no_list = |data| Ok((data, HashSet::new()));
        // A read admitted too late does no I/O at all.
        if Instant::now() >= deadline {
            return Err(CheckpointError::Incomplete(
                "Git preview timed out. Refresh to try again.".into(),
            ));
        }
        let selected_workspace = workspace;
        let Ok(workspace) = bytebite_code_contracts::path_spelling::canonical(workspace) else {
            return no_list(WorkspaceChangesData::Unavailable {
                message: "Workspace folder is unavailable.".into(),
            });
        };
        if saved_session && workspace != selected_workspace {
            return no_list(WorkspaceChangesData::Unavailable {
                message: "Workspace folder is unavailable.".into(),
            });
        }
        let workspace_fd =
            open_directory(&workspace).map_err(|source| crate::CheckpointError::Io {
                operation: "open workspace".into(),
                source,
            })?;
        let workspace_identity = folder_identity(&workspace_fd)
            .map_err(|_| invalid("Workspace is unavailable"))?
            .ok_or_else(|| invalid("Workspace is not a directory"))?;
        let discovered = git_read::discover(
            &workspace_fd,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--show-toplevel",
                DIRECTORIES[0],
                DIRECTORIES[1],
            ],
            META,
            deadline,
        )?;
        if !discovered.status.success()
            && String::from_utf8_lossy(&discovered.stderr).contains("not a git repository")
        {
            return no_list(WorkspaceChangesData::NoGit);
        }
        let discovered = git_read::checked(discovered)?;
        let printed: Vec<_> = discovered.split(|byte| *byte == b'\n').collect();
        // A newline inside one of the folders makes the output ambiguous.
        let (top, git) = if let [root, git, common, []] = *printed {
            let git = vec![git_directory(git)?, git_directory(common)?];
            (root.to_vec(), Some(git))
        } else {
            let mut root = git_read::checked(git_read::discover(
                &workspace_fd,
                &["rev-parse", "--show-toplevel"],
                META,
                deadline,
            )?)?;
            root.pop();
            (root, None)
        };
        let root = worktree_root(text(&top)?)
            .and_then(|root| open_directory(&root).map(|root_fd| (root, root_fd)));
        let (root, root_fd) = root.map_err(|source| crate::CheckpointError::Io {
            operation: "open Git worktree".into(),
            source,
        })?;
        let identity = folder_identity(&root_fd)
            .ok()
            .flatten()
            .ok_or_else(|| invalid("Git worktree is unavailable"))?;
        let git_identity = match git {
            Some(git) => git,
            None => git_directories(&root_fd, deadline)?,
        };
        let scope = workspace
            .strip_prefix(&root)
            .map_err(|_| invalid("Git root does not contain the workspace"))?;
        let scope_text = if scope.as_os_str().is_empty() {
            ".".to_owned()
        } else {
            pathspec(scope).ok_or_else(|| invalid("Non-UTF-8 workspace path"))?
        };
        // Git reports and compares only this path. The folder check before and
        // after stays the one of the whole workspace.
        let status_scope = match path {
            Some(path) => {
                let path = scope.join(path);
                working_file::validate(&path)?;
                pathspec(&path).ok_or_else(|| invalid("Non-UTF-8 workspace path"))?
            }
            None => scope_text.clone(),
        };
        let git = match read_context::prepare(
            &root_fd,
            &git_identity[0].0,
            &git_identity[1].0,
            deadline,
        )? {
            Prepared::Ready(git) => git,
            Prepared::Unsupported(message) => {
                return no_list(WorkspaceChangesData::Unavailable {
                    message: message.into(),
                });
            }
        };
        let before = status(&git, &status_scope, deadline)?;
        let (mut entries, omitted) =
            status_entries(complete_records(&before.0, before.1)?, scope, MAX_ENTRIES)?;
        #[cfg_attr(unix, allow(unused_mut))]
        let mut truncated = before.1 || omitted;
        #[cfg(windows)]
        let listing = {
            let mut listed = untracked_listing::list(
                &git,
                &workspace_fd,
                if scope.as_os_str().is_empty() {
                    ""
                } else {
                    &scope_text
                },
                MAX_ENTRIES - entries.len(),
                deadline,
            )?;
            untracked_listing::below_links(&mut entries, &listed.linked_folders);
            truncated |= listed.truncated;
            entries.append(&mut listed.entries);
            listed
        };
        if let Some(path) = path {
            // A literal path also matches what is below a folder of that name.
            entries.retain(|entry| entry.file.path == path);
        }
        #[cfg(test)]
        if let Some(edit) = tests::AFTER_STATUS.take() {
            edit(&root);
        }
        // A listed path whose attributes request a configured filter would
        // read differently without it, and the private context runs none.
        if let Some(message) =
            git.requested_filter(entries.iter().map(|entry| entry.path.as_str()), deadline)?
        {
            return no_list(WorkspaceChangesData::Unavailable {
                message: message.into(),
            });
        }
        entries.sort_by(|left, right| left.file.path.cmp(&right.file.path));
        let partly_staged = if joined {
            join_layers(&mut entries)
        } else {
            HashSet::new()
        };
        let sizes = sizes(&git, &entries, deadline)?;
        let mut total = 0;
        let mut start = 0;
        let mut batch_end = 0;
        while start < entries.len() {
            let remaining = TOTAL_BYTES - total;
            if start >= batch_end {
                let batch_length = entries[start..]
                    .iter()
                    .take(if remaining == 0 { 0 } else { DIFF_BATCH })
                    .take_while(|entry| batchable(entry, &entries[start].file.layer, &sizes))
                    .count();
                batch_end = start + batch_length;
                if batch_length > 1
                    && let Some(bytes) = read_batch(
                        &git,
                        &root_fd,
                        &mut entries[start..batch_end],
                        include_patch,
                        remaining,
                        deadline,
                        #[cfg(test)]
                        &root,
                    )?
                {
                    total += bytes;
                    start = batch_end;
                    continue;
                }
            }

            let entry = &mut entries[start];
            start += 1;
            if entry.file.availability != Availability::Ready {
                continue;
            }
            if remaining == 0 || !blobs_fit(entry, &sizes) {
                mark(
                    &mut entry.file,
                    Availability::Large,
                    "Workspace preview limit reached.",
                );
                continue;
            }
            let bytes = if entry.file.layer == Layer::Untracked {
                match working_file::read(&root_fd, Path::new(&entry.path), FILE_BYTES) {
                    Ok(Some(file)) => {
                        untracked(entry, file, PATCH_BYTES.min(remaining), include_patch)?
                    }
                    Ok(None) => {
                        mark(
                            &mut entry.file,
                            Availability::Large,
                            "This file exceeds the preview limit.",
                        );
                        0
                    }
                    Err(error) => {
                        mark(
                            &mut entry.file,
                            Availability::Unsupported,
                            &error.to_string(),
                        );
                        0
                    }
                }
            } else {
                // Git status cannot detect an edit to an already modified
                // file. Verify its no-follow metadata across Git's read.
                let before = if needs_stamp(entry) {
                    match working_file::diff_stamp(&root_fd, Path::new(&entry.path), FILE_BYTES) {
                        Ok(Some(stamp)) => Some(stamp),
                        Ok(None) => {
                            mark(
                                &mut entry.file,
                                Availability::Large,
                                "This file exceeds the preview limit.",
                            );
                            continue;
                        }
                        Err(error @ CheckpointError::WorkspaceChanged(_)) => return Err(error),
                        Err(error) => {
                            mark(
                                &mut entry.file,
                                Availability::Unsupported,
                                &error.to_string(),
                            );
                            continue;
                        }
                    }
                } else {
                    None
                };
                let output = tracked_diff(&git, std::slice::from_ref(entry), deadline)?;
                #[cfg(test)]
                tests::after_diff(&root.join(&entry.path));
                verify_stamp(&root_fd, entry, before)?;
                single_patch(entry, output, include_patch)?
            };
            if bytes > remaining {
                mark(
                    &mut entry.file,
                    Availability::Large,
                    "Workspace preview limit reached.",
                );
            } else {
                total += bytes;
            }
        }
        let after =
            path_identity(&root).map_err(|_| invalid("Git worktree changed while reading"))?;
        let selected_after = path_identity(&workspace)
            .map_err(|_| invalid("Workspace folder changed while reading"))?;
        if identity != after
            || workspace_identity != selected_after
            || bytebite_code_contracts::path_spelling::canonical(selected_workspace)
                .ok()
                .as_ref()
                != Some(&workspace)
            || git_directories(&root_fd, deadline)? != git_identity
            || status(&git, &status_scope, deadline)? != before
        {
            return Err(changed());
        }
        #[cfg(windows)]
        if !listing.unchanged(&workspace_fd)? {
            return Err(changed());
        }
        let files = entries
            .into_iter()
            .filter(|entry| !entry.unchanged)
            .map(|entry| entry.file)
            .collect();
        Ok((
            WorkspaceChangesData::Ready { files, truncated },
            partly_staged,
        ))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::cell::Cell;

        thread_local! {
            pub(super) static AFTER_STATUS: Cell<Option<fn(&Path)>> = const { Cell::new(None) };
            static DIFF_READS: Cell<usize> = const { Cell::new(0) };
            static AFTER_DIFF: Cell<Option<fn(&Path)>> = const { Cell::new(None) };
        }

        /// Runs between `git diff` and the file comparison, standing in for an
        /// edit that lands while Git reads the file.
        pub(super) fn after_diff(file: &Path) {
            if let Some(edit) = AFTER_DIFF.get() {
                edit(file);
            }
        }

        fn limit() -> Instant {
            Instant::now() + super::super::WORKSPACE_CHANGES_LIMIT
        }

        fn git(root: &Path, args: &[&str]) {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        #[test]
        fn a_read_admitted_past_its_deadline_does_no_io() {
            let temp = tempfile::tempdir().unwrap();
            // A missing folder would read as unavailable if the read opened it.
            let result = read(&temp.path().join("missing"), false, true, Instant::now());
            assert!(
                matches!(&result, Err(CheckpointError::Incomplete(message)) if message.contains("timed out")),
                "{result:?}"
            );
        }

        #[test]
        fn clean_status_is_rechecked_before_returning() {
            let temp = tempfile::tempdir().unwrap();
            git(temp.path(), &["init", "-q"]);
            AFTER_STATUS.set(Some(|root| {
                std::fs::write(root.join("late"), "new").unwrap()
            }));
            let result = read(temp.path(), false, true, limit());
            assert!(
                matches!(result, Err(CheckpointError::WorkspaceChanged(_))),
                "{result:?}"
            );
        }

        #[test]
        fn near_limit_batches_read_each_diff_once_and_keep_later_small_patches() {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            git(root, &["init", "-q"]);
            for i in 0..17 {
                let kib = match i {
                    0..8 => 250,
                    8..16 => 64,
                    _ => 1,
                };
                std::fs::write(root.join(format!("file-{i:02}")), "x".repeat(kib * 1024)).unwrap();
            }
            git(root, &["add", "."]);
            DIFF_READS.set(0);
            AFTER_DIFF.set(Some(|_| DIFF_READS.set(DIFF_READS.get() + 1)));
            let result = read(root, false, true, limit());
            AFTER_DIFF.set(None);
            let WorkspaceChangesData::Ready {
                files,
                truncated: false,
            } = result.unwrap()
            else {
                panic!()
            };
            assert_eq!(files.len(), 17);
            assert!(files[..8].iter().all(|file| file.patch.is_some()));
            assert!(
                files[8..16]
                    .iter()
                    .all(|file| file.availability == Availability::Large && file.patch.is_none())
            );
            assert!(files[16].patch.is_some());
            assert_eq!(DIFF_READS.get(), 17);
        }

        #[test]
        fn edit_during_diff_with_unchanged_status_is_reported() {
            let temp = tempfile::tempdir().unwrap();
            let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
            git(&root, &["init", "-q"]);
            git(&root, &["config", "user.name", "ByteBite Code test"]);
            git(&root, &["config", "user.email", "test@example.invalid"]);
            std::fs::write(root.join("tracked"), "before\n").unwrap();
            std::fs::write(root.join("second"), "first\n").unwrap();
            git(&root, &["add", "."]);
            git(&root, &["commit", "-qm", "baseline"]);
            std::fs::write(root.join("tracked"), "after\n").unwrap();
            std::fs::write(root.join("second"), "second\n").unwrap();
            assert!(matches!(
                read(&root, false, true, limit()),
                Ok(WorkspaceChangesData::Ready { .. })
            ));

            // Same size and still modified: the status listing cannot see it.
            AFTER_DIFF.set(Some(|file| {
                if file.ends_with("tracked") {
                    std::fs::write(file, "later\n").unwrap();
                }
            }));
            let result = read(&root, false, true, limit());
            AFTER_DIFF.set(None);
            assert!(
                matches!(result, Err(CheckpointError::WorkspaceChanged(_))),
                "{result:?}"
            );
            assert_eq!(std::fs::read(root.join("tracked")).unwrap(), b"later\n");
        }
    }
}
