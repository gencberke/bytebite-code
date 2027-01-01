//! SQLite persistence and reads for Session-owned background tasks.
use super::{
    State,
    background_tasks::{ended, update_stored_output, updated},
    history_store::HistoryStore,
    prepared_statements::PreparedStatements,
    provider_ingest::without_credentials,
};
use bytebite_code_contracts::{
    BackgroundTask, BackgroundTaskEnd, BackgroundTaskOutput, BackgroundTaskRecord,
    BackgroundTaskState, EntityUpdate,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

pub(super) const SCHEMA: &str = "
CREATE TABLE background_tasks (
    session_id TEXT NOT NULL REFERENCES sessions(id),
    id TEXT NOT NULL,
    generation TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    ended_at INTEGER,
    item_id TEXT,
    header TEXT NOT NULL,
    output TEXT NOT NULL,
    PRIMARY KEY(session_id, id),
    UNIQUE(session_id, generation, provider_id)
);
CREATE INDEX background_tasks_roster ON background_tasks(session_id, ended_at DESC, id DESC);
CREATE INDEX background_tasks_item ON background_tasks(session_id, item_id) WHERE item_id IS NOT NULL;
PRAGMA user_version=10;";

/// Output added to a live task since its record was last written. A record
/// holds a tail of up to 256 KiB, too much to write again for each line.
///
/// The record keeps the revision it was written with, and its parts name that
/// revision. So whoever writes the whole record retires them, including an
/// older build, which reads the tail without them.
pub(super) const OUTPUT_PARTS: &str = "
CREATE TABLE IF NOT EXISTS background_task_output_parts (
    session_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    base_revision TEXT NOT NULL,
    position INTEGER NOT NULL,
    revision TEXT NOT NULL,
    added_bytes INTEGER NOT NULL,
    content TEXT NOT NULL,
    PRIMARY KEY(session_id, task_id, base_revision, position),
    FOREIGN KEY(session_id, task_id) REFERENCES background_tasks(session_id, id) ON DELETE CASCADE
);";

/// Launch and Quit look for live tasks across all Sessions, and a long history
/// has hardly any. An older build keeps this index up to date by itself.
pub(super) const LIVE_INDEX: &str = "
CREATE INDEX IF NOT EXISTS background_tasks_live ON background_tasks(session_id)
  WHERE ended_at IS NULL;";

/// The record is written again, and its parts dropped, past either limit.
const MAX_ADDED_BYTES: usize = 64 * 1024;
const MAX_PARTS: i64 = 512;

/// Save `text` as the next part of a live task's output. Returns its header
/// with the new revision, or nothing when the whole record has to be written.
fn add_output(
    tx: &Transaction<'_>,
    session: &str,
    generation: &str,
    provider_id: &str,
    text: &str,
) -> Result<Option<BackgroundTask>, String> {
    let Some(mut task) = tx
        .query_row_prepared(
            "SELECT header FROM background_tasks
             WHERE session_id=?1 AND generation=?2 AND provider_id=?3 AND ended_at IS NULL",
            params![session, generation, provider_id],
            |row| decode_json::<BackgroundTask>(row, 0),
        )
        .optional()
        .map_err(|error| error.to_string())?
    else {
        return Ok(None);
    };
    let (position, before): (i64, i64) = tx
        .query_row_prepared(
            "SELECT position+1,added_bytes FROM background_task_output_parts
             WHERE session_id=?1 AND task_id=?2 AND base_revision=?3
             ORDER BY position DESC LIMIT 1",
            params![session, task.id, task.output_revision],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    let added = usize::try_from(before).map_err(|error| error.to_string())? + text.len();
    if position >= MAX_PARTS || added > MAX_ADDED_BYTES {
        return Ok(None);
    }
    let revision = super::id();
    tx.execute_prepared(
        "INSERT INTO background_task_output_parts VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            session,
            task.id,
            task.output_revision,
            position,
            revision,
            added as i64,
            text
        ],
    )
    .map_err(|error| error.to_string())?;
    task.output_revision = revision;
    Ok(Some(task))
}

/// Complete a stored record with the output saved after it.
fn with_added_output(
    db: &Connection,
    session: &str,
    mut record: BackgroundTaskRecord,
) -> rusqlite::Result<BackgroundTaskRecord> {
    let mut statement = db.prepare_cached(
        "SELECT position,revision,content FROM background_task_output_parts
         WHERE session_id=?1 AND task_id=?2 AND base_revision=?3 ORDER BY position",
    )?;
    let mut rows = statement.query(params![
        session,
        record.task.id,
        record.task.output_revision
    ])?;
    let mut added = String::new();
    let mut revision = None;
    let mut expected = 0_i64;
    while let Some(row) = rows.next()? {
        if row.get::<_, i64>(0)? != expected {
            return Err(rusqlite::Error::InvalidQuery);
        }
        expected += 1;
        revision = Some(row.get::<_, String>(1)?);
        added.push_str(row.get_ref(2)?.as_str()?);
    }
    if let Some(revision) = revision {
        // Adopt the stored part revision without allocating a throwaway one.
        update_stored_output(&mut record, added, &revision);
    }
    Ok(record)
}

pub(super) fn write_task(
    tx: &Transaction<'_>,
    session: &str,
    record: &BackgroundTaskRecord,
) -> Result<(), String> {
    let ended = match record.task.state {
        BackgroundTaskState::Ended { at_ms, .. } => Some(at_ms as i64),
        _ => None,
    };
    tx.execute_prepared(
        "DELETE FROM background_task_output_parts WHERE session_id=?1 AND task_id=?2",
        params![session, record.task.id],
    )
    .map_err(|error| error.to_string())?;
    tx.execute_prepared(
        "INSERT INTO background_tasks VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(session_id,id) DO UPDATE SET ended_at=excluded.ended_at,
             item_id=excluded.item_id,header=excluded.header,output=excluded.output",
        params![
            session,
            record.task.id,
            record.generation,
            record.provider_id,
            ended,
            record.task.item_id,
            serde_json::to_string(&record.task).map_err(|e| e.to_string())?,
            serde_json::to_string(&record.output).map_err(|e| e.to_string())?,
        ],
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

fn decode(row: &rusqlite::Row<'_>) -> rusqlite::Result<BackgroundTaskRecord> {
    let task: BackgroundTask = decode_json(row, 2)?;
    let mut output: BackgroundTaskOutput = decode_json(row, 3)?;
    if output.dropped_bytes.parse::<u64>().is_err()
        || output.revision != task.output_revision
        || output.tail.len() > bytebite_code_provider::background_task::OUTPUT_TAIL_BYTES
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    // An earlier build could save a credential here. Reading and recovery both
    // pass through this, so none is shown or written back.
    output.tail = without_credentials(output.tail);
    Ok(BackgroundTaskRecord {
        generation: row.get(0)?,
        provider_id: row.get(1)?,
        task,
        output,
    })
}

fn decode_json<T: serde::de::DeserializeOwned>(
    row: &rusqlite::Row<'_>,
    column: usize,
) -> rusqlite::Result<T> {
    serde_json::from_str(&row.get::<_, String>(column)?).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(e))
    })
}

