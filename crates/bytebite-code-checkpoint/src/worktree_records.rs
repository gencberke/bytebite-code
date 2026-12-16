//! What the worktrees API names, the same on every platform: where a
//! workspace sits in its repository, its linked worktrees, a reserved new
//! worktree and the outcomes of removing one, and how a new one is named.
//! The operations are in `worktrees.rs` on Unix and `unavailable.rs`
//! elsewhere; both export these.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The branch prefix of a new worktree, after T3 Code's temporary `t3/<hex>`.
pub const WORKTREE_BRANCH_PREFIX: &str = "bytebite";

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
