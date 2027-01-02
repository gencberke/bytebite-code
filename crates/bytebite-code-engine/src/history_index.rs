//! Indexed, bounded projections of the durable history records.
use super::prepared_statements::PreparedStatements;
use bytebite_code_contracts::{
    ApprovalRequest, EntityUpdate, HistoryFileChange, HistoryItem, HistoryQuestionAnswer,
    HistoryQuestionSelection, HistoryRequest, HistoryTextRef, HistoryTextValue, HistoryWorkItem,
    Item, ItemKind, RequestStatus, Turn, TurnStatus,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const PREVIEW_BYTES: usize = 512;
const PART_BYTES: usize = 64 * 1024;

pub(super) fn is_delegation(kind: ItemKind, title: &str) -> bool {
    matches!(kind, ItemKind::Tool | ItemKind::McpToolCall)
        && matches!(
            title,
            "bytebite-code.delegate" | "mcp__bytebite-code__delegate"
        )
}

// A waiting delegation can return the child's entire result. Read only the
// top-level id while the full output is already in hand, before paging it.
fn delegation_id(kind: ItemKind, work: &bytebite_code_contracts::WorkItem) -> Option<String> {
    if !is_delegation(kind, &work.title)
        || work.status != bytebite_code_contracts::WorkStatus::Succeeded
        || work.output_dropped_bytes != 0
    {
        return None;
    }
    #[derive(Deserialize)]
    struct Receipt<'a> {
        task_id: &'a str,
    }
    serde_json::from_str::<Receipt>(&work.output)
        .ok()
        .filter(|receipt| Uuid::try_parse(receipt.task_id).is_ok())
        .map(|receipt| receipt.task_id.to_owned())
}

const SCHEMA: &str = r#"
CREATE TABLE paging_positions (
    session_id TEXT PRIMARY KEY, next_turn INTEGER NOT NULL DEFAULT 0,
    next_item INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE paging_turns (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL, position INTEGER NOT NULL,
    status TEXT NOT NULL, header TEXT NOT NULL, item_count INTEGER NOT NULL DEFAULT 0,
    request_count INTEGER NOT NULL DEFAULT 0, notice_count INTEGER NOT NULL DEFAULT 0,
    unfinished_count INTEGER NOT NULL DEFAULT 0, user_item_id TEXT, final_item_id TEXT,
    UNIQUE(session_id,position)
);
CREATE INDEX paging_turn_status ON paging_turns(status,session_id,position);
CREATE TABLE paging_items (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL, turn_id TEXT NOT NULL,
    position INTEGER NOT NULL, kind TEXT NOT NULL, completed INTEGER NOT NULL,
    provider_reference TEXT, header TEXT NOT NULL, changes_revision TEXT,
    child_item_id TEXT,
    UNIQUE(session_id,position)
);
CREATE INDEX paging_items_turn ON paging_items(session_id,turn_id,position);
CREATE INDEX paging_items_kind ON paging_items(session_id,turn_id,kind,completed,position);
CREATE INDEX paging_items_notices ON paging_items(session_id,turn_id,kind,position);
CREATE INDEX paging_items_unfinished ON paging_items(completed,session_id,turn_id,position);
CREATE INDEX paging_items_reference ON paging_items(session_id,turn_id,provider_reference,position);
CREATE TABLE paging_requests (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL, turn_id TEXT NOT NULL,
    position INTEGER NOT NULL, status TEXT NOT NULL, provider_reference TEXT NOT NULL,
    header TEXT NOT NULL, UNIQUE(session_id,turn_id,position)
);
CREATE INDEX paging_requests_pending ON paging_requests(status,session_id,turn_id,position);
CREATE INDEX paging_requests_reference ON paging_requests(session_id,turn_id,provider_reference,position);
CREATE TABLE paging_files (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL, item_id TEXT NOT NULL,
    position INTEGER NOT NULL, header TEXT NOT NULL, UNIQUE(item_id,position)
);
CREATE TABLE paging_questions (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL, request_id TEXT NOT NULL,
    position INTEGER NOT NULL, header TEXT NOT NULL, UNIQUE(request_id,position)
);
CREATE TABLE paging_selections (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL, question_id TEXT NOT NULL,
    position INTEGER NOT NULL, header TEXT NOT NULL, UNIQUE(question_id,position)
);
CREATE TABLE paging_texts (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL, owner_id TEXT NOT NULL,
    field TEXT NOT NULL, revision TEXT NOT NULL, byte_length INTEGER NOT NULL,
    preview TEXT NOT NULL, UNIQUE(session_id,owner_id,field)
);
CREATE TABLE paging_text_tombstones (id TEXT PRIMARY KEY, session_id TEXT NOT NULL);
CREATE INDEX paging_text_tombstones_session ON paging_text_tombstones(session_id);
CREATE TABLE paging_text_parts (
    text_id TEXT NOT NULL REFERENCES paging_texts(id) ON DELETE CASCADE,
    position INTEGER NOT NULL, start_byte INTEGER NOT NULL, content TEXT NOT NULL,
    PRIMARY KEY(text_id,position), UNIQUE(text_id,start_byte)
);
ALTER TABLE receipts ADD COLUMN session_id TEXT;
UPDATE receipts SET session_id=json_extract(payload,'$.sessionId');
CREATE INDEX receipts_session ON receipts(session_id);
PRAGMA user_version=7;
"#;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TurnHeader {
    #[serde(default)]
    pub native_boundary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<bytebite_code_contracts::TurnChanges>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegated_task_ids: Option<Vec<String>>,
    #[serde(default)]
    pub origin: bytebite_code_contracts::TurnOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction: Option<bytebite_code_contracts::CompactionTrigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_restart_chain: Option<Vec<f64>>,
    pub id: String,
    pub session_id: String,
    pub position: u32,
    pub status: TurnStatus,
    pub started_at_ms: f64,
    pub settled_at_ms: Option<f64>,
    pub model_provider: HistoryTextValue,
    pub model_id: HistoryTextValue,
    pub model_effort: Option<HistoryTextValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_modes: Vec<bytebite_code_contracts::ModelMode>,
    #[serde(default)]
    pub resolved_model: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "stored_progress"
    )]
    pub progress: Option<bytebite_code_contracts::TurnProgress>,
    #[serde(default)]
    pub work_modes: Option<bytebite_code_contracts::WorkModes>,
    pub runtime_mode: HistoryTextValue,
    pub error: Option<HistoryTextValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<bytebite_code_contracts::TurnLimit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_continuation: Option<bytebite_code_contracts::LimitContinuation>,
}

