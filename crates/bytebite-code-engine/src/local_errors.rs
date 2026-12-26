//! Local application errors. Producers can only send classified events.
use bytebite_code_contracts::LocalErrorLogSnapshot;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    time::Duration,
};

const FILE_BYTES: usize = 64 * 1024;
const VIEW_BYTES: usize = 64 * 1024;
const CAPACITY: usize = 128;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorProvider {
    Codex,
    Claude,
    Other,
}

impl ErrorProvider {
    pub fn from_name(name: &str) -> Self {
        match name {
            "Codex" => Self::Codex,
            "Claude" => Self::Claude,
            _ => Self::Other,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude",
            Self::Other => "Provider",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "provider", rename_all = "camelCase")]
pub enum LocalError {
    HostStartup,
    HostOperation,
    /// The agent endpoint could not listen; agents get no app tools this run.
    AgentEndpoint,
    /// A live agent credential came from a process the app could not trace to
    /// the runtime it was issued to, and was refused. Recorded once per credential.
    AgentCredentialRefused,
    StorageOpen,
    StorageRead,
    StorageWrite,
    /// Freed space could not be returned to the disk; history itself is intact (GEN-388).
    StorageSpace,
    OutputCleanup,
    Recovery,
    ProviderCheck(ErrorProvider),
    /// A check found the provider's CLI signed out (GEN-298).
    ProviderSignedOut(ErrorProvider),
    ProviderAdmission(ErrorProvider),
    ProviderTurn(ErrorProvider),
    TitleGeneration(ErrorProvider),
    EditorOpen,
    WorkspaceChanges,
}

impl LocalError {
    fn description(self) -> (&'static str, String) {
        let (code, message) = match self {
            Self::HostStartup => (
                "host.startup",
                "ByteBite Code could not finish starting. Relaunch the app.",
            ),
            Self::HostOperation => (
                "host.operation",
                "An application operation stopped unexpectedly. Retry it.",
            ),
            Self::AgentEndpoint => (
                "host.agent_endpoint",
                "Agents in your sessions cannot reach ByteBite Code until the app is relaunched.",
            ),
            Self::AgentCredentialRefused => (
                "host.agent_credential",
                "A request for an agent's ByteBite Code tools came from a process the app could not trace to that agent, so it was refused. If an agent cannot use these tools, check how its provider is launched.",
            ),
            Self::StorageOpen => (
                "storage.open",
                "History or Settings could not be opened. Check access and available disk space, then relaunch.",
            ),
            Self::StorageRead => (
                "storage.read",
                "History or Settings could not be read. Retry the read. Relaunch if the store remains unavailable.",
            ),
            Self::StorageWrite => (
                "storage.write",
                "History or Settings could not be saved. Check access and available disk space, then relaunch.",
            ),
            Self::OutputCleanup => (
                "storage.output_cleanup",
                "Old output cleanup stopped. Check available disk space. Cleanup will retry on the next pass.",
            ),
            Self::StorageSpace => (
                "storage.space",
                "Disk space from deleted sessions could not be returned. History is unchanged. Check available disk space, then relaunch.",
            ),
            Self::Recovery => (
                "provider.recovery",
                "Previous provider work could not be cleaned up. Check that the original provider is available, then relaunch.",
            ),
            Self::ProviderCheck(provider) => {
                return (
                    "provider.check",
                    format!(
                        "{} check failed. Check its installation and sign-in, then retry in Settings.",
                        provider.label()
                    ),
                );
            }
            Self::ProviderSignedOut(provider) => {
                return (
                    "provider.signed_out",
                    format!(
                        "{} reported it is not signed in. Follow the sign-in instructions in Settings → Providers, then retry the check.",
                        provider.label()
                    ),
                );
            }
            Self::ProviderAdmission(provider) => {
                return (
                    "provider.admission",
                    format!(
                        "{} preflight failed. Recheck the provider in Settings before retrying the message.",
                        provider.label()
                    ),
                );
            }
            Self::ProviderTurn(provider) => {
                return (
                    "provider.turn",
                    format!(
                        "{} reported a turn failure. Read the turn error in the conversation before retrying.",
                        provider.label()
                    ),
                );
            }
            Self::TitleGeneration(provider) => {
                return (
                    "provider.title",
                    format!(
                        "{} could not generate a session title. The first message supplied the title.",
                        provider.label()
                    ),
                );
            }
            Self::EditorOpen => (
                "editor.open",
                "A file link could not be opened. Check the target and the editor selected in Settings.",
            ),
            Self::WorkspaceChanges => (
                "workspace.changes",
                "Workspace Changes could not be read. Check access to the session workspace and retry.",
            ),
        };
        (code, message.into())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    time_ms: i64,
    error: LocalError,
}

enum Work {
    Record(Entry),
    Read(SyncSender<Result<LocalErrorLogSnapshot, String>>),
    Flush(SyncSender<()>),
}

#[derive(Clone)]
pub struct ErrorLog {
    sender: SyncSender<Work>,
    dropped: Arc<AtomicBool>,
}

impl ErrorLog {
    pub fn start(app_data: &Path) -> Result<Self, String> {
        if !app_data.is_absolute() {
            return Err(
                "The local error log requires an absolute application data directory.".into(),
            );
        }
        let (sender, receiver) = mpsc::sync_channel(CAPACITY);
        let dropped = Arc::new(AtomicBool::new(false));
        let worker = LogFiles {
            directory: app_data.join("diagnostics"),
            writes_lost: false,
            dropped: dropped.clone(),
        };
        std::thread::Builder::new()
            .name("bytebite-code-local-errors".into())
            .spawn(move || worker.run(receiver))
            .map_err(|_| "The local error log worker could not start.".to_string())?;
        Ok(Self { sender, dropped })
    }

