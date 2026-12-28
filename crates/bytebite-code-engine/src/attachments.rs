use super::attachment_content::{FILE_LIMIT, PREVIEW_LIMIT};
use super::{Engine, State, attachment_content, id};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    AttachedMessageTarget, Command, CommandReceipt, EntityUpdate, MessageAttachment,
    MessageAttachmentContent, MessageAttachmentKind,
};
use bytebite_code_provider::attached_input::PreparedAttachment;
use rusqlite::{OptionalExtension, Params, params};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::{
    borrow::Cow,
    fs,
    fs::File,
    io::{Read, Write},
};

const MAX_DRAFTS: u32 = 256;
pub(super) const MAX_PER_MESSAGE: usize = 100;
const MAX_TOTAL_IMAGE_BYTES: usize = 80 * 1024 * 1024;
const IMAGES_OVER_LIMIT: &str = "Attachments exceed the message limit of 80 MiB of images.";
const INLINE_PREVIEW_BASE64_LIMIT: usize = 2 * 1024 * 1024;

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

pub(super) fn disk_path(attachments_dir: &Path, id: &str, name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let safe = safe.trim_matches('.');
    if safe.is_empty() {
        attachments_dir.join(id)
    } else {
        attachments_dir.join(format!("{id}-{safe}"))
    }
}

pub(super) fn collect_rows<P: Params>(
    connection: &rusqlite::Connection,
    sql: &str,
    params: P,
) -> Result<Vec<(String, String)>, String> {
    let mut statement = connection.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params, |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    let mut collected = Vec::new();
    for row in rows {
        collected.push(row.map_err(|error| error.to_string())?);
    }
    Ok(collected)
}

pub(super) fn reclaim_drafts(
    db: &rusqlite::Connection,
    directory: &Path,
    retained: &std::collections::HashSet<(Option<String>, String)>,
) -> Result<(), String> {
    const UNCLAIMED: &str = "item_id IS NULL AND queued_message_id IS NULL";
    let mut abandoned = Vec::new();
    {
        let mut query = db
            .prepare(&format!(
                "SELECT session_id, id, metadata FROM message_attachments WHERE {UNCLAIMED}"
            ))
            .map_err(|e| e.to_string())?;
        let mut rows = query.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let key = (
                row.get(0).map_err(|e| e.to_string())?,
                row.get(1).map_err(|e| e.to_string())?,
            );
            if !retained.contains(&key) {
                abandoned.push((key.1, row.get(2).map_err(|e| e.to_string())?));
            }
        }
    }
    if abandoned.is_empty() {
        return Ok(());
    }
    let tx = db.unchecked_transaction().map_err(|e| e.to_string())?;
    {
        let mut delete = tx
            .prepare(&format!(
                "DELETE FROM message_attachments WHERE id=?1 AND {UNCLAIMED}"
            ))
            .map_err(|e| e.to_string())?;
        for (id, _) in &abandoned {
            delete.execute([id]).map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    remove_disk_files(directory, &abandoned);
    Ok(())
}

pub(super) fn remove_disk_files(attachments_dir: &Path, rows: &[(String, String)]) {
    for (id, raw_metadata) in rows {
        if let Ok(attachment) = serde_json::from_str::<MessageAttachment>(raw_metadata) {
            let _ = fs::remove_file(disk_path(attachments_dir, id, &attachment.name));
        } else {
            let _ = fs::remove_file(attachments_dir.join(id));
        }
    }
}

const PENDING: &str = ".pending";

/// The store is exclusively owned at startup. Only interrupted preparations
/// can have left files here, including a Quit before the draft was registered.
#[cfg(unix)]
pub(super) fn reclaim_pending(attachments_dir: &Path) {
    use rustix::fs::{AtFlags, Dir, Mode, OFlags, open, openat, unlinkat};

    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let Ok(root) = open(attachments_dir, flags, Mode::empty()) else {
        return;
    };
    let Ok(pending) = openat(&root, PENDING, flags, Mode::empty()) else {
        return;
    };
    // Keep deletion bound to the directory we enumerated even if renamed.
    let Ok(files) = Dir::read_from(&pending) else {
        return;
    };
    for entry in files.flatten() {
        let name = entry.file_name();
        if uuid::Uuid::try_parse_ascii(name.to_bytes()).is_ok() {
            let _ = unlinkat(&pending, name, AtFlags::empty());
        }
    }
}

#[cfg(windows)]
pub(super) fn reclaim_pending(attachments_dir: &Path) {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    // A held directory handle without delete sharing cannot be renamed or
    // replaced, so deletion by path stays bound to the directory enumerated.
    // Opening the reparse point itself refuses a junction or symbolic link.
    let hold = |path: &Path| {
        let directory = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .ok()?;
        let metadata = directory.metadata().ok()?;
        (metadata.is_dir() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
            .then_some(directory)
    };
    let Some(_root) = hold(attachments_dir) else {
        return;
    };
    let pending_dir = attachments_dir.join(PENDING);
    let Some(_pending) = hold(&pending_dir) else {
        return;
    };
    let Ok(files) = fs::read_dir(&pending_dir) else {
        return;
    };
    for entry in files.flatten() {
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|name| uuid::Uuid::try_parse(name).is_ok())
        {
            // Removes a link itself, never its target, and refuses directories.
            let _ = fs::remove_file(pending_dir.join(name));
        }
    }
}

fn ensure_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|error| error.to_string())?;
    if !path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Err("Attachment storage is unavailable.".into());
    }
    Ok(())
}

