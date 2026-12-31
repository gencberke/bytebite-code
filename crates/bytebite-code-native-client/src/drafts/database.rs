//! A crash during the first schema transaction must never leave a live,
//! unrecognizable composer. Only publish a closed, standalone SQLite database.
use super::{attachments, error};
use bytebite_code_contracts::path_spelling::canonical;
use rusqlite::{Connection, OpenFlags};
use std::{fs, io, path::Path};

const NAME: &str = "composer.sqlite3";

fn connect(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(error)
}

pub(super) fn open(directory: &Path) -> Result<Connection, String> {
    fs::create_dir_all(directory).map_err(error)?;
    let directory = canonical(directory).map_err(error)?;
    if !attachments::database_exists(&directory)? {
        let staging = stage(&directory)?;
        // The profile lock excludes other app writers. Check for orphan sidecars
        // again before publishing and never replace a competing database.
        if attachments::database_exists(&directory)? {
            return Err("The composer database changed during setup.".into());
        }
        publish(&staging.path().join(NAME), &directory.join(NAME)).map_err(error)?;
        #[cfg(unix)]
        fs::File::open(&directory)
            .and_then(|dir| dir.sync_all())
            .map_err(error)?;
    }
    let db = connect(&directory.join(NAME))?;
    // These settings belong to the live connection. The staging writer is
    // closed before publication. An edit must not wait out another writer
    // on the window thread: report failure and keep the editor for retry.
    db.busy_timeout(std::time::Duration::ZERO).map_err(error)?;
    db.pragma_update(None, "synchronous", "FULL")
        .map_err(error)?;
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(error)?;
    if version != 1 {
        return Err("Unsupported composer database version.".into());
    }
    db.prepare("SELECT scope, target, draft, attempts FROM composer LIMIT 0")
        .map_err(error)?;
    // One log append per edit instead of a journal file and three syncs. An
    // edit is as durable in either mode, so a busy database keeps its own.
    #[cfg(feature = "acceptance")]
    let log = std::env::var_os("BYTEBITE_CODE_TEST_READ_LOCK").is_none();
    #[cfg(not(feature = "acceptance"))]
    let log = true;
    let _ = db.pragma_update_and_check(
        None,
        "journal_mode",
        if log { "WAL" } else { "DELETE" },
        |_| Ok(()),
    );
    Ok(db)
}

/// A v1 writer can still edit the same profile after a history restore.
/// Such an edit, including a receipt-only change, revokes stale cleanup
/// authority. Paired edits advance the counter in their existing write.
pub(super) fn prepare_recovery(tx: &rusqlite::Transaction<'_>) -> Result<(), String> {
    let installed: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('composer') WHERE name='paired_edit')",
            [],
            |row| row.get(0),
        )
        .map_err(error)?;
    if !installed {
        tx.execute_batch("ALTER TABLE composer ADD COLUMN paired_edit INTEGER NOT NULL DEFAULT 0;")
            .map_err(error)?;
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS local_history_epoch(
            id INTEGER PRIMARY KEY CHECK(id=1), epoch TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS local_unpaired_edits(
            target TEXT PRIMARY KEY NOT NULL
        ) WITHOUT ROWID;
        DROP TRIGGER IF EXISTS unpaired_insert;
        DROP TRIGGER IF EXISTS unpaired_edit;
        CREATE TRIGGER IF NOT EXISTS local_unpaired_insert AFTER INSERT ON composer
        WHEN NEW.scope='' AND NEW.paired_edit=0
        BEGIN
            INSERT INTO local_unpaired_edits(target)
            SELECT NEW.target WHERE NOT EXISTS(
                SELECT 1 FROM local_unpaired_edits WHERE target=NEW.target
            );
        END;
        CREATE TRIGGER IF NOT EXISTS local_unpaired_edit AFTER UPDATE OF draft,attempts ON composer
        WHEN NEW.scope='' AND NEW.paired_edit=OLD.paired_edit
        BEGIN
            INSERT INTO local_unpaired_edits(target)
            SELECT NEW.target WHERE NOT EXISTS(
                SELECT 1 FROM local_unpaired_edits WHERE target=NEW.target
            );
        END;",
    )
    .map_err(error)
}

fn staging_file(directory: &Path) -> Result<tempfile::TempDir, String> {
    let staging = tempfile::Builder::new()
        .prefix(".composer-")
        .tempdir_in(directory)
        .map_err(error)?;
    let path = staging.path().join(NAME);
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    drop(options.open(&path).map_err(error)?);
    Ok(staging)
}

