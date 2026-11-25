//! Local branch list, switch and create for the composer's branch picker
//! (D-65, `docs/specs/branch-switching.md`). This is the only place the app
//! changes a branch; it never stashes, forces or touches remotes.
use sphyrna_contracts::{BranchList, BranchSwitchOutcome};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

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

/// How long a checkout may run before Git is asked to stop.
pub const CHECKOUT_LIMIT: Duration = Duration::from_secs(120);

/// A workspace's Git worktree, opened once. Its root names the checkout a
/// switch changes, and the switch runs Git in the folder opened here, so a
/// folder replaced after opening cannot redirect it.
pub struct BranchCheckout {
    workspace: PathBuf,
    #[cfg(unix)]
    repository: local::Repository,
    checkout_limit: Duration,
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
    #[cfg_attr(not(unix), allow(dead_code))]
    name: String,
    #[cfg_attr(not(unix), allow(dead_code))]
    create: bool,
}

impl BranchCheckout {
    pub fn open(workspace: &Path) -> Result<Self, String> {
        #[cfg(unix)]
        {
            Ok(Self {
                workspace: workspace.to_owned(),
                repository: local::open(workspace)?,
                checkout_limit: CHECKOUT_LIMIT,
            })
        }
        #[cfg(not(unix))]
        {
            let _ = workspace;
            Err("Branch switching requires Unix file APIs.".into())
        }
    }

