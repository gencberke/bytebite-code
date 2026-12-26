//! Preview and bounded removal of old output (GEN-388).
use super::{
    Engine, EngineUpdate, Inner, LocalError, State, history_space,
    session_archive::{DAY_MS, inactivity_anchor},
};
use bytebite_code_contracts::{HistoryItem, OutputDeletionPreview};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use std::{
    sync::{Arc, Weak, mpsc},
    thread,
    time::{Duration, Instant},
};

pub(super) const KEY: &str = "general.deleteOutputAfterDays";
// Keep the lock short even when a call spans many pages. Sixteen calls
// delayed concurrent commits beyond the 5 ms p95 budget on the test Mac.
const BATCH: usize = 2;

pub(super) fn period(value: &serde_json::Value) -> Option<u32> {
    u32::try_from(value.as_u64()?)
        .ok()
        .filter(|days| valid_period(*days))
}

impl State {
    pub(super) fn output_days(&self) -> Option<u32> {
        self.settings.get(KEY).and_then(|s| period(&s.value))
    }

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

// Start with the sparse large-output index. Only those candidates need
// JSON checks, both for the preview and on subsequent idle passes.
const ELIGIBLE: &str = "FROM paging_texts t CROSS JOIN paging_items i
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
        let Some(days) = self.output_days() else {
            return Ok(vec![]);
        };
        let now = self.archive_now();
        if !self.output_is_idle(session, now - f64::from(days) * DAY_MS) {
            return Ok(vec![]);
        }

        let mut changed = Vec::new();
        {
            let mut lookup = tx
                .prepare(&format!(
                    "SELECT i.turn_id,i.kind {ELIGIBLE} AND t.owner_id=?2"
                ))
                .map_err(|e| e.to_string())?;
            for id in candidates.iter().take(BATCH) {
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
        if !changed.is_empty() {
            let sequence = self
                .sequence
                .checked_add(changed.len() as u32)
                .ok_or("History sequence exhausted")?;
            tx.execute("UPDATE metadata SET sequence=?1 WHERE id=1", [sequence])
                .map_err(|e| e.to_string())?;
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

// Dropping the sender wakes the hour wait or batch rest. The thread id also
// fences a read already in flight when the period changes or the app quits.
pub(super) struct Worker {
    id: thread::ThreadId,
    _wake: mpsc::Sender<()>,
}

impl Engine {
    pub(super) fn schedule_output_cleanup(&self, state: &mut State) {
        state.output_worker = None;
        if !state.startup_checks_started
            || state.runtime_recovery_error.is_some()
            || state.closing
            || state.output_days().is_none()
            || Self::storage_failed(state)
        {
            return;
        }
        let inner = Arc::downgrade(&self.0);
        let (wake, wait) = mpsc::channel();
        match thread::Builder::new()
            .name("history-output".into())
            .spawn(move || {
                loop {
                    if run_pass(&inner, &wait).is_err()
                        && let Some(inner) = inner.upgrade()
                    {
                        Engine(inner).record_local_error(LocalError::OutputCleanup);
                    }
                    if wait.recv_timeout(Duration::from_secs(3600))
                        != Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
            }) {
            Ok(handle) => {
                state.output_worker = Some(Worker {
                    id: handle.thread().id(),
                    _wake: wake,
                })
            }
            Err(_) => self.record_local_error(LocalError::OutputCleanup),
        }
    }
}

fn current(state: &State) -> bool {
    !state.closing
        && !Engine::storage_failed(state)
        && state
            .output_worker
            .as_ref()
            .is_some_and(|w| w.id == thread::current().id())
}

fn cleanup_candidates(reader: &Connection) -> rusqlite::Result<rusqlite::Statement<'_>> {
    reader.prepare(&format!(
        "SELECT t.owner_id {ELIGIBLE}
        AND t.owner_id>?2 ORDER BY t.owner_id LIMIT {BATCH}"
    ))
}

fn run_pass(inner: &Weak<Inner>, wait: &mpsc::Receiver<()>) -> Result<(), String> {
    let (path, sessions) = {
        let Some(engine) = inner.upgrade() else {
            return Ok(());
        };
        let state = engine.lock_state()?;
        if !current(&state) {
            return Ok(());
        }
        let Some(days) = state.output_days() else {
            return Ok(());
        };
        let cutoff = state.archive_now() - f64::from(days) * DAY_MS;
        let ids = state
            .sessions
            .keys()
            .filter(|id| state.output_is_idle(id, cutoff))
            .cloned()
            .collect::<Vec<_>>();
        (
            state
                .store
                .as_ref()
                .ok_or("History is unavailable")?
                .path
                .clone(),
            ids,
        )
    };
    if sessions.is_empty() {
        return Ok(());
    }
    // Scan outside the lock. Finish each read before writing so checkpoints
    // can advance even while removing a large backlog.
    let reader = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let mut query = cleanup_candidates(&reader).map_err(|e| e.to_string())?;
    for session in sessions {
        // Item IDs are unique and stable while deleting text. A pass
        // never has to walk back over previously examined outputs.
        let mut after = String::new();
        loop {
            if wait
                .try_recv()
                .is_err_and(|e| e == mpsc::TryRecvError::Disconnected)
            {
                return Ok(());
            }
            let mut ids = Vec::new();
            {
                let mut rows = query
                    .query(params![session, after])
                    .map_err(|e| e.to_string())?;
                while let Some(row) = rows.next().map_err(|e| e.to_string())? {
                    ids.push(row.get::<_, String>(0).map_err(|e| e.to_string())?);
                }
            }
            let Some(last) = ids.last() else {
                break;
            };
            after.clone_from(last);
            let rest = {
                let Some(inner) = inner.upgrade() else {
                    return Ok(());
                };
                let engine = Engine(inner);
                let mut state = engine.0.lock_state()?;
                if !current(&state) || !state.store.as_ref().is_some_and(|s| s.log_has_room()) {
                    return Ok(());
                }
                let start = Instant::now();
                let changes = state.delete_output_batch(&session, &ids)?;
                if changes.is_empty() {
                    break;
                }
                for item in changes {
                    engine.publish_projection(
                        &mut state,
                        EngineUpdate::ItemChanged {
                            session_id: session.clone(),
                            item: Box::new(item),
                        },
                    );
                }
                engine.return_freed_space(&mut state);
                history_space::rest_after(start)
            };
            if wait.recv_timeout(rest) != Err(mpsc::RecvTimeoutError::Timeout) {
                return Ok(());
            }
            if ids.len() < BATCH {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "history_output_retention_tests.rs"]
mod tests;
