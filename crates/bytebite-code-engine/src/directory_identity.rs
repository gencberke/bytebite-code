//! Whether a saved directory is still the same directory, and what a chosen
//! folder resolves to. These read the disk, which can stall on a slow or
//! unmounted volume: callers run them outside the engine state lock (GEN-157).
use bytebite_code_contracts::path_spelling;
use std::path::{Path, PathBuf};

/// Runs before a read of its folder, standing in for a stalled mount. Keyed by
/// folder, so tests stalling different folders can run side by side.
#[cfg(test)]
#[allow(clippy::type_complexity)]
static FOLDER_READ_HOOKS: std::sync::Mutex<Vec<(PathBuf, std::sync::Arc<dyn Fn() + Send + Sync>)>> =
    std::sync::Mutex::new(Vec::new());

/// Makes every read of `path` run `hook` first.
#[cfg(test)]
pub(super) fn stall_folder(path: &Path, hook: std::sync::Arc<dyn Fn() + Send + Sync>) {
    let mut hooks = FOLDER_READ_HOOKS.lock().unwrap();
    hooks.retain(|(stalled, _)| stalled != path);
    hooks.push((path.to_owned(), hook));
}

#[cfg(test)]
pub(super) fn release_folder(path: &Path) {
    FOLDER_READ_HOOKS
        .lock()
        .unwrap()
        .retain(|(stalled, _)| stalled != path);
}

#[cfg(test)]
fn before_read(path: &Path) {
    let hook = FOLDER_READ_HOOKS
        .lock()
        .unwrap()
        .iter()
        .find(|(stalled, _)| stalled == path)
        .map(|(_, hook)| hook.clone());
    if let Some(hook) = hook {
        hook();
    }
}

/// The saved path still names an existing directory and is its own canonical
/// path (in the app's spelling, `path_spelling`): it was not removed, replaced
/// by a file, or turned into a link.
pub(super) fn directory_unchanged(path: &Path) -> bool {
    #[cfg(test)]
    before_read(path);
    path.is_dir() && path_spelling::canonical(path).is_ok_and(|canonical| canonical == path)
}

/// The canonical path of an existing directory in the app's spelling
/// (`path_spelling`), or `None` when the path names nothing, a file, or
/// something that cannot be read.
pub(super) fn existing_directory(path: &Path) -> Option<PathBuf> {
    #[cfg(test)]
    before_read(path);
    path_spelling::canonical(path)
        .ok()
        .filter(|path| path.is_dir())
}