    /// Queues a classified error without waiting for a file or worker.
    pub fn record(&self, error: LocalError) {
        let work = Work::Record(Entry {
            time_ms: Utc::now().timestamp_millis(),
            error,
        });
        if self.sender.try_send(work).is_err() {
            self.dropped.store(true, Ordering::Relaxed);
        }
    }

    pub fn read(&self) -> Result<LocalErrorLogSnapshot, String> {
        self.request(Work::Read)?
    }

    /// Waits briefly for previously accepted entries, for a graceful host exit.
    pub fn flush(&self) -> Result<(), String> {
        self.request(Work::Flush)
    }

    fn request<T>(&self, wrap: impl FnOnce(SyncSender<T>) -> Work) -> Result<T, String> {
        let (reply, response) = mpsc::sync_channel(1);
        self.sender
            .try_send(wrap(reply))
            .map_err(|error| match error {
                TrySendError::Full(_) => "The local error log is busy. Try again.",
                TrySendError::Disconnected(_) => "The local error log worker is unavailable.",
            })?;
        response
            .recv_timeout(REQUEST_TIMEOUT)
            .map_err(|_| "The local error log did not respond. Try again.".into())
    }
}

struct LogFiles {
    directory: PathBuf,
    writes_lost: bool,
    dropped: Arc<AtomicBool>,
}

struct LogLock(File);

impl Drop for LogLock {
    fn drop(&mut self) {
        // A child starting concurrently can hold a duplicate until exec.
        // Unlock when the log operation ends, even if that descriptor survives.
        let _ = self.0.unlock();
    }
}

impl LogFiles {
    fn current(&self) -> PathBuf {
        self.directory.join("errors.jsonl")
    }

    fn previous(&self) -> PathBuf {
        self.directory.join("errors.previous.jsonl")
    }

    fn run(mut self, receiver: Receiver<Work>) {
        while let Ok(work) = receiver.recv() {
            match work {
                Work::Record(entry) => {
                    if self.append(&entry).is_err() {
                        self.writes_lost = true;
                    }
                }
                Work::Read(reply) => {
                    let _ = reply.send(self.read());
                }
                Work::Flush(reply) => {
                    let _ = reply.send(());
                }
            }
        }
    }

