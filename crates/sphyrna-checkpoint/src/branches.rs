//! Local branch list, switch and create for the composer's branch picker
//! (D-65, `docs/specs/branch-switching.md`). This is the only place the app
//! changes a branch; it never stashes, forces or touches remotes.
use sphyrna_contracts::{BranchList, BranchSwitchOutcome};
use std::path::{Path, PathBuf};

/// Local branches of the workspace's repository, the current one first, then
/// most recently committed. Problems are reported in `unavailable`.
pub fn list_local_branches(workspace: &Path) -> BranchList {
    #[cfg(unix)]
    {
        local::list(workspace)
    }
    #[cfg(not(unix))]
    {
        local::unavailable(workspace, "Branch switching requires Unix file APIs.")
    }
}

/// Switch the workspace's checkout to an existing local branch.
pub fn switch_branch(workspace: &Path, name: &str) -> BranchSwitchOutcome {
    #[cfg(unix)]
    {
        local::switch(workspace, name, false)
    }
    #[cfg(not(unix))]
    {
        let _ = (workspace, name);
        local::unsupported()
    }
}

/// Create a local branch from HEAD and switch the workspace's checkout to it.
pub fn create_branch(workspace: &Path, name: &str) -> BranchSwitchOutcome {
    #[cfg(unix)]
    {
        local::switch(workspace, name, true)
    }
    #[cfg(not(unix))]
    {
        let _ = (workspace, name);
        local::unsupported()
    }
}

/// A workspace's Git worktree, opened once. Its root names the checkout a
/// switch changes, and the switch runs Git in the folder opened here, so a
/// folder replaced after opening cannot redirect it.
pub struct BranchCheckout {
    workspace: PathBuf,
    #[cfg(unix)]
    repository: local::Repository,
}

impl BranchCheckout {
    pub fn open(workspace: &Path) -> Result<Self, String> {
        #[cfg(unix)]
        {
            Ok(Self {
                workspace: workspace.to_owned(),
                repository: local::open(workspace)?,
            })
        }
        #[cfg(not(unix))]
        {
            let _ = workspace;
            Err("Branch switching requires Unix file APIs.".into())
        }
    }

    /// The canonical root of the worktree, as Git reports it.
    pub fn root(&self) -> &Path {
        #[cfg(unix)]
        {
            &self.repository.root
        }
        #[cfg(not(unix))]
        {
            &self.workspace
        }
    }

    /// Switch to an existing local branch, or create it from HEAD first.
    pub fn switch(&self, name: &str, create: bool) -> BranchSwitchOutcome {
        #[cfg(unix)]
        {
            local::switch_opened(&self.workspace, &self.repository, name, create)
        }
        #[cfg(not(unix))]
        {
            let _ = (name, create);
            local::unsupported()
        }
    }
}

mod local {
    use super::*;
    #[cfg(unix)]
    use crate::{CheckpointError, git_read, repository_identity::TreeGitDirectories};
    #[cfg(unix)]
    use sphyrna_contracts::{BranchEntry, WorkspaceCheckout};
    #[cfg(unix)]
    use std::{
        fs::File,
        process::{Command, Stdio},
        sync::{Arc, atomic::AtomicBool},
        thread,
        time::{Duration, Instant},
    };

    /// Read-only probes may be stopped at this limit; a checkout never is.
    #[cfg(unix)]
    const PROBE_LIMIT: Duration = Duration::from_secs(5);
    #[cfg(unix)]
    const OUTPUT_BYTES: usize = 4 * 1024 * 1024;
    #[cfg(unix)]
    const ERROR_BYTES: usize = 32 * 1024;
    #[cfg(unix)]
    const UNVERIFIED: &str = "This folder's Git metadata does not point back to it, \
        so its branch cannot be switched here.";

    pub(super) fn unavailable(workspace: &Path, reason: &str) -> BranchList {
        BranchList {
            workspace: workspace.to_string_lossy().into_owned(),
            current: None,
            branches: Vec::new(),
            unavailable: Some(reason.into()),
        }
    }

    #[cfg(not(unix))]
    pub(super) fn unsupported() -> BranchSwitchOutcome {
        BranchSwitchOutcome::Refused {
            message: "Branch switching requires Unix file APIs.".into(),
        }
    }

    /// A worktree whose administrative directory names it back. Every Git
    /// command runs at `directory` with these directories pinned, so a `.git`
    /// file that points elsewhere cannot redirect a read or a checkout.
    #[cfg(unix)]
    pub(super) struct Repository {
        directory: File,
        pub(super) root: PathBuf,
        git: TreeGitDirectories,
    }

    #[cfg(unix)]
    fn refused(message: impl Into<String>) -> BranchSwitchOutcome {
        BranchSwitchOutcome::Refused {
            message: message.into(),
        }
    }

    /// Git's own words, or what stopped it from answering.
    #[cfg(unix)]
    fn failure(error: CheckpointError) -> String {
        match error {
            CheckpointError::Incomplete(message) if message.contains("timed out") => {
                "Git did not finish in time.".into()
            }
            error => error.to_string(),
        }
    }

