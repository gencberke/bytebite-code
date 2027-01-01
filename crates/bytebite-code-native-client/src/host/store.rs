//! The application lock covers diagnostics, Remote and startup as well as
//! history. Keep the file in place across exits so contenders lock one inode.
use bytebite_code_contracts::path_spelling::canonical;
#[cfg(any(unix, test, not(feature = "acceptance")))]
use std::fs;
use std::{
    fs::File,
    path::{Path, PathBuf},
};

#[cfg(not(feature = "acceptance"))]
pub(super) const NAME: &str = "dev.bytebite.code.native";
#[cfg(feature = "acceptance")]
pub(super) const NAME: &str = "store";

#[cfg(not(feature = "acceptance"))]
pub(super) fn application() -> Result<PathBuf, String> {
    let root = dirs::data_local_dir()
        .filter(|path| path.is_absolute())
        .ok_or("Cannot locate the current user's application data directory.")?;
    fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    Ok(root.join(NAME))
}

pub(super) struct Ownership {
    _lock: File,
    _directory: File,
}

#[cfg(any(test, feature = "acceptance", feature = "transfer"))]
pub(super) fn acquire(path: &Path) -> Result<(PathBuf, Ownership), String> {
    let (directory, owner) = claim(path)?;
    Ok((directory, owner.ok_or("The store is already in use.")?))
}

// Only contention on a validated store is an invitation to activate its
// owner. A bad path, a missing marker or an access error must stay an error.
pub(super) fn claim(path: &Path) -> Result<(PathBuf, Option<Ownership>), String> {
    if !path.is_absolute() || path.file_name() != Some(NAME.as_ref()) {
        return Err(format!(
            "Expected an absolute path to a dedicated {NAME} directory."
        ));
    }
    // Allow a relocated application root, never a redirected store itself.
    let parent = path.parent().ok_or("Missing application data parent.")?;
    let directory = canonical(parent)
        .map_err(|error| error.to_string())?
        .join(NAME);
    let pin = private_directory(&directory)?;
    let lock = lock(&directory)
        .map_err(|error| format!("Cannot open {} exclusively. {error}", directory.display()))?;
    Ok((
        directory,
        lock.map(|file| Ownership {
            _lock: file,
            _directory: pin,
        }),
    ))
}

fn lock(directory: &Path) -> std::io::Result<Option<File>> {
    #[cfg(feature = "acceptance")]
    let file = directory.join(".bytebite-native-acceptance.lock");
    #[cfg(not(feature = "acceptance"))]
    let file = directory.join(".bytebite-native.lock");

    // Never adopt an existing unrelated store, even if it has a suitable name.
    // The lock file also identifies a store created by this build channel.
    let empty = directory.read_dir()?.next().transpose()?.is_none();
    if !empty && !file.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return Err(std::io::Error::other(
            "Use an empty folder or an existing native application store.",
        ));
    }
    let mut options = File::options();
    options.read(true).write(true).create_new(empty);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let lock = match options.open(&file) {
        // Another first launch may have created the marker since read_dir.
        // Join that exact lock, but never create a replacement on a retry.
        Err(error)
            if empty
                && error.kind() == std::io::ErrorKind::AlreadyExists
                && file.symlink_metadata().is_ok_and(|meta| meta.is_file()) =>
        {
            options.create_new(false).open(file)?
        }
        other => other?,
    };
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(windows)]
pub(super) use bytebite_code_runtime::private_directory;

#[cfg(unix)]
pub(super) fn private_directory(path: &Path) -> Result<File, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

    let created = match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(error) => return Err(error.to_string()),
    };
    let directory = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)
        .map_err(|error| error.to_string())?;
    // SAFETY: geteuid has no arguments or preconditions.
    let owner = unsafe { libc::geteuid() };
    let metadata = || directory.metadata().map_err(|error| error.to_string());
    let mut info = metadata()?;
    // A setgid parent can propagate its group-inheritance bit even when
    // mkdir requests 0700. Only clear that bit on the new, pinned directory.
    if created && info.uid() == owner && info.mode() & 0o7777 == 0o2700 {
        use std::os::unix::fs::PermissionsExt;
        directory
            .set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        info = metadata()?;
    }
    if info.uid() != owner || info.mode() & 0o7777 != 0o700 {
        return Err(format!(
            "{} must be owned by the current user and have mode 0700.",
            path.display()
        ));
    }
    Ok(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_profile_drops_inherited_setgid_without_changing_an_existing_directory() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o2700)).unwrap();
        let store = root.join(NAME);
        let (path, first) = acquire(&store).unwrap();
        drop(first);
        assert_eq!(
            path.metadata().unwrap().permissions().mode() & 0o7777,
            0o700
        );
        fs::set_permissions(&store, fs::Permissions::from_mode(0o2700)).unwrap();
        assert!(acquire(&store).is_err());
        assert_eq!(
            path.metadata().unwrap().permissions().mode() & 0o7777,
            0o2700
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_one_owner_can_open_the_store_until_release() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        let store = root.join(NAME);
        let (path, first) = acquire(&store).unwrap();
        fs::write(path.join("history.sqlite3"), b"preserved").unwrap();
        assert!(acquire(&store).is_err());
        drop(first);
        let (path, second) = acquire(&store).unwrap();
        assert_eq!(
            fs::read(path.join("history.sqlite3")).unwrap(),
            b"preserved"
        );
        drop(second);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn installed_development_and_unrelated_stores_are_never_adopted() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        for name in ["dev.bytebite.code", "dev.bytebite.code.dev"] {
            assert!(acquire(&root.join(name)).is_err());
            assert!(!root.join(name).exists());
        }
        assert!(acquire(Path::new(NAME)).is_err());
        let store = root.join(NAME);
        drop(private_directory(&store).unwrap());
        fs::write(store.join("history.sqlite3"), b"unrelated").unwrap();
        assert!(acquire(&store).is_err());
        assert_eq!(fs::read_dir(&store).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_redirected_or_public_store_is_refused_without_changing_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let target = root.join("other");
        fs::create_dir_all(&target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
        let store = root.join(NAME);
        symlink(&target, &store).unwrap();
        assert!(acquire(&store).is_err());
        fs::remove_file(&store).unwrap();
        fs::rename(target, &store).unwrap();
        fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(acquire(&store).is_err());
        assert_eq!(
            store.metadata().unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(fs::read_dir(&store).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }
}
