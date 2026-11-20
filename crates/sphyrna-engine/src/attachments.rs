use super::attachment_content::{FILE_LIMIT, IMAGE_LIMIT, TEXT_LIMIT};
use super::{Engine, State, attachment_content, id};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusqlite::{OptionalExtension, params};
use sphyrna_contracts::{
    AttachedMessageTarget, Command, EntityUpdate, MessageAttachment, MessageAttachmentContent,
    MessageAttachmentKind,
};
use sphyrna_provider::attached_input::PreparedAttachment;
use std::collections::HashSet;
use std::{borrow::Cow, fs::File, io::Read};

const MAX_DRAFTS: u32 = 32;
const MAX_PER_MESSAGE: usize = 8;
const MAX_ORIGINAL_BYTES: usize = 16 * 1024 * 1024;

pub(super) const SCHEMA: &str = "
CREATE TABLE message_attachments (
    id TEXT PRIMARY KEY,
    session_id TEXT REFERENCES sessions(id) ON DELETE CASCADE,
    item_id TEXT REFERENCES paging_items(id) ON DELETE CASCADE,
    queued_message_id TEXT,
    metadata TEXT NOT NULL,
    original BLOB NOT NULL,
    prepared_text TEXT,
    CHECK(item_id IS NULL OR queued_message_id IS NULL),
    CHECK(session_id IS NOT NULL OR (item_id IS NULL AND queued_message_id IS NULL))
);
CREATE INDEX message_attachments_session ON message_attachments(session_id, item_id, queued_message_id);
PRAGMA user_version=9;
";

pub(super) struct LoadAttachments {
    pub metadata: Vec<MessageAttachment>,
    pub input: Vec<PreparedAttachment>,
}

impl LoadAttachments {
    fn new() -> Self {
        Self {
            metadata: vec![],
            input: vec![],
        }
    }

    pub fn summaries(&self) -> Option<Vec<MessageAttachment>> {
        (!self.metadata.is_empty()).then(|| self.metadata.clone())
    }
}

impl Engine {
    /// Filesystem admission belongs to the host's explicit selection grant. This
    /// entry point accepts only an already opened local file.
    pub fn prepare_message_attachment_file(
        &self,
        draft_session_id: Option<&str>,
        name: &str,
        file: File,
    ) -> Result<MessageAttachment, String> {
        let before = file
            .metadata()
            .map_err(|_| "The selected file could not be read.")?;
        if !before.is_file() || before.len() > FILE_LIMIT as u64 {
            return Err("Choose a regular file up to 8 MiB.".into());
        }
        let mut bytes = Vec::new();
        (&file)
            .take(FILE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "The selected file could not be read.")?;
        let after = file
            .metadata()
            .map_err(|_| "The selected file could not be read.")?;
        if bytes.len() as u64 != before.len()
            || before.len() != after.len()
            || before.modified().ok() != after.modified().ok()
        {
            return Err("The selected file changed during preparation. Select it again.".into());
        }
        self.prepare_message_attachment(draft_session_id, name, bytes)
    }

    pub fn prepare_message_attachment_bytes(
        &self,
        draft_session_id: Option<&str>,
        name: &str,
        data_base64: &str,
    ) -> Result<MessageAttachment, String> {
        if data_base64.len() > FILE_LIMIT.div_ceil(3) * 4 {
            return Err("The attachment exceeds 8 MiB.".into());
        }
        let bytes = STANDARD
            .decode(data_base64)
            .map_err(|_| "Invalid attachment bytes.")?;
        self.prepare_message_attachment(draft_session_id, name, bytes)
    }

