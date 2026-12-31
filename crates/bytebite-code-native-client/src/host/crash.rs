//! Process-wide panic evidence for the profile owner. Never format the
//! payload or a thread name, both of which can contain user text.
use std::{
    backtrace::Backtrace,
    cell::LazyCell,
    fs::File,
    io::{self, Write},
    panic::{self, Location},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const KEEP: usize = 5;

pub(super) fn install(root: &Path, revision: &'static str) {
    let reports = Reports::open(root);
    // Never fall back to the default hook: it prints the payload.
    panic::set_hook(Box::new(move |info| {
        reports.record(revision, info.location());
    }));
}

/// The profile folder is already verified as private when the hook is
/// installed. Keep it pinned as the second place for a report, so a damaged
/// diagnostics folder cannot silence every later panic.
struct Reports {
    profile: Option<Folder>,
    crashes: Option<Folder>,
}

impl Reports {
    fn open(root: &Path) -> Self {
        let profile = Folder::profile(root).ok();
        let crashes = profile.as_ref().and_then(|root| root.crashes().ok());
        Self { profile, crashes }
    }

    // Files are created exclusively and pruning never removes the caller's
    // own, so threads that panic together need no lock.
    fn record(&self, revision: &str, location: Option<&Location<'_>>) {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let name = format!("panic-{:020}.txt", time.as_nanos());
        let mut header = format!(
            "unix_ms={}\nversion={}\nrevision={revision}\nthread={:?}\n",
            time.as_millis(),
            env!("CARGO_PKG_VERSION"),
            std::thread::current().id()
        );
        if let Some(location) = location {
            header += &format!("location={location}\n");
        }
        let backtrace = LazyCell::new(Backtrace::force_capture as fn() -> Backtrace);
        let write = |folder: &Folder| folder.record(&name, &header, &backtrace).is_ok();
        let written = self.crashes.as_ref().is_some_and(write)
            // It may have been repaired, or removed and replaced, since launch.
            || self
                .profile
                .as_ref()
                .is_some_and(|root| root.crashes().is_ok_and(|folder| write(&folder)))
            || self.profile.as_ref().is_some_and(write);
        if !written {
            let _ = io::stderr().write_all(header.as_bytes());
        }
    }
}

impl Folder {
    fn record(&self, name: &str, header: &str, backtrace: &LazyCell<Backtrace>) -> io::Result<()> {
        let mut file = self.create(name)?;
        // Bound even partial reports after a failed write. A clock change
        // must not cause pruning to discard the file we are about to write.
        if let Ok(mut records) = self.records() {
            records.retain(|old| old != name);
            records.sort_unstable();
            for old in records.iter().rev().skip(KEEP - 1) {
                let _ = self.remove(old);
            }
        }
        file.write_all(header.as_bytes())?;
        writeln!(file, "backtrace:\n{}", **backtrace)?;
        file.sync_all()
    }
}

fn report_name(name: &str) -> bool {
    name.strip_prefix("panic-")
        .and_then(|s| s.strip_suffix(".txt"))
        .is_some_and(|s| s.len() == 20 && s.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(unix)]
struct Folder(File);

#[cfg(unix)]
impl Folder {
    fn profile(root: &Path) -> io::Result<Self> {
        super::store::private_directory(root)
            .map(Self)
            .map_err(io::Error::other)
    }

    fn crashes(&self) -> io::Result<Self> {
        use rustix::fs::{Mode, OFlags, mkdirat, openat};
        use std::os::unix::fs::MetadataExt;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let owner = self.0.metadata()?.uid();
        let open = |parent: &File, name: &str| -> io::Result<File> {
            match mkdirat(parent, name, Mode::RWXU) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(error) => return Err(error.into()),
            }
            let child = File::from(openat(parent, name, flags, Mode::empty())?);
            let meta = child.metadata()?;
            if meta.uid() != owner || meta.mode() & 0o077 != 0 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(child)
        };
        open(&open(&self.0, "diagnostics")?, "crashes").map(Self)
    }

    fn create(&self, name: &str) -> io::Result<File> {
        use rustix::fs::{Mode, OFlags, openat};
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW;
        Ok(openat(&self.0, name, flags, Mode::RUSR | Mode::WUSR)?.into())
    }

    fn records(&self) -> io::Result<Vec<String>> {
        use rustix::fs::{AtFlags, Dir, FileType, statat};
        let mut names = Vec::new();
        for entry in Dir::read_from(&self.0)? {
            let entry = entry?;
            if let Ok(name) = entry.file_name().to_str()
                && report_name(name)
                && let Ok(meta) = statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)
                && FileType::from_raw_mode(meta.st_mode as _) == FileType::RegularFile
            {
                names.push(name.to_owned());
            }
        }
        Ok(names)
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        rustix::fs::unlinkat(&self.0, name, rustix::fs::AtFlags::empty()).map_err(Into::into)
    }
}

