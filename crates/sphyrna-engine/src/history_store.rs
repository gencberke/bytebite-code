//! One SQLite owner and one transaction boundary for the bounded first-Turn history.
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sphyrna_contracts::{Command, CommandReceipt, Session, Snapshot};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedHistory {
    pub sequence: u32,
    pub sessions: Vec<Session>,
}
impl SavedHistory {
    pub fn capture(snapshot: &Snapshot) -> Self {
        let mut sessions = snapshot.sessions.clone();
        for session in &mut sessions {
            for item in &mut session.items {
                if !item.completed {
                    item.text.clear();
                    if let Some(work) = &mut item.work {
                        work.output.clear();
                        for change in &mut work.changes {
                            change.diff.clear();
                        }
                    }
                }
            }
        }
        Self {
            sequence: snapshot.sequence,
            sessions,
        }
    }
}

pub(super) struct HistoryStore {
    connection: Connection,
    // Keep the real file lock until the connection is dropped. A second open,
    // including a symlink/hardlink alias, cannot become an application writer.
    _ownership: Option<File>,
    pub path: PathBuf,
}
impl HistoryStore {
    pub fn memory() -> Result<Self, String> {
        Self::initialize(
            Connection::open_in_memory().map_err(|e| e.to_string())?,
            None,
            PathBuf::from(":memory:"),
        )
    }
    pub fn open(directory: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
        let path = directory.join("history.sqlite3");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        lock_owner(&file)?;
        let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        let connection = Connection::open(&path).map_err(|e| e.to_string())?;
        Self::initialize(connection, Some(file), path)
    }
    fn initialize(
        mut connection: Connection,
        ownership: Option<File>,
        path: PathBuf,
    ) -> Result<Self, String> {
        connection
            .busy_timeout(Duration::from_millis(250))
            .map_err(|e| e.to_string())?;
        let version: u32 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if version > 1 {
            return Err(format!(
                "History schema {version} is newer than supported schema 1"
            ));
        }
        if version == 0 {
            let tables: u32 = connection
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if tables != 0 {
                return Err("Unrecognized history schema; the existing file was preserved".into());
            }
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch("CREATE TABLE projection (id INTEGER PRIMARY KEY CHECK(id=1), payload TEXT NOT NULL);
                CREATE TABLE events (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL, payload TEXT NOT NULL);
                CREATE TABLE receipts (command_id TEXT PRIMARY KEY, payload TEXT NOT NULL);
                CREATE TABLE effects (command_id TEXT PRIMARY KEY REFERENCES receipts(command_id), payload TEXT NOT NULL, retired INTEGER NOT NULL DEFAULT 0);
                PRAGMA user_version=1;").map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
        }
        Ok(Self {
            connection,
            _ownership: ownership,
            path,
        })
    }
    pub fn load(&self) -> Result<(Option<SavedHistory>, HashMap<String, CommandReceipt>), String> {
        let payload: Option<String> = self
            .connection
            .query_row("SELECT payload FROM projection WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        let history: Option<SavedHistory> =
            payload
                .map(|s| serde_json::from_str(&s))
                .transpose()
                .map_err(|e| format!("Invalid history projection: {e}"))?;
        let invalid_relationships = history.as_ref().is_some_and(|history| {
            history.sessions.len() > 1
                || history.sessions.iter().any(|session| {
                    session.id.is_empty()
                        || session.turns.len() != 1
                        || session.turns[0].session_id != session.id
                        || session.items.iter().any(|item| {
                            item.session_id != session.id || item.turn_id != session.turns[0].id
                        })
                        || session
                            .requests
                            .iter()
                            .any(|request| request.turn_id != session.turns[0].id)
                })
        });
        if invalid_relationships {
            return Err(
                "Invalid saved Session/Turn relationships; the existing file was preserved".into(),
            );
        }
        let latest: Option<u32> = self
            .connection
            .query_row("SELECT max(sequence) FROM events", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if history.as_ref().map(|h| h.sequence) != latest {
            return Err("History event/projection sequence is inconsistent".into());
        }
        self.connection
            .prepare("SELECT command_id, payload, retired FROM effects LIMIT 0")
            .map_err(|e| e.to_string())?;
        let mut statement = self
            .connection
            .prepare("SELECT command_id, payload FROM receipts")
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut receipts = HashMap::new();
        for row in rows {
            let (id, payload) = row.map_err(|e| e.to_string())?;
            let receipt: CommandReceipt = serde_json::from_str(&payload)
                .map_err(|e| format!("Invalid command receipt: {e}"))?;
            if receipt.command_id != id {
                return Err("Invalid saved command receipt identity".into());
            }
            receipts.insert(id, receipt);
        }
        // No WAL sidecar or deferred checkpoint: each accepted transition uses
        // rollback-journal atomic commit and FULL fsync. Busy waits are bounded.
        self.connection
            .pragma_update(None, "journal_mode", "DELETE")
            .map_err(|e| e.to_string())?;
        self.connection
            .pragma_update(None, "synchronous", "FULL")
            .map_err(|e| e.to_string())?;
        self.connection
            .pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| e.to_string())?;
        Ok((history, receipts))
    }
    pub fn commit(
        &mut self,
        history: &SavedHistory,
        kind: &str,
        receipt: Option<&CommandReceipt>,
        effect: Option<&Command>,
        retire: bool,
    ) -> Result<(), String> {
        let payload = serde_json::to_string(history).map_err(|e| e.to_string())?;
        let tx = self.connection.transaction().map_err(|e| e.to_string())?;
        tx.execute("INSERT INTO projection VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", [&payload]).map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO events VALUES (?1, ?2, ?3)",
            params![history.sequence, kind, payload],
        )
        .map_err(|e| e.to_string())?;
        if let Some(receipt) = receipt {
            tx.execute(
                "INSERT INTO receipts VALUES (?1, ?2)",
                params![
                    receipt.command_id,
                    serde_json::to_string(receipt).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(effect) = effect {
            tx.execute(
                "INSERT INTO effects VALUES (?1, ?2, 0)",
                params![
                    effect.id(),
                    serde_json::to_string(effect).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        if retire {
            tx.execute("UPDATE effects SET retired=1 WHERE retired=0", [])
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }
    pub fn retire_dead_effects(&mut self) -> Result<(), String> {
        self.connection
            .execute("UPDATE effects SET retired=1 WHERE retired=0", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

// SQLite's POSIX VFS locks bytes at 0x40000000 and above. The ownership
// record uses byte zero and an open-file-description lock, independent of
// SQLite connection closes and process-scoped fcntl locks. It is nonblocking,
// inode based (including hardlink aliases), and released by close or death.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn lock_owner(file: &File) -> Result<(), String> {
    use std::os::fd::AsRawFd;
    // SAFETY: flock is a plain C record. All fields are initialized before the
    // nonblocking fcntl call; the borrowed file remains open for the store lifetime.
    let mut lock: libc::flock = unsafe { std::mem::zeroed() };
    lock.l_type = libc::F_WRLCK as _;
    lock.l_whence = libc::SEEK_SET as _;
    lock.l_start = 0;
    lock.l_len = 1;
    let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_OFD_SETLK, &lock) };
    if result == -1 {
        Err(format!(
            "History is already open or cannot be locked: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn lock_owner(_file: &File) -> Result<(), String> {
    Err("History ownership locking is not supported on this platform".into())
}