// Older headers added Antigravity thoughts to an already inclusive output.
// Mark corrected reports on disk so reopening and saving cannot subtract twice.
pub(super) mod stored_progress {
    use bytebite_code_contracts::{TurnProgress, TurnUsageSource};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Stored<T> {
        #[serde(flatten)]
        progress: T,
        #[serde(
            default,
            rename = "antigravityInclusiveOutput",
            skip_serializing_if = "std::ops::Not::not"
        )]
        antigravity_inclusive_output: bool,
    }

    pub fn serialize<S: Serializer>(
        value: &Option<TurnProgress>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value
            .as_ref()
            .map(|progress| Stored {
                progress,
                antigravity_inclusive_output: progress
                    .usage
                    .is_some_and(|u| u.source == TurnUsageSource::AntigravityPromptResult),
            })
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<TurnProgress>, D::Error> {
        let Some(stored) = Option::<Stored<TurnProgress>>::deserialize(deserializer)? else {
            return Ok(None);
        };
        let mut progress = stored.progress;
        if !stored.antigravity_inclusive_output
            && let Some(usage) = &mut progress.usage
            && usage.source == TurnUsageSource::AntigravityPromptResult
            && let (Some(output), Some(thought)) = (
                usage.counts.output_tokens,
                usage.counts.reasoning_output_tokens,
            )
            && let Some(inclusive) = output.checked_sub(thought)
            && inclusive >= thought
        {
            usage.counts.output_tokens = Some(inclusive);
        }
        Ok(Some(progress))
    }
}

impl TurnHeader {
    pub(super) fn valid_changes(&self) -> bool {
        use bytebite_code_contracts::TurnChanges;
        match &self.changes {
            Some(TurnChanges::Pending) => !self.status.is_active(),
            Some(TurnChanges::Measured {
                file_count,
                additions,
                deletions,
                kind,
                single_path,
                files,
            }) => {
                !self.status.is_active()
                    && files.iter().all(|file| !file.path.is_empty())
                    && match file_count {
                        0 => {
                            *additions == 0
                                && *deletions == 0
                                && kind.is_none()
                                && single_path.is_none()
                        }
                        1 => {
                            kind.is_some()
                                && single_path.as_ref().is_some_and(|path| !path.is_empty())
                        }
                        _ => kind.is_some() && single_path.is_none(),
                    }
            }
            _ => true,
        }
    }

    pub(super) fn valid_failure_detail(&self) -> bool {
        self.failure_detail.as_deref().is_none_or(|detail| {
            self.status == TurnStatus::Failed
                && super::provider_ingest::valid_failure_detail(detail)
        })
    }
}

fn json<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}
/// One change saves several short texts at once. Their identities start with the
/// time, so their rows go into the same few index pages. Random identities
/// would rewrite a page of every index for each text.
fn identity() -> String {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let random = Uuid::new_v4().into_bytes();
    let mut tail = [0; 10];
    tail[..6].copy_from_slice(&random[..6]);
    tail[6..].copy_from_slice(&random[12..]);
    uuid::Builder::from_unix_timestamp_millis(since_epoch.as_millis() as u64, &tail)
        .into_uuid()
        .to_string()
}
fn count(value: usize) -> Result<u32, String> {
    value
        .try_into()
        .map_err(|_| "History collection exceeds the position limit".into())
}
fn prefix_end(value: &str, limit: usize) -> usize {
    let mut end = limit.min(value.len());
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    end
}

/// Write only scalar-aligned parts; no later projection needs to decode a giant JSON row.
pub(super) fn put_text(
    tx: &Transaction<'_>,
    session: &str,
    owner: &str,
    field: &str,
    value: &str,
) -> Result<HistoryTextValue, String> {
    put_text_changed(tx, session, owner, field, value).map(|(value, _)| value)
}

