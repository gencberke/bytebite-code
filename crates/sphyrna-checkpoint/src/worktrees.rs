//! Linked Git worktrees for Sessions (GEN-74, `docs/specs/session-worktrees.md`):
//! list a repository's worktrees, create one on a new branch from a base
//! commit, check one is still registered, count what removing it would delete,
//! and remove it. Every change goes through Git; nothing here deletes a folder
//! itself. Git runs with the checkpoint library's process settings (inherited
//! `GIT_*` cleared, hooks and fsmonitor off).
use crate::git_process;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// How long a read-only probe may run.
const PROBE_LIMIT: Duration = Duration::from_secs(5);
/// How long a removal may run before Git is asked to stop.
const REMOVE_LIMIT: Duration = Duration::from_secs(120);
/// How long Git has to exit once asked to stop.
const STOP_GRACE: Duration = Duration::from_secs(10);
/// The branch prefix of a new worktree, after T3 Code's temporary `t3/<hex>`.
pub const WORKTREE_BRANCH_PREFIX: &str = "bytebite";
const OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Where a workspace sits in its repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryLocation {
    /// The repository's common Git directory, shared by all its worktrees.
    pub common_dir: PathBuf,
    /// The top folder of the checkout the workspace lies in.
    pub root: PathBuf,
    /// The workspace relative to `root`; empty at the top.
    pub subfolder: PathBuf,
    /// The repository's main checkout; absent for a bare repository.
    pub main: Option<PathBuf>,
}

impl RepositoryLocation {
    /// The repository's folder name, used to group its new worktrees.
    pub fn name(&self) -> String {
        let named = self.main.as_deref().unwrap_or(&self.common_dir);
        let named = if named.file_name().is_some_and(|name| name == ".git") {
            named.parent().unwrap_or(named)
        } else {
            named
        };
        named
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repository".into())
    }
}

/// A registered linked worktree (never the main checkout).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedWorktree {
    pub path: PathBuf,
    /// The checked-out branch; absent when HEAD is detached.
    pub branch: Option<String>,
    /// The checked-out commit.
    pub head: String,
    pub locked: bool,
    /// Git still registers it but its folder is gone.
    pub missing: bool,
}

/// The repository of a workspace and its linked worktrees, main checkout excluded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeListing {
    pub repository: RepositoryLocation,
    pub worktrees: Vec<LinkedWorktree>,
    /// The branch checked out in the workspace's own checkout; absent when
    /// HEAD is detached.
    pub checkout_branch: Option<String>,
}

/// A worktree a launch reserved: its branch, folder and base commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewWorktree {
    pub branch: String,
    pub folder: PathBuf,
    pub base_commit: String,
}

/// What removing a worktree would delete: changed tracked files and untracked files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorktreeDirt {
    pub changed: u32,
    pub untracked: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// Git removed the folder and its registration.
    Removed,
    /// The folder was already gone; Git dropped the registration.
    Pruned,
}

/// What cleaning up after a launch did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Discard {
    /// The launch's worktree and branch, as far as they existed, are gone.
    Cleaned,
    /// Something differs from what the launch reserved; it was left alone.
    Left(String),
}

/// The new branch's name: `bytebite/<token>`, or `bytebite-<token>` when a
/// branch named `bytebite` exists (Git cannot hold both).
pub fn worktree_branch_name(token: &str, prefix_is_branch: bool) -> String {
    let separator = if prefix_is_branch { '-' } else { '/' };
    format!("{WORKTREE_BRANCH_PREFIX}{separator}{token}")
}

