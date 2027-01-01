//! Lazily index completed messages. Only search workers acquire this mutex.
//! The history writer publishes changed ids and never waits for tokenization.
use super::{Engine, IndexChanges, SearchState, displays_text, matching, proceed, readable};
use crate::history_store::MESSAGE_ITEMS;
use bytebite_code_contracts::{HistoryItem, HistoryTextRef, HistoryTextWindow};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashSet, sync::Mutex};

const INDEX_ERROR: &str = "Could not search saved messages";
const HISTORY_ERROR: &str = "Could not read saved messages";
const BATCH_SIZE: usize = 32;

#[derive(Default)]
pub(crate) struct MessageIndex(Mutex<Option<Index>>);

struct Index {
    db: Connection,
    sessions: HashSet<String>,
}

pub(super) struct IndexedMessage {
    pub(super) row: i64,
    pub(super) id: String,
    pub(super) session_id: String,
}

impl MessageIndex {
    pub(super) fn candidates(
        &self,
        engine: &Engine,
        terms: &matching::Terms,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(u32, Vec<IndexedMessage>), String> {
        let mut cache = self.0.lock().map_err(|_| INDEX_ERROR)?;
        // The query can have been replaced while another search held the index.
        proceed(cancelled)?;
        // Take ownership until every pending change has been applied. On any
        // error the next query builds a fresh index, never a partial one.
        let index = cache.take();
        let (sessions, changed, revision) = {
            let mut state = engine.0.lock_state()?;
            readable(&state)?;
            let sessions: HashSet<_> = state
                .sessions
                .values()
                .filter(|s| SearchState::visible(&state, &s.summary))
                .map(|s| s.summary.id.clone())
                .collect();
            let changed = state.search.pending.replace(IndexChanges::default());
            (sessions, changed, state.search.revision)
        };
        let mut index = match (&changed, index) {
            (Some(_), Some(index)) => index,
            _ => Index::new().map_err(|_| INDEX_ERROR)?,
        };
        let changes = changed.unwrap_or_default();
        // Only this worker can access the scratch database. Keep one FTS
        // transaction across small Sessions instead of merging a new segment
        // per Session. The durable history lock is still released per read.
        let tx = index.db.unchecked_transaction().map_err(|_| INDEX_ERROR)?;
        let pruned = index
            .sessions
            .difference(&sessions)
            .chain(&changes.removed_sessions);

        // Delete by the indexed owner, never by row ids read back from history.
        // SQLite can already have reused a removed Session's last row ids.
        for session in pruned {
            tx.execute(
                "DELETE FROM messages WHERE rowid IN
                 (SELECT rowid FROM owners WHERE session_id=?1)",
                [session],
            )
            .map_err(|_| INDEX_ERROR)?;
            tx.execute("DELETE FROM owners WHERE session_id=?1", [session])
                .map_err(|_| INDEX_ERROR)?;
        }
        for session in &changes.removed_sessions {
            index.sessions.remove(session);
        }

        for id in changes.items {
            let row = engine.current_message_row(&id)?;
            if let Some((row, session)) = row
                && sessions.contains(&session)
                && index.sessions.contains(&session)
            {
                index.replace(engine, row, &id, &session)?;
            }
        }
        index.sessions.retain(|session| sessions.contains(session));
        let missing: Vec<_> = sessions.difference(&index.sessions).cloned().collect();
        let mut stopped = Ok(());
        for session in missing {
            // Stop only between pages. Finished Sessions are complete, so the
            // next query continues instead of starting over. A Session stopped
            // mid-way drops its partial rows and stays unindexed.
            stopped = proceed(cancelled);
            if stopped.is_err() {
                break;
            }
            let mut after = -1;
            let mut complete = false;
            loop {
                let (rows_len, last_position, revision, headers) =
                    engine.search_message_header_page(&session, after)?;
                let Some(last) = last_position else {
                    complete = true;
                    break;
                };
                after = last;
                // Resolve and fold one message body at a time outside the engine
                // lock so peak memory stays bounded to a single message.
                for (row, id, item) in headers {
                    let resolved = engine.resolve_search_item(item, revision)?;
                    index.apply_resolved(row, &id, &session, resolved)?;
                }
                if rows_len < BATCH_SIZE {
                    complete = true;
                    break;
                }
                stopped = proceed(cancelled);
                if stopped.is_err() {
                    break;
                }
            }
            if complete {
                index.sessions.insert(session);
            } else {
                tx.execute(
                    "DELETE FROM messages WHERE rowid IN
                     (SELECT rowid FROM owners WHERE session_id=?1)",
                    [&session],
                )
                .map_err(|_| INDEX_ERROR)?;
                tx.execute("DELETE FROM owners WHERE session_id=?1", [&session])
                    .map_err(|_| INDEX_ERROR)?;
                break;
            }
        }
        tx.commit().map_err(|_| INDEX_ERROR)?;
        if let Err(error) = stopped {
            *cache = Some(index);
            return Err(error);
        }
        let candidates = index.lookup(&terms.trigrams()).map_err(|_| INDEX_ERROR)?;
        *cache = Some(index);
        Ok((revision, candidates))
    }
}

impl Index {
    fn new() -> rusqlite::Result<Self> {
        // Private SQLite scratch file, deleted on close. It has no connection
        // to the history file and stores postings without message bodies.
        let db = Connection::open("")?;
        db.execute_batch(
            "CREATE VIRTUAL TABLE messages USING fts5(
            body, tokenize='trigram', content='', contentless_delete=1
        );
        CREATE TABLE owners(rowid INTEGER PRIMARY KEY, item_id TEXT NOT NULL, session_id TEXT NOT NULL);
        CREATE INDEX owners_session ON owners(session_id);",
        )?;
        Ok(Self {
            db,
            sessions: HashSet::new(),
        })
    }