fn put_text_changed(
    tx: &Transaction<'_>,
    session: &str,
    owner: &str,
    field: &str,
    value: &str,
) -> Result<(HistoryTextValue, bool), String> {
    let existing: Option<(String, String, i64, String)> = tx
        .query_row_prepared(
            "SELECT id,revision,byte_length,CASE WHEN length(CAST(preview AS BLOB))<=512 THEN preview END FROM paging_texts WHERE session_id=?1 AND owner_id=?2 AND field=?3",
            params![session, owner, field],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let preview = &value[..prefix_end(value, PREVIEW_BYTES)];
    let length = i64::try_from(value.len()).map_err(|_| "History text is too large")?;
    if let Some((id, revision, old_length, old_preview)) = &existing {
        if *old_length < 0 {
            return Err("Invalid saved text length".into());
        }
        // A preview that holds the whole value settles it. Only a longer one
        // needs its saved parts.
        if *old_length == length
            && old_preview == preview
            && (preview.len() == value.len() || text_matches(tx, id, value)?)
        {
            return Ok((
                HistoryTextValue {
                    preview: preview.into(),
                    complete: preview.len() == value.len(),
                    byte_length: value.len().to_string(),
                    text_ref: HistoryTextRef {
                        id: id.clone(),
                        revision: revision.clone(),
                    },
                },
                false,
            ));
        }
    }
    let replaced = existing.is_some();
    let id = existing.map(|(id, _, _, _)| id).unwrap_or_else(identity);
    let revision = identity();
    tx.execute_prepared(
        "INSERT INTO paging_texts VALUES (?1,?2,?3,?4,?5,?6,?7) \
         ON CONFLICT(id) DO UPDATE SET revision=excluded.revision,byte_length=excluded.byte_length,preview=excluded.preview",
        params![id, session, owner, field, revision, length, preview],
    ).map_err(|e| e.to_string())?;
    if replaced {
        tx.execute_prepared("DELETE FROM paging_text_parts WHERE text_id=?1", [&id])
            .map_err(|e| e.to_string())?;
    }
    if !value.is_empty() {
        let mut insert = tx
            .prepare_cached("INSERT INTO paging_text_parts VALUES (?1,?2,?3,?4)")
            .map_err(|e| e.to_string())?;
        let mut start = 0;
        let mut position = 0_i64;
        while start < value.len() {
            let end = start + prefix_end(&value[start..], PART_BYTES);
            insert
                .execute(params![id, position, start as i64, &value[start..end]])
                .map_err(|e| e.to_string())?;
            start = end;
            position += 1;
        }
    }
    Ok((
        HistoryTextValue {
            preview: preview.into(),
            complete: preview.len() == value.len(),
            byte_length: value.len().to_string(),
            text_ref: HistoryTextRef { id, revision },
        },
        true,
    ))
}

pub(super) fn text_matches(db: &Connection, id: &str, expected: &str) -> Result<bool, String> {
    compare_text_parts(db, id, expected, expected.len())
}

/// External readers trim outer whitespace. Compare without loading the full
/// saved text. Equal lengths always use the exact storage comparison.
pub(super) fn compare_text_parts(
    db: &Connection,
    id: &str,
    expected: &str,
    saved_len: usize,
) -> Result<bool, String> {
    let mut matched = 0;
    let mut statement=db.prepare_cached("SELECT position,start_byte,length(CAST(content AS BLOB)),CASE WHEN length(CAST(content AS BLOB))<=65536 THEN content END FROM paging_text_parts WHERE text_id=?1 ORDER BY position").map_err(|e|e.to_string())?;
    let mut rows = statement.query([id]).map_err(|e| e.to_string())?;
    let mut position = 0_i64;
    let mut offset = 0_usize;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let found_position: i64 = row.get(0).map_err(|e| e.to_string())?;
        let start: i64 = row.get(1).map_err(|e| e.to_string())?;
        let length: i64 = row.get(2).map_err(|e| e.to_string())?;
        if found_position != position
            || start != offset as i64
            || !(1..=PART_BYTES as i64).contains(&length)
        {
            return Err("Invalid saved text parts".into());
        }
        let part = row
            .get_ref(3)
            .map_err(|e| e.to_string())?
            .as_str()
            .map_err(|e| e.to_string())?;
        if part.len() as i64 != length {
            return Err("Invalid saved text part length".into());
        }
        let end = offset
            .checked_add(part.len())
            .ok_or("Saved text length overflow")?;
        let trim = saved_len > expected.len();
        let part = if trim && matched == 0 {
            part.trim_start()
        } else {
            part
        };
        let remaining = &expected.as_bytes()[matched..];
        let take = part.len().min(remaining.len());
        if part.as_bytes()[..take] != remaining[..take]
            || (take < part.len() && (!trim || !part[take..].trim().is_empty()))
        {
            return Ok(false);
        }
        matched += take;
        offset = end;
        position += 1;
    }
    if offset != saved_len {
        return Err("Saved text parts are incomplete".into());
    }
    Ok(matched == expected.len())
}

