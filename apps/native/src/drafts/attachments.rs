//! At native startup the engine has not yet reclaimed abandoned draft files.
//! Read only the local composer's durable owners. A partial list is unsafe:
//! any failure must stop startup before the engine decides what to reclaim.
use super::{Attempt, Draft, LOCAL, Submission, target};
use rusqlite::{Connection, OpenFlags};
use std::{collections::HashSet, fs, io::ErrorKind, path::Path, time::Duration};

const UNAVAILABLE: &str =
    "Could not verify saved draft attachments. Startup stopped to protect your drafts.";

type Owners = HashSet<(Option<String>, String)>;

fn regular(path: &Path) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(UNAVAILABLE.into()),
    };
    if !meta.is_file() {
        return Err(UNAVAILABLE.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(UNAVAILABLE.into());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return Err(UNAVAILABLE.into());
        }
    }
    Ok(true)
}

pub(super) fn database_exists(directory: &Path) -> Result<bool, String> {
    let path = directory.join("composer.sqlite3");
    let exists = regular(&path)?;
    for suffix in ["-journal", "-wal", "-shm"] {
        if regular(&directory.join(format!("composer.sqlite3{suffix}")))? && !exists {
            return Err(UNAVAILABLE.into());
        }
    }
    // An existing empty file has no trustworthy ownership or schema. Do not
    // hand it to SQLite, even when it has associated recovery files.
    if exists && fs::symlink_metadata(path).map_err(|_| UNAVAILABLE)?.len() == 0 {
        return Err(UNAVAILABLE.into());
    }
    Ok(exists)
}

fn retain(owners: &mut Owners, session: Option<&str>, ids: &[String]) -> Result<(), String> {
    for id in ids {
        if id.is_empty() || id.contains('\0') {
            return Err(UNAVAILABLE.into());
        }
        owners.insert((session.map(str::to_owned), id.clone()));
    }
    Ok(())
}

/// Called with the candidate profile lock held, before opening the engine.
/// Never initialize/migrate the composer, dispatch a message or open a file
/// named in a draft. Only absence of the database means a fresh profile.
pub fn retained(directory: &Path) -> Result<HashSet<(Option<String>, String)>, String> {
    match fs::symlink_metadata(directory) {
        Ok(meta) if meta.is_dir() => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(HashSet::new()),
        _ => return Err(UNAVAILABLE.into()),
    }
    let directory =
        bytebite_code_contracts::path_spelling::canonical(directory).map_err(|_| UNAVAILABLE)?;
    let path = directory.join("composer.sqlite3");
    let exists = database_exists(&directory)?;
    if !exists {
        return Ok(HashSet::new());
    }
    // SQLite needs a writable handle to roll back an interrupted transaction.
    // Do not create a missing database. Our own statements remain query-only.
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| UNAVAILABLE)?;
    db.busy_timeout(Duration::ZERO).map_err(|_| UNAVAILABLE)?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; BEGIN DEFERRED;")
        .map_err(|_| UNAVAILABLE)?;
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|_| UNAVAILABLE)?;
    let table: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema
            WHERE type='table' AND name='composer' AND rootpage>0)",
            [],
            |row| row.get(0),
        )
        .map_err(|_| UNAVAILABLE)?;
    if version != 1 || !table {
        return Err(UNAVAILABLE.into());
    }
    let check: String = db
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|_| UNAVAILABLE)?;
    if check != "ok" {
        return Err(UNAVAILABLE.into());
    }
    let mut owners = HashSet::new();
    let mut query = db
        .prepare(
            "SELECT target,draft,attempts,json_type(draft,'$.attachmentIds')
            FROM composer WHERE scope COLLATE BINARY=?1",
        )
        .map_err(|_| UNAVAILABLE)?;
    let mut rows = query.query([LOCAL]).map_err(|_| UNAVAILABLE)?;
    while let Some(row) = rows.next().map_err(|_| UNAVAILABLE)? {
        // Draft defaults are useful in the editor. Here a missing field
        // must not silently authorize deletion of every saved attachment.
        if row.get::<_, String>(3).map_err(|_| UNAVAILABLE)? != "array" {
            return Err(UNAVAILABLE.into());
        }
        let key: String = row.get(0).map_err(|_| UNAVAILABLE)?;
        let [kind, id] = target(&key).map_err(|_| UNAVAILABLE)?;
        let session = (kind == "session").then_some(id.as_str());
        let draft: String = row.get(1).map_err(|_| UNAVAILABLE)?;
        let draft: Draft = serde_json::from_str(&draft).map_err(|_| UNAVAILABLE)?;
        retain(&mut owners, session, &draft.attachment_ids)?;
        let attempts: String = row.get(2).map_err(|_| UNAVAILABLE)?;
        let attempts: Vec<Attempt> = serde_json::from_str(&attempts).map_err(|_| UNAVAILABLE)?;
        for attempt in attempts {
            let submission =
                Submission::inspect(&key, &attempt.command).map_err(|_| UNAVAILABLE)?;
            // A beta import can have distinct client and prepared ids. The
            // engine still checks each exact owner, never an id in isolation.
            if submission.files.len() != attempt.sent.attachment_ids.len() {
                return Err(UNAVAILABLE.into());
            }
            retain(&mut owners, session, &attempt.sent.attachment_ids)?;
            retain(&mut owners, session, submission.files)?;
        }
    }
    Ok(owners)
}

