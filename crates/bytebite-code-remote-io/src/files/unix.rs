//! Staging never opens a writable workspace pathname. Linux can publish a
//! new file straight from an unnamed inode. Replacement needs a source name
//! for atomic exchange, so use a private sibling on the destination volume.
//!
//! An exchange is atomic, but there is no compare-by-revision rename. An
//! unrelated editor can observe a brief swap on conflict, or continue to
//! write through an already-open descriptor after the last check. Keep the
//! displaced inode until its identity and metadata have been checked.
use super::*;
use rustix::fs::{self, AtFlags, Mode, OFlags};
use std::{
    ffi::OsStr,
    fs::Metadata,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

pub(super) struct Stage {
    pub file: File,
    directory: Option<Private>,
}
const CONTENT: &str = "content";
const ACL_REFUSED: &str = "Cannot safely preserve extended access control lists (ACLs). Save this file locally on the host.";
const ACL_UNKNOWN: &str = "Cannot verify file ACLs on this filesystem. Upload refused.";

#[cfg(target_os = "linux")]
const POSIX_ACCESS: &str = "system.posix_acl_access";

#[cfg(target_os = "linux")]
fn has_acl(file: &File) -> Result<bool> {
    match fs::fgetxattr_query(file, POSIX_ACCESS) {
        Ok(_) => Ok(true),
        Err(rustix::io::Errno::NODATA) => Ok(false),
        Err(_) => Err(ACL_UNKNOWN.into()),
    }
}

#[cfg(target_os = "macos")]
fn has_acl(file: &File) -> Result<bool> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn acl_get_fd(fd: libc::c_int) -> *mut libc::c_void;
        fn acl_free(acl: *mut libc::c_void) -> libc::c_int;
    }
    // SAFETY: this descriptor remains live throughout. Darwin returns an
    // owned extended ACL or null with ENOENT for a missing ACL property.
    let acl = unsafe { acl_get_fd(file.as_raw_fd()) };
    if acl.is_null() {
        return match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::ENOENT) => Ok(false),
            _ => Err(ACL_UNKNOWN.into()),
        };
    }
    // SAFETY: release exactly the allocation returned by acl_get_fd.
    unsafe { acl_free(acl) };
    Ok(true)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn has_acl(_: &File) -> Result<bool> {
    Err(ACL_UNKNOWN.into())
}

fn require_plain(file: &File) -> Result<()> {
    if has_acl(file)? {
        return Err(ACL_REFUSED.into());
    }
    Ok(())
}