    #[cfg(unix)]
    fn git_message(output: &git_read::ReadOutput) -> String {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if message.is_empty() {
            "Git could not complete the command.".into()
        } else {
            message
        }
    }

    /// A read-only probe, stopped at [`PROBE_LIMIT`] or the output cap.
    #[cfg(unix)]
    fn probe(command: Command, args: &[&str]) -> Result<git_read::ReadOutput, String> {
        let output = git_read::execute_within(
            command,
            args,
            None,
            OUTPUT_BYTES,
            Instant::now() + PROBE_LIMIT,
            PROBE_LIMIT,
            || Ok(()),
        )
        .map_err(failure)?;
        if output.limited {
            return Err("Git returned too much output.".into());
        }
        Ok(output)
    }

    /// Git at the worktree root with its validated directories, never
    /// rediscovered from the folder's `.git` entry.
    #[cfg(unix)]
    fn bound_command(repository: &Repository) -> Command {
        let mut command = git_read::read_command(&repository.directory);
        command
            .env("GIT_DIR", &repository.git.git_path)
            .env("GIT_COMMON_DIR", &repository.git.common_path)
            .env("GIT_WORK_TREE", ".");
        command
    }

    /// Runs a mutating Git command until it exits. Stopping a checkout while
    /// it replaces files would leave a partly switched tree and a stale index
    /// lock, so there is no deadline and output past the caps is discarded,
    /// not fatal. The caller holds its switch claim for the whole run.
    #[cfg(unix)]
    fn run_to_exit(mut command: Command, args: &[&str]) -> Result<git_read::ReadOutput, String> {
        let mut child = command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not run Git: {error}"))?;
        let exceeded = Arc::new(AtomicBool::new(false));
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let output_limit = exceeded.clone();
        let error_limit = exceeded.clone();
        let output = thread::spawn(move || git_read::drain(stdout, OUTPUT_BYTES, output_limit));
        let errors = thread::spawn(move || git_read::drain(stderr, ERROR_BYTES, error_limit));
        let status = child
            .wait()
            .map_err(|error| format!("Could not wait for Git: {error}"))?;
        // A reader error only loses Git's words; the exit status is the result.
        let stdout = output.join().ok().and_then(Result::ok).unwrap_or_default();
        let stderr = errors.join().ok().and_then(Result::ok).unwrap_or_default();
        Ok(git_read::ReadOutput {
            status,
            stdout,
            stderr,
            limited: exceeded.load(std::sync::atomic::Ordering::Acquire),
        })
    }

    /// Opens the saved workspace folder itself, component by component without
    /// following links, so Git never runs where a replacing symlink points.
    #[cfg(unix)]
    fn open_directory(workspace: &Path) -> Result<File, String> {
        crate::workspace_tree::OpenWorkspace::open(workspace)
            .and_then(|root| root.entry(Path::new(""), true))
            .map(|entry| entry.file)
            .map_err(|_| "Workspace folder is unavailable.".to_string())
    }

    /// Opens the workspace and finds its Git worktree, or says why not.
    #[cfg(unix)]
    pub(super) fn open(workspace: &Path) -> Result<Repository, String> {
        let directory = open_directory(workspace)?;
        let output = probe(
            git_read::read_command(&directory),
            &["rev-parse", "--show-toplevel"],
        )?;
        if !output.status.success() {
            let message = git_message(&output);
            return Err(if message.contains("not a git repository") {
                "Not a Git repository.".into()
            } else {
                message
            });
        }
        let root = String::from_utf8(output.stdout)
            .map_err(|_| "Git returned a non-UTF-8 worktree path.".to_string())?;
        let root = PathBuf::from(root.trim_end_matches('\n'));
        let root = root.canonicalize().unwrap_or(root);
        // The same check the Files reader makes: a linked worktree's
        // administrative directory must name this root back. A copied
        // worktree's `.git` file still names the original's, and Git would
        // move the original's HEAD and index.
        let directory = open_directory(&root)?;
        let git = TreeGitDirectories::open(&root, &directory)
            .ok()
            .flatten()
            .ok_or_else(|| UNVERIFIED.to_string())?;
        Ok(Repository {
            directory,
            root,
            git,
        })
    }

    #[cfg(unix)]
    pub(super) fn list(workspace: &Path) -> BranchList {
        let repository = match open(workspace) {
            Ok(repository) => repository,
            Err(reason) => return unavailable(workspace, &reason),
        };
        match read_branches(&repository) {
            Ok((current, branches)) => BranchList {
                workspace: workspace.to_string_lossy().into_owned(),
                current,
                branches,
                unavailable: None,
            },
            Err(reason) => unavailable(workspace, &reason),
        }
    }