pub(super) const ALL_LIVE: &str = "SELECT generation,provider_id,header,output,session_id FROM background_tasks WHERE ended_at IS NULL";

pub(super) fn live_records(
    db: &Connection,
    session: Option<&str>,
) -> Result<Vec<(String, BackgroundTaskRecord)>, String> {
    let (sql, args) = match session {
        Some(session) => (
            "SELECT generation,provider_id,header,output,session_id FROM background_tasks WHERE session_id=?1 AND ended_at IS NULL",
            [Some(session)],
        ),
        None => (ALL_LIVE, [None]),
    };
    let mut statement = db.prepare(sql).map_err(|e| e.to_string())?;
    statement
        .query_map(
            rusqlite::params_from_iter(args.into_iter().flatten()),
            |row| {
                let session: String = row.get(4)?;
                let record = with_added_output(db, &session, decode(row)?)?;
                Ok((session, record))
            },
        )
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}

/// Sample the owning Turn under the same engine lock as the first terminal event.
/// A later output patch must not change where that event belongs.
pub(super) fn mark_end(store: &HistoryStore, task: &mut BackgroundTask) -> Result<(), String> {
    if let (Some(turn), BackgroundTaskState::Ended { after_turn, .. }) =
        (&task.turn_id, &mut task.state)
    {
        let status: Option<String> = store
            .connection
            .query_row(
                "SELECT status FROM paging_turns WHERE id=?1",
                [turn],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some(status) = status {
            let status: bytebite_code_contracts::TurnStatus =
                serde_json::from_str(&status).map_err(|error| error.to_string())?;
            *after_turn = Some(!status.is_active());
        }
    }
    Ok(())
}

pub(super) fn finish(
    store: &HistoryStore,
    session: Option<&str>,
    reason: BackgroundTaskEnd,
) -> Result<Vec<EntityUpdate>, String> {
    live_records(&store.connection, session)?
        .into_iter()
        .map(|(session, mut record)| {
            record.task.state = ended(reason, None);
            mark_end(store, &mut record.task)?;
            Ok(updated(&session, record))
        })
        .collect()
}

pub(super) fn finish_all(
    state: &State,
    reason: BackgroundTaskEnd,
) -> Result<Vec<EntityUpdate>, String> {
    finish(
        state.store.as_ref().ok_or("History is unavailable")?,
        None,
        reason,
    )
}

pub(super) fn recover(store: &HistoryStore, sequence: u32) -> Result<u32, String> {
    let updates = finish(store, None, BackgroundTaskEnd::Lost)?;
    if updates.is_empty() {
        return Ok(sequence);
    }
    let count = u32::try_from(updates.len()).map_err(|_| "History sequence exhausted")?;
    let sequence = sequence
        .checked_add(count)
        .ok_or("History sequence exhausted")?;
    store
        .commit_with(sequence, updates, None, None, |_, _| Ok(()))
        .map_err(|error| match error {
            super::history_store::CommitError::Write(error)
            | super::history_store::CommitError::Projection(error) => error,
        })?;
    Ok(sequence)
}

pub(super) fn native_record(
    store: &HistoryStore,
    session: &str,
    generation: &str,
    provider_id: &str,
) -> Result<Option<BackgroundTaskRecord>, String> {
    store.connection.query_row_prepared(
        "SELECT generation,provider_id,header,output FROM background_tasks WHERE session_id=?1 AND generation=?2 AND provider_id=?3",
        params![session, generation, provider_id],
        |row| with_added_output(&store.connection, session, decode(row)?),
    ).optional().map_err(|e| e.to_string())
}

/// A task's header with the revision of its latest output.
macro_rules! select_header {
    ($rest:literal) => {
        concat!(
            "SELECT t.header,(SELECT p.revision FROM background_task_output_parts p
               WHERE p.session_id=t.session_id AND p.task_id=t.id
                 AND p.base_revision=json_extract(t.header,'$.outputRevision')
               ORDER BY p.position DESC LIMIT 1)
             FROM background_tasks t WHERE t.session_id=?1 ",
            $rest
        )
    };
}

