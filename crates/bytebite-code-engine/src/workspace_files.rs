use super::Engine;
use bytebite_code_contracts::*;
use std::{
    collections::{HashMap, VecDeque, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

mod directory;
mod file;
mod mentions;
use bytebite_code_checkpoint::workspace_tree::{
    EntryRevision, OpenWorkspace, WorkspaceEntryError, WorkspaceIdentity,
};

const DEADLINE: Duration = Duration::from_secs(5);
const CONTINUATION_TTL: Duration = Duration::from_secs(60);

/// Why a Files read returned no result of its own.
enum ReadFailure {
    TimedOut,
    Failed,
    /// The workspace refused new reads, as while it is being changed.
    Unavailable,
}

pub(super) struct WorkspaceReads {
    permits: Arc<tokio::sync::Semaphore>,
    /// The folder identity each Session first read its workspace with, so a
    /// folder swapped under that Session is refused while a new Session at a
    /// rebuilt folder of the same path starts with the folder it finds.
    roots: Mutex<HashMap<(String, String), WorkspaceIdentity>>,
    continuations: Arc<Mutex<ContinuationStore>>,
}

impl Default for WorkspaceReads {
    fn default() -> Self {
        Self {
            permits: Arc::new(tokio::sync::Semaphore::new(4)),
            roots: Mutex::default(),
            continuations: Arc::default(),
        }
    }
}

impl Drop for WorkspaceReads {
    fn drop(&mut self) {
        let mut cache = self
            .continuations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(timer) = cache.timer.take() {
            timer.abort();
        }
    }
}

#[derive(Default)]
struct ContinuationStore {
    entries: VecDeque<Continuation>,
    /// One coalesced cleanup timer, woken at the earliest expiry, while entries remain.
    timer: Option<tokio::task::JoinHandle<()>>,
}

#[derive(Clone, PartialEq, Eq)]
struct Binding {
    epoch: String,
    root: String,
}

impl Binding {
    fn token(&self) -> String {
        let mut hash = DefaultHasher::new();
        self.root.hash(&mut hash);
        format!("{}:{:016x}", self.epoch, hash.finish())
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ReadIdentity {
    session: String,
    binding: String,
    path: String,
}

struct Continuation {
    token: String,
    identity: ReadIdentity,
    revision: EntryRevision,
    expires: tokio::time::Instant,
    next: Next,
}

#[derive(Clone)]
enum Next {
    Directory {
        revision: String,
        entries: Arc<Vec<WorkspaceDirectoryEntry>>,
        offset: usize,
    },
    File {
        pieces: VecDeque<file::Piece>,
        line: Option<u32>,
        end_line: Option<u32>,
    },
}

impl WorkspaceReads {
    fn open(&self, session: &str, path: &Path) -> Result<OpenWorkspace, WorkspaceEntryError> {
        let root = OpenWorkspace::open(path)?;
        let identity = root.identity()?;
        let mut roots = self.roots.lock().map_err(|_| WorkspaceEntryError::Io)?;
        let original = roots
            .entry((session.to_owned(), path.to_string_lossy().into_owned()))
            .or_insert(identity);
        if *original != identity {
            return Err(WorkspaceEntryError::Unavailable);
        }
        Ok(root)
    }

    /// Drops what a deleted Session's reads remembered, so the map does not
    /// grow with every Session that ever opened Files.
    pub(super) fn forget(&self, session: &str) {
        if let Ok(mut roots) = self.roots.lock() {
            roots.retain(|(owner, _), _| owner != session);
        }
        if let Ok(mut cache) = self.continuations.lock() {
            cache
                .entries
                .retain(|item| item.identity.session != session);
            if cache.entries.is_empty()
                && let Some(timer) = cache.timer.take()
            {
                timer.abort();
            }
        }
    }

    fn continuation(
        &self,
        token: &str,
        identity: &ReadIdentity,
        revision: EntryRevision,
    ) -> Option<Next> {
        let mut cache = self.continuations.lock().ok()?;
        let now = tokio::time::Instant::now();
        cache.entries.retain(|item| item.expires > now);
        if cache.entries.is_empty()
            && let Some(timer) = cache.timer.take()
        {
            timer.abort();
        }
        cache
            .entries
            .iter()
            .find(|item| {
                item.token == token && item.identity == *identity && item.revision == revision
            })
            .map(|item| item.next.clone())
    }

    fn remember(&self, identity: &ReadIdentity, revision: EntryRevision, next: Next) -> String {
        self.remember_for(identity, revision, next, CONTINUATION_TTL)
    }

    fn remember_for(
        &self,
        identity: &ReadIdentity,
        revision: EntryRevision,
        next: Next,
        ttl: Duration,
    ) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        let mut cache = self
            .continuations
            .lock()
            .expect("workspace continuation lock");
        let now = tokio::time::Instant::now();
        cache.entries.retain(|item| item.expires > now);
        if let Next::Directory { revision, .. } = &next {
            let mut snapshots = Vec::new();
            for previous in &cache.entries {
                if let Next::Directory { revision, .. } = &previous.next
                    && !snapshots.contains(&revision)
                {
                    snapshots.push(revision);
                }
            }
            if snapshots.len() >= 4 && !snapshots.contains(&revision) {
                let oldest = snapshots[0].clone();
                cache.entries.retain(|item| {
                    !matches!(&item.next, Next::Directory { revision, .. } if *revision == oldest)
                });
            }
        }
        if cache.entries.len() >= 128 {
            cache.entries.pop_front();
        }
        cache.entries.push_back(Continuation {
            token: token.clone(),
            identity: identity.clone(),
            revision,
            next,
            expires: now + ttl,
        });
        let store = &self.continuations;
        arm_cleanup(&mut cache, store);
        token
    }
}

/// Arm the single coalesced cleanup timer for the earliest continuation expiry.
fn arm_cleanup(cache: &mut ContinuationStore, store: &Arc<Mutex<ContinuationStore>>) {
    if cache.timer.is_some() {
        return;
    }
    let Some(_) = cache.entries.iter().map(|item| item.expires).min() else {
        return;
    };
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let weak: Weak<Mutex<ContinuationStore>> = Arc::downgrade(store);
    cache.timer = Some(runtime.spawn(async move {
        loop {
            let Some(store) = weak.upgrade() else {
                return;
            };
            let next = {
                let mut cache = match store.lock() {
                    Ok(cache) => cache,
                    Err(poisoned) => poisoned.into_inner(),
                };
                let now = tokio::time::Instant::now();
                cache.entries.retain(|item| item.expires > now);
                let Some(next) = cache.entries.iter().map(|item| item.expires).min() else {
                    cache.timer = None;
                    return;
                };
                next
            };
            tokio::time::sleep_until(next).await;
        }
    }));
}

impl Engine {
    /// A read that finishes after its Session was deleted leaves nothing behind.
    fn fence_deleted(&self, session: &str) {
        if self.workspace_read_binding(session).is_none() {
            self.0.workspace_reads.forget(session);
        }
    }

    fn workspace_read_binding(&self, session: &str) -> Option<Binding> {
        let state = self.0.lock_state().ok()?;
        Some(Binding {
            epoch: state.epoch.clone(),
            root: state.sessions.get(session)?.summary.workspace.clone(),
        })
    }

    /// `stop` is fixed when the request is admitted, so time spent waiting
    /// for a permit or a worker thread counts against the limit.
    async fn workspace_read<T: Send + 'static>(
        &self,
        session: String,
        root: String,
        stop: tokio::time::Instant,
        work: impl FnOnce(Engine, Instant) -> T + Send + 'static,
    ) -> Result<T, ReadFailure> {
        let permit =
            tokio::time::timeout_at(stop, self.0.workspace_reads.permits.clone().acquire_owned())
                .await
                .map_err(|_| ReadFailure::TimedOut)?
                .map_err(|_| ReadFailure::Failed)?;
        let engine = self.clone();
        // The worker owns the permit and the workspace read guard even if the
        // caller's deadline expires inside an OS read or codec. A timeout
        // never raises concurrency or lets a workspace change under a read.
        tokio::time::timeout_at(
            stop,
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let deadline = stop.into_std();
                if Instant::now() >= deadline {
                    return Err(ReadFailure::TimedOut);
                }
                let _read = engine
                    .begin_workspace_read(&root)
                    .map_err(|_| ReadFailure::Unavailable)?;
                let read = work(engine.clone(), deadline);
                // Checked when the worker actually finishes, which can be after the caller
                // gave up waiting and after the Session was deleted.
                engine.fence_deleted(&session);
                Ok(read)
            }),
        )
        .await
        .map_err(|_| ReadFailure::TimedOut)?
        .map_err(|_| ReadFailure::Failed)?
    }

    pub async fn read_workspace_directory(
        &self,
        request: ListWorkspaceDirectoryRequest,
    ) -> WorkspaceDirectoryPage {
        use WorkspaceDirectoryOutcome as Outcome;
        let stop = tokio::time::Instant::now() + DEADLINE;
        let mut page = WorkspaceDirectoryPage {
            session_id: request.session_id.clone(),
            workspace_binding: None,
            path: request.path.clone(),
            revision: None,
            entries: Vec::new(),
            next_cursor: None,
            total_known: None,
            outcome: Outcome::SessionUnavailable,
        };
        let Some(binding) = self.workspace_read_binding(&request.session_id) else {
            return page;
        };
        let root = PathBuf::from(&binding.root);
        page.workspace_binding = Some(binding.token());
        let Ok(path) = normalize(&request.path, &root, false) else {
            page.outcome = Outcome::OutsideWorkspace;
            return page;
        };
        page.path = path;
        if !binding.root.is_empty() {
            let identity = ReadIdentity {
                session: page.session_id.clone(),
                binding: binding.token(),
                path: page.path.clone(),
            };
            let read_root = binding.root.clone();
            let result = self
                .workspace_read(
                    page.session_id.clone(),
                    read_root,
                    stop,
                    move |engine, deadline| {
                        directory::read(
                            &engine.0.workspace_reads,
                            &root,
                            &identity,
                            request.cursor.as_deref(),
                            deadline,
                        )
                    },
                )
                .await;
            if self.workspace_read_binding(&page.session_id).as_ref() == Some(&binding) {
                match result {
                    Ok(Ok((revision, entries, next_cursor, total))) => {
                        page.revision = Some(revision);
                        page.entries = entries;
                        page.next_cursor = next_cursor;
                        page.total_known = Some(total);
                        page.outcome = Outcome::Ready;
                    }
                    Ok(Err(outcome)) => page.outcome = outcome,
                    Err(ReadFailure::TimedOut) => page.outcome = Outcome::TimedOut,
                    Err(ReadFailure::Failed) => page.outcome = Outcome::IoError,
                    Err(ReadFailure::Unavailable) => page.outcome = Outcome::WorkspaceUnavailable,
                }
                return page;
            }
        }
        page.outcome = Outcome::WorkspaceUnavailable;
        page
    }

    pub async fn read_workspace_file(
        &self,
        request: ReadWorkspaceFileRequest,
    ) -> WorkspaceFileRead {
        use WorkspaceFileContent as Content;
        let stop = tokio::time::Instant::now() + DEADLINE;
        let mut result = WorkspaceFileRead {
            session_id: request.session_id.clone(),
            workspace_binding: None,
            path: request.path.clone(),
            revision: None,
            size_bytes: None,
            content: Content::WorkspaceUnavailable,
        };
        let Some(binding) = self.workspace_read_binding(&request.session_id) else {
            return result;
        };
        let root = PathBuf::from(&binding.root);
        result.workspace_binding = Some(binding.token());
        match normalize(&request.path, &root, true) {
            Ok(path) => result.path = path,
            Err(content) => {
                result.content = content;
                return result;
            }
        }
        if request.line == Some(0)
            || request
                .end_line
                .is_some_and(|end| request.line.is_none_or(|start| end < start))
        {
            result.content = Content::InvalidPosition;
            return result;
        }
        if !binding.root.is_empty() {
            let identity = ReadIdentity {
                session: result.session_id.clone(),
                binding: binding.token(),
                path: result.path.clone(),
            };
            let read_root = binding.root.clone();
            let read = self
                .workspace_read(
                    result.session_id.clone(),
                    read_root,
                    stop,
                    move |engine, deadline| {
                        file::read(
                            &engine.0.workspace_reads,
                            &root,
                            &identity,
                            &request,
                            deadline,
                        )
                    },
                )
                .await;
            if self.workspace_read_binding(&result.session_id).as_ref() == Some(&binding) {
                match read {
                    Ok(Ok((revision, size, content))) => {
                        result.revision = Some(revision);
                        result.size_bytes = Some(size);
                        result.content = content;
                    }
                    Ok(Err(content)) => result.content = content,
                    Err(ReadFailure::TimedOut) => result.content = Content::TimedOut,
                    Err(ReadFailure::Failed) => result.content = Content::IoError,
                    Err(ReadFailure::Unavailable) => {
                        result.content = Content::WorkspaceUnavailable;
                    }
                }
            }
        }
        result
    }

    /// Read a confined workspace text file in one pass within the complete-text
    /// size and line limits (used by isolated HTML page previews).
    pub async fn read_workspace_file_complete(
        &self,
        session_id: String,
        path: String,
    ) -> Result<String, WorkspaceFileContent> {
        self.confined_file_read(session_id, path, file::read_complete)
            .await
    }

    /// Read at most `limit` bytes of a confined workspace file from `start`,
    /// with the file's whole size. Empty when `start` is at or past its end.
    pub async fn read_workspace_file_range(
        &self,
        session_id: String,
        path: String,
        start: u64,
        limit: usize,
        revision: Option<String>,
    ) -> Result<(Vec<u8>, u64), WorkspaceFileContent> {
        self.confined_file_read(session_id, path, move |reads, root, identity, deadline| {
            file::read_range(
                reads,
                root,
                identity,
                start,
                limit.min(1024 * 1024),
                revision.as_deref(),
                deadline,
            )
        })
        .await
    }

    async fn confined_file_read<T: Send + 'static>(
        &self,
        session_id: String,
        path: String,
        work: impl FnOnce(
            &WorkspaceReads,
            &Path,
            &ReadIdentity,
            Instant,
        ) -> Result<T, WorkspaceFileContent>
        + Send
        + 'static,
    ) -> Result<T, WorkspaceFileContent> {
        use WorkspaceFileContent as Content;
        let stop = tokio::time::Instant::now() + DEADLINE;
        let Some(binding) = self.workspace_read_binding(&session_id) else {
            return Err(Content::WorkspaceUnavailable);
        };
        if binding.root.is_empty() {
            return Err(Content::WorkspaceUnavailable);
        }
        let root = PathBuf::from(&binding.root);
        let normalized = normalize(&path, &root, true)?;
        let identity = ReadIdentity {
            session: session_id.clone(),
            binding: binding.token(),
            path: normalized,
        };
        let read_root = binding.root.clone();
        let read = self
            .workspace_read(
                session_id.clone(),
                read_root,
                stop,
                move |engine, deadline| work(&engine.0.workspace_reads, &root, &identity, deadline),
            )
            .await;
        if self.workspace_read_binding(&session_id).as_ref() != Some(&binding) {
            return Err(Content::WorkspaceUnavailable);
        }
        match read {
            Ok(read) => read,
            Err(ReadFailure::TimedOut) => Err(Content::TimedOut),
            Err(ReadFailure::Failed) => Err(Content::IoError),
            Err(ReadFailure::Unavailable) => Err(Content::WorkspaceUnavailable),
        }
    }
}

