//! Provisional Git snapshot mechanics. This crate is not connected to Turns.
// On Windows pinned workspace access (docs/plans/windows-phase.md, seam 8)
// serves the Files browser and workspace Changes so far; the other capabilities answer
// `Unsupported` or `Unavailable` and the Unix helpers behind them go unused.
#![cfg_attr(not(unix), allow(dead_code, unused_imports, unused_variables))]
mod branches;
mod capture;
mod checkout;
#[cfg(windows)]
mod folder_junction;
mod git_process;
mod git_read;
#[cfg(unix)]
mod object_store;
#[cfg(unix)]
mod path_spelling;
#[cfg(windows)]
mod pinned_folder;
mod read_context;
#[cfg(unix)]
mod repository_identity;
mod tree_git_directories;
#[cfg(unix)]
mod turn_budget;
#[cfg(unix)]
mod turn_capture;
#[cfg(unix)]
mod turn_checkpoint;
#[cfg(unix)]
pub use turn_budget::TurnCheckpointBudget;
#[cfg(unix)]
pub use turn_checkpoint::{
    TurnChangesKind, TurnChangesSummary, TurnCheckpoint, TurnCheckpointStore,
    compare_turn_checkpoints, compare_turn_checkpoints_with_budget,
};
#[cfg(not(unix))]
mod unavailable;
#[cfg(not(unix))]
pub use unavailable::{
    TurnChangesKind, TurnChangesSummary, TurnCheckpoint, TurnCheckpointBudget, TurnCheckpointStore,
    compare_turn_checkpoints, compare_turn_checkpoints_with_budget, worktrees,
};
mod working_changes;
mod working_file;
mod workspace;
mod workspace_scan;
pub mod workspace_tree;
#[cfg(unix)]
pub mod worktrees;
pub use branches::{
    BranchCheckout, CHECKOUT_LIMIT, CheckoutRun, PreparedSwitch, RunningCheckout, STOP_GRACE,
    SwitchPreparation, create_branch, list_local_branches, switch_branch,
};
pub use checkout::read_workspace_checkout;
pub use working_changes::WorkspaceGitMarks;
pub use working_changes::{
    read_saved_session_workspace_change_counts, read_saved_session_workspace_changes,
    read_workspace_changes,
};

#[cfg(unix)]
use std::sync::Arc;
use std::{
    fmt, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, CheckpointError>;

#[derive(Debug)]
pub enum CheckpointError {
    Io {
        operation: String,
        source: io::Error,
    },
    Git {
        operation: String,
        status: Option<i32>,
        stderr: String,
    },
    Unsupported(String),
    Invalid(String),
    Incomplete(String),
    WorkspaceChanged(String),
}

impl fmt::Display for CheckpointError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation, source } => write!(formatter, "{operation}: {source}"),
            Self::Git {
                operation,
                status,
                stderr,
            } => {
                write!(formatter, "git {operation} failed ({status:?}): {stderr}")
            }
            Self::Unsupported(message)
            | Self::Invalid(message)
            | Self::Incomplete(message)
            | Self::WorkspaceChanged(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CheckpointError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Explicitly chosen by the caller; E4 does not choose the product policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoredFiles {
    RespectGitExcludes,
    Include,
}

#[derive(Clone, Debug)]
pub struct GitRepository {
    workspace: PathBuf,
    root: PathBuf,
    #[cfg(unix)]
    identity: Arc<repository_identity::RepositoryIdentity>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    root: PathBuf,
    reference: String,
    tree: String,
    #[cfg(unix)]
    binding: repository_identity::Binding,
}

impl Checkpoint {
    pub fn reference(&self) -> &str {
        &self.reference
    }

    pub fn tree(&self) -> &str {
        &self.tree
    }
}

impl GitRepository {
    /// Recognizes a repository without initializing one or changing its worktree.
    /// Discovery permits a nested workspace, but capture refuses to widen it.
    pub fn discover(workspace: &Path) -> Result<Option<Self>> {
        #[cfg(unix)]
        {
            Ok(
                repository_identity::RepositoryIdentity::discover(workspace)?.map(|identity| {
                    Self {
                        workspace: identity.workspace.clone(),
                        root: identity.root.clone(),
                        identity: Arc::new(identity),
                    }
                }),
            )
        }
        #[cfg(not(unix))]
        {
            let _ = workspace;
            Err(CheckpointError::Unsupported(
                "Checkpoint capture requires Unix file-descriptor APIs".into(),
            ))
        }
    }

    /// Bounded discovery for a worker preparing a Turn capture.
    #[cfg(unix)]
    pub fn discover_for_turn(
        workspace: &Path,
        budget: &TurnCheckpointBudget,
    ) -> Result<Option<Self>> {
        turn_budget::run(budget, || Self::discover(workspace))
    }

    /// The canonical Git worktree root, shared by aliases of the same worktree.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    fn ensure_root_scope(&self) -> Result<()> {
        if self.workspace != self.root {
            return Err(CheckpointError::Unsupported(format!(
                "Checkpoint operations for a nested workspace are not defined: workspace {}, Git root {}",
                self.workspace.display(),
                self.root.display()
            )));
        }
        #[cfg(unix)]
        self.identity.verify()?;
        Ok(())
    }

    /// A baseline is simply a checkpoint captured before the compared work.
    pub fn capture(&self, ignored: IgnoredFiles) -> Result<Checkpoint> {
        capture::capture(self, ignored)
    }

    /// Restore a checkpoint handle from its persisted hidden ref, not from a branch.
    pub fn load(&self, reference: &str) -> Result<Checkpoint> {
        self.ensure_root_scope()?;
        let id = reference
            .strip_prefix("refs/bytebite-code/checkpoints/")
            .and_then(|suffix| Uuid::parse_str(suffix).ok())
            .ok_or_else(|| CheckpointError::Invalid("Invalid checkpoint reference".into()))?;
        if reference != format!("refs/bytebite-code/checkpoints/{id}") {
            return Err(CheckpointError::Invalid(
                "Invalid checkpoint reference".into(),
            ));
        }
        #[cfg(unix)]
        object_store::check_reference_access(self, reference)?;
        let expression = format!("{reference}^{{tree}}");
        let tree = git_process::object_id(&git_process::checked(
            self,
            git_process::Location::Database,
            None,
            &["rev-parse", "--verify", &expression],
        )?)?;
        #[cfg(unix)]
        object_store::check_reference_access(self, reference)?;
        Ok(Checkpoint {
            root: self.root.clone(),
            reference: reference.into(),
            tree,
            #[cfg(unix)]
            binding: self.identity.binding.clone(),
        })
    }

    /// Returns the byte-preserving Git patch, including Git binary patches.
    pub fn diff(&self, before: &Checkpoint, after: &Checkpoint) -> Result<Vec<u8>> {
        self.ensure_root_scope()?;
        if before.root != self.root || after.root != self.root {
            return Err(CheckpointError::Invalid(
                "Checkpoints belong to a different Git workspace".into(),
            ));
        }
        #[cfg(unix)]
        if before.binding != self.identity.binding || after.binding != self.identity.binding {
            return Err(CheckpointError::Invalid(
                "Checkpoints belong to a different repository identity".into(),
            ));
        }
        git_process::checked(
            self,
            git_process::Location::Database,
            None,
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--no-renames",
                "--binary",
                "--full-index",
                &before.tree,
                &after.tree,
                "--",
            ],
        )
    }
}
