//! Lazily index completed messages. Only search workers acquire this mutex.
//! The history writer publishes changed ids and never waits for tokenization.
use super::{Engine, SearchState, matching, readable};
use crate::history_store::MESSAGE_ITEMS;
use bytebite_code_contracts::{HistoryItem, HistoryTextWindow, ItemKind};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashSet, sync::Mutex};

const INDEX_ERROR: &str = "Could not search saved messages";
const HISTORY_ERROR: &str = "Could not read saved messages";

#[derive(Default)]
pub(crate) struct MessageIndex(Mutex<Option<Index>>);

struct Index {
    db: Connection,
    sessions: HashSet<String>,
}

impl MessageIndex {
    pub(super) fn candidates(
        &self,
        engine: &Engine,
        terms: &matching::Terms,
    ) -> Result<(u32, Vec<i64>), String> {
        let mut cache = self.0.lock().map_err(|_| INDEX_ERROR)?;
        // Take ownership until every pending change has been applied. On any
        // error the next query builds a fresh index, never a partial one.
        let mut index = cache.take();
        let (sessions, changed, revision) = {
            let mut state = engine.0.lock_state()?;
            readable(&state)?;
            let sessions: HashSet<_> = state
                .sessions
                .values()
                .filter(|s| SearchState::visible(&state, &s.summary))
                .map(|s| s.summary.id.clone())
                .collect();
            let changed = state.search.pending.replace(HashSet::new());
            (sessions, changed, state.search.revision)
        };
        if changed.is_none()
            || index
                .as_ref()
                .is_some_and(|i| !i.sessions.is_subset(&sessions))
        {
            index = None;
        }
        let mut index = match index {
            Some(index) => {
                for id in changed.unwrap_or_default() {
                    let row = {
                        let state = engine.0.lock_state()?;
                        readable(&state)?
                            .connection
                            .query_row("SELECT rowid FROM paging_items WHERE id=?1", [&id], |r| {
                                r.get(0)
                            })
                            .optional()
                            .map_err(|_| HISTORY_ERROR)?
                    };
                    if let Some(row) = row {
                        index.replace(engine, row)?;
                    }
                }
                index
            }
            None => Index::new().map_err(|_| INDEX_ERROR)?,
        };
        for session in sessions.difference(&index.sessions) {
            let mut after = -1;
            loop {
                let rows = engine.message_page(session, after)?;
                let Some(&(_, last)) = rows.last() else { break };
                after = last;
                let tx = index.db.unchecked_transaction().map_err(|_| INDEX_ERROR)?;
                for (row, _) in rows {
                    index.replace(engine, row)?;
                }
                tx.commit().map_err(|_| INDEX_ERROR)?;
            }
        }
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
        )",
        )?;
        Ok(Self {
            db,
            sessions: HashSet::new(),
        })
    }

    fn replace(&self, engine: &Engine, row: i64) -> Result<(), String> {
        if let Some((_, body)) = engine.search_message(row)? {
            self.db
                .prepare_cached("INSERT OR REPLACE INTO messages(rowid,body) VALUES(?1,?2)")
                .and_then(|mut stmt| stmt.execute(params![row, matching::fold(&body)]))
                .map_err(|_| INDEX_ERROR)?;
        } else {
            self.db
                .execute("DELETE FROM messages WHERE rowid=?1", [row])
                .map_err(|_| INDEX_ERROR)?;
        }
        Ok(())
    }

    fn lookup(&self, terms: &str) -> rusqlite::Result<Vec<i64>> {
        if terms.is_empty() {
            // Two-character CJK terms have no trigram. As in the reference,
            // scan only the newest 20,000 eligible messages in this case.
            self.db
                .prepare("SELECT rowid FROM messages ORDER BY rowid DESC LIMIT 20000")?
                .query_map([], |row| row.get(0))?
                .collect()
        } else {
            self.db.prepare("SELECT rowid FROM messages WHERE messages MATCH ?1 ORDER BY rowid DESC LIMIT 10000")?
                .query_map([terms], |row| row.get(0))?.collect()
        }
    }
}

impl Engine {
    fn message_page(&self, session: &str, after: i64) -> Result<Vec<(i64, i64)>, String> {
        let state = self.0.lock_state()?;
        let db = &readable(&state)?.connection;
        let mut stmt = db
            .prepare_cached(&format!(
                "SELECT rowid,position FROM paging_items
             WHERE session_id=?1 AND position>?2 AND {MESSAGE_ITEMS}
             ORDER BY position LIMIT 128"
            ))
            .map_err(|_| HISTORY_ERROR)?;
        stmt.query_map(params![session, after], |r| Ok((r.get(0)?, r.get(1)?)))
            .and_then(|rows| rows.collect())
            .map_err(|_| HISTORY_ERROR.to_owned())
    }

    pub(super) fn search_message(&self, row: i64) -> Result<Option<(HistoryItem, String)>, String> {
        let item = {
            let state = self.0.lock_state()?;
            let store = readable(&state)?;
            let mut stmt = store.connection.prepare_cached(&format!(
                "SELECT session_id,turn_id,id,kind FROM paging_items WHERE rowid=?1 AND {MESSAGE_ITEMS}"
            )).map_err(|_| HISTORY_ERROR)?;
            let entry: Option<(String, String, String, String)> = stmt
                .query_row([row], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .optional()
                .map_err(|_| HISTORY_ERROR)?;
            let Some((session, turn, id, kind)) = entry else {
                return Ok(None);
            };
            if !state
                .sessions
                .get(&session)
                .is_some_and(|s| SearchState::visible(&state, &s.summary))
            {
                return Ok(None);
            }
            let kind = if kind == "\"userMessage\"" {
                ItemKind::UserMessage
            } else {
                ItemKind::AssistantMessage
            };
            store
                .stored_item(&session, &turn, &id, kind, true)
                .map_err(|err| err.message)?
        };
        if item.sender_session_id.is_some()
            || item.compaction.is_some()
            || item.delegated_task_ids.is_some()
        {
            return Ok(None);
        }
        let text = self.saved_search_text(&item)?;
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