    fn replace(&self, engine: &Engine, row: i64, id: &str, session: &str) -> Result<(), String> {
        let resolved = engine.search_message(row, id)?;
        self.apply_resolved(row, id, session, resolved)
    }

    fn apply_resolved(
        &self,
        row: i64,
        id: &str,
        session: &str,
        resolved: Option<(HistoryItem, String)>,
    ) -> Result<(), String> {
        if let Some((item, body)) = resolved
            && item.session_id == session
        {
            self.db
                .prepare_cached("INSERT OR REPLACE INTO messages(rowid,body) VALUES(?1,?2)")
                .and_then(|mut stmt| stmt.execute(params![row, matching::fold(&body)]))
                .map_err(|_| INDEX_ERROR)?;
            self.db
                .prepare_cached(
                    "INSERT OR REPLACE INTO owners(rowid,item_id,session_id) VALUES(?1,?2,?3)",
                )
                .and_then(|mut stmt| stmt.execute(params![row, id, session]))
                .map_err(|_| INDEX_ERROR)?;
        } else {
            self.db
                .prepare_cached("DELETE FROM messages WHERE rowid=?1")
                .and_then(|mut stmt| stmt.execute([row]))
                .map_err(|_| INDEX_ERROR)?;
            self.db
                .prepare_cached("DELETE FROM owners WHERE rowid=?1")
                .and_then(|mut stmt| stmt.execute([row]))
                .map_err(|_| INDEX_ERROR)?;
        }
        Ok(())
    }

