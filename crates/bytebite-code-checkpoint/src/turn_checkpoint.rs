use crate::{
    CheckpointError, GitRepository, IgnoredFiles, Result, TurnCheckpointBudget, capture,
    git_process::{self, Location},
    repository_identity::Binding,
    turn_budget, turn_capture,
    verified_files::{self, VerifiedFiles},
};
#[cfg(unix)]
use std::os::unix::{
    ffi::OsStringExt,
    fs::{DirBuilderExt, OpenOptionsExt},
};
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const SCRATCH_PREFIX: &str = "attempt-";
/// Turns whose first checkpoint is held at once. The second one exists only
/// while its worker compares the two, so it needs no place of its own.
const MAX_BASELINES: usize = 16;
const MAX_HISTORY_COMMITS: usize = 256;
/// Bounds on what one Turn's saved record names. Files beyond them count as ordinary changes.
const MAX_FILES: usize = 24;
const MAX_FILE_PATH_BYTES: usize = 4096;
/// Files a reader looks at rather than reads as a diff.
const VIEWED_EXTENSIONS: &[&str] = &[
    "pdf", "docx", "pptx", "xlsx", "csv", "tsv", "png", "apng", "jpg", "jpeg", "gif", "webp",
    "svg", "mp4", "mov", "m4v", "webm", "ogv", "mp3", "m4a", "wav", "flac", "ogg", "opus", "aac",
];
const DIFF_OPTIONS: &[&str] = &[
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--no-renames",
    "--no-relative",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnChangesKind {
    Added,
    Deleted,
    Edited,
}

/// A document, picture or recording a Turn made or changed, as the Turn left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnFile {
    pub path: String,
    pub size: u64,
}

/// `files` are named one by one; every other field describes the remaining changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnChangesSummary {
    pub file_count: u32,
    pub additions: u64,
    pub deletions: u64,
    pub kind: Option<TurnChangesKind>,
    pub single_path: Option<String>,
    pub files: Vec<TurnFile>,
}

/// Application-owned scratch storage. Open once at startup under a private
/// app state directory, outside any workspace. The lease stays alive as long
/// as any endpoint exists. Opening the store reaps attempts from a dead owner.
///
/// The lease is an exclusive lock on the `lease` file, which the system
/// releases when its owner ends, however it ends; a second owner is refused
/// rather than let reap the first one's attempts. On Windows the lease file
/// is also held open without delete sharing, so nobody can remove or replace
/// it while it is locked. Private files follow the profile's own access
/// control there; there are no mode bits.
#[derive(Clone, Debug)]
pub struct TurnCheckpointStore(Arc<Store>);

#[derive(Debug)]
struct Store {
    root: PathBuf,
    _lease: File,
    baselines: AtomicUsize,
}

impl TurnCheckpointStore {
    pub fn open(app_state: &Path) -> Result<Self> {
        let root = app_state.join("turn-checkpoints");
        let mut folder = fs::DirBuilder::new();
        folder.recursive(true);
        #[cfg(unix)]
        folder.mode(0o700);
        folder
            .create(&root)
            .map_err(|source| io("create Turn checkpoint store", source))?;
        let root = bytebite_code_contracts::path_spelling::canonical(&root)
            .map_err(|source| io("resolve Turn checkpoint store", source))?;
        let mut lease = OpenOptions::new();
        lease.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        lease.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        // Without delete sharing; a link in its place is opened itself, never
        // followed.
        #[cfg(windows)]
        {
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
            };
            lease
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let lease = lease
            .open(root.join("lease"))
            .map_err(|source| io("open Turn checkpoint lease", source))?;
        lease.try_lock().map_err(|error| {
            CheckpointError::Incomplete(format!("Cannot lock Turn checkpoint store: {error}"))
        })?;
        for entry in
            fs::read_dir(&root).map_err(|source| io("scan Turn checkpoint store", source))?
        {
            let entry = entry.map_err(|source| io("read Turn checkpoint store entry", source))?;
            if entry
                .file_name()
                .as_encoded_bytes()
                .starts_with(SCRATCH_PREFIX.as_bytes())
            {
                let kind = entry
                    .file_type()
                    .map_err(|source| io("inspect old Turn checkpoint", source))?;
                if kind.is_dir() {
                    fs::remove_dir_all(entry.path())
                } else {
                    fs::remove_file(entry.path())
                }
                .map_err(|source| io("reap old Turn checkpoint", source))?;
            }
        }
        verified_files::sweep(&root);
        Ok(Self(Arc::new(Store {
            root,
            _lease: lease,
            baselines: AtomicUsize::new(0),
        })))
    }

