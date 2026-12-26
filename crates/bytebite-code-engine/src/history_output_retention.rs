//! Read-only estimate for the old output deletion confirmation (GEN-388).
use super::{
    Engine, State,
    session_archive::{DAY_MS, inactivity_anchor},
};
use bytebite_code_contracts::OutputDeletionPreview;
use rusqlite::{Connection, OpenFlags};

impl State {
    fn output_is_idle(&self, id: &str, cutoff: f64) -> bool {
        self.sessions.get(id).is_some_and(|session| {
            let summary = &session.summary;
            !summary.pinned
                && inactivity_anchor(summary) < cutoff
                // Archive allows some child notices. Output cleanup requires an empty queue.
                && summary.queue.entries.is_empty()
                && self.archive_blocker(id).is_none()
        })
    }
}

// Only metadata is needed, even for output spanning many text parts.
fn output_bytes(reader: &Connection, sessions: &[String]) -> rusqlite::Result<i64> {
    let mut query = reader.prepare(
        "SELECT coalesce(sum(t.byte_length), 0)
         FROM paging_texts t JOIN paging_items i
           ON i.id=t.owner_id AND i.session_id=t.session_id
         WHERE t.session_id=?1 AND t.field='output' AND t.byte_length>4096
           AND i.completed=1
           AND json_extract(i.header,'$.kind') IN ('commandExecution','tool','mcpToolCall','webSearch')
           AND json_extract(i.header,'$.work.status')='succeeded'",
    )?;
    sessions.iter().try_fold(0, |total, id| {
        query
            .query_row([id], |row| row.get::<_, i64>(0))
            .map(|bytes| total + bytes)
    })
}

impl Engine {
    /// Estimate a proposed period without saving it. A preview never authorizes deletion.
    pub fn preview_output_deletion(&self, days: u32) -> Result<OutputDeletionPreview, String> {
        if !matches!(days, 7 | 14 | 30 | 90) {
            return Err("Choose 7, 14, 30 or 90 days".into());
        }
        let state = self.0.lock_state()?;
        let store = state
            .store
            .as_ref()
            .filter(|_| !state.closing && Self::history_readable(&state))
            .ok_or("History is unavailable")?;
        let cutoff = state.archive_now() - f64::from(days) * DAY_MS;
        let sessions: Vec<_> = state
            .sessions
            .keys()
            .filter(|id| state.output_is_idle(id, cutoff))
            .cloned()
            .collect();
        // Pin a WAL snapshot while eligibility and the database still agree. Release
        // the engine before scanning so a long history does not stall streaming.
        let reader = Connection::open_with_flags(&store.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        reader
            .execute_batch("BEGIN; SELECT 1 FROM paging_items LIMIT 1;")
            .map_err(|e| e.to_string())?;
        drop(state);
        let bytes = output_bytes(&reader, &sessions).map_err(|e| e.to_string())?;
        Ok(OutputDeletionPreview {
            byte_length: bytes.to_string(),
        })
    }
}

#[cfg(test)]
#[path = "history_output_retention_tests.rs"]
mod tests;