/// The new worktree's folder, after T3 Code's naming: the repository's name,
/// then the branch with `/` as `-` cut to 23 bytes and 16 hex digits of
/// SHA-256 over the common Git directory, a NUL byte and the branch.
pub fn worktree_folder(
    worktrees_root: &Path,
    repository: &RepositoryLocation,
    branch: &str,
) -> PathBuf {
    let mut hash = Sha256::new();
    hash.update(repository.common_dir.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(branch.as_bytes());
    let digest = hash.finalize();
    let hex: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut prefix = String::new();
    for character in branch.replace('/', "-").chars() {
        if prefix.len() + character.len_utf8() > 23 {
            break;
        }
        prefix.push(character);
    }
    worktrees_root
        .join(repository.name())
        .join(format!("{prefix}-{hex}"))
}

/// The repository a workspace lies in and its registered linked worktrees.
pub fn list_worktrees(workspace: &Path) -> Result<WorktreeListing, String> {
    let repository = locate(workspace)?;
    let entries = registered(&repository.common_dir)?;
    let checkout_branch = entries
        .iter()
        .find(|entry| {
            !entry.bare
                && std::fs::canonicalize(&entry.path).unwrap_or_else(|_| entry.path.clone())
                    == repository.root
        })
        .and_then(|entry| entry.worktree.branch.clone());
    let worktrees = entries
        .into_iter()
        .filter(|entry| Some(&entry.path) != repository.main.as_ref() && !entry.bare)
        .map(|entry| entry.worktree)
        .collect();
    Ok(WorktreeListing {
        repository,
        worktrees,
        checkout_branch,
    })
}

/// Where a workspace sits in its repository, or why it has none.
pub fn locate(workspace: &Path) -> Result<RepositoryLocation, String> {
    let workspace = plain_directory(workspace)?;
    let output = probe(
        Some(&workspace),
        None,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
            "--show-toplevel",
        ],
    )?;
    if !output.status.success() {
        let message = message(&output.stderr);
        return Err(if message.contains("not a git repository") {
            "Not a Git repository.".into()
        } else {
            message
        });
    }
    let text = utf8(output.stdout)?;
    let mut lines = text.lines();
    let (Some(common), Some(root)) = (lines.next(), lines.next()) else {
        return Err("Git did not name the repository.".into());
    };
    let common_dir = canonical(Path::new(common))?;
    let root = canonical(Path::new(root))?;
    let subfolder = workspace
        .strip_prefix(&root)
        .map_err(|_| "The folder is not inside its Git checkout.".to_string())?
        .to_owned();
    let main = registered(&common_dir)?
        .into_iter()
        .next()
        .filter(|entry| !entry.bare)
        .map(|entry| entry.path);
    Ok(RepositoryLocation {
        common_dir,
        root,
        subfolder,
        main,
    })
}

/// The commit a base names: a local branch, or `HEAD` for the current commit.
pub fn resolve_base(repository: &RepositoryLocation, base: &str) -> Result<String, String> {
    let reference = if base == "HEAD" {
        "HEAD".to_string()
    } else {
        if base.starts_with('-') || base.is_empty() {
            return Err(format!(
                "Branch {base} no longer exists. Pick another base."
            ));
        }
        format!("refs/heads/{base}")
    };
    let spec = format!("{reference}^{{commit}}");
    let output = probe(
        Some(&repository.root),
        None,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &spec,
        ],
    )?;
    if !output.status.success() {
        return Err(format!(
            "Branch {base} no longer exists. Pick another base."
        ));
    }
    Ok(utf8(output.stdout)?.trim().to_string())
}

/// Whether a local branch of this name exists.
pub fn branch_exists(common_dir: &Path, name: &str) -> Result<bool, String> {
    let reference = format!("refs/heads/{name}");
    let output = probe(
        None,
        Some(common_dir),
        &["show-ref", "--verify", "--quiet", &reference],
    )?;
    Ok(output.status.success())
}

/// Creates the reserved branch at the base commit and adds the worktree at the
/// reserved folder (`git worktree add -b`). A set `stop` asks Git to stop
/// (SIGTERM to its process group); Git is never killed. The caller cleans up
/// with [`discard_created_worktree`] when this fails.
pub fn create_worktree(
    repository: &RepositoryLocation,
    plan: &NewWorktree,
    stop: &AtomicBool,
) -> Result<(), String> {
    if plan.branch.starts_with('-') {
        return Err("The worktree branch name is not valid.".into());
    }
    let folder = plan.folder.to_string_lossy();
    let mut command = git(None, Some(&repository.common_dir));
    command.args([
        "worktree",
        "add",
        "--quiet",
        "-b",
        &plan.branch,
        "--",
        &folder,
        &plan.base_commit,
    ]);
    let output = supervised(command, Some(stop), None)?;
    if output.stopped {
        return Err("Creating the worktree was stopped.".into());
    }
    if !output.status.success() {
        return Err(message(&output.stderr));
    }
    let created = verify_worktree(&repository.common_dir, &plan.folder)?;
    if created.branch.as_deref() != Some(plan.branch.as_str()) || created.head != plan.base_commit {
        return Err("Git created a different worktree than was reserved.".into());
    }
    Ok(())
}

