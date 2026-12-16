//! Local branch list, switch and create for the composer's branch picker
//! (D-65, `docs/specs/branch-switching.md`). This is the only place the app
//! changes a branch; it never stashes, forces or touches remotes.
//!
//! The rules are the same on every platform. What differs is how the opened
//! folder is identified and bound (descriptors on Unix, pinned folders on
//! Windows, platform seam 8) and how the checkout's Git is supervised: a
//! process group asked to stop with SIGTERM on Unix, a job that is never
//! ended on Windows (`git_read/windows.rs`, platform seam 9).
use bytebite_code_contracts::{BranchList, BranchSwitchOutcome};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// Local branches of the workspace's repository, the current one first, then
/// most recently committed. Problems are reported in `unavailable`.
pub fn list_local_branches(workspace: &Path) -> BranchList {
    local::list(workspace)
}

/// Switch the workspace's checkout to an existing local branch.
pub fn switch_branch(workspace: &Path, name: &str) -> BranchSwitchOutcome {
    local::switch(workspace, name, false)
}

/// Create a local branch from HEAD and switch the workspace's checkout to it.
pub fn create_branch(workspace: &Path, name: &str) -> BranchSwitchOutcome {
    local::switch(workspace, name, true)
}

/// How long a checkout may run before Git is asked to stop (Unix) or the
/// switch reports it unfinished (Windows).
pub const CHECKOUT_LIMIT: Duration = Duration::from_secs(120);
/// How long Unix Git has to exit after SIGTERM.
pub const STOP_GRACE: Duration = Duration::from_secs(10);

/// A workspace's Git worktree, opened once. Its root names the checkout a
/// switch changes, and the switch runs Git in the folder opened here, so a
/// folder replaced after opening cannot redirect it. On Windows the root
/// stays pinned while this lives: nobody can rename or replace it or a
/// folder above it, so hold it for one switch only.
pub struct BranchCheckout {
    workspace: PathBuf,
    repository: local::Repository,
    checkout_limit: Duration,
    stop_grace: Duration,
}

/// What [`BranchCheckout::prepare`] found before anything changes.
pub enum SwitchPreparation {
    /// Nothing will run: the branch is already current, or the switch is refused.
    Settled(BranchSwitchOutcome),
    /// A checkout would change the worktree; [`BranchCheckout::run`] runs it.
    Ready(PreparedSwitch),
}

/// A switch that passed every check that changes nothing.
pub struct PreparedSwitch {
    name: String,
    create: bool,
}

/// What a checkout run reported, and the Git it left running, if any.
pub struct CheckoutRun {
    pub outcome: BranchSwitchOutcome,
    /// Git did not exit in time (`outcome` is `interrupted`). It may still
    /// write the working tree, index and refs; whoever fences the checkout
    /// keeps the fence until this returns.
    pub still_running: Option<RunningCheckout>,
}

/// A checkout's Git that outlived the checkout limit and any Unix grace.
pub struct RunningCheckout(std::sync::mpsc::Receiver<()>);

impl RunningCheckout {
    /// Blocks until Git has exited and been reaped.
    pub fn wait(self) {
        let _ = self.0.recv();
    }
}

impl BranchCheckout {
    pub fn open(workspace: &Path) -> Result<Self, String> {
        Ok(Self {
            workspace: workspace.to_owned(),
            repository: local::open(workspace)?,
            checkout_limit: CHECKOUT_LIMIT,
            stop_grace: STOP_GRACE,
        })
    }

    /// Other limits than [`CHECKOUT_LIMIT`] and [`STOP_GRACE`], so a test of
    /// a hung checkout runs in seconds.
    pub fn with_checkout_limit(mut self, limit: Duration) -> Self {
        self.checkout_limit = limit;
        self
    }

    pub fn with_stop_grace(mut self, grace: Duration) -> Self {
        self.stop_grace = grace;
        self
    }

    /// The canonical root of the worktree, as Git reports it.
    pub fn root(&self) -> &Path {
        &self.repository.root
    }

    /// The checks that change nothing: the name, the branch already being
    /// current, and whether the branch exists (or must not, to create it).
    pub fn prepare(&self, name: &str, create: bool) -> SwitchPreparation {
        local::prepare(&self.workspace, &self.repository, name, create)
    }