const ACCESS: Mode = Mode::RUSR.union(Mode::WUSR);
struct Private {
    base: File,
    name: String,
    directory: File,
    sibling: bool,
}
impl Private {
    fn create(path: &Path, device: u64, sibling: bool) -> Result<Self> {
        let base = open(path)?
            .entry(Path::new(""), true)
            .map_err(|_| UNSAFE)?
            .file;
        if base.metadata().map_err(|_| FAILED)?.dev() != device {
            return Err(FAILED.into());
        }
        let name = format!(".bytebite-{}", Uuid::new_v4());
        fs::mkdirat(&base, name.as_str(), ACCESS | Mode::XUSR).map_err(|_| FAILED)?;
        let directory = File::from(
            fs::openat(
                &base,
                name.as_str(),
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|_| FAILED)?,
        );
        let meta = directory.metadata().map_err(|_| FAILED)?;
        // SAFETY: geteuid takes no arguments and only reads the process credential.
        if meta.uid() != unsafe { libc::geteuid() }
            || meta.mode() & 0o077 != 0
            || meta.dev() != device
        {
            return Err(FAILED.into());
        }
        Ok(Self {
            base,
            name,
            directory,
            sibling,
        })
    }
}
impl Drop for Private {
    fn drop(&mut self) {
        // Never remove a replacement directory, even if it happens to be empty.
        if let (Ok(now), Ok(original)) = (
            fs::statat(&self.base, self.name.as_str(), AtFlags::SYMLINK_NOFOLLOW),
            self.directory.metadata(),
        ) && now.st_dev as i128 == i128::from(original.dev())
            && now.st_ino as i128 == i128::from(original.ino())
        {
            let _ = fs::unlinkat(&self.base, self.name.as_str(), AtFlags::REMOVEDIR);
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(dir) = &self.directory
            && self.same_file(dir)
        {
            let _ = fs::unlinkat(&dir.directory, CONTENT, AtFlags::empty());
        }
    }
}
impl Stage {
    fn same_file(&self, dir: &Private) -> bool {
        let Ok(saved) = self.file.metadata() else {
            return false;
        };
        let Ok(named) = fs::statat(&dir.directory, CONTENT, AtFlags::SYMLINK_NOFOLLOW) else {
            return false;
        };
        named.st_dev as i128 == i128::from(saved.dev())
            && named.st_ino as i128 == i128::from(saved.ino())
    }
    fn private(self, replace: bool) -> Result<Self> {
        // New files inherit an access ACL from a directory's default ACL.
        // Even a zero mask can hide grants that a later chmod would revive.
        // Strip only from our own empty new inode, never from an existing file
        // or a replacement. Darwin ACLs can grant access independently of mode.
        #[cfg(target_os = "linux")]
        if !replace && has_acl(&self.file)? {
            fs::fremovexattr(&self.file, POSIX_ACCESS).map_err(|_| ACL_REFUSED)?;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = replace;
        require_plain(&self.file)?;
        if self.file.metadata().map_err(|_| FAILED)?.mode() & 0o077 != 0 {
            return Err(FAILED.into());
        }
        Ok(self)
    }

    pub fn create(r: &Request, folder: &OpenWorkspace, replace: bool) -> Result<Self> {
        let target = folder.entry(Path::new(""), true).map_err(|_| UNSAFE)?;
        #[cfg(target_os = "linux")]
        if !replace
            && let Ok(file) = fs::openat(
                &target.file,
                ".",
                OFlags::TMPFILE | OFlags::RDWR | OFlags::CLOEXEC,
                ACCESS,
            )
        {
            return Self {
                file: File::from(file),
                directory: None,
            }
            .private(replace);
        }
        let device = target.file.metadata().map_err(|_| FAILED)?.dev();
        let tmp = std::env::temp_dir().canonicalize().ok();
        let directory = r
            .workspace
            .parent()
            .into_iter()
            .chain(tmp.as_deref())
            .filter(|path| !path.starts_with(&r.workspace))
            .find_map(|path| Private::create(path, device, Some(path) == r.workspace.parent()).ok())
            .ok_or(FAILED)?;
        #[cfg(target_os = "macos")]
        require_plain(&directory.directory)?;
        let file = File::from(
            fs::openat(
                &directory.directory,
                CONTENT,
                OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::CREATE | OFlags::EXCL,
                ACCESS,
            )
            .map_err(|_| FAILED)?,
        );
        Self {
            file,
            directory: Some(directory),
        }
        .private(replace)
    }
    pub fn publish(
        mut self,
        folder: &OpenWorkspace,
        path: &Path,
        expected: Option<EntryRevision>,
        admit: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let parent = folder.entry(Path::new(""), true).map_err(|_| UNSAFE)?;
        let name = path.file_name().ok_or(UNSAFE)?;
        folder.verify().map_err(|_| CHANGED)?;
        require_plain(&self.file)?;
        if let Some(dir) = &self.directory {
            if !single_link(&self.file) || !self.same_file(dir) {
                return Err(FAILED.into());
            }
            if let Some(revision) = expected {
                let relative = Path::new(name);
                let old = inspect(folder, relative)?.ok_or(CHANGED)?;
                if old.revision != revision {
                    return Err(CHANGED.into());
                }
                // Group mode bits can represent the ACL mask, not the
                // owning group's actual access. Never copy that mask as mode.
                require_plain(&old.file)?;
                let original = old.file.metadata().map_err(|_| CHANGED)?;
                let staged = self.file.metadata().map_err(|_| FAILED)?;
                // Never reinterpret owner/group rights for another principal,
                // copy privileged mode bits or make a new upload executable.
                if staged.uid() != original.uid()
                    || staged.gid() != original.gid()
                    || original.mode() & 0o400 == 0
                {
                    return Err("Cannot safely preserve destination permissions".into());
                }
                self.file
                    .set_permissions(std::fs::Permissions::from_mode(original.mode() & 0o777))
                    .map_err(|_| FAILED)?;
                let staged = self.file.metadata().map_err(|_| FAILED)?;
                if staged.mode() & 0o7777 != original.mode() & 0o777 {
                    return Err(FAILED.into());
                }
                folder.verify().map_err(|_| CHANGED)?;
                let current = inspect(folder, relative)?.ok_or(CHANGED)?;
                if current.revision != revision {
                    return Err(CHANGED.into());
                }
                admit()?;
                return self.exchange(&parent.file, name, &old.file, &original, &staged);
            } else {
                admit()?;
                fs::linkat(
                    &dir.directory,
                    CONTENT,
                    &parent.file,
                    name,
                    AtFlags::empty(),
                )
                .map_err(|_| FAILED)?;
            }
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        if expected.is_none() {
            use std::os::fd::AsRawFd;
            // Only follow our own live descriptor in procfs. linkat never replaces
            // an existing destination, including a symlink raced into the final name.
            let source = format!("/proc/self/fd/{}", self.file.as_raw_fd());
            admit()?;
            fs::linkat(
                fs::CWD,
                source.as_str(),
                &parent.file,
                name,
                AtFlags::SYMLINK_FOLLOW,
            )
            .map_err(|_| FAILED)?;
            return Ok(());
        }
        Err(FAILED.into())
    }
}

// Rename can change ctime. Hold the pre-swap file open to prevent inode
// reuse, and compare all other revision fields through the original handle.
fn unchanged(parent: &File, name: &OsStr, file: &File, before: &Metadata) -> bool {
    let Ok(now) = file.metadata() else {
        return false;
    };
    let Ok(named) = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) else {
        return false;
    };
    named.st_dev as i128 == i128::from(before.dev())
        && named.st_ino as i128 == i128::from(before.ino())
        && now.nlink() == 1
        && now.len() == before.len()
        && now.mtime() == before.mtime()
        && now.mtime_nsec() == before.mtime_nsec()
        && now.mode() == before.mode()
        && now.uid() == before.uid()
        && now.gid() == before.gid()
}

impl Stage {
    fn exchange(
        &mut self,
        parent: &File,
        name: &OsStr,
        old: &File,
        original: &Metadata,
        staged: &Metadata,
    ) -> Result<()> {
        let dir = self.directory.as_ref().ok_or(FAILED)?;
        let swap = || {
            fs::renameat_with(
                &dir.directory,
                CONTENT,
                parent,
                name,
                fs::RenameFlags::EXCHANGE,
            )
        };
        // Unsupported filesystems fail closed. Never fall back to an
        // unconditional rename over a potentially unrelated destination.
        swap().map_err(|_| "Atomic file exchange failed. Refresh the destination.")?;
        self.finish_exchange(parent, name, old, original, staged)
    }

