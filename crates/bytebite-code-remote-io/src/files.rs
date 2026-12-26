//! Transfers are bounded, process-local snapshots. A partial upload never
//! creates a workspace path. Only a verified, synced file is published.
use super::*;
use bytebite_code_checkpoint::workspace_tree::{
    EntryRevision, OpenWorkspace, OpenWorkspaceEntry, WorkspaceEntryError, WorkspaceIdentity,
};
use bytebite_code_contracts::{RemoteFileEntry, WorkspaceDirectoryEntryKind as Kind};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, Write},
};
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix::Stage;
#[cfg(windows)]
struct Stage {
    file: tempfile::NamedTempFile,
}
#[cfg(windows)]
impl Stage {
    fn create(_: &Request, _: &OpenWorkspace, _: bool) -> Result<Self> {
        Ok(Self {
            file: tempfile::NamedTempFile::new().map_err(|_| FAILED)?,
        })
    }
    fn publish(
        self,
        folder: &OpenWorkspace,
        path: &Path,
        expected: Option<EntryRevision>,
        admit: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
        };
        // The destination parent chain is pinned against rename/delete.
        // MoveFileEx without COPY_ALLOWED refuses cross-volume copies.
        folder.verify().map_err(|_| CHANGED)?;
        if let Some(revision) = expected {
            // Deny active/new writers until publication. Delete sharing is
            // required by MoveFileEx itself, so competing renames can still
            // race the last check. Never retry a sharing violation unlocked.
            let _guard = File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)
                .map_err(|_| CHANGED)?;
            let name = Path::new(path.file_name().ok_or(UNSAFE)?);
            let current = inspect(folder, name)?.ok_or(CHANGED)?;
            if current.revision != revision {
                return Err(CHANGED.into());
            }
            admit()?;
            self.file.persist(path)
        } else {
            admit()?;
            self.file.persist_noclobber(path)
        }
        .map_err(|_| FAILED)?;
        Ok(())
    }
}

const LIMIT: u64 = 32 * 1024 * 1024;
// The preview reads exactly two 48 KiB blocks. Full downloads also start
// there, then adapt one response at a time without prefetching.
const CHUNK: u64 = 48 * 1024;
const MAX_DOWNLOAD_CHUNK: u64 = 192 * 1024;
const ADAPT_FROM: u64 = 1024 * 1024;
const PAUSE: Duration = Duration::from_secs(2);
const MAX_UPLOAD_CHUNK: usize = 192 * 1024;
const PAGE: usize = 128;
const UNSAFE: &str = "Unsafe or unavailable workspace path";
const CHANGED: &str = "File or workspace changed. Refresh before retrying";
const OFFSET: &str = "Unexpected file offset";
const FAILED: &str = "Cannot stage or publish file on this filesystem";
const INVALID: &str = "File size or SHA-256 invalid";

// Claim a slot before allocating. Move it into the snapshot on success,
// so even a cancelled transfer counts until its last worker drops the bytes.
pub(super) struct TransferSlot {
    device: String,
    size: u64,
}

struct DownloadOffer {
    at: Instant,
    end: u64,
    length: u64,
}

