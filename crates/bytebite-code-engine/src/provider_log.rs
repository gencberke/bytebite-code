//! Best-effort communication evidence, separate from application errors.
//! Only the worker touches the filesystem. A producer never waits for it.
mod directory;
use super::Engine;
use bytebite_code_contracts::{UsageWindow, UsageWindowKind};
use bytebite_code_provider::diagnostics::{
    Activity, Agent, Event, LimitSource, LimitWindowKind, Operation, Phase, Record, Sink,
    next_connection,
};
use directory::Directory;
use serde::Serialize;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant, SystemTime},
};

const FILE_BYTES: u64 = 10 * 1024 * 1024;
const FILES: usize = 10;
const RETENTION: Duration = Duration::from_secs(14 * 86400);
const QUEUE: usize = 512;
const UNAVAILABLE: &str =
    "Provider logs are unavailable. Check application data access and try again.";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    time_ms: i64,
    #[serde(flatten)]
    record: Record,
}

enum Work {
    Record(Entry),
    Barrier(SyncSender<bool>),
}

pub(super) struct ProviderLog {
    directory: PathBuf,
    sender: SyncSender<Work>,
    pub(super) sink: Sink,
}

impl ProviderLog {
    pub(super) fn start(root: &Path) -> Option<Self> {
        if !root.is_absolute() {
            return None;
        }
        let directory = root.join("diagnostics").join("provider");
        let (sender, receiver) = mpsc::sync_channel(QUEUE);
        let dropped = Arc::new(AtomicU64::new(0));
        let sink: Sink = {
            let tx = sender.clone();
            let lost = dropped.clone();
            Arc::new(move |record| {
                let row = Entry {
                    time_ms: chrono::Utc::now().timestamp_millis(),
                    record,
                };
                if tx.try_send(Work::Record(row)).is_err() {
                    lost.fetch_add(1, Ordering::Relaxed);
                }
            })
        };
        let root = root.to_owned();
        std::thread::Builder::new()
            .name("bytebite-code-provider-log".into())
            .spawn(move || worker(&root, receiver, &dropped))
            .ok()?;
        Some(Self {
            directory,
            sender,
            sink,
        })
    }

    fn flush(&self) -> Result<(), String> {
        let (reply, response) = mpsc::sync_channel(1);
        self.sender
            .try_send(Work::Barrier(reply))
            .map_err(|_| "Provider log is busy. Try again.")?;
        if response.recv_timeout(Duration::from_millis(500)) == Ok(true) {
            Ok(())
        } else {
            Err(UNAVAILABLE.into())
        }
    }
}

impl Engine {
    fn diagnostic_agent(provider: &str) -> Option<Agent> {
        match provider {
            "Codex" => Some(Agent::Codex),
            "Claude" => Some(Agent::Claude),
            "Antigravity" => Some(Agent::Antigravity),
            "OpenCode" => Some(Agent::OpenCode),
            _ => None,
        }
    }

    pub(super) fn activity(
        &self,
        provider: &str,
        operation: Operation,
        phase: Phase,
    ) -> Option<Arc<Activity>> {
        let log = self.0.provider_log.as_ref()?;
        let agent = Self::diagnostic_agent(provider)?;
        let activity = Arc::new(Activity::new(log.sink.clone(), agent, operation));
        activity.record(phase);
        Some(activity)
    }