/// A task without its output, and where its runtime knows it.
pub(super) struct NativeTask {
    pub task: BackgroundTask,
    pub generation: String,
    pub provider_id: String,
}

fn decode_header(row: &rusqlite::Row<'_>) -> rusqlite::Result<BackgroundTask> {
    let mut task: BackgroundTask = decode_json(row, 0)?;
    if let Some(revision) = row.get(1)? {
        task.output_revision = revision;
    }
    Ok(task)
}

impl HistoryStore {
    /// Commit `text` as more output of a live task, with the history sequence
    /// its event takes. Nothing is written when this returns no header.
    pub(super) fn append_background_output(
        &self,
        sequence: u32,
        session: &str,
        generation: &str,
        provider_id: &str,
        text: &str,
    ) -> Result<Option<BackgroundTask>, String> {
        #[cfg(feature = "measure")]
        let _timer = super::measurement::CommitTimer::start();
        // Defense in depth: callers redact whole frames, and a part never
        // stores a complete credential even if a caller missed one.
        let text = bytebite_code_provider::redact_agent_credentials(text);
        let _wait = self.write_wait()?;
        let tx = self
            .connection
            .unchecked_transaction()
            .map_err(|error| error.to_string())?;
        let Some(task) = add_output(&tx, session, generation, provider_id, text.as_ref())? else {
            return Ok(None);
        };
        tx.execute_prepared("UPDATE metadata SET sequence=?1 WHERE id=1", [sequence])
            .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
        Ok(Some(task))
    }

    pub(super) fn background_task_headers(
        &self,
        session_id: &str,
        item_id: Option<&str>,
    ) -> rusqlite::Result<Vec<BackgroundTask>> {
        if let Some(item_id) = item_id {
            let mut statement = self.connection.prepare(select_header!(
                "AND t.item_id=?2 ORDER BY t.ended_at DESC, t.id DESC"
            ))?;
            return statement
                .query_map(params![session_id, item_id], decode_header)?
                .collect();
        }
        let mut live = self
            .connection
            .prepare(select_header!("AND t.ended_at IS NULL ORDER BY t.id"))?;
        let mut tasks = live
            .query_map([session_id], decode_header)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut ended = self.connection.prepare(select_header!(
            "AND t.ended_at IS NOT NULL ORDER BY t.ended_at DESC, t.id DESC LIMIT 20"
        ))?;
        tasks.extend(
            ended
                .query_map([session_id], decode_header)?
                .collect::<Result<Vec<_>, _>>()?,
        );
        Ok(tasks)
    }

    /// One task's header with the revision of its latest output, without
    /// reading the saved output or its parts.
    pub(super) fn background_task_header(
        &self,
        session_id: &str,
        task_id: &str,
    ) -> rusqlite::Result<Option<BackgroundTask>> {
        self.connection
            .query_row_prepared(
                select_header!("AND t.id=?2"),
                params![session_id, task_id],
                decode_header,
            )
            .optional()
    }

