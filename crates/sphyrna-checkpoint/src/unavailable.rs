//! Session worktrees where this crate cannot run them yet (docs/plans/
//! windows-phase.md, W4): the operations of `worktrees.rs`, each answering
//! that worktrees are unavailable, so callers stay free of platform
//! conditionals. The values they name are the shared `worktree_records`.
pub use crate::worktree_records::*;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// Why a Session cannot work in a worktree here.
pub const UNAVAILABLE: &str = "Worktrees are not available on Windows yet.";

fn unavailable<T>() -> Result<T, String> {
    Err(UNAVAILABLE.into())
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

pub fn verify_listed(_listing: &WorktreeListing, _path: &Path) -> Result<LinkedWorktree, String> {
    unavailable()
}

pub fn worktree_dirt(_path: &Path) -> Result<WorktreeDirt, String> {
    unavailable()
}

pub fn remove_worktree(_common_dir: &Path, _path: &Path) -> Result<Removal, String> {
    unavailable()
}
