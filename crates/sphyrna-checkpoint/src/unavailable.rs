//! Turn checkpoints and Session worktrees where this crate has no pinned
//! workspace access (docs/plans/windows-phase.md, seam 8): the names of
//! `turn_checkpoint`, `turn_budget` and `worktrees`, each answering that the
//! capability is unavailable, so callers stay free of platform conditionals.
//!
//! The value types and the two naming rules are copies of the Unix modules'
//! declarations. A copy that falls behind fails this platform's build of the
//! engine, which uses their fields. The slice that implements the capability
//! here replaces this file and shares those declarations instead.
use crate::{CheckpointError, GitRepository, Result};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn unavailable<T>() -> Result<T> {
    Err(CheckpointError::Unsupported(
        "Turn changes are not available on this platform yet".into(),
    ))
}

/// No value exists: a checkpoint is never captured here.
#[derive(Debug)]
enum Never {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnChangesKind {
    Added,
    Deleted,
    Edited,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnChangesSummary {
    pub file_count: u32,
    pub additions: u64,
    pub deletions: u64,
    pub kind: Option<TurnChangesKind>,
    pub single_path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TurnCheckpointBudget {
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
}

impl TurnCheckpointBudget {
    pub fn new(deadline: Instant) -> Self {
        Self {
            deadline,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

impl Default for TurnCheckpointBudget {
    fn default() -> Self {
        Self::new(Instant::now() + Duration::from_secs(12))
    }
}

/// Never opens, so the engine runs without Turn checkpoints.
#[derive(Clone, Debug)]
pub struct TurnCheckpointStore(Arc<Never>);

impl TurnCheckpointStore {
    pub fn open(_app_state: &Path) -> Result<Self> {
        unavailable()
    }

    pub fn capture(
        &self,
        _repository: &GitRepository,
        _budget: &TurnCheckpointBudget,
    ) -> Result<TurnCheckpoint> {
        match *self.0 {}
    }
}

#[derive(Debug)]
pub struct TurnCheckpoint(Never);

impl TurnCheckpoint {
    pub fn root(&self) -> &Path {
        match self.0 {}
    }

    pub fn tree_oid(&self) -> &str {
        match self.0 {}
    }

    pub fn head_oid(&self) -> Option<&str> {
        match self.0 {}
    }

    pub fn captured_at_ms(&self) -> u64 {
        match self.0 {}
    }
}

pub fn compare_turn_checkpoints(
    _repository: &GitRepository,
    before: &TurnCheckpoint,
    _after: &TurnCheckpoint,
) -> Result<TurnChangesSummary> {
    match before.0 {}
}

pub fn compare_turn_checkpoints_with_budget(
    _repository: &GitRepository,
    before: &TurnCheckpoint,
    _after: &TurnCheckpoint,
    _budget: &TurnCheckpointBudget,
) -> Result<TurnChangesSummary> {
    match before.0 {}
}

impl GitRepository {
    /// Discovery itself is unavailable here, so no budget is consumed.
    pub fn discover_for_turn(
        workspace: &Path,
        _budget: &TurnCheckpointBudget,
    ) -> Result<Option<Self>> {
        Self::discover(workspace)
    }
}

pub mod worktrees {
    use sha2::{Digest, Sha256};
    use std::{
        collections::HashSet,
        path::{Path, PathBuf},
        sync::atomic::AtomicBool,
    };

    pub const WORKTREE_BRANCH_PREFIX: &str = "bytebite";

    /// Why a Session cannot work in a worktree here.
    pub const UNAVAILABLE: &str = "Worktrees are not available on Windows yet.";

    fn unavailable<T>() -> Result<T, String> {
        Err(UNAVAILABLE.into())
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct RepositoryLocation {
        pub common_dir: PathBuf,
        pub root: PathBuf,
        pub subfolder: PathBuf,
        pub main: Option<PathBuf>,
    }

    impl RepositoryLocation {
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

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct LinkedWorktree {
        pub path: PathBuf,
        pub branch: Option<String>,
        pub head: String,
        pub locked: bool,
        pub missing: bool,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct WorktreeListing {
        pub repository: RepositoryLocation,
        pub worktrees: Vec<LinkedWorktree>,
        pub checkout_branch: Option<String>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct NewWorktree {
        pub branch: String,
        pub folder: PathBuf,
        pub base_commit: String,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct WorktreeDirt {
        pub changed: u32,
        pub untracked: u32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Removal {
        Removed,
        Pruned,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Discard {
        Cleaned,
        Left(String),
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CreateFailure {
        pub message: String,
        pub branch_created: bool,
        pub git_running: bool,
    }

    pub fn worktree_branch_name(token: &str, prefix_is_branch: bool) -> String {
        let separator = if prefix_is_branch { '-' } else { '/' };
        format!("{WORKTREE_BRANCH_PREFIX}{separator}{token}")
    }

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

    pub fn list_worktrees(_workspace: &Path) -> Result<WorktreeListing, String> {
        unavailable()
    }

    pub fn locate(_workspace: &Path) -> Result<RepositoryLocation, String> {
        unavailable()
    }

    pub fn confirm_common_dir(_common_dir: &Path) -> Result<PathBuf, String> {
        unavailable()
    }

    pub fn registered_worktree(
        _common_dir: &Path,
        _path: &Path,
    ) -> Result<Option<LinkedWorktree>, String> {
        unavailable()
    }

    pub fn resolve_base(_repository: &RepositoryLocation, _base: &str) -> Result<String, String> {
        unavailable()
    }

    pub fn worktree_branch_names(_common_dir: &Path) -> Result<HashSet<String>, String> {
        unavailable()
    }

    pub fn create_worktree(
        _repository: &RepositoryLocation,
        _plan: &NewWorktree,
        _stop: &AtomicBool,
    ) -> Result<(), CreateFailure> {
        Err(CreateFailure {
            message: UNAVAILABLE.into(),
            branch_created: false,
            git_running: false,
        })
    }

    /// Nothing was created here, so nothing is removed; say so rather than
    /// report a cleanup that did not run.
    pub fn discard_created_worktree(
        _common_dir: &Path,
        plan: &NewWorktree,
        _branch_created: bool,
    ) -> Discard {
        left(plan)
    }

    pub fn discard_leftover_worktree(_common_dir: &Path, plan: &NewWorktree) -> Discard {
        left(plan)
    }

    fn left(plan: &NewWorktree) -> Discard {
        Discard::Left(format!(
            "{} was left as it is: worktrees are not available on Windows yet.",
            plan.folder.display()
        ))
    }

    pub fn verify_worktree(_common_dir: &Path, _path: &Path) -> Result<LinkedWorktree, String> {
        unavailable()
    }

    pub fn verify_listed(
        _listing: &WorktreeListing,
        _path: &Path,
    ) -> Result<LinkedWorktree, String> {
        unavailable()
    }

    pub fn worktree_dirt(_path: &Path) -> Result<WorktreeDirt, String> {
        unavailable()
    }

    pub fn remove_worktree(_common_dir: &Path, _path: &Path) -> Result<Removal, String> {
        unavailable()
    }
}