    fn lookup(&self, terms: &str) -> rusqlite::Result<Vec<IndexedMessage>> {
        let read = |row: &rusqlite::Row<'_>| {
            Ok(IndexedMessage {
                row: row.get(0)?,
                id: row.get(1)?,
                session_id: row.get(2)?,
            })
        };
        if terms.is_empty() {
            // Two-character CJK terms have no trigram. As in the reference,
            // scan only the newest 20,000 eligible messages in this case.
            self.db
                .prepare_cached(
                    "SELECT rowid,item_id,session_id FROM owners ORDER BY rowid DESC LIMIT 20000",
                )?
                .query_map([], read)?
                .collect()
        } else {
            self.db.prepare_cached("SELECT o.rowid,o.item_id,o.session_id FROM messages JOIN owners o ON o.rowid=messages.rowid WHERE messages MATCH ?1 ORDER BY messages.rowid DESC LIMIT 10000")?
                .query_map([terms], read)?.collect()
        }
    }
}

impl Engine {
    fn current_message_row(&self, id: &str) -> Result<Option<(i64, String)>, String> {
        let state = self.0.lock_state()?;
        readable(&state)?
            .connection
            .prepare_cached("SELECT rowid,session_id FROM paging_items WHERE id=?1")
            .and_then(|mut stmt| {
                stmt.query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
                    .optional()
            })
            .map_err(|_| HISTORY_ERROR.to_owned())
    }

    /// Read one bounded batch of verified completed message headers for `session`
    /// under a single engine lock. Callers resolve message bodies one at a time
    /// outside the lock to avoid retaining multiple full bodies simultaneously.
    #[allow(clippy::type_complexity)]
    fn search_message_header_page(
        &self,
        session: &str,
        after: i64,
    ) -> Result<(usize, Option<i64>, u32, Vec<(i64, String, HistoryItem)>), String> {
        let state = self.0.lock_state()?;
        let store = readable(&state)?;
        let mut stmt = store
            .connection
            .prepare_cached(&format!(
                "SELECT rowid,position,
                        CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,
                        CASE WHEN length(CAST(turn_id AS BLOB))<=4096 THEN turn_id END,
                        CASE WHEN length(CAST(kind AS BLOB))<=128 THEN kind END,
                        completed,
                        CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END
                 FROM paging_items
                 WHERE session_id=?1 AND position>?2 AND {MESSAGE_ITEMS}
                 ORDER BY position LIMIT {BATCH_SIZE}"
            ))
            .map_err(|_| HISTORY_ERROR)?;
        let mut rows = stmt
            .query(params![session, after])
            .map_err(|_| HISTORY_ERROR)?;
        let mut count = 0usize;
        let mut last = None;
        let mut batch = Vec::new();
        while let Some(row) = rows.next().map_err(|_| HISTORY_ERROR)? {
            count += 1;
            let rowid: i64 = row.get(0).map_err(|_| HISTORY_ERROR)?;
            let position: i64 = row.get(1).map_err(|_| HISTORY_ERROR)?;
            let id: Option<String> = row.get(2).map_err(|_| HISTORY_ERROR)?;
            let turn: Option<String> = row.get(3).map_err(|_| HISTORY_ERROR)?;
            let kind: Option<String> = row.get(4).map_err(|_| HISTORY_ERROR)?;
            let completed: bool = row.get(5).map_err(|_| HISTORY_ERROR)?;
            let header: Option<String> = row.get(6).map_err(|_| HISTORY_ERROR)?;
            let (Some(id), Some(turn), Some(kind), Some(header)) = (id, turn, kind, header) else {
                return Err(HISTORY_ERROR.to_owned());
            };
            last = Some(position);
            let item = store
                .decode_verified_item(
                    session,
                    &turn,
                    &id,
                    u32::try_from(position).map_err(|_| HISTORY_ERROR)?,
                    kind,
                    completed,
                    &header,
                )
                .map_err(|err| err.message)?;
            batch.push((rowid, id, item));
        }
        Ok((count, last, state.search.revision, batch))
    }

