//! The grant identifies the remote workspace across restarts. The current
//! store epoch still fences live commands, but is deliberately absent from
//! the durable address. Only an intent ID, never a replayable command, survives.
use super::{Directory, Peer, RemoteClientStatus};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

#[derive(Clone, PartialEq, Eq)]
pub struct DraftKey {
    pub peer: Peer,
    pub epoch: String,
    pub session: String,
    pub starting: bool,
}

impl DraftKey {
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_key() -> Self {
        Self {
            peer: super::devices::test_peer(),
            epoch: "old".into(),
            session: "session".into(),
            starting: false,
        }
    }

    pub(super) fn address(&self) -> String {
        let p = &self.peer;
        serde_json::json!([
            p.origin,
            p.account_id,
            p.host_id,
            p.client_id,
            p.grant_id,
            self.session,
            self.starting
        ])
        .to_string()
    }
}

impl Directory {
    fn owns_removed(&self, address: &str, pending: Option<&str>) -> bool {
        let original = pending
            .filter(|id| !id.is_empty())
            .and_then(|id| address.strip_suffix(&format!("/{id}")))
            .unwrap_or(address);
        type Address = (String, String, String, String, String, String, bool);
        let Ok(parts) = serde_json::from_str::<Address>(original) else {
            return false;
        };
        // Match only canonical addresses written by DraftKey::address.
        parts.0 == self.origin
            && parts.1 == self.account
            && parts.3 == self.client
            && !parts.5.trim().is_empty()
            && serde_json::to_string(&parts).is_ok_and(|encoded| encoded == original)
            && self.removed.contains(&(parts.2, parts.4))
    }
}

#[derive(Clone, Default)]
pub struct Draft {
    pub text: String,
    pub pending: Option<String>,
    // Random identity only. Paths, names, content and hashes stay in memory.
    pub attachment_set: Option<String>,
    pub template_revision: Option<String>,
}

impl Draft {
    pub fn sync_revision(&mut self, starting: bool, revision: Option<&str>) {
        if self.text.is_empty() && self.attachment_set.is_none() {
            if super::Choice::read(self.template_revision.as_deref()).is_none() {
                self.template_revision = None;
            }
        } else if starting && self.template_revision.is_none() {
            self.template_revision = revision.map(str::to_owned);
        }
    }
}

const STORAGE: &str = "Remote drafts could not be saved or verified. Sending is blocked. Check local storage and reopen the session.";

#[derive(Clone)]
pub(super) struct Drafts {
    database: Option<Arc<Mutex<Connection>>>,
    pub(super) directory: tokio::sync::watch::Sender<Option<Directory>>,
}