#[cfg(test)]
mod tests {
    use super::retained;
    use crate::drafts::{Draft, DraftStore, LOCAL, draft_key, session_key};
    use bytebite_code_contracts::{AttachedMessageTarget, Command};
    use std::{collections::HashSet, fs};
    use tempfile::tempdir;

    #[test]
    fn protects_local_drafts_and_the_original_pending_send_after_edits() {
        let directory = tempdir().unwrap();
        let store = DraftStore::open(directory.path()).unwrap();
        let files = |id: &str| Draft {
            attachment_ids: vec![id.into()],
            ..Draft::default()
        };
        let key = session_key("source");
        store
            .save(LOCAL, &draft_key("new"), &files("new-file"))
            .unwrap();
        store.save("remote", &key, &files("remote-only")).unwrap();
        store.save(LOCAL, &key, &files("in-flight")).unwrap();
        store
            .prepare(
                LOCAL,
                &key,
                Command::SubmitAttachedMessage {
                    command_id: "original".into(),
                    target: AttachedMessageTarget::Session {
                        session_id: "source".into(),
                    },
                    text: String::new(),
                    attachment_ids: vec!["in-flight".into()],
                    skills: None,
                },
            )
            .unwrap();
        store.save(LOCAL, &key, &files("edited")).unwrap();
        drop(store);
        let before = fs::read(directory.path().join("composer.sqlite3")).unwrap();
        assert_eq!(
            retained(directory.path()).unwrap(),
            HashSet::from([
                (None, "new-file".into()),
                (Some("source".into()), "edited".into()),
                (Some("source".into()), "in-flight".into()),
            ])
        );
        assert_eq!(
            fs::read(directory.path().join("composer.sqlite3")).unwrap(),
            before
        );
        let store = DraftStore::open(directory.path()).unwrap();
        assert!(store.retry(LOCAL, &key, false).unwrap().is_none());
        assert_eq!(store.pending(LOCAL, &key).unwrap()[0].id(), "original");
        store.discard_session(LOCAL, "source").unwrap();
        assert_eq!(
            retained(directory.path()).unwrap(),
            HashSet::from([(None, "new-file".into())])
        );
    }

    #[test]
    fn new_profiles_stay_empty_and_unreadable_profiles_fail_closed() {
        let directory = tempdir().unwrap();
        assert!(retained(directory.path()).unwrap().is_empty());
        assert_eq!(directory.path().read_dir().unwrap().count(), 0);
        let path = directory.path().join("composer.sqlite3");
        fs::write(&path, b"not a database").unwrap();
        assert!(retained(directory.path()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"not a database");
    }

    #[test]
    fn invalid_local_delivery_aborts_instead_of_returning_a_partial_set() {
        let directory = tempdir().unwrap();
        let store = DraftStore::open(directory.path()).unwrap();
        let key = session_key("active");
        store
            .save(
                LOCAL,
                &key,
                &Draft {
                    attachment_ids: vec!["keep".into()],
                    ..Default::default()
                },
            )
            .unwrap();
        store
            .db
            .execute(
                "UPDATE composer SET attempts='broken' WHERE scope=?1",
                [LOCAL],
            )
            .unwrap();
        assert!(retained(directory.path()).is_err());
        store
            .db
            .execute(
                "UPDATE composer SET attempts='[]', draft='{}' WHERE scope=?1",
                [LOCAL],
            )
            .unwrap();
        assert!(retained(directory.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn never_reads_a_redirected_composer() {
        let outside = tempdir().unwrap();
        let directory = tempdir().unwrap();
        drop(DraftStore::open(outside.path()).unwrap());
        std::os::unix::fs::symlink(
            outside.path().join("composer.sqlite3"),
            directory.path().join("composer.sqlite3"),
        )
        .unwrap();
        assert!(retained(directory.path()).is_err());
    }
}
