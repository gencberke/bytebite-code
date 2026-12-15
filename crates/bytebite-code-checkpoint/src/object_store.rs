//! Publish staged loose objects and a unique loose ref without following symlinks.
use crate::{CheckpointError, GitRepository, Result, git_process};
use rustix::fs::{AtFlags, Mode, OFlags, linkat, mkdirat, openat, unlinkat};
use std::{
    ffi::CString,
    fs::{self, File},
    io::{self, Write},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::Path,
};
use uuid::Uuid;

fn error(operation: &str, source: impl Into<io::Error>) -> CheckpointError {
    CheckpointError::Io {
        operation: operation.into(),
        source: source.into(),
    }
}

pub(crate) fn check_repository_permissions(repository: &GitRepository) -> Result<()> {
    let output = git_process::output(
        repository,
        git_process::Location::Worktree,
        None,
        &["config", "--null", "--get", "core.sharedRepository"],
    )?;
    match output.status.code() {
        Some(1) if output.stdout.is_empty() => Ok(()),
        Some(0) => {
            let value = output
                .stdout
                .strip_suffix(&[0])
                .ok_or_else(|| CheckpointError::Invalid("Invalid Git shared setting".into()))?;
            if [b"false".as_slice(), b"no", b"off", b"0", b"umask"]
                .iter()
                .any(|allowed| value.eq_ignore_ascii_case(allowed))
            {
                Ok(())
            } else {
                Err(CheckpointError::Unsupported(
                    "Checkpoint publication does not support shared Git repository permissions"
                        .into(),
                ))
            }
        }
        _ => git_process::check("config core.sharedRepository".into(), output).map(|_| ()),
    }
}

fn verify_child(parent: &File, child: &File, name: &str) -> Result<()> {
    let name = CString::new(name)
        .map_err(|_| CheckpointError::Invalid("Invalid Git directory name".into()))?;
    // SAFETY: both directory descriptors and the C string stay live; the
    // lookup does not follow a substituted symlink.
    let mut current: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::fstatat(
            parent.as_raw_fd(),
            name.as_ptr(),
            &mut current,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(CheckpointError::WorkspaceChanged(
            "Git storage directory changed".into(),
        ));
    }
    let original = child
        .metadata()
        .map_err(|source| error("inspect Git storage directory", source))?;
    if current.st_mode & libc::S_IFMT != libc::S_IFDIR
        || original.dev() as i128 != current.st_dev as i128
        || original.ino() != current.st_ino
    {
        return Err(CheckpointError::WorkspaceChanged(
            "Git storage directory changed".into(),
        ));
    }
    Ok(())
}

fn child_directory(parent: &File, name: &str, operation: &str) -> Result<File> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    match openat(parent, name, flags, Mode::empty()) {
        Ok(fd) => Ok(File::from(fd)),
        Err(rustix::io::Errno::NOENT) => {
            match mkdirat(parent, name, Mode::from_bits_truncate(0o777)) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(source) => return Err(error(operation, source)),
            }
            openat(parent, name, flags, Mode::empty())
                .map(File::from)
                .map_err(|source| error(operation, source))
        }
        Err(source) => Err(error(operation, source)),
    }
}

fn existing_directory(parent: &File, name: &str) -> Result<Option<File>> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    match openat(parent, name, flags, Mode::empty()) {
        Ok(fd) => Ok(Some(File::from(fd))),
        Err(rustix::io::Errno::NOENT) => Ok(None),
        Err(source) => Err(error("open checkpoint ref namespace", source)),
    }
}

pub(crate) fn check_reference_access(repository: &GitRepository, reference: &str) -> Result<()> {
    repository.identity.verify()?;
    existing_regular(
        &repository.identity.common_fd,
        "packed-refs",
        "inspect packed Git refs",
    )?;
    let name = reference
        .strip_prefix("refs/bytebite-code/checkpoints/")
        .ok_or_else(|| CheckpointError::Invalid("Invalid checkpoint reference".into()))?;
    if let Some(namespace) = existing_directory(&repository.identity.refs_fd, "bytebite-code")? {
        verify_child(&repository.identity.refs_fd, &namespace, "bytebite-code")?;
        if let Some(checkpoints) = existing_directory(&namespace, "checkpoints")? {
            verify_child(&namespace, &checkpoints, "checkpoints")?;
            existing_regular(&checkpoints, name, "inspect checkpoint ref")?;
        }
    }
    repository.identity.verify()
}

