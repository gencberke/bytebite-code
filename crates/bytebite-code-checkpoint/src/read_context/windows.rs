//! The private Git directory on Windows, where a symbolic link needs a
//! privilege: a folder of the repository's metadata is linked by a junction,
//! and `packed-refs` is copied, bounded and read without following a link.
//!
//! A junction outlives a crash in the temporary folder and names the live
//! repository, so a cleaner that descends it would delete the repository's
//! refs. The private directories live in one folder of the app's own in the
//! system temporary folder, a plain folder and never a link, held while a
//! read uses it. Once per process, directories a crashed run left there are
//! swept, links first; nothing else in the temporary folder is looked at.
use crate::pinned_folder::{self, EntryKind, OpenError, PinnedFolder};
use std::{
    ffi::OsStr,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Once,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The app's folder for private Git directories, in the temporary folder.
const PARENT: &str = "bytebite-code-git-reads";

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

/// What a read holds while its private directory is in use: the app's folder
/// and the directory itself, neither of which can then be renamed, deleted
/// or replaced. A sweep skips a directory someone holds.
pub(super) struct Held {
    _directory: File,
    _parent: File,
}

/// A new private directory named with `prefix` in the app's folder, and what
/// holds it until the read ends. Sweeps the folder once per process first.
pub(super) fn private_directory(prefix: &str) -> io::Result<(tempfile::TempDir, Held)> {
    let (parent, held_parent) = private_parent(&std::env::temp_dir())?;
    static SWEPT: Once = Once::new();
    SWEPT.call_once(|| {
        if let Some(cutoff) = SystemTime::now().checked_sub(STALE_AFTER) {
            sweep_stale(&parent, prefix, cutoff);
        }
    });
    let directory = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(&parent)?;
    let held = Held {
        _directory: pinned_folder::open_folder_at(directory.path(), false)?,
        _parent: held_parent,
    };
    Ok((directory, held))
}

/// The app's folder in `temp`, made if missing, and a handle that keeps it
/// in place. Its own name is never followed: a link or file planted there is
/// refused rather than used.
fn private_parent(temp: &Path) -> io::Result<(PathBuf, File)> {
    let parent = temp.join(PARENT);
    match fs::create_dir(&parent) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let held = pinned_folder::open_folder_at(&parent, false)?;
    Ok((parent, held))
}

/// Remove each directory of the app's folder `parent` named with `prefix`,
/// last written before `cutoff` and held by no read: its links first, each
/// removed itself and never entered. The name, kind and age come from the
/// listing, before anything is opened.
fn sweep_stale(parent: &Path, prefix: &str, cutoff: SystemTime) {
    let Ok(folder) = pinned_folder::open_folder_at(parent, false) else {
        return;
    };
    // FILETIME counts 100 ns intervals from 1601, 11 644 473 600 s before 1970.
    let Some(cutoff) = cutoff
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from((since.as_secs() + 11_644_473_600) * 10_000_000).ok())
    else {
        return;
    };
    let stale: Vec<_> = pinned_folder::entries(&folder)
        .flatten()
        .filter(|entry| {
            entry
                .name
                .to_str()
                .is_some_and(|name| name.starts_with(prefix))
                && entry.kind == EntryKind::Directory
                && entry.last_write < cutoff
        })
        .collect();
    for entry in stale {
        let path = parent.join(&entry.name);
        // A read in use holds its directory, so it cannot be opened alone.
        if pinned_folder::open_folder_at(&path, true).is_err() {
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
        let temp = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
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

    /// The app's folder is never a link planted under its name, and a sweep
    /// leaves alone a stale-looking directory that a read still holds.
    #[test]
    fn the_app_folder_is_never_a_link_and_a_held_directory_is_not_swept() {
        let temp = tempfile::tempdir().unwrap();
        let temp = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        let elsewhere = temp.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        folder_junction::create(&temp.join(PARENT), &elsewhere).unwrap();
        assert!(private_parent(&temp).is_err());
        fs::remove_dir(temp.join(PARENT)).unwrap();

        let (parent, _held_parent) = private_parent(&temp).unwrap();
        let repository = temp.join("repository-refs");
        fs::create_dir(&repository).unwrap();
        fs::write(repository.join("main"), "live ref\n").unwrap();
        let [held, left] = ["held", "left"].map(|name| {
            let directory = parent.join(format!("bytebite-code-git-read-{name}"));
            fs::create_dir(&directory).unwrap();
            folder_junction::create(&directory.join("refs"), &repository).unwrap();
            directory
        });
        let pin = pinned_folder::open_folder_at(&held, false).unwrap();
        sweep_stale(
            &parent,
            "bytebite-code-git-read-",
            SystemTime::now() + Duration::from_secs(60),
        );
        assert!(!left.exists());
        assert!(held.join("refs").join("main").exists());
        drop(pin);
        fs::remove_dir(held.join("refs")).unwrap();
        assert_eq!(
            fs::read_to_string(repository.join("main")).unwrap(),
            "live ref\n"
        );
    }

    #[test]
    fn packed_refs_are_copied_within_their_limit_and_refused_above_it() {
        let temp = tempfile::tempdir().unwrap();
        let temp = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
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