    /// The checkpoint a Turn is compared with later.
    pub fn capture(
        &self,
        repository: &GitRepository,
        budget: &TurnCheckpointBudget,
    ) -> Result<TurnCheckpoint> {
        self.capture_with(repository, budget, || {
            BaselineSlot::reserve(&self.0).map(Some)
        })
    }

    /// The checkpoint that ends the Turn `before` began. Every running Turn
    /// can end, however many hold a baseline.
    pub fn capture_after(
        &self,
        _before: &TurnCheckpoint,
        repository: &GitRepository,
        budget: &TurnCheckpointBudget,
    ) -> Result<TurnCheckpoint> {
        self.capture_with(repository, budget, || Ok(None))
    }

    fn capture_with(
        &self,
        repository: &GitRepository,
        budget: &TurnCheckpointBudget,
        slot: impl FnOnce() -> Result<Option<BaselineSlot>>,
    ) -> Result<TurnCheckpoint> {
        turn_budget::run(budget, || {
            repository.ensure_root_scope()?;
            // The workspace stays pinned until this capture ends.
            #[cfg(windows)]
            let _pin = repository.identity.pin()?;
            if self.0.root.starts_with(repository.root()) {
                return Err(CheckpointError::Invalid(
                    "Turn checkpoint scratch is inside the workspace".into(),
                ));
            }
            capture::check_repository_permissions(repository)?;
            let captured_at_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| invalid("System clock is before the Unix epoch"))?
                .as_millis()
                .try_into()
                .map_err(|_| invalid("Turn checkpoint time is out of range"))?;
            let head = read_head(repository)?;
            let slot = slot()?;
            let directory = self.0.scratch()?;
            let (index, stages) = capture::read_index(repository, directory.path())?;
            let mut verified = VerifiedFiles::open(&self.0.root, repository);
            let tree = turn_capture::capture(
                repository,
                IgnoredFiles::RespectGitExcludes,
                directory.path(),
                &index,
                &stages,
                &mut verified,
            );
            verified.save(tree.is_ok());
            let tree = tree?;
            if head != read_head(repository)? {
                return Err(CheckpointError::WorkspaceChanged(
                    "HEAD moved while capturing a Turn checkpoint".into(),
                ));
            }
            fs::remove_file(index).map_err(|source| io("remove private Turn index", source))?;
            Ok(TurnCheckpoint {
                directory,
                _slot: slot,
                store: Arc::clone(&self.0),
                root: repository.root.clone(),
                binding: repository.identity.binding.clone(),
                tree,
                head,
                captured_at_ms,
            })
        })
    }
}

impl Store {
    fn scratch(&self) -> Result<tempfile::TempDir> {
        tempfile::Builder::new()
            .prefix(SCRATCH_PREFIX)
            .tempdir_in(&self.root)
            .map_err(|source| io("create Turn checkpoint scratch directory", source))
    }
}

#[derive(Debug)]
struct BaselineSlot(Arc<Store>);

impl BaselineSlot {
    fn reserve(store: &Arc<Store>) -> Result<Self> {
        store
            .baselines
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < MAX_BASELINES).then_some(count + 1)
            })
            .map_err(|_| turn_budget::limit("retained endpoint"))?;
        Ok(Self(Arc::clone(store)))
    }
}

impl Drop for BaselineSlot {
    fn drop(&mut self) {
        self.0.baselines.fetch_sub(1, Ordering::Release);
    }
}

/// An immutable temporary snapshot. Dropping it removes its private objects.
#[derive(Debug)]
pub struct TurnCheckpoint {
    directory: tempfile::TempDir,
    _slot: Option<BaselineSlot>,
    store: Arc<Store>,
    root: PathBuf,
    binding: Binding,
    tree: String,
    head: Option<String>,
    captured_at_ms: u64,
}

impl TurnCheckpoint {
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn tree_oid(&self) -> &str {
        &self.tree
    }

    pub fn head_oid(&self) -> Option<&str> {
        self.head.as_deref()
    }

