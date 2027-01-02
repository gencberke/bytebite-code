//! Validate normalized records and convert v7 legacy rows to canonical paged history.
use super::{
    history_index::{self, TurnHeader},
    history_read::{HistoryRow, verify_turn_header},
    history_store::HistoryStore,
};
use bytebite_code_contracts::{
    ApprovalRequest, FileChange, HistoryFileChange, HistoryItem, HistoryQuestionAnswer,
    HistoryQuestionSelection, HistoryRequest, HistoryTextValue, Item, ModelSelection,
    RequestStatus, SessionSummary, Turn, WorkItem,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::de::DeserializeOwned;

fn decode<T: DeserializeOwned>(raw: &str) -> Result<T, String> {
    serde_json::from_str(raw).map_err(|error| format!("Invalid normalized history: {error}"))
}
fn text(
    db: &Connection,
    session: &str,
    owner: &str,
    field: &str,
    value: &HistoryTextValue,
) -> Result<String, String> {
    let found:Option<(String,i64,String)>=db.query_row("SELECT revision,byte_length,CASE WHEN length(CAST(preview AS BLOB))<=512 THEN preview END FROM paging_texts WHERE id=?1 AND session_id=?2 AND owner_id=?3 AND field=?4",params![value.text_ref.id,session,owner,field],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(|e|e.to_string())?;
    let (revision, length, preview) = found.ok_or("Normalized text identity is missing")?;
    if length < 0
        || value.text_ref.revision != revision
        || value.byte_length != length.to_string()
        || value.preview != preview
        || value.complete != (preview.len() as i64 == length)
    {
        return Err("Invalid normalized text descriptor".into());
    }
    let mut result = String::new();
    let mut statement=db.prepare("SELECT position,start_byte,length(CAST(content AS BLOB)),CASE WHEN length(CAST(content AS BLOB))<=65536 THEN content END FROM paging_text_parts WHERE text_id=?1 ORDER BY position").map_err(|e|e.to_string())?;
    let mut rows = statement
        .query([&value.text_ref.id])
        .map_err(|e| e.to_string())?;
    let mut position = 0_i64;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let found_position: i64 = row.get(0).map_err(|e| e.to_string())?;
        let start: i64 = row.get(1).map_err(|e| e.to_string())?;
        let bytes: i64 = row.get(2).map_err(|e| e.to_string())?;
        if found_position != position
            || start != result.len() as i64
            || !(1..=65536).contains(&bytes)
        {
            return Err("Invalid normalized text parts".into());
        }
        let part: String = row.get(3).map_err(|e| e.to_string())?;
        if part.len() as i64 != bytes {
            return Err("Invalid normalized text part length".into());
        }
        result.push_str(&part);
        position += 1;
    }
    if result.len() as i64 != length || !result.starts_with(&preview) {
        return Err("Normalized text is incomplete".into());
    }
    Ok(result)
}
fn optional_text(
    db: &Connection,
    session: &str,
    owner: &str,
    field: &str,
    value: &Option<HistoryTextValue>,
) -> Result<Option<String>, String> {
    if let Some(value) = value {
        return text(db, session, owner, field, value).map(Some);
    }
    let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM paging_texts WHERE session_id=?1 AND owner_id=?2 AND field=?3)",params![session,owner,field],|r|r.get(0)).map_err(|e|e.to_string())?;
    if exists {
        Err("Unexpected normalized text descriptor".into())
    } else {
        Ok(None)
    }
}

