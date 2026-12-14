// Off Unix the Files browser answers that it is unavailable (pinned workspace
// access, docs/plans/windows-phase.md seam 8), so its read path goes unused.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use super::Engine;
use sphyrna_contracts::*;
use std::{
    collections::{HashMap, VecDeque, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[cfg(unix)]
mod directory;
#[cfg(unix)]
mod file;
#[cfg(unix)]
use sphyrna_checkpoint::workspace_tree::{EntryRevision, OpenWorkspace, WorkspaceEntryError};

const DEADLINE: Duration = Duration::from_secs(5);

pub(super) struct WorkspaceReads {
    permits: Arc<tokio::sync::Semaphore>,
    /// The folder identity each Session first read its workspace with, so a
    /// folder swapped under that Session is refused while a new Session at a
    /// rebuilt folder of the same path starts with the folder it finds.
    #[cfg(unix)]
    roots: Mutex<HashMap<(String, String), (u64, u64)>>,
    #[cfg(unix)]
    continuations: Mutex<VecDeque<Continuation>>,
}

impl Default for WorkspaceReads {
    fn default() -> Self {
        Self {
            permits: Arc::new(tokio::sync::Semaphore::new(4)),
            #[cfg(unix)]
            roots: Mutex::default(),
            #[cfg(unix)]
            continuations: Mutex::default(),
        }
    }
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

#[cfg(unix)]
#[derive(Clone, PartialEq, Eq)]
struct ReadIdentity {
    session: String,
    binding: String,
    path: String,
}

#[cfg(unix)]
struct Continuation {
    token: String,
    identity: ReadIdentity,
    revision: EntryRevision,
    expires: Instant,
    next: Next,
}

#[cfg(unix)]
#[derive(Clone)]
enum Next {
    Directory {
        revision: String,
        entries: Arc<Vec<WorkspaceDirectoryEntry>>,
        offset: usize,
    },
    File {
        offset: usize,
        line: Option<u32>,
        end_line: Option<u32>,
    },
}

#[cfg(unix)]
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
            cache.retain(|item| item.identity.session != session);
        }
    }

    fn continuation(
        &self,
        token: &str,
        identity: &ReadIdentity,
        revision: EntryRevision,
    ) -> Option<Next> {
        let mut cache = self.continuations.lock().ok()?;
        cache.retain(|item| item.expires > Instant::now());
        cache
            .iter()
            .find(|item| {
                item.token == token && item.identity == *identity && item.revision == revision
            })
            .map(|item| item.next.clone())
    }

    fn remember(&self, identity: &ReadIdentity, revision: EntryRevision, next: Next) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        let mut cache = self
            .continuations
            .lock()
            .expect("workspace continuation lock");
        cache.retain(|item| item.expires > Instant::now());
        if let Next::Directory { revision, .. } = &next {
            let mut snapshots = Vec::new();
            for previous in &*cache {
                if let Next::Directory { revision, .. } = &previous.next
                    && !snapshots.contains(&revision)
                {
                    snapshots.push(revision);
                }
            }
            if snapshots.len() >= 4 && !snapshots.contains(&revision) {
                let oldest = snapshots[0].clone();
                cache.retain(|item| {
                    !matches!(&item.next, Next::Directory { revision, .. } if *revision == oldest)
                });
            }
        }
        if cache.len() >= 128 {
            cache.pop_front();
        }
        cache.push_back(Continuation {
            token: token.clone(),
            identity: identity.clone(),
            revision,
            next,
            expires: Instant::now() + Duration::from_secs(60),
        });
        token
    }
}

impl Engine {
    /// A read that finishes after its Session was deleted leaves nothing behind.
    #[cfg(unix)]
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

    async fn workspace_read<T: Send + 'static>(
        &self,
        session: String,
        work: impl FnOnce(Engine, Instant) -> T + Send + 'static,
    ) -> Result<T, bool> {
        let stop = tokio::time::Instant::now() + DEADLINE;
        let permit =
            tokio::time::timeout_at(stop, self.0.workspace_reads.permits.clone().acquire_owned())
                .await
                .map_err(|_| true)?
                .map_err(|_| false)?;
        let engine = self.clone();
        // The worker owns the permit even if the caller's deadline expires
        // inside an OS read or codec. A timeout never raises concurrency.
        tokio::time::timeout_at(
            stop,
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let read = work(engine.clone(), stop.into_std());
                // Checked when the worker actually finishes, which can be after the caller
                // gave up waiting and after the Session was deleted.
                #[cfg(unix)]
                engine.fence_deleted(&session);
                #[cfg(not(unix))]
                let _ = session;
                read
            }),
        )
        .await
        .map_err(|_| true)?
        .map_err(|_| false)
    }

    pub async fn read_workspace_directory(
        &self,
        request: ListWorkspaceDirectoryRequest,
    ) -> WorkspaceDirectoryPage {
        use WorkspaceDirectoryOutcome as Outcome;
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
        #[cfg(unix)]
        if !binding.root.is_empty() {
            let identity = ReadIdentity {
                session: page.session_id.clone(),
                binding: binding.token(),
                path: page.path.clone(),
            };
            let result = self
                .workspace_read(page.session_id.clone(), move |engine, deadline| {
                    directory::read(
                        &engine.0.workspace_reads,
                        &root,
                        &identity,
                        request.cursor.as_deref(),
                        deadline,
                    )
                })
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
                    Err(true) => page.outcome = Outcome::TimedOut,
                    Err(false) => page.outcome = Outcome::IoError,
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
        #[cfg(unix)]
        if !binding.root.is_empty() {
            let identity = ReadIdentity {
                session: result.session_id.clone(),
                binding: binding.token(),
                path: result.path.clone(),
            };
            let read = self
                .workspace_read(result.session_id.clone(), move |engine, deadline| {
                    file::read(
                        &engine.0.workspace_reads,
                        &root,
                        &identity,
                        &request,
                        deadline,
                    )
                })
                .await;
            if self.workspace_read_binding(&result.session_id).as_ref() == Some(&binding) {
                match read {
                    Ok(Ok((revision, size, content))) => {
                        result.revision = Some(revision);
                        result.size_bytes = Some(size);
                        result.content = content;
                    }
                    Ok(Err(content)) => result.content = content,
                    Err(true) => result.content = Content::TimedOut,
                    Err(false) => result.content = Content::IoError,
                }
            }
        }
        result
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

#[cfg(unix)]
fn revision_token(revision: EntryRevision) -> String {
    let mut hash = DefaultHasher::new();
    revision.hash(&mut hash);
    format!("{:016x}", hash.finish())
}