    /// Load a bounded batch of verified candidate headers under one engine lock;
    /// callers resolve and score one message body at a time outside the lock.
    pub(super) fn search_message_headers_batch(
        &self,
        candidates: &[(i64, &str)],
    ) -> Result<(u32, Vec<Option<HistoryItem>>), String> {
        let state = self.0.lock_state()?;
        let store = readable(&state)?;
        let mut stmt = store
            .connection
            .prepare_cached(&format!(
                "SELECT CASE WHEN length(CAST(session_id AS BLOB))<=4096 THEN session_id END,
                        CASE WHEN length(CAST(turn_id AS BLOB))<=4096 THEN turn_id END,
                        CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,
                        position,
                        CASE WHEN length(CAST(kind AS BLOB))<=128 THEN kind END,
                        completed,
                        CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END
                 FROM paging_items WHERE rowid=?1 AND id=?2 AND {MESSAGE_ITEMS}"
            ))
            .map_err(|_| HISTORY_ERROR)?;
        let mut items = Vec::with_capacity(candidates.len());
        for &(row, id) in candidates {
            #[allow(clippy::type_complexity)]
            let entry: Option<(
                Option<String>,
                Option<String>,
                Option<String>,
                u32,
                Option<String>,
                bool,
                Option<String>,
            )> = stmt
                .query_row(params![row, id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                })
                .optional()
                .map_err(|_| HISTORY_ERROR)?;
            let Some((session, turn, id, position, kind, completed, header)) = entry else {
                items.push(None);
                continue;
            };
            let (Some(session), Some(turn), Some(id), Some(kind), Some(header)) =
                (session, turn, id, kind, header)
            else {
                return Err(HISTORY_ERROR.to_owned());
            };
            let item = store
                .decode_verified_item(&session, &turn, &id, position, kind, completed, &header)
                .map_err(|err| err.message)?;
            items.push(Some(item));
        }
        Ok((state.search.revision, items))
    }

    pub(super) fn search_message(
        &self,
        row: i64,
        id: &str,
    ) -> Result<Option<(HistoryItem, String)>, String> {
        let (revision, items) = self.search_message_headers_batch(&[(row, id)])?;
        match items.into_iter().next().flatten() {
            Some(item) => self.resolve_search_item(item, revision),
            None => Ok(None),
        }
    }