pub(super) struct Transfer {
    path: PathBuf,
    root: WorkspaceIdentity,
    parent: WorkspaceIdentity,
    revision: Option<EntryRevision>,
    bytes: Vec<u8>,
    size: u64,
    offset: u64,
    sha256: String,
    last_offer: Option<DownloadOffer>,
    _slot: Arc<TransferSlot>,
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_name(name: &str) -> bool {
    if name.is_empty()
        || name.len() > 255
        || name.ends_with([' ', '.'])
        || name.eq_ignore_ascii_case(".git")
        || name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    !["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    })
}
fn validate(path: &str) -> Result<&Path> {
    if path.len() > 2048 || path.split('/').count() > 64 || !path.split('/').all(valid_name) {
        return Err(UNSAFE.into());
    }
    Ok(Path::new(path))
}
fn open(path: &Path) -> Result<OpenWorkspace> {
    OpenWorkspace::open(path).map_err(|_| UNSAFE.into())
}
fn identity(root: &OpenWorkspace) -> Result<WorkspaceIdentity> {
    root.identity().map_err(|_| UNSAFE.into())
}
fn parent(r: &Request, path: &Path) -> Result<OpenWorkspace> {
    open(&r.workspace.join(path.parent().ok_or(UNSAFE)?))
}
fn single_link(file: &File) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        file.metadata().is_ok_and(|m| m.nlink() == 1)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file owns the handle and info is writable for the whole call.
        (unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0)
            && info.nNumberOfLinks == 1
    }
}
fn inspect(root: &OpenWorkspace, path: &Path) -> Result<Option<OpenWorkspaceEntry>> {
    match root.entry(path, false) {
        Ok(entry) if !single_link(&entry.file) => Err(UNSAFE.into()),
        Ok(entry) if entry.size > LIMIT => Err(INVALID.into()),
        Ok(entry) => Ok(Some(entry)),
        Err(WorkspaceEntryError::Missing) => Ok(None),
        Err(_) => Err(UNSAFE.into()),
    }
}
fn revision(entry: &Option<OpenWorkspaceEntry>) -> Option<EntryRevision> {
    entry.as_ref().map(|e| e.revision)
}
fn version(entry: &Option<OpenWorkspaceEntry>) -> Option<String> {
    revision(entry).map(|v| digest(format!("{v:?}").as_bytes()))
}
fn list(root: &OpenWorkspace, path: &str, after: Option<String>) -> Result<Reply> {
    let path = if path.is_empty() {
        Path::new("")
    } else {
        validate(path)?
    };
    let folder = root.entry(path, true).map_err(|_| UNSAFE)?;
    let mut names = BTreeMap::new();
    folder
        .walk_directory_entries(Instant::now() + Duration::from_secs(2), |item| {
            if let Some((name, kind @ (Kind::File | Kind::Directory))) = item
                && valid_name(name)
                && after.as_deref().is_none_or(|a| name > a)
            {
                names.insert(name.to_owned(), matches!(kind, Kind::Directory));
                if names.len() > PAGE + 1 {
                    names.pop_last();
                }
            }
            Ok(())
        })
        .map_err(|_| "Cannot list directory within limits")?;
    let more = names.len() > PAGE;
    let mut items = Vec::new();
    let mut next = None;
    for (name, directory) in names.into_iter().take(PAGE) {
        if more {
            next = Some(name.clone())
        }
        let child = path.join(&name);
        let Ok(entry) = root.entry(&child, directory) else {
            continue;
        };
        if !directory && (!single_link(&entry.file) || entry.size > LIMIT) {
            continue;
        }
        items.push(RemoteFileEntry {
            name,
            directory,
            size: if directory { 0 } else { entry.size },
        });
    }
    root.verify_entry(path, true, &folder)
        .map_err(|_| CHANGED)?;
    Ok(Reply::Directory { items, next })
}

impl Transfer {
    fn download_length(&self, offset: u64, requested: Instant) -> u64 {
        if self.size < ADAPT_FROM || offset < 2 * CHUNK || offset != self.offset {
            return CHUNK;
        }
        let Some(last) = self.last_offer.as_ref().filter(|offer| offer.end == offset) else {
            return CHUNK;
        };
        // Overlapping requests are not evidence of a fast round trip.
        let Some(elapsed) = requested.checked_duration_since(last.at) else {
            return CHUNK;
        };
        if elapsed >= PAUSE {
            CHUNK
        } else if elapsed < Duration::from_millis(400) {
            (last.length + CHUNK).min(MAX_DOWNLOAD_CHUNK)
        } else if elapsed > Duration::from_millis(600) {
            (last.length / (2 * CHUNK)).max(1) * CHUNK
        } else {
            last.length
        }
    }

    fn status(&self, transfer_id: String) -> Reply {
        Reply::Transfer {
            path: self.path.to_string_lossy().into_owned(),
            transfer_id,
            offset: self.offset,
            size: self.size,
            sha256: self.sha256.clone(),
        }
    }
    fn verify(&self, r: &Request, root: &OpenWorkspace) -> Result<OpenWorkspace> {
        r.check()?;
        let folder = parent(r, &self.path)?;
        if identity(root)? != self.root
            || identity(&folder)? != self.parent
            || revision(&inspect(root, &self.path)?) != self.revision
        {
            return Err(CHANGED.into());
        }
        root.verify().map_err(|_| CHANGED)?;
        folder.verify().map_err(|_| CHANGED)?;
        Ok(folder)
    }
    fn stage(&self, r: &Request, folder: &OpenWorkspace) -> Result<Stage> {
        if self.offset != self.size || digest(&self.bytes) != self.sha256 {
            return Err(INVALID.into());
        }
        r.check()?;
        let mut stage = Stage::create(r, folder, self.revision.is_some())?;
        #[cfg(unix)]
        let tmp = &mut stage.file;
        #[cfg(windows)]
        let tmp = stage.file.as_file_mut();
        tmp.write_all(&self.bytes).map_err(|_| FAILED)?;
        tmp.sync_all().map_err(|_| FAILED)?;
        tmp.rewind().map_err(|_| FAILED)?;
        let mut hash = Sha256::new();
        if std::io::copy(&mut Read::by_ref(tmp).take(self.size + 1), &mut hash)
            .map_err(|_| FAILED)?
            != self.size
            || format!("{:x}", hash.finalize()) != self.sha256
        {
            return Err(INVALID.into());
        }
        Ok(stage)
    }
}