/// Removes what a launch created, only where it is exactly what the launch
/// reserved: the folder registered as a worktree of this repository on the
/// reserved branch, and the branch still at the base commit. Anything else
/// is left alone and named.
pub fn discard_created_worktree(repository: &RepositoryLocation, plan: &NewWorktree) -> Discard {
    let registered = match registered(&repository.common_dir) {
        Ok(registered) => registered,
        Err(error) => return Discard::Left(error),
    };
    let mut left = None;
    if let Some(entry) = registered.iter().find(|entry| entry.path == plan.folder) {
        if entry.worktree.branch.as_deref() != Some(plan.branch.as_str())
            || entry.worktree.head != plan.base_commit
        {
            left = Some(format!(
                "{} is not the worktree this launch created; it was left as it is.",
                plan.folder.display()
            ));
        } else if let Err(error) =
            remove_registered(&repository.common_dir, &plan.folder, entry.worktree.missing)
        {
            return Discard::Left(error);
        }
    } else if std::fs::symlink_metadata(&plan.folder).is_ok() {
        left = Some(format!(
            "{} exists but is not a worktree of this repository; it was left as it is.",
            plan.folder.display()
        ));
    }
    // The branch is this launch's own name; it goes only while no worktree
    // has it checked out and it still points at the base commit.
    let checked_out = registered.iter().any(|entry| {
        entry.path != plan.folder && entry.worktree.branch.as_deref() == Some(plan.branch.as_str())
    }) || left.is_some()
        && registered
            .iter()
            .any(|entry| entry.worktree.branch.as_deref() == Some(plan.branch.as_str()));
    let branch = if checked_out {
        Some(format!(
            "Branch {} is checked out elsewhere; it was left as it is.",
            plan.branch
        ))
    } else {
        match branch_tip(&repository.common_dir, &plan.branch) {
            Ok(None) => None,
            Ok(Some(tip)) if tip == plan.base_commit => {
                let reference = format!("refs/heads/{}", plan.branch);
                match probe(
                    None,
                    Some(&repository.common_dir),
                    &["update-ref", "-d", &reference, &plan.base_commit],
                ) {
                    Ok(output) if output.status.success() => None,
                    Ok(output) => Some(message(&output.stderr)),
                    Err(error) => Some(error),
                }
            }
            Ok(Some(_)) => Some(format!(
                "Branch {} has new commits; it was left as it is.",
                plan.branch
            )),
            Err(error) => Some(error),
        }
    };
    match (left, branch) {
        (None, None) => Discard::Cleaned,
        (Some(message), _) | (None, Some(message)) => Discard::Left(message),
    }
}

/// The registered linked worktree at `path` of the repository with this
/// common Git directory, with its folder present and not a link.
pub fn verify_worktree(common_dir: &Path, path: &Path) -> Result<LinkedWorktree, String> {
    let unavailable = || format!("Worktree folder is unavailable: {}", path.display());
    let folder = plain_directory(path).map_err(|_| unavailable())?;
    let entry = registered(common_dir)?
        .into_iter()
        .enumerate()
        .find(|(_, entry)| entry.path == folder)
        .ok_or_else(unavailable)?;
    if entry.0 == 0 {
        return Err("This is the repository's main checkout.".into());
    }
    let located = locate(&folder).map_err(|_| unavailable())?;
    if located.common_dir != common_dir || located.root != folder {
        return Err(unavailable());
    }
    Ok(entry.1.worktree)
}

