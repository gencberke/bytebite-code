//! Gives the disk space of deleted Sessions back (GEN-388). SQLite keeps freed
//! pages in the file, so a store tracks them and a worker returns them in small
//! steps between other uses of the engine lock.
use super::{Engine, Inner, LocalError, State, history_store::HistoryStore};
use rusqlite::Connection;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

/// `PRAGMA auto_vacuum` for a store whose freed pages can be returned in steps.
const INCREMENTAL: u32 = 2;
/// Fewer free pages (4 MB) stay in the file for new history to reuse.
const KEPT_PAGES: u32 = 1024;
const STEP_PAGES: u32 = 16;
/// The worker rests at least this long, and three times as long as its step took,
/// so it uses at most a quarter of the engine lock on any disk.
const MIN_REST: Duration = Duration::from_millis(5);
const MAX_REST: Duration = Duration::from_millis(250);
/// A diagnostic reader keeps the write-ahead log from being reused. Past this
/// size returning space would cost more disk than it gives back. SQLite reuses the
/// log but never shortens it by itself, and Quit does not close the store.
const LOG_LIMIT: u64 = 16 * 1024 * 1024;

fn pragma(connection: &Connection, name: &str) -> rusqlite::Result<u32> {
    connection.pragma_query_value(None, name, |row| row.get(0))
}

/// Track freed pages in a store that has no tables yet.
pub(super) fn track_from_creation(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "auto_vacuum", INCREMENTAL)
}

/// Rewrite a store made before freed pages were tracked, once. SQLite completes the
/// rewrite or leaves the store as it was, also when the app is killed. Only for a
/// store nothing reads yet: the rewrite may renumber rowids. Without enough free
/// disk space the store is left alone until the next launch.
pub(super) fn track_existing(connection: &Connection, path: &Path) -> Result<(), String> {
    let text = |error: rusqlite::Error| error.to_string();
    // A rewrite cut short leaves up to a whole copy of the store in the log.
    if log_bytes(path) > LOG_LIMIT {
        let _ = truncate_log(connection);
    }
    if pragma(connection, "auto_vacuum").map_err(text)? == INCREMENTAL {
        return Ok(());
    }
    let pages = pragma(connection, "page_count").map_err(text)?;
    let free = pragma(connection, "freelist_count").map_err(text)?;
    let used = u64::from(pages.saturating_sub(free))
        * u64::from(pragma(connection, "page_size").map_err(text)?);
    if !has_room(path, &std::env::temp_dir(), used, available_bytes) {
        return Ok(());
    }
    let rewritten = connection
        .pragma_update(None, "auto_vacuum", INCREMENTAL)
        .and_then(|()| connection.execute_batch("VACUUM"));
    // The log holds a second copy of the store until it is truncated.
    let _ = truncate_log(connection);
    rewritten.map_err(text)
}

/// The rewrite needs a copy in the temporary folder and another in the log.
fn has_room(
    store: &Path,
    temporary: &Path,
    used: u64,
    available: impl Fn(&Path) -> Option<u64>,
) -> bool {
    let copy = used.saturating_add(used / 5);
    let needed = if same_volume(store, temporary) {
        copy.saturating_mul(2)
    } else {
        copy
    };
    let folder = store.parent().unwrap_or(store);
    [folder, temporary]
        .into_iter()
        .all(|folder| available(folder).is_some_and(|bytes| bytes >= needed))
}

#[cfg(unix)]
fn same_volume(left: &Path, right: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(left), std::fs::metadata(right)) {
        (Ok(left), Ok(right)) => left.dev() == right.dev(),
        _ => true,
    }
}

/// Folders on different drives are on different volumes. Anything less clear
/// counts as one volume, which asks for more room.
#[cfg(not(unix))]
fn same_volume(left: &Path, right: &Path) -> bool {
    use std::path::{Component, Prefix};
    let drive = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(letter.to_ascii_uppercase())
            }
            _ => None,
        },
        _ => None,
    };
    match (drive(left), drive(right)) {
        (Some(left), Some(right)) => left == right,
        _ => true,
    }
}