    pub fn captured_at_ms(&self) -> u64 {
        self.captured_at_ms
    }
}

fn io(operation: &str, source: std::io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: operation.into(),
        source,
    }
}

fn invalid(message: &str) -> CheckpointError {
    CheckpointError::Invalid(message.into())
}

fn read_head(repository: &GitRepository) -> Result<Option<String>> {
    let run = |args: &[&str]| git_process::output(repository, Location::Worktree, None, args);
    let args = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
    let output = run(&args)?;
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        let args = ["symbolic-ref", "--quiet", "HEAD"];
        let reference = git_process::checked_turn(&args, run(&args)?)?;
        let reference = std::str::from_utf8(&reference)
            .ok()
            .and_then(|value| value.strip_suffix('\n'))
            .filter(|value| value.starts_with("refs/heads/"))
            .ok_or_else(|| invalid("Invalid symbolic HEAD"))?;
        let exists = run(&["show-ref", "--exists", reference])?;
        if exists.status.code() == Some(2) {
            return Ok(None);
        }
        return Err(invalid("HEAD does not resolve to a Git commit"));
    }
    git_process::object_id(&git_process::checked_turn(&args, output)?).map(Some)
}

/// Compare under the default deadline. Drop both endpoints after use.
pub fn compare_turn_checkpoints(
    repository: &GitRepository,
    before: &TurnCheckpoint,
    after: &TurnCheckpoint,
) -> Result<TurnChangesSummary> {
    compare_turn_checkpoints_with_budget(
        repository,
        before,
        after,
        &TurnCheckpointBudget::default(),
    )
}

/// Compare with a deadline and cancellation signal supplied by the caller.
pub fn compare_turn_checkpoints_with_budget(
    repository: &GitRepository,
    before: &TurnCheckpoint,
    after: &TurnCheckpoint,
    budget: &TurnCheckpointBudget,
) -> Result<TurnChangesSummary> {
    turn_budget::run(budget, || {
        repository.ensure_root_scope()?;
        for endpoint in [before, after] {
            if endpoint.root != repository.root || endpoint.binding != repository.identity.binding {
                return Err(invalid(
                    "Turn checkpoint belongs to a different Git workspace or repository",
                ));
            }
        }
        if before.tree == after.tree {
            return Ok(TurnChangesSummary::default());
        }
        let git = Comparison::new(repository, before, after)?;
        let mut changes = git.changes(&before.tree, &after.tree)?;
        if let (Some(start), Some(end)) = (before.head_oid(), after.head_oid())
            && start != end
        {
            let evidence = git.import_evidence(before, after, start, end)?;
            changes.retain(|path, _| evidence.contains(path));
        }
        let summary = git.summarize(before, after, changes)?;
        repository.identity.verify()?;
        Ok(summary)
    })
}

struct Comparison {
    directory: tempfile::TempDir,
    alternates: OsString,
    attributes: String,
    shallow: bool,
}

impl Comparison {
    fn new(
        repository: &GitRepository,
        before: &TurnCheckpoint,
        after: &TurnCheckpoint,
    ) -> Result<Self> {
        let directory = before.store.scratch()?;
        let format = if before.tree.len() == 64 {
            "sha256"
        } else {
            "sha1"
        };
        let git = isolated_git(directory.path());
        let format_arg = format!("--object-format={format}");
        let args = ["init", "--quiet", "--template=", &format_arg];
        git_process::checked_turn(&args, turn_budget::git(git, &args, None)?)?;
        let alternates = [
            repository.identity.common_path.join("objects"),
            before.directory.path().join("objects"),
            after.directory.path().join("objects"),
        ];
        let alternates = quote_alternates(alternates.iter().map(|path| path.as_os_str()));
        let shallow = repository
            .identity
            .common_path
            .join("shallow")
            .try_exists()
            .map_err(|source| io("inspect shallow Git history", source))?;
        Ok(Self {
            directory,
            alternates,
            attributes: after.tree.clone(),
            shallow,
        })
    }