/// Changed tracked files and untracked files in a worktree, counted whatever
/// `status.showUntrackedFiles` says, so a removal warning never undercounts.
pub fn worktree_dirt(path: &Path) -> Result<WorktreeDirt, String> {
    let folder = plain_directory(path)?;
    let output = probe(
        Some(&folder),
        None,
        &[
            "-c",
            "status.showUntrackedFiles=all",
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
    )?;
    if !output.status.success() {
        return Err(message(&output.stderr));
    }
    let mut dirt = WorktreeDirt::default();
    let mut fields = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty());
    while let Some(field) = fields.next() {
        if field.starts_with(b"??") {
            dirt.untracked += 1;
        } else {
            dirt.changed += 1;
            // A rename or copy names its source in the next field.
            if matches!(field.first(), Some(b'R' | b'C')) {
                fields.next();
            }
        }
    }
    Ok(dirt)
}

/// Removes a registered linked worktree with forced `git worktree remove`
/// (once forced, so Git still refuses a locked one). A worktree whose folder
/// is already gone is pruned. The main checkout, a path that is not a
/// registered worktree of this repository, and a folder replaced by a link
/// are refused before Git runs.
pub fn remove_worktree(common_dir: &Path, path: &Path) -> Result<Removal, String> {
    let entry = registered(common_dir)?
        .into_iter()
        .enumerate()
        .find(|(_, entry)| entry.path == path)
        .ok_or_else(|| format!("{} is not a worktree of this repository.", path.display()))?;
    if entry.0 == 0 || entry.1.bare {
        return Err("The repository's main checkout is never removed.".into());
    }
    remove_registered(common_dir, path, entry.1.worktree.missing)
}

fn remove_registered(common_dir: &Path, path: &Path, missing: bool) -> Result<Removal, String> {
    if missing && std::fs::symlink_metadata(path).is_err() {
        let output = probe(None, Some(common_dir), &["worktree", "prune"])?;
        return if output.status.success() {
            Ok(Removal::Pruned)
        } else {
            Err(message(&output.stderr))
        };
    }
    plain_directory(path)
        .ok()
        .filter(|folder| folder == path)
        .ok_or_else(|| format!("{} was replaced; it was left as it is.", path.display()))?;
    let target = path.to_string_lossy();
    let mut command = git(None, Some(common_dir));
    command.args([
        "-c",
        "status.showUntrackedFiles=normal",
        "worktree",
        "remove",
        "--force",
        "--",
        &target,
    ]);
    let output = supervised(command, None, Some(REMOVE_LIMIT))?;
    if output.stopped {
        return Err(format!(
            "Git did not finish removing the worktree in {} minutes and was stopped.",
            REMOVE_LIMIT.as_secs() / 60
        ));
    }
    if output.status.success() {
        Ok(Removal::Removed)
    } else {
        Err(message(&output.stderr))
    }
}

struct Registered {
    path: PathBuf,
    bare: bool,
    worktree: LinkedWorktree,
}

/// `git worktree list --porcelain -z`: the main checkout first.
fn registered(common_dir: &Path) -> Result<Vec<Registered>, String> {
    let output = probe(
        None,
        Some(common_dir),
        &["worktree", "list", "--porcelain", "-z"],
    )?;
    if !output.status.success() {
        return Err(message(&output.stderr));
    }
    let mut entries = Vec::new();
    let mut current: Option<Registered> = None;
    for field in output.stdout.split(|byte| *byte == 0) {
        if field.is_empty() {
            entries.extend(current.take());
            continue;
        }
        let text = String::from_utf8_lossy(field);
        if let Some(path) = text.strip_prefix("worktree ") {
            entries.extend(current.take());
            let path = PathBuf::from(path);
            let path = path.canonicalize().unwrap_or(path);
            current = Some(Registered {
                worktree: LinkedWorktree {
                    path: path.clone(),
                    branch: None,
                    head: String::new(),
                    locked: false,
                    missing: false,
                },
                path,
                bare: false,
            });
        } else if let Some(entry) = current.as_mut() {
            if let Some(head) = text.strip_prefix("HEAD ") {
                entry.worktree.head = head.to_string();
            } else if let Some(branch) = text.strip_prefix("branch ") {
                entry.worktree.branch = Some(
                    branch
                        .strip_prefix("refs/heads/")
                        .unwrap_or(branch)
                        .to_string(),
                );
            } else if text == "bare" {
                entry.bare = true;
            } else if text == "locked" || text.starts_with("locked ") {
                entry.worktree.locked = true;
            } else if text == "prunable" || text.starts_with("prunable ") {
                entry.worktree.missing = true;
            }
        }
    }
    entries.extend(current);
    for entry in &mut entries {
        if std::fs::symlink_metadata(&entry.path).is_err() {
            entry.worktree.missing = true;
        }
    }
    Ok(entries)
}