impl Drafts {
    pub(super) fn open(directory: &Path) -> Self {
        // Resolve platform directory aliases (e.g. /var on macOS) before
        // applying NOFOLLOW to the database and all remaining components.
        let open = |directory: &Path| -> rusqlite::Result<Connection> {
            let db = Connection::open_with_flags(
                directory.join("remote-composer.sqlite3"),
                OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
            )?;
            db.busy_timeout(Duration::ZERO)?;
            db.execute_batch(
                // The same durability as deleting the journal, without a new
                // file for every edit.
                "PRAGMA journal_mode=TRUNCATE;
                PRAGMA synchronous=FULL;
                PRAGMA secure_delete=ON;
                CREATE TABLE IF NOT EXISTS remote_forks(
                    address TEXT NOT NULL,
                    turn_id TEXT NOT NULL,
                    intent TEXT NOT NULL,
                    revision TEXT NOT NULL,
                    PRIMARY KEY(address,turn_id),
                    UNIQUE(intent)
                ) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS drafts(
                    address TEXT PRIMARY KEY NOT NULL,
                    body TEXT NOT NULL,
                    template_revision TEXT,
                    pending TEXT CHECK(pending IS NULL OR length(pending)>0)
                ) WITHOUT ROWID;",
            )?;
            if !db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('drafts') WHERE name='attachment_set')",[],|row|row.get::<_,bool>(0))? {
                db.execute_batch("ALTER TABLE drafts ADD COLUMN attachment_set TEXT;")?;
            }
            Ok(db)
        };
        let database = bytebite_code_contracts::path_spelling::canonical(directory)
            .ok()
            .and_then(|path| open(&path).ok())
            .map(|db| Arc::new(Mutex::new(db)));
        Self {
            database,
            directory: tokio::sync::watch::channel(None).0,
        }
    }

    pub(super) fn db(&self) -> Result<MutexGuard<'_, Connection>, &'static str> {
        self.database
            .as_ref()
            .ok_or(STORAGE)?
            .lock()
            .map_err(|_| STORAGE)
    }

    /// An inconclusive read ends listing access only. Keep ownership and
    /// pending cleanup for the next authoritative directory.
    pub(super) fn suspend_lists(&self) {
        self.directory
            .send_if_modified(|last| last.as_mut().is_some_and(Directory::suspend));
    }

    pub(super) fn reconcile(&self, status: &RemoteClientStatus) {
        let next = Directory::read(status, self.directory.borrow().as_ref());
        let Some(mut next) = next else {
            self.suspend_lists();
            return;
        };
        if next.removed.is_empty() && self.directory.borrow().as_ref() == Some(&next) {
            return;
        }
        // Publish under the same lock as draft edits and fork reservations.
        // Late input cannot recreate a revoked row.
        let mut db = self.db();
        if !next.removed.is_empty()
            && let Ok(db) = &mut db
            && Self::remove_grants(db, &next).is_ok()
        {
            next.removed.clear();
        }
        // Keep failed retirements for the next confirmed refresh. Storage
        // failure must not leave an old permission usable in memory.
        self.directory.send_replace(Some(next));
    }

    fn remove_grants(db: &mut Connection, directory: &Directory) -> rusqlite::Result<()> {
        let tx = db.transaction()?;
        let mut addresses = Vec::new();
        {
            let mut statement = tx.prepare(
                "SELECT address, pending FROM drafts
                UNION ALL SELECT DISTINCT address, NULL FROM remote_forks",
            )?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let (Ok(address), Ok(pending)) =
                    (row.get::<_, String>(0), row.get::<_, Option<String>>(1))
                else {
                    continue;
                };
                if directory.owns_removed(&address, pending.as_deref()) {
                    addresses.push(address);
                }
            }
        }
        for address in addresses {
            tx.execute("DELETE FROM remote_forks WHERE address=?1", [&address])?;
            tx.execute("DELETE FROM drafts WHERE address=?1", [address])?;
        }
        tx.commit()
    }

    pub(super) fn load(&self, key: &DraftKey) -> Result<Draft, &'static str> {
        self.db()?
            .query_row(
                "SELECT body, template_revision, pending, attachment_set FROM drafts WHERE address=?1",
                [key.address()],
                |row| {
                    Ok(Draft {
                        text: row.get(0)?,
                        template_revision: row.get(1)?,
                        pending: row.get(2)?,
                        attachment_set: row.get(3)?,
                    })
                },
            )
            .optional()
            .map(|row| row.unwrap_or_default())
            .map_err(|_| STORAGE)
    }

    pub(super) fn edit(&self, key: &DraftKey, draft: &Draft) -> Result<(), &'static str> {
        if draft.pending.is_some() {
            return Err(STORAGE);
        }
        let db = self.db()?;
        if self
            .directory
            .borrow()
            .as_ref()
            .is_some_and(|d| d.revoked(&key.peer))
        {
            return Err(STORAGE);
        }
        let changed=db.prepare_cached("INSERT INTO drafts(address,body,template_revision,attachment_set) VALUES(?1,?2,?3,?4)
            ON CONFLICT(address) DO UPDATE SET body=excluded.body,template_revision=excluded.template_revision,attachment_set=excluded.attachment_set
            WHERE drafts.pending IS NULL").and_then(|mut edit|edit.execute(params![key.address(),draft.text,draft.template_revision,draft.attachment_set])).map_err(|_|STORAGE)?;
        if changed != 1 {
            return Err(STORAGE);
        }
        Ok(())
    }

    /// Compare and reserve the reviewed bytes in one durable statement.
    /// A stale view cannot displace an unresolved send, even after a restart.
    pub(super) fn reserve(
        &self,
        key: &DraftKey,
        draft: &Draft,
        intent: &str,
    ) -> Result<(), &'static str> {
        if draft.pending.is_some()
            || (draft.text.trim().is_empty() && draft.attachment_set.is_none())
            || intent.is_empty()
        {
            return Err(STORAGE);
        }
        let changed = self
            .db()?
            .execute(
                "UPDATE drafts SET pending=?2 WHERE address=?1 AND pending IS NULL
            AND body=?3 AND template_revision IS ?4 AND attachment_set IS ?5",
                params![
                    key.address(),
                    intent,
                    draft.text,
                    draft.template_revision,
                    draft.attachment_set
                ],
            )
            .map_err(|_| STORAGE)?;
        if changed != 1 {
            return Err(STORAGE);
        }
        Ok(())
    }

    pub(super) fn settle(
        &self,
        key: &DraftKey,
        intent: &str,
        accepted: bool,
    ) -> Result<(), &'static str> {
        let sql = if accepted {
            "DELETE FROM drafts WHERE address=?1 AND pending=?2"
        } else {
            "UPDATE drafts SET pending=NULL WHERE address=?1 AND pending=?2"
        };
        let changed = self
            .db()?
            .execute(sql, params![key.address(), intent])
            .map_err(|_| STORAGE)?;
        if changed != 1 {
            return Err(STORAGE);
        }
        Ok(())
    }

    // Move the entire locked row in one statement. Only the original
    // intent's receipt can retire it. A later draft uses the normal address.
    pub(super) fn set_aside(&self, key: &DraftKey, intent: &str) -> Result<(), &'static str> {
        let address = key.address();
        let changed = self
            .db()?
            .execute(
                "UPDATE drafts SET address=?3 WHERE address=?1 AND pending=?2",
                params![address, intent, format!("{address}/{intent}")],
            )
            .map_err(|_| STORAGE)?;
        (changed == 1).then_some(()).ok_or(STORAGE)
    }

    pub(super) fn deliveries(
        &self,
        peer: &Peer,
        epoch: &str,
    ) -> Result<Vec<(DraftKey, String, bool)>, &'static str> {
        let db = self.db()?;
        let mut statement = db
            .prepare(
                "SELECT address,pending FROM drafts WHERE pending IS NOT NULL ORDER BY address",
            )
            .map_err(|_| STORAGE)?;
        let rows = statement
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|_| STORAGE)?;
        let mut list = Vec::new();
        for row in rows {
            let (address, intent) = row.map_err(|_| STORAGE)?;
            let original = address.strip_suffix(&format!("/{intent}"));
            let Ok(values) =
                serde_json::from_str::<Vec<serde_json::Value>>(original.unwrap_or(&address))
            else {
                continue;
            };
            let (Some(session), Some(starting)) = (
                values.get(5).and_then(|v| v.as_str()),
                values.get(6).and_then(|v| v.as_bool()),
            ) else {
                continue;
            };
            let key = DraftKey {
                peer: peer.clone(),
                epoch: epoch.into(),
                session: session.into(),
                starting,
            };
            if key.address() == original.unwrap_or(&address) {
                list.push((key, intent, original.is_some()));
            }
        }
        Ok(list)
    }

    /// A held message is read-only. Only the exact local grant, destination
    /// and intent can open it. The body never goes back to the transport.
    pub(super) fn held_text(&self, key: &DraftKey, intent: &str) -> Result<String, &'static str> {
        self.db()?
            .query_row(
                "SELECT body FROM drafts WHERE address=?1 AND pending=?2",
                params![format!("{}/{intent}", key.address()), intent],
                |row| row.get(0),
            )
            .map_err(|_| STORAGE)
    }

    pub(super) fn settle_aside(
        &self,
        key: &DraftKey,
        intent: &str,
        accepted: bool,
    ) -> Result<(), &'static str> {
        let address = key.address();
        let held = format!("{address}/{intent}");
        let mut db = self.db()?;
        let tx = db.transaction().map_err(|_| STORAGE)?;
        let changed = if accepted {
            tx.execute(
                "DELETE FROM drafts WHERE address=?1 AND pending=?2",
                params![held, intent],
            )
            .map_err(|_| STORAGE)?
        } else {
            // Clearing the newer editor leaves an empty row. Replace only
            // this placeholder, never another message or unresolved intent.
            tx.execute(
                "DELETE FROM drafts WHERE address=?1 AND pending IS NULL
                 AND body='' AND attachment_set IS NULL AND template_revision IS NULL",
                [&address],
            )
            .map_err(|_| STORAGE)?;
            tx.execute(
                "UPDATE drafts SET address=?3,pending=NULL WHERE address=?1 AND pending=?2",
                params![held, intent, address],
            ).map_err(|_| "The earlier draft is still in Deliveries. Finish the current draft before checking again.")?
        };
        if changed != 1 {
            return Err(STORAGE);
        }
        tx.commit().map_err(|_| STORAGE)
    }

    pub(super) fn clear(&self) -> Result<(), String> {
        // Retire in-memory access even if SQLite cannot erase the rows.
        self.directory
            .send_if_modified(|last| last.as_mut().is_some_and(Directory::sign_out));
        let mut db = self.db()?;
        let mut clear = || -> rusqlite::Result<()> {
            let tx = db.transaction()?;
            tx.execute("DELETE FROM remote_forks", [])?;
            tx.execute("DELETE FROM drafts", [])?;
            tx.commit()
        };
        clear().map_err(|_| "Remote drafts could not be cleared on this computer.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> DraftKey {
        DraftKey::test_key()
    }
    fn message() -> Draft {
        Draft {
            text: "Keep this draft".into(),
            ..Default::default()
        }
    }

    fn directory() -> RemoteClientStatus {
        serde_json::from_value(serde_json::json!({
            "available":true,"origin":"server","clientId":"client","connections":[],
            "snapshot":{
                "accountId":"account","username":"user","language":"en","theme":"system",
                "version":9,"leaseUntilMs":u64::MAX,"pending":[],
                "devices":[{"endpointId":"client","role":"client","label":"Here",
                    "online":true,"suspended":false,"lastSeenMs":0}],
                "bindings":[{"hostId":"host","clientId":"client","requestId":"grant",
                    "active":true,"scopes":["read","operate"]}]
            }
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn a_dropped_submission_can_only_be_checked_for_its_exact_durable_grant_and_slot() {
        let (remote, engine, root) = super::super::fixtures::local_account();
        let mut original = key();
        original.peer.origin = Some("server".into());
        let draft = message();
        assert!(remote.edit_composer(&original, &draft).is_err());
        remote.drafts.reconcile(&directory());
        remote.edit_composer(&original, &draft).unwrap();
        let submission = remote
            .prepare_message(&original, "revision", &draft, &[], false)
            .unwrap();
        let intent = submission.intent().unwrap().to_owned();
        drop(submission);
        assert!(
            remote
                .prepare_message(&original, "revision", &draft, &[], false)
                .is_err()
        );
        assert!(remote.check_delivery(&original, &intent, false).is_ok());
        assert!(remote.check_delivery(&original, "another", false).is_err());
        assert!(remote.check_delivery(&original, &intent, true).is_err());

        let mut other = original.clone();
        other.peer.grant_id = "replacement".into();
        assert!(remote.check_delivery(&other, &intent, false).is_err());
        assert!(remote.composer_draft(&other).is_err());
        remote.set_aside(&original, &intent).unwrap();
        assert!(remote.check_delivery(&original, &intent, false).is_err());
        assert!(remote.check_delivery(&original, &intent, true).is_ok());
        assert_eq!(remote.held_message(&original, &intent).unwrap(), draft.text);
        remote.host.shutdown();
        drop(remote);
        engine.shutdown().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sign_out_forgets_grants_and_keeps_a_late_editor_from_recreating_its_draft() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let mut original = key();
        original.peer.origin = Some("server".into());
        let status = directory();
        db.reconcile(&status);
        db.edit(&original, &message()).unwrap();
        let mut updates = db.directory.subscribe();
        assert!(updates.borrow().as_ref().unwrap().has_read_grant());
        db.clear().unwrap();
        assert!(updates.has_changed().unwrap());
        assert!(!updates.borrow_and_update().as_ref().unwrap().has_bindings());
        assert!(db.edit(&original, &message()).is_err());
        assert_eq!(db.load(&original).unwrap().text, "");
        // A new proof must be able to wake Activity even for the same account.
        db.reconcile(&status);
        assert!(updates.has_changed().unwrap());
        assert!(updates.borrow().as_ref().unwrap().has_read_grant());
        db.edit(&original, &message()).unwrap();
    }

    #[test]
    fn an_unproven_directory_hides_activity_without_revoking_parked_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let mut original = key();
        original.peer.origin = Some("server".into());
        let mut live = directory();
        live.snapshot.as_mut().unwrap().devices.push(
            serde_json::from_value(serde_json::json!({
                "endpointId":"host","role":"host","label":"There","online":true,
                "suspended":false,"lastSeenMs":0
            }))
            .unwrap(),
        );
        live.connections
            .push(bytebite_code_contracts::RemoteClientConnection {
                host_id: "host".into(),
                grant_id: "grant".into(),
                connected: true,
                ended: false,
                cursor: "current".into(),
                message: None,
                features: None,
            });
        db.edit(&original, &message()).unwrap();
        let visible = || {
            db.directory
                .borrow()
                .as_ref()
                .unwrap()
                .lists(&original.peer)
        };
        for change in [0, 1, 2, 3] {
            db.reconcile(&live);
            assert!(visible());
            let mut unknown = live.clone();
            match change {
                0 => unknown.available = false,
                1 => unknown.message = Some("Offline".into()),
                2 => unknown.snapshot = None,
                _ => unknown.client_id = None,
            }
            db.reconcile(&unknown);
            assert!(!visible());
            assert_eq!(db.load(&original).unwrap().text, message().text);
            assert!(db.edit(&original, &message()).is_ok());
        }
        db.reconcile(&live);
        db.suspend_lists();
        assert!(!visible());
        live.snapshot.as_mut().unwrap().bindings.clear();
        db.reconcile(&live);
        assert!(db.edit(&original, &message()).is_err());
        assert!(db.load(&original).unwrap().text.is_empty());
    }

    #[test]
    fn a_dropped_verified_route_is_different_from_an_offline_peer() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let mut original = key();
        original.peer.origin = Some("server".into());
        db.edit(&original, &message()).unwrap();
        let mut offline = directory();
        db.reconcile(&offline);
        offline.available = false;
        offline.snapshot = None;
        offline.message = Some("No current directory".into());
        db.reconcile(&offline);
        assert_eq!(db.load(&original).unwrap().text, message().text);

        let mut connected = directory();
        connected
            .connections
            .push(bytebite_code_contracts::RemoteClientConnection {
                host_id: "host".into(),
                grant_id: "grant".into(),
                connected: true,
                ended: false,
                cursor: "cursor".into(),
                message: None,
                features: None,
            });
        db.reconcile(&connected);
        offline.connections.clone_from(&connected.connections);
        offline.connections[0].connected = false;
        db.reconcile(&offline);
        assert_eq!(db.load(&original).unwrap().text, message().text);
        offline.connections.clear();
        offline.origin = Some("other".into());
        db.reconcile(&offline);
        assert_eq!(db.load(&original).unwrap().text, message().text);
        offline.origin = Some("server".into());
        db.db()
            .unwrap()
            .execute_batch("PRAGMA query_only=ON;")
            .unwrap();
        db.reconcile(&offline);
        assert_eq!(db.load(&original).unwrap().text, message().text);
        assert!(db.edit(&original, &message()).is_err());
        db.db()
            .unwrap()
            .execute_batch("PRAGMA query_only=OFF;")
            .unwrap();
        db.reconcile(&offline);
        assert!(db.load(&original).unwrap().text.is_empty());
        assert!(db.edit(&original, &message()).is_err());
    }

    #[test]
    fn confirmed_removal_clears_only_the_previous_grant_including_held_deliveries() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let mut original = key();
        original.peer.origin = Some("server".into());
        original.session = "quoted / \"session".into();
        let mut start = original.clone();
        start.starting = true;
        let mut replacement = original.clone();
        replacement.peer.grant_id.push('2');
        let mut other = original.clone();
        other.peer.account_id.push('2');
        for key in [&original, &start, &replacement, &other] {
            db.edit(key, &message()).unwrap();
        }
        let old_fork = db.reserve_fork(&original, "turn", "old").unwrap();
        let other_fork = db.reserve_fork(&other, "turn", "old").unwrap();
        db.reserve(&original, &message(), "intent").unwrap();
        db.set_aside(&original, "intent").unwrap();
        db.edit(&original, &message()).unwrap();
        let malformed = format!("{}/wrong", original.address());
        db.db()
            .unwrap()
            .execute(
                "INSERT INTO drafts(address,body,pending) VALUES(?1,'unknown','unrelated')",
                [&malformed],
            )
            .unwrap();

        let mut status = directory();
        db.reconcile(&status);
        let snapshot = status.snapshot.as_mut().unwrap();
        snapshot.bindings[0].request_id.push('2');
        snapshot.version -= 1;
        db.reconcile(&status);
        assert!(db.edit(&original, &message()).is_err());
        let reopened = Drafts::open(dir.path());
        assert!(reopened.load(&original).unwrap().text.is_empty());
        assert!(reopened.load(&start).unwrap().text.is_empty());
        assert!(reopened.held_text(&original, "intent").is_err());
        assert!(db.reserve_fork(&original, "turn", "late").is_err());
        assert!(reopened.finish_fork(&original, "turn", &old_fork).is_err());
        reopened.finish_fork(&other, "turn", &other_fork).unwrap();
        assert_eq!(reopened.load(&replacement).unwrap().text, message().text);
        assert_eq!(reopened.load(&other).unwrap().text, message().text);
        assert_eq!(
            reopened
                .db()
                .unwrap()
                .query_row(
                    "SELECT body FROM drafts WHERE address=?1",
                    [&malformed],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "unknown"
        );
    }

    #[test]
    fn missing_or_unrelated_evidence_never_retires_a_draft_and_failed_cleanup_retries() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let mut original = key();
        original.peer.origin = Some("server".into());
        db.edit(&original, &message()).unwrap();
        let mut absent = directory();
        absent.snapshot.as_mut().unwrap().bindings.clear();
        db.reconcile(&absent);
        let changes: [fn(&mut RemoteClientStatus); 7] = [
            |s| s.available = false,
            |s| s.message = Some("connection lost".into()),
            |s| s.snapshot = None,
            |s| s.snapshot.as_mut().unwrap().devices.clear(),
            |s| s.snapshot.as_mut().unwrap().account_id.push('2'),
            |s| s.origin = Some("other".into()),
            |s| s.client_id = None,
        ];
        for change in changes {
            db.reconcile(&directory());
            let mut status = absent.clone();
            change(&mut status);
            db.reconcile(&status);
            assert_eq!(db.load(&original).unwrap().text, message().text);
        }
        let mut offline = directory();
        offline.snapshot.as_mut().unwrap().bindings[0].active = false;
        db.reconcile(&offline);
        assert!(db.edit(&original, &message()).is_ok());
        let mut reduced = directory();
        reduced.snapshot.as_mut().unwrap().bindings[0].scopes.pop();
        db.reconcile(&reduced);
        assert!(db.edit(&original, &message()).is_err());
        assert_eq!(db.load(&original).unwrap().text, message().text);
        db.db()
            .unwrap()
            .execute_batch("PRAGMA query_only=ON;")
            .unwrap();
        db.reconcile(&absent);
        assert_eq!(db.load(&original).unwrap().text, message().text);
        db.db()
            .unwrap()
            .execute_batch("PRAGMA query_only=OFF;")
            .unwrap();
        db.reconcile(&absent);
        assert!(db.load(&original).unwrap().text.is_empty());
    }

    #[test]
    fn restart_keeps_the_original_intent_until_its_own_receipt_arrives() {
        let dir = tempfile::tempdir().unwrap();
        let mut key = key();
        let draft = message();
        {
            let db = Drafts::open(dir.path());
            db.edit(&key, &draft).unwrap();
            db.reserve(&key, &draft, "first").unwrap();
        }
        key.epoch = "new".into();
        let db = Drafts::open(dir.path());
        assert_eq!(db.load(&key).unwrap().pending.as_deref(), Some("first"));
        assert!(db.edit(&key, &Draft::default()).is_err());
        assert!(db.reserve(&key, &draft, "second").is_err());
        assert!(db.settle(&key, "other", true).is_err());
        db.settle(&key, "first", false).unwrap();
        assert_eq!(db.load(&key).unwrap().text, draft.text);
        db.reserve(&key, &draft, "second").unwrap();
        db.settle(&key, "second", true).unwrap();
        assert!(Drafts::open(dir.path()).load(&key).unwrap().text.is_empty());
    }

    #[test]
    fn a_different_identity_or_target_never_recovers_another_draft() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let original = key();
        db.edit(&original, &message()).unwrap();
        let variants: [fn(&mut DraftKey); 7] = [
            |k| k.peer.origin = Some("another".into()),
            |k| k.peer.account_id.push('2'),
            |k| k.peer.client_id.push('2'),
            |k| k.peer.host_id.push('2'),
            |k| k.peer.grant_id.push('2'),
            |k| k.session.push('2'),
            |k| k.starting = true,
        ];
        for mutate in variants {
            let mut k = original.clone();
            mutate(&mut k);
            assert!(db.load(&k).unwrap().text.is_empty());
        }
        db.clear().unwrap();
        assert!(db.load(&original).unwrap().text.is_empty());
    }

    #[test]
    fn storage_failure_or_changed_text_prevents_admission() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let key = key();
        let draft = message();
        db.edit(&key, &draft).unwrap();
        let changed = Draft {
            text: "Changed".into(),
            ..Default::default()
        };
        assert!(db.reserve(&key, &changed, "other").is_err());
        db.db()
            .unwrap()
            .execute_batch("PRAGMA query_only=ON;")
            .unwrap();
        assert!(db.reserve(&key, &draft, "first").is_err());
        assert!(db.edit(&key, &changed).is_err());
        assert!(db.load(&key).unwrap().pending.is_none());
    }
    #[test]
    fn attachment_only_start_survives_restart_as_a_receipt_not_a_replay() {
        let dir = tempfile::tempdir().unwrap();
        let mut key = key();
        key.starting = true;
        let mut draft = Draft {
            attachment_set: Some("batch".into()),
            template_revision: Some("revision".into()),
            ..Default::default()
        };
        let db = Drafts::open(dir.path());
        db.edit(&key, &draft).unwrap();
        draft.attachment_set = Some("stale".into());
        assert!(db.reserve(&key, &draft, "wrong").is_err());
        draft.attachment_set = Some("batch".into());
        db.reserve(&key, &draft, "original").unwrap();
        drop(db);
        let db = Drafts::open(dir.path());
        let pending = db.load(&key).unwrap();
        assert_eq!(pending.pending.as_deref(), Some("original"));
        assert!(db.reserve(&key, &draft, "second").is_err());
        db.settle(&key, "original", false).unwrap();
        assert_eq!(
            db.load(&key).unwrap().attachment_set.as_deref(),
            Some("batch")
        );
    }
    #[test]
    fn held_start_is_private_and_restores_after_the_last_attachment_was_removed() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let mut key = key();
        key.starting = true;
        db.edit(&key, &message()).unwrap();
        db.reserve(&key, &message(), "held").unwrap();
        db.set_aside(&key, "held").unwrap();
        assert_eq!(db.held_text(&key, "held").unwrap(), message().text);
        let mut other = key.clone();
        other.peer.grant_id.push('x');
        assert!(db.held_text(&other, "held").is_err());
        assert!(db.held_text(&key, "wrong").is_err());
        let mut next = Draft {
            template_revision: Some("old-template".into()),
            attachment_set: Some("new-batch".into()),
            ..Default::default()
        };
        db.edit(&key, &next).unwrap();
        assert!(db.settle_aside(&key, "held", false).is_err());
        next.attachment_set = None;
        let mut explicit = next.clone();
        explicit.template_revision = Some(
            super::super::Choice {
                revision: "new".into(),
                harness: None,
                selection: bytebite_code_contracts::ModelSelection {
                    provider: "selected".into(),
                    model: "chosen".into(),
                    effort: None,
                    modes: vec![],
                },
            }
            .encode(),
        );
        explicit.sync_revision(true, Some("new"));
        db.edit(&key, &explicit).unwrap();
        assert!(db.settle_aside(&key, "held", false).is_err());
        assert_eq!(
            db.load(&key).unwrap().template_revision,
            explicit.template_revision
        );
        next.sync_revision(true, Some("old-template"));
        db.edit(&key, &next).unwrap();
        db.settle_aside(&key, "held", false).unwrap();
        assert_eq!(db.load(&key).unwrap().text, message().text);
        assert!(db.held_text(&key, "held").is_err());
    }

    #[test]
    fn an_old_receipt_can_be_checked_after_restart_without_displacing_new_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let key = key();
        db.edit(&key, &message()).unwrap();
        db.reserve(&key, &message(), "old").unwrap();
        assert!(db.set_aside(&key, "wrong").is_err());
        db.set_aside(&key, "old").unwrap();
        let new = Draft {
            text: "different".into(),
            ..Default::default()
        };
        db.edit(&key, &new).unwrap();
        db.reserve(&key, &new, "new").unwrap();
        drop(db);
        let db = Drafts::open(dir.path());
        let receipts = db.deliveries(&key.peer, "restart").unwrap();
        assert_eq!(receipts.len(), 2);
        assert!(
            receipts
                .iter()
                .any(|(k, id, held)| *held && id == "old" && k.epoch == "restart")
        );
        let mut replaced = key.peer.clone();
        replaced.grant_id.push('x');
        assert!(db.deliveries(&replaced, "restart").unwrap().is_empty());
        assert!(db.settle_aside(&key, "old", false).is_err());
        assert_eq!(db.load(&key).unwrap().pending.as_deref(), Some("new"));
        db.settle(&key, "new", true).unwrap();
        db.edit(&key, &Draft::default()).unwrap();
        db.settle_aside(&key, "old", false).unwrap();
        assert_eq!(db.load(&key).unwrap().text, message().text);
    }
}