/// Full reconstruction is used only during one-time migration and diagnostics.
pub(super) fn turn(db: &Connection, id: &str) -> Result<Turn, String> {
    let (session,position,status,header):(String,u32,String,String)=db.query_row("SELECT session_id,position,status,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_turns WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(|e|e.to_string())?;
    let header: TurnHeader = decode(&header)?;
    if header.id != id
        || header.session_id != session
        || header.position != position
        || !header.valid_changes()
        || !header.valid_failure_detail()
        || header
            .resolved_model
            .as_ref()
            .is_some_and(|model| !super::provider_ingest::valid_resolved_model(model))
        || header
            .progress
            .as_ref()
            .is_some_and(|progress| !progress.is_valid())
        || serde_json::to_string(&header.status).map_err(|e| e.to_string())? != status
    {
        return Err("Normalized Turn identity differs".into());
    }
    Ok(Turn {
        native_boundary: header.native_boundary,
        changes: header.changes,
        background_task_id: header.background_task_id,
        delegated_task_ids: header.delegated_task_ids,
        origin: header.origin,
        compaction: header.compaction,
        automatic_restart_chain: header.automatic_restart_chain,
        id: id.into(),
        session_id: session.clone(),
        position,
        status: header.status,
        started_at_ms: header.started_at_ms,
        settled_at_ms: header.settled_at_ms,
        model_selection: ModelSelection {
            provider: text(db, &session, id, "modelProvider", &header.model_provider)?,
            model: text(db, &session, id, "modelId", &header.model_id)?,
            effort: optional_text(db, &session, id, "modelEffort", &header.model_effort)?,
            modes: header.model_modes,
        },
        resolved_model: header.resolved_model,
        progress: header.progress,
        work_modes: header.work_modes,
        runtime_mode: text(db, &session, id, "runtimeMode", &header.runtime_mode)?,
        error: optional_text(db, &session, id, "error", &header.error)?,
        failure_detail: header.failure_detail,
        limit: header.limit,
        limit_continuation: header.limit_continuation,
    })
}

/// Full reconstruction is used only during one-time migration and diagnostics.
pub(super) fn item(db: &Connection, id: &str) -> Result<Item, String> {
    let (session,turn,position,kind,completed,provider_reference,header):(String,String,u32,String,bool,Option<String>,String)=db.query_row("SELECT session_id,turn_id,position,kind,completed,provider_reference,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_items WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).map_err(|e|e.to_string())?;
    let header: HistoryItem = decode(&header)?;
    if header.id != id
        || header.session_id != session
        || header.turn_id != turn
        || header.position != position
        || header.completed != completed
        || serde_json::to_string(&header.kind).map_err(|e| e.to_string())? != kind
    {
        return Err("Normalized Item identity differs".into());
    }
    let item_text = text(db, &session, id, "text", &header.text)?;
    let work = if let Some(work) = header.work {
        let title = text(db, &session, id, "title", &work.title)?;
        let output = text(db, &session, id, "output", &work.output)?;
        let mut statement=db.prepare("SELECT id,position,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_files WHERE session_id=?1 AND item_id=?2 ORDER BY position").map_err(|e|e.to_string())?;
        let mut rows = statement
            .query(params![session, id])
            .map_err(|e| e.to_string())?;
        let mut changes = Vec::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let part_id: String = row.get(0).map_err(|e| e.to_string())?;
            let position: u32 = row.get(1).map_err(|e| e.to_string())?;
            let raw: String = row.get(2).map_err(|e| e.to_string())?;
            let file: HistoryFileChange = decode(&raw)?;
            if file.id != part_id || file.position != position || position as usize != changes.len()
            {
                return Err("Normalized file identity or ordering differs".into());
            }
            changes.push(FileChange {
                path: text(db, &session, &part_id, "path", &file.path)?,
                change: text(db, &session, &part_id, "change", &file.change)?,
                diff: text(db, &session, &part_id, "diff", &file.diff)?,
            });
        }
        if changes.len() != work.change_count as usize {
            return Err("Normalized file count differs".into());
        }
        Some(WorkItem {
            title,
            status: work.status,
            output,
            output_dropped_bytes: work.output_dropped_bytes,
            changes,
            action: work.action,
        })
    } else {
        let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM paging_files WHERE session_id=?1 AND item_id=?2) OR EXISTS(SELECT 1 FROM paging_texts WHERE session_id=?1 AND owner_id=?2 AND field IN ('title','output'))",params![session,id],|r|r.get(0)).map_err(|e|e.to_string())?;
        if exists {
            return Err("Unexpected normalized work data".into());
        }
        None
    };
    Ok(Item {
        child_request: header.child_request,
        skills: header.skills,
        attachments: header.attachments,
        id: id.into(),
        session_id: session,
        turn_id: turn,
        position,
        completed,
        kind: header.kind,
        text: item_text,
        created_at_ms: header.created_at_ms,
        provider_reference,
        work,
        subagent: header.subagent,
        child_item_id: header.child_item_id,
        sender_session_id: header.sender_session_id,
        compaction: header.compaction,
        inline_compaction: header.inline_compaction,
        delegated_task_ids: header.delegated_task_ids.map(Vec::into_boxed_slice),
    })
}