fn stage(directory: &Path) -> Result<tempfile::TempDir, String> {
    let staging = staging_file(directory)?;
    let path = staging.path().join(NAME);
    let db = connect(&path)?;
    db.execute_batch(
        "PRAGMA journal_mode=DELETE;
         PRAGMA synchronous=FULL;
         BEGIN IMMEDIATE;
         CREATE TABLE composer (
            scope TEXT NOT NULL, target TEXT NOT NULL,
            draft TEXT NOT NULL, attempts TEXT NOT NULL DEFAULT '[]',
            PRIMARY KEY (scope, target)
         ) WITHOUT ROWID;
         PRAGMA user_version = 1;
         COMMIT;",
    )
    .map_err(error)?;
    db.close().map_err(|(_, e)| error(e))?;
    // Use the startup reader itself to verify the committed schema and integrity.
    attachments::retained(staging.path())?;
    for suffix in ["-wal", "-shm", "-journal"] {
        if staging
            .path()
            .join(format!("{NAME}{suffix}"))
            .try_exists()
            .map_err(error)?
        {
            return Err("The new composer database still needs recovery files.".into());
        }
    }
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.sync_all())
        .map_err(error)?;
    Ok(staging)
}

// Do not emulate exclusive rename with link + unlink. A crash between those
// calls would leave a two-link composer, rejected by the startup owner check.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn publish(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: Both NUL-terminated paths stay alive for the entire call.
    #[cfg(target_os = "linux")]
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    #[cfg(target_os = "macos")]
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn publish(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW},
        core::PCWSTR,
    };
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let from = wide(&fs::canonicalize(from)?);
    let to = wide(&fs::canonicalize(to.parent().unwrap())?.join(NAME));
    // SAFETY: The UTF-16 buffers are terminated and retained until return.
    // No REPLACE_EXISTING or COPY_ALLOWED: this must be a same-volume move.
    unsafe {
        MoveFileExW(
            PCWSTR(from.as_ptr()),
            PCWSTR(to.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafts::{Draft, DraftStore, LOCAL, draft_key};
    use std::time::{Duration, Instant};

    #[test]
    fn interrupted_first_schema_never_becomes_the_live_composer() {
        let root = tempfile::tempdir().unwrap();
        let directory = canonical(root.path()).unwrap();
        let path = directory.join(NAME);
        // Leave the actual staging directory behind, as on termination before
        // publication. Neither an unfinished schema nor its journal is live.
        let interrupted = staging_file(&directory).unwrap();
        fs::write(
            interrupted.path().join("composer.sqlite3-journal"),
            b"partial",
        )
        .unwrap();
        assert!(!path.exists());
        assert!(attachments::retained(&directory).unwrap().is_empty());
        let ready = stage(&directory).unwrap();
        assert!(!path.exists());
        drop(DraftStore::open(&directory).unwrap());
        assert!(attachments::retained(&directory).unwrap().is_empty());
        let before = fs::read(&path).unwrap();
        assert!(publish(&ready.path().join(NAME), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(ready.path().join(NAME).exists());
        assert_eq!(
            fs::metadata(interrupted.path().join(NAME)).unwrap().len(),
            0
        );
        drop(DraftStore::open(&directory).unwrap());
    }

    #[test]
    fn opening_never_adopts_unknown_databases_or_orphan_recovery_files() {
        for name in [
            NAME,
            "composer.sqlite3-journal",
            "composer.sqlite3-wal",
            "composer.sqlite3-shm",
        ] {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join(name);
            fs::write(&path, []).unwrap();
            assert!(DraftStore::open(root.path()).is_err());
            assert!(attachments::retained(root.path()).is_err());
            assert_eq!(fs::metadata(&path).unwrap().len(), 0);
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        }
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(NAME);
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE unrelated(data TEXT);")
            .unwrap();
        let original = fs::read(&path).unwrap();
        assert!(DraftStore::open(root.path()).is_err());
        assert!(attachments::retained(root.path()).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
    }

    #[test]
    fn edit_contention_fails_promptly_without_weakening_durability_or_losing_the_saved_text() {
        let dir = tempfile::tempdir().unwrap();
        let key = draft_key("new");
        let original = Draft {
            text: "keep".into(),
            ..Draft::default()
        };
        let revised = Draft {
            text: "keep typing".into(),
            ..Draft::default()
        };
        let store = DraftStore::open(dir.path()).unwrap();
        store.save(LOCAL, &key, &original).unwrap();
        let db = &store.db;
        let durability: i64 = db
            .query_row("PRAGMA synchronous", [], |row| row.get(0))
            .unwrap();
        assert!(durability >= 2, "a full sync is required for a saved edit");
        let journal: String = db
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal, "wal", "an edit rewrites the journal and the page");
        let other = Connection::open(dir.path().join(super::NAME)).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        let start = Instant::now();
        assert!(store.save(LOCAL, &key, &revised).is_err());
        let elapsed = start.elapsed();
        other.execute_batch("ROLLBACK").unwrap();
        assert_eq!(store.composer(LOCAL, &key).unwrap().0, original);
        store.save(LOCAL, &key, &revised).unwrap();
        drop(store);
        let reopened = DraftStore::open(dir.path()).unwrap();
        assert_eq!(reopened.composer(LOCAL, &key).unwrap().0, revised);
        assert!(
            elapsed < Duration::from_secs(1),
            "editor blocked on a competing writer for {elapsed:?}"
        );
    }
}