    fn finish_exchange(
        &mut self,
        parent: &File,
        name: &OsStr,
        old: &File,
        original: &Metadata,
        staged: &Metadata,
    ) -> Result<()> {
        // Disarm normal cleanup until it is known which inode CONTENT names.
        let dir = self.directory.take().ok_or(FAILED)?;
        if unchanged(&dir.directory, OsStr::new(CONTENT), old, original) {
            fs::unlinkat(&dir.directory, CONTENT, AtFlags::empty()).map_err(|_| dir.recovery())?;
            return Ok(());
        }
        // If the editor raced us again, exchanging unconditionally would
        // displace its newest save. Never unlink a second writer's contents.
        if unchanged(parent, name, &self.file, staged)
            && fs::renameat_with(
                &dir.directory,
                CONTENT,
                parent,
                name,
                fs::RenameFlags::EXCHANGE,
            )
            .is_ok()
            && unchanged(&dir.directory, OsStr::new(CONTENT), &self.file, staged)
        {
            self.directory = Some(dir);
            return Err(CHANGED.into());
        }
        Err(dir.recovery())
    }
}
impl Private {
    fn recovery(&self) -> String {
        let where_to_look = if self.sibling {
            "beside the workspace folder"
        } else {
            "in the host’s temporary folder"
        };
        format!(
            "File conflict. Check the destination before retrying. On the host, inspect {}/content {} to recover the preserved version.",
            self.name, where_to_look
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs as disk;

    // Arrange the exact interleavings around the exchange on real files.
    // No timing assumptions or background editing loops.
    fn collision(second_save: bool) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let workspace = base.join("workspace");
        disk::create_dir(&workspace).unwrap();
        let request = Request {
            reservation: Arc::new(()),
            device: "d".into(),
            connection: "c".into(),
            session: "s".into(),
            workspace: workspace.clone(),
            cancelled: AtomicBool::new(false),
        };
        let target = workspace.join("original");
        disk::write(&target, b"original").unwrap();
        let folder = open(&workspace).unwrap();
        let parent = File::open(&workspace).unwrap();
        let name = OsStr::new("original");
        let old = File::open(&target).unwrap();
        let original = old.metadata().unwrap();
        let mut stage = Stage::create(&request, &folder, true).unwrap();
        stage.file.write_all(b"upload").unwrap();
        let staged = stage.file.metadata().unwrap();

        let editor = workspace.join("editor");
        disk::write(&editor, b"editor 1").unwrap();
        disk::rename(&editor, &target).unwrap();
        if second_save {
            let dir = stage.directory.as_ref().unwrap();
            let recovery = base.join(&dir.name).join(CONTENT);
            fs::renameat_with(
                &dir.directory,
                CONTENT,
                &parent,
                name,
                fs::RenameFlags::EXCHANGE,
            )
            .unwrap();
            // Same inode as the upload, but already changed in place.
            disk::write(&target, b"another local edit").unwrap();
            let error = stage
                .finish_exchange(&parent, name, &old, &original, &staged)
                .unwrap_err();
            drop(stage);
            assert_eq!(disk::read(&target).unwrap(), b"another local edit");
            assert_eq!(disk::read(&recovery).unwrap(), b"editor 1");
            assert!(
                error.contains(
                    recovery
                        .parent()
                        .unwrap()
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                )
            );
        } else {
            assert_eq!(
                stage
                    .exchange(&parent, name, &old, &original, &staged)
                    .unwrap_err(),
                CHANGED
            );
            drop(stage);
            assert_eq!(disk::read(&target).unwrap(), b"editor 1");
            assert_eq!(disk::read_dir(&base).unwrap().count(), 1);
        }
        assert_eq!(disk::read_dir(&workspace).unwrap().count(), 1);
    }

    #[test]
    fn local_save_between_revision_check_and_swap_is_restored() {
        collision(false)
    }

    #[test]
    fn further_local_edit_prevents_rollback_and_keeps_displaced_save_private() {
        collision(true)
    }
}
