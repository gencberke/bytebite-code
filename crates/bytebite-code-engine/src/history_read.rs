//! Store-side keyset and bounded text reads. Runtime overlays are installed at cutover.
#![allow(dead_code)]
use super::prepared_statements::PreparedStatements;
use super::{history_index::TurnHeader, history_store::HistoryStore, live_output::LiveOutputTail};
use bytebite_code_contracts::{
    HistoryFileChange, HistoryItem, HistoryItemCollection, HistoryPage, HistoryQuestionAnswer,
    HistoryQuestionSelection, HistoryReadError, HistoryReadErrorCode, HistoryRequest,
    HistoryTextChunk, HistoryTextRef, HistoryTextValue, HistoryTextWindow, HistoryWindow, ItemKind,
    TurnOverview,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{hash::BuildHasher, io};

#[cfg(test)]
#[derive(Clone, Copy, Default)]
pub(super) struct ReadWork {
    pub page_rows: usize,
    /// SQLite virtual-machine steps for the page and both edge probes, including skipped rows.
    pub page_steps: usize,
    pub header_bytes: usize,
    pub text_rows: usize,
    pub text_bytes: usize,
}
#[cfg(test)]
thread_local! {
    static READ_WORK: std::cell::Cell<ReadWork> = std::cell::Cell::new(ReadWork::default());
}
#[cfg(test)]
pub(super) fn take_read_work() -> ReadWork {
    READ_WORK.with(|work| work.replace(ReadWork::default()))
}

#[cfg(test)]
fn count_page_steps(stmt: &rusqlite::Statement<'_>) {
    // The statement stays prepared, so its counter would span its runs.
    let steps = stmt.reset_status(rusqlite::StatementStatus::VmStep);
    READ_WORK.with(|work| {
        let mut value = work.get();
        value.page_steps += usize::try_from(steps).unwrap_or(0);
        work.set(value);
    });
}

const PAGE_BYTES: usize = 256 * 1024;
const PAGE_CURSOR_RESERVE: usize = 48 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;
const MAX_CURSOR: usize = 4096;

pub(super) fn encoded_json_size(value: &impl Serialize) -> serde_json::Result<usize> {
    struct Counter(usize);

    impl io::Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 = self.0.saturating_add(bytes.len());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut counter = Counter(0);
    serde_json::to_writer(&mut counter, value)?;
    Ok(counter.0)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cursor {
    version: u8,
    epoch: String,
    session_id: String,
    collection: String,
    parent_id: Option<String>,
    revision: Option<String>,
    boundary: String,
}

struct Collection<'a> {
    name: &'static str,
    table: &'static str,
    parent_column: Option<&'static str>,
    parent_id: Option<&'a str>,
    filter: &'static str,
    revision: Option<String>,
}

/// Canonical ordering and ownership come from indexed columns, never a JSON header.
pub(super) struct HistoryRow {
    pub id: String,
    pub session_id: String,
    pub parent_id: Option<String>,
    pub position: u32,
    pub kind: Option<String>,
    pub completed: Option<bool>,
    pub status: Option<String>,
}

struct OverviewLinks {
    items: u32,
    requests: u32,
    notices: u32,
    unfinished: u32,
    user: Option<String>,
    final_item: Option<String>,
    user_length: Option<i64>,
    final_length: Option<i64>,
}

pub(super) trait VerifyProjection {
    fn verify(&self, db: &Connection, row: &HistoryRow) -> Result<(), HistoryReadError>;
}

impl VerifyProjection for HistoryItem {
    fn verify(&self, db: &Connection, row: &HistoryRow) -> Result<(), HistoryReadError> {
        let invalid = || HistoryStore::storage_error(&row.session_id, Some(&row.id));
        // An Item's page is its Turn's, its Session's children (GEN-68) or one child's activity.
        let parent = row.parent_id.as_deref();
        if self.id != row.id
            || self.session_id != row.session_id
            || (parent != Some(self.turn_id.as_str())
                && parent != Some(self.session_id.as_str())
                && (parent.is_none() || parent != self.child_item_id.as_deref()))
            || self.position != row.position
            || row.completed != Some(self.completed)
            || row.kind.as_deref() != serde_json::to_string(&self.kind).ok().as_deref()
        {
            return Err(invalid());
        }
        HistoryStore::verify_owner_texts(
            db,
            &row.session_id,
            &row.id,
            &[
                ("text", Some(&self.text)),
                ("title", self.work.as_ref().map(|work| &work.title)),
                ("output", self.work.as_ref().map(|work| &work.output)),
            ],
        )?;
        Ok(())
    }
}

impl VerifyProjection for HistoryRequest {
    fn verify(&self, db: &Connection, row: &HistoryRow) -> Result<(), HistoryReadError> {
        let invalid = || HistoryStore::storage_error(&row.session_id, Some(&row.id));
        if self.id != row.id
            || Some(self.turn_id.as_str()) != row.parent_id.as_deref()
            || self.position != row.position
            || row.status.as_deref() != serde_json::to_string(&self.status).ok().as_deref()
        {
            return Err(invalid());
        }
        if let Some(item_id) = &self.item_id {
            let exists: bool = db
                .prepare_cached(
                    "SELECT EXISTS(SELECT 1 FROM paging_items WHERE id=?1 AND session_id=?2 AND turn_id=?3)",
                )
                .and_then(|mut stmt| stmt.query_row(params![item_id, row.session_id, self.turn_id], |r| r.get(0)))
                .map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
            if !exists {
                return Err(invalid());
            }
        }
        HistoryStore::verify_owner_texts(
            db,
            &row.session_id,
            &row.id,
            &[
                ("title", Some(&self.title)),
                ("subject", Some(&self.subject)),
                ("selectedOptionLabel", self.selected_option_label.as_ref()),
            ],
        )?;
        Ok(())
    }
}

impl VerifyProjection for HistoryFileChange {
    fn verify(&self, db: &Connection, row: &HistoryRow) -> Result<(), HistoryReadError> {
        if self.id != row.id || self.position != row.position {
            return Err(HistoryStore::storage_error(&row.session_id, Some(&row.id)));
        }
        HistoryStore::verify_text(db, &row.session_id, &row.id, "path", &self.path)?;
        HistoryStore::verify_text(db, &row.session_id, &row.id, "change", &self.change)?;
        HistoryStore::verify_text(db, &row.session_id, &row.id, "diff", &self.diff)
    }
}

impl VerifyProjection for HistoryQuestionAnswer {
    fn verify(&self, db: &Connection, row: &HistoryRow) -> Result<(), HistoryReadError> {
        if self.id != row.id || self.position != row.position {
            return Err(HistoryStore::storage_error(&row.session_id, Some(&row.id)));
        }
        HistoryStore::verify_optional_text(
            db,
            &row.session_id,
            &row.id,
            "header",
            self.header.as_ref(),
        )?;
        HistoryStore::verify_text(db, &row.session_id, &row.id, "prompt", &self.prompt)?;
        HistoryStore::verify_optional_text(
            db,
            &row.session_id,
            &row.id,
            "freeText",
            self.free_text.as_ref(),
        )?;
        Ok(())
    }
}

impl VerifyProjection for HistoryQuestionSelection {
    fn verify(&self, db: &Connection, row: &HistoryRow) -> Result<(), HistoryReadError> {
        if self.id != row.id || self.position != row.position {
            return Err(HistoryStore::storage_error(&row.session_id, Some(&row.id)));
        }
        HistoryStore::verify_text(db, &row.session_id, &row.id, "label", &self.label)
    }
}

pub(super) fn verify_turn_header(
    db: &Connection,
    row: &HistoryRow,
    turn: &TurnHeader,
) -> Result<(), HistoryReadError> {
    let invalid = || HistoryStore::storage_error(&row.session_id, Some(&row.id));
    if turn.id != row.id
        || turn.session_id != row.session_id
        || turn.position != row.position
        || !turn.valid_changes()
        || !turn.valid_failure_detail()
        || turn
            .resolved_model
            .as_ref()
            .is_some_and(|model| !super::provider_ingest::valid_resolved_model(model))
        || turn
            .progress
            .as_ref()
            .is_some_and(|progress| !progress.is_valid())
        || row.status.as_deref() != serde_json::to_string(&turn.status).ok().as_deref()
    {
        return Err(invalid());
    }
    HistoryStore::verify_owner_texts(
        db,
        &row.session_id,
        &row.id,
        &[
            ("modelProvider", Some(&turn.model_provider)),
            ("modelId", Some(&turn.model_id)),
            ("modelEffort", turn.model_effort.as_ref()),
            ("runtimeMode", Some(&turn.runtime_mode)),
            ("error", turn.error.as_ref()),
        ],
    )
}

trait Epochize {
    fn epochize(&mut self, epoch: &str);
}
fn value_epoch(value: &mut HistoryTextValue, epoch: &str) {
    value.text_ref.revision = format!("{epoch}:{}", value.text_ref.revision);
}
impl Epochize for HistoryItem {
    fn epochize(&mut self, epoch: &str) {
        value_epoch(&mut self.text, epoch);
        if let Some(work) = &mut self.work {
            value_epoch(&mut work.title, epoch);
            value_epoch(&mut work.output, epoch);
        }
    }
}
impl Epochize for HistoryRequest {
    fn epochize(&mut self, epoch: &str) {
        value_epoch(&mut self.title, epoch);
        value_epoch(&mut self.subject, epoch);
        if let Some(value) = &mut self.selected_option_label {
            value_epoch(value, epoch);
        }
    }
}
impl Epochize for HistoryFileChange {
    fn epochize(&mut self, epoch: &str) {
        value_epoch(&mut self.path, epoch);
        value_epoch(&mut self.change, epoch);
        value_epoch(&mut self.diff, epoch);
    }
}
impl Epochize for HistoryQuestionAnswer {
    fn epochize(&mut self, epoch: &str) {
        if let Some(value) = &mut self.header {
            value_epoch(value, epoch);
        }
        value_epoch(&mut self.prompt, epoch);
        if let Some(value) = &mut self.free_text {
            value_epoch(value, epoch);
        }
    }
}
impl Epochize for HistoryQuestionSelection {
    fn epochize(&mut self, epoch: &str) {
        value_epoch(&mut self.label, epoch);
    }
}

pub(super) enum LiveText<'a> {
    Str(&'a str),
    /// The authenticated prefix can end before the latest tail.
    Output(&'a LiveOutputTail, usize),
}

impl LiveText<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Str(text) => text.len(),
            Self::Output(_, length) => *length,
        }
    }

    fn is_char_boundary(&self, index: usize) -> bool {
        match self {
            Self::Str(text) => text.is_char_boundary(index),
            Self::Output(tail, _) => tail.is_char_boundary(index),
        }
    }

    fn slice(&self, start: usize, end: usize) -> String {
        match self {
            Self::Str(text) => text[start..end].to_string(),
            Self::Output(tail, _) => tail.slice(start, end),
        }
    }
}

