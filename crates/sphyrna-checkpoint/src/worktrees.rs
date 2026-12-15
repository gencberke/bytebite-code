//! Linked Git worktrees for Sessions (GEN-74, `docs/specs/session-worktrees.md`):
//! list a repository's worktrees, create one on a new branch from a base
//! commit, check one is still registered, count what removing it would delete,
//! and remove it. Every change goes through Git; nothing here deletes a folder
//! itself. Git runs with the checkpoint library's process settings (inherited
//! `GIT_*` cleared, hooks and fsmonitor off).
use crate::git_process::{self, PipeCapture};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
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
/// How long `git worktree add` may run before Git is asked to stop: a full
/// checkout of a large repository, longer than a removal or a branch switch,
/// but never unbounded when a filter or a mount hangs.
const CREATE_LIMIT: Duration = Duration::from_secs(10 * 60);
/// How often a run that a stop flag may end looks at the flag.
const STOP_POLL: Duration = Duration::from_millis(50);
/// How long Git has to exit once asked to stop.
const STOP_GRACE: Duration = Duration::from_secs(10);
/// How long Git's output readers may run on after Git exits; a helper that
/// keeps a pipe open cannot hold the caller.
const READER_JOIN: Duration = Duration::from_secs(1);
/// The branch prefix of a new worktree, after T3 Code's temporary `t3/<hex>`.
pub const WORKTREE_BRANCH_PREFIX: &str = "bytebite";
const OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// Git's error text is short; more is discarded.
const ERROR_BYTES: usize = 32 * 1024;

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