fn branch_tip(common_dir: &Path, branch: &str) -> Result<Option<String>, String> {
    let reference = format!("refs/heads/{branch}");
    let output = probe(
        None,
        Some(common_dir),
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &reference,
        ],
    )?;
    if output.status.success() {
        Ok(Some(utf8(output.stdout)?.trim().to_string()))
    } else {
        Ok(None)
    }
}

/// The folder's canonical path, refused when it is not an absolute,
/// existing directory reached without links.
fn plain_directory(path: &Path) -> Result<PathBuf, String> {
    let unavailable = || format!("Folder is unavailable: {}", path.display());
    if !path.is_absolute() {
        return Err(unavailable());
    }
    let resolved = path.canonicalize().map_err(|_| unavailable())?;
    if resolved != path || !resolved.is_dir() {
        return Err(unavailable());
    }
    Ok(resolved)
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|_| format!("Folder is unavailable: {}", path.display()))
}

fn git(directory: Option<&Path>, git_dir: Option<&Path>) -> Command {
    let mut command = git_process::base_command();
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    if let Some(git_dir) = git_dir {
        // Repository-wide commands run against the common directory; no
        // worktree's `.git` file can redirect them.
        command.arg("--git-dir").arg(git_dir);
        command.current_dir(git_dir);
    }
    command
}

struct Supervised {
    status: ExitStatus,
    stderr: Vec<u8>,
    stdout: Vec<u8>,
    stopped: bool,
}

fn probe(
    directory: Option<&Path>,
    git_dir: Option<&Path>,
    args: &[&str],
) -> Result<Supervised, String> {
    let mut command = git(directory, git_dir);
    command.args(args);
    let output = supervised(command, None, Some(PROBE_LIMIT))?;
    if output.stopped {
        return Err("Git did not answer in time.".into());
    }
    Ok(output)
}

/// Runs Git in its own process group. When `stop` is set or `limit` passes,
/// the group gets SIGTERM, on which Git removes its own lock files; it is
/// never killed. Waits up to [`STOP_GRACE`] after that, then reports.
fn supervised(
    mut command: Command,
    stop: Option<&AtomicBool>,
    limit: Option<Duration>,
) -> Result<Supervised, String> {
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not run Git: {error}"))?;
    let group = child.id() as libc::pid_t;
    let stdout = capture(child.stdout.take());
    let stderr = capture(child.stderr.take());
    let (exit, exited) = mpsc::channel();
    thread::spawn(move || {
        let _ = exit.send(child.wait());
    });
    let deadline = limit.map(|limit| Instant::now() + limit);
    let mut stopped = false;
    let status = loop {
        match exited.recv_timeout(Duration::from_millis(50)) {
            Ok(status) => break status,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("Could not wait for Git.".into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let asked = stop.is_some_and(|stop| stop.load(Ordering::Acquire));
        let late = deadline.is_some_and(|deadline| Instant::now() >= deadline);
        if !stopped && (asked || late) {
            // SAFETY: spawn made Git the leader of this fresh process group,
            // which never holds the caller. Git is not reaped before it exits.
            unsafe { libc::kill(-group, libc::SIGTERM) };
            stopped = true;
            match exited.recv_timeout(STOP_GRACE) {
                Ok(status) => break status,
                Err(_) => return Err("Git did not stop when asked; its state is unknown.".into()),
            }
        }
    }
    .map_err(|error| format!("Could not wait for Git: {error}"))?;
    Ok(Supervised {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
        stopped,
    })
}

fn capture(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
    let exceeded = Arc::new(AtomicBool::new(false));
    thread::spawn(move || {
        pipe.map(|pipe| crate::git_read::drain(pipe, OUTPUT_BYTES, exceeded).unwrap_or_default())
            .unwrap_or_default()
    })
}

fn message(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr).trim().to_string();
    if text.is_empty() {
        "Git could not complete the command.".into()
    } else {
        text
    }
}

fn utf8(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| "Git returned a non-UTF-8 path.".to_string())
}
