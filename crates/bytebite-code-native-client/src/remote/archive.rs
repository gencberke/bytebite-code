//! One explicitly opened computer's archive. The caller owns the lifetime of
//! the request, including cancellation on close, sign-out or a changed grant.
use super::{Peer, Remote, reader::OVERVIEW_WIDTH as WIDTH};
use bytebite_code_contracts::{
    ArchiveReason, ArchivedSession, RemoteAgentReply as Reply, SessionArchive,
};
use std::collections::{HashMap, HashSet};

const FAILED: &str = "Archived sessions could not be read.";
const CHANGED: &str = "The archive changed. Retry to read it from the beginning.";

/// An unselected, active Session can be archived from its Activity row.
/// A title change invalidates the action just like a changed owner.
#[derive(Clone, PartialEq, Eq)]
pub struct ArchiveCandidate {
    pub peer: Peer,
    pub epoch: String,
    pub session: String,
    pub title: String,
}

impl ArchiveCandidate {
    /// Acceptance alone does not prove the current archive occurrence. An
    /// intervening Restore, access loss or missing control offers no Undo.
    pub async fn confirmed(&self, remote: &Remote) -> Option<(Archived, u32)> {
        if !self.peer.manage() || !remote.readable(&self.peer) {
            return None;
        }
        let view = remote
            .control(&self.peer, &self.session, &self.epoch)
            .await
            .ok()?;
        let stamp = view.control.summary.archive?;
        (stamp.reason == ArchiveReason::Manual && view.control.summary.title == self.title).then(
            || {
                (
                    Archived {
                        peer: self.peer.clone(),
                        epoch: self.epoch.clone(),
                        session: self.session.clone(),
                        timestamp: stamp.archived_at_ms.to_bits(),
                        reason: stamp.reason,
                    },
                    view.control.sequence,
                )
            },
        )
    }
}

/// A click refers to one occurrence of an archived Session. The active
/// Session revision alone cannot distinguish a restore and rearchive.
#[derive(Clone, PartialEq, Eq)]
pub struct Archived {
    pub peer: Peer,
    pub epoch: String,
    pub session: String,
    timestamp: u64,
    reason: ArchiveReason,
}

impl Archived {
    pub fn new(peer: &Peer, epoch: &str, row: &ArchivedSession) -> Self {
        Self {
            peer: peer.clone(),
            epoch: epoch.to_owned(),
            session: row.session_id.clone(),
            timestamp: row.archived_at_ms.to_bits(),
            reason: row.reason,
        }
    }

    /// For invalidation and duplicate suppression only. Dispatch still
    /// requires a readable, fully negotiated Peer.
    pub fn belongs_to(&self, peer: &Peer) -> bool {
        self.peer.same_grant(peer)
    }

    pub fn matches(&self, stamp: SessionArchive) -> bool {
        self.timestamp == stamp.archived_at_ms.to_bits() && self.reason == stamp.reason
    }
}

// Overview pages advance Projects and Sessions together, even when one list
// has ended. Keep the host's order and only the fields used by archive rows.
pub struct ArchivePage {
    peer: Peer,
    offset: u32,
    epoch: String,
    sequence: u32,
    next: Option<u32>,
    projects: HashMap<String, String>,
    ids: HashSet<String>,
    rows: Vec<ArchivedSession>,
    unnamed: HashMap<String, Vec<usize>>,
}

impl ArchivePage {
    pub(super) fn decode(peer: &Peer, offset: u32, reply: Reply) -> Result<Self, String> {
        let Reply::Overview {
            epoch,
            sequence,
            next_offset,
            projects,
            sessions,
        } = reply
        else {
            return Err(FAILED.into());
        };
        let count = projects.len().max(sessions.len());
        if epoch.is_empty()
            || count > WIDTH as usize
            || (offset != 0 && count == 0)
            || next_offset
                .is_some_and(|n| count != WIDTH as usize || offset.checked_add(WIDTH) != Some(n))
        {
            return Err(FAILED.into());
        }
        let mut names = HashMap::with_capacity(projects.len());
        for project in projects {
            if project.id.is_empty() || names.insert(project.id, project.name).is_some() {
                return Err(FAILED.into());
            }
        }
        let mut rows = Vec::with_capacity(sessions.len());
        let mut ids = HashSet::with_capacity(sessions.len());
        let mut unnamed = HashMap::<String, Vec<usize>>::new();
        for session in sessions {
            let archive = session.archive.ok_or(FAILED)?;
            if session.id.is_empty()
                || session.side_chat_parent_id.is_some()
                || !ids.insert(session.id.clone())
            {
                return Err(FAILED.into());
            }
            let project_name = session
                .project_id
                .as_ref()
                .and_then(|id| names.get(id))
                .cloned();
            if let Some(id) = &session.project_id
                && project_name.is_none()
            {
                unnamed.entry(id.clone()).or_default().push(rows.len());
            }
            rows.push(ArchivedSession {
                session_id: session.id,
                provider_conversation_reference: None,
                title: session.title,
                project_name,
                project_id: session.project_id,
                workspace: session.workspace,
                archived_at_ms: archive.archived_at_ms,
                reason: archive.reason,
            });
        }
        Ok(Self {
            peer: peer.clone(),
            offset,
            epoch,
            sequence,
            next: next_offset,
            projects: names,
            ids,
            rows,
            unnamed,
        })
    }