fn write_disk_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        ensure_directory(parent)?;
    }
    let mut file = File::create_new(path).map_err(|error| error.to_string())?;
    if let Err(error) = file.write_all(bytes) {
        let _ = fs::remove_file(path);
        return Err(error.to_string());
    }
    Ok(())
}

fn draft_metadata(
    db: &rusqlite::Connection,
    session: Option<&str>,
    id: &str,
) -> Result<String, String> {
    db.query_row(
        "SELECT metadata FROM message_attachments
         WHERE id=?1 AND session_id IS ?2 AND item_id IS NULL
         AND queued_message_id IS NULL AND length(CAST(metadata AS BLOB)) <= 2048",
        params![id, session],
        |row| row.get(0),
    )
    .map_err(|_| "Attachment not found for this draft.".to_string())
}

fn saved_metadata(id: &str, raw: &str) -> Result<MessageAttachment, String> {
    let attachment: MessageAttachment =
        serde_json::from_str(raw).map_err(|error| error.to_string())?;
    let size = attachment.size_bytes as usize;
    if attachment.id != id || size > FILE_LIMIT || Path::new(id).file_name() != Some(id.as_ref()) {
        return Err("The saved attachment has inconsistent identity or size.".into());
    }
    Ok(attachment)
}

// Open while the ownership row is locked. A subsequent unlink cannot redirect
// a preview, and path-only inputs never need a copy of the file contents.
fn open_saved(
    attachments_dir: &Path,
    id: &str,
    raw: &str,
    legacy_blob: &[u8],
) -> Result<(MessageAttachment, PathBuf, File), String> {
    let attachment = saved_metadata(id, raw)?;
    let size = attachment.size_bytes as usize;
    let path = disk_path(attachments_dir, id, &attachment.name);
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    // Open a reparse point itself; the is_file check below then refuses it.
    // Default sharing keeps deletion possible while the handle stays readable.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = match options.open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if legacy_blob.len() != size {
                return Err("The saved attachment file is missing from disk.".into());
            }
            write_disk_file(&path, legacy_blob)?;
            options.open(&path).map_err(|error| error.to_string())?
        }
        Err(error) => return Err(error.to_string()),
    };
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.len() != size as u64 {
        return Err("The saved attachment has inconsistent identity or size.".into());
    }
    Ok((attachment, path, file))
}