    /// Record bounded, content-free limit readings (window kind, scoped flag,
    /// used percent in tenths, and reset epoch seconds) for quota auditing.
    pub(super) fn record_limit_readings(
        &self,
        provider: &str,
        source: LimitSource,
        windows: &[UsageWindow],
    ) {
        let Some(log) = self.0.provider_log.as_ref() else {
            return;
        };
        let Some(agent) = Self::diagnostic_agent(provider) else {
            return;
        };
        let connection = next_connection();
        for (index, window) in windows.iter().take(16).enumerate() {
            let kind = match window.kind {
                UsageWindowKind::Session => LimitWindowKind::Session,
                UsageWindowKind::Weekly => LimitWindowKind::Weekly,
                UsageWindowKind::Monthly => LimitWindowKind::Monthly,
                UsageWindowKind::Other => LimitWindowKind::Other,
            };
            let clamped = if window.used_percent.is_finite() {
                window.used_percent.clamp(0.0, 100.0)
            } else {
                0.0
            };
            let used_percent_tenths = (clamped * 10.0).round() as u16;
            let resets_at_s = window
                .resets_at_ms
                .filter(|ms| ms.is_finite() && *ms > 0.0 && *ms < 8.64e15)
                .map(|ms| (ms / 1000.0).trunc() as i64);
            (log.sink)(Record {
                agent,
                connection,
                sequence: (index as u64) + 1,
                event: Event::LimitReading {
                    source,
                    kind,
                    scoped: window.scope.is_some(),
                    used_percent_tenths,
                    resets_at_s,
                },
            });
        }
    }

    pub fn flush_provider_log(&self) -> Result<(), String> {
        self.0.provider_log.as_ref().ok_or(UNAVAILABLE)?.flush()
    }

    /// The caller can only reveal this fixed, freshly checked directory.
    pub fn provider_log_directory(&self) -> Result<PathBuf, String> {
        let log = self.0.provider_log.as_ref().ok_or(UNAVAILABLE)?;
        log.flush()?;
        Ok(log.directory.clone())
    }
}

fn worker(root: &Path, receiver: Receiver<Work>, dropped: &AtomicU64) {
    let _ = append(root, &[], SystemTime::now(), FILE_BYTES);
    let mut batch = Vec::with_capacity(QUEUE);
    while let Ok(first) = receiver.recv() {
        let until = Instant::now() + Duration::from_secs(1);
        let mut next = first;
        let barrier = loop {
            match next {
                Work::Record(entry) => batch.push(entry),
                Work::Barrier(reply) => break Some(reply),
            }
            if batch.len() == QUEUE {
                break None;
            }
            match receiver.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(work) => next = work,
                Err(_) => break None,
            }
        };
        let lost = dropped.swap(0, Ordering::Relaxed);
        let mut bytes = Vec::new();
        if lost > 0 {
            let _ = writeln!(bytes, "{{\"dropped\":{lost}}}");
        }
        for entry in &batch {
            if serde_json::to_writer(&mut bytes, entry).is_ok() {
                bytes.push(b'\n');
            }
        }
        let written = append(root, &bytes, SystemTime::now(), FILE_BYTES).is_ok();
        if !written {
            dropped.fetch_add(lost.saturating_add(batch.len() as u64), Ordering::Relaxed);
        }
        if let Some(reply) = barrier {
            let _ = reply.send(written);
        }
        batch.clear();
    }
}

struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn slot(index: usize) -> String {
    if index == 0 {
        "events.jsonl".into()
    } else {
        format!("events.{index}.jsonl")
    }
}