#[cfg(unix)]
fn available_bytes(folder: &Path) -> Option<u64> {
    let volume = rustix::fs::statvfs(folder).ok()?;
    volume.f_bavail.checked_mul(volume.f_frsize)
}

#[cfg(windows)]
fn available_bytes(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    // SAFETY: the path is NUL-terminated and `available` outlives the call.
    let read = unsafe {
        GetDiskFreeSpaceExW(
            folder.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (read != 0).then_some(available)
}

fn log_bytes(store: &Path) -> u64 {
    let mut log = store.to_path_buf().into_os_string();
    log.push("-wal");
    std::fs::metadata(PathBuf::from(log)).map_or(0, |log| log.len())
}

/// Move the log into the store file, which only then shrinks. A reader can keep
/// this from finishing; a later commit then does the rest.
fn truncate_log(connection: &Connection) -> rusqlite::Result<()> {
    connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
}

impl HistoryStore {
    /// Free pages the worker can return. None in a store that does not track them.
    fn returnable_pages(&self) -> rusqlite::Result<u32> {
        if pragma(&self.connection, "auto_vacuum")? != INCREMENTAL {
            return Ok(0);
        }
        pragma(&self.connection, "freelist_count")
    }

    /// Return up to `STEP_PAGES` and report how many free pages are left.
    fn return_step(&self) -> rusqlite::Result<u32> {
        // SQLite frees one page per row read, so the statement must run to its end.
        // `execute_batch` stops after the first.
        let mut step = self
            .connection
            .prepare_cached(&format!("PRAGMA incremental_vacuum({STEP_PAGES})"))?;
        let mut rows = step.query([])?;
        while rows.next()?.is_some() {}
        pragma(&self.connection, "freelist_count")
    }

    /// Whether the log is short enough to add to, after shortening one that is not.
    fn log_has_room(&self) -> bool {
        log_bytes(&self.path) <= LOG_LIMIT
            || (truncate_log(&self.connection).is_ok() && log_bytes(&self.path) <= LOG_LIMIT)
    }
}

impl Engine {
    /// Start returning freed space unless little is free or the worker already runs.
    pub(super) fn return_freed_space(&self, state: &mut State) {
        if state.returning_space || state.closing {
            return;
        }
        let worthwhile = state
            .store
            .as_ref()
            .and_then(|store| store.returnable_pages().ok())
            .is_some_and(|pages| pages > KEPT_PAGES);
        if !worthwhile {
            return;
        }
        // The worker owns nothing between steps, so it never delays Quit or keeps
        // the store open. What is left continues at the next launch.
        let inner = Arc::downgrade(&self.0);
        state.returning_space = std::thread::Builder::new()
            .name("history-space".into())
            .spawn(move || {
                while let Some(rest) = return_next(&inner) {
                    std::thread::sleep(rest);
                }
            })
            .is_ok();
    }
}

/// One step under the engine lock, and how long to rest before the next.
fn return_next(inner: &Weak<Inner>) -> Option<Duration> {
    let engine = Engine(inner.upgrade()?);
    let mut state = engine.0.lock_state().ok()?;
    let started = Instant::now();
    let usable = !state.closing && !Engine::storage_failed(&state);
    let left = match state.store.as_ref().filter(|_| usable) {
        Some(store) if store.log_has_room() => match store.return_step() {
            Ok(0) => {
                let _ = truncate_log(&store.connection);
                None
            }
            Ok(left) => Some(left),
            // Nothing was lost: the pages stay free and saving continues. Another
            // process holding the store is not worth reporting.
            Err(error) => {
                if error.sqlite_error_code() != Some(rusqlite::ErrorCode::DatabaseBusy) {
                    engine.record_local_error(LocalError::StorageSpace);
                }
                None
            }
        },
        _ => None,
    };
    if left.is_none() {
        state.returning_space = false;
        return None;
    }
    Some((started.elapsed() * 3).clamp(MIN_REST, MAX_REST))
}

#[cfg(test)]
#[path = "history_space_tests.rs"]
mod tests;