fn saved_bytes(file: File, attachment: &MessageAttachment) -> Result<Vec<u8>, String> {
    let size = attachment.size_bytes as usize;
    let mut bytes = Vec::with_capacity(size);
    file.take(size as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() != size {
        return Err("The saved attachment has inconsistent identity or size.".into());
    }
    Ok(bytes)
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
            return Err("Choose a regular file up to 50 MiB.".into());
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

    /// Copies a file of the Session's own saved message to its draft. The message keeps its file;
    /// the copy gets a new draft ID, and no user path is opened again.
    pub fn prepare_saved_attachment(
        &self,
        session: &str,
        item: &str,
        id: &str,
    ) -> Result<MessageAttachment, String> {
        let (attachment,_,file) = self.with_attachments(|state,db,dir| {
            if !state.sessions.contains_key(session) {
                return Err("The attachment's session no longer exists.".into());
            }
            let (raw,blob):(String,Vec<u8>) = db.query_row(
                "SELECT metadata,original FROM message_attachments WHERE id=?1 AND session_id=?2 AND item_id=?3 AND length(CAST(metadata AS BLOB))<=2048",
                params![id,session,item], |row| Ok((row.get(0)?,row.get(1)?)))
                .optional().map_err(|e|e.to_string())?
                .ok_or_else(|| String::from("Attachment not found for this message or draft."))?;
            open_saved(dir,id,&raw,&blob)
        })?;
        self.prepare_message_attachment_file(Some(session), &attachment.name, file)
    }

    pub fn prepare_message_attachment_bytes(
        &self,
        draft_session_id: Option<&str>,
        name: &str,
        data_base64: &str,
    ) -> Result<MessageAttachment, String> {
        if data_base64.len() > FILE_LIMIT.div_ceil(3) * 4 {
            return Err("The attachment exceeds 50 MiB.".into());
        }
        let bytes = STANDARD
            .decode(data_base64)
            .map_err(|_| "Invalid attachment bytes.")?;
        self.prepare_message_attachment(draft_session_id, name, bytes)
    }

    /// Prepare owned clipboard bytes in-process without a base64 round trip.
    /// The same size, content, name and draft ownership rules apply to every source.
    pub fn prepare_message_attachment(
        &self,
        draft_session_id: Option<&str>,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<MessageAttachment, String> {
        let prepared = attachment_content::prepare(name, bytes)?;
        let attachment = MessageAttachment {
            id: id(),
            name: name.into(),
            mime_type: prepared.mime_type.into(),
            kind: prepared.kind,
            size_bytes: prepared.bytes.len() as u32,
        };
        let validate = |state: &State, db: &rusqlite::Connection, attachments_dir: &Path| {
            if draft_session_id.is_some_and(|session| !state.sessions.contains_key(session)) {
                return Err("The attachment's session no longer exists.".into());
            }
            let count: u32 = db
                .query_row(
                    "SELECT count(*) FROM message_attachments WHERE item_id IS NULL AND queued_message_id IS NULL",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            if count >= MAX_DRAFTS {
                return Err("Remove an unused draft attachment before preparing another.".into());
            }
            Ok(disk_path(attachments_dir, &attachment.id, &attachment.name))
        };
        // Write the large body outside the lock. The final path only appears
        // after the draft is durable, so startup can always reclaim either name.
        let path = self.with_attachments(validate)?;
        let directory = path.parent().ok_or("Attachment storage is unavailable.")?;
        ensure_directory(directory)?;
        let pending = directory.join(PENDING).join(&attachment.id);
        write_disk_file(&pending, &prepared.bytes)?;
        let inserted = self.with_attachments(|state, db, attachments_dir| {
            if validate(state, db, attachments_dir)? != path {
                return Err("Attachment storage is unavailable.".into());
            }
            let store = state.store.as_ref().ok_or("Attachment storage is unavailable.")?;
            let _wait = store.write_wait()?;
            db.execute(
                "INSERT INTO message_attachments(id,session_id,metadata,original,prepared_text) VALUES (?1,?2,?3,?4,?5)",
                params![
                    attachment.id,
                    draft_session_id,
                    encode(&attachment)?,
                    Vec::<u8>::new(),
                    prepared.preview_text
                ],
            ).map_err(|error| error.to_string())?;
            if let Err(error) = fs::rename(&pending, &path) {
                db.execute("DELETE FROM message_attachments WHERE id=?1", [&attachment.id])
                    .map_err(|error| error.to_string())?;
                return Err(error.to_string());
            }
            Ok(())
        });
        if let Err(error) = inserted {
            let _ = fs::remove_file(pending);
            return Err(error);
        }
        Ok(attachment)
    }

    pub fn remove_draft_attachment(
        &self,
        draft_session_id: Option<&str>,
        attachment_id: &str,
    ) -> Result<(), String> {
        self.with_attachments(|state, db, attachments_dir| {
            let store = state.store.as_ref().ok_or("Attachment storage is unavailable.")?;
            let _wait = store.write_wait()?;
            let rows = collect_rows(
                db,
                "SELECT id, metadata FROM message_attachments WHERE id=?1 AND session_id IS ?2 AND item_id IS NULL AND queued_message_id IS NULL",
                params![attachment_id, draft_session_id],
            )?;
            db.execute(
                "DELETE FROM message_attachments WHERE id=?1 AND session_id IS ?2 AND item_id IS NULL AND queued_message_id IS NULL",
                params![attachment_id, draft_session_id],
            )
            .map_err(|error| error.to_string())?;
            remove_disk_files(attachments_dir, &rows);
            Ok(())
        })
    }

    /// Check a previous submission after it leaves the dispatch queue. A deleted
    /// Session loses its receipts, so only intact draft ownership proves no delivery.
    pub fn check_attachment_delivery(
        &self,
        command: &Command,
    ) -> Result<Option<CommandReceipt>, String> {
        let Command::SubmitAttachedMessage {
            command_id,
            target,
            attachment_ids,
            ..
        } = command
        else {
            return Err("Expected a message with attachments.".into());
        };
        if attachment_ids.is_empty() {
            return Err("Select an attachment before sending.".into());
        }
        self.with_attachments(|state, db, _| {
            let store = state
                .store
                .as_ref()
                .ok_or("Attachment storage is unavailable.")?;
            let tx = db.unchecked_transaction().map_err(|e| e.to_string())?;
            let receipt = store.receipt(command_id)?;
            if receipt.is_none() {
                let session = match target {
                    AttachedMessageTarget::Draft { .. } => None,
                    AttachedMessageTarget::Session { session_id }
                    | AttachedMessageTarget::Steer { session_id, .. }
                    | AttachedMessageTarget::Queue { session_id, .. } => Some(session_id.as_str()),
                };
                if session.is_some_and(|id| !state.sessions.contains_key(id)) {
                    return Err("The attachment's session no longer exists.".into());
                }
                validate_attachment_ids(attachment_ids)?;
                for id in attachment_ids {
                    saved_metadata(id, &draft_metadata(&tx, session, id)?)?;
                }
            }
            tx.commit().map_err(|e| e.to_string())?;
            Ok(receipt)
        })
    }

    /// Restore composer chips without reading or encoding the file body.
    pub fn draft_attachment_metadata(
        &self,
        session: Option<&str>,
        id: &str,
    ) -> Result<MessageAttachment, String> {
        self.attachment_store(true, |_, db, directory| {
            let raw = draft_metadata(db, session, id)?;
            open_saved(directory, id, &raw, &[]).map(|(metadata, _, _)| metadata)
        })
    }

    pub fn read_draft_attachment(
        &self,
        draft_session_id: Option<&str>,
        attachment_id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        self.read_attachment(draft_session_id, None, None, attachment_id)
    }

    /// Read metadata only, including messages outside the visible history window.
    pub fn session_attachments(
        &self,
        session_id: &str,
        offset: u32,
    ) -> Result<bytebite_code_contracts::SessionAttachmentPage, String> {
        self.attachment_store(true, |_, db, _| {
            let total = db.query_row(
                "SELECT count(*) FROM message_attachments WHERE session_id=?1 AND item_id IS NOT NULL",
                [session_id],
                |row| row.get(0),
            ).map_err(|error| error.to_string())?;
            let rows = collect_rows(db,
                "SELECT a.item_id, a.metadata FROM message_attachments a
                 JOIN paging_items i ON i.id=a.item_id
                 WHERE a.session_id=?1 AND a.item_id IS NOT NULL
                 ORDER BY i.position DESC, a.rowid LIMIT 40 OFFSET ?2",
                params![session_id, offset])?;
            let entries = rows.into_iter().map(|(item, raw)| {
                serde_json::from_str(&raw).map(|metadata| (item, metadata))
                    .map_err(|error| error.to_string())
            }).collect::<Result<Vec<_>, _>>()?;
            Ok(bytebite_code_contracts::SessionAttachmentPage { entries, total })
        })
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
        let (attachment, file, text): (MessageAttachment, File, Option<String>) = self
            .attachment_store(true, |_, db, attachments_dir| {
                let (raw, legacy_blob, text): (String, Vec<u8>, Option<String>) = db
                    .query_row(
                        "SELECT metadata, original, prepared_text FROM message_attachments
                 WHERE id=?1 AND session_id IS ?2 AND item_id IS ?3 AND queued_message_id IS ?4
                 AND length(CAST(metadata AS BLOB)) <= 2048
                 AND (prepared_text IS NULL OR length(CAST(prepared_text AS BLOB)) <= ?5)",
                        params![
                            id,
                            session,
                            item,
                            queued,
                            (PREVIEW_LIMIT.max(128 * 1024)) as u32
                        ],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| {
                        String::from("Attachment not found for this message or draft.")
                    })?;
                let (attachment, _, file) = open_saved(attachments_dir, id, &raw, &legacy_blob)?;
                Ok((attachment, file, text))
            })?;
        let data_base64 = if attachment.kind == MessageAttachmentKind::Image
            || attachment.size_bytes as usize <= INLINE_PREVIEW_BASE64_LIMIT
        {
            STANDARD.encode(saved_bytes(file, &attachment)?)
        } else {
            String::new()
        };
        Ok(MessageAttachmentContent {
            attachment,
            data_base64,
            text_preview: text.map(|text| text.chars().take(2048).collect()),
        })
    }

    fn with_attachments<T>(
        &self,
        operation: impl FnOnce(&State, &rusqlite::Connection, &Path) -> Result<T, String>,
    ) -> Result<T, String> {
        self.attachment_store(false, operation)
    }

    fn attachment_store<T>(
        &self,
        read_only: bool,
        operation: impl FnOnce(&State, &rusqlite::Connection, &Path) -> Result<T, String>,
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
        operation(&state, &store.connection, &store.attachments_dir)
    }
}

fn encode(attachment: &MessageAttachment) -> Result<String, String> {
    serde_json::to_string(attachment).map_err(|error| error.to_string())
}

/// An attachment the provider receives as an image; these count toward a message's image limit.
pub(super) fn sends_as_image(attachment: &MessageAttachment) -> bool {
    attachment.kind == MessageAttachmentKind::Image
        && matches!(
            attachment.mime_type.as_str(),
            "image/gif" | "image/jpeg" | "image/png" | "image/webp"
        )
}

mod delivery_images;
pub(super) use delivery_images::ImageCopies;
use delivery_images::image_budget;

type Saved = (MessageAttachment, PathBuf, File);

impl Engine {
    pub(super) fn command_images(&self, command: &Command) -> ImageCopies {
        let (session, ids, text) = match command {
            Command::SubmitAttachedMessage {
                target,
                attachment_ids,
                text,
                ..
            } if !attachment_ids.is_empty() => {
                let session = match target {
                    AttachedMessageTarget::Queue { .. } => return ImageCopies::default(),
                    AttachedMessageTarget::Draft { .. } => None,
                    AttachedMessageTarget::Session { session_id }
                    | AttachedMessageTarget::Steer { session_id, .. } => Some(session_id.as_str()),
                };
                (session, attachment_ids, text)
            }
            Command::SteerQueuedMessage {
                session_id,
                message_id,
                ..
            } => return self.queued_images(session_id, message_id),
            _ => return ImageCopies::default(),
        };
        let Ok(state) = self.0.lock_state() else {
            return ImageCopies::default();
        };
        if Self::answers_without_folders(&state, command) {
            return ImageCopies::default();
        }
        Self::attachment_images(state, session, ids, text)
    }

    fn attachment_images(
        state: impl std::ops::Deref<Target = State>,
        session: Option<&str>,
        ids: &[String],
        text: &str,
    ) -> ImageCopies {
        let files = open_batch(&state, session, None, ids);
        drop(state);
        let files = files.unwrap_or_default();
        let budget = image_budget(
            text,
            files.iter().filter(|(a, _, _)| sends_as_image(a)).count(),
        );
        ImageCopies::prepare(files, budget)
    }

    /// A new independent Session has no desktop draft or its provider.
    pub(super) fn launch_attachments(&self, ids: &[String], text: &str) -> Option<LoadAttachments> {
        if ids.is_empty() {
            return Some(LoadAttachments::new());
        }
        let images = Self::attachment_images(self.0.lock_state().ok()?, None, ids, text);
        let state = self.0.lock_state().ok()?;
        load(&state, None, None, ids, Some((text, &images))).ok()
    }

    pub(super) fn queued_images(&self, session_id: &str, entry_id: &str) -> ImageCopies {
        let Ok(state) = self.0.lock_state() else {
            return ImageCopies::default();
        };
        let Some(entry) = state.sessions.get(session_id).and_then(|session| {
            session
                .summary
                .queue
                .entries
                .iter()
                .find(|e| e.id == entry_id)
        }) else {
            return ImageCopies::default();
        };
        let Some(expected) = &entry.attachments else {
            return ImageCopies::default();
        };
        let budget = image_budget(
            &entry.text,
            expected.iter().filter(|a| sends_as_image(a)).count(),
        );
        let ids = expected.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        let files = open_batch(&state, Some(session_id), Some(entry_id), &ids);
        drop(state);
        ImageCopies::prepare(files.unwrap_or_default(), budget)
    }
}

/// Both queue dispatch and Steer must read the exact saved inputs of this entry.
pub(super) fn load_queued(
    state: &State,
    session_id: &str,
    entry_id: &str,
    expected: &[MessageAttachment],
    text: &str,
    copies: &ImageCopies,
) -> Result<LoadAttachments, String> {
    let ids = expected
        .iter()
        .map(|file| file.id.clone())
        .collect::<Vec<_>>();
    let loaded = load(
        state,
        Some(session_id),
        Some(entry_id),
        &ids,
        Some((text, copies)),
    )?;
    if loaded.metadata != expected {
        return Err("The queued attachment metadata changed.".into());
    }
    Ok(loaded)
}

fn validate_attachment_ids(ids: &[String]) -> Result<(), String> {
    if ids.len() > MAX_PER_MESSAGE || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err("Use at most 100 distinct attachments per message.".into());
    }
    Ok(())
}

fn open_batch(
    state: &State,
    session: Option<&str>,
    queued_message: Option<&str>,
    ids: &[String],
) -> Result<Vec<Saved>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    validate_attachment_ids(ids)?;
    let store = state
        .store
        .as_ref()
        .ok_or("Attachment storage is unavailable.")?;
    let db = &store.connection;
    let attachments_dir = &store.attachments_dir;
    let mut files = Vec::with_capacity(ids.len());
    let mut image_bytes = 0usize;
    for id in ids {
        let (raw, legacy_blob): (String, Vec<u8>) = db
            .query_row(
                "SELECT metadata, original
                 FROM message_attachments WHERE id=?1 AND session_id IS ?2 AND queued_message_id IS ?3 AND item_id IS NULL
                 AND length(CAST(metadata AS BLOB)) <= 2048",
                params![id, session, queued_message],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|error| error.to_string())?
            .ok_or("An attachment is missing, not ready, or belongs to another draft.")?;
        let (attachment, path, file) = open_saved(attachments_dir, id, &raw, &legacy_blob)?;
        let image = sends_as_image(&attachment);
        if image {
            image_bytes += attachment.size_bytes as usize;
            if image_bytes > MAX_TOTAL_IMAGE_BYTES {
                return Err(IMAGES_OVER_LIMIT.into());
            }
        }
        files.push((attachment, path, file));
    }
    Ok(files)
}

fn load(
    state: &State,
    session: Option<&str>,
    queued_message: Option<&str>,
    ids: &[String],
    delivery: Option<(&str, &ImageCopies)>,
) -> Result<LoadAttachments, String> {
    let files = open_batch(state, session, queued_message, ids)?;
    let mut result = LoadAttachments::new();
    let count = files.iter().filter(|(m, _, _)| sends_as_image(m)).count();
    let mut remaining = delivery.map_or(0, |(text, _)| image_budget(text, count));
    for (attachment, path, file) in files {
        let Some((_, copies)) = delivery else {
            result.metadata.push(attachment);
            continue;
        };
        if sends_as_image(&attachment) {
            let copy = copies.get(&attachment.id);
            let size = copy.map_or(attachment.size_bytes as usize, |(_, bytes)| bytes.len());
            remaining = remaining.checked_sub(size).ok_or("These images exceed the provider message size limit. Send fewer or smaller images at a time.")?;
            let (mime_type, bytes) = match copy {
                Some((mime, bytes)) => (mime.to_string(), bytes.clone()),
                None => (
                    attachment.mime_type.clone(),
                    saved_bytes(file, &attachment)?,
                ),
            };
            result.input.push(PreparedAttachment::Image {
                name: attachment.name.clone(),
                path,
                mime_type,
                bytes,
            });
        } else {
            result.input.push(PreparedAttachment::File {
                name: attachment.name.clone(),
                path,
                mime_type: attachment.mime_type.clone(),
            });
        }
        result.metadata.push(attachment);
    }
    Ok(result)
}

/// The attachments a waiting queued message has after an edit, in `ids` order:
/// those it keeps and those prepared for its Session's draft.
pub(super) fn edited(
    state: &State,
    session_id: &str,
    message_id: &str,
    ids: &[String],
) -> Result<Option<Vec<MessageAttachment>>, String> {
    let session = state.sessions.get(session_id).ok_or("Session not found")?;
    let entry = session
        .summary
        .queue
        .entries
        .iter()
        .find(|entry| entry.id == message_id)
        .ok_or(bytebite_code_queue::NO_LONGER_QUEUED)?;
    validate_attachment_ids(ids)?;
    let mut result = Vec::with_capacity(ids.len());
    for id in ids {
        let kept = entry
            .attachments
            .iter()
            .flatten()
            .find(|attachment| &attachment.id == id);
        match kept {
            Some(attachment) => result.push(attachment.clone()),
            None => result.extend(
                load(
                    state,
                    Some(session_id),
                    None,
                    std::slice::from_ref(id),
                    None,
                )?
                .metadata,
            ),
        }
    }
    // Count both retained and newly prepared images against queue storage.
    let image_bytes: usize = result
        .iter()
        .filter(|attachment| sends_as_image(attachment))
        .map(|attachment| attachment.size_bytes as usize)
        .sum();
    if image_bytes > MAX_TOTAL_IMAGE_BYTES {
        return Err(IMAGES_OVER_LIMIT.into());
    }
    Ok((!result.is_empty()).then_some(result))
}

/// Claude can start pending guidance as its own Turn. A direct Steer already
/// owns the images. Only its exact receipt, retired in this same transaction,
/// can give them to the opening user message. Queued images have no item yet.
fn continued_steer_owner<'a>(
    updates: &'a [EntityUpdate],
    message: &bytebite_code_contracts::Item,
) -> Option<&'a str> {
    use bytebite_code_contracts::{ItemKind, SteerStatus};
    if message.kind != ItemKind::UserMessage {
        return None;
    }
    let steer = updates.iter().find_map(|update| match update {
        EntityUpdate::SessionChanged { session } if session.id == message.session_id => {
            session.latest_steer.as_deref()
        }
        _ => None,
    })?;
    if steer.status != SteerStatus::Applied
        || steer.queue_message_id.is_some()
        || steer.turn_id == message.turn_id
    {
        return None;
    }
    updates
        .iter()
        .any(|update| {
            matches!(update,
                EntityUpdate::ItemChanged { session_id, item }
                    if session_id == &message.session_id && item.id == steer.item_id
                      && item.turn_id == steer.turn_id && item.kind == ItemKind::Notice
                      && item.attachments.is_none()
            )
        })
        .then_some(steer.item_id.as_str())
}