    /// Another limit than [`CHECKOUT_LIMIT`], so a test of a hung checkout runs in seconds.
    pub fn with_checkout_limit(mut self, limit: Duration) -> Self {
        self.checkout_limit = limit;
        self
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

    /// The checks that change nothing: the name, the branch already being
    /// current, and whether the branch exists (or must not, to create it).
    pub fn prepare(&self, name: &str, create: bool) -> SwitchPreparation {
        #[cfg(unix)]
        {
            local::prepare(&self.workspace, &self.repository, name, create)
        }
        #[cfg(not(unix))]
        {
            let _ = (name, create);
            SwitchPreparation::Settled(local::unsupported())
        }
    }

    /// Runs the checkout that [`prepare`](Self::prepare) admitted. Returns
    /// only once Git has exited.
    pub fn run(&self, prepared: PreparedSwitch) -> BranchSwitchOutcome {
        #[cfg(unix)]
        {
            local::run(
                &self.workspace,
                &self.repository,
                &prepared,
                self.checkout_limit,
            )
        }
        #[cfg(not(unix))]
        {
            let _ = prepared;
            local::unsupported()
        }
    }

    /// Switch to an existing local branch, or create it from HEAD first.
    pub fn switch(&self, name: &str, create: bool) -> BranchSwitchOutcome {
        match self.prepare(name, create) {
            SwitchPreparation::Settled(outcome) => outcome,
            SwitchPreparation::Ready(prepared) => self.run(prepared),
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
        io::{ErrorKind, Read},
        os::{
            fd::{AsRawFd, FromRawFd, OwnedFd},
            unix::{fs::MetadataExt, process::CommandExt},
        },
        process::{Command, Stdio},
        time::Instant,
    };

    /// Read-only probes may be stopped at this limit.
    #[cfg(unix)]
    const PROBE_LIMIT: Duration = Duration::from_secs(5);
    #[cfg(unix)]
    const OUTPUT_BYTES: usize = 4 * 1024 * 1024;
    #[cfg(unix)]
    const ERROR_BYTES: usize = 32 * 1024;
    /// How often a running checkout's pipes and exit are looked at.
    #[cfg(unix)]
    const POLL_INTERVAL: Duration = Duration::from_millis(20);
    #[cfg(unix)]
    const UNAVAILABLE: &str = "Workspace folder is unavailable.";
    #[cfg(unix)]
    const REPLACED: &str =
        "The workspace folder changed while its Git worktree was opened. Try again.";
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

    /// One of a running checkout's output pipes, read without ever waiting.
    #[cfg(unix)]
    struct Pipe {
        file: Option<File>,
        bytes: Vec<u8>,
        limit: usize,
        limited: bool,
    }

    #[cfg(unix)]
    impl Pipe {
        fn new(fd: OwnedFd, limit: usize) -> Self {
            // SAFETY: fcntl only changes the status flags of this live descriptor.
            unsafe {
                let flags = libc::fcntl(fd.as_raw_fd(), libc::F_GETFL);
                libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
            Self {
                file: Some(File::from(fd)),
                bytes: Vec::new(),
                limit,
                limited: false,
            }
        }

        /// Takes what the pipe holds now; closes it at its end.
        fn read_available(&mut self) {
            let Some(file) = &mut self.file else {
                return;
            };
            let mut chunk = [0; 8192];
            loop {
                match file.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => {
                        let keep = count.min(self.limit.saturating_sub(self.bytes.len()));
                        self.bytes.extend_from_slice(&chunk[..keep]);
                        self.limited |= keep < count;
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                    // Losing Git's words is not fatal; its exit status is the result.
                    Err(_) => break,
                }
            }
            self.file = None;
        }
    }

    /// Sleeps until a pipe has something to read or `timeout` passes.
    #[cfg(unix)]
    fn wait_readable(pipes: &[Pipe], timeout: Duration) {
        let mut fds: Vec<_> = pipes
            .iter()
            .filter_map(|pipe| pipe.file.as_ref())
            .map(|file| libc::pollfd {
                fd: file.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        // SAFETY: `fds` holds `fds.len()` initialized entries for live descriptors.
        unsafe {
            libc::poll(
                fds.as_mut_ptr(),
                fds.len() as libc::nfds_t,
                timeout.as_millis() as libc::c_int,
            )
        };
    }

    /// How a checkout ended.
    #[cfg(unix)]
    struct Finished {
        output: git_read::ReadOutput,
        /// Git was asked to stop at the checkout limit.
        stopped: bool,
    }

    /// Runs a mutating Git command until Git itself exits. Killing a checkout
    /// while it replaces files would leave a stale index lock, so past `limit`
    /// Git's process group only gets SIGTERM, on which Git removes its own lock
    /// files; there is no SIGKILL, and this keeps waiting for Git to exit.
    /// Output is collected only while Git runs: a filter's descendant that
    /// still holds a pipe after Git exited is never waited for. Output past
    /// the caps is discarded, not fatal. The caller holds its switch claim
    /// for the whole run.
    #[cfg(unix)]
    fn run_to_exit(
        mut command: Command,
        args: &[&str],
        limit: Duration,
    ) -> Result<Finished, String> {
        let mut child = command
            .process_group(0)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not run Git: {error}"))?;
        let group = child.id() as libc::pid_t;
        let mut pipes = [
            Pipe::new(child.stdout.take().unwrap().into(), OUTPUT_BYTES),
            Pipe::new(child.stderr.take().unwrap().into(), ERROR_BYTES),
        ];
        let deadline = Instant::now() + limit;
        let mut stopped = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(_) => {
                    break child
                        .wait()
                        .map_err(|error| format!("Could not wait for Git: {error}"))?;
                }
            }
            if !stopped && Instant::now() >= deadline {
                // SAFETY: spawn made Git the leader of this fresh process group,
                // which holds only Git and its filters, never the caller's group.
                unsafe { libc::kill(-group, libc::SIGTERM) };
                stopped = true;
            }
            wait_readable(&pipes, POLL_INTERVAL);
            for pipe in &mut pipes {
                pipe.read_available();
            }
        };
        // What Git wrote before it exited is already in the pipes.
        for pipe in &mut pipes {
            pipe.read_available();
        }
        let [stdout, stderr] = pipes;
        Ok(Finished {
            output: git_read::ReadOutput {
                status,
                limited: stdout.limited || stderr.limited,
                stdout: stdout.bytes,
                stderr: stderr.bytes,
            },
            stopped,
        })
    }

    /// "2 minutes" or "1 second".
    #[cfg(unix)]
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
    /// following links, so Git never runs where a replacing symlink points.
    #[cfg(unix)]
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

    /// Whether `root` still names `directory`.
    #[cfg(unix)]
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

    /// Opens the workspace and finds its Git worktree, or says why not.
    #[cfg(unix)]
    pub(super) fn open(workspace: &Path) -> Result<Repository, String> {
        let opened = open_directory(workspace)?;
        let output = probe(
            git_read::read_command(&opened),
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
        match BranchCheckout::open(workspace) {
            Ok(checkout) => checkout.switch(name, create),
            Err(message) => refused(message),
        }
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
    fn branch_exists(repository: &Repository, name: &str) -> Result<bool, String> {
        let reference = format!("refs/heads/{name}");
        let exists = probe(
            bound_command(repository),
            &["show-ref", "--verify", "--quiet", &reference],
        )?;
        match exists.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(git_message(&exists)),
        }
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
    pub(super) fn run(
        workspace: &Path,
        repository: &Repository,
        prepared: &PreparedSwitch,
        limit: Duration,
    ) -> BranchSwitchOutcome {
        match checkout(repository, &prepared.name, prepared.create, limit) {
            Ok(()) => BranchSwitchOutcome::Switched {
                checkout: checkout_after(workspace, &prepared.name),
            },
            Err(message) => refused(message),
        }
    }

    #[cfg(unix)]
    fn checkout(
        repository: &Repository,
        name: &str,
        create: bool,
        limit: Duration,
    ) -> Result<(), String> {
        // The branch may have gone since it was prepared; Git would then
        // detach onto a tag or commit of that name, or track a remote branch.
        if !create && !branch_exists(repository, name)? {
            return Err(format!("No local branch named “{name}”."));
        }
        let args: &[&str] = if create {
            &["checkout", "-b", name]
        } else {
            &["checkout", name, "--"]
        };
        // The root and its metadata may have been replaced since they were opened.
        if !names(&repository.root, &repository.directory) {
            return Err(REPLACED.into());
        }
        repository
            .git
            .verify(&repository.root, &repository.directory)
            .map_err(|_| UNVERIFIED.to_string())?;
        let finished = run_to_exit(bound_command(repository), args, limit)?;
        if finished.output.status.success() {
            return Ok(());
        }
        if finished.stopped {
            return Err(format!(
                "Git did not finish switching branch in {} and was stopped. \
                 The working tree may be partly switched; check `git status`.",
                spoken(limit)
            ));
        }
        Err(git_message(&finished.output))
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

#[cfg(all(test, unix))]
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

    #[test]
    fn a_folder_replaced_after_git_names_its_root_is_never_switched() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let saved = base.join("saved");
        let other = base.join("other");
        repository(&saved);
        repository(&other);
        let moved = base.join("saved.moved");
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
}