    /// The last Git probe before a checkout, run once its switch is claimed:
    /// the branch may have gone since [`prepare`](Self::prepare), and Git
    /// would then detach onto a tag or commit of that name. `Some` refuses.
    /// [`run`](Self::run) runs no Git probe of its own, so a caller can
    /// make its last serialized decision between the two.
    pub fn recheck(&self, prepared: &PreparedSwitch) -> Option<BranchSwitchOutcome> {
        local::recheck(&self.repository, prepared)
    }

    /// Runs the checkout that [`prepare`](Self::prepare) admitted. Returns
    /// once Git has exited, or once Git outlived the checkout limit and any
    /// Unix grace; it never waits longer than the two together (and a second to
    /// collect output).
    pub fn run(&self, prepared: PreparedSwitch) -> CheckoutRun {
        local::run(
            &self.workspace,
            &self.repository,
            &prepared,
            local::Limits {
                run: self.checkout_limit,
                grace: self.stop_grace,
            },
        )
    }

    /// Switch to an existing local branch, or create it from HEAD first. A
    /// Git that outlives the limits is left to exit on its own.
    pub fn switch(&self, name: &str, create: bool) -> BranchSwitchOutcome {
        let prepared = match self.prepare(name, create) {
            SwitchPreparation::Settled(outcome) => return outcome,
            SwitchPreparation::Ready(prepared) => prepared,
        };
        if let Some(refused) = self.recheck(&prepared) {
            return refused;
        }
        self.run(prepared).outcome
    }
}

mod local {
    use super::*;
    use crate::{CheckpointError, git_process, git_read, tree_git_directories::TreeGitDirectories};
    use bytebite_code_contracts::{BranchEntry, WorkspaceCheckout};
    use std::{fs::File, process::Command, time::Instant};
    #[cfg(unix)]
    use {
        crate::git_process::PipeCapture,
        std::{
            os::{
                fd::{AsRawFd, FromRawFd},
                unix::{fs::MetadataExt, process::CommandExt},
            },
            process::{ExitStatus, Stdio},
            sync::mpsc,
            thread,
        },
    };

    /// Read-only probes may be stopped at this limit.
    const PROBE_LIMIT: Duration = Duration::from_secs(5);
    const OUTPUT_BYTES: usize = 4 * 1024 * 1024;
    #[cfg(unix)]
    const ERROR_BYTES: usize = 32 * 1024;
    /// How long the output of an exited checkout is waited for. A filter's
    /// descendant may hold a pipe open far longer; its reader is then left
    /// behind, still draining, so the descendant never blocks on a full pipe.
    #[cfg(unix)]
    const READER_JOIN: Duration = Duration::from_secs(1);
    const UNAVAILABLE: &str = "Workspace folder is unavailable.";
    const REPLACED: &str =
        "The workspace folder changed while its Git worktree was opened. Try again.";
    const UNVERIFIED: &str = "This folder's Git metadata does not point back to it, \
        so its branch cannot be switched here.";
    /// How a checkout that outlived its grace is described.
    #[cfg(unix)]
    const STILL_RUNNING: &str = "did not stop when asked";
    /// Windows never ends a checkout's Git, so it was not necessarily asked.
    #[cfg(windows)]
    const STILL_RUNNING: &str = "is still running";

    pub(super) fn unavailable(workspace: &Path, reason: &str) -> BranchList {
        BranchList {
            workspace: workspace.to_string_lossy().into_owned(),
            current: None,
            branches: Vec::new(),
            unavailable: Some(reason.into()),
        }
    }

    /// A worktree whose administrative directory names it back. Every Git
    /// command runs at `directory` with these directories pinned, so a `.git`
    /// file that points elsewhere cannot redirect a read or a checkout.
    pub(super) struct Repository {
        directory: File,
        pub(super) root: PathBuf,
        git: TreeGitDirectories,
    }

    fn refused(message: impl Into<String>) -> BranchSwitchOutcome {
        BranchSwitchOutcome::Refused {
            message: message.into(),
        }
    }

    /// Git's own words, or what stopped it from answering.
    fn failure(error: CheckpointError) -> String {
        match error {
            CheckpointError::Incomplete(message) if message.contains("timed out") => {
                "Git did not finish in time.".into()
            }
            error => error.to_string(),
        }
    }