    fn resolve_projects(&mut self, projects: &HashMap<String, String>) {
        if self.unnamed.is_empty() {
            return;
        }
        for (id, name) in projects {
            if let Some(indices) = self.unnamed.remove(id) {
                for i in indices {
                    self.rows[i].project_name = Some(name.clone());
                }
            }
        }
    }

    fn append(&mut self, mut page: Self) -> bool {
        let offset = page.offset as usize;
        if self.next != Some(page.offset)
            || self.sequence != page.sequence
            || (!page.projects.is_empty() && self.projects.len() != offset)
            || (!page.rows.is_empty() && self.rows.len() != offset)
            || page
                .projects
                .keys()
                .any(|id| self.projects.contains_key(id))
            || !self.ids.is_disjoint(&page.ids)
        {
            return false;
        }
        // A Session's Project can occur on either side of the page boundary.
        self.resolve_projects(&page.projects);
        for (id, indices) in page.unnamed {
            if let Some(name) = self.projects.get(&id) {
                for i in indices {
                    page.rows[i].project_name = Some(name.clone());
                }
            } else {
                self.unnamed
                    .entry(id)
                    .or_default()
                    .extend(indices.into_iter().map(|i| offset + i));
            }
        }
        self.next = page.next;
        self.projects.extend(page.projects);
        self.ids.extend(page.ids);
        self.rows.extend(page.rows);
        true
    }
}

/// No I/O on construction. A request starts only when the owner asks for
/// an offset. Publish only completions from the currently owned task.
#[derive(Default)]
pub struct Archive {
    loaded: Option<ArchivePage>,
    pending: Option<u32>,
    // Evaluate changes against the page that actually arrives, including
    // rows not yet visible at the time of the notification.
    changes: Vec<(u32, Option<Vec<String>>)>,
    gap: bool,
    failure: Option<(u32, &'static str)>,
}

impl Archive {
    pub fn rows(&self) -> &[ArchivedSession] {
        self.loaded
            .as_ref()
            .map(|p| p.rows.as_slice())
            .unwrap_or_default()
    }

    pub fn find(&self, target: &Archived) -> Option<&ArchivedSession> {
        let page = self.loaded.as_ref()?;
        if !page.peer.same_grant(&target.peer) || page.epoch != target.epoch {
            return None;
        }
        page.rows.iter().find(|row| {
            row.session_id == target.session
                && row.archived_at_ms.to_bits() == target.timestamp
                && row.reason == target.reason
        })
    }

    /// A missing row in an older or partial page cannot invalidate an
    /// accepted archive. A replacement occurrence in the prefix can.
    pub fn supersedes(&self, target: &Archived, observed: u32) -> bool {
        self.loaded.as_ref().is_some_and(|page| {
            page.peer.same_grant(&target.peer)
                && (page.epoch != target.epoch
                    || (page.sequence >= observed
                        && (page.next.is_none() || page.ids.contains(&target.session))
                        && self.find(target).is_none()))
        })
    }

    /// A narrow change to still-active Sessions cannot shift a settled
    /// prefix unless it restores one of its members. The caller checks the
    /// store epoch first. Unknown or missing rows require a fresh page.
    pub fn needs_refresh(&self, sequence: u32, active: Option<&[String]>) -> bool {
        let Some(page) = &self.loaded else {
            return true;
        };
        sequence > page.sequence
            && active.is_none_or(|ids| ids.iter().any(|id| page.ids.contains(id)))
    }

