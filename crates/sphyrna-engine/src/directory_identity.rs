//! Whether a saved directory is still the same directory.
use std::path::Path;

/// Runs before this folder's identity is read, standing in for a stalled mount.
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub(super) static FOLDER_READ_HOOK: std::sync::Mutex<
    Option<(std::path::PathBuf, std::sync::Arc<dyn Fn() + Send + Sync>)>,
> = std::sync::Mutex::new(None);

/// The saved path still names an existing directory and is its own canonical
/// path: it was not removed, replaced by a file, or turned into a link.
pub(super) fn directory_unchanged(path: &Path) -> bool {
    #[cfg(test)]
    {
        let hook = FOLDER_READ_HOOK
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(stalled, _)| stalled == path)
            .map(|(_, hook)| hook.clone());
        if let Some(hook) = hook {
            hook();
        }
    }
    path.is_dir() && std::fs::canonicalize(path).is_ok_and(|canonical| canonical == path)
}