    fn directory(&self, create: bool) -> io::Result<()> {
        if create {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(&self.directory)?;
        }
        let metadata = fs::symlink_metadata(&self.directory)?;
        if !metadata.is_dir() || !private(&metadata) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Invalid local error log directory",
            ));
        }
        Ok(())
    }

    fn lock(&self, write: bool) -> io::Result<LogLock> {
        let file = open_log_file(&self.directory.join("errors.lock"), write)?;
        if write {
            file.try_lock()?;
        } else {
            file.try_lock_shared()?;
        }
        Ok(LogLock(file))
    }

    fn append(&self, entry: &Entry) -> io::Result<()> {
        self.directory(true)?;
        let _lock = self.lock(true)?;
        let current = self.current();
        let mut file = open_log_file(&current, true)?;
        // The leading delimiter isolates a record after an interrupted write.
        let row = format!("\n{}\n", serde_json::to_string(entry)?);
        if file.metadata()?.len().saturating_add(row.len() as u64) > FILE_BYTES as u64 {
            drop(file);
            fs::rename(&current, self.previous())?;
            file = open_log_file(&current, true)?;
        }
        file.write_all(row.as_bytes())
    }

    fn read(&self) -> Result<LocalErrorLogSnapshot, String> {
        let current = self.current();
        let lock = match self.directory(false).and_then(|()| self.lock(false)) {
            Ok(lock) => Some(lock),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                return Err("The local error log is busy. Try again.".into());
            }
            Err(_) => return Err("The local error log directory is unavailable. Check application data permissions and retry.".into()),
        };
        let mut lines = VecDeque::<String>::new();
        let mut length = 0;
        let mut omitted = false;
        let mut unreadable_rows = false;
        if let Some(_lock) = lock {
            for path in [self.previous(), current.clone()] {
                let file = match open_log_file(&path, false) {
                    Ok(file) => file,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(_) => return Err("The local error log file could not be read. Check application data permissions and retry.".into()),
                };
                let mut bytes = Vec::new();
                file.take(FILE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| "The local error log read failed. Try again.".to_string())?;
                if bytes.len() > FILE_BYTES {
                    bytes.truncate(FILE_BYTES);
                    unreadable_rows = true;
                }
                for raw in bytes
                    .split(|byte| *byte == b'\n')
                    .filter(|row| !row.is_empty())
                {
                    let Some(line) = render(raw) else {
                        unreadable_rows = true;
                        continue;
                    };
                    if line.len() > VIEW_BYTES {
                        omitted = true;
                        continue;
                    }
                    while length + line.len() > VIEW_BYTES
                        && let Some(older) = lines.pop_front()
                    {
                        length -= older.len();
                        omitted = true;
                    }
                    length += line.len();
                    lines.push_back(line);
                }
            }
        }
        let mut warnings = Vec::new();
        if self.writes_lost || self.dropped.load(Ordering::Relaxed) {
            warnings.push("Some errors could not be recorded during this run.");
        }
        if unreadable_rows {
            warnings.push("Some stored entries could not be read.");
        }
        if omitted {
            warnings.push("Showing the most recent entries that fit.");
        }
        Ok(LocalErrorLogSnapshot {
            path: current.to_string_lossy().into_owned(),
            content: lines.into_iter().collect(),
            warning: (!warnings.is_empty()).then(|| warnings.join(" ")),
        })
    }
}

pub(super) fn private(metadata: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        metadata.uid() == unsafe { libc::geteuid() } && metadata.permissions().mode() & 0o077 == 0
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        true
    }
}

fn open_log_file(path: &Path, append: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    // Read access on every handle: Windows locks a file only through a handle
    // opened for reading or writing, and an append-only handle is neither.
    options.read(true).append(append).create(append);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Linked local error log file",
            ));
        }
    }
    if !metadata.is_file() || !private(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Invalid local error log file",
        ));
    }
    Ok(file)
}

