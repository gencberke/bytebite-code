//! Platform seam for checking volume identity and free disk space before
//! rewriting the history store (GEN-388).
use std::path::Path;

#[cfg(unix)]
pub(super) fn same_volume(left: &Path, right: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(left), std::fs::metadata(right)) {
        (Ok(left), Ok(right)) => left.dev() == right.dev(),
        _ => true,
    }
}

/// Folders on different drives are on different volumes. Anything less clear
/// counts as one volume, which asks for more room.
#[cfg(not(unix))]
pub(super) fn same_volume(left: &Path, right: &Path) -> bool {
    use std::path::{Component, Prefix};
    let drive = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(letter.to_ascii_uppercase())
            }
            _ => None,
        },
        _ => None,
    };
    match (drive(left), drive(right)) {
        (Some(left), Some(right)) => left == right,
        _ => true,
    }
}

#[cfg(unix)]
pub(super) fn available_bytes(folder: &Path) -> Option<u64> {
    let volume = rustix::fs::statvfs(folder).ok()?;
    volume.f_bavail.checked_mul(volume.f_frsize)
}

#[cfg(windows)]
pub(super) fn available_bytes(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    // SAFETY: the path is NUL-terminated and `available` outlives the call.
    let read = unsafe {
        GetDiskFreeSpaceExW(
            folder.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (read != 0).then_some(available)
}

#[cfg(not(any(unix, windows)))]
pub(super) fn available_bytes(_folder: &Path) -> Option<u64> {
    None
}