    /// A read-only probe, stopped at [`PROBE_LIMIT`] or the output cap.
    fn probe(command: Command, args: &[&str]) -> Result<git_read::ReadOutput, String> {
        let output = git_read::execute_within(
            command,
            args,
            None,
            git_read::OutputLimit::Strict(OUTPUT_BYTES),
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
    /// rediscovered from the folder's `.git` entry. Git starts in the root
    /// opened first (its descriptor on Unix; on Windows its path, which the
    /// pin keeps naming it); an ordinary repository's `.git` is named
    /// relative to it, so a root replaced after it was opened cannot lend
    /// Git its index and refs. A linked worktree's or submodule's
    /// administrative directory lies elsewhere and is named by its validated path.
    fn bound_command(repository: &Repository) -> Command {
        let mut command = git_read::read_command(&repository.directory);
        if repository.git.embedded() {
            command.env("GIT_DIR", ".git").env("GIT_COMMON_DIR", ".git");
        } else {
            command
                .env("GIT_DIR", &repository.git.git_path)
                .env("GIT_COMMON_DIR", &repository.git.common_path);
        }
        command.env("GIT_WORK_TREE", ".");
        command
    }

    /// How long a checkout may run, and how long it has to exit after that.
    #[derive(Clone, Copy)]
    pub(super) struct Limits {
        pub(super) run: Duration,
        pub(super) grace: Duration,
    }

    /// How a checkout ended.
    pub(super) enum Exit {
        Exited {
            output: git_read::ReadOutput,
            /// Git was asked to stop at the checkout limit.
            stopped: bool,
        },
        /// Git outlived the limit and any Unix grace; this waits for it.
        StillRunning(RunningCheckout),
    }

    /// Runs a mutating Git command and only ever waits for Git's exit, never
    /// for its pipes. Killing a checkout while it replaces files would leave
    /// a stale index lock, so past `limits.run` Git's process group only gets
    /// SIGTERM, on which Git removes its own lock files; there is no SIGKILL.
    /// A Git still alive `limits.grace` later is handed back as running.
    /// Output is drained on reader threads and collected for at most
    /// [`READER_JOIN`] after Git exits; past the caps it is discarded, not
    /// fatal. Every wait here is bounded.
    #[cfg(unix)]
    pub(super) fn run_to_exit(
        mut command: Command,
        args: &[&str],
        limits: Limits,
    ) -> Result<Exit, String> {
        let mut child = command
            .process_group(0)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not run Git: {error}"))?;
        let group = child.id() as libc::pid_t;
        let stdout = PipeCapture::start(child.stdout.take().unwrap(), OUTPUT_BYTES);
        let stderr = PipeCapture::start(child.stderr.take().unwrap(), ERROR_BYTES);
        let (exit, exited) = mpsc::channel::<std::io::Result<ExitStatus>>();
        thread::spawn(move || {
            let _ = exit.send(child.wait());
        });
        let lost = || "Could not wait for Git.".to_string();
        let mut stopped = false;
        let status = match exited.recv_timeout(limits.run) {
            Ok(status) => status,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(lost()),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // SAFETY: spawn made Git the leader of this fresh process group,
                // which holds only Git and its filters, never the caller's group.
                // Git is not reaped before it exits, so the group still exists.
                unsafe { libc::kill(-group, libc::SIGTERM) };
                stopped = true;
                match exited.recv_timeout(limits.grace) {
                    Ok(status) => status,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Err(lost()),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let (done, waited) = mpsc::channel();
                        thread::spawn(move || {
                            let _ = exited.recv();
                            let _ = done.send(());
                        });
                        return Ok(Exit::StillRunning(RunningCheckout(waited)));
                    }
                }
            }
        }
        .map_err(|error| format!("Could not wait for Git: {error}"))?;
        let until = Instant::now() + READER_JOIN;
        let (stdout, stderr) = (stdout.collect(until), stderr.collect(until));
        Ok(Exit::Exited {
            output: git_read::ReadOutput {
                status,
                limited: stdout.over_cap || stderr.over_cap,
                stdout: stdout.bytes,
                stderr: stderr.bytes,
            },
            stopped,
        })
    }

    /// The checkout on Windows, where no signal makes Git remove its own lock
    /// files and ending its job mid-write would leave a stale index lock and
    /// a half-replaced tree. The job's supervisor never ends Git: after
    /// `limits.run` a Git still alive is handed back as
    /// running and the checkout stays fenced until it exits on its own.
    #[cfg(windows)]
    pub(super) fn run_to_exit(
        mut command: Command,
        args: &[&str],
        limits: Limits,
    ) -> Result<Exit, String> {
        use git_read::windows::{CheckoutExit, run_checkout};
        command.args(args);
        Ok(match run_checkout(command, limits.run)? {
            CheckoutExit::Exited(output) => Exit::Exited {
                output,
                stopped: false,
            },
            CheckoutExit::StillRunning(exited) => Exit::StillRunning(RunningCheckout(exited)),
        })
    }

