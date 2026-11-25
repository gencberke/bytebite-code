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
    use crate::{CheckpointError, git_read};
    #[cfg(unix)]
    use sphyrna_contracts::{BranchEntry, WorkspaceCheckout};
    #[cfg(unix)]
    use std::{
        fs::File,
        time::{Duration, Instant},
    };

    #[cfg(unix)]
    const PROBE_LIMIT: Duration = Duration::from_secs(5);
    #[cfg(unix)]
    const SWITCH_LIMIT: Duration = Duration::from_secs(10);
    #[cfg(unix)]
    const OUTPUT_BYTES: usize = 4 * 1024 * 1024;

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

    #[cfg(unix)]
    pub(super) struct Repository {
        directory: File,
        pub(super) root: PathBuf,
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

    #[cfg(unix)]
    fn run(
        directory: &File,
        args: &[&str],
        limit: Duration,
    ) -> Result<git_read::ReadOutput, String> {
        let output = git_read::execute_within(
            git_read::read_command(directory),
            args,
            None,
            OUTPUT_BYTES,
            Instant::now() + limit,
            limit,
            || Ok(()),
        )
        .map_err(failure)?;
        if output.limited {
            return Err("Git returned too much output.".into());
        }
        Ok(output)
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
        let output = run(&directory, &["rev-parse", "--show-toplevel"], PROBE_LIMIT)?;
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
        Ok(Repository {
            directory,
            root: root.canonicalize().unwrap_or(root),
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
        let output = run(
            &repository.directory,
            &[
                "for-each-ref",
                "--sort=-committerdate",
                "--format=%(refname:short)%00%(HEAD)%00%(worktreepath)",
                "refs/heads",
            ],
            PROBE_LIMIT,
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
        let directory = &repository.directory;
        let format = run(
            directory,
            &["check-ref-format", "--branch", name],
            PROBE_LIMIT,
        )?;
        // `--branch` also expands `@{-1}`; only a literal, valid name is accepted.
        if !format.status.success() || String::from_utf8_lossy(&format.stdout).trim_end() != name {
            return Err(format!("“{name}” is not a valid branch name."));
        }
        let reference = format!("refs/heads/{name}");
        let exists = run(
            directory,
            &["show-ref", "--verify", "--quiet", &reference],
            PROBE_LIMIT,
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
        let output = run(directory, args, SWITCH_LIMIT)?;
        if !output.status.success() {
            return Err(git_message(&output));
        }
        Ok(())
    }
}
