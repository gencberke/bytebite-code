//! Descriptor-relative access to a saved workspace. Callers validate the
//! workspace and entry again before publishing the result of a read.
//!
//! The same items on each platform family (platform seam 8, "Pinned
//! workspace access"): `unix.rs` reaches entries through descriptors,
//! `windows.rs` through handles relative to a pinned folder.
#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{OpenWorkspace, OpenWorkspaceEntry, walk_directory};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{OpenWorkspace, OpenWorkspaceEntry, walk_directory};

#[derive(Clone, Copy, Debug)]
pub enum WorkspaceEntryError {
    Unavailable,
    Missing,
    Symlink,
    NotDirectory,
    IsDirectory,
    Special,
    Changed,
    Limit,
    TimedOut,
    Io,
    /// The repository's own metadata, reached by another name (Windows: the
    /// short name `GIT~1` of `.git`).
    Restricted,
}

/// The no-follow metadata of an entry; any write or replacement changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntryRevision([i128; 8]);

/// The folder a workspace path named when it was opened. Equal for the same
/// folder, wherever it was opened from, and different for any other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkspaceIdentity(Identity);

/// Device and inode.
#[cfg(unix)]
type Identity = (u64, u64);
/// Volume serial and 128-bit file id.
#[cfg(windows)]
type Identity = crate::pinned_folder::FileIdentity;
