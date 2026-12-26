//! Own the socket for the lifetime of this process. A directory lock serializes
//! recovery after SIGKILL, including when two service instances start together.
use super::*;
use std::{
    io::ErrorKind,
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
use tokio::net::{UnixListener, UnixStream};

pub(super) struct Guard {
    _lock: File,
    path: PathBuf,
    inode: u64,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.file_type().is_socket() && m.ino() == self.inode)
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub(super) async fn bind(path: &Path, root: &Path) -> anyhow::Result<(UnixListener, Guard)> {
    #[cfg(target_os = "linux")]
    {
        let status = fs::read_to_string("/proc/self/status")?;
        let mask = status
            .lines()
            .find_map(|s| s.strip_prefix("Umask:"))
            .map(str::trim);
        anyhow::ensure!(mask == Some("0077"), "Unix socket requires umask 077");
    }
    bind_private(path, root).await
}

async fn bind_private(path: &Path, root: &Path) -> anyhow::Result<(UnixListener, Guard)> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing socket directory"))?;
    anyhow::ensure!(
        path.is_absolute() && parent.canonicalize()? == parent && !parent.starts_with(root),
        "expected private absolute runtime path outside web root"
    );
    let lock = File::open(parent)?;
    let uid = rustix::process::geteuid().as_raw();
    let meta = lock.metadata()?;
    anyhow::ensure!(
        meta.is_dir() && meta.uid() == uid && meta.mode() & 0o7777 == 0o700,
        "socket directory must be service-owned mode 0700"
    );
    lock.try_lock()?;
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            anyhow::ensure!(
                meta.file_type().is_socket()
                    && meta.uid() == uid
                    && matches!(meta.mode() & 0o7777, 0o600 | 0o700),
                "refusing to replace untrusted socket path"
            );
            let result =
                tokio::time::timeout(Duration::from_secs(1), UnixStream::connect(path)).await?;
            anyhow::ensure!(
                matches!(result,Err(ref err) if err.kind()==ErrorKind::ConnectionRefused),
                "socket is active or inaccessible"
            );
            anyhow::ensure!(
                fs::symlink_metadata(path)?.ino() == meta.ino(),
                "socket changed"
            );
            fs::remove_file(path)?;
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let listener = UnixListener::bind(path)?;
    let meta = fs::symlink_metadata(path)?;
    anyhow::ensure!(
        meta.file_type().is_socket() && meta.uid() == uid,
        "socket ownership mismatch"
    );
    let guard = Guard {
        _lock: lock,
        path: path.into(),
        inode: meta.ino(),
    };
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok((listener, guard))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn socket_recovery_never_replaces_live_or_untrusted_paths() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().canonicalize().unwrap();
        let root = parent.join("web");
        let path = parent.join("service.sock");
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(bind_private(&path, &root).await.is_err());
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&path, "keep").unwrap();
        assert!(bind_private(&path, &root).await.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep");
        fs::remove_file(&path).unwrap();
        let live = UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(bind_private(&path, &root).await.is_err());
        drop(live);
        let (listener, guard) = bind_private(&path, &root).await.unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert!(bind_private(&path, &root).await.is_err());
        drop(listener);
        drop(guard);
        assert!(!path.exists());
    }
}
