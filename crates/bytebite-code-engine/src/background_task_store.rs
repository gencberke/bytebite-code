//! SQLite persistence and reads for Session-owned background tasks.
use super::{
    State,
    background_tasks::{ended, updated},
    history_store::HistoryStore,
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

pub(super) fn write_task(
    tx: &Transaction<'_>,
    session: &str,
    record: &BackgroundTaskRecord,
) -> Result<(), String> {
    let ended = match record.task.state {
        BackgroundTaskState::Ended { at_ms, .. } => Some(at_ms as i64),
        _ => None,
    };
    tx.execute(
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
    let output: BackgroundTaskOutput = decode_json(row, 3)?;
    if output.dropped_bytes.parse::<u64>().is_err()
        || output.revision != task.output_revision
        || output.tail.len() > bytebite_code_provider::background_task::OUTPUT_TAIL_BYTES
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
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

pub(super) fn live_records(
    db: &Connection,
    session: Option<&str>,
) -> Result<Vec<(String, BackgroundTaskRecord)>, String> {
    let (sql, args) = match session {
        Some(session) => (
            "SELECT generation,provider_id,header,output,session_id FROM background_tasks WHERE session_id=?1 AND ended_at IS NULL",
            [Some(session)],
        ),
        None => (
            "SELECT generation,provider_id,header,output,session_id FROM background_tasks WHERE ended_at IS NULL",
            [None],
        ),
    };
    let mut statement = db.prepare(sql).map_err(|e| e.to_string())?;
    statement
        .query_map(
            rusqlite::params_from_iter(args.into_iter().flatten()),
            |row| Ok((row.get(4)?, decode(row)?)),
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
    store.connection.query_row(
        "SELECT generation,provider_id,header,output FROM background_tasks WHERE session_id=?1 AND generation=?2 AND provider_id=?3",
        params![session, generation, provider_id], decode,
    ).optional().map_err(|e| e.to_string())
}

impl HistoryStore {
    pub(super) fn background_task_headers(
        &self,
        session_id: &str,
        item_id: Option<&str>,
    ) -> rusqlite::Result<Vec<BackgroundTask>> {
        if let Some(item_id) = item_id {
            let mut statement = self.connection.prepare(
                "SELECT header FROM background_tasks WHERE session_id=?1 AND item_id=?2 ORDER BY ended_at DESC, id DESC",
            )?;
            return statement
                .query_map(params![session_id, item_id], |row| decode_json(row, 0))?
                .collect();
        }
        let mut live = self.connection.prepare(
            "SELECT header FROM background_tasks WHERE session_id=?1 AND ended_at IS NULL ORDER BY id",
        )?;
        let mut tasks = live
            .query_map([session_id], |row| decode_json(row, 0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut ended = self.connection.prepare(
            "SELECT header FROM background_tasks WHERE session_id=?1 AND ended_at IS NOT NULL ORDER BY ended_at DESC, id DESC LIMIT 20",
        )?;
        tasks.extend(
            ended
                .query_map([session_id], |row| decode_json(row, 0))?
                .collect::<Result<Vec<_>, _>>()?,
        );
        Ok(tasks)
    }

    pub(super) fn background_task_record(
        &self,
        session_id: &str,
        task_id: &str,
    ) -> rusqlite::Result<Option<BackgroundTaskRecord>> {
        self.connection.query_row(
            "SELECT generation,provider_id,header,output FROM background_tasks WHERE session_id=?1 AND id=?2",
            params![session_id, task_id], decode,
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