    /// The task's header and native address when its output still has
    /// `revision`, without reading that output.
    pub(super) fn background_task_with_output(
        &self,
        session_id: &str,
        task_id: &str,
        revision: &str,
    ) -> rusqlite::Result<Option<NativeTask>> {
        self.connection
            .query_row_prepared(
                "SELECT t.header,(SELECT p.revision FROM background_task_output_parts p
                   WHERE p.session_id=t.session_id AND p.task_id=t.id
                     AND p.base_revision=json_extract(t.header,'$.outputRevision')
                   ORDER BY p.position DESC LIMIT 1),t.generation,t.provider_id
                 FROM background_tasks t WHERE t.session_id=?1 AND t.id=?2",
                params![session_id, task_id],
                |row| {
                    Ok(NativeTask {
                        task: decode_header(row)?,
                        generation: row.get(2)?,
                        provider_id: row.get(3)?,
                    })
                },
            )
            .optional()
            .map(|found| found.filter(|found| found.task.output_revision == revision))
    }

    pub(super) fn background_task_record(
        &self,
        session_id: &str,
        task_id: &str,
    ) -> rusqlite::Result<Option<BackgroundTaskRecord>> {
        self.connection.query_row(
            "SELECT generation,provider_id,header,output FROM background_tasks WHERE session_id=?1 AND id=?2",
            params![session_id, task_id],
            |row| with_added_output(&self.connection, session_id, decode(row)?),
        ).optional()
    }

    pub(super) fn task_is_live(
        &self,
        session_id: &str,
        generation: &str,
        provider_id: &str,
    ) -> rusqlite::Result<bool> {
        self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM background_tasks WHERE session_id=?1 AND generation=?2 AND provider_id=?3 AND ended_at IS NULL)",
            params![session_id, generation, provider_id],
            |row| row.get(0),
        )
    }

    pub(super) fn live_background_ids(
        &self,
        session_id: &str,
        generation: &str,
    ) -> Result<Vec<String>, String> {
        let mut statement = self.connection.prepare(
            "SELECT provider_id FROM background_tasks WHERE session_id=?1 AND generation=?2 AND ended_at IS NULL",
        ).map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![session_id, generation], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<_, _>>()
            .map_err(|error| error.to_string())
    }

    pub(super) fn background_task_count(&self, session_id: &str) -> rusqlite::Result<u32> {
        self.connection.query_row(
            "SELECT count(*) FROM background_tasks WHERE session_id=?1 AND ended_at IS NULL",
            [session_id],
            |row| row.get(0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::BackgroundTaskKind;

    #[test]
    fn schema_nine_migrates_and_crash_recovery_ends_only_live_tasks() {
        let directory = tempfile::tempdir().unwrap();
        {
            let store = HistoryStore::open(directory.path()).unwrap();
            store
                .connection
                .execute_batch(
                    "DROP TABLE background_tasks; PRAGMA user_version=9;
                 INSERT INTO sessions VALUES ('session','{}');",
                )
                .unwrap();
        }
        let mut store = HistoryStore::open(directory.path()).unwrap();
        let output = BackgroundTaskOutput {
            tail: "saved output".into(),
            revision: "revision".into(),
            dropped_bytes: "512".into(),
        };
        let make = |id: &str, state| {
            updated(
                "session",
                BackgroundTaskRecord {
                    generation: "crashed-generation".into(),
                    provider_id: id.into(),
                    task: BackgroundTask {
                        short_label: None,
                        id: id.into(),
                        turn_id: None,
                        item_id: None,
                        kind: BackgroundTaskKind::Command,
                        label: "task".into(),
                        started_at_ms: 1,
                        state,
                        output_revision: output.revision.clone(),
                        output_while_running: false,
                    },
                    output: output.clone(),
                },
            )
        };
        let updates = vec![
            make("running", BackgroundTaskState::Running),
            make(
                "stopping",
                BackgroundTaskState::Stopping { timed_out: true },
            ),
            make("closed", ended(BackgroundTaskEnd::Closed, None)),
        ];
        store.commit(3, &updates, None).unwrap();
        assert_eq!(recover(&store, 3).unwrap(), 5);
        assert_eq!(recover(&store, 5).unwrap(), 5);
        for (task, reason) in [
            ("running", BackgroundTaskEnd::Lost),
            ("stopping", BackgroundTaskEnd::Lost),
            ("closed", BackgroundTaskEnd::Closed),
        ] {
            let saved = store.connection.query_row(
                "SELECT generation,provider_id,header,output FROM background_tasks WHERE session_id='session' AND id=?1",
                [task], decode,
            ).unwrap();
            assert!(
                matches!(saved.task.state, BackgroundTaskState::Ended { reason: actual, .. } if actual == reason)
            );
            assert_eq!(saved.output, output);
        }
    }
}