    pub(super) fn resolve_search_item(
        &self,
        item: HistoryItem,
        revision: u32,
    ) -> Result<Option<(HistoryItem, String)>, String> {
        if !displays_text(&item) {
            return Ok(None);
        }
        let text = match self.saved_search_text(&item) {
            Ok(text) => text,
            Err(error) => {
                let state = self.0.lock_state()?;
                if state.search.revision != revision
                    && !readable(&state)?.connection.query_row(
                        "SELECT EXISTS(SELECT 1 FROM paging_texts WHERE session_id=?1
                             AND owner_id=?2 AND field='text' AND id=?3 AND ?4 || ':' || revision=?5)",
                        params![item.session_id, item.id, item.text.text_ref.id, state.epoch, item.text.text_ref.revision],
                        |r| r.get::<_, bool>(0),
                    ).map_err(|_| HISTORY_ERROR)?
                {
                    // A deletion or replacement raced a paged read. Its
                    // pending delta will reconcile this row on the next query.
                    return Ok(None);
                }
                return Err(error);
            }
        };
        Ok(Some((item, text)))
    }

    pub(super) fn saved_search_text(&self, item: &HistoryItem) -> Result<String, String> {
        if item.text.complete {
            return Ok(matching::visible(&item.text.preview));
        }
        self.saved_text(&item.session_id, &item.text.text_ref)
            .map(|body| matching::visible(&body))
    }

    /// Each read releases the engine lock before the next part. A revision
    /// change during paging fails this read rather than splicing versions.
    pub(super) fn saved_text(
        &self,
        session: &str,
        reference: &HistoryTextRef,
    ) -> Result<String, String> {
        let mut body = String::new();
        let mut window = HistoryTextWindow::Head;
        loop {
            let chunk = {
                let state = self.0.lock_state()?;
                readable(&state)?
                    .read_text(session, state.sequence, reference.clone(), window)
                    .map_err(|e| e.message)?
            };
            body.push_str(&chunk.text);
            if !chunk.has_later {
                break;
            }
            window = HistoryTextWindow::After {
                cursor: chunk.after_cursor.ok_or(HISTORY_ERROR)?,
            };
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HistoryStore;
    use crate::history_paging_tests::{item, populated};
    use bytebite_code_contracts::{EntityUpdate, ItemKind, SessionSearchQuery};
    use std::{path::PathBuf, sync::Arc};

    fn open(dir: &tempfile::TempDir) -> Engine {
        Engine::open(
            dir.path().into(),
            Arc::new(bytebite_code_provider_test_support::ProcessProvider::new(
                PathBuf::from("/missing-unused"),
            )),
            dir.path().into(),
        )
    }

    #[test]
    fn a_match_deep_in_a_long_message_names_the_page_that_shows_it() {
        use bytebite_code_contracts::SessionFindQuery;
        let dir = tempfile::tempdir().unwrap();
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let (session, _, _) = populated(&mut store);
        let body = format!(
            "{}the **hidden** needle",
            "Some words é here.\n\n".repeat(30_000)
        );
        let long = item(&session, "turn-4", 200, ItemKind::UserMessage, body.clone());
        let update = EntityUpdate::ItemChanged {
            session_id: session.clone(),
            item: long,
        };
        store.commit(2, &[update], None).unwrap();
        drop(store);
        let engine = open(&dir);
        let query = "hidden needle";
        let target = engine
            .find_in_session(SessionFindQuery {
                session_id: session.clone(),
                query: query.into(),
                start: None,
                expected_text: None,
                offset: 0,
            })
            .unwrap()
            .target
            .unwrap();
        let size = 16 * 1024;
        let at = target.position;
        let (page, range) = engine
            .find_page(
                &session,
                &at.item_id,
                &target.text_ref,
                query,
                at.occurrence,
                size,
            )
            .unwrap()
            .unwrap();
        assert!(page > 30);
        let shown = &body
            [body.floor_char_boundary(page * size)..body.floor_char_boundary((page + 1) * size)];
        assert!("hidden** needle".starts_with(&shown[range]));
    }

    #[test]
    fn cancelled_cold_search_drops_the_partial_session_and_resumes_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let (session, _, _) = populated(&mut store);
        let updates: Vec<_> = (0..70_u32)
            .map(|n| EntityUpdate::ItemChanged {
                session_id: session.clone(),
                item: item(
                    &session,
                    "turn-4",
                    200 + n,
                    ItemKind::UserMessage,
                    format!("needle {n}"),
                ),
            })
            .collect();
        store.commit(2, &updates, None).unwrap();
        drop(store);
        let engine = open(&dir);
        let query = || SessionSearchQuery {
            query: "needle".into(),
            active_session_id: Some(session.clone()),
            picked_session_id: None,
        };
        // Calls: search start, index start, before the Session, after its
        // first 32-message page. Cancel there, mid-Session.
        let checks = std::cell::Cell::new(0);
        let cancelled = engine.search_sessions_until_cancelled(query(), &|| {
            checks.set(checks.get() + 1);
            checks.get() >= 4
        });
        assert!(cancelled.is_err(), "search should stop mid-Session");
        {
            let _state = engine.0.lock_state().unwrap();
            let cache = engine.0.search_index.0.lock().unwrap();
            let index = cache.as_ref().expect("finished index state is kept");
            assert!(index.sessions.is_empty());
            let owners: i64 = index
                .db
                .query_row("SELECT count(*) FROM owners", [], |row| row.get(0))
                .unwrap();
            let messages: i64 = index
                .db
                .query_row("SELECT count(*) FROM messages", [], |row| row.get(0))
                .unwrap();
            assert_eq!((owners, messages), (0, 0));
        }
        let results = engine
            .search_sessions_until_cancelled(query(), &|| false)
            .unwrap();
        assert!(!results.messages.is_empty());
    }
}