fn normalize(input: &str, root: &Path, absolute: bool) -> Result<String, WorkspaceFileContent> {
    use WorkspaceFileContent as Content;
    if input.contains('\0')
        || input.starts_with("//")
        || input.starts_with("\\\\")
        || input.split_once("://").is_some_and(|(scheme, _)| {
            !scheme.is_empty()
                && scheme.as_bytes()[0].is_ascii_alphabetic()
                && scheme
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(&byte))
        })
    {
        return Err(Content::OutsideWorkspace);
    }
    let path = Path::new(input);
    let path = if path.is_absolute() {
        if !absolute || !root.is_absolute() {
            return Err(Content::OutsideWorkspace);
        }
        path.strip_prefix(root)
            .map_err(|_| Content::OutsideWorkspace)?
    } else {
        path
    };
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => {
                let name = name.to_str().ok_or(Content::OutsideWorkspace)?;
                if name.eq_ignore_ascii_case(".git") {
                    return Err(Content::RestrictedPath);
                }
                parts.push(name);
            }
            Component::ParentDir if parts.pop().is_some() => {}
            _ => return Err(Content::OutsideWorkspace),
        }
    }
    Ok(parts.join("/"))
}

fn revision_token(identity: &ReadIdentity, revision: EntryRevision) -> String {
    let mut hash = DefaultHasher::new();
    identity.binding.hash(&mut hash);
    identity.path.hash(&mut hash);
    revision.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn directory_continuations_expire_when_the_files_panel_closes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let workspace = OpenWorkspace::open(&root).unwrap();
        let entry = workspace.entry(Path::new(""), true).unwrap();
        let reads = WorkspaceReads::default();
        let identity = ReadIdentity {
            session: "session".into(),
            binding: "workspace".into(),
            path: String::new(),
        };
        let token = reads.remember_for(
            &identity,
            entry.revision,
            Next::Directory {
                revision: "listing".into(),
                entries: Arc::new(Vec::new()),
                offset: 0,
            },
            Duration::from_secs(60),
        );
        assert!(
            reads
                .continuation(&token, &identity, entry.revision)
                .is_some()
        );
        assert!(reads.continuations.lock().unwrap().timer.is_some());
        tokio::time::advance(Duration::from_secs(61)).await;
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        let cache = reads.continuations.lock().unwrap();
        assert!(
            cache.entries.is_empty(),
            "the idle continuation listing was not released"
        );
        assert!(
            cache.timer.is_none(),
            "the cleanup timer should stop once empty"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn dropping_workspace_reads_aborts_the_cleanup_timer() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let workspace = OpenWorkspace::open(&root).unwrap();
        let entry = workspace.entry(Path::new(""), true).unwrap();
        let reads = WorkspaceReads::default();
        let identity = ReadIdentity {
            session: "session".into(),
            binding: "workspace".into(),
            path: String::new(),
        };
        reads.remember_for(
            &identity,
            entry.revision,
            Next::Directory {
                revision: "listing".into(),
                entries: Arc::new(Vec::new()),
                offset: 0,
            },
            Duration::from_secs(60),
        );
        let weak = Arc::downgrade(&reads.continuations);
        drop(reads);
        assert_eq!(weak.strong_count(), 0);
    }
}