impl RemoteIo {
    fn reserve_transfer(&self, r: &Request, size: u64) -> Result<Arc<TransferSlot>> {
        let mut state = lock(&self.state);
        r.check()?;
        let mut device_count = 0;
        let mut total = size;
        state.transfer_slots.retain(|weak| {
            let Some(slot) = weak.upgrade() else {
                return false;
            };
            device_count += usize::from(slot.device == r.device);
            total += slot.size;
            true
        });
        if state.transfer_slots.len() >= 8 || device_count >= 4 || total > 4 * LIMIT {
            return Err("File transfer quota reached".into());
        }
        let slot = Arc::new(TransferSlot {
            device: r.device.clone(),
            size,
        });
        state.transfer_slots.push(Arc::downgrade(&slot));
        Ok(slot)
    }

    fn start_transfer(
        &self,
        r: &Request,
        path: String,
        upload: Option<(u64, String, Option<String>)>,
    ) -> Result<Reply> {
        let relative = validate(&path)?;
        let root = open(&r.workspace)?;
        let folder = parent(r, relative)?;
        let current = inspect(&root, relative)?;
        let revision = revision(&current);
        let slot;
        let (kind, size, sha256, bytes) = if let Some((size, hash, expected)) = upload {
            if size > LIMIT
                || hash.len() != 64
                || !hash
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            {
                return Err(INVALID.into());
            }
            if version(&current) != expected {
                return Err(CHANGED.into());
            }
            slot = self.reserve_transfer(r, size)?;
            ("upload", size, hash, Vec::with_capacity(size as usize))
        } else {
            let mut entry = current.ok_or(MISSING)?;
            slot = self.reserve_transfer(r, entry.size)?;
            // A growing file must not grow the reserved buffer. Probe for
            // an extra byte separately and still verify the pinned revision.
            let mut bytes = vec![0; entry.size as usize];
            entry.file.read_exact(&mut bytes).map_err(|_| CHANGED)?;
            if entry.file.read(&mut [0u8; 1]).map_err(|_| CHANGED)? != 0 {
                return Err(CHANGED.into());
            }
            r.check()?;
            root.verify_entry(relative, false, &entry)
                .map_err(|_| CHANGED)?;
            ("download", entry.size, digest(&bytes), bytes)
        };
        let transfer = Transfer {
            path: relative.to_owned(),
            root: identity(&root)?,
            parent: identity(&folder)?,
            revision,
            bytes,
            size,
            offset: 0,
            sha256,
            last_offer: None,
            _slot: slot,
        };
        transfer.verify(r, &root)?;
        let mut state = lock(&self.state);
        let sha256 = transfer.sha256.clone();
        let transfer_id = state.insert(
            r,
            Resource::Transfer(Arc::new(Mutex::new(transfer))),
            path.clone(),
            kind,
            size,
        )?;
        Ok(Reply::Transfer {
            path,
            transfer_id,
            offset: 0,
            size,
            sha256,
        })
    }
    pub(super) fn file(&self, r: &Request, call: Call) -> Result<Reply> {
        self.file_with_clock(r, call, Instant::now)
    }