// Compare against the already-loaded actionable Request without constructing another
// unbounded copy of any projected value. Each SQLite text part is at most 64 KiB.
fn text_equals(
    db: &Connection,
    session: &str,
    owner: &str,
    field: &str,
    value: &HistoryTextValue,
    expected: &str,
) -> Result<bool, String> {
    HistoryStore::verify_text(db, session, owner, field, value).map_err(|e| e.message)?;
    if value.byte_length != expected.len().to_string() || !expected.starts_with(&value.preview) {
        return Ok(false);
    }
    history_index::text_matches(db, &value.text_ref.id, expected)
}

fn optional_text_equals(
    db: &Connection,
    session: &str,
    owner: &str,
    field: &str,
    value: Option<&HistoryTextValue>,
    expected: Option<&str>,
) -> Result<bool, String> {
    match (value, expected) {
        (Some(value), Some(expected)) => text_equals(db, session, owner, field, value, expected),
        (None, None) => {
            HistoryStore::verify_optional_text(db, session, owner, field, None)
                .map_err(|e| e.message)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Load just the latest Turn's action metadata and its error, never its historical Items.
pub(super) fn action_turn(db: &Connection, summary: &SessionSummary) -> Result<Turn, String> {
    let (id, position, status, raw): (String, u32, String, String) = db.query_row(
        "SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,position,status,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_turns WHERE session_id=?1 ORDER BY position DESC LIMIT 1",
        [&summary.id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
    ).map_err(|e| e.to_string())?;
    let header: TurnHeader = decode(&raw)?;
    verify_turn_header(
        db,
        &HistoryRow {
            id: id.clone(),
            session_id: summary.id.clone(),
            parent_id: None,
            position,
            kind: None,
            completed: None,
            status: Some(status),
        },
        &header,
    )
    .map_err(|e| e.message)?;
    if header.status != summary.latest_turn_status
        || !text_equals(
            db,
            &summary.id,
            &id,
            "modelProvider",
            &header.model_provider,
            &summary.latest_model_selection.provider,
        )?
        || !text_equals(
            db,
            &summary.id,
            &id,
            "modelId",
            &header.model_id,
            &summary.latest_model_selection.model,
        )?
        || !optional_text_equals(
            db,
            &summary.id,
            &id,
            "modelEffort",
            header.model_effort.as_ref(),
            summary.latest_model_selection.effort.as_deref(),
        )?
    {
        return Err("Latest Turn does not match Session control metadata".into());
    }
    Ok(Turn {
        native_boundary: header.native_boundary,
        changes: header.changes,
        background_task_id: header.background_task_id,
        delegated_task_ids: header.delegated_task_ids,
        origin: header.origin,
        compaction: header.compaction,
        automatic_restart_chain: header.automatic_restart_chain,
        id,
        session_id: summary.id.clone(),
        position,
        status: header.status,
        started_at_ms: header.started_at_ms,
        settled_at_ms: header.settled_at_ms,
        model_selection: summary.latest_model_selection.clone(),
        resolved_model: header.resolved_model,
        progress: header.progress,
        work_modes: header.work_modes,
        runtime_mode: text(
            db,
            &summary.id,
            &header.id,
            "runtimeMode",
            &header.runtime_mode,
        )?,
        // A command that writes this Turn back keeps its saved reason (GEN-74).
        error: optional_text(db, &summary.id, &header.id, "error", &header.error)?,
        failure_detail: header.failure_detail,
        limit: header.limit,
        limit_continuation: header.limit_continuation,
    })
}

pub(super) fn verify_request(
    db: &Connection,
    session: &str,
    position: u32,
    request: &ApprovalRequest,
) -> Result<HistoryRequest, String> {
    let (stored_session,turn,stored_position,status,reference,raw):(String,String,u32,String,String,String)=db.query_row("SELECT session_id,turn_id,position,status,provider_reference,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_requests WHERE id=?1",[&request.id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).map_err(|e|e.to_string())?;
    let header: HistoryRequest = decode(&raw)?;
    let has_answers = request
        .question
        .as_ref()
        .and_then(|q| q.answers.as_ref())
        .is_some_and(|a| !a.is_empty());
    let selected = request
        .selected_option
        .as_ref()
        .and_then(|id| request.options.iter().find(|option| &option.id == id))
        .map(|option| option.label.as_str());
    if stored_session != session
        || turn != request.turn_id
        || stored_position != position
        || status != serde_json::to_string(&request.status).map_err(|e| e.to_string())?
        || reference != request.provider_reference
        || header.id != request.id
        || header.turn_id != turn
        || header.position != position
        || header.item_id != request.item_id
        || header.status != request.status
        || header.is_question != request.question.is_some()
        || header.has_selected_option != request.selected_option.is_some()
        || header.response_submitted != request.response_submitted
        || header.uncertain != request.uncertain
        || header.question_count as usize
            != request.question.as_ref().map_or(0, |q| q.questions.len())
        || header.has_answers != has_answers
        || !text_equals(
            db,
            session,
            &request.id,
            "title",
            &header.title,
            &request.title,
        )?
        || !text_equals(
            db,
            session,
            &request.id,
            "subject",
            &header.subject,
            &request.subject,
        )?
        || !optional_text_equals(
            db,
            session,
            &request.id,
            "selectedOptionLabel",
            header.selected_option_label.as_ref(),
            selected,
        )?
    {
        return Err("Normalized Request differs from its original".into());
    }
    let questions = request.question.as_ref().filter(|question| {
        request.status == RequestStatus::Resolved
            || question
                .answers
                .as_ref()
                .is_some_and(|answers| !answers.is_empty())
    });
    let mut statement=db.prepare("SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,CASE WHEN length(CAST(session_id AS BLOB))<=4096 THEN session_id END,position,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_questions WHERE request_id=?1 ORDER BY position").map_err(|e|e.to_string())?;
    let mut rows = statement.query([&request.id]).map_err(|e| e.to_string())?;
    let mut index = 0_usize;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let id: String = row.get(0).map_err(|e| e.to_string())?;
        let stored_session: String = row.get(1).map_err(|e| e.to_string())?;
        let pos: u32 = row.get(2).map_err(|e| e.to_string())?;
        let raw: String = row.get(3).map_err(|e| e.to_string())?;
        let header: HistoryQuestionAnswer = decode(&raw)?;
        let question = questions
            .and_then(|questions| questions.questions.get(index))
            .ok_or("Unexpected normalized question")?;
        let answer = questions
            .and_then(|questions| questions.answers.as_ref())
            .and_then(|answers| {
                answers
                    .iter()
                    .find(|answer| answer.question_id == question.id)
            });
        let choices = answer
            .map(|answer| answer.option_ids.as_slice())
            .unwrap_or_default();
        if stored_session != session
            || pos as usize != index
            || header.position != pos
            || header.id != id
            || header.selection_count as usize != choices.len()
            || header.skipped
                != answer
                    .is_none_or(|answer| answer.option_ids.is_empty() && answer.text.is_empty())
            || !optional_text_equals(
                db,
                session,
                &id,
                "header",
                header.header.as_ref(),
                question.header.as_deref(),
            )?
            || !text_equals(db, session, &id, "prompt", &header.prompt, &question.prompt)?
            || !optional_text_equals(
                db,
                session,
                &id,
                "freeText",
                header.free_text.as_ref(),
                answer.map(|answer| answer.text.as_str()),
            )?
        {
            return Err("Normalized question differs from its original".into());
        }
        let mut selections=db.prepare("SELECT CASE WHEN length(CAST(id AS BLOB))<=4096 THEN id END,CASE WHEN length(CAST(session_id AS BLOB))<=4096 THEN session_id END,position,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_selections WHERE question_id=?1 ORDER BY position").map_err(|e|e.to_string())?;
        let mut selected_rows = selections.query([&id]).map_err(|e| e.to_string())?;
        let mut selected_index = 0_usize;
        while let Some(row) = selected_rows.next().map_err(|e| e.to_string())? {
            let part_id: String = row.get(0).map_err(|e| e.to_string())?;
            let stored_session: String = row.get(1).map_err(|e| e.to_string())?;
            let part_position: u32 = row.get(2).map_err(|e| e.to_string())?;
            let raw: String = row.get(3).map_err(|e| e.to_string())?;
            let selected: HistoryQuestionSelection = decode(&raw)?;
            let choice = choices
                .get(selected_index)
                .ok_or("Unexpected normalized question selection")?;
            let label = question
                .options
                .iter()
                .find(|option| &option.id == choice)
                .map(|option| option.label.as_str())
                .unwrap_or(choice);
            if stored_session != session
                || part_position as usize != selected_index
                || selected.position != part_position
                || selected.id != part_id
                || !text_equals(db, session, &part_id, "label", &selected.label, label)?
            {
                return Err("Normalized selection differs from its original".into());
            }
            selected_index += 1;
        }
        if selected_index != choices.len() {
            return Err("Missing normalized question selection".into());
        }
        index += 1;
    }
    if index != questions.map_or(0, |questions| questions.questions.len()) {
        return Err("Missing normalized question".into());
    }
    Ok(header)
}

pub(super) fn migrate(tx: &Transaction<'_>) -> Result<(), String> {
    // Check every v7 source against its canonical reconstruction before dropping
    // the legacy copies. This is a one-time, row-at-a-time migration scan.
    for (legacy, canonical, is_turn) in [
        ("turns", "paging_turns", true),
        ("items", "paging_items", false),
    ] {
        let source_count: i64 = tx
            .query_row(&format!("SELECT count(*) FROM {legacy}"), [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let target_count: i64 = tx
            .query_row(&format!("SELECT count(*) FROM {canonical}"), [], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;
        if source_count != target_count {
            return Err(format!("Normalized {legacy} count differs"));
        }
        let mut statement = tx
            .prepare(&format!("SELECT id,payload FROM {legacy} ORDER BY rowid"))
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: String = row.get(0).map_err(|e| e.to_string())?;
            let payload: String = row.get(1).map_err(|e| e.to_string())?;
            if is_turn {
                let original: Turn = decode(&payload)?;
                if original.id != id || original != turn(tx, &id)? {
                    return Err("Normalized Turn does not preserve its original record".into());
                }
            } else {
                let original: Item = decode(&payload)?;
                if original.id != id || original != item(tx, &id)? {
                    return Err("Normalized Item does not preserve its original record".into());
                }
            }
        }
    }
    let source_requests: i64 = tx
        .query_row("SELECT count(*) FROM requests", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let indexed_requests: i64 = tx
        .query_row("SELECT count(*) FROM paging_requests", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if source_requests != indexed_requests {
        return Err("Normalized Request count differs".into());
    }
    {
        // Sort only identities and positions, not the potentially large Request JSON.
        let mut statement=tx.prepare("SELECT id,session_id,turn_id,row_number() OVER(PARTITION BY session_id,turn_id ORDER BY rowid)-1 FROM requests ORDER BY rowid").map_err(|e|e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: String = row.get(0).map_err(|e| e.to_string())?;
            let session: String = row.get(1).map_err(|e| e.to_string())?;
            let turn: String = row.get(2).map_err(|e| e.to_string())?;
            let position: u32 = row.get(3).map_err(|e| e.to_string())?;
            let raw: String = tx
                .query_row("SELECT payload FROM requests WHERE id=?1", [&id], |r| {
                    r.get(0)
                })
                .map_err(|e| e.to_string())?;
            let request: ApprovalRequest = decode(&raw)?;
            if request.id != id || request.turn_id != turn {
                return Err("Original Request identity differs".into());
            }
            verify_request(tx, &session, position, &request)?;
        }
    }
    tx.execute_batch("CREATE TABLE requests_v8 (id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id), turn_id TEXT NOT NULL REFERENCES paging_turns(id), payload TEXT NOT NULL); INSERT INTO requests_v8 SELECT id,session_id,turn_id,payload FROM requests ORDER BY rowid; DROP TABLE requests; ALTER TABLE requests_v8 RENAME TO requests; CREATE INDEX requests_session ON requests(session_id); DROP TABLE items; DROP TABLE turns; PRAGMA user_version=8;").map_err(|e|e.to_string())?;
    let mut foreign_keys = tx
        .prepare("PRAGMA foreign_key_check")
        .map_err(|e| e.to_string())?;
    if foreign_keys
        .query([])
        .map_err(|e| e.to_string())?
        .next()
        .map_err(|e| e.to_string())?
        .is_some()
    {
        return Err("History migration found an invalid relationship".into());
    }
    Ok(())
}