    fn prepare_message_attachment(
        &self,
        draft_session_id: Option<&str>,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<MessageAttachment, String> {
        let (kind, mime, text) = attachment_content::prepare(name, &bytes)?;
        let attachment = MessageAttachment {
            id: id(),
            name: name.into(),
            mime_type: mime.into(),
            kind,
            size_bytes: bytes.len() as u32,
        };
        self.with_attachments(|state, db| {
            if draft_session_id.is_some_and(|session| !state.sessions.contains_key(session)) {
                return Err("The attachment's Session no longer exists.".into());
            }
            let count: u32 = db.query_row(
                "SELECT count(*) FROM message_attachments WHERE item_id IS NULL AND queued_message_id IS NULL",
                [], |row| row.get(0),
            ).map_err(|error| error.to_string())?;
            if count >= MAX_DRAFTS {
                return Err("Remove an unused draft attachment before preparing another.".into());
            }
            db.execute(
                "INSERT INTO message_attachments(id,session_id,metadata,original,prepared_text) VALUES (?1,?2,?3,?4,?5)",
                params![attachment.id, draft_session_id, encode(&attachment)?, bytes, text],
            ).map_err(|error| error.to_string())?;
            Ok(attachment)
        })
    }

    pub fn remove_draft_attachment(
        &self,
        draft_session_id: Option<&str>,
        attachment_id: &str,
    ) -> Result<(), String> {
        self.with_attachments(|_, db| {
            db.execute(
                "DELETE FROM message_attachments WHERE id=?1 AND session_id IS ?2 AND item_id IS NULL AND queued_message_id IS NULL",
                params![attachment_id, draft_session_id],
            ).map_err(|error| error.to_string())?;
            Ok(())
        })
    }

    pub fn read_draft_attachment(
        &self,
        draft_session_id: Option<&str>,
        attachment_id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        self.read_attachment(draft_session_id, None, None, attachment_id)
    }

    pub fn read_message_attachment(
        &self,
        session_id: &str,
        item_id: &str,
        attachment_id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        self.read_attachment(Some(session_id), Some(item_id), None, attachment_id)
    }

    pub fn read_queued_attachment(
        &self,
        session_id: &str,
        queued_message_id: &str,
        attachment_id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        self.read_attachment(
            Some(session_id),
            None,
            Some(queued_message_id),
            attachment_id,
        )
    }

    fn read_attachment(
        &self,
        session: Option<&str>,
        item: Option<&str>,
        queued: Option<&str>,
        id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        let (raw, bytes, text): (String, Vec<u8>, Option<String>) =
            self.attachment_store(true, |_, db| {
                db.query_row(
                    "SELECT metadata, original, prepared_text FROM message_attachments
                 WHERE id=?1 AND session_id IS ?2 AND item_id IS ?3 AND queued_message_id IS ?4
                 AND length(original) BETWEEN 1 AND ?5 AND length(CAST(metadata AS BLOB)) <= 2048
                 AND (prepared_text IS NULL OR length(CAST(prepared_text AS BLOB)) <= ?6)",
                    params![
                        id,
                        session,
                        item,
                        queued,
                        FILE_LIMIT as u32,
                        TEXT_LIMIT as u32
                    ],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "Attachment not found for this message or draft.".into())
            })?;
        Ok(MessageAttachmentContent {
            attachment: check_metadata(&raw, id, bytes.len())?,
            data_base64: STANDARD.encode(bytes),
            text_preview: text.map(|text| text.chars().take(2048).collect()),
        })
    }

    fn with_attachments<T>(
        &self,
        operation: impl FnOnce(&State, &rusqlite::Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        self.attachment_store(false, operation)
    }

    fn attachment_store<T>(
        &self,
        read_only: bool,
        operation: impl FnOnce(&State, &rusqlite::Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let state = self.0.lock_state()?;
        let usable = if read_only {
            Self::history_readable(&state)
        } else {
            !Self::storage_failed(&state)
        };
        if state.closing || !usable {
            return Err("Attachment storage is unavailable.".into());
        }
        let store = state
            .store
            .as_ref()
            .ok_or("Attachment storage is unavailable.")?;
        operation(&state, &store.connection)
    }
}

fn encode(attachment: &MessageAttachment) -> Result<String, String> {
    serde_json::to_string(attachment).map_err(|error| error.to_string())
}

fn check_metadata(raw: &str, id: &str, size: usize) -> Result<MessageAttachment, String> {
    let attachment: MessageAttachment =
        serde_json::from_str(raw).map_err(|error| error.to_string())?;
    if attachment.id != id
        || attachment.size_bytes as usize != size
        || size == 0
        || size > FILE_LIMIT
    {
        return Err("The saved attachment has inconsistent identity or size.".into());
    }
    Ok(attachment)
}

pub(super) fn load(
    state: &State,
    session: Option<&str>,
    queued_message: Option<&str>,
    ids: &[String],
    user_text: &str,
) -> Result<LoadAttachments, String> {
    if ids.is_empty() {
        return Ok(LoadAttachments::new());
    }
    if ids.len() > MAX_PER_MESSAGE || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err("Use at most eight distinct attachments per message.".into());
    }
    let db = &state
        .store
        .as_ref()
        .ok_or("Attachment storage is unavailable.")?
        .connection;
    let mut result = LoadAttachments::new();
    let mut image_bytes = 0;
    let mut text_bytes = 0;
    let mut original_bytes = 0;
    for id in ids {
        let (raw, bytes, text, size): (String, Option<Vec<u8>>, Option<String>, u32) = db.query_row(
            "SELECT metadata, CASE WHEN prepared_text IS NULL THEN original END, prepared_text, length(original)
             FROM message_attachments WHERE id=?1 AND session_id IS ?2 AND queued_message_id IS ?3 AND item_id IS NULL
             AND length(original) BETWEEN 1 AND ?4 AND length(CAST(metadata AS BLOB)) <= 2048
             AND (prepared_text IS NULL OR length(CAST(prepared_text AS BLOB)) <= ?5)",
            params![id, session, queued_message, FILE_LIMIT as u32, TEXT_LIMIT as u32], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional().map_err(|error| error.to_string())?.ok_or("An attachment is missing, not ready, or belongs to another draft.")?;
        let attachment = check_metadata(&raw, id, size as usize)?;
        original_bytes += size as usize;
        match (attachment.kind, bytes, text) {
            (MessageAttachmentKind::Image, Some(bytes), None)
                if matches!(
                    attachment.mime_type.as_str(),
                    "image/gif" | "image/jpeg" | "image/png" | "image/webp"
                ) =>
            {
                image_bytes += bytes.len();
                result.input.push(PreparedAttachment::Image {
                    mime_type: attachment.mime_type.clone(),
                    bytes,
                });
            }
            (
                MessageAttachmentKind::Text
                | MessageAttachmentKind::Pdf
                | MessageAttachmentKind::Docx,
                None,
                Some(text),
            ) => {
                text_bytes += text.len();
                result.input.push(PreparedAttachment::Text {
                    name: attachment.name.clone(),
                    text,
                });
            }
            _ => return Err("The saved attachment content does not match its type.".into()),
        }
        if image_bytes > IMAGE_LIMIT
            || text_bytes > TEXT_LIMIT
            || original_bytes > MAX_ORIGINAL_BYTES
        {
            return Err("Attachments exceed the message limit of 4 MiB of images, 128 KiB of text, or 16 MiB of original files.".into());
        }
        result.metadata.push(attachment);
    }
    // Escaped JSON text is at most six bytes per input byte. The existing
    // provider frames top out at 8 MiB before envelope and model options.
    if image_bytes.div_ceil(3) * 4 + (user_text.len() + text_bytes) * 6 > 7 * 1024 * 1024 {
        return Err("The message and its attachments exceed the provider input budget.".into());
    }
    Ok(result)
}

pub(super) fn claim(
    tx: &rusqlite::Transaction<'_>,
    updates: &[EntityUpdate],
) -> Result<(), String> {
    for update in updates {
        if let EntityUpdate::ItemChanged { session_id, item } = update
            && let Some(attachments) = &item.attachments
        {
            for attachment in attachments {
                let count = tx.execute(
                    "UPDATE message_attachments SET session_id=?2, item_id=?3, queued_message_id=NULL
                     WHERE id=?1 AND metadata=?4 AND (session_id=?2 OR (session_id IS NULL AND ?5=0))
                     AND (item_id IS NULL OR item_id=?3)",
                    params![attachment.id, session_id, item.id, encode(attachment)?, item.position],
                ).map_err(|error| error.to_string())?;
                if count != 1 {
                    return Err("Could not claim the message attachment.".into());
                }
            }
        }
    }
    for update in updates {
        if let EntityUpdate::SessionChanged { session } = update {
            for entry in &session.queue.entries {
                for attachment in entry.attachments.iter().flatten() {
                    let count = tx.execute(
                        "UPDATE message_attachments SET queued_message_id=?2 WHERE id=?1 AND session_id=?3
                         AND metadata=?4 AND item_id IS NULL AND (queued_message_id IS NULL OR queued_message_id=?2)",
                        params![attachment.id, entry.id, session.id, encode(attachment)?],
                    ).map_err(|error| error.to_string())?;
                    if count != 1 {
                        return Err("Could not claim the queued attachment.".into());
                    }
                }
            }
            tx.execute(
                "DELETE FROM message_attachments WHERE session_id=?1 AND queued_message_id IS NOT NULL
                 AND queued_message_id NOT IN (SELECT value FROM json_each(?2))",
                params![session.id, serde_json::to_string(&session.queue.entries.iter().map(|entry| &entry.id).collect::<Vec<_>>()).map_err(|error| error.to_string())?],
            ).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

pub(super) type AttachedInputs<'a> = (&'a AttachedMessageTarget, &'a [String], &'a str);

/// Route attached input through the exact same first/next/queued Turn operations
/// and receipts as text-only input. The original command is retained for preflight.
pub(super) fn message_operation(
    command: &Command,
) -> (Cow<'_, Command>, Option<AttachedInputs<'_>>) {
    let Command::SubmitAttachedMessage {
        command_id,
        target,
        text,
        attachment_ids,
    } = command
    else {
        return (Cow::Borrowed(command), None);
    };
    let operation = match target {
        AttachedMessageTarget::Draft {
            expected_draft_revision,
        } => Command::StartSession {
            command_id: command_id.clone(),
            text: text.clone(),
            expected_draft_revision: expected_draft_revision.clone(),
        },
        AttachedMessageTarget::Session { session_id } => Command::SendMessage {
            command_id: command_id.clone(),
            session_id: session_id.clone(),
            text: text.clone(),
        },
        AttachedMessageTarget::Queue {
            session_id,
            model_selection,
        } => Command::QueueMessage {
            command_id: command_id.clone(),
            session_id: session_id.clone(),
            text: text.clone(),
            model_selection: model_selection.clone(),
        },
    };
    (Cow::Owned(operation), Some((target, attachment_ids, text)))
}

impl Engine {
    pub(super) fn load_message_attachments(
        &self,
        state: &State,
        target: &AttachedMessageTarget,
        ids: &[String],
        text: &str,
    ) -> Result<LoadAttachments, String> {
        if ids.is_empty() {
            return Err("Select an attachment before sending.".into());
        }
        let (session_id, provider_id) = match target {
            AttachedMessageTarget::Draft { .. } => (
                None,
                Some(
                    state
                        .setup
                        .as_ref()
                        .map(|setup| setup.provider_instance.as_str())
                        .unwrap_or_else(|| state.providers.primary_id()),
                ),
            ),
            AttachedMessageTarget::Session { session_id } => {
                let session = state.sessions.get(session_id).ok_or("Session not found.")?;
                (
                    Some(session_id.as_str()),
                    Some(session.summary.provider_instance.as_str()),
                )
            }
            // Captured entries may wait for a provider that currently cannot send attachments.
            AttachedMessageTarget::Queue { session_id, .. } => (Some(session_id.as_str()), None),
        };
        if provider_id.is_some_and(|id| {
            !state
                .providers
                .descriptor(id)
                .is_some_and(|provider| provider.capabilities.attachments)
        }) {
            return Err("This provider cannot send attachments.".into());
        }
        load(state, session_id, None, ids, text)
    }
}