    fn output(&self, args: &[&str], input: Option<Vec<u8>>) -> Result<std::process::Output> {
        let mut command = isolated_git(self.directory.path());
        command
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &self.alternates)
            .env("GIT_ATTR_SOURCE", &self.attributes);
        let merge_scratch = self.directory.path().join(".git/objects");
        let scratch = args
            .contains(&"--remerge-diff")
            .then_some(merge_scratch.as_path());
        turn_budget::git_with_merge_scratch(command, args, input, scratch)
    }

    fn run(&self, args: &[&str], input: Option<Vec<u8>>) -> Result<Vec<u8>> {
        git_process::checked_turn(args, self.output(args, input)?)
    }

    fn diff(&self, format: &str, before: &str, after: &str) -> Result<Vec<u8>> {
        self.run(
            &[
                &["diff"],
                DIFF_OPTIONS,
                &[format, "-z", before, after, "--"],
            ]
            .concat(),
            None,
        )
    }

    fn changes(&self, before: &str, after: &str) -> Result<BTreeMap<Vec<u8>, TurnChangesKind>> {
        let output = self.diff("--name-status", before, after)?;
        let mut records = nul_records(&output)?;
        let mut changes = BTreeMap::new();
        while let Some(status) = records.next() {
            let kind = match status {
                b"A" => TurnChangesKind::Added,
                b"D" => TurnChangesKind::Deleted,
                b"M" | b"T" => TurnChangesKind::Edited,
                _ => return Err(invalid("Invalid Git Turn path status")),
            };
            let path = records
                .next()
                .ok_or_else(|| invalid("Missing Git Turn path"))?;
            if path.is_empty() || changes.insert(path.to_vec(), kind).is_some() {
                return Err(invalid("Duplicate or empty Git Turn path"));
            }
        }
        Ok(changes)
    }

    fn import_evidence(
        &self,
        before: &TurnCheckpoint,
        after: &TurnCheckpoint,
        start: &str,
        end: &str,
    ) -> Result<BTreeSet<Vec<u8>>> {
        if self.shallow {
            return Err(CheckpointError::Incomplete(
                "Turn import filtering requires complete Git history".into(),
            ));
        }
        let mut paths = BTreeSet::new();
        for (head, tree) in [(start, &before.tree), (end, &after.tree)] {
            for path in nul_records(&self.diff("--name-only", head, tree)?)? {
                paths.insert(path.to_vec());
            }
        }
        let mut commits = Vec::new();
        let mut merges = Vec::new();
        self.commit_evidence(end, start, None, &mut commits, &mut merges)?;
        self.commit_evidence(
            start,
            end,
            Some(before.captured_at_ms),
            &mut commits,
            &mut merges,
        )?;
        if !commits.is_empty() {
            let output = self.commit_paths(&commits, false)?;
            paths.extend(nul_records(&output)?.map(<[u8]>::to_vec));
        }
        for (commit, parents) in merges {
            self.check_merge_inputs(&commit, &parents)?;
            let output = self.commit_paths(&[commit], true)?;
            paths.extend(nul_records(&output)?.map(<[u8]>::to_vec));
        }
        Ok(paths)
    }

    fn commit_evidence(
        &self,
        exclude: &str,
        include: &str,
        since_ms: Option<u64>,
        commits: &mut Vec<String>,
        merges: &mut Vec<(String, [String; 2])>,
    ) -> Result<()> {
        let range = format!("{exclude}..{include}");
        let max = format!("--max-count={}", MAX_HISTORY_COMMITS + 1);
        let output = self.run(
            &["rev-list", "--timestamp", "--parents", &max, &range, "--"],
            None,
        )?;
        let output =
            std::str::from_utf8(&output).map_err(|_| invalid("Invalid Git commit history"))?;
        for (index, line) in output.lines().enumerate() {
            if index >= MAX_HISTORY_COMMITS {
                return Err(turn_budget::limit("import history commit"));
            }
            let mut fields = line.split(' ');
            let timestamp: u64 = fields
                .next()
                .and_then(|field| field.parse().ok())
                .ok_or_else(|| invalid("Invalid Git commit timestamp"))?;
            // Git commit times have whole-second resolution. Compare against
            // the baseline's second so a commit later in that second is kept.
            if since_ms.is_some_and(|since| timestamp < since / 1000) {
                continue;
            }
            let oid = |field: &str| git_process::object_id(field.as_bytes());
            let commit = oid(fields
                .next()
                .ok_or_else(|| invalid("Missing Git commit ID"))?)?;
            match fields.collect::<Vec<_>>().as_slice() {
                [] | [_] => commits.push(commit),
                [left, right] => merges.push((commit, [oid(left)?, oid(right)?])),
                _ => {
                    return Err(CheckpointError::Unsupported(
                        "Git remerge diff requires a two-parent merge".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    fn commit_paths(&self, commits: &[String], remerge: bool) -> Result<Vec<u8>> {
        let mut input = commits.join("\n").into_bytes();
        input.push(b'\n');
        let mut args = [
            "log",
            "--no-walk=unsorted",
            "--stdin",
            "--format=",
            "--name-only",
            "-z",
        ]
        .to_vec();
        args.extend(DIFF_OPTIONS);
        if remerge {
            args.push("--remerge-diff");
        }
        self.run(&args, Some(input))
    }

    fn check_merge_inputs(&self, commit: &str, parents: &[String; 2]) -> Result<()> {
        let args = ["merge-base", "--all", &parents[0], &parents[1]];
        let output = self.output(&args, None)?;
        let bases = if output.status.code() == Some(1)
            && output.stderr.is_empty()
            && output.stdout.is_empty()
        {
            Vec::new()
        } else {
            git_process::checked_turn(&args, output)?
        };
        let bases = std::str::from_utf8(&bases).map_err(|_| invalid("Invalid Git merge bases"))?;
        let mut objects = BTreeMap::new();
        for tree in std::iter::once(commit)
            .chain(parents.iter().map(String::as_str))
            .chain(bases.lines())
        {
            let entries = self.run(&["ls-tree", "-rlz", tree, "--"], None)?;
            let mut count = 0;
            for entry in nul_records(&entries)? {
                count += 1;
                if count > 4096 {
                    return Err(turn_budget::limit("merge tree path"));
                }
                let (metadata, _) = split_byte(entry, b'\t')?;
                let (object, size) = std::str::from_utf8(metadata)
                    .ok()
                    .and_then(|text| {
                        let mut fields = text.split_ascii_whitespace();
                        (fields.nth(1)? == "blob").then_some(())?;
                        Some((fields.next()?, fields.next()?.parse::<usize>().ok()?))
                    })
                    .ok_or_else(|| invalid("Invalid or unsupported Git merge tree entry"))?;
                objects.insert(object.to_string(), size);
            }
        }
        turn_budget::charge_object_bytes(objects.into_values())
    }

    /// Take the files a reader looks at out of `changes`.
    fn take_files(
        &self,
        tree: &str,
        changes: &mut BTreeMap<Vec<u8>, TurnChangesKind>,
    ) -> Result<Vec<TurnFile>> {
        let mut bytes = 0;
        let paths: Vec<String> = changes
            .iter()
            .filter(|(_, kind)| **kind != TurnChangesKind::Deleted)
            .filter_map(|(path, _)| std::str::from_utf8(path).ok())
            // A leading colon is Git pathspec syntax, not a literal name.
            .filter(|path| is_viewed(path) && !path.starts_with(':'))
            .filter(|path| {
                let fits = bytes + path.len() <= MAX_FILE_PATH_BYTES;
                if fits {
                    bytes += path.len();
                }
                fits
            })
            .take(MAX_FILES)
            .map(str::to_owned)
            .collect();
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let mut args = vec!["ls-tree", "-lz", tree, "--"];
        args.extend(paths.iter().map(String::as_str));
        let output = self.run(&args, None)?;
        let mut files = Vec::new();
        for entry in nul_records(&output)? {
            let (metadata, path) = split_byte(entry, b'\t')?;
            let metadata = std::str::from_utf8(metadata)
                .map_err(|_| invalid("Invalid Git Turn file entry"))?;
            let fields: Vec<_> = metadata.split_ascii_whitespace().collect();
            // A symlink or a submodule is not a file the reader can open.
            let ["100644" | "100755", "blob", _, size] = fields.as_slice() else {
                continue;
            };
            let size = size
                .parse()
                .map_err(|_| invalid("Invalid Git Turn file size"))?;
            if changes.remove(path).is_none() {
                return Err(invalid("Unexpected Git Turn file"));
            }
            let path =
                String::from_utf8(path.to_vec()).map_err(|_| invalid("Turn path is not UTF-8"))?;
            files.push(TurnFile { path, size });
        }
        Ok(files)
    }

    fn summarize(
        &self,
        before: &TurnCheckpoint,
        after: &TurnCheckpoint,
        mut changes: BTreeMap<Vec<u8>, TurnChangesKind>,
    ) -> Result<TurnChangesSummary> {
        let mut summary = TurnChangesSummary {
            files: self.take_files(&after.tree, &mut changes)?,
            ..Default::default()
        };
        if changes.is_empty() {
            return Ok(summary);
        }
        let mut seen = BTreeSet::new();
        let output = self.diff("--numstat", &before.tree, &after.tree)?;
        for record in nul_records(&output)? {
            let (added, rest) = split_byte(record, b'\t')?;
            let (deleted, path) = split_byte(rest, b'\t')?;
            if changes.contains_key(path) {
                let (additions, deletions) = line_counts(added, deleted)?;
                summary.additions = summary
                    .additions
                    .checked_add(additions)
                    .ok_or_else(|| invalid("Git addition count overflowed"))?;
                summary.deletions = summary
                    .deletions
                    .checked_add(deletions)
                    .ok_or_else(|| invalid("Git deletion count overflowed"))?;
                seen.insert(path);
            }
        }
        if seen.len() != changes.len() {
            return Err(invalid("Missing Git Turn line statistics"));
        }
        summary.file_count = changes
            .len()
            .try_into()
            .map_err(|_| invalid("Git path count overflowed"))?;
        let first_kind = *changes.first_key_value().unwrap().1;
        summary.kind = Some(if changes.values().all(|kind| *kind == first_kind) {
            first_kind
        } else {
            TurnChangesKind::Edited
        });
        if summary.file_count == 1 {
            let (path, _) = changes.into_iter().next().unwrap();
            summary.single_path =
                Some(String::from_utf8(path).map_err(|_| invalid("Turn path is not UTF-8"))?);
        }
        Ok(summary)
    }
}

fn is_viewed(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            VIEWED_EXTENSIONS
                .iter()
                .any(|viewed| extension.eq_ignore_ascii_case(viewed))
        })
}

fn isolated_git(directory: &Path) -> std::process::Command {
    let mut command = git_process::base_command();
    command
        .current_dir(directory)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env(
            "GIT_CEILING_DIRECTORIES",
            directory.parent().unwrap_or(directory),
        );
    command
}

pub(crate) fn quote_alternates<'a>(paths: impl IntoIterator<Item = &'a OsStr>) -> OsString {
    let mut value = Vec::new();
    for path in paths {
        if !value.is_empty() {
            value.push(ALTERNATES_SEPARATOR);
        }
        git_process::quote_path(path, &mut value);
    }
    quoted_os_string(value)
}

#[cfg(unix)]
fn quoted_os_string(value: Vec<u8>) -> OsString {
    OsString::from_vec(value)
}

/// Every byte is ASCII: the quoting escapes the rest.
#[cfg(windows)]
fn quoted_os_string(value: Vec<u8>) -> OsString {
    String::from_utf8(value)
        .expect("quoted paths are ASCII")
        .into()
}

/// Git separates alternate object directories as it separates PATH entries.
#[cfg(unix)]
const ALTERNATES_SEPARATOR: u8 = b':';
#[cfg(windows)]
const ALTERNATES_SEPARATOR: u8 = b';';

fn nul_records(output: &[u8]) -> Result<impl Iterator<Item = &[u8]>> {
    let records = if output.is_empty() {
        output
    } else {
        output
            .strip_suffix(&[0])
            .ok_or_else(|| invalid("Truncated Git path output"))?
    };
    Ok(records
        .split(|byte| *byte == 0)
        .take(if output.is_empty() { 0 } else { usize::MAX }))
}

fn split_byte(bytes: &[u8], delimiter: u8) -> Result<(&[u8], &[u8])> {
    let index = bytes
        .iter()
        .position(|byte| *byte == delimiter)
        .ok_or_else(|| invalid("Malformed Git Turn statistics"))?;
    Ok((&bytes[..index], &bytes[index + 1..]))
}

fn line_counts(added: &[u8], deleted: &[u8]) -> Result<(u64, u64)> {
    if added == b"-" && deleted == b"-" {
        return Ok((0, 0));
    }
    let number = |field: &[u8]| {
        std::str::from_utf8(field)
            .ok()
            .and_then(|text| text.parse::<u64>().ok())
            .ok_or_else(|| invalid("Invalid Git Turn line count"))
    };
    Ok((number(added)?, number(deleted)?))
}