fn retire_field(
    tx: &Transaction<'_>,
    session: &str,
    owner: &str,
    field: &str,
) -> Result<(), String> {
    let retired: Option<String> = tx
        .query_row_prepared(
            "DELETE FROM paging_texts WHERE session_id=?1 AND owner_id=?2 AND field=?3 RETURNING id",
            params![session, owner, field],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = retired {
        tx.execute_prepared(
            "INSERT OR IGNORE INTO paging_text_tombstones VALUES (?1,?2)",
            params![id, session],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn retire_files(
    tx: &Transaction<'_>,
    session: &str,
    item: &str,
    position: i64,
) -> Result<(), String> {
    tx.execute_prepared(
        "INSERT OR IGNORE INTO paging_text_tombstones
         SELECT id,session_id FROM paging_texts WHERE session_id=?1 AND owner_id IN
             (SELECT id FROM paging_files WHERE session_id=?1 AND item_id=?2 AND position>=?3)",
        params![session, item, position],
    )
    .map_err(|e| e.to_string())?;
    tx.execute_prepared(
        "DELETE FROM paging_texts WHERE session_id=?1 AND owner_id IN
             (SELECT id FROM paging_files WHERE session_id=?1 AND item_id=?2 AND position>=?3)",
        params![session, item, position],
    )
    .map_err(|e| e.to_string())?;
    tx.execute_prepared(
        "DELETE FROM paging_files WHERE session_id=?1 AND item_id=?2 AND position>=?3",
        params![session, item, position],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn retire_selections(
    tx: &Transaction<'_>,
    session: &str,
    question: &str,
    position: i64,
) -> Result<(), String> {
    tx.execute_prepared(
        "INSERT OR IGNORE INTO paging_text_tombstones
         SELECT id,session_id FROM paging_texts WHERE session_id=?1 AND owner_id IN
             (SELECT id FROM paging_selections WHERE session_id=?1 AND question_id=?2 AND position>=?3)",
        params![session, question, position],
    )
    .map_err(|e| e.to_string())?;
    tx.execute_prepared(
        "DELETE FROM paging_texts WHERE session_id=?1 AND owner_id IN
             (SELECT id FROM paging_selections WHERE session_id=?1 AND question_id=?2 AND position>=?3)",
        params![session, question, position],
    )
    .map_err(|e| e.to_string())?;
    tx.execute_prepared(
        "DELETE FROM paging_selections WHERE session_id=?1 AND question_id=?2 AND position>=?3",
        params![session, question, position],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn retire_questions(
    tx: &Transaction<'_>,
    session: &str,
    request: &str,
    position: i64,
) -> Result<(), String> {
    let parents =
        "SELECT id FROM paging_questions WHERE session_id=?1 AND request_id=?2 AND position>=?3";
    let selections = format!(
        "SELECT id FROM paging_selections WHERE session_id=?1 AND question_id IN ({parents})"
    );
    // One owner set lets SQLite seek by both session and owner for each text.
    let owners = format!("{parents} UNION ALL {selections}");
    tx.execute(
        &format!("INSERT OR IGNORE INTO paging_text_tombstones
                  SELECT id,session_id FROM paging_texts WHERE session_id=?1 AND owner_id IN ({owners})"),
        params![session, request, position],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        &format!("DELETE FROM paging_texts WHERE session_id=?1 AND owner_id IN ({owners})"),
        params![session, request, position],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        &format!(
            "DELETE FROM paging_selections WHERE session_id=?1 AND question_id IN ({parents})"
        ),
        params![session, request, position],
    )
    .map_err(|e| e.to_string())?;
    tx.execute_prepared(
        "DELETE FROM paging_questions WHERE session_id=?1 AND request_id=?2 AND position>=?3",
        params![session, request, position],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn migrate(tx: &Transaction<'_>) -> Result<(), String> {
    tx.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
    {
        let mut statement = tx
            .prepare("SELECT id FROM sessions ORDER BY rowid")
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let session: String = row.get(0).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO paging_positions(session_id) VALUES (?1)",
                [&session],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    {
        let mut statement = tx
            .prepare(
                "SELECT id,session_id,position,payload FROM turns ORDER BY session_id,position",
            )
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: String = row.get(0).map_err(|e| e.to_string())?;
            let session: String = row.get(1).map_err(|e| e.to_string())?;
            let position: u32 = row.get(2).map_err(|e| e.to_string())?;
            let payload: String = row.get(3).map_err(|e| e.to_string())?;
            let turn: Turn =
                serde_json::from_str(&payload).map_err(|e| format!("Invalid saved Turn: {e}"))?;
            if turn.id != id || turn.session_id != session || turn.position != position {
                return Err("Invalid saved Turn identity or position".into());
            }
            index_turn(tx, &turn)?;
        }
    }
    {
        let mut statement = tx
            .prepare("SELECT id,session_id,turn_id,position,payload FROM items ORDER BY session_id,position")
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: String = row.get(0).map_err(|e| e.to_string())?;
            let session: String = row.get(1).map_err(|e| e.to_string())?;
            let turn: String = row.get(2).map_err(|e| e.to_string())?;
            let position: u32 = row.get(3).map_err(|e| e.to_string())?;
            let payload: String = row.get(4).map_err(|e| e.to_string())?;
            let item: Item =
                serde_json::from_str(&payload).map_err(|e| format!("Invalid saved Item: {e}"))?;
            if item.id != id
                || item.session_id != session
                || item.turn_id != turn
                || item.position != position
            {
                return Err("Invalid saved Item identity or position".into());
            }
            index_item(tx, &super::history_store::saved_item(&item))?;
        }
    }
    {
        // rowid is the pre-paging Request order. Assign the per-Turn position once.
        let mut statement = tx
            .prepare("SELECT id,session_id,turn_id,payload FROM requests ORDER BY session_id,rowid")
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: String = row.get(0).map_err(|e| e.to_string())?;
            let session: String = row.get(1).map_err(|e| e.to_string())?;
            let turn: String = row.get(2).map_err(|e| e.to_string())?;
            let payload: String = row.get(3).map_err(|e| e.to_string())?;
            let request: ApprovalRequest = serde_json::from_str(&payload)
                .map_err(|e| format!("Invalid saved Request: {e}"))?;
            if request.id != id || request.turn_id != turn {
                return Err("Invalid saved Request identity".into());
            }
            index_request(tx, &session, &request)?;
        }
    }
    Ok(())
}

/// The parts of a removed Session's Items and Requests, inner ones first.
/// An index of their own would be written again for every file and question.
pub(super) const REMOVE_OWNED: [&str; 3] = [
    "DELETE FROM paging_selections WHERE session_id=?1 AND question_id IN
       (SELECT id FROM paging_questions WHERE request_id IN
         (SELECT id FROM paging_requests WHERE session_id=?1))",
    "DELETE FROM paging_questions WHERE session_id=?1 AND request_id IN
       (SELECT id FROM paging_requests WHERE session_id=?1)",
    "DELETE FROM paging_files WHERE session_id=?1 AND item_id IN
       (SELECT id FROM paging_items WHERE session_id=?1)",
];

pub(super) fn index_update(tx: &Transaction<'_>, update: &EntityUpdate) -> Result<(), String> {
    match update {
        EntityUpdate::SessionChanged { session } => {
            tx.execute_prepared(
                "INSERT OR IGNORE INTO paging_positions(session_id) VALUES (?1)",
                [&session.id],
            )
            .map_err(|e| e.to_string())?;
        }
        EntityUpdate::SessionRemoved { session_id } => {
            // These rows name their owner first in every index, so reach them
            // through the owners while those still exist.
            for sql in REMOVE_OWNED {
                tx.execute(sql, [session_id]).map_err(|e| e.to_string())?;
            }
            for table in [
                "paging_requests",
                "paging_items",
                "paging_turns",
                "paging_texts",
                "paging_text_tombstones",
                "paging_positions",
            ] {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE session_id=?1"),
                    [session_id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        EntityUpdate::TurnChanged { turn, .. } => index_turn(tx, turn)?,
        EntityUpdate::ItemChanged { item, .. } => {
            index_item(tx, &super::history_store::saved_item(item))?
        }
        EntityUpdate::RequestChanged {
            session_id,
            request,
        } => index_request(tx, session_id, request)?,
        _ => {}
    }
    Ok(())
}

fn index_turn(tx: &Transaction<'_>, turn: &Turn) -> Result<(), String> {
    let session = &turn.session_id;
    let owner = &turn.id;
    if turn.model_selection.effort.is_none() {
        retire_field(tx, session, owner, "modelEffort")?;
    }
    if turn.error.is_none() {
        retire_field(tx, session, owner, "error")?;
    }
    let header = TurnHeader {
        native_boundary: turn.native_boundary.clone(),
        changes: turn.changes.clone(),
        background_task_id: turn.background_task_id.clone(),
        delegated_task_ids: turn.delegated_task_ids.clone(),
        origin: turn.origin,
        compaction: turn.compaction,
        automatic_restart_chain: turn.automatic_restart_chain.clone(),
        id: owner.clone(),
        session_id: session.clone(),
        position: turn.position,
        status: turn.status,
        started_at_ms: turn.started_at_ms,
        settled_at_ms: turn.settled_at_ms,
        model_provider: put_text(
            tx,
            session,
            owner,
            "modelProvider",
            &turn.model_selection.provider,
        )?,
        model_id: put_text(tx, session, owner, "modelId", &turn.model_selection.model)?,
        model_effort: turn
            .model_selection
            .effort
            .as_ref()
            .map(|v| put_text(tx, session, owner, "modelEffort", v))
            .transpose()?,
        model_modes: turn.model_selection.modes.clone(),
        resolved_model: turn.resolved_model.clone(),
        progress: turn.progress.clone(),
        failure_detail: turn.failure_detail.clone(),
        limit: turn.limit,
        limit_continuation: turn.limit_continuation.clone(),
        work_modes: turn.work_modes.clone(),
        runtime_mode: put_text(tx, session, owner, "runtimeMode", &turn.runtime_mode)?,
        error: turn
            .error
            .as_ref()
            .map(|v| put_text(tx, session, owner, "error", v))
            .transpose()?,
    };
    let status = json(&turn.status)?;
    let header = json(&header)?;
    // Naming an unchanged status would write its index page again.
    let same_status = tx
        .execute_prepared(
            "UPDATE paging_turns SET header=?4 WHERE id=?1 AND session_id=?2 AND position=?3 AND status=?5",
            params![owner, session, turn.position, header, status],
        )
        .map_err(|e| e.to_string())?;
    if same_status != 0 {
        return Ok(());
    }
    let written = tx.execute_prepared(
        "INSERT INTO paging_turns(id,session_id,position,status,header) VALUES (?1,?2,?3,?4,?5) \
         ON CONFLICT(id) DO UPDATE SET status=excluded.status,header=excluded.header \
         WHERE paging_turns.session_id=excluded.session_id AND paging_turns.position=excluded.position",
        params![owner, session, turn.position, status, header],
    ).map_err(|e| e.to_string())?;
    if written == 0 {
        return Err("Saved Turn identity or position changed".into());
    }
    let changed = tx
        .execute_prepared(
            "UPDATE paging_positions SET next_turn=?2 WHERE session_id=?1 AND next_turn<?2",
            params![session, i64::from(turn.position) + 1],
        )
        .map_err(|e| e.to_string())?;
    let known = changed != 0
        || tx
            .query_row_prepared(
                "SELECT EXISTS(SELECT 1 FROM paging_positions WHERE session_id=?1)",
                [session],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
    if !known {
        return Err("Turn belongs to a missing Session".into());
    }
    Ok(())
}

/// What an Item's saved row holds beside its header.
struct SavedItemRow {
    kind: String,
    completed: bool,
    turn: String,
    position: u32,
    session: String,
    changes_revision: Option<String>,
    child: Option<String>,
    reference: Option<String>,
}

fn index_item(tx: &Transaction<'_>, item: &Item) -> Result<(), String> {
    let session = &item.session_id;
    let owner = &item.id;
    let existing: Option<SavedItemRow> = tx
        .query_row_prepared(
            "SELECT kind,completed,turn_id,position,session_id,changes_revision,child_item_id,provider_reference FROM paging_items WHERE id=?1",
            [owner],
            |r| {
                Ok(SavedItemRow {
                    kind: r.get(0)?,
                    completed: r.get(1)?,
                    turn: r.get(2)?,
                    position: r.get(3)?,
                    session: r.get(4)?,
                    changes_revision: r.get(5)?,
                    child: r.get(6)?,
                    reference: r.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if existing.as_ref().is_some_and(|saved| {
        saved.turn != item.turn_id || saved.position != item.position || &saved.session != session
    }) {
        return Err("Saved Item identity or position changed".into());
    }
    let previous_revision = existing
        .as_ref()
        .and_then(|saved| saved.changes_revision.clone());
    let (work, changes_revision) = if let Some(work) = &item.work {
        let change_count = count(work.changes.len())?;
        let previous_count: i64 = if existing.is_some() {
            tx.query_row_prepared(
                "SELECT count(*) FROM paging_files WHERE item_id=?1",
                [owner],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?
        } else {
            0
        };
        let mut changes_changed =
            previous_revision.is_none() || previous_count != i64::from(change_count);
        for (position, change) in work.changes.iter().enumerate() {
            let position = count(position)?;
            let part: Option<String> = tx
                .query_row_prepared(
                    "SELECT id FROM paging_files WHERE item_id=?1 AND position=?2",
                    params![owner, position],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let is_new = part.is_none();
            let part = part.unwrap_or_else(identity);
            let (path, path_changed) = put_text_changed(tx, session, &part, "path", &change.path)?;
            let (kind, kind_changed) =
                put_text_changed(tx, session, &part, "change", &change.change)?;
            let (diff, diff_changed) = put_text_changed(tx, session, &part, "diff", &change.diff)?;
            let file = HistoryFileChange {
                id: part.clone(),
                position,
                path,
                change: kind,
                diff,
            };
            if is_new || path_changed || kind_changed || diff_changed {
                changes_changed = true;
                tx.execute_prepared("INSERT INTO paging_files VALUES (?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET header=excluded.header", params![part,session,owner,position,json(&file)?]).map_err(|e| e.to_string())?;
            }
        }
        if previous_count > i64::from(change_count) {
            retire_files(tx, session, owner, i64::from(change_count))?;
        }
        let revision = if changes_changed {
            Some(identity())
        } else {
            previous_revision
        };
        (
            Some(HistoryWorkItem {
                delegated_task_id: delegation_id(item.kind, work),
                title: put_text(tx, session, owner, "title", &work.title)?,
                status: work.status,
                output: put_text(tx, session, owner, "output", &work.output)?,
                output_deleted_at_ms: None,
                output_dropped_bytes: work.output_dropped_bytes,
                change_count,
                lines: super::changed_lines::of(&work.changes),
                action: work.action.clone(),
            }),
            revision,
        )
    } else {
        // Only a row that held work has a changes revision, and only that
        // work left files, a title or an output behind.
        if previous_revision.is_some() {
            retire_files(tx, session, owner, 0)?;
            retire_field(tx, session, owner, "title")?;
            retire_field(tx, session, owner, "output")?;
        }
        (None, None)
    };
    let header = HistoryItem {
        child_request: item.child_request.clone(),
        skills: item.skills.clone(),
        attachments: item.attachments.clone(),
        id: owner.clone(),
        session_id: session.clone(),
        turn_id: item.turn_id.clone(),
        position: item.position,
        kind: item.kind,
        completed: item.completed,
        created_at_ms: item.created_at_ms,
        text: put_text(tx, session, owner, "text", &item.text)?,
        work,
        // Progress is live only (history_live): it is never written per tick.
        subagent: item.subagent.clone().map(|mut subagent| {
            subagent.progress = None;
            if !item.completed || subagent.result.is_some() {
                subagent.last_message = None;
            }
            subagent
        }),
        child_item_id: item.child_item_id.clone(),
        sender_session_id: item.sender_session_id.clone(),
        compaction: item.compaction.clone(),
        inline_compaction: item.inline_compaction,
        delegated_task_ids: item.delegated_task_ids.as_deref().map(<[String]>::to_vec),
    };
    let kind = json(&item.kind)?;
    let header = json(&header)?;
    // SQLite writes an index page again for every column a statement names,
    // even when the value stays the same. Name only what changed.
    let unmoved = existing.as_ref().filter(|saved| {
        saved.kind == kind
            && saved.reference == item.provider_reference
            && saved.child == item.child_item_id
    });
    match unmoved {
        Some(saved) if saved.completed == item.completed => tx.execute_prepared(
            "UPDATE paging_items SET header=?2,changes_revision=?3 WHERE id=?1",
            params![owner, header, changes_revision],
        ),
        Some(_) => tx.execute_prepared(
            "UPDATE paging_items SET completed=?2,header=?3,changes_revision=?4 WHERE id=?1",
            params![owner, item.completed, header, changes_revision],
        ),
        None => tx.execute_prepared(
            "INSERT INTO paging_items (id,session_id,turn_id,position,kind,completed,provider_reference,header,changes_revision,child_item_id) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) \
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,completed=excluded.completed,provider_reference=excluded.provider_reference,header=excluded.header,changes_revision=excluded.changes_revision,child_item_id=excluded.child_item_id",
            params![owner,session,item.turn_id,item.position,kind,item.completed,item.provider_reference,header,changes_revision,item.child_item_id],
        ),
    }
    .map_err(|e| e.to_string())?;
    // A Turn's counts describe its own collections, which hold no child's work (GEN-68).
    let own = i64::from(item.child_item_id.is_none());
    // A child's work moves none of its Turn's counts and is neither its prompt
    // nor its reply. Reading those again would step over the child's transcript.
    let apart = |kind: &str, child: bool| child && kind != "\"userMessage\"";
    let unlinked = apart(&kind, item.child_item_id.is_some())
        && existing
            .as_ref()
            .is_none_or(|saved| apart(&saved.kind, saved.child.is_some()));
    // The saved row is uncounted by what it was, not by what replaces it.
    let (old_items, old_notices, old_unfinished) = existing
        .map(|saved| {
            let was_own = i64::from(saved.child.is_none());
            (
                was_own,
                was_own * i64::from(saved.kind == "\"notice\""),
                was_own * i64::from(!saved.completed),
            )
        })
        .unwrap_or((0, 0, 0));
    let known = if unlinked {
        tx.query_row_prepared(
            "SELECT EXISTS(SELECT 1 FROM paging_turns WHERE id=?1 AND session_id=?2)",
            params![item.turn_id, session],
            |r| r.get(0),
        )
    } else {
        tx.execute_prepared(
        "UPDATE paging_turns SET item_count=item_count+?2, notice_count=notice_count+?3, unfinished_count=unfinished_count+?4, \
         user_item_id=(SELECT id FROM paging_items WHERE session_id=?5 AND turn_id=?1 AND kind='\"userMessage\"' ORDER BY position LIMIT 1), \
         final_item_id=(SELECT id FROM paging_items WHERE session_id=?5 AND turn_id=?1 AND kind='\"assistantMessage\"' AND completed=1 AND child_item_id IS NULL ORDER BY position DESC LIMIT 1) WHERE id=?1 AND session_id=?5",
        params![item.turn_id,own-old_items,own*i64::from(item.kind == ItemKind::Notice)-old_notices,own*i64::from(!item.completed)-old_unfinished,session],
    )
        .map(|changed| changed > 0)
    }
    .map_err(|e| e.to_string())?;
    if !known {
        return Err("Item belongs to a missing Turn".into());
    }
    tx.execute_prepared(
        "UPDATE paging_positions SET next_item=?2 WHERE session_id=?1 AND next_item<?2",
        params![session, i64::from(item.position) + 1],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn index_request(
    tx: &Transaction<'_>,
    session: &str,
    request: &ApprovalRequest,
) -> Result<(), String> {
    let existing: Option<(u32, String, String)> = tx
        .query_row_prepared(
            "SELECT position,turn_id,session_id FROM paging_requests WHERE id=?1",
            [&request.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if existing
        .as_ref()
        .is_some_and(|(_, turn, previous_session)| {
            turn != &request.turn_id || previous_session != session
        })
    {
        return Err("Saved Request parent changed".into());
    }
    let position = if let Some((position, _, _)) = &existing {
        *position
    } else {
        tx.query_row_prepared("SELECT COALESCE(MAX(position)+1,0) FROM paging_requests WHERE session_id=?1 AND turn_id=?2", params![session,request.turn_id], |r| r.get(0)).map_err(|e| e.to_string())?
    };
    let receipt_questions = request.question.as_ref().filter(|question| {
        request.status == RequestStatus::Resolved
            || question
                .answers
                .as_ref()
                .is_some_and(|answers| !answers.is_empty())
    });
    if let Some(question) = receipt_questions {
        for (position, q) in question.questions.iter().enumerate() {
            let position = count(position)?;
            let part: Option<String> = tx
                .query_row_prepared(
                    "SELECT id FROM paging_questions WHERE request_id=?1 AND position=?2",
                    params![request.id, position],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let part = part.unwrap_or_else(identity);
            let answer = question
                .answers
                .as_ref()
                .and_then(|answers| answers.iter().find(|answer| answer.question_id == q.id));
            let selections = answer
                .map(|answer| answer.option_ids.as_slice())
                .unwrap_or_default();
            for (selection_position, option_id) in selections.iter().enumerate() {
                let selection_position = count(selection_position)?;
                let selected: Option<String> = tx
                    .query_row_prepared(
                        "SELECT id FROM paging_selections WHERE question_id=?1 AND position=?2",
                        params![part, selection_position],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;
                let selected = selected.unwrap_or_else(identity);
                let label = q
                    .options
                    .iter()
                    .find(|option| &option.id == option_id)
                    .map(|option| option.label.as_str())
                    .unwrap_or(option_id);
                let header = HistoryQuestionSelection {
                    id: selected.clone(),
                    position: selection_position,
                    label: put_text(tx, session, &selected, "label", label)?,
                };
                tx.execute_prepared("INSERT INTO paging_selections VALUES (?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET header=excluded.header WHERE paging_selections.header<>excluded.header", params![selected,session,part,selection_position,json(&header)?]).map_err(|e| e.to_string())?;
            }
            retire_selections(tx, session, &part, selections.len() as i64)?;
            if q.header.is_none() {
                retire_field(tx, session, &part, "header")?;
            }
            if answer.is_none() {
                retire_field(tx, session, &part, "freeText")?;
            }
            let header = HistoryQuestionAnswer {
                id: part.clone(),
                position,
                header: q
                    .header
                    .as_ref()
                    .map(|v| put_text(tx, session, &part, "header", v))
                    .transpose()?,
                prompt: put_text(tx, session, &part, "prompt", &q.prompt)?,
                free_text: answer
                    .map(|a| put_text(tx, session, &part, "freeText", &a.text))
                    .transpose()?,
                skipped: answer.is_none_or(|a| a.option_ids.is_empty() && a.text.is_empty()),
                selection_count: count(selections.len())?,
            };
            tx.execute_prepared("INSERT INTO paging_questions VALUES (?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET header=excluded.header WHERE paging_questions.header<>excluded.header", params![part,session,request.id,position,json(&header)?]).map_err(|e| e.to_string())?;
        }
    }
    retire_questions(
        tx,
        session,
        &request.id,
        receipt_questions.map_or(0, |q| q.questions.len()) as i64,
    )?;
    let selected = request
        .selected_option
        .as_ref()
        .and_then(|id| request.options.iter().find(|option| &option.id == id))
        .map(|option| {
            put_text(
                tx,
                session,
                &request.id,
                "selectedOptionLabel",
                &option.label,
            )
        })
        .transpose()?;
    if selected.is_none() {
        retire_field(tx, session, &request.id, "selectedOptionLabel")?;
    }
    let header = HistoryRequest {
        id: request.id.clone(),
        turn_id: request.turn_id.clone(),
        item_id: request.item_id.clone(),
        position,
        status: request.status,
        is_question: request.question.is_some(),
        has_selected_option: request.selected_option.is_some(),
        response_submitted: request.response_submitted,
        uncertain: request.uncertain,
        title: put_text(tx, session, &request.id, "title", &request.title)?,
        subject: put_text(tx, session, &request.id, "subject", &request.subject)?,
        selected_option_label: selected,
        question_count: count(request.question.as_ref().map_or(0, |q| q.questions.len()))?,
        has_answers: request
            .question
            .as_ref()
            .and_then(|q| q.answers.as_ref())
            .is_some_and(|answers| !answers.is_empty()),
        child_item_id: request.child_item_id.clone(),
        child_title: request.child_title.clone(),
    };
    tx.execute_prepared("INSERT INTO paging_requests VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET status=excluded.status,header=excluded.header", params![request.id,session,request.turn_id,position,json(&request.status)?,request.provider_reference,json(&header)?]).map_err(|e| e.to_string())?;
    if existing.is_none() {
        let changed = tx.execute_prepared("UPDATE paging_turns SET request_count=request_count+1 WHERE id=?1 AND session_id=?2", params![request.turn_id,session]).map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Request belongs to a missing Turn".into());
        }
    }
    Ok(())
}