fn render(raw: &[u8]) -> Option<String> {
    let entry: Entry = serde_json::from_slice(raw).ok()?;
    let time = DateTime::<Utc>::from_timestamp_millis(entry.time_ms)?;
    let (code, message) = entry.error.description();
    Some(format!(
        "{} [{}] {}\n",
        time.to_rfc3339_opts(SecondsFormat::Millis, true),
        code,
        message
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn finished_write_releases_the_lock_while_an_inherited_descriptor_is_open() {
        let data = tempfile::tempdir().unwrap();
        let files = LogFiles {
            directory: data.path().join("diagnostics"),
            writes_lost: false,
            dropped: Arc::new(AtomicBool::new(false)),
        };
        files.directory(true).unwrap();
        let writer = files.lock(true).unwrap();
        let inherited = writer.0.try_clone().unwrap();
        assert!(matches!(files.lock(false), Err(e) if e.kind() == io::ErrorKind::WouldBlock));
        drop(writer);
        assert!(files.lock(false).is_ok());
        drop(inherited);
    }

    #[test]
    fn rotation_keeps_two_bounded_files_and_the_view_keeps_the_latest_rows() {
        let data = tempfile::tempdir().unwrap();
        let log = ErrorLog::start(data.path()).unwrap();
        let empty = log.read().unwrap();
        assert!(empty.content.is_empty());
        assert!(!data.path().join("diagnostics").exists());

        log.record(LocalError::StorageRead);
        log.flush().unwrap();
        let active = PathBuf::from(log.read().unwrap().path);
        let previous = active.with_file_name("errors.previous.jsonl");
        let seed = fs::read(&active).unwrap();
        let near_limit = seed.repeat(FILE_BYTES / seed.len());
        fs::write(&active, &near_limit).unwrap();
        log.record(LocalError::WorkspaceChanges);
        log.flush().unwrap();
        assert!(previous.exists());
        let view = log.read().unwrap();
        assert!(view.content.len() <= VIEW_BYTES);
        assert!(
            view.content
                .lines()
                .last()
                .unwrap()
                .contains("[workspace.changes]")
        );
        assert!(view.warning.unwrap().contains("most recent entries"));

        let seed = fs::read(&active).unwrap();
        fs::write(&active, seed.repeat(FILE_BYTES / seed.len())).unwrap();
        log.record(LocalError::EditorOpen);
        let view = log.read().unwrap();
        assert!(view.content.contains("[workspace.changes]"));
        assert!(view.content.ends_with("the editor selected in Settings.\n"));
        assert!(!view.content.contains("[storage.read]"));
        for file in [active, previous] {
            let metadata = fs::metadata(file).unwrap();
            assert!(metadata.len() <= FILE_BYTES as u64);
            assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn redirected_files_are_refused_and_a_repaired_destination_discloses_lost_entries() {
        let data = tempfile::tempdir().unwrap();
        let log = ErrorLog::start(data.path()).unwrap();
        log.record(LocalError::HostStartup);
        let initial = log.read().unwrap();
        let file = PathBuf::from(initial.path);
        let unrelated = data.path().join("unrelated");
        fs::write(&unrelated, "private outside content").unwrap();
        fs::set_permissions(&unrelated, fs::Permissions::from_mode(0o600)).unwrap();
        fs::remove_file(&file).unwrap();
        symlink(&unrelated, &file).unwrap();

        log.record(LocalError::HostOperation);
        let error = log.read().unwrap_err();
        assert!(error.contains("could not be read"));
        assert!(!error.contains("private outside content"));
        assert_eq!(
            fs::read_to_string(&unrelated).unwrap(),
            "private outside content"
        );

        fs::remove_file(&file).unwrap();
        log.record(LocalError::EditorOpen);
        let view = log.read().unwrap();
        assert!(view.content.contains("[editor.open]"));
        assert!(!view.content.contains("[host.operation]"));
        assert!(
            view.warning
                .unwrap()
                .contains("Some errors could not be recorded")
        );

        let mut file = OpenOptions::new().append(true).open(&file).unwrap();
        file.write_all(b"{broken entry with confidential raw text}\n")
            .unwrap();
        drop(file);
        let view = log.read().unwrap();
        assert!(!view.content.contains("confidential raw text"));
        assert!(
            view.warning
                .unwrap()
                .contains("Some stored entries could not be read")
        );
    }
}