/// Why a worktree was not created, and what of it may exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateFailure {
    pub message: String,
    /// This launch's `git worktree add -b` created the branch, so cleanup
    /// may delete it. A branch that existed before is never this launch's.
    pub branch_created: bool,
    /// Git did not exit when asked to stop; nothing may be cleaned up while
    /// it can still write.
    pub git_running: bool,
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
    let (repository, entries) = locate_listed(workspace)?;
    let checkout_branch = entries
        .iter()
        .find(|entry| {
            !entry.bare
                && sphyrna_contracts::path_spelling::canonical(&entry.path)
                    .unwrap_or_else(|_| entry.path.clone())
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
    locate_listed(workspace).map(|(repository, _)| repository)
}

/// `common_dir` itself when Git still names it a repository's common Git
/// directory: a recorded repository confirmed without any of its checkouts.
pub fn confirm_common_dir(common_dir: &Path) -> Result<PathBuf, String> {
    let recorded = canonical(common_dir)?;
    let output = probe(
        None,
        Some(&recorded),
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    if !output.status.success() {
        return Err(git_process::failure_message(&output.stderr));
    }
    let named = canonical(Path::new(utf8(output.stdout)?.trim()))?;
    if named != recorded {
        return Err(format!(
            "{} is not a repository's Git directory.",
            common_dir.display()
        ));
    }
    Ok(recorded)
}

/// The linked worktree Git registers at `path` in the repository with this
/// common Git directory, whether or not its folder is present.
pub fn registered_worktree(
    common_dir: &Path,
    path: &Path,
) -> Result<Option<LinkedWorktree>, String> {
    Ok(registered(common_dir)?
        .into_iter()
        .skip(1)
        .find(|entry| entry.path == path && !entry.bare)
        .map(|entry| entry.worktree))
}

/// [`locate`] with the registered worktrees it read, so a caller that needs
/// them runs `git worktree list` once.
fn locate_listed(workspace: &Path) -> Result<(RepositoryLocation, Vec<Registered>), String> {
    let (common_dir, root, subfolder) = checkout_of(workspace)?;
    let entries = registered(&common_dir)?;
    let main = entries
        .first()
        .filter(|entry| !entry.bare)
        .map(|entry| entry.path.clone());
    Ok((
        RepositoryLocation {
            common_dir,
            root,
            subfolder,
            main,
        },
        entries,
    ))
}

/// The common Git directory, the checkout's top folder and the workspace
/// relative to it (`git rev-parse`).
fn checkout_of(workspace: &Path) -> Result<(PathBuf, PathBuf, PathBuf), String> {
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
        let message = git_process::failure_message(&output.stderr);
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
    Ok((common_dir, root, subfolder))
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

/// The local branches a new worktree's name could collide with: `bytebite`
/// itself and every `bytebite/…` and `bytebite-…` branch, in one Git call.
pub fn worktree_branch_names(common_dir: &Path) -> Result<HashSet<String>, String> {
    let exact = format!("refs/heads/{WORKTREE_BRANCH_PREFIX}");
    let dashed = format!("refs/heads/{WORKTREE_BRANCH_PREFIX}-*");
    let output = probe(
        None,
        Some(common_dir),
        &[
            "for-each-ref",
            "--format=%(refname:strip=2)",
            "--",
            &exact,
            &dashed,
        ],
    )?;
    if !output.status.success() {
        return Err(git_process::failure_message(&output.stderr));
    }
    if output.incomplete {
        return Err("Git listed more branches than could be read.".into());
    }
    Ok(utf8(output.stdout)?.lines().map(str::to_owned).collect())
}

/// Creates the reserved branch at the base commit and adds the worktree at the
/// reserved folder (`git worktree add -b`). A set `stop` asks Git to stop
/// (SIGTERM to its process group); Git is never killed. The caller cleans up
/// with [`discard_created_worktree`] when this fails.
pub fn create_worktree(
    repository: &RepositoryLocation,
    plan: &NewWorktree,
    stop: &AtomicBool,
) -> Result<(), CreateFailure> {
    let refused = |message: String| CreateFailure {
        message,
        branch_created: false,
        git_running: false,
    };
    if plan.branch.starts_with('-') {
        return Err(refused("The worktree branch name is not valid.".into()));
    }
    // An existing branch or folder is never taken over, so whatever exists
    // after Git ran is this launch's own.
    if branch_tip(&repository.common_dir, &plan.branch)
        .map_err(refused)?
        .is_some()
    {
        return Err(refused(format!("Branch {} already exists.", plan.branch)));
    }
    if std::fs::symlink_metadata(&plan.folder).is_ok() {
        return Err(refused(format!(
            "{} already exists.",
            plan.folder.display()
        )));
    }
    // A branch that appeared after the check above and made Git refuse is
    // not this launch's, even at the base commit.
    let refused_existing = format!("a branch named '{}' already exists", plan.branch);
    let created = |message: String| CreateFailure {
        branch_created: !message.contains(&refused_existing)
            && matches!(
                branch_tip(&repository.common_dir, &plan.branch),
                Ok(Some(_))
            ),
        message,
        git_running: false,
    };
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
    let output = match supervised(command, Some(stop), CREATE_LIMIT) {
        Ok(output) => output,
        Err(Unfinished::Running(message)) => {
            return Err(CreateFailure {
                message,
                branch_created: false,
                git_running: true,
            });
        }
        Err(Unfinished::Failed(message)) => return Err(created(message)),
    };
    if output.timed_out {
        return Err(created(format!(
            "Git did not finish creating the worktree in {} minutes and was stopped.",
            CREATE_LIMIT.as_secs() / 60
        )));
    }
    if output.stopped {
        return Err(created("Creating the worktree was stopped.".into()));
    }
    if !output.status.success() {
        return Err(created(git_process::failure_message(&output.stderr)));
    }
    let made = verify_worktree(&repository.common_dir, &plan.folder).map_err(created)?;
    if made.branch.as_deref() != Some(plan.branch.as_str()) || made.head != plan.base_commit {
        return Err(created(
            "Git created a different worktree than was reserved.".into(),
        ));
    }
    Ok(())
}

/// Removes what a launch created, only where it is exactly what the launch
/// reserved: the folder registered as a worktree of this repository on the
/// reserved branch, and the branch still at the base commit. Anything else
/// is left alone and named.
pub fn discard_created_worktree(
    common_dir: &Path,
    plan: &NewWorktree,
    branch_created: bool,
) -> Discard {
    discard(common_dir, plan, branch_created, true)
}

/// [`discard_created_worktree`] for what a launch cut off by restart left:
/// the worktree is removed without force, so Git keeps it, and it is named,
/// when files changed or were added there since.
pub fn discard_leftover_worktree(common_dir: &Path, plan: &NewWorktree) -> Discard {
    discard(common_dir, plan, true, false)
}

fn discard(common_dir: &Path, plan: &NewWorktree, branch_created: bool, force: bool) -> Discard {
    let registered = match registered(common_dir) {
        Ok(registered) => registered,
        Err(error) => return Discard::Left(error),
    };
    let mut left = None;
    if let Some(entry) = registered.iter().find(|entry| entry.path == plan.folder) {
        // `worktree add -b` makes the branch first: a worktree there without
        // this launch's branch is not one it can prove its own, so it is
        // named, never removed.
        if !branch_created
            || entry.worktree.branch.as_deref() != Some(plan.branch.as_str())
            || entry.worktree.head != plan.base_commit
        {
            left = Some(format!(
                "{} is not the worktree this launch created; it was left as it is.",
                plan.folder.display()
            ));
        } else if let Err(error) = remove_registered(
            common_dir,
            &plan.folder,
            entry.worktree.missing,
            entry.worktree.locked,
            force,
        ) {
            return Discard::Left(format!(
                "{} was left as it is: {error}",
                plan.folder.display()
            ));
        }
    } else if branch_created && std::fs::symlink_metadata(&plan.folder).is_ok() {
        // Without the branch Git never got to the folder: one there was
        // already there and refused before Git ran.
        left = Some(format!(
            "{} exists but is not a worktree of this repository; it was left as it is.",
            plan.folder.display()
        ));
    }
    // The branch is this launch's own name, reserved while Git had no branch
    // of it; it goes only when this launch made it, no worktree has it
    // checked out and it still points at the base commit.
    if !branch_created {
        return left.map_or(Discard::Cleaned, Discard::Left);
    }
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
        match branch_tip(common_dir, &plan.branch) {
            Ok(None) => None,
            Ok(Some(tip)) if tip == plan.base_commit => {
                let reference = format!("refs/heads/{}", plan.branch);
                match probe(
                    None,
                    Some(common_dir),
                    &["update-ref", "-d", &reference, &plan.base_commit],
                ) {
                    Ok(output) if output.status.success() => None,
                    Ok(output) => Some(git_process::failure_message(&output.stderr)),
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
    checked_out_at(common_dir, &folder).map_err(|_| unavailable())?;
    Ok(entry.1.worktree)
}

/// [`verify_worktree`] against a listing already read, so the worktrees are
/// not listed again.
pub fn verify_listed(listing: &WorktreeListing, path: &Path) -> Result<LinkedWorktree, String> {
    let unavailable = || format!("Worktree folder is unavailable: {}", path.display());
    let folder = plain_directory(path).map_err(|_| unavailable())?;
    // The listing leaves out the main checkout.
    let worktree = listing
        .worktrees
        .iter()
        .find(|worktree| worktree.path == folder && !worktree.missing)
        .ok_or_else(unavailable)?;
    checked_out_at(&listing.repository.common_dir, &folder).map_err(|_| unavailable())?;
    Ok(worktree.clone())
}

/// Whether Git, asked inside `folder`, names it the top of a checkout of the
/// repository with this common directory.
fn checked_out_at(common_dir: &Path, folder: &Path) -> Result<(), String> {
    let (located_common_dir, located_root, _) = checkout_of(folder)?;
    if located_common_dir != common_dir || located_root != folder {
        return Err("Not a checkout of this repository.".into());
    }
    Ok(())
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
        return Err(git_process::failure_message(&output.stderr));
    }
    // A cut list would undercount what removal deletes.
    if output.incomplete {
        return Err("There are too many changed files to count.".into());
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
/// is already gone loses only its own record. The main checkout, a path that is not a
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
    remove_registered(
        common_dir,
        path,
        entry.1.worktree.missing,
        entry.1.worktree.locked,
        true,
    )
}

/// `git worktree remove` of one registered worktree. Unforced, Git keeps a
/// worktree with changed or untracked files. A folder already gone has
/// nothing to lose, so only its record goes, never by `git worktree prune`,
/// which would drop every other missing worktree's record too.
fn remove_registered(
    common_dir: &Path,
    path: &Path,
    missing: bool,
    locked: bool,
    force: bool,
) -> Result<Removal, String> {
    let gone = missing && std::fs::symlink_metadata(path).is_err();
    if gone && locked {
        return Err(format!("{} is locked in Git; it was kept.", path.display()));
    }
    if !gone {
        plain_directory(path)
            .ok()
            .filter(|folder| folder == path)
            .ok_or_else(|| format!("{} was replaced; it was left as it is.", path.display()))?;
    }
    let target = path.to_string_lossy();
    let mut command = git(None, Some(common_dir));
    command.args([
        "-c",
        "status.showUntrackedFiles=normal",
        "worktree",
        "remove",
    ]);
    // Once only: Git refuses a locked worktree unless forced twice.
    if force || gone {
        command.arg("--force");
    }
    command.args(["--", &target]);
    let output = supervised(command, None, REMOVE_LIMIT).map_err(Unfinished::message)?;
    if output.stopped {
        return Err(format!(
            "Git did not finish removing the worktree in {} minutes and was stopped.",
            REMOVE_LIMIT.as_secs() / 60
        ));
    }
    if !output.status.success() {
        return Err(git_process::failure_message(&output.stderr));
    }
    if !gone {
        return Ok(Removal::Removed);
    }
    if registered(common_dir)?
        .iter()
        .any(|entry| entry.path == path)
    {
        Err(format!("Git kept its record of {}.", path.display()))
    } else {
        Ok(Removal::Pruned)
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
        return Err(git_process::failure_message(&output.stderr));
    }
    if output.incomplete {
        return Err("Git listed more worktrees than could be read.".into());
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
            let path = registered_path(PathBuf::from(path));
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

/// A registered folder with its parent resolved, its own name kept: a
/// worktree folder replaced by a link stays a link, which is refused, never
/// its target.
fn registered_path(path: PathBuf) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => sphyrna_contracts::path_spelling::canonical(parent)
            .map(|parent| parent.join(name))
            .unwrap_or(path),
        _ => path,
    }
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
    let resolved = sphyrna_contracts::path_spelling::canonical(path).map_err(|_| unavailable())?;
    if resolved != path || !resolved.is_dir() {
        return Err(unavailable());
    }
    Ok(resolved)
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    sphyrna_contracts::path_spelling::canonical(path)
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
    /// Git was asked to stop: by the stop flag or at the limit.
    stopped: bool,
    /// The limit passed, not a stop request.
    timed_out: bool,
    /// Standard output passed its cap or its reader outlived Git; it must not
    /// be parsed as a whole.
    incomplete: bool,
}

/// Why Git's run has no full result.
enum Unfinished {
    /// Git could not be started or waited for.
    Failed(String),
    /// Git did not exit after SIGTERM; it may still be writing.
    Running(String),
}

impl Unfinished {
    fn message(self) -> String {
        match self {
            Self::Failed(message) | Self::Running(message) => message,
        }
    }
}

fn probe(
    directory: Option<&Path>,
    git_dir: Option<&Path>,
    args: &[&str],
) -> Result<Supervised, String> {
    let mut command = git(directory, git_dir);
    command.args(args);
    let output = supervised(command, None, PROBE_LIMIT).map_err(Unfinished::message)?;
    if output.stopped {
        return Err("Git did not answer in time.".into());
    }
    Ok(output)
}

/// Runs Git in its own process group. When `stop` is set or `limit` passes,
/// the group gets SIGTERM, on which Git removes its own lock files; it is
/// never killed. Waits up to [`STOP_GRACE`] after that, then reports. Without
/// a stop flag it simply waits for Git's exit until the limit.
fn supervised(
    mut command: Command,
    stop: Option<&AtomicBool>,
    limit: Duration,
) -> Result<Supervised, Unfinished> {
    let asked = || stop.is_some_and(|stop| stop.load(Ordering::Acquire));
    // A launch stopped before Git started never starts it.
    if asked() {
        return Ok(Supervised {
            status: std::os::unix::process::ExitStatusExt::from_raw(0),
            stderr: Vec::new(),
            stdout: Vec::new(),
            stopped: true,
            timed_out: false,
            incomplete: false,
        });
    }
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Unfinished::Failed(format!("Could not run Git: {error}")))?;
    let group = child.id() as libc::pid_t;
    let stdout = PipeCapture::start(child.stdout.take().expect("piped"), OUTPUT_BYTES);
    let stderr = PipeCapture::start(child.stderr.take().expect("piped"), ERROR_BYTES);
    let (exit, exited) = mpsc::channel();
    thread::spawn(move || {
        let _ = exit.send(child.wait());
    });
    let deadline = Instant::now() + limit;
    let (mut stopped, mut timed_out) = (false, false);
    let status = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let wait = if stop.is_some() {
            left.min(STOP_POLL)
        } else {
            left
        };
        match exited.recv_timeout(wait) {
            Ok(status) => break status,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Unfinished::Failed("Could not wait for Git.".into()));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let late = Instant::now() >= deadline;
        if !(asked() || late) {
            continue;
        }
        timed_out = late && !asked();
        // SAFETY: spawn made Git the leader of this fresh process group,
        // which never holds the caller. Git is not reaped before it exits.
        unsafe { libc::kill(-group, libc::SIGTERM) };
        stopped = true;
        match exited.recv_timeout(STOP_GRACE) {
            Ok(status) => break status,
            Err(_) => {
                return Err(Unfinished::Running(
                    "Git did not stop when asked; its state is unknown.".into(),
                ));
            }
        }
    }
    .map_err(|error| Unfinished::Failed(format!("Could not wait for Git: {error}")))?;
    let until = Instant::now() + READER_JOIN;
    let (stdout, stderr) = (stdout.collect(until), stderr.collect(until));
    Ok(Supervised {
        status,
        // Output over its cap, or cut off by a pipe left open, is incomplete;
        // Git's error text is only ever shown, so its cap cuts nothing that counts.
        incomplete: stdout.over_cap || !stdout.ended,
        stdout: if stdout.ended {
            stdout.bytes
        } else {
            Vec::new()
        },
        stderr: stderr.bytes,
        stopped,
        timed_out,
    })
}

fn utf8(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| "Git returned a non-UTF-8 path.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sleeping() -> Command {
        let mut command = Command::new("sleep");
        command.arg("30");
        command
    }

    #[test]
    fn a_run_past_its_limit_is_stopped_and_told_apart_from_a_stop_request() {
        let started = Instant::now();
        let run = supervised(sleeping(), None, Duration::from_millis(100))
            .ok()
            .unwrap();
        assert!(run.stopped && run.timed_out);
        assert!(started.elapsed() < Duration::from_secs(5));

        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let asking = stop.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            asking.store(true, Ordering::Release);
        });
        let run = supervised(sleeping(), Some(&stop), Duration::from_secs(60))
            .ok()
            .unwrap();
        assert!(run.stopped && !run.timed_out);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_finished_run_returns_its_output_whole() {
        let mut command = Command::new("printf");
        command.arg("listed");
        let run = supervised(command, None, PROBE_LIMIT).ok().unwrap();
        assert!(run.status.success() && !run.stopped && !run.incomplete);
        assert_eq!(run.stdout, b"listed");
    }
}
