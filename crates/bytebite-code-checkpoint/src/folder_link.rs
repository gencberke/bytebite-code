//! A link that lets one folder appear in another place. Windows uses a junction,
//! which needs no special permission. Removing a link never touches its target.
use std::{io, path::Path};

/// Create `link` naming the folder `target`. An existing entry is never replaced.
pub fn create(link: &Path, target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    return crate::folder_junction::create(link, target);
}

pub fn remove(link: &Path) -> io::Result<()> {
    if !std::fs::symlink_metadata(link)?.file_type().is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(unix)]
    return std::fs::remove_file(link);
    #[cfg(windows)]
    return std::fs::remove_dir(link);
}