    /// "2 minutes" or "1 second".
    fn spoken(limit: Duration) -> String {
        let seconds = limit.as_secs();
        let (count, unit) = if seconds >= 60 && seconds.is_multiple_of(60) {
            (seconds / 60, "minute")
        } else {
            (seconds, "second")
        };
        format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
    }

    /// Opens the saved workspace folder itself, component by component without
    /// following links, so Git never runs where a replacing link points. On
    /// Windows the result pins the folder and every folder above it.
    fn open_directory(workspace: &Path) -> Result<File, String> {
        crate::workspace_tree::OpenWorkspace::open(workspace)
            .and_then(|root| root.entry(Path::new(""), true))
            .map(|entry| entry.file)
            .map_err(|_| UNAVAILABLE.to_string())
    }

    #[cfg(unix)]
    fn identity(directory: &File) -> Option<(u64, u64)> {
        directory
            .metadata()
            .ok()
            .map(|metadata| (metadata.dev(), metadata.ino()))
    }

    #[cfg(windows)]
    fn identity(directory: &File) -> Option<crate::pinned_folder::FileIdentity> {
        crate::pinned_folder::identity(directory).ok()
    }

    /// Whether `root` still names `directory`.
    fn names(root: &Path, directory: &File) -> bool {
        open_directory(root)
            .ok()
            .and_then(|named| identity(&named))
            .is_some_and(|named| Some(named) == identity(directory))
    }

