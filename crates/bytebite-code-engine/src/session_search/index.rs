//! Lazily index completed messages. Only search workers acquire this mutex.
//! The history writer publishes changed ids and never waits for tokenization.
use super::{Engine, IndexChanges, SearchState, displays_text, matching, readable};
use crate::history_store::MESSAGE_ITEMS;
use bytebite_code_contracts::{HistoryItem, HistoryTextWindow, ItemKind};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashSet, sync::Mutex};

const INDEX_ERROR: &str = "Could not search saved messages";
const HISTORY_ERROR: &str = "Could not read saved messages";
const BATCH_SIZE: usize = 128;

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
    ) -> Result<(u32, Vec<IndexedMessage>), String> {
        let mut cache = self.0.lock().map_err(|_| INDEX_ERROR)?;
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
        for session in sessions.difference(&index.sessions) {
            let mut after = -1;
            loop {
                let rows = engine.message_page(session, after)?;
                let Some((_, last, _)) = rows.last() else {
                    break;
                };
                after = *last;
                let rows_len = rows.len();
                for (row, _, id) in rows {
                    index.replace(engine, row, &id, session)?;
                }
                if rows_len < BATCH_SIZE {
                    break;
                }
            }
        }
        tx.commit().map_err(|_| INDEX_ERROR)?;
        index.sessions = sessions;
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
        if let Some((item, body)) = engine.search_message(row, id)?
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

    fn message_page(&self, session: &str, after: i64) -> Result<Vec<(i64, i64, String)>, String> {
        let state = self.0.lock_state()?;
        let db = &readable(&state)?.connection;
        let mut stmt = db
            .prepare_cached(&format!(
                "SELECT rowid,position,id FROM paging_items
             WHERE session_id=?1 AND position>?2 AND {MESSAGE_ITEMS}
             ORDER BY position LIMIT {BATCH_SIZE}"
            ))
            .map_err(|_| HISTORY_ERROR)?;
        stmt.query_map(params![session, after], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .and_then(|rows| rows.collect())
        .map_err(|_| HISTORY_ERROR.to_owned())
    }

    pub(super) fn search_message(
        &self,
        row: i64,
        id: &str,
    ) -> Result<Option<(HistoryItem, String)>, String> {
        let (item, revision) = {
            let state = self.0.lock_state()?;
            let store = readable(&state)?;
            let mut stmt = store.connection.prepare_cached(&format!(
                "SELECT session_id,turn_id,id,kind FROM paging_items WHERE rowid=?1 AND id=?2 AND {MESSAGE_ITEMS}"
            )).map_err(|_| HISTORY_ERROR)?;
            let entry: Option<(String, String, String, String)> = stmt
                .query_row(params![row, id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .optional()
                .map_err(|_| HISTORY_ERROR)?;
            let Some((session, turn, id, kind)) = entry else {
                return Ok(None);
            };
            let kind = if kind == "\"userMessage\"" {
                ItemKind::UserMessage
            } else {
                ItemKind::AssistantMessage
            };
            let item = store
                .stored_item(&session, &turn, &id, kind, true)
                .map_err(|err| err.message)?;
            (item, state.search.revision)
        };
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
        // Each read releases the engine lock before the next part. A revision
        // change during paging fails this read rather than splicing versions.
        let mut body = String::new();
        let mut window = HistoryTextWindow::Head;
        loop {
            let chunk = {
                let state = self.0.lock_state()?;
                readable(&state)?
                    .read_text(
                        &item.session_id,
                        state.sequence,
                        item.text.text_ref.clone(),
                        window,
                    )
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
        Ok(matching::visible(&body))
    }
}