#[cfg(windows)]
struct Folder {
    path: std::path::PathBuf,
    _pins: Vec<File>,
}

#[cfg(windows)]
impl Folder {
    fn profile(root: &Path) -> io::Result<Self> {
        let pin = super::store::private_directory(root).map_err(io::Error::other)?;
        Ok(Self {
            path: root.to_owned(),
            _pins: vec![pin],
        })
    }

    fn crashes(&self) -> io::Result<Self> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        // Existing logs inherit the profile ACL. Pin their parent without
        // following junctions and require a private ACL only on our subfolder.
        let parent = self.path.join("diagnostics");
        if let Err(err) = std::fs::create_dir(&parent)
            && err.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(err);
        }
        let diagnostics = File::options()
            .read(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(&parent)?;
        let meta = diagnostics.metadata()?;
        if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let path = parent.join("crashes");
        let crashes = super::store::private_directory(&path).map_err(io::Error::other)?;
        Ok(Self {
            path,
            _pins: vec![diagnostics, crashes],
        })
    }

    fn create(&self, name: &str) -> io::Result<File> {
        File::create_new(self.path.join(name))
    }

    fn records(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&self.path)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Some(name) = entry.file_name().to_str()
                && report_name(name)
            {
                names.push(name.to_owned());
            }
        }
        Ok(names)
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        std::fs::remove_file(self.path.join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, process::Command};

    const ROOT: &str = "BYTEBITE_CRASH_TEST_ROOT";
    const PRIVATE: &str = "private-panic-text";

    // The hook belongs to the whole process, so it runs in a child.
    #[test]
    fn child() {
        let Some(root) = std::env::var_os(ROOT).map(PathBuf::from) else {
            return;
        };
        install(&root, "test-revision");
        // On Windows the hook holds both folders open, so they cannot go away.
        #[cfg(unix)]
        if root.join("remove").exists() {
            fs::remove_dir_all(root.join("diagnostics")).unwrap();
        }
        let thread = std::thread::Builder::new().name(PRIVATE.into());
        let panicked = thread.spawn(|| panic!("{PRIVATE}")).unwrap().join();
        assert!(panicked.is_err());
    }

    fn reports(folder: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        entries
            .map(|entry| entry.unwrap())
            .filter(|entry| report_name(entry.file_name().to_str().unwrap()))
            .map(|entry| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = entry.metadata().unwrap().permissions().mode();
                    assert_eq!(mode & 0o777, 0o600);
                }
                fs::read_to_string(entry.path()).unwrap()
            })
            .collect()
    }

    fn panic_in(root: &Path, prepare: impl FnOnce(&Path)) -> (usize, usize) {
        drop(super::super::store::private_directory(root).unwrap());
        prepare(root);
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "host::crash::tests::child", "--nocapture"])
            .env(ROOT, root)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        for bytes in [&output.stdout, &output.stderr] {
            assert!(!String::from_utf8_lossy(bytes).contains(PRIVATE));
        }
        let crashes = reports(&root.join("diagnostics/crashes"));
        let profile = reports(root);
        for text in crashes.iter().chain(&profile) {
            assert!(text.contains("revision=test-revision") && text.contains("crash.rs:"));
            assert!(!text.contains(PRIVATE));
        }
        (crashes.len(), profile.len())
    }

    #[test]
    fn a_panic_leaves_one_private_report_when_the_crash_folder_is_unusable() {
        let temp = tempfile::tempdir().unwrap();
        let root = |name: &str| temp.path().join(name);
        assert_eq!(panic_in(&root("healthy"), |_| {}), (1, 0));
        assert_eq!(
            panic_in(&root("file"), |root| {
                fs::write(root.join("diagnostics"), "").unwrap()
            }),
            (0, 1)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};
            let mark = |root: &Path| fs::write(root.join("remove"), "").unwrap();
            assert_eq!(panic_in(&root("removed"), mark), (1, 0));
            assert_eq!(
                panic_in(&root("public"), |root| {
                    let folder = root.join("diagnostics");
                    fs::create_dir(&folder).unwrap();
                    fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
                }),
                (0, 1)
            );
            let other = root("other");
            fs::create_dir(&other).unwrap();
            assert_eq!(
                panic_in(&root("redirected"), |root| {
                    symlink(&other, root.join("diagnostics")).unwrap()
                }),
                (0, 1)
            );
            assert_eq!(fs::read_dir(other).unwrap().count(), 0);
        }
    }
}
