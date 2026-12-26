//! Keep WebKit, error logs, history and auxiliary files behind the same Linux
//! user boundary. The user can relocate XDG_DATA_HOME via a symlink, but the
//! final application directory itself must never redirect a permission change.
use std::{
    fs::{DirBuilder, OpenOptions, Permissions},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

pub(super) fn application(app: &AppHandle) -> Result<PathBuf, String> {
    let path = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    if path.file_name() != Some(app.config().identifier.as_ref()) {
        return Err("The application data directory must be dedicated to ByteBite Code.".into());
    }
    prepare(path, true)
}

pub(super) fn acceptance(path: PathBuf) -> Result<PathBuf, String> {
    // An acceptance build can point anywhere. Only the native runner's
    // dedicated store may need tightening after the runner seeded history.
    let dedicated = std::env::var_os("BYTEBITE_CODE_CONTROL_DIR")
        .map(PathBuf::from)
        .is_some_and(|peer| {
            peer.file_name().is_some_and(|name| name == "peer")
                && peer.with_file_name("store") == path
        });
    prepare(path, dedicated)
}

fn prepare(path: PathBuf, dedicated: bool) -> Result<PathBuf, String> {
    protect(&path, dedicated).map_err(|error| format!(
        "Cannot use {} as a private data directory. It must be owned by the current user, have mode 0700 and not be a symbolic link. {error}", path.display()
    ))
}

fn protect(path: &Path, dedicated: bool) -> io::Result<PathBuf> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::other("Expected an application directory."));
    };
    if !path.is_absolute() {
        return Err(io::Error::other("Expected an absolute path."));
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)?;
    let path = parent.canonicalize()?.join(name);
    if let Err(error) = DirBuilder::new().mode(0o700).create(&path)
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(&path)?;
    let metadata = dir.metadata()?;
    // SAFETY: geteuid has no arguments or preconditions.
    if metadata.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::other("The directory belongs to another user."));
    }
    if metadata.mode() & 0o7777 != 0o700 {
        if !dedicated {
            return Err(io::Error::other("Use an isolated acceptance directory."));
        }
        dir.set_permissions(Permissions::from_mode(0o700))?;
        if dir.metadata()?.mode() & 0o7777 != 0o700 {
            return Err(io::Error::other(
                "The filesystem did not retain private permissions.",
            ));
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn only_the_dedicated_directory_is_tightened_even_with_a_relocated_xdg_root() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let xdg = root.join("data");
        fs::create_dir_all(&xdg).unwrap();
        fs::set_permissions(&xdg, Permissions::from_mode(0o755)).unwrap();
        let alias = root.join("alias");
        symlink(&xdg, &alias).unwrap();
        let app = alias.join("dev.bytebite.code");
        let mode = |path: &Path| path.metadata().unwrap().mode() & 0o777;
        let actual = protect(&app, true).unwrap();
        assert_eq!(mode(&actual), 0o700);
        fs::set_permissions(&app, Permissions::from_mode(0o755)).unwrap();
        assert!(protect(&app, false).is_err());
        assert_eq!(mode(&app), 0o755);
        protect(&app, true).unwrap();
        assert_eq!(mode(&app), 0o700);
        assert_eq!(mode(&xdg), 0o755);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn final_symlink_is_refused_without_touching_the_target() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let other = root.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::set_permissions(&other, Permissions::from_mode(0o755)).unwrap();
        let app = root.join("store");
        symlink(&other, &app).unwrap();
        assert!(protect(&app, true).is_err());
        assert_eq!(other.metadata().unwrap().mode() & 0o777, 0o755);
        fs::remove_dir_all(root).unwrap();
    }
}
