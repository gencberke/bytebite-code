//! The private Git directory on Windows, where a symbolic link needs a
//! privilege: a folder of the repository's metadata is linked by a junction,
//! and `packed-refs` is copied, bounded and read without following a link.
//!
//! A junction outlives a crash in the temporary folder and names the live
//! repository, so a cleaner that descends it would delete the repository's
//! refs. Folders a crashed run left are swept once per process, links first.
use crate::pinned_folder::{self, EntryKind, OpenError, PinnedFolder};
use std::{
    ffi::OsStr,
    fs, io,
    path::Path,
    sync::Once,
    time::{Duration, SystemTime},
};

/// The largest `packed-refs` the preview copies.
pub(super) const PACKED_REFS_BYTES: usize = 64 * 1024 * 1024;
pub(super) const PACKED_REFS: &str =
    "This repository's packed refs exceed the read-only preview's limit.";
/// Far beyond the longest read (15 seconds), so a running read is never swept.
const STALE_AFTER: Duration = Duration::from_secs(10 * 60);

/// Link `name` of the common directory into the private directory as
/// `private`. `Ok(false)` when it is a file larger than `limit` bytes.
pub(super) fn link(
    common_dir: &Path,
    name: &str,
    private: &Path,
    limit: usize,
) -> io::Result<bool> {
    let original = common_dir.join(name);
    let Ok(metadata) = original.symlink_metadata() else {
        return Ok(true);
    };
    if !metadata.is_file() {
        crate::folder_junction::create(private, &original)?;
        return Ok(true);
    }
    let folder = PinnedFolder::open(common_dir)?;
    let bytes = match pinned_folder::read_file(folder.handle(), OsStr::new(name), limit) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(false),
        // Gone since it was seen: Git reads no packed refs either.
        Err(OpenError::Missing) => return Ok(true),
        Err(OpenError::Io(error)) => return Err(error),
        Err(error) => return Err(io::Error::other(format!("{error:?}"))),
    };
    fs::write(private, bytes)?;
    Ok(true)
}

/// Sweep, once per process, the private folders a crashed run left.
pub(super) fn sweep_once(prefix: &str) {
    static SWEPT: Once = Once::new();
    SWEPT.call_once(|| {
        if let Some(cutoff) = SystemTime::now().checked_sub(STALE_AFTER) {
            sweep_stale(&std::env::temp_dir(), prefix, cutoff);
        }
    });
}

/// Remove each folder of `temp` named with `prefix` and last written before
/// `cutoff`: its links first, each removed itself and never entered.
pub(super) fn sweep_stale(temp: &Path, prefix: &str, cutoff: SystemTime) {
    let Ok(entries) = fs::read_dir(temp) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(prefix));
        let stale = pinned_folder::status(&path)
            .is_ok_and(|(kind, _)| kind == EntryKind::Directory)
            && entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|written| written < cutoff);
        if !ours || !stale {
            continue;
        }
        let mut linked = false;
        for inner in fs::read_dir(&path).into_iter().flatten().flatten() {
            if pinned_folder::status(&inner.path()).is_ok_and(|(kind, _)| kind == EntryKind::Link) {
                linked |= fs::remove_dir(inner.path()).is_err();
            }
        }
        // A link that stayed could be descended; leave the folder whole.
        if !linked {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder_junction;

    #[test]
    fn a_crashed_runs_folder_is_swept_and_its_junction_target_survives() {
        let temp = tempfile::tempdir().unwrap();
        let temp = sphyrna_contracts::path_spelling::canonical(temp.path()).unwrap();
        let repository = temp.join("repository-refs");
        fs::create_dir(&repository).unwrap();
        fs::write(repository.join("main"), "live ref\n").unwrap();
        let stale = temp.join("bytebite-code-git-read-stale");
        fs::create_dir(&stale).unwrap();
        fs::write(stale.join("config"), "[core]\n").unwrap();
        folder_junction::create(&stale.join("refs"), &repository).unwrap();
        let other = temp.join("another-programs-folder");
        fs::create_dir(&other).unwrap();

        // A folder written after the cutoff may belong to a running read.
        sweep_stale(&temp, "bytebite-code-git-read-", SystemTime::UNIX_EPOCH);
        assert!(stale.join("refs").join("main").exists());

        sweep_stale(
            &temp,
            "bytebite-code-git-read-",
            SystemTime::now() + Duration::from_secs(60),
        );
        assert!(!stale.exists());
        assert!(other.exists());
        assert_eq!(
            fs::read_to_string(repository.join("main")).unwrap(),
            "live ref\n"
        );
    }

    #[test]
    fn packed_refs_are_copied_within_their_limit_and_refused_above_it() {
        let temp = tempfile::tempdir().unwrap();
        let temp = sphyrna_contracts::path_spelling::canonical(temp.path()).unwrap();
        let common = temp.join("common");
        fs::create_dir(&common).unwrap();
        fs::write(common.join("packed-refs"), "0123456789").unwrap();
        let private = temp.join("private-packed-refs");
        assert!(!link(&common, "packed-refs", &private, 9).unwrap());
        assert!(!private.exists());
        assert!(link(&common, "packed-refs", &private, 10).unwrap());
        assert_eq!(fs::read(&private).unwrap(), b"0123456789");
        // A name the repository lacks is skipped, as Git would find none.
        assert!(link(&common, "reftable", &temp.join("private-reftable"), 10).unwrap());
    }
}