// Validate the ten reserved names, never enumerate or remove arbitrary files.
// Rotate before the whole batch, so even a crash cannot split it at rotation.
fn append(root: &Path, bytes: &[u8], now: SystemTime, limit: u64) -> io::Result<()> {
    if bytes.len() as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let directory = Directory::open(root)?;
    let lock = directory.file("events.lock", true)?;
    lock.try_lock()?;
    let _guard = Lock(lock);
    let mut sizes = [None; FILES];
    let mut torn = false;
    for (i, size) in sizes.iter_mut().enumerate() {
        let name = slot(i);
        let metadata = match directory.file(&name, false) {
            Ok(mut file) => {
                let metadata = file.metadata()?;
                // A crash or short write can leave an unterminated last row.
                // Rotate that generation before writing another complete batch.
                if i == 0 && metadata.len() > 0 && !bytes.is_empty() {
                    file.seek(SeekFrom::End(-1))?;
                    let mut last = [0];
                    file.read_exact(&mut last)?;
                    torn = last[0] != b'\n';
                }
                metadata
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if now.duration_since(metadata.modified()?).unwrap_or_default() > RETENTION {
            directory.remove(&name)?;
        } else if metadata.len() > limit {
            return Err(io::ErrorKind::InvalidData.into());
        } else {
            *size = Some(metadata.len());
        }
    }
    if bytes.is_empty() {
        return Ok(());
    }
    if sizes[0].is_some_and(|size| torn || size + bytes.len() as u64 > limit) {
        for i in (0..FILES - 1).rev() {
            if sizes[i].is_some() {
                directory.rename(&slot(i), &slot(i + 1))?;
            }
        }
    }
    let mut file = directory.file(&slot(0), true)?;
    file.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_provider::diagnostics::Event;
    use std::fs;

    #[test]
    fn provider_log_isolates_a_torn_tail_before_the_next_batch() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("diagnostics/provider");
        let now = SystemTime::now();
        append(root.path(), b"{\"sequence\":1}\n{\"sequence\":", now, 64).unwrap();
        append(root.path(), b"{\"sequence\":3}\n", now, 64).unwrap();
        let next = fs::read_to_string(directory.join(slot(0))).unwrap();
        let row: serde_json::Value = serde_json::from_str(&next).unwrap();
        assert_eq!(row["sequence"], 3);
        assert!(next.ends_with('\n'));
        let previous = fs::read_to_string(directory.join(slot(1))).unwrap();
        assert_eq!(previous, "{\"sequence\":1}\n{\"sequence\":");
    }

    #[test]
    fn provider_log_rotates_before_overflow_expires_on_reopen_and_leaves_unrelated_files() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("diagnostics/provider");
        for n in 0..13 {
            append(
                root.path(),
                format!("{n:02}\n").as_bytes(),
                SystemTime::now(),
                3,
            )
            .unwrap();
        }
        for n in 0..10 {
            assert_eq!(
                fs::read_to_string(directory.join(slot(n))).unwrap(),
                format!("{:02}\n", 12 - n)
            );
        }
        assert!(!directory.join(slot(10)).exists());
        let other = directory.join("other.jsonl");
        fs::write(&other, "keep").unwrap();
        append(
            root.path(),
            &[],
            SystemTime::now() + RETENTION + Duration::from_secs(5),
            3,
        )
        .unwrap();
        assert!((0..FILES).all(|n| !directory.join(slot(n)).exists()));
        assert_eq!(fs::read_to_string(other).unwrap(), "keep");
    }

    #[test]
    fn provider_log_refuses_linked_destinations_and_recovers_without_replaying_dropped_frames() {
        let root = tempfile::tempdir().unwrap();
        let log = ProviderLog::start(root.path()).unwrap();
        log.flush().unwrap();
        let file = log.directory.join(slot(0));
        let other = root.path().join("unrelated");
        fs::write(&other, "keep").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
        }
        fs::hard_link(&other, &file).unwrap();
        let row = Record {
            agent: Agent::Claude,
            connection: 1,
            sequence: 1,
            event: Event::WriteTimedOut,
        };
        (log.sink)(row);
        assert!(log.flush().is_err());
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep");
        fs::remove_file(&file).unwrap();
        (log.sink)(Record {
            sequence: 2,
            event: Event::OutputClosed,
            ..row
        });
        log.flush().unwrap();
        let rows: Vec<serde_json::Value> = fs::read_to_string(file)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["dropped"], 1);
        assert_eq!(rows[1]["event"], "outputClosed");
        assert_eq!(rows[1]["sequence"], 2);
    }

    #[cfg(unix)]
    #[test]
    fn provider_log_refuses_redirected_parents() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("diagnostics")).unwrap();
        assert!(append(root.path(), b"row\n", SystemTime::now(), FILE_BYTES).is_err());
        assert!(outside.path().read_dir().unwrap().next().is_none());
    }
}