fn existing_regular(parent: &File, name: &str, operation: &str) -> Result<bool> {
    match openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => {
            let file = File::from(fd);
            let metadata = file.metadata().map_err(|source| error(operation, source))?;
            if !metadata.is_file() {
                return Err(CheckpointError::Unsupported(format!(
                    "{operation}: destination is not a regular file"
                )));
            }
            Ok(true)
        }
        Err(rustix::io::Errno::NOENT) => Ok(false),
        Err(source) => Err(error(operation, source)),
    }
}

fn write_object(objects: &File, prefix: &str, name: &str, staged: &Path) -> Result<()> {
    let bucket = child_directory(objects, prefix, "open Git object bucket")?;
    verify_child(objects, &bucket, prefix)?;
    if existing_regular(&bucket, name, "inspect Git object")? {
        return Ok(());
    }
    let temporary = format!(".bytebite-code-{}.lock", Uuid::new_v4());
    let fd = openat(
        &bucket,
        temporary.as_str(),
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_bits_truncate(0o444),
    )
    .map_err(|source| error("create Git object", source))?;
    let mut target = File::from(fd);
    let result = (|| {
        let mut source =
            File::open(staged).map_err(|source| error("open staged Git object", source))?;
        io::copy(&mut source, &mut target).map_err(|source| error("write Git object", source))?;
        target
            .sync_all()
            .map_err(|source| error("sync Git object", source))?;
        match linkat(&bucket, temporary.as_str(), &bucket, name, AtFlags::empty()) {
            Ok(()) => Ok(()),
            Err(rustix::io::Errno::EXIST)
                if existing_regular(&bucket, name, "inspect Git object")? =>
            {
                Ok(())
            }
            Err(source) => Err(error("publish Git object", source)),
        }
    })();
    let cleanup = unlinkat(&bucket, temporary.as_str(), AtFlags::empty())
        .map_err(|source| error("remove temporary Git object", source));
    result.and(cleanup)?;
    verify_child(objects, &bucket, prefix)
}

fn install_objects(objects: &File, staged: &Path, hash_len: usize) -> Result<()> {
    let directories =
        fs::read_dir(staged).map_err(|source| error("read staged Git objects", source))?;
    for directory in directories {
        let directory = directory.map_err(|source| error("read staged Git objects", source))?;
        let prefix = directory
            .file_name()
            .into_string()
            .map_err(|_| CheckpointError::Invalid("Invalid staged Git object path".into()))?;
        if matches!(prefix.as_str(), "info" | "pack") {
            if !directory
                .file_type()
                .map_err(|source| error("inspect staged Git object", source))?
                .is_dir()
                || fs::read_dir(directory.path())
                    .map_err(|source| error("read staged Git objects", source))?
                    .next()
                    .is_some()
            {
                return Err(CheckpointError::Invalid(
                    "Unexpected staged Git object storage".into(),
                ));
            }
            continue;
        }
        if prefix.len() != 2
            || !prefix.bytes().all(|byte| byte.is_ascii_hexdigit())
            || !directory
                .file_type()
                .map_err(|source| error("inspect staged Git object", source))?
                .is_dir()
        {
            return Err(CheckpointError::Invalid(
                "Invalid staged Git object directory".into(),
            ));
        }
        for object in fs::read_dir(directory.path())
            .map_err(|source| error("read staged Git object bucket", source))?
        {
            let object = object.map_err(|source| error("read staged Git object bucket", source))?;
            let name = object
                .file_name()
                .into_string()
                .map_err(|_| CheckpointError::Invalid("Invalid staged Git object name".into()))?;
            if name.len() != hash_len - 2
                || !name.bytes().all(|byte| byte.is_ascii_hexdigit())
                || !object
                    .file_type()
                    .map_err(|source| error("inspect staged Git object", source))?
                    .is_file()
            {
                return Err(CheckpointError::Invalid("Invalid staged Git object".into()));
            }
            write_object(objects, &prefix, &name, &object.path())?;
        }
    }
    Ok(())
}