    /// The worktree root as an ancestor of the folder opened first, reached
    /// through its descriptor rather than by name, and only if `root` still
    /// names it. A folder replaced after Git answered binds nothing.
    #[cfg(unix)]
    fn root_of(opened: &File, workspace: &Path, root: &Path) -> Result<File, String> {
        // Git names another folder when the metadata points elsewhere (a copy's
        // `.git` file whose module or worktree serves the original).
        if !workspace.starts_with(root) {
            return Err(UNVERIFIED.into());
        }
        let wanted = open_directory(root)
            .ok()
            .and_then(|named| identity(&named))
            .ok_or_else(|| REPLACED.to_string())?;
        let mut directory = opened.try_clone().map_err(|_| UNAVAILABLE.to_string())?;
        for _ in 0..=workspace.components().count() {
            let current = identity(&directory).ok_or_else(|| UNAVAILABLE.to_string())?;
            if current == wanted {
                return Ok(directory);
            }
            // SAFETY: openat uses a live directory descriptor and a
            // NUL-terminated name; the result is owned by the returned File.
            let parent = unsafe {
                libc::openat(
                    directory.as_raw_fd(),
                    c"..".as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if parent < 0 {
                break;
            }
            directory = unsafe { File::from_raw_fd(parent) };
            if identity(&directory) == Some(current) {
                // `..` of the file system root is the root itself.
                break;
            }
        }
        Err(REPLACED.into())
    }

    /// The worktree root as the folder opened first or one above it. The
    /// opened folder's pin keeps it and every folder above it from being
    /// renamed, moved or replaced, so the path it has now, which Git ran
    /// at, and each folder on that path keep naming the same folders while
    /// it lives. The root is bound only when it lies on that path, and is
    /// pinned in turn, without following a link.
    #[cfg(windows)]
    fn root_of(opened: &File, _workspace: &Path, root: &Path) -> Result<File, String> {
        let found = crate::pinned_folder::path_of(opened).map_err(|_| UNAVAILABLE.to_string())?;
        // Git names another folder when the metadata points elsewhere (a copy's
        // `.git` file whose module or worktree serves the original).
        if !found.starts_with(root) {
            return Err(UNVERIFIED.into());
        }
        open_directory(root).map_err(|_| REPLACED.to_string())
    }

    /// Opens the workspace and finds its Git worktree, or says why not.
    pub(super) fn open(workspace: &Path) -> Result<Repository, String> {
        let opened = open_directory(workspace)?;
        let output = probe(
            git_read::read_command(&opened),
            &["rev-parse", "--show-toplevel"],
        )?;
        if !output.status.success() {
            let message = git_process::failure_message(&output.stderr);
            return Err(if message.contains("not a git repository") {
                "Not a Git repository.".into()
            } else {
                message
            });
        }
        let root = String::from_utf8(output.stdout)
            .map_err(|_| "Git returned a non-UTF-8 worktree path.".to_string())?;
        let root = PathBuf::from(root.trim_end_matches('\n'));
        let root = bytebite_code_contracts::path_spelling::canonical(&root).unwrap_or(root);
        #[cfg(test)]
        discovery::run();
        let directory = root_of(&opened, workspace, &root)?;
        // The same check the Files reader makes: the worktree's Git metadata
        // must name this root back. A copied worktree's `.git` file still
        // names the original's, and Git would move the original's HEAD and index.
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

    /// Where another worktree has a branch checked out: Git's path on Unix;
    /// on Windows the path in its plain spelling when it resolves, since Git
    /// for Windows writes it with forward slashes.
    fn shown_worktree(path: &str, canonical: Option<&PathBuf>) -> String {
        #[cfg(windows)]
        if let Some(canonical) = canonical {
            return canonical.to_string_lossy().into_owned();
        }
        let _ = canonical;
        path.to_owned()
    }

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
            return Err(git_process::failure_message(&output.stderr));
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
                .then(|| bytebite_code_contracts::path_spelling::canonical(Path::new(path)).ok())
                .filter(|canonical| {
                    canonical.as_ref().map_or(Path::new(path), PathBuf::as_path)
                        != repository.root.as_path()
                })
                .map(|canonical| shown_worktree(path, canonical.as_ref()));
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

    fn checkout_after(workspace: &Path, name: &str) -> WorkspaceCheckout {
        crate::read_workspace_checkout(workspace).unwrap_or_else(|| WorkspaceCheckout {
            label: name.into(),
            is_worktree: false,
            detached: false,
        })
    }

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
    fn already_current(workspace: &Path, name: &str, create: bool) -> Option<WorkspaceCheckout> {
        (!create)
            .then(|| crate::read_workspace_checkout(workspace))
            .flatten()
            .filter(|checkout| !checkout.detached && checkout.label == name)
    }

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
        match BranchCheckout::open(workspace) {
            Ok(checkout) => checkout.switch(name, create),
            Err(message) => refused(message),
        }
    }

    pub(super) fn prepare(
        workspace: &Path,
        repository: &Repository,
        name: &str,
        create: bool,
    ) -> SwitchPreparation {
        if let Err(message) = checked_name(name) {
            return SwitchPreparation::Settled(refused(message));
        }
        if let Some(checkout) = already_current(workspace, name, create) {
            return SwitchPreparation::Settled(BranchSwitchOutcome::Switched { checkout });
        }
        match admit(repository, name, create) {
            Ok(()) => SwitchPreparation::Ready(PreparedSwitch {
                name: name.to_owned(),
                create,
            }),
            Err(message) => SwitchPreparation::Settled(refused(message)),
        }
    }

    fn branch_exists(repository: &Repository, name: &str) -> Result<bool, String> {
        let reference = format!("refs/heads/{name}");
        let exists = probe(
            bound_command(repository),
            &["show-ref", "--verify", "--quiet", &reference],
        )?;
        match exists.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(git_process::failure_message(&exists.stderr)),
        }
    }

    fn admit(repository: &Repository, name: &str, create: bool) -> Result<(), String> {
        let format = probe(
            bound_command(repository),
            &["check-ref-format", "--branch", name],
        )?;
        // `--branch` also expands `@{-1}`; only a literal, valid name is accepted.
        if !format.status.success() || String::from_utf8_lossy(&format.stdout).trim_end() != name {
            return Err(format!("“{name}” is not a valid branch name."));
        }
        let exists = branch_exists(repository, name)?;
        if create && exists {
            return Err(format!("A branch named “{name}” already exists."));
        }
        if !create && !exists {
            return Err(format!("No local branch named “{name}”."));
        }
        Ok(())
    }

    /// Git for Windows follows a junction when populating a tracked folder.
    /// Check both sides of each rename and every component, including the
    /// final name. Never hold a file open across the checkout itself.
    #[cfg(windows)]
    fn check_checkout_paths(repository: &Repository, name: &str) -> Result<(), String> {
        use crate::pinned_folder::{EntryKind, OpenError, open_entry};

        let reference = format!("refs/heads/{name}");
        let paths = probe(
            bound_command(repository),
            &[
                "diff-index",
                "--cached",
                "--no-renames",
                "--no-ext-diff",
                "--name-only",
                "-z",
                &reference,
                "--",
            ],
        )?;
        if !paths.status.success() {
            return Err(git_process::failure_message(&paths.stderr));
        }
        let until = Instant::now() + PROBE_LIMIT;
        for path in paths
            .stdout
            .split(|b| *b == 0)
            .filter(|path| !path.is_empty())
        {
            let path =
                std::str::from_utf8(path).map_err(|_| "Git returned a non-UTF-8 checkout path.")?;
            let mut parent = None;
            for part in path.split('/') {
                if Instant::now() >= until {
                    return Err("Checking checkout paths timed out. Try again.".into());
                }
                match open_entry(
                    parent.as_ref().unwrap_or(&repository.directory),
                    part.as_ref(),
                ) {
                    Ok((folder, EntryKind::Directory)) => parent = Some(folder),
                    Ok((_, EntryKind::File)) | Err(OpenError::Missing) => break,
                    Ok((_, EntryKind::Link | EntryKind::Other)) => {
                        return Err(format!(
                            "Cannot switch branches through a link or special file at {path}."
                        ));
                    }
                    Err(_) => return Err(format!("Could not verify the checkout path {path}.")),
                }
            }
        }
        Ok(())
    }

    pub(super) fn recheck(
        repository: &Repository,
        prepared: &PreparedSwitch,
    ) -> Option<BranchSwitchOutcome> {
        if prepared.create {
            // `checkout -b` itself refuses a name that has appeared since.
            return None;
        }
        match branch_exists(repository, &prepared.name) {
            Ok(true) => {
                #[cfg(windows)]
                if let Err(message) = check_checkout_paths(repository, &prepared.name) {
                    return Some(refused(message));
                }
                None
            }
            Ok(false) => Some(refused(format!(
                "No local branch named “{}”.",
                prepared.name
            ))),
            Err(message) => Some(refused(message)),
        }
    }

    pub(super) fn run(
        workspace: &Path,
        repository: &Repository,
        prepared: &PreparedSwitch,
        limits: Limits,
    ) -> CheckoutRun {
        let settled = |outcome| CheckoutRun {
            outcome,
            still_running: None,
        };
        let args: &[&str] = if prepared.create {
            &["checkout", "-b", &prepared.name]
        } else {
            &["checkout", &prepared.name, "--"]
        };
        // The root and its metadata may have been replaced since they were
        // opened; this is the last look before Git starts, and no Git runs
        // in between.
        if !names(&repository.root, &repository.directory) {
            return settled(refused(REPLACED));
        }
        if repository
            .git
            .verify(&repository.root, &repository.directory)
            .is_err()
        {
            return settled(refused(UNVERIFIED));
        }
        #[cfg(test)]
        before_spawn::run();
        let (output, stopped) = match run_to_exit(bound_command(repository), args, limits) {
            Err(message) => return settled(refused(message)),
            Ok(Exit::StillRunning(running)) => {
                return CheckoutRun {
                    outcome: BranchSwitchOutcome::Interrupted {
                        message: format!(
                            "Git did not finish switching branch in {} and {STILL_RUNNING}. \
                             The checkout's state is unknown; no new work starts in it \
                             until Git exits.",
                            spoken(limits.run)
                        ),
                    },
                    still_running: Some(running),
                };
            }
            Ok(Exit::Exited { output, stopped }) => (output, stopped),
        };
        settled(if output.status.success() {
            BranchSwitchOutcome::Switched {
                checkout: checkout_after(workspace, &prepared.name),
            }
        } else if stopped {
            BranchSwitchOutcome::Interrupted {
                message: format!(
                    "Git did not finish switching branch in {} and was stopped. \
                     The working tree may be partly switched; check `git status`.",
                    spoken(limits.run)
                ),
            }
        } else {
            refused(git_process::failure_message(&output.stderr))
        })
    }

    /// A test's hook after the last identity check, just before Git starts.
    #[cfg(test)]
    pub(super) mod before_spawn {
        use std::cell::RefCell;
        thread_local! {
            pub static HOOK: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
        }
        pub fn run() {
            if let Some(hook) = HOOK.with(|hook| hook.borrow_mut().take()) {
                hook();
            }
        }
    }

    /// A test's hook between Git naming the root and the root being bound.
    #[cfg(test)]
    pub(super) mod discovery {
        use std::cell::RefCell;
        thread_local! {
            pub static AFTER: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
        }
        pub fn run() {
            if let Some(hook) = AFTER.with(|hook| hook.borrow_mut().take()) {
                hook();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    fn git(directory: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(directory)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn repository(path: &Path) {
        fs::create_dir(path).unwrap();
        git(path, &["init", "-q", "--initial-branch=main"]);
        fs::write(path.join("file.txt"), "base\n").unwrap();
        git(path, &["add", "-A"]);
        git(path, &["commit", "-qm", "base"]);
        git(path, &["branch", "feature"]);
    }

    fn head(path: &Path) -> String {
        git(path, &["symbolic-ref", "--short", "HEAD"])
            .trim()
            .into()
    }

    /// Two repositories, `saved` and `other`, each with `main` and `feature`.
    fn saved_and_other() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = bytebite_code_contracts::path_spelling::canonical(dir.path()).unwrap();
        let saved = base.join("saved");
        let other = base.join("other");
        repository(&saved);
        repository(&other);
        (dir, saved, other, base.join("saved.moved"))
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_replaced_after_git_names_its_root_is_never_switched() {
        let (_dir, saved, other, moved) = saved_and_other();
        {
            let (saved, other, moved) = (saved.clone(), other.clone(), moved.clone());
            local::discovery::AFTER.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    fs::rename(&saved, &moved).unwrap();
                    fs::rename(&other, &saved).unwrap();
                }));
            });
        }

        let opened = BranchCheckout::open(&saved);
        let outcome = opened
            .as_ref()
            .map(|checkout| checkout.switch("feature", false));
        assert!(opened.is_err(), "bound to the replacement: {outcome:?}");
        // The replacement now at the saved path and the original both keep their branch.
        assert_eq!(head(&saved), "main");
        assert_eq!(head(&moved), "main");
    }