    #[cfg(unix)]
    fn read_branches(
        repository: &Repository,
    ) -> Result<(Option<String>, Vec<BranchEntry>), String> {
        // `lstrip=2` keeps the literal name; `short` would answer
        // `heads/release` when a tag is also named `release`.
        let output = probe(
            bound_command(repository),
            &[
                "for-each-ref",
                "--sort=-committerdate",
                "--format=%(refname:lstrip=2)%00%(HEAD)%00%(worktreepath)",
                "refs/heads",
            ],
        )?;
        if !output.status.success() {
            return Err(git_message(&output));
        }
        let text = String::from_utf8(output.stdout)
            .map_err(|_| "Git returned a non-UTF-8 branch name.".to_string())?;
        let mut current = None;
        let mut branches = Vec::new();
        for line in text.lines().filter(|line| !line.is_empty()) {
            let mut fields = line.split('\0');
            let (Some(name), Some(head), Some(path)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return Err("Git returned an unexpected branch list.".into());
            };
            let is_current = head == "*";
            let worktree = (!is_current && !path.is_empty())
                .then(|| PathBuf::from(path))
                .filter(|path| path.canonicalize().as_ref().unwrap_or(path) != &repository.root)
                .map(|path| path.to_string_lossy().into_owned());
            let entry = BranchEntry {
                name: name.to_owned(),
                current: is_current,
                worktree,
            };
            if is_current {
                current = Some(entry.name.clone());
                branches.insert(0, entry);
            } else {
                branches.push(entry);
            }
        }
        Ok((current, branches))
    }

    #[cfg(unix)]
    fn checkout_after(workspace: &Path, name: &str) -> WorkspaceCheckout {
        crate::read_workspace_checkout(workspace).unwrap_or_else(|| WorkspaceCheckout {
            label: name.into(),
            is_worktree: false,
            detached: false,
        })
    }

    #[cfg(unix)]
    fn checked_name(name: &str) -> Result<(), String> {
        if name.is_empty() {
            return Err("Enter a branch name.".into());
        }
        // A leading dash would reach Git as an option.
        if name.starts_with('-') {
            return Err(format!("“{name}” is not a valid branch name."));
        }
        Ok(())
    }

    /// The unchanged checkout when switching to the branch already checked out.
    #[cfg(unix)]
    fn already_current(workspace: &Path, name: &str, create: bool) -> Option<WorkspaceCheckout> {
        (!create)
            .then(|| crate::read_workspace_checkout(workspace))
            .flatten()
            .filter(|checkout| !checkout.detached && checkout.label == name)
    }

    #[cfg(unix)]
    pub(super) fn switch(workspace: &Path, name: &str, create: bool) -> BranchSwitchOutcome {
        if let Err(message) = checked_name(name) {
            return refused(message);
        }
        // The folder is checked before the no-Git shortcut below reads its HEAD.
        if let Err(message) = open_directory(workspace) {
            return refused(message);
        }
        if let Some(checkout) = already_current(workspace, name, create) {
            return BranchSwitchOutcome::Switched { checkout };
        }
        match open(workspace) {
            Ok(repository) => switch_opened(workspace, &repository, name, create),
            Err(message) => refused(message),
        }
    }

    #[cfg(unix)]
    pub(super) fn switch_opened(
        workspace: &Path,
        repository: &Repository,
        name: &str,
        create: bool,
    ) -> BranchSwitchOutcome {
        if let Err(message) = checked_name(name) {
            return refused(message);
        }
        if let Some(checkout) = already_current(workspace, name, create) {
            return BranchSwitchOutcome::Switched { checkout };
        }
        match switch_in(repository, name, create) {
            Ok(()) => BranchSwitchOutcome::Switched {
                checkout: checkout_after(workspace, name),
            },
            Err(message) => refused(message),
        }
    }

    #[cfg(unix)]
    fn switch_in(repository: &Repository, name: &str, create: bool) -> Result<(), String> {
        let format = probe(
            bound_command(repository),
            &["check-ref-format", "--branch", name],
        )?;
        // `--branch` also expands `@{-1}`; only a literal, valid name is accepted.
        if !format.status.success() || String::from_utf8_lossy(&format.stdout).trim_end() != name {
            return Err(format!("“{name}” is not a valid branch name."));
        }
        let reference = format!("refs/heads/{name}");
        let exists = probe(
            bound_command(repository),
            &["show-ref", "--verify", "--quiet", &reference],
        )?;
        let exists = match exists.status.code() {
            Some(0) => true,
            Some(1) => false,
            _ => return Err(git_message(&exists)),
        };
        if create && exists {
            return Err(format!("A branch named “{name}” already exists."));
        }
        if !create && !exists {
            return Err(format!("No local branch named “{name}”."));
        }
        let args: &[&str] = if create {
            &["checkout", "-b", name]
        } else {
            &["checkout", name, "--"]
        };
        // The mapping may have changed since the checkout was opened.
        repository
            .git
            .verify(&repository.root, &repository.directory)
            .map_err(|_| UNVERIFIED.to_string())?;
        let output = run_to_exit(bound_command(repository), args)?;
        if !output.status.success() {
            return Err(git_message(&output));
        }
        Ok(())
    }
}