pub(super) fn claim(
    tx: &rusqlite::Transaction<'_>,
    updates: &[EntityUpdate],
) -> Result<Vec<(String, String)>, String> {
    let mut removed_files = Vec::new();
    for update in updates {
        if let EntityUpdate::ItemChanged { session_id, item } = update
            && let Some(attachments) = &item.attachments
        {
            let previous_owner = continued_steer_owner(updates, item);
            for attachment in attachments {
                let count = tx.execute(
                    "UPDATE message_attachments SET session_id=?2, item_id=?3, queued_message_id=NULL
                     WHERE id=?1 AND metadata=?4 AND (session_id=?2 OR (session_id IS NULL AND ?5=0))
                     AND (item_id IS NULL OR item_id=?3 OR item_id=?6)",
                    params![attachment.id, session_id, item.id, encode(attachment)?, item.position, previous_owner],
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
                // An edit may drop attachments the entry held; they go with it.
                let kept = serde_json::to_string(
                    &entry
                        .attachments
                        .iter()
                        .flatten()
                        .map(|attachment| &attachment.id)
                        .collect::<Vec<_>>(),
                )
                .map_err(|error| error.to_string())?;
                removed_files.extend(collect_rows(
                    tx,
                    "SELECT id, metadata FROM message_attachments WHERE session_id=?1 AND queued_message_id=?2
                     AND id NOT IN (SELECT value FROM json_each(?3))",
                    params![session.id, entry.id, &kept],
                )?);
                tx.execute(
                    "DELETE FROM message_attachments WHERE session_id=?1 AND queued_message_id=?2
                     AND id NOT IN (SELECT value FROM json_each(?3))",
                    params![session.id, entry.id, &kept],
                )
                .map_err(|error| error.to_string())?;
            }
            let ids_json = serde_json::to_string(
                &session
                    .queue
                    .entries
                    .iter()
                    .map(|entry| &entry.id)
                    .collect::<Vec<_>>(),
            )
            .map_err(|error| error.to_string())?;
            removed_files.extend(collect_rows(
                tx,
                "SELECT id, metadata FROM message_attachments WHERE session_id=?1 AND queued_message_id IS NOT NULL
                 AND queued_message_id NOT IN (SELECT value FROM json_each(?2))",
                params![session.id, &ids_json],
            )?);
            tx.execute(
                "DELETE FROM message_attachments WHERE session_id=?1 AND queued_message_id IS NOT NULL
                 AND queued_message_id NOT IN (SELECT value FROM json_each(?2))",
                params![session.id, &ids_json],
            )
            .map_err(|error| error.to_string())?;
        }
        if let EntityUpdate::SessionRemoved { session_id } = update {
            removed_files.extend(collect_rows(
                tx,
                "SELECT id, metadata FROM message_attachments WHERE session_id=?1",
                [session_id],
            )?);
        }
    }
    Ok(removed_files)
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
        ..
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
        AttachedMessageTarget::Steer {
            session_id,
            expected_turn_id,
            expected_provider_instance,
        } => Command::SteerTurn {
            command_id: command_id.clone(),
            session_id: session_id.clone(),
            expected_turn_id: expected_turn_id.clone(),
            expected_provider_instance: expected_provider_instance.clone(),
            text: text.clone(),
            skills: None,
        },
        AttachedMessageTarget::Queue {
            session_id,
            model_selection,
            stopping_turn_id,
        } => Command::QueueMessage {
            stopping_turn_id: stopping_turn_id.clone(),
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
        copies: &ImageCopies,
    ) -> Result<LoadAttachments, String> {
        if ids.is_empty() {
            return Err("Select an attachment before sending.".into());
        }
        let (session_id, provider_id) = match target {
            AttachedMessageTarget::Draft { .. } => (
                None,
                Some(
                    state
                        .draft
                        .as_ref()
                        .map(|draft| draft.provider_instance.as_str())
                        .unwrap_or_else(|| state.providers.primary_id()),
                ),
            ),
            AttachedMessageTarget::Steer { session_id, .. }
            | AttachedMessageTarget::Session { session_id } => {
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
        load(
            state,
            session_id,
            None,
            ids,
            provider_id.map(|_| (text, copies)),
        )
    }
}