impl HistoryStore {
    pub(super) fn read_error(
        session: &str,
        entity: Option<&str>,
        code: HistoryReadErrorCode,
        message: &str,
    ) -> HistoryReadError {
        HistoryReadError {
            code,
            message: message.into(),
            session_id: session.into(),
            entity_id: entity.map(str::to_string),
        }
    }
    pub(super) fn storage_error(session: &str, entity: Option<&str>) -> HistoryReadError {
        Self::read_error(
            session,
            entity,
            HistoryReadErrorCode::StorageUnavailable,
            "Saved history could not be read",
        )
    }
    pub(super) fn sql_read_error(
        cause: rusqlite::Error,
        mut failure: HistoryReadError,
    ) -> HistoryReadError {
        // Contention with another connection does not invalidate saved data.
        // Keep all other failures on the existing storage-failure path.
        if let rusqlite::Error::SqliteFailure(cause, _) = cause
            && matches!(
                cause.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            )
        {
            failure.code = HistoryReadErrorCode::ReadUnavailable;
            failure.message = "Saved history is temporarily busy. Retry to continue.".into();
        }
        failure
    }
    /// Verify all text fields of one `(session_id, owner_id)` in a single
    /// indexed range scan over `UNIQUE(session_id, owner_id, field)`, checking
    /// both required field integrity and optional field absence.
    pub(super) fn verify_owner_texts(
        db: &Connection,
        session: &str,
        owner: &str,
        expected: &[(&str, Option<&HistoryTextValue>)],
    ) -> Result<(), HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(owner));
        let mut stmt = db
            .prepare_cached(
                "SELECT CASE WHEN length(CAST(field AS BLOB))<=128 THEN field END,
                        length(CAST(field AS BLOB)),
                        CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,
                        CASE WHEN length(CAST(revision AS BLOB))<=128 THEN revision END,
                        byte_length,
                        length(CAST(preview AS BLOB)),
                        CASE WHEN length(CAST(preview AS BLOB))<=512 THEN preview END
                 FROM paging_texts WHERE session_id=?1 AND owner_id=?2",
            )
            .map_err(|error| Self::sql_read_error(error, invalid()))?;
        let mut rows = stmt
            .query(params![session, owner])
            .map_err(|error| Self::sql_read_error(error, invalid()))?;
        let mut matched = [false; 8];
        debug_assert!(expected.len() <= matched.len());
        while let Some(row) = rows
            .next()
            .map_err(|error| Self::sql_read_error(error, invalid()))?
        {
            let field: Option<String> = row
                .get(0)
                .map_err(|error| Self::sql_read_error(error, invalid()))?;
            let field_length: i64 = row
                .get(1)
                .map_err(|error| Self::sql_read_error(error, invalid()))?;
            if field_length > 128 {
                return Err(invalid());
            }
            let Some(field) = field else {
                return Err(invalid());
            };
            let Some(index) = expected.iter().position(|(name, _)| *name == field) else {
                continue;
            };
            let Some(value) = expected[index].1 else {
                return Err(invalid());
            };
            let id: Option<String> = row
                .get(2)
                .map_err(|error| Self::sql_read_error(error, invalid()))?;
            let revision: Option<String> = row
                .get(3)
                .map_err(|error| Self::sql_read_error(error, invalid()))?;
            let length: i64 = row
                .get(4)
                .map_err(|error| Self::sql_read_error(error, invalid()))?;
            let preview_length: i64 = row
                .get(5)
                .map_err(|error| Self::sql_read_error(error, invalid()))?;
            let preview: Option<String> = row
                .get(6)
                .map_err(|error| Self::sql_read_error(error, invalid()))?;
            let (Some(id), Some(revision), Some(preview)) = (id, revision, preview) else {
                return Err(invalid());
            };
            if id != value.text_ref.id
                || length < 0
                || !(0..=512).contains(&preview_length)
                || preview.len() as i64 != preview_length
                || preview_length > length
                || value.text_ref.revision != revision
                || value.byte_length != length.to_string()
                || value.preview != preview
                || value.complete != (preview_length == length)
            {
                return Err(invalid());
            }
            matched[index] = true;
        }
        for (index, (_, value)) in expected.iter().enumerate() {
            if value.is_some() && !matched[index] {
                return Err(invalid());
            }
        }
        Ok(())
    }
    pub(super) fn verify_text(
        db: &Connection,
        session: &str,
        owner: &str,
        field: &str,
        value: &HistoryTextValue,
    ) -> Result<(), HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(owner));
        let stored: Option<(String, i64, i64, String)> = db
            .prepare_cached(
                "SELECT CASE WHEN length(CAST(revision AS BLOB))<=128 THEN revision END,
                        byte_length,length(CAST(preview AS BLOB)),
                        CASE WHEN length(CAST(preview AS BLOB))<=512 THEN preview END
                 FROM paging_texts WHERE id=?1 AND session_id=?2 AND owner_id=?3 AND field=?4",
            )
            .and_then(|mut stmt| {
                stmt.query_row(params![value.text_ref.id, session, owner, field], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
            })
            .optional()
            .map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
        let (revision, length, preview_length, preview) = stored.ok_or_else(invalid)?;
        if length < 0
            || !(0..=512).contains(&preview_length)
            || preview.len() as i64 != preview_length
            || preview_length > length
            || value.text_ref.revision != revision
            || value.byte_length != length.to_string()
            || value.preview != preview
            || value.complete != (preview_length == length)
        {
            return Err(invalid());
        }
        Ok(())
    }
    pub(super) fn verify_optional_text(
        db: &Connection,
        session: &str,
        owner: &str,
        field: &str,
        value: Option<&HistoryTextValue>,
    ) -> Result<(), HistoryReadError> {
        if let Some(value) = value {
            return Self::verify_text(db, session, owner, field, value);
        }
        let exists: bool = db.prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM paging_texts WHERE session_id=?1 AND owner_id=?2 AND field=?3)",
        ).and_then(|mut stmt| stmt.query_row(params![session,owner,field], |r| r.get(0)))
            .map_err(|error| Self::sql_read_error(error, Self::storage_error(session,Some(owner))))?;
        if exists {
            Err(Self::storage_error(session, Some(owner)))
        } else {
            Ok(())
        }
    }
    fn require_session(&self, session: &str) -> Result<(), HistoryReadError> {
        let exists: bool = self
            .connection
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM paging_positions WHERE session_id=?1)")
            .and_then(|mut stmt| stmt.query_row([session], |row| row.get(0)))
            .map_err(|error| Self::sql_read_error(error, Self::storage_error(session, None)))?;
        if exists {
            Ok(())
        } else {
            Err(Self::read_error(
                session,
                None,
                HistoryReadErrorCode::SessionNotFound,
                "Session not found",
            ))
        }
    }
    pub(super) fn require_parent(
        &self,
        session: &str,
        table: &str,
        parent: &str,
    ) -> Result<(), HistoryReadError> {
        self.require_session(session)?;
        let exists: bool = self
            .connection
            .query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id=?1 AND session_id=?2)"),
                params![parent, session],
                |r| r.get(0),
            )
            .map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, Some(parent)))
            })?;
        if exists {
            Ok(())
        } else {
            Err(Self::read_error(
                session,
                Some(parent),
                HistoryReadErrorCode::EntityNotFound,
                "History parent not found",
            ))
        }
    }
    fn cursor(
        &self,
        session: &str,
        collection: &Collection<'_>,
        boundary: u64,
    ) -> Result<String, HistoryReadError> {
        let payload = serde_json::to_string(&Cursor {
            version: 1,
            epoch: self.epoch.clone(),
            session_id: session.into(),
            collection: collection.name.into(),
            parent_id: collection.parent_id.map(str::to_string),
            revision: collection.revision.clone(),
            boundary: boundary.to_string(),
        })
        .map_err(|_| Self::storage_error(session, collection.parent_id))?;
        let cursor = format!("{payload}.{:016x}", self.cursor_key.hash_one(&payload));
        if cursor.len() > MAX_CURSOR {
            return Err(Self::storage_error(session, collection.parent_id));
        }
        Ok(cursor)
    }
    fn boundary(
        &self,
        session: &str,
        collection: &Collection<'_>,
        cursor: &str,
    ) -> Result<u64, HistoryReadError> {
        let invalid = || {
            Self::read_error(
                session,
                collection.parent_id,
                HistoryReadErrorCode::InvalidCursor,
                "Invalid history cursor",
            )
        };
        if cursor.len() > MAX_CURSOR {
            return Err(invalid());
        }
        let (payload, mac) = cursor.rsplit_once('.').ok_or_else(invalid)?;
        let parsed: Cursor = serde_json::from_str(payload).map_err(|_| invalid())?;
        if parsed.version != 1 || parsed.epoch != self.epoch {
            return Err(Self::read_error(
                session,
                collection.parent_id,
                HistoryReadErrorCode::ExpiredCursor,
                "History cursor has expired",
            ));
        }
        if format!("{:016x}", self.cursor_key.hash_one(payload)) != mac
            || parsed.session_id != session
            || parsed.collection != collection.name
            || parsed.parent_id.as_deref() != collection.parent_id
        {
            return Err(invalid());
        }
        if parsed.revision != collection.revision {
            return Err(Self::read_error(
                session,
                collection.parent_id,
                HistoryReadErrorCode::StaleContent,
                "History content has changed",
            ));
        }
        parsed.boundary.parse().map_err(|_| invalid())
    }
    fn query_filter(collection: &Collection<'_>) -> String {
        match collection.parent_column {
            Some(column) => format!("session_id=?1 AND {column}=?2 {}", collection.filter),
            None => format!("session_id=?1 AND ?2=?2 {}", collection.filter),
        }
    }
    fn anchor(
        &self,
        session: &str,
        collection: &Collection<'_>,
        id: &str,
    ) -> Result<u32, HistoryReadError> {
        let sql = format!(
            "SELECT position FROM {} WHERE {} AND id=?3",
            collection.table,
            Self::query_filter(collection)
        );
        self.connection
            .query_row(
                &sql,
                params![session, collection.parent_id.unwrap_or(""), id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
            })?
            .ok_or_else(|| {
                Self::read_error(
                    session,
                    Some(id),
                    HistoryReadErrorCode::EntityNotFound,
                    "History anchor not found",
                )
            })
    }
    fn has_edge(
        &self,
        session: &str,
        collection: &Collection<'_>,
        position: u32,
        older: bool,
    ) -> Result<bool, HistoryReadError> {
        let comparison = if older { "<" } else { ">" };
        let sql = format!(
            "SELECT EXISTS(SELECT 1 FROM {} WHERE {} AND position {comparison} ?3)",
            collection.table,
            Self::query_filter(collection)
        );
        let error =
            |cause| Self::sql_read_error(cause, Self::storage_error(session, collection.parent_id));
        let mut stmt = self.connection.prepare_cached(&sql).map_err(error)?;
        let found = stmt
            .query_row(
                params![session, collection.parent_id.unwrap_or(""), position],
                |r| r.get(0),
            )
            .map_err(error)?;
        #[cfg(test)]
        count_page_steps(&stmt);
        Ok(found)
    }
    fn page<T: Serialize>(
        &self,
        session: &str,
        sequence: u32,
        collection: Collection<'_>,
        window: HistoryWindow,
        mut decode: impl FnMut(&str, &HistoryRow) -> Result<T, HistoryReadError>,
    ) -> Result<HistoryPage<T>, HistoryReadError> {
        let (comparison, boundary, descending, limit) = match window {
            HistoryWindow::First => (
                ">=",
                0,
                false,
                if collection.name == "turns" { 3 } else { 100 },
            ),
            HistoryWindow::Latest => (
                "<=",
                u32::MAX,
                true,
                if collection.name == "turns" { 3 } else { 100 },
            ),
            HistoryWindow::Before { cursor } => (
                "<",
                self.boundary(session, &collection, &cursor)?
                    .try_into()
                    .map_err(|_| {
                        Self::read_error(
                            session,
                            collection.parent_id,
                            HistoryReadErrorCode::InvalidCursor,
                            "Invalid history cursor",
                        )
                    })?,
                true,
                if collection.name == "turns" { 1 } else { 100 },
            ),
            HistoryWindow::After { cursor } => (
                ">",
                self.boundary(session, &collection, &cursor)?
                    .try_into()
                    .map_err(|_| {
                        Self::read_error(
                            session,
                            collection.parent_id,
                            HistoryReadErrorCode::InvalidCursor,
                            "Invalid history cursor",
                        )
                    })?,
                false,
                if collection.name == "turns" { 1 } else { 100 },
            ),
            // The navigator resolves one immutable Turn position without loading intervening pages.
            HistoryWindow::AtTurn { position } if collection.name == "turns" => {
                ("=", position, false, 1)
            }
            HistoryWindow::AtTurn { .. } => {
                return Err(Self::read_error(
                    session,
                    collection.parent_id,
                    HistoryReadErrorCode::InvalidCursor,
                    "Turn positions only address Session history",
                ));
            }
            HistoryWindow::Around { anchor_id } => {
                let anchor = self.anchor(session, &collection, &anchor_id)?;
                let start = if collection.name == "turns" {
                    let sql = format!(
                        "SELECT position FROM {} WHERE {} AND position<?3 ORDER BY position DESC LIMIT 1",
                        collection.table,
                        Self::query_filter(&collection)
                    );
                    self.connection
                        .query_row(
                            &sql,
                            params![session, collection.parent_id.unwrap_or(""), anchor],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|error| {
                            Self::sql_read_error(
                                error,
                                Self::storage_error(session, collection.parent_id),
                            )
                        })?
                        .unwrap_or(anchor)
                } else {
                    anchor
                };
                (
                    ">=",
                    start,
                    false,
                    if collection.name == "turns" { 3 } else { 100 },
                )
            }
        };
        let order = if descending { "DESC" } else { "ASC" };
        let parent = collection.parent_column.map_or_else(
            || "NULL".to_string(),
            |column| format!("CASE WHEN length(CAST({column} AS BLOB))<=4096 THEN {column} END"),
        );
        let kind = if collection.table == "paging_items" {
            "CASE WHEN length(CAST(kind AS BLOB))<=128 THEN kind END"
        } else {
            "NULL"
        };
        let completed = if collection.table == "paging_items" {
            "completed"
        } else {
            "NULL"
        };
        let status = if matches!(collection.table, "paging_turns" | "paging_requests") {
            "CASE WHEN length(CAST(status AS BLOB))<=128 THEN status END"
        } else {
            "NULL"
        };
        let sql = format!(
            "SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,CASE WHEN length(CAST(session_id AS BLOB))<=4096 THEN session_id END,{parent},position,{kind},{completed},{status},length(CAST(header AS BLOB)),CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM {} WHERE {} AND position {comparison} ?3 ORDER BY position {order} LIMIT ?4",
            collection.table,
            Self::query_filter(&collection)
        );
        let mut stmt = self.connection.prepare_cached(&sql).map_err(|error| {
            Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
        })?;
        let mut rows = stmt
            .query(params![
                session,
                collection.parent_id.unwrap_or(""),
                boundary,
                limit
            ])
            .map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
            })?;
        let mut entries = Vec::new();
        let mut positions = Vec::new();
        let mut encoded = 0_usize;
        while let Some(row) = rows.next().map_err(|error| {
            Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
        })? {
            let identity = HistoryRow {
                id: row.get(0).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
                })?,
                session_id: row.get(1).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
                })?,
                parent_id: row.get(2).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
                })?,
                position: row.get(3).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
                })?,
                kind: row.get(4).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
                })?,
                completed: row.get(5).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
                })?,
                status: row.get(6).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
                })?,
            };
            if identity.session_id != session
                || identity.parent_id.as_deref() != collection.parent_id
            {
                return Err(Self::storage_error(session, Some(&identity.id)));
            }
            let length: i64 = row.get(7).map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
            })?;
            if length < 0 || length > PAGE_BYTES as i64 {
                return Err(Self::storage_error(session, collection.parent_id));
            }
            let header: String = row.get(8).map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, collection.parent_id))
            })?;
            #[cfg(test)]
            READ_WORK.with(|work| {
                let mut value = work.get();
                value.page_rows += 1;
                value.header_bytes += header.len();
                work.set(value);
            });
            let entry = decode(&header, &identity)?;
            let entry_bytes = encoded_json_size(&entry)
                .map_err(|_| Self::storage_error(session, collection.parent_id))?;
            if encoded.saturating_add(entry_bytes) > PAGE_BYTES - PAGE_CURSOR_RESERVE {
                if entries.is_empty() {
                    return Err(Self::storage_error(session, collection.parent_id));
                }
                break;
            }
            encoded += entry_bytes;
            positions.push(identity.position);
            entries.push(entry);
        }
        #[cfg(test)]
        {
            drop(rows);
            count_page_steps(&stmt);
        }
        if descending {
            positions.reverse();
            entries.reverse();
        }
        let (before_cursor, after_cursor, has_older, has_newer) =
            if let (Some(first), Some(last)) = (positions.first(), positions.last()) {
                (
                    Some(self.cursor(session, &collection, u64::from(*first))?),
                    Some(self.cursor(session, &collection, u64::from(*last))?),
                    self.has_edge(session, &collection, *first, true)?,
                    self.has_edge(session, &collection, *last, false)?,
                )
            } else {
                (None, None, false, false)
            };
        let mut page = HistoryPage {
            epoch: self.epoch.clone(),
            sequence,
            session_id: session.into(),
            parent_id: collection.parent_id.map(str::to_string),
            collection_revision: collection.revision,
            entries: Vec::new(),
            before_cursor,
            after_cursor,
            has_older,
            has_newer,
        };
        // The empty envelope already counts the array brackets. Add the exact
        // compact JSON sizes of its entries and the commas between them.
        let envelope_bytes = encoded_json_size(&page)
            .map_err(|_| Self::storage_error(session, page.parent_id.as_deref()))?;
        let separators = entries.len().saturating_sub(1);
        if envelope_bytes.saturating_add(encoded + separators) > PAGE_BYTES {
            return Err(Self::storage_error(session, page.parent_id.as_deref()));
        }
        page.entries = entries;
        Ok(page)
    }
    pub(super) fn stored_item(
        &self,
        session: &str,
        turn: &str,
        id: &str,
        kind: ItemKind,
        completed: bool,
    ) -> Result<HistoryItem, HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(id));
        let (parent, position, stored_kind, stored_completed, header): (
            String,
            u32,
            String,
            bool,
            String,
        ) = self
            .connection
            .prepare_cached(
                "SELECT CASE WHEN length(CAST(turn_id AS BLOB))<=4096 THEN turn_id END,
                        position, CASE WHEN length(CAST(kind AS BLOB))<=128 THEN kind END,
                        completed, CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END
                 FROM paging_items WHERE session_id=?1 AND id=?2",
            )
            .and_then(|mut stmt| {
                stmt.query_row(params![session, id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })
            })
            .map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
        if parent != turn
            || stored_kind != serde_json::to_string(&kind).map_err(|_| invalid())?
            || (completed && !stored_completed)
        {
            return Err(invalid());
        }
        let identity = HistoryRow {
            id: id.into(),
            session_id: session.into(),
            parent_id: Some(parent),
            position,
            kind: Some(stored_kind),
            completed: Some(stored_completed),
            status: None,
        };
        let mut item: HistoryItem = serde_json::from_str(&header).map_err(|_| invalid())?;
        item.verify(&self.connection, &identity)?;
        item.epochize(&self.epoch);
        Ok(item)
    }
    /// Verify and epochize an item row whose header and columns were already
    /// fetched from `paging_items`, avoiding a second lookup on the same row.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn decode_verified_item(
        &self,
        session: &str,
        turn: &str,
        id: &str,
        position: u32,
        stored_kind: String,
        stored_completed: bool,
        header: &str,
    ) -> Result<HistoryItem, HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(id));
        let identity = HistoryRow {
            id: id.into(),
            session_id: session.into(),
            parent_id: Some(turn.into()),
            position,
            kind: Some(stored_kind),
            completed: Some(stored_completed),
            status: None,
        };
        let mut item: HistoryItem = serde_json::from_str(header).map_err(|_| invalid())?;
        item.verify(&self.connection, &identity)?;
        item.epochize(&self.epoch);
        Ok(item)
    }
    pub(super) fn item_by_reference(
        &self,
        session: &str,
        turn: &str,
        reference: Option<&str>,
    ) -> Result<Option<HistoryItem>, HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(turn));
        let (sql, argument) = if let Some(reference) = reference {
            (
                "SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,kind,completed FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND provider_reference=?3 ORDER BY position DESC LIMIT 1",
                reference,
            )
        } else {
            (
                "SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,kind,completed FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND provider_reference IS NULL AND kind='\"assistantMessage\"' AND ?3='' ORDER BY position DESC LIMIT 1",
                "",
            )
        };
        let found: Option<(String, String, bool)> = self
            .connection
            .query_row_prepared(sql, params![session, turn, argument], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()
            .map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
        let Some((id, kind, completed)) = found else {
            return Ok(None);
        };
        let kind: ItemKind = serde_json::from_str(&kind).map_err(|_| invalid())?;
        self.stored_item(session, turn, &id, kind, completed)
            .map(Some)
    }
    pub(super) fn has_request_reference(
        &self,
        session: &str,
        turn: &str,
        reference: &str,
    ) -> Result<bool, HistoryReadError> {
        let id: Option<String> = self.connection.query_row_prepared(
            "SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END FROM paging_requests WHERE session_id=?1 AND turn_id=?2 AND provider_reference=?3 ORDER BY position DESC LIMIT 1",
            params![session, turn, reference], |row| row.get(0),
        ).optional().map_err(|error| Self::sql_read_error(error, Self::storage_error(session, Some(turn))))?;
        if let Some(id) = id {
            self.read_one_request(session, turn, &id)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub(super) fn read_turns(
        &self,
        session: &str,
        sequence: u32,
        window: HistoryWindow,
    ) -> Result<HistoryPage<TurnOverview>, HistoryReadError> {
        self.require_session(session)?;
        let collection = Collection {
            name: "turns",
            table: "paging_turns",
            parent_column: None,
            parent_id: None,
            filter: "",
            revision: None,
        };
        self.page(session, sequence, collection, window, |header, identity| {
            self.project_turn(session, header, identity)
        })
    }
    fn project_turn(
        &self,
        session: &str,
        header: &str,
        identity: &HistoryRow,
    ) -> Result<TurnOverview, HistoryReadError> {
        let mut turn: TurnHeader =
            serde_json::from_str(header).map_err(|_| Self::storage_error(session, None))?;
        let invalid = || Self::storage_error(session, Some(&identity.id));
        verify_turn_header(&self.connection, identity, &turn)?;
        #[allow(clippy::type_complexity)]
        let (
            OverviewLinks {
                items,
                requests,
                notices,
                unfinished,
                user,
                final_item,
                user_length,
                final_length,
            },
            first_user,
            first_user_length,
            last_assistant,
            last_assistant_length,
            plans,
            unfinished_message,
            launches,
        ): (
            OverviewLinks,
            Option<String>,
            Option<i64>,
            Option<String>,
            Option<i64>,
            u32,
            bool,
            u32,
        ) = self
            .connection
            .prepare_cached(
                "SELECT t.item_count, t.request_count, t.notice_count, t.unfinished_count,
                        CASE WHEN length(CAST(t.user_item_id AS BLOB))<=4096 THEN t.user_item_id END,
                        CASE WHEN length(CAST(t.final_item_id AS BLOB))<=4096 THEN t.final_item_id END,
                        length(CAST(t.user_item_id AS BLOB)),
                        length(CAST(t.final_item_id AS BLOB)),
                        (SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind='\"userMessage\"' ORDER BY position LIMIT 1),
                        (SELECT COALESCE(length(CAST(id AS BLOB)), -1) FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind='\"userMessage\"' ORDER BY position LIMIT 1),
                        (SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind='\"assistantMessage\"' AND completed=1 AND child_item_id IS NULL ORDER BY position DESC LIMIT 1),
                        (SELECT COALESCE(length(CAST(id AS BLOB)), -1) FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind='\"assistantMessage\"' AND completed=1 AND child_item_id IS NULL ORDER BY position DESC LIMIT 1),
                        (SELECT count(*) FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind='\"plan\"' AND child_item_id IS NULL),
                        EXISTS(SELECT 1 FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind IN ('\"assistantMessage\"','\"reasoning\"','\"plan\"') AND completed=0 AND child_item_id IS NULL),
                        (SELECT count(*) FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind='\"subagent\"' AND child_item_id IS NULL)
                 FROM paging_turns t WHERE t.session_id=?1 AND t.id=?2",
            )
            .and_then(|mut stmt| {
                stmt.query_row(params![session, identity.id], |r| {
                    Ok((
                        OverviewLinks {
                            items: r.get(0)?,
                            requests: r.get(1)?,
                            notices: r.get(2)?,
                            unfinished: r.get(3)?,
                            user: r.get(4)?,
                            final_item: r.get(5)?,
                            user_length: r.get(6)?,
                            final_length: r.get(7)?,
                        },
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                        r.get(12)?,
                        r.get(13)?,
                        r.get(14)?,
                    ))
                })
            })
            .map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
        if user_length.is_some_and(|length| length > 4096)
            || final_length.is_some_and(|length| length > 4096)
            || first_user_length.is_some_and(|length| !(0..=4096).contains(&length))
            || last_assistant_length.is_some_and(|length| !(0..=4096).contains(&length))
        {
            return Err(invalid());
        }
        if unfinished_message && unfinished == 0 {
            return Err(invalid());
        }
        if user != first_user || final_item != last_assistant {
            return Err(invalid());
        }
        let (user_message, opening_notice) = match (turn.origin, user) {
            (bytebite_code_contracts::TurnOrigin::User, Some(user)) => (
                Some(self.stored_item(
                    session,
                    &identity.id,
                    &user,
                    ItemKind::UserMessage,
                    false,
                )?),
                None,
            ),
            (bytebite_code_contracts::TurnOrigin::Provider, None) => {
                let first: Option<(String, String)> = self
                    .connection
                    .prepare_cached(
                        "SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END, kind FROM paging_items WHERE session_id=?1 AND turn_id=?2 ORDER BY position LIMIT 1",
                    )
                    .and_then(|mut stmt| {
                        stmt.query_row(params![session, identity.id], |row| Ok((row.get(0)?, row.get(1)?)))
                            .optional()
                    })
                    .map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
                let (id, kind) = first.ok_or_else(invalid)?;
                if kind != "\"notice\"" {
                    return Err(invalid());
                }
                // A compaction's notice opens its Turn unfinished until the Turn ends (GEN-73).
                let completed = turn.compaction.is_none();
                (
                    None,
                    Some(self.stored_item(
                        session,
                        &identity.id,
                        &id,
                        ItemKind::Notice,
                        completed,
                    )?),
                )
            }
            _ => return Err(invalid()),
        };
        let final_assistant_message = if turn.status.is_active() {
            None
        } else {
            final_item
                .map(|id| {
                    self.stored_item(session, &identity.id, &id, ItemKind::AssistantMessage, true)
                })
                .transpose()?
        };
        value_epoch(&mut turn.model_provider, &self.epoch);
        value_epoch(&mut turn.model_id, &self.epoch);
        if let Some(value) = &mut turn.model_effort {
            value_epoch(value, &self.epoch);
        }
        value_epoch(&mut turn.runtime_mode, &self.epoch);
        if let Some(value) = &mut turn.error {
            value_epoch(value, &self.epoch);
        }
        Ok(TurnOverview {
            text_only_retry: None,
            native_boundary: turn.native_boundary,
            has_native_boundary: None,
            changes: turn.changes.clone(),
            background_task_id: turn.background_task_id,
            delegated_task_ids: turn.delegated_task_ids,
            origin: turn.origin,
            compaction: turn.compaction,
            id: turn.id,
            session_id: turn.session_id,
            position: turn.position,
            status: turn.status,
            started_at_ms: turn.started_at_ms,
            settled_at_ms: turn.settled_at_ms,
            model_provider: turn.model_provider,
            model_id: turn.model_id,
            model_effort: turn.model_effort,
            model_modes: turn.model_modes,
            resolved_model: turn.resolved_model,
            progress: turn.progress,
            runtime_mode: turn.runtime_mode,
            work_modes: turn.work_modes,
            error: turn.error,
            failure_detail: turn.failure_detail,
            limit: turn.limit,
            limit_continuation: turn.limit_continuation,
            user_message,
            opening_notice,
            final_assistant_message,
            item_count: items,
            request_count: requests,
            notice_count: notices,
            plan_count: plans,
            launch_count: (launches > 0).then_some(launches),
            has_unfinished_content: unfinished > 0,
            has_unfinished_message_content: unfinished_message,
        })
    }
    pub(super) fn read_one_turn(
        &self,
        session: &str,
        turn_id: &str,
    ) -> Result<TurnOverview, HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(turn_id));
        let (position,status,header):(u32,String,String)=self.connection.query_row_prepared(
            "SELECT position,status,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_turns WHERE session_id=?1 AND id=?2",
            params![session,turn_id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        ).map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
        let row = HistoryRow {
            id: turn_id.into(),
            session_id: session.into(),
            parent_id: None,
            position,
            kind: None,
            completed: None,
            status: Some(status),
        };
        self.project_turn(session, &header, &row)
    }
    pub(super) fn latest_turn(&self, session: &str) -> Result<TurnOverview, HistoryReadError> {
        self.require_session(session)?;
        let id: String = self.connection.query_row_prepared(
            "SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END FROM paging_turns WHERE session_id=?1 ORDER BY position DESC LIMIT 1",
            [session], |r| r.get(0),
        ).map_err(|error| Self::sql_read_error(error, Self::storage_error(session,None)))?;
        self.read_one_turn(session, &id)
    }
    pub(super) fn read_one_request(
        &self,
        session: &str,
        turn: &str,
        request: &str,
    ) -> Result<HistoryRequest, HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(request));
        let (position,status,header):(u32,String,String)=self.connection.query_row_prepared(
            "SELECT position,status,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_requests WHERE session_id=?1 AND turn_id=?2 AND id=?3",
            params![session,turn,request], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        ).map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
        let row = HistoryRow {
            id: request.into(),
            session_id: session.into(),
            parent_id: Some(turn.into()),
            position,
            kind: None,
            completed: None,
            status: Some(status),
        };
        let mut value: HistoryRequest = serde_json::from_str(&header).map_err(|_| invalid())?;
        value.verify(&self.connection, &row)?;
        value.epochize(&self.epoch);
        Ok(value)
    }
    pub(super) fn read_one_file(
        &self,
        session: &str,
        item: &str,
        file: &str,
    ) -> Result<HistoryFileChange, HistoryReadError> {
        let invalid = || Self::storage_error(session, Some(file));
        let (position,header):(u32,String)=self.connection.query_row(
            "SELECT position,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_files WHERE session_id=?1 AND item_id=?2 AND id=?3",
            params![session,item,file], |row| Ok((row.get(0)?,row.get(1)?)),
        ).map_err(|error| HistoryStore::sql_read_error(error, invalid()))?;
        let row = HistoryRow {
            id: file.into(),
            session_id: session.into(),
            parent_id: Some(item.into()),
            position,
            kind: None,
            completed: None,
            status: None,
        };
        let mut value: HistoryFileChange = serde_json::from_str(&header).map_err(|_| invalid())?;
        value.verify(&self.connection, &row)?;
        value.epochize(&self.epoch);
        Ok(value)
    }
    fn projected_page<T: Serialize + DeserializeOwned + Epochize + VerifyProjection>(
        &self,
        session: &str,
        sequence: u32,
        collection: Collection<'_>,
        window: HistoryWindow,
    ) -> Result<HistoryPage<T>, HistoryReadError> {
        self.projected_page_map(session, sequence, collection, window, Ok)
    }
    fn projected_page_map<T: Serialize + DeserializeOwned + Epochize + VerifyProjection>(
        &self,
        session: &str,
        sequence: u32,
        collection: Collection<'_>,
        window: HistoryWindow,
        mut overlay: impl FnMut(T) -> Result<T, HistoryReadError>,
    ) -> Result<HistoryPage<T>, HistoryReadError> {
        self.page(session, sequence, collection, window, |header, identity| {
            let mut value: T =
                serde_json::from_str(header).map_err(|_| Self::storage_error(session, None))?;
            value.verify(&self.connection, identity)?;
            value.epochize(&self.epoch);
            overlay(value)
        })
    }
    pub(super) fn read_items(
        &self,
        session: &str,
        turn: &str,
        sequence: u32,
        which: HistoryItemCollection,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.read_items_with(session, turn, sequence, which, window, Ok)
    }
    pub(super) fn read_items_with(
        &self,
        session: &str,
        turn: &str,
        sequence: u32,
        which: HistoryItemCollection,
        window: HistoryWindow,
        overlay: impl FnMut(HistoryItem) -> Result<HistoryItem, HistoryReadError>,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.require_parent(session, "paging_turns", turn)?;
        let (name, filter) = match which {
            // A provider subagent's own Items read by the child, never page by page with the
            // parent's work (GEN-308): a long child would otherwise fill the Turn's pages.
            HistoryItemCollection::All => ("items", "AND child_item_id IS NULL"),
            HistoryItemCollection::Notices => {
                ("notices", "AND kind='\"notice\"' AND child_item_id IS NULL")
            }
            HistoryItemCollection::Plans => {
                ("plans", "AND kind='\"plan\"' AND child_item_id IS NULL")
            }
            HistoryItemCollection::Launches => (
                "launches",
                "AND kind='\"subagent\"' AND child_item_id IS NULL",
            ),
        };
        self.projected_page_map(
            session,
            sequence,
            Collection {
                name,
                table: "paging_items",
                parent_column: Some("turn_id"),
                parent_id: Some(turn),
                filter,
                revision: None,
            },
            window,
            overlay,
        )
    }
    /// A Session's provider subagents across all its Turns, in launch order (GEN-68).
    pub(super) fn read_subagents_with(
        &self,
        session: &str,
        sequence: u32,
        window: HistoryWindow,
        list: bool,
        overlay: impl FnMut(HistoryItem) -> Result<HistoryItem, HistoryReadError>,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.require_session(session)?;
        // Pick at most the renderer's 500 resident positions using the priority index.
        // The outer page and its edges still use launch order. A direct detail lookup
        // has the entire history available and cannot reuse the list's cursors.
        let (name, filter) = if list {
            (
                "subagent-list",
                "AND position IN (
                SELECT position FROM paging_items WHERE session_id=?1 AND kind='\"subagent\"'
                ORDER BY completed,position DESC LIMIT 500)",
            )
        } else {
            ("subagents", "AND kind='\"subagent\"'")
        };
        self.projected_page_map(
            session,
            sequence,
            Collection {
                name,
                table: "paging_items",
                parent_column: Some("session_id"),
                parent_id: Some(session),
                filter,
                revision: None,
            },
            window,
            overlay,
        )
    }
    /// One provider subagent's own activity across pages, by its indexed `subagent` Item id.
    pub(super) fn read_subagent_activity_with(
        &self,
        session: &str,
        child_item_id: &str,
        sequence: u32,
        window: HistoryWindow,
        overlay: impl FnMut(HistoryItem) -> Result<HistoryItem, HistoryReadError>,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.require_parent(session, "paging_items", child_item_id)?;
        self.projected_page_map(
            session,
            sequence,
            Collection {
                name: "subagent-activity",
                table: "paging_items",
                parent_column: Some("child_item_id"),
                parent_id: Some(child_item_id),
                filter: "",
                revision: None,
            },
            window,
            overlay,
        )
    }
    pub(super) fn read_requests(
        &self,
        session: &str,
        turn: &str,
        sequence: u32,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryRequest>, HistoryReadError> {
        self.require_parent(session, "paging_turns", turn)?;
        self.projected_page(
            session,
            sequence,
            Collection {
                name: "requests",
                table: "paging_requests",
                parent_column: Some("turn_id"),
                parent_id: Some(turn),
                filter: "",
                revision: None,
            },
            window,
        )
    }
    pub(super) fn read_files(
        &self,
        session: &str,
        item: &str,
        sequence: u32,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryFileChange>, HistoryReadError> {
        self.read_files_with(session, item, sequence, window, None, Ok)
    }
    /// `live` is the unfinished Item's file revision. Its diffs are not saved, so
    /// the stored list revision alone cannot fence a diff-only replacement.
    pub(super) fn read_files_with(
        &self,
        session: &str,
        item: &str,
        sequence: u32,
        window: HistoryWindow,
        live: Option<&str>,
        overlay: impl FnMut(HistoryFileChange) -> Result<HistoryFileChange, HistoryReadError>,
    ) -> Result<HistoryPage<HistoryFileChange>, HistoryReadError> {
        self.require_parent(session, "paging_items", item)?;
        let stored: Option<String> = self
            .connection
            .query_row(
                "SELECT changes_revision FROM paging_items WHERE session_id=?1 AND id=?2",
                params![session, item],
                |r| r.get(0),
            )
            .map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, Some(item)))
            })?;
        let revision = match (stored, live) {
            (Some(stored), Some(live)) => Some(format!("{stored}:{live}")),
            (stored, _) => stored,
        };
        self.projected_page_map(
            session,
            sequence,
            Collection {
                name: "files",
                table: "paging_files",
                parent_column: Some("item_id"),
                parent_id: Some(item),
                filter: "",
                revision,
            },
            window,
            overlay,
        )
    }
    pub(super) fn read_questions(
        &self,
        session: &str,
        request: &str,
        sequence: u32,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryQuestionAnswer>, HistoryReadError> {
        self.require_parent(session, "paging_requests", request)?;
        self.projected_page(
            session,
            sequence,
            Collection {
                name: "questions",
                table: "paging_questions",
                parent_column: Some("request_id"),
                parent_id: Some(request),
                filter: "",
                revision: None,
            },
            window,
        )
    }
    pub(super) fn read_selections(
        &self,
        session: &str,
        question: &str,
        sequence: u32,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryQuestionSelection>, HistoryReadError> {
        self.require_parent(session, "paging_questions", question)?;
        self.projected_page(
            session,
            sequence,
            Collection {
                name: "selections",
                table: "paging_selections",
                parent_column: Some("question_id"),
                parent_id: Some(question),
                filter: "",
                revision: None,
            },
            window,
        )
    }
    pub(super) fn text_owner(
        &self,
        session: &str,
        text_id: &str,
    ) -> Result<Option<(String, String)>, HistoryReadError> {
        self.connection.query_row(
            "SELECT CASE WHEN length(CAST(owner_id AS BLOB))<=4096 THEN owner_id END,CASE WHEN length(CAST(field AS BLOB))<=128 THEN field END FROM paging_texts WHERE session_id=?1 AND id=?2",
            params![session,text_id], |row| Ok((row.get(0)?,row.get(1)?)),
        ).optional().map_err(|error| Self::sql_read_error(error, Self::storage_error(session,Some(text_id))))
    }
    pub(super) fn file_owner(
        &self,
        session: &str,
        file: &str,
    ) -> Result<Option<(String, u32)>, HistoryReadError> {
        self.connection.query_row(
            "SELECT CASE WHEN length(CAST(item_id AS BLOB))<=4096 THEN item_id END,position FROM paging_files WHERE session_id=?1 AND id=?2",
            params![session,file], |row| Ok((row.get(0)?,row.get(1)?)),
        ).optional().map_err(|error| Self::sql_read_error(error, Self::storage_error(session,Some(file))))
    }
    pub(super) fn read_live_text(
        &self,
        session: &str,
        sequence: u32,
        text_ref: HistoryTextRef,
        revision: &str,
        value: LiveText<'_>,
        window: HistoryTextWindow,
    ) -> Result<HistoryTextChunk, HistoryReadError> {
        self.require_session(session)?;
        let (epoch, requested) = text_ref.revision.split_once(':').ok_or_else(|| {
            Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::InvalidCursor,
                "Invalid text reference",
            )
        })?;
        if epoch != self.epoch {
            return Err(Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::ExpiredCursor,
                "Text reference has expired",
            ));
        }
        if requested != revision {
            return Err(Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::StaleContent,
                "History text has changed",
            ));
        }
        let collection = Collection {
            name: "text",
            table: "paging_text_parts",
            parent_column: None,
            parent_id: Some(&text_ref.id),
            filter: "",
            revision: Some(revision.into()),
        };
        let total = value.len() as u64;
        let (mut start, mut end) = match window {
            HistoryTextWindow::Head => (0, total.min(CHUNK_BYTES as u64)),
            HistoryTextWindow::Tail => (total.saturating_sub(CHUNK_BYTES as u64), total),
            HistoryTextWindow::Before { cursor } => {
                let end = self.boundary(session, &collection, &cursor)?;
                (end.saturating_sub(CHUNK_BYTES as u64), end)
            }
            HistoryTextWindow::After { cursor } => {
                let start = self.boundary(session, &collection, &cursor)?;
                (start, total.min(start.saturating_add(CHUNK_BYTES as u64)))
            }
            HistoryTextWindow::Around { byte_offset }
            | HistoryTextWindow::LivePrefix { byte_offset } => {
                if byte_offset.is_empty()
                    || byte_offset.len() > 20
                    || !byte_offset.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Err(Self::read_error(
                        session,
                        Some(&text_ref.id),
                        HistoryReadErrorCode::InvalidCursor,
                        "Invalid text offset",
                    ));
                }
                let start = byte_offset.parse::<u64>().map_err(|_| {
                    Self::read_error(
                        session,
                        Some(&text_ref.id),
                        HistoryReadErrorCode::InvalidCursor,
                        "Invalid text offset",
                    )
                })?;
                if start == total && total > 0 {
                    (total.saturating_sub(CHUNK_BYTES as u64), total)
                } else {
                    (start, total.min(start.saturating_add(CHUNK_BYTES as u64)))
                }
            }
        };
        if start > total || end > total || start > end {
            return Err(Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::InvalidCursor,
                "Text offset is out of range",
            ));
        }
        let had_source = start < end;
        while !value.is_char_boundary(start as usize) {
            start += 1;
        }
        while !value.is_char_boundary(end as usize) {
            end -= 1;
        }
        if start > end {
            end = start;
        }
        if had_source && start == end && start > 0 {
            start -= 1;
            while !value.is_char_boundary(start as usize) {
                start -= 1;
            }
        }
        let text = value.slice(start as usize, end as usize);
        let (before_cursor, after_cursor) = if text.is_empty() {
            (None, None)
        } else {
            (
                Some(self.cursor(session, &collection, start)?),
                Some(self.cursor(session, &collection, end)?),
            )
        };
        Ok(HistoryTextChunk {
            epoch: self.epoch.clone(),
            sequence,
            session_id: session.into(),
            text_ref,
            start_byte: start.to_string(),
            end_byte: end.to_string(),
            total_bytes: total.to_string(),
            text,
            before_cursor,
            after_cursor,
            has_earlier: start > 0,
            has_later: end < total,
        })
    }
    pub(super) fn read_text(
        &self,
        session: &str,
        sequence: u32,
        text_ref: HistoryTextRef,
        window: HistoryTextWindow,
    ) -> Result<HistoryTextChunk, HistoryReadError> {
        self.require_session(session)?;
        let (epoch, revision) = text_ref.revision.split_once(':').ok_or_else(|| {
            Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::InvalidCursor,
                "Invalid text reference",
            )
        })?;
        if epoch != self.epoch {
            return Err(Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::ExpiredCursor,
                "Text reference has expired",
            ));
        }
        let stored: Option<(String, i64)> = self
            .connection
            .query_row(
                "SELECT revision,byte_length FROM paging_texts WHERE id=?1 AND session_id=?2",
                params![text_ref.id, session],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, Some(&text_ref.id)))
            })?;
        let (current, total) = if let Some(stored) = stored {
            stored
        } else {
            let retired: bool = self.connection.query_row("SELECT EXISTS(SELECT 1 FROM paging_text_tombstones WHERE id=?1 AND session_id=?2)", params![text_ref.id,session], |r| r.get(0)).map_err(|error| Self::sql_read_error(error, Self::storage_error(session,Some(&text_ref.id))))?;
            let (code, message) = if retired {
                (
                    HistoryReadErrorCode::StaleContent,
                    "History text has changed",
                )
            } else {
                (
                    HistoryReadErrorCode::EntityNotFound,
                    "History text not found",
                )
            };
            return Err(Self::read_error(session, Some(&text_ref.id), code, message));
        };
        let total =
            u64::try_from(total).map_err(|_| Self::storage_error(session, Some(&text_ref.id)))?;
        if revision != current {
            return Err(Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::StaleContent,
                "History text has changed",
            ));
        }
        let collection = Collection {
            name: "text",
            table: "paging_text_parts",
            parent_column: None,
            parent_id: Some(&text_ref.id),
            filter: "",
            revision: Some(current),
        };
        let (mut start, mut end) = match window {
            HistoryTextWindow::Head => (0, total.min(CHUNK_BYTES as u64)),
            HistoryTextWindow::Tail => (total.saturating_sub(CHUNK_BYTES as u64), total),
            HistoryTextWindow::Before { cursor } => {
                let end = self.boundary(session, &collection, &cursor)?;
                (end.saturating_sub(CHUNK_BYTES as u64), end)
            }
            HistoryTextWindow::After { cursor } => {
                let start = self.boundary(session, &collection, &cursor)?;
                (start, total.min(start.saturating_add(CHUNK_BYTES as u64)))
            }
            HistoryTextWindow::Around { byte_offset }
            | HistoryTextWindow::LivePrefix { byte_offset } => {
                if byte_offset.is_empty()
                    || byte_offset.len() > 20
                    || !byte_offset.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Err(Self::read_error(
                        session,
                        Some(&text_ref.id),
                        HistoryReadErrorCode::InvalidCursor,
                        "Invalid text offset",
                    ));
                }
                let start = byte_offset.parse::<u64>().map_err(|_| {
                    Self::read_error(
                        session,
                        Some(&text_ref.id),
                        HistoryReadErrorCode::InvalidCursor,
                        "Invalid text offset",
                    )
                })?;
                if start == total && total > 0 {
                    (total.saturating_sub(CHUNK_BYTES as u64), total)
                } else {
                    (start, total.min(start.saturating_add(CHUNK_BYTES as u64)))
                }
            }
        };
        if start > total || end > total || start > end {
            return Err(Self::read_error(
                session,
                Some(&text_ref.id),
                HistoryReadErrorCode::InvalidCursor,
                "Text offset is out of range",
            ));
        }
        let mut text = String::new();
        if start < end {
            let (first,first_offset): (i64,i64) = self.connection.query_row("SELECT position,start_byte FROM paging_text_parts WHERE text_id=?1 AND start_byte<=?2 ORDER BY start_byte DESC LIMIT 1",params![text_ref.id,start as i64],|r| Ok((r.get(0)?,r.get(1)?))).map_err(|error| Self::sql_read_error(error, Self::storage_error(session,Some(&text_ref.id))))?;
            let first_offset = u64::try_from(first_offset)
                .map_err(|_| Self::storage_error(session, Some(&text_ref.id)))?;
            let mut stmt=self.connection.prepare("SELECT start_byte,length(CAST(content AS BLOB)),CASE WHEN length(CAST(content AS BLOB))<=65536 THEN content END FROM paging_text_parts WHERE text_id=?1 AND position>=?2 AND start_byte<?3 ORDER BY position LIMIT 3").map_err(|error| Self::sql_read_error(error, Self::storage_error(session,Some(&text_ref.id))))?;
            let mut rows = stmt
                .query(params![text_ref.id, first, end as i64])
                .map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, Some(&text_ref.id)))
                })?;
            let mut assembled = String::new();
            let mut expected = first_offset;
            while let Some(row) = rows.next().map_err(|error| {
                Self::sql_read_error(error, Self::storage_error(session, Some(&text_ref.id)))
            })? {
                let offset: i64 = row.get(0).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, Some(&text_ref.id)))
                })?;
                let offset = u64::try_from(offset)
                    .map_err(|_| Self::storage_error(session, Some(&text_ref.id)))?;
                let length: i64 = row.get(1).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, Some(&text_ref.id)))
                })?;
                if offset != expected || length <= 0 || length > CHUNK_BYTES as i64 {
                    return Err(Self::storage_error(session, Some(&text_ref.id)));
                }
                let content = row.get_ref(2).map_err(|error| {
                    Self::sql_read_error(error, Self::storage_error(session, Some(&text_ref.id)))
                })?;
                let content = content
                    .as_str()
                    .map_err(|_| Self::storage_error(session, Some(&text_ref.id)))?;
                #[cfg(test)]
                READ_WORK.with(|work| {
                    let mut value = work.get();
                    value.text_rows += 1;
                    value.text_bytes += content.len();
                    work.set(value);
                });
                if content.len() != length as usize {
                    return Err(Self::storage_error(session, Some(&text_ref.id)));
                }
                expected = expected.saturating_add(content.len() as u64);
                assembled.push_str(content);
            }
            if expected < end {
                return Err(Self::storage_error(session, Some(&text_ref.id)));
            }
            let mut local_start = (start - first_offset) as usize;
            let mut local_end = (end - first_offset) as usize;
            while !assembled.is_char_boundary(local_start) {
                local_start += 1;
            }
            while !assembled.is_char_boundary(local_end) {
                local_end -= 1;
            }
            if local_start > local_end {
                local_end = local_start;
            }
            if local_start == local_end && local_start > 0 {
                local_start -= 1;
                while !assembled.is_char_boundary(local_start) {
                    local_start -= 1;
                }
            }
            start = first_offset + local_start as u64;
            end = first_offset + local_end as u64;
            text = if local_start == 0 && local_end == assembled.len() {
                assembled
            } else {
                assembled[local_start..local_end].to_owned()
            };
        }
        let (before_cursor, after_cursor) = if text.is_empty() {
            (None, None)
        } else {
            (
                Some(self.cursor(session, &collection, start)?),
                Some(self.cursor(session, &collection, end)?),
            )
        };
        Ok(HistoryTextChunk {
            epoch: self.epoch.clone(),
            sequence,
            session_id: session.into(),
            text_ref,
            start_byte: start.to_string(),
            end_byte: end.to_string(),
            total_bytes: total.to_string(),
            text,
            before_cursor,
            after_cursor,
            has_earlier: start > 0,
            has_later: end < total,
        })
    }
}
