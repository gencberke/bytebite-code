//! Whether a saved directory is still the same directory.
use std::path::Path;

/// The saved path still names an existing directory and is its own canonical
/// path: it was not removed, replaced by a file, or turned into a link.
pub(super) fn directory_unchanged(path: &Path) -> bool {
    path.is_dir() && std::fs::canonicalize(path).is_ok_and(|canonical| canonical == path)
}