    pub(super) fn file_with_clock(
        &self,
        r: &Request,
        call: Call,
        now: impl Fn() -> Instant,
    ) -> Result<Reply> {
        let (id, upload) = match &call {
            Call::FileList { path, after, .. } => {
                return list(&open(&r.workspace)?, path, after.clone());
            }
            Call::FileInspect { path, .. } => {
                let root = open(&r.workspace)?;
                let path = validate(path)?;
                let _folder = parent(r, path)?;
                let current = inspect(&root, path)?;
                root.verify().map_err(|_| CHANGED)?;
                return Ok(Reply::File {
                    version: version(&current),
                    size: current.map_or(0, |e| e.size),
                });
            }
            Call::UploadStart {
                path,
                size,
                sha256,
                expected_version,
                ..
            } => {
                return self.start_transfer(
                    r,
                    path.clone(),
                    Some((*size, sha256.clone(), expected_version.clone())),
                );
            }
            Call::DownloadStart { path, .. } => return self.start_transfer(r, path.clone(), None),
            Call::UploadChunk { transfer_id, .. } | Call::UploadCommit { transfer_id, .. } => {
                (transfer_id, true)
            }
            Call::DownloadChunk { transfer_id, .. } => (transfer_id, false),
            Call::TransferStatus {
                transfer_id,
                upload,
                ..
            }
            | Call::TransferCancel {
                transfer_id,
                upload,
                ..
            } => (transfer_id, *upload),
            _ => return Err(MISSING.into()),
        };
        let id = id.clone();
        let requested = now();
        let (handle, same_connection) = {
            let mut state = lock(&self.state);
            let entry = state.get(r, &id)?;
            if entry.activity.kind != if upload { "upload" } else { "download" } {
                return Err(MISSING.into());
            }
            if matches!(call, Call::TransferCancel { .. }) {
                state.active.remove(&id);
                return Ok(Reply::Ok {});
            }
            let Resource::Transfer(handle) = &entry.resource else {
                return Err(MISSING.into());
            };
            (
                handle.clone(),
                entry.connection.as_deref() == Some(&r.connection),
            )
        };
        let mut t = lock(&handle);
        let root = open(&r.workspace)?;
        let folder = t.verify(r, &root)?;
        if !same_connection {
            t.last_offer = None;
        }
        let reply = match call {
            Call::UploadCommit { .. } => {
                let tmp = t.stage(r, &folder)?;
                // Serialize competing publications, but never hold the shared
                // activity/terminal lock across filesystem calls. Local editors
                // do not take this lock, so the platform still checks for races.
                let _publication = lock(&self.publication);
                let folder = t.verify(r, &root)?;
                tmp.publish(&folder, &r.workspace.join(&t.path), t.revision, || {
                    // Last cancellable point, just before the atomic operation.
                    // A later cancel must not report a successful rollback.
                    let mut state = lock(&self.state);
                    state.get(r, &id)?;
                    state.active.remove(&id);
                    Ok(())
                })?;
                return Ok(Reply::Ok {});
            }
            Call::UploadChunk { offset, data, .. } => {
                let bytes = decode(&data, MAX_UPLOAD_CHUNK)?;
                if offset != t.offset || offset + bytes.len() as u64 > t.size {
                    return Err(OFFSET.into());
                }
                t.bytes.extend_from_slice(&bytes);
                t.offset += bytes.len() as u64;
                t.status(id.clone())
            }
            Call::DownloadChunk { offset, .. } => {
                // Only bytes already offered can be requested again after a lost reply.
                if offset > t.offset {
                    return Err(OFFSET.into());
                }
                let next_offset = (offset + t.download_length(offset, requested)).min(t.size);
                let data = STANDARD.encode(&t.bytes[offset as usize..next_offset as usize]);
                t.offset = t.offset.max(next_offset);
                Reply::Chunk {
                    offset,
                    next_offset,
                    data,
                }
            }
            Call::TransferStatus { .. } => t.status(id.clone()),
            _ => return Err(MISSING.into()),
        };
        drop(folder);
        let mut state = lock(&self.state);
        let entry = state.get(r, &id)?;
        entry.attach(r);
        entry.activity.offset = t.offset;
        if let Reply::Chunk {
            offset,
            next_offset,
            ..
        } = &reply
        {
            t.last_offer = Some(DownloadOffer {
                at: now(),
                end: *next_offset,
                length: next_offset - offset,
            });
        }
        Ok(reply)
    }
}

#[test]
fn last_moment_cancellation_never_publishes_a_new_or_replaced_file() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().canonicalize().unwrap().join("project");
    std::fs::create_dir(&workspace).unwrap();
    let request = Request {
        reservation: Arc::new(()),
        device: "device".into(),
        connection: "connection".into(),
        session: "session".into(),
        workspace: workspace.clone(),
        cancelled: AtomicBool::new(false),
    };
    let folder = open(&workspace).unwrap();
    let name = Path::new("destination");
    let path = workspace.join(name);
    for replace in [false, true] {
        if replace {
            std::fs::write(&path, b"original").unwrap();
        }
        let revision = revision(&inspect(&folder, name).unwrap());
        let mut stage = Stage::create(&request, &folder, replace).unwrap();
        stage.file.write_all(b"upload").unwrap();
        let error = stage
            .publish(&folder, &path, revision, || Err(STALE.into()))
            .unwrap_err();
        assert_eq!(error, STALE);
        if replace {
            assert_eq!(std::fs::read(&path).unwrap(), b"original");
        } else {
            assert!(!path.exists());
        }
    }
}
