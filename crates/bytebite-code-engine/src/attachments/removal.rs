//! Committed removals outlive the process. Never infer ownership from a directory scan.
use super::{disk_path, saved_metadata};
use rusqlite::{Connection, Transaction, params};
use std::{fs::File, io, path::Path};

const BATCH: usize = 64;

fn target(id: &str, raw: &str) -> Option<(String, u64)> {
    let uuid = uuid::Uuid::parse_str(id).ok()?;
    if raw.len() > 2048 || uuid.get_version_num() != 4 || uuid.to_string() != id {
        return None;
    }
    let attachment = saved_metadata(id, raw).ok()?;
    let name = &attachment.name;
    if !crate::attachment_content::valid_name(name) {
        return None;
    }
    let path = disk_path(Path::new(""), id, name);
    Some((path.to_str()?.to_owned(), u64::from(attachment.size_bytes)))
}

// An older client can still open the store. Only the writer which actually
// removed an owner knows that this particular copy may be deleted.
pub(crate) fn initialize(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS attachment_removals (
            id TEXT PRIMARY KEY NOT NULL, metadata TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS attachment_removals_attempts ON attachment_removals(attempts);",
    ).map_err(|error| error.to_string())
}

pub(crate) fn record(tx: &Transaction<'_>, removed: &[(String, String)]) -> Result<(), String> {
    if removed.is_empty() {
        return Ok(());
    }
    let mut insert = tx
        .prepare(
            "INSERT INTO attachment_removals(id,metadata)
             SELECT ?1,?2 WHERE NOT EXISTS (SELECT 1 FROM message_attachments WHERE id=?1)
             ON CONFLICT(id) DO NOTHING",
        )
        .map_err(|error| error.to_string())?;
    for (id, raw) in removed {
        if target(id, raw).is_some() {
            insert
                .execute(params![id, raw])
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

// Cleanup cannot turn a committed command into a refusal or prevent startup.
// A lost acknowledgement after unlink is harmless: the next pass sees NotFound.
pub(crate) fn retry(db: &Connection, directory: &Path, removed: usize) {
    // A temporarily unavailable root blocks all entries equally. Preserve
    // their order and avoid rewriting every retry counter on each launch.
    if !directory.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return;
    }
    // Allow one bounded recovery pass plus enough slots for the current
    // deletion. A large Session should not take many launches to release.
    for _ in 0..removed.div_ceil(BATCH).max(1) {
        if !matches!(retry_batch(db, directory), Ok(BATCH)) {
            break;
        }
    }
}

fn retry_batch(db: &Connection, directory: &Path) -> rusqlite::Result<usize> {
    let tx = db.unchecked_transaction()?;
    let rows = {
        let mut query = tx.prepare(
            "SELECT r.rowid, r.id, r.metadata,
                EXISTS(SELECT 1 FROM message_attachments WHERE id=r.id)
             FROM attachment_removals r ORDER BY r.attempts,r.rowid LIMIT ?1",
        )?;
        query
            .query_map([BATCH as i64], |row| {
                // A live owner cancels an old intent. Never guess a fallback
                // filename or copy unbounded metadata from a damaged row.
                let candidate = match (row.get_ref(1)?.as_str(), row.get_ref(2)?.as_str()) {
                    (Ok(id), Ok(raw)) if !row.get::<_, bool>(3)? => target(id, raw),
                    _ => None,
                };
                Ok((row.get::<_, i64>(0)?, candidate))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let count = rows.len();
    if count == 0 {
        return Ok(0);
    }
    #[cfg(unix)]
    let Ok(ref directory) = super::publication::root(directory) else {
        return Ok(0);
    };
    let mut outcomes = Vec::with_capacity(count);
    for (row, candidate) in rows {
        let outcome = match candidate {
            None => Ok(false),
            Some((name, size)) => match remove(directory, &name, size) {
                // A previous launch may have unlinked but failed to sync.
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
                result => result,
            },
        };
        outcomes.push((row, outcome));
    }
    // Persist all unlinks under the same held directory before forgetting
    // any intent. No SQLite write lock is held during the filesystem work.
    #[cfg(unix)]
    if outcomes
        .iter()
        .any(|(_, result)| matches!(result, Ok(true)))
        && directory.sync_all().is_err()
    {
        return Ok(0);
    }
    for (row, outcome) in outcomes {
        if outcome.is_err() {
            // Rotate a blocked entry behind untried work instead of starving the queue.
            tx.execute(
                "UPDATE attachment_removals SET attempts=attempts+1 WHERE rowid=?1",
                [row],
            )?;
        } else {
            tx.execute("DELETE FROM attachment_removals WHERE rowid=?1", [row])?;
        }
    }
    tx.commit()?;
    Ok(count)
}

#[cfg(unix)]
fn remove(root: &File, name: &str, size: u64) -> io::Result<bool> {
    use rustix::fs::{AtFlags, Mode, OFlags, openat, unlinkat};
    use std::os::unix::fs::MetadataExt;
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let file = File::from(openat(root, name, flags | OFlags::NONBLOCK, Mode::empty())?);
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // The private UUID name identifies the copy. Refuse a changed size
    // or another hard link, even when the name still matches.
    if metadata.nlink() != 1 || metadata.len() != size {
        return Ok(false);
    }
    unlinkat(root, name, AtFlags::empty())?;
    Ok(true)
}

#[cfg(windows)]
fn remove(directory: &Path, name: &str, size: u64) -> io::Result<bool> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FileDispositionInfo,
        GetFileInformationByHandle, SetFileInformationByHandle,
    };
    let _root = super::hold_directory(directory).ok_or(io::ErrorKind::PermissionDenied)?;
    let file = File::options()
        .access_mode(FILE_READ_ATTRIBUTES | DELETE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(directory.join(name))?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // The file owns the handle and the output structure lives through the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let metadata = file.metadata()?;
    if !metadata.is_file() || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if info.nNumberOfLinks != 1 || metadata.len() != size {
        return Ok(false);
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // Mark the checked handle, never reopen a name that might have changed.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            std::ptr::from_ref(&disposition).cast(),
            std::mem::size_of_val(&disposition) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(true)
}
