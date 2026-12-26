//! Preview and bounded removal of old output (GEN-388).
use super::{
    Engine, State,
    session_archive::{DAY_MS, inactivity_anchor},
};
use bytebite_code_contracts::{HistoryItem, OutputDeletionPreview};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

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

const ELIGIBLE: &str = "FROM paging_texts t JOIN paging_items i
           ON i.id=t.owner_id AND i.session_id=t.session_id
         WHERE t.session_id=?1 AND t.field='output' AND t.byte_length>4096
           AND i.completed=1
           AND json_extract(i.header,'$.kind') IN ('commandExecution','tool','mcpToolCall','webSearch')
           AND json_extract(i.header,'$.work.status')='succeeded'";

// Only metadata is needed, even for output spanning many text parts.
fn output_bytes(reader: &Connection, sessions: &[String]) -> rusqlite::Result<i64> {
    let mut query = reader.prepare(&format!(
        "SELECT coalesce(sum(t.byte_length), 0) {ELIGIBLE}"
    ))?;
    sessions.iter().try_fold(0, |total, id| {
        query
            .query_row([id], |row| row.get::<_, i64>(0))
            .map(|bytes| total + bytes)
    })
}

fn valid_period(days: u32) -> bool {
    matches!(days, 7 | 14 | 30 | 90)
}

impl State {
    /// The worker supplies candidate IDs, never trusted eligibility. The engine
    /// lock protects Session activity through commit. Only committed projections
    /// may be published to readers.
    #[cfg_attr(not(test), allow(dead_code))] // GEN-388: scheduled worker follows separately.
    fn delete_output_batch(
        &self,
        session: &str,
        candidates: &[String],
    ) -> Result<Vec<HistoryItem>, String> {
        if self.closing || Engine::storage_failed(self) {
            return Ok(vec![]);
        }
        let store = self.store.as_ref().ok_or("History is unavailable")?;
        let tx = store
            .connection
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        let Some(days) = self
            .settings
            .get("general.deleteOutputAfterDays")
            .and_then(|setting| setting.value.as_u64())
            .and_then(|days| u32::try_from(days).ok())
            .filter(|days| valid_period(*days))
        else {
            return Ok(vec![]);
        };
        let now = self.archive_now();
        if !self.output_is_idle(session, now - f64::from(days) * DAY_MS) {
            return Ok(vec![]);
        }

        let mut changed = Vec::new();
        {
            let mut lookup = tx
                .prepare(&format!("SELECT i.turn_id,i.kind {ELIGIBLE} AND i.id=?2"))
                .map_err(|e| e.to_string())?;
            for id in candidates.iter().take(16) {
                let Some((turn, kind)) = lookup
                    .query_row(params![session, id], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    })
                    .optional()
                    .map_err(|e| e.to_string())?
                else {
                    continue;
                };
                let kind = serde_json::from_str(&kind).map_err(|e| e.to_string())?;
                let read = || {
                    store
                        .stored_item(session, &turn, id, kind, true)
                        .map_err(|_| "Invalid saved output header".to_string())
                };
                // Validate the saved text identity before removing any parts.
                read()?;
                let output = super::history_index::put_text(&tx, session, id, "output", "")?;
                // Patch only these fields. In particular the delegated task id
                // cannot be reconstructed from the now empty output.
                let count = tx
                    .execute(
                        "UPDATE paging_items SET header=json_set(header,
                     '$.work.output',json(?1),'$.work.outputDeletedAtMs',?2)
                     WHERE session_id=?3 AND id=?4",
                        params![
                            serde_json::to_string(&output).map_err(|e| e.to_string())?,
                            now,
                            session,
                            id
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                if count != 1 {
                    return Err("Saved output header was not updated".into());
                }
                changed.push(read()?);
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(changed)
    }
}

impl Engine {
    /// Estimate a proposed period without saving it. A preview never authorizes deletion.
    pub fn preview_output_deletion(&self, days: u32) -> Result<OutputDeletionPreview, String> {
        if !valid_period(days) {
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