    /// True means start a refresh now. An outstanding read keeps its
    /// ownership and can satisfy several changes in one response.
    pub fn changed(&mut self, sequence: u32, active: Option<Vec<String>>) -> bool {
        if !self.loading() {
            return self.needs_refresh(sequence, active.as_deref());
        }
        if !self.gap && self.sequence().is_none_or(|s| s < sequence) {
            // One notification holds at most WIDTH IDs. Bound the queue
            // even if this read outlives a full page of notifications.
            if self.changes.len() < WIDTH as usize {
                self.changes
                    .push((sequence, active.filter(|ids| ids.len() <= WIDTH as usize)));
            } else {
                self.gap = true;
            }
        }
        false
    }

    pub fn gap(&mut self) -> bool {
        self.gap = self.loading();
        !self.gap
    }

    fn take_changes(&mut self) -> bool {
        let changes = std::mem::take(&mut self.changes);
        std::mem::take(&mut self.gap)
            || changes
                .iter()
                .any(|(s, ids)| self.needs_refresh(*s, ids.as_deref()))
    }

    pub fn epoch(&self) -> Option<&str> {
        self.loaded.as_ref().map(|p| p.epoch.as_str())
    }

    pub fn sequence(&self) -> Option<u32> {
        self.loaded.as_ref().map(|p| p.sequence)
    }

    pub fn ready(&self) -> bool {
        self.loaded.is_some()
    }

    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Keep old rows visible while replacing them. Only a continuation
    /// can leave the loaded prefix safe to act on.
    pub fn actionable(&self) -> bool {
        self.ready() && self.pending != Some(0) && !matches!(self.failure, Some((0, _)))
    }

    pub fn has_more(&self) -> bool {
        self.loaded.as_ref().is_some_and(|p| p.next.is_some())
    }

    pub fn error(&self) -> Option<&str> {
        self.failure.map(|(_, message)| message)
    }

    /// The previous prefix remains readable until the replacement arrives.
    pub fn refresh(&mut self) -> u32 {
        self.changes.clear();
        self.gap = false;
        self.pending = Some(0);
        self.failure = None;
        0
    }

    pub fn more(&mut self) -> Option<u32> {
        if self.loading() || self.failure.is_some() {
            return None;
        }
        self.pending = self.loaded.as_ref()?.next;
        self.pending
    }

    pub fn retry(&mut self) -> Option<u32> {
        let (offset, _) = self.failure.take()?;
        self.pending = Some(offset);
        self.pending
    }

    /// Only preserve the current cursor if its prefix remains valid.
    /// Cancelling Show more alone does not invalidate earlier pages.
    pub fn cancel(&mut self) -> bool {
        let refreshing = self.pending.take() == Some(0);
        let changed = self.take_changes();
        !refreshing && !changed && self.ready() && self.failure.is_none()
    }

    /// An expected epoch comes from a live host snapshot when available.
    /// No old grant or epoch can contribute rows to the replacement.
    /// Return true when changes during this request need one follow-up.
    pub fn finish(
        &mut self,
        peer: &Peer,
        epoch: Option<&str>,
        result: Result<ArchivePage, String>,
    ) -> bool {
        self.accept(peer, epoch, result);
        if !self.take_changes() {
            return false;
        }
        if let Some((offset, _)) = &mut self.failure {
            // Leave a fault visible for Retry, starting at a fresh prefix.
            *offset = 0;
            return false;
        }
        true
    }

    fn accept(&mut self, peer: &Peer, epoch: Option<&str>, result: Result<ArchivePage, String>) {
        let Some(offset) = self.pending.take() else {
            return;
        };
        if self
            .loaded
            .as_ref()
            .is_some_and(|old| !old.peer.same_grant(peer) || epoch.is_some_and(|e| e != old.epoch))
        {
            self.loaded = None;
        }
        let Ok(page) = result else {
            self.failure = Some((if self.ready() { offset } else { 0 }, FAILED));
            return;
        };
        if page.peer != *peer || offset != page.offset {
            self.failure = Some((0, CHANGED));
            return;
        }
        if self.epoch().is_some_and(|old| old != page.epoch) {
            self.loaded = None;
        }
        if epoch.is_some_and(|e| e != page.epoch) {
            self.failure = Some((0, CHANGED));
            return;
        }
        if offset == 0 {
            if self.sequence().is_some_and(|old| old > page.sequence) {
                self.failure = Some((0, CHANGED));
            } else {
                self.loaded = Some(page);
            }
        } else if !self.loaded.as_mut().is_some_and(|old| old.append(page)) {
            self.failure = Some((0, CHANGED));
        }
    }
}