pub(crate) fn publish(
    repository: &GitRepository,
    staged: &Path,
    reference: &str,
    tree: &str,
) -> Result<()> {
    repository.identity.verify()?;
    let namespace = child_directory(
        &repository.identity.refs_fd,
        "bytebite-code",
        "open checkpoint ref namespace",
    )?;
    let checkpoints = child_directory(&namespace, "checkpoints", "open checkpoint ref namespace")?;
    let name = reference
        .strip_prefix("refs/bytebite-code/checkpoints/")
        .ok_or_else(|| CheckpointError::Invalid("Invalid checkpoint reference".into()))?;
    let lock = format!("{name}.lock");
    let fd = openat(
        &checkpoints,
        lock.as_str(),
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_bits_truncate(0o666),
    )
    .map_err(|source| error("lock checkpoint ref", source))?;
    let mut lock_file = File::from(fd);
    let mut published = false;
    let result = (|| {
        let present = git_process::output(
            repository,
            git_process::Location::Database,
            None,
            &["show-ref", "--verify", "--quiet", reference],
        )?;
        match present.status.code() {
            Some(0) => {
                return Err(CheckpointError::Invalid(
                    "Checkpoint reference already exists".into(),
                ));
            }
            Some(1) => {}
            _ => {
                git_process::check("show-ref --verify".into(), present)?;
            }
        }
        install_objects(&repository.identity.objects_fd, staged, tree.len())?;
        writeln!(lock_file, "{tree}").map_err(|source| error("write checkpoint ref", source))?;
        lock_file
            .sync_all()
            .map_err(|source| error("sync checkpoint ref", source))?;
        repository.identity.verify()?;
        verify_child(&repository.identity.refs_fd, &namespace, "bytebite-code")?;
        verify_child(&namespace, &checkpoints, "checkpoints")?;
        linkat(
            &checkpoints,
            lock.as_str(),
            &checkpoints,
            name,
            AtFlags::empty(),
        )
        .map_err(|source| error("publish checkpoint ref", source))?;
        published = true;
        let identity = repository
            .identity
            .verify()
            .and_then(|()| verify_child(&repository.identity.refs_fd, &namespace, "bytebite-code"))
            .and_then(|()| verify_child(&namespace, &checkpoints, "checkpoints"));
        if let Err(changed) = identity {
            // The lock excludes normal Git writers. Only remove the ref if it
            // still names the inode created by this capture.
            let own = lock_file
                .metadata()
                .map_err(|source| error("inspect checkpoint ref", source))?;
            let current = openat(
                &checkpoints,
                name,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map(File::from)
            .map_err(|source| error("inspect checkpoint ref", source))?;
            let current = current
                .metadata()
                .map_err(|source| error("inspect checkpoint ref", source))?;
            if own.dev() != current.dev() || own.ino() != current.ino() {
                return Err(CheckpointError::Incomplete(format!(
                    "{changed}; checkpoint reference was replaced before cleanup: {reference}"
                )));
            }
            unlinkat(&checkpoints, name, AtFlags::empty())
                .map_err(|source| error("remove unpublished checkpoint ref", source))?;
            published = false;
            return Err(changed);
        }
        Ok(())
    })();
    let cleanup = unlinkat(&checkpoints, lock.as_str(), AtFlags::empty())
        .map_err(|source| error("unlock checkpoint ref", source));
    match (result, cleanup, published) {
        (Ok(()), Ok(()), _) => Ok(()),
        (Err(failure), Ok(()), false) => Err(failure),
        (Err(failure), Ok(()), true) => Err(CheckpointError::Incomplete(format!(
            "{failure}; checkpoint reference may remain: {reference}"
        ))),
        (Ok(()), Err(cleanup), _) => Err(CheckpointError::Incomplete(format!(
            "Checkpoint reference {reference} was published but lock cleanup failed: {cleanup}"
        ))),
        (Err(failure), Err(cleanup), _) => Err(CheckpointError::Incomplete(format!(
            "{failure}; reference lock cleanup failed: {cleanup}; checkpoint reference may remain: {reference}"
        ))),
    }
}
