//! Append only a verified extension of this Session's own saved messages.
use super::{Author, Engine, ExternalHistory, ExternalSession, STALE, admission};
use crate::{State, history_index::compare_text_parts, history_store::MESSAGE_ITEMS};
use bytebite_code_contracts::{EntityUpdate, SessionSummary, TurnStatus};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};

const CONFLICT: &str = "Local history differs from this session. Neither history was changed.";
const BUSY: &str = "Finish work and quit both clients, then reopen ByteBite to check for messages.";
const UNAVAILABLE: &str = "Saved history is unavailable.";

pub(super) struct Refresh<'a> {
    cancelled: &'a dyn Fn() -> bool,
    pub native: String,
    pub added: u32,
    summary: SessionSummary,
    next_turn: u64,
    next_item: u64,
    store: PathBuf,
}

impl Engine {
    pub fn refresh_external_session(&self, id: &str) -> Result<u32, String> {
        self.refresh_external_session_until_cancelled(id, &|| false)
    }

    /// Polled under the admission lock. Only read a cancellation flag or
    /// deadline here, never call back into the engine.
    pub fn refresh_external_session_until_cancelled(
        &self,
        id: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, String> {
        let state = self.0.lock_state()?;
        let session = state.sessions.get(id).ok_or(STALE)?;
        let summary = &session.summary;
        let native = summary
            .provider_conversation_reference
            .as_ref()
            .or_else(|| {
                summary
                    .external_origin
                    .as_ref()
                    .map(|origin| &origin.conversation_id)
            })
            .filter(|id| uuid::Uuid::parse_str(id).is_ok())
            .ok_or(STALE)?;
        let mut target = Refresh {
            cancelled,
            native: native.clone(),
            added: 0,
            summary: summary.clone(),
            next_turn: session.next_turn,
            next_item: session.next_item,
            store: state.store.as_ref().ok_or(UNAVAILABLE)?.path.clone(),
        };
        target.check(&state)?;
        drop(state);
        let project = target.summary.project_id.clone().ok_or(STALE)?;
        let instance = target.summary.provider_instance.clone();
        self.scan_external(&project, &instance, None, None, Some(&mut target), None)?;
        Ok(target.added)
    }
}

impl Refresh<'_> {
    pub(super) fn check(&self, state: &State) -> Result<(), String> {
        let id = &self.summary.id;
        let session = state.sessions.get(id).ok_or(STALE)?;
        if state.closing
            || Engine::storage_failed(state)
            || state.deleting_sessions.contains(id)
            || state.has_runtime(id)
            || state.archive_blocker(id).is_some()
            || self.summary.archive.is_some()
            || !self.summary.queue.entries.is_empty()
            || self.summary.latest_turn_status != TurnStatus::Completed
            || self.summary.delegated_by.is_some()
            || self.summary.fork.is_some()
            || self.summary.worktree.is_some()
            || self.summary.limit.is_some()
        {
            return Err(BUSY.into());
        }
        if session.summary != self.summary
            || session.next_turn != self.next_turn
            || session.next_item != self.next_item
            || (self.cancelled)()
        {
            return Err(STALE.into());
        }
        Ok(())
    }

    // Use one read snapshot outside the engine lock. No tool output or other
    // session is loaded. Before committing, recheck the Session and file.
    fn prefix(&self, history: &ExternalHistory) -> Result<usize, String> {
        let reader = Connection::open_with_flags(&self.store, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| UNAVAILABLE)?;
        reader
            .busy_timeout(std::time::Duration::from_millis(250))
            .map_err(|_| UNAVAILABLE)?;
        reader.execute_batch("BEGIN").map_err(|_| UNAVAILABLE)?;
        let mut query = reader.prepare(&format!(
            r#"SELECT m.kind,t.id,t.byte_length FROM
               (SELECT id,session_id,kind,position FROM paging_items WHERE session_id=?1 AND {MESSAGE_ITEMS}) m
               LEFT JOIN paging_texts t ON t.session_id=m.session_id AND t.owner_id=m.id AND t.field='text'
               ORDER BY m.position LIMIT 201"#
        )).map_err(|_| UNAVAILABLE)?;
        let mut rows = query.query([&self.summary.id]).map_err(|_| UNAVAILABLE)?;
        let mut count = 0;
        let mut remaining = 32 * 1024 * 1024_usize;
        while let Some(row) = rows.next().map_err(|_| UNAVAILABLE)? {
            let message = history.messages.get(count).ok_or(CONFLICT)?;
            let kind: String = row.get(0).map_err(|_| CONFLICT)?;
            let text: String = row.get(1).map_err(|_| CONFLICT)?;
            let bytes: i64 = row.get(2).map_err(|_| CONFLICT)?;
            let bytes = usize::try_from(bytes).map_err(|_| CONFLICT)?;
            remaining = remaining.checked_sub(bytes).ok_or(CONFLICT)?;
            if (kind == "\"userMessage\"") != (message.author == Author::User)
                || bytes < message.text.len()
                || !compare_text_parts(&reader, &text, &message.text, bytes)
                    .map_err(|_| CONFLICT)?
            {
                return Err(CONFLICT.into());
            }
            count += 1;
        }
        if count == 0 {
            return Err(CONFLICT.into());
        }
        Ok(count)
    }

    pub(super) fn prepare(
        &self,
        entry: &ExternalSession,
        history: &mut ExternalHistory,
        home: &Path,
        project: &str,
        family: &str,
    ) -> Result<(Vec<EntityUpdate>, u32), String> {
        let mut summary = self.summary.clone();
        if summary.provider_config_home.as_deref() != Some(home)
            || summary.workspace != project
            || summary.provider != family
        {
            return Err(STALE.into());
        }
        if entry.omitted != 0 {
            return Err("History is too long to compare safely. No messages were added.".into());
        }
        if !history.settled
            || history
                .messages
                .last()
                .is_none_or(|m| m.author != Author::Assistant)
        {
            return Err("Wait for the original client to finish its reply, then try again.".into());
        }
        let prefix = self.prefix(history)?;
        history.messages.drain(..prefix);
        let added = history.messages.len() as u32;
        if let Some(origin) = summary.external_origin.as_mut() {
            origin.revision.clone_from(&entry.revision);
        }
        if added == 0 {
            let updates = if summary == self.summary {
                vec![]
            } else {
                vec![EntityUpdate::SessionChanged { session: summary }]
            };
            return Ok((updates, 0));
        }
        if history.messages[0].author != Author::User
            || self.next_turn + u64::from(added) > u64::from(u32::MAX)
            || self.next_item + u64::from(added) > u64::from(u32::MAX)
        {
            return Err(CONFLICT.into());
        }
        let (turns, items) = admission::messages(
            history,
            &summary.id,
            summary.latest_model_selection.clone(),
            self.next_turn as u32,
            self.next_item as u32,
        )?;
        summary.latest_turn_started_at_ms = turns.last().map(|turn| turn.started_at_ms);
        summary.latest_turn_compaction = None;
        summary.latest_steer = None;
        summary.latest_turn_preview = None;
        summary.last_activity_at_ms = summary.last_activity_at_ms.max(entry.modified_ms as f64);
        let mut updates = vec![EntityUpdate::SessionChanged { session: summary }];
        updates.extend(admission::events(&self.summary.id, turns, items));
        Ok((updates, added))
    }
}
