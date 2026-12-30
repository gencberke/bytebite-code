//! Process-wide panic evidence for the profile owner. Never format the
//! payload or a thread name, both of which can contain user text.
use std::{
    backtrace::Backtrace,
    fs::File,
    io::{self, Write},
    panic,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const KEEP: usize = 5;

pub(super) fn install(root: &Path, revision: &'static str) {
    // Do not block a second panicking thread or fall back to printing a
    // potentially private payload when diagnostics are unavailable.
    let writer = Mutex::new(Reports::open(root).ok());
    panic::set_hook(Box::new(move |info| {
        if let Ok(guard) = writer.try_lock()
            && let Some(reports) = guard.as_ref()
        {
            let _ = reports.record(revision, info);
        }
    }));
}

impl Reports {
    fn record(&self, revision: &str, info: &panic::PanicHookInfo<'_>) -> io::Result<()> {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let name = format!("panic-{:020}.txt", time.as_nanos());
        let mut file = self.create(&name)?;
        // Bound even partial reports after a failed write. A clock change
        // must not cause pruning to discard the file we are about to write.
        if let Ok(mut records) = self.records() {
            records.retain(|old| old != &name);
            records.sort_unstable();
            for old in records.iter().rev().skip(KEEP - 1) {
                let _ = self.remove(old);
            }
        }
        writeln!(file, "unix_ms={}", time.as_millis())?;
        writeln!(file, "version={}", env!("CARGO_PKG_VERSION"))?;
        writeln!(file, "revision={revision}")?;
        writeln!(file, "thread={:?}", std::thread::current().id())?;
        if let Some(location) = info.location() {
            writeln!(file, "location={location}")?;
        }
        writeln!(file, "backtrace:\n{}", Backtrace::force_capture())?;
        file.sync_all()
    }
}

fn report_name(name: &str) -> bool {
    name.strip_prefix("panic-")
        .and_then(|s| s.strip_suffix(".txt"))
        .is_some_and(|s| s.len() == 20 && s.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(unix)]
struct Reports(File);

#[cfg(unix)]
impl Reports {
    fn open(root: &Path) -> io::Result<Self> {
        use rustix::fs::{Mode, OFlags, mkdirat, open, openat};
        use std::os::unix::fs::MetadataExt;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut parent = File::from(open(root, flags, Mode::empty())?);
        for name in ["diagnostics", "crashes"] {
            match mkdirat(&parent, name, Mode::RWXU) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(error) => return Err(error.into()),
            }
            let child = File::from(openat(&parent, name, flags, Mode::empty())?);
            let meta = child.metadata()?;
            if meta.uid() != parent.metadata()?.uid() || meta.mode() & 0o077 != 0 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            parent = child;
        }
        Ok(Self(parent))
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
struct Reports {
    path: std::path::PathBuf,
    _diagnostics: File,
    _crashes: File,
}

#[cfg(windows)]
impl Reports {
    fn open(root: &Path) -> io::Result<Self> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        // Existing logs inherit the profile ACL. Pin their parent without
        // following junctions and require a private ACL only on our subfolder.
        let parent = root.join("diagnostics");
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
            _diagnostics: diagnostics,
            _crashes: crashes,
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