    #[cfg(unix)]
    #[test]
    fn a_root_replaced_just_before_git_starts_lends_git_none_of_its_metadata() {
        let (_dir, saved, other, moved) = saved_and_other();
        let checkout = BranchCheckout::open(&saved).unwrap();
        let SwitchPreparation::Ready(prepared) = checkout.prepare("feature", false) else {
            panic!("feature is not ready to switch");
        };
        assert!(checkout.recheck(&prepared).is_none());
        {
            let (saved, other, moved) = (saved.clone(), other.clone(), moved.clone());
            local::before_spawn::HOOK.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    fs::rename(&saved, &moved).unwrap();
                    fs::rename(&other, &saved).unwrap();
                }));
            });
        }

        let outcome = checkout.run(prepared).outcome;
        // Git ran in the folder that was opened, with that folder's own `.git`:
        // the replacement now at the saved path keeps its branch, index and files.
        assert_eq!(head(&saved), "main", "{outcome:?}");
        assert_eq!(git(&saved, &["status", "--porcelain"]), "");
        assert!(
            matches!(outcome, BranchSwitchOutcome::Switched { .. }),
            "{outcome:?}"
        );
        assert_eq!(head(&moved), "feature");
    }

    #[cfg(windows)]
    type RenameResult = std::rc::Rc<std::cell::Cell<Option<bool>>>;

    /// Tries to move `saved` aside and put `other` in its place; records
    /// whether the first rename succeeded.
    #[cfg(windows)]
    fn replace_attempt(
        saved: &Path,
        other: &Path,
        moved: &Path,
    ) -> (RenameResult, Box<dyn FnOnce()>) {
        let renamed = std::rc::Rc::new(std::cell::Cell::new(None));
        let (saved, other, moved, record) = (
            saved.to_owned(),
            other.to_owned(),
            moved.to_owned(),
            renamed.clone(),
        );
        let attempt = Box::new(move || {
            let first = fs::rename(&saved, &moved).is_ok();
            if first {
                let _ = fs::rename(&other, &saved);
            }
            record.set(Some(first));
        });
        (renamed, attempt)
    }

    /// On Windows the opened folder is pinned from the start: once Git has
    /// named its root, the folder cannot be moved aside or replaced, and
    /// the switch changes the saved repository only.
    #[cfg(windows)]
    #[test]
    fn a_folder_cannot_be_replaced_after_git_names_its_root() {
        let (_dir, saved, other, moved) = saved_and_other();
        let (renamed, attempt) = replace_attempt(&saved, &other, &moved);
        local::discovery::AFTER.with(|hook| *hook.borrow_mut() = Some(attempt));

        let checkout = BranchCheckout::open(&saved).unwrap();
        assert_eq!(renamed.get(), Some(false), "the opened folder was moved");
        let outcome = checkout.switch("feature", false);
        assert!(
            matches!(outcome, BranchSwitchOutcome::Switched { .. }),
            "{outcome:?}"
        );
        drop(checkout);
        assert_eq!(head(&saved), "feature");
        assert_eq!(head(&other), "main");
        assert!(!moved.exists());
    }

    /// The root stays pinned until the checkout: the last moment before Git
    /// starts cannot swap another repository in under the saved path.
    #[cfg(windows)]
    #[test]
    fn a_root_cannot_be_replaced_just_before_git_starts() {
        let (_dir, saved, other, moved) = saved_and_other();
        let checkout = BranchCheckout::open(&saved).unwrap();
        let SwitchPreparation::Ready(prepared) = checkout.prepare("feature", false) else {
            panic!("feature is not ready to switch");
        };
        assert!(checkout.recheck(&prepared).is_none());
        let (renamed, attempt) = replace_attempt(&saved, &other, &moved);
        local::before_spawn::HOOK.with(|hook| *hook.borrow_mut() = Some(attempt));

        let run = checkout.run(prepared);
        assert_eq!(renamed.get(), Some(false), "the pinned root was moved");
        assert!(
            matches!(run.outcome, BranchSwitchOutcome::Switched { .. }),
            "{:?}",
            run.outcome
        );
        assert!(run.still_running.is_none());
        drop(checkout);
        assert_eq!(head(&saved), "feature");
        assert_eq!(git(&saved, &["status", "--porcelain"]), "");
        assert_eq!(head(&other), "main");
    }

    /// The process group of a test double that wrote its pid to `file`.
    #[cfg(unix)]
    fn group_in(file: &Path) -> libc::pid_t {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(pid) = fs::read_to_string(file)
                && let Ok(pid) = pid.trim().parse()
            {
                return pid;
            }
            assert!(std::time::Instant::now() < deadline, "no pid written");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Runs `script` as the checkout's Git under `limits`, on a thread, and
    /// fails instead of hanging when the supervisor does not return in time.
    #[cfg(unix)]
    fn supervise(script: &str, limits: local::Limits, within: Duration) -> local::Exit {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(local::run_to_exit(command, &[], limits));
        });
        match receiver.recv_timeout(within) {
            Ok(exit) => exit.unwrap(),
            Err(_) => panic!("the checkout supervisor did not return within {within:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_git_that_survives_sigterm_is_handed_back_still_running() {
        let dir = tempfile::tempdir().unwrap();
        let pid = dir.path().join("git.pid");
        let started = std::time::Instant::now();
        let exit = supervise(
            &format!("trap '' TERM; echo $$ > '{}'; sleep 30", pid.display()),
            local::Limits {
                run: Duration::from_millis(300),
                grace: Duration::from_millis(300),
            },
            Duration::from_secs(5),
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        let local::Exit::StillRunning(running) = exit else {
            panic!("a Git that ignores SIGTERM was reported as exited");
        };
        let group = group_in(&pid);
        // SAFETY: signal 0 only tests the group this test's double leads.
        assert_eq!(unsafe { libc::kill(-group, 0) }, 0, "Git is still running");
        let (sender, waited) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            running.wait();
            let _ = sender.send(());
        });
        assert!(
            waited.recv_timeout(Duration::from_millis(300)).is_err(),
            "the wait returned while Git still ran"
        );
        // SAFETY: as above; this ends the double so the wait can return.
        unsafe { libc::kill(-group, libc::SIGKILL) };
        waited
            .recv_timeout(Duration::from_secs(5))
            .expect("the wait returns once Git exits");
    }

    #[cfg(unix)]
    #[test]
    fn busy_pipes_held_by_descendants_never_hold_the_supervisor() {
        let dir = tempfile::tempdir().unwrap();
        let pid = dir.path().join("git.pid");
        // Git exits at once; its descendants keep both pipes busy forever.
        let started = std::time::Instant::now();
        let exit = supervise(
            &format!(
                "echo $$ > '{}'; yes & yes & yes >&2 & yes >&2 & exit 3",
                pid.display()
            ),
            local::Limits {
                run: Duration::from_secs(30),
                grace: Duration::from_secs(1),
            },
            Duration::from_secs(10),
        );
        let elapsed = started.elapsed();
        // SAFETY: ends the double's descendants, which share its group.
        unsafe { libc::kill(-group_in(&pid), libc::SIGKILL) };
        let local::Exit::Exited { output, stopped } = exit else {
            panic!("an exited Git was reported as running");
        };
        assert_eq!(output.status.code(), Some(3));
        assert!(!stopped);
        assert!(output.limited, "output past the caps is discarded");
        assert!(elapsed < Duration::from_secs(5), "waited {elapsed:?}");
    }
}
