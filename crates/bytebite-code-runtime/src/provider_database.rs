//! Reads a provider's own SQLite history without leaving anything beside it.
//! Opening a WAL database read-only creates its `-wal` and `-shm` files, and a
//! read-only connection cannot take the lock on Unix that would remove them.
use rusqlite::{Connection, OpenFlags};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Run `read` on the database at `path`. A database at rest is read as
/// immutable so SQLite never leaves `-wal`/`-shm` sidecars beside it, even
/// when `read` fails with a SQL error. If a writer creates a log or journal
/// while the immutable read runs, the read retries through that log.
pub fn read_provider_database<T>(
    path: &Path,
    read: impl Fn(&Connection) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    if let Some(mut before) = at_rest(path) {
        let Some(uri) = immutable_uri(path) else {
            return Err(rusqlite::Error::InvalidPath(path.to_path_buf()));
        };
        for attempt in 0..2 {
            let outcome = Connection::open_with_flags(
                &uri,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
            )
            .and_then(|db| read(&db));
            match at_rest(path) {
                Some(after) if after == before => return outcome,
                Some(after) if attempt == 0 => {
                    // The file changed (e.g. finished checkpointing) while still
                    // at rest; retry once immutably instead of creating sidecars.
                    before = after;
                }
                Some(_) => {
                    return Err(rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
                        Some("provider database changed during immutable read".into()),
                    ));
                }
                None => break,
            }
        }
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::ZERO)?;
    read(&db)
}

/// The file's identity while no log or journal shows a writer or pending pages.
fn at_rest(path: &Path) -> Option<(SystemTime, u64)> {
    let pending = ["-wal", "-journal"].iter().any(|suffix| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        // An unreadable answer counts as pending, never as absent.
        !matches!(PathBuf::from(name).try_exists(), Ok(false))
    });
    let file = path.metadata().ok()?;
    (!pending).then_some((file.modified().ok()?, file.len()))
}

fn immutable_uri(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    let path = if std::path::MAIN_SEPARATOR == '\\' {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    let mut uri = String::from("file://");
    if !path.starts_with('/') {
        uri.push('/');
    }
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' => {
                uri.push(byte.into())
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri.push_str("?immutable=1");
    Some(uri)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(db: &Connection) -> rusqlite::Result<i64> {
        db.query_row("SELECT sum(n) FROM requests", [], |row| row.get(0))
    }

    fn files(root: &Path) -> usize {
        root.read_dir().unwrap().count()
    }

    fn wal_database(path: &Path) -> Connection {
        let db = Connection::open(path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL; CREATE TABLE requests(n INTEGER); INSERT INTO requests VALUES (1);",
        )
        .unwrap();
        db
    }

    #[test]
    fn reading_a_closed_wal_database_leaves_its_folder_unchanged() {
        let root = tempfile::tempdir().unwrap();
        // Characters a URI would otherwise treat as an escape or a fragment.
        let path = root.path().join("a b%20#ç.db");
        drop(wal_database(&path));
        assert_eq!(files(root.path()), 1);
        assert_eq!(read_provider_database(&path, total).unwrap(), 1);
        assert_eq!(files(root.path()), 1);
    }

    #[test]
    fn requests_still_in_the_log_of_a_running_provider_are_read() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("open.db");
        let writer = wal_database(&path);
        writer
            .execute("INSERT INTO requests VALUES (2)", [])
            .unwrap();
        assert_eq!(read_provider_database(&path, total).unwrap(), 3);
    }

    #[test]
    fn a_sql_error_on_a_closed_wal_database_leaves_no_sidecars() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("legacy.db");
        drop(wal_database(&path));
        assert_eq!(files(root.path()), 1);
        let result: rusqlite::Result<i64> = read_provider_database(&path, |db| {
            db.query_row("SELECT count(*) FROM missing_table", [], |row| row.get(0))
        });
        assert!(result.is_err());
        assert_eq!(files(root.path()), 1);
    }

    #[test]
    fn a_writer_that_arrives_during_the_read_is_not_missed() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("late.db");
        drop(wal_database(&path));
        let writer = std::cell::RefCell::new(None);
        let read = read_provider_database(&path, |db| {
            let seen = total(db)?;
            writer.borrow_mut().get_or_insert_with(|| {
                let late = Connection::open(&path).unwrap();
                late.execute("INSERT INTO requests VALUES (2)", []).unwrap();
                late
            });
            Ok(seen)
        });
        assert_eq!(read.unwrap(), 3);
    }
}
