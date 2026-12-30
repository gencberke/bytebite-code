//! A visible Activity list shares one lease across the connected computers.
//! Each computer has one cancellable reader and no composer or history view.
use super::*;
use crate::activity::state::ReadTimes;
use bytebite_code_contracts::{RemoteDeviceKind, RemoteRole, SessionSummary};
use std::collections::{HashMap, HashSet};

/// Transient presentation state only. Never seed an overview or a grant
/// from another view. The receiving reader must confirm the same revision
/// or a later one on the exact same route before consuming these marks.
pub struct ReadTransfer {
    pub peer: Peer,
    epoch: String,
    sequence: u32,
    reads: ReadTimes,
}

impl ReadTransfer {
    pub fn retain_live(&mut self, now: i64) -> bool {
        self.reads.retain_live(now)
    }

    fn take(peer: &Peer, snapshot: &Snapshot, reads: &mut ReadTimes) -> Option<Self> {
        let reads = reads.take_live(chrono::Utc::now().timestamp_millis())?;
        Some(Self {
            peer: peer.clone(),
            epoch: snapshot.epoch.clone(),
            sequence: snapshot.sequence,
            reads,
        })
    }

    /// A reconnect needs its revision floor even when no mark is still live.
    pub(super) fn reconnect(peer: &Peer, snapshot: &Snapshot, reads: &mut ReadTimes) -> Self {
        Self {
            peer: peer.clone(),
            epoch: snapshot.epoch.clone(),
            sequence: snapshot.sequence,
            reads: reads
                .take_live(chrono::Utc::now().timestamp_millis())
                .unwrap_or_default(),
        }
    }

    pub(super) fn floor(&self, peer: &Peer) -> Option<(String, u32)> {
        (&self.peer == peer).then(|| (self.epoch.clone(), self.sequence))
    }

    pub(super) fn restore(mut self, peer: &Peer, next: &Snapshot, now: i64) -> ReadTimes {
        if self.peer != *peer
            || self.epoch != next.epoch
            || next.sequence < self.sequence
            || !self.retain_live(now)
        {
            return ReadTimes::default();
        }
        self.reads.restore(next, now)
    }
}

pub struct ActivityComputer {
    pub peer: Peer,
    pub label: String,
    pub laptop: bool,
    pub snapshot: Snapshot,
    pub reads: crate::activity::state::ReadTimes,
}

/// A Project does not supply launch settings. The chosen Session must still
/// belong to that Project when its host-supplied template arrives.
#[derive(Clone, PartialEq, Eq)]
pub struct ProjectStart {
    pub epoch: String,
    pub project: String,
    pub session: String,
    provider: String,
    instance: String,
    workspace: String,
}

impl ProjectStart {
    fn matches(&self, row: &SessionSummary) -> bool {
        self.session == row.id
            && row.project_id.as_ref() == Some(&self.project)
            && row.archive.is_none()
            && row.side_chat_parent_id.is_none()
            && row.provider == self.provider
            && row.provider_instance == self.instance
            && row.workspace == self.workspace
    }

    pub fn listed(&self, snapshot: &Snapshot) -> bool {
        snapshot.epoch == self.epoch
            && snapshot.projects.iter().any(|p| p.id == self.project)
            && crate::activity::listed_sessions(snapshot)
                .into_iter()
                .any(|row| self.matches(row))
    }

    pub fn accepts(&self, view: &SessionView) -> bool {
        let control = &view.control;
        self.epoch == control.epoch
            && self.session == control.session_id
            && self.matches(&control.summary)
            && view
                .template
                .as_ref()
                .is_some_and(|t| t.provider == self.provider && t.folder == self.workspace)
    }
}

#[derive(Default)]
pub struct ProjectStarts(HashMap<Peer, HashMap<String, ProjectStart>>);

impl ProjectStarts {
    pub fn remember(&mut self, peer: &Peer, start: ProjectStart) {
        self.0
            .entry(peer.clone())
            .or_default()
            .insert(start.project.clone(), start);
    }

    pub fn reconcile(&mut self, directory: &crate::remote::Directory) {
        self.0.retain(|peer, _| directory.retains_read_grant(peer));
    }

    pub fn target(
        &self,
        owner: &ActivityComputer,
        project: &str,
    ) -> Result<ProjectStart, &'static str> {
        if let Some(previous) = self.0.get(&owner.peer).and_then(|group| group.get(project))
            && previous.epoch == owner.snapshot.epoch
        {
            // Preserve the full reviewed source. The same Session may now
            // have a different workspace or provider on the host.
            return (owner.peer.permits(Scope::Operate) && previous.listed(&owner.snapshot))
                .then(|| previous.clone())
                .ok_or("Choose a session and review its settings before starting.");
        }
        owner
            .project_template(project)
            .ok_or("Start a session in this project on the host first.")
    }
}

impl ActivityComputer {
    fn project_template(&self, project: &str) -> Option<ProjectStart> {
        if !self.peer.permits(Scope::Operate)
            || !self.snapshot.projects.iter().any(|p| p.id == project)
        {
            return None;
        }
        crate::activity::listed_sessions(&self.snapshot)
            .into_iter()
            .filter(|row| row.project_id.as_deref() == Some(project))
            .min_by(|a, b| {
                b.created_at_ms
                    .total_cmp(&a.created_at_ms)
                    .then_with(|| a.id.cmp(&b.id))
            })
            .map(|row| ProjectStart {
                epoch: self.snapshot.epoch.clone(),
                project: project.to_owned(),
                session: row.id.clone(),
                provider: row.provider.clone(),
                instance: row.provider_instance.clone(),
                workspace: row.workspace.clone(),
            })
    }

    pub fn take_reads(&mut self) -> Option<ReadTransfer> {
        ReadTransfer::take(&self.peer, &self.snapshot, &mut self.reads)
    }

    pub fn resume_reads(&mut self, transfer: ReadTransfer) {
        self.reads = transfer.restore(
            &self.peer,
            &self.snapshot,
            chrono::Utc::now().timestamp_millis(),
        );
    }

    pub fn current(&self, remote: &Remote) -> bool {
        remote.readable(&self.peer)
    }
}

pub struct ActivitySource {
    pub peer: Peer,
    pub label: String,
    pub laptop: bool,
    cursor: String,
    pending: Option<(String, ActivityChange)>,
}

enum ActivityChange {
    Full(Box<Snapshot>),
    Rows {
        ids: Vec<String>,
        epoch: String,
        sequence: u32,
        sessions: Vec<SessionSummary>,
    },
}

/// A verified outgoing binding can outlive the transport. The label alone
/// never authorizes a read. Only a current Peer may supply a page.
pub struct ArchiveComputer {
    pub binding: crate::remote::ReadGrant,
    pub label: String,
    pub laptop: bool,
    pub peer: Option<Peer>,
    pub cursor: Option<String>,
}

#[derive(Default)]
pub struct ActivityInventory {
    /// Local always precedes the outgoing computers. Metadata is only
    /// available for a verified client snapshot.
    pub local_label: Option<String>,
    pub local_laptop: bool,
    pub archives: Vec<ArchiveComputer>,
    pub sources: Vec<ActivitySource>,
    pub incomplete: bool,
    availability: Availability,
}

#[derive(Default)]
enum Availability {
    #[default]
    Empty,
    Bound {
        dialing: bool,
    },
    Uncertain,
}

/// Renew a verified outgoing pairing independently of its current readers.
/// A failed Wait can drop the last reader without dropping its pairing.
pub struct ActivityLease {
    grants: tokio::sync::watch::Receiver<Option<crate::remote::Directory>>,
    retries: Option<usize>,
}

impl ActivityLease {
    pub fn new(grants: tokio::sync::watch::Receiver<Option<crate::remote::Directory>>) -> Self {
        // A visit may start offline after another surface verified a pairing.
        let known = grants.borrow().as_ref().is_some_and(|d| d.has_read_grant());
        Self {
            grants,
            retries: known.then_some(0),
        }
    }

    pub async fn read(&self, remote: Remote) -> ActivityInventory {
        // Keep a short renewal deadline only for a live route. A pending
        // dial or recovery may need the gateway's full time budget.
        let renewing = self.retries == Some(0)
            && self
                .grants
                .borrow()
                .as_ref()
                .is_some_and(|d| d.has_readable());
        owned_read(async move {
            // The first proof can require a credential read and two gateway
            // calls. Let their own deadlines apply until we have a grant.
            let status = if renewing {
                tokio::time::timeout(Duration::from_secs(4), remote.status())
                    .await
                    .ok()?
            } else {
                remote.status().await
            }
            .ok()?;
            Some(ActivityInventory::from_status(&status, |peer| {
                remote.readable(peer)
            }))
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_else(ActivityInventory::uncertain)
    }

    pub fn next_delay(&mut self, inventory: &ActivityInventory) -> Option<Duration> {
        match inventory.availability {
            Availability::Empty => {
                self.retries = None;
                None
            }
            Availability::Bound { dialing } => {
                let first = self.retries.replace(0).is_none();
                // Allow one early follow-up during the first dial. Normal
                // renewal leaves time for a slow read within the 15s lease.
                Some(Duration::from_secs(if first && dialing { 2 } else { 9 }))
            }
            Availability::Uncertain => {
                // Another surface may have verified the first grant while our
                // status was pending. Its notification cannot wake a live
                // lease. Admit it once, without resetting an exhausted budget.
                if self.retries.is_none()
                    && self
                        .grants
                        .borrow()
                        .as_ref()
                        .is_some_and(|d| d.has_read_grant())
                {
                    self.retries = Some(0);
                }
                let retries = self.retries.as_mut()?;
                let delay = *[9, 18, 36, 60].get(*retries)?;
                *retries += 1;
                Some(Duration::from_secs(delay))
            }
        }
    }
}

impl ActivityInventory {
    pub const MAX_COMPUTERS: usize = 4;

    fn uncertain() -> Self {
        Self {
            incomplete: true,
            availability: Availability::Uncertain,
            ..Self::default()
        }
    }

    pub fn confirmed(&self) -> bool {
        !matches!(self.availability, Availability::Uncertain)
    }

    fn from_status(status: &crate::remote::Status, allowed: impl Fn(&Peer) -> bool) -> Self {
        let mut result = Self::default();
        let client = &status.client;
        if client.message.is_some() {
            return Self::uncertain();
        }
        let Some(client_id) = client.client_id.as_deref() else {
            return result;
        };
        let (Some(snapshot), Some(directory)) = (
            client.snapshot.as_ref(),
            crate::remote::Directory::read(client, None),
        ) else {
            return Self::uncertain();
        };
        let own = snapshot.devices.iter().find(|d| {
            d.role == RemoteRole::Client && d.endpoint_id == client_id && d.online && !d.suspended
        });
        result.local_label = own
            .map(|d| d.label.clone())
            .or_else(|| client.label.clone());
        result.local_laptop = own.is_some_and(|d| d.kind == Some(RemoteDeviceKind::Laptop));

        // The picker groups this machine's keys and sorts by presence.
        // Keep its eligible devices, but visit them in outgoing binding order
        // before admitting the first four live sources.
        let devices = status.devices();
        let outgoing: HashMap<_, _> = devices
            .iter()
            .filter_map(|device| {
                let b = device.binding.as_ref()?;
                (b.client_id == client_id && !device.label.is_empty())
                    .then_some(((b.host_id.as_str(), b.request_id.as_str()), device))
            })
            .collect();
        let mut seen = HashSet::new();
        let mut bound = false;
        let mut dialing = false;
        for binding in snapshot
            .bindings
            .iter()
            .filter(|b| b.client_id == client_id)
        {
            let Some(device) =
                outgoing.get(&(binding.host_id.as_str(), binding.request_id.as_str()))
            else {
                continue;
            };
            // A binding remains eligible while its host is offline. An
            // explicit refusal instead requires the user to connect again.
            let Some(grant) = directory
                .read_grant(&binding.host_id, &binding.request_id)
                .filter(|_| seen.insert(binding.request_id.as_str()))
            else {
                result.incomplete = true;
                continue;
            };
            bound = true;
            let laptop = snapshot.devices.iter().any(|d| {
                d.endpoint_id == device.endpoint_id && d.kind == Some(RemoteDeviceKind::Laptop)
            });
            let peer = device.peer.as_ref().filter(|peer| allowed(peer)).cloned();
            let cursor = peer.as_ref().and_then(|p| status.cursor(p));
            result.archives.push(ArchiveComputer {
                binding: grant,
                label: device.label.clone(),
                laptop,
                peer: peer.clone(),
                cursor: cursor.clone(),
            });
            let Some(peer) = peer else {
                result.incomplete = true;
                dialing |= binding.active && device.accepting;
                continue;
            };
            // Archive reads are independently paged. The active Session
            // watcher limit must not hide an otherwise visible archive.
            if result.sources.len() == Self::MAX_COMPUTERS {
                result.incomplete = true;
                continue;
            }
            let Some(cursor) = cursor else {
                result.incomplete = true;
                continue;
            };
            result.sources.push(ActivitySource {
                peer,
                label: device.label.clone(),
                laptop,
                cursor,
                pending: None,
            });
        }
        if bound {
            result.availability = Availability::Bound {
                dialing: dialing && result.sources.is_empty(),
            };
        }
        result
    }
}

/// A revision only orders snapshots from one store.
pub(super) fn stale(next: &Snapshot, floor: Option<&(String, u32)>) -> bool {
    floor.is_some_and(|(epoch, sequence)| next.epoch == *epoch && next.sequence < *sequence)
}

pub(super) fn requested_ids(ids: &[String]) -> Option<HashSet<&str>> {
    if ids.is_empty() || ids.len() > 32 {
        return None;
    }
    let mut requested = HashSet::with_capacity(ids.len());
    for id in ids {
        if id.is_empty() || id.len() > 256 || !requested.insert(id.as_str()) {
            return None;
        }
    }
    Some(requested)
}

pub(super) fn valid_rows(mut requested: HashSet<&str>, rows: &[SessionSummary]) -> bool {
    rows.len() <= requested.len()
        && rows
            .iter()
            .all(|row| row.archive.is_none() && requested.remove(row.id.as_str()))
}

/// Both readers validate their own source before publishing a delta.
/// Capture read transitions during the existing removal pass.
pub(super) fn apply_rows(
    snapshot: &mut Snapshot,
    reads: &mut ReadTimes,
    changed: &HashSet<&str>,
    rows: Vec<SessionSummary>,
    sequence: u32,
    limit: usize,
) -> bool {
    // Only count replacements when adding every reply could exceed the cap.
    if snapshot.sessions.len() + rows.len() > limit
        && snapshot
            .sessions
            .iter()
            .filter(|s| !changed.contains(s.id.as_str()))
            .count()
            + rows.len()
            > limit
    {
        return false;
    }
    let now = chrono::Utc::now().timestamp_millis();
    snapshot.sessions.retain(|old| {
        if !changed.contains(old.id.as_str()) {
            return true;
        }
        if let Some(next) = rows.iter().find(|row| row.id == old.id) {
            reads.changed(old, next, now);
        } else {
            reads.forget(&old.id);
        }
        false
    });
    snapshot.sessions.extend(rows);
    snapshot.sessions.sort_by(|a, b| {
        b.last_activity_at_ms
            .total_cmp(&a.last_activity_at_ms)
            .then(a.id.cmp(&b.id))
    });
    snapshot.sequence = sequence;
    true
}

impl ActivityChange {
    // A missing hint includes legacy hosts and a gap in the host change index.
    // Only echo IDs received from this very Wait, never IDs from a prior store.
    async fn fetch<F: Future<Output = Result<Reply, String>>>(
        ids: Option<Vec<String>>,
        full: impl Future<Output = Result<Snapshot, String>>,
        rows: impl FnOnce(Vec<String>) -> F,
    ) -> Option<Self> {
        let Some(ids) = ids.filter(|ids| !ids.is_empty() && ids.len() <= 32) else {
            return full
                .await
                .ok()
                .map(|snapshot| Self::Full(Box::new(snapshot)));
        };
        Self::rows(ids, rows).await
    }

    async fn rows<F: Future<Output = Result<Reply, String>>>(
        ids: Vec<String>,
        rows: impl FnOnce(Vec<String>) -> F,
    ) -> Option<Self> {
        let requested = requested_ids(&ids)?;
        let Reply::SessionRows {
            epoch,
            sequence,
            sessions,
        } = rows(ids.clone()).await.ok()?
        else {
            return None;
        };
        if !valid_rows(requested, &sessions)
            || sessions.iter().any(|s| s.side_chat_parent_id.is_some())
        {
            return None;
        }
        Some(Self::Rows {
            ids,
            epoch,
            sequence,
            sessions,
        })
    }

    /// Apply only to the exact owner that supplied the baseline. A missing
    /// requested row means the host removed or archived it. Validate the
    /// whole delta and the resulting list size before touching existing rows.
    fn apply(self, source: &ActivitySource, items: &mut Vec<ActivityComputer>) -> Option<bool> {
        let current = items.iter_mut().find(|item| item.peer == source.peer);
        match self {
            Self::Full(snapshot) => {
                if let Some(old) = current {
                    if snapshot.epoch != old.snapshot.epoch
                        || snapshot.sequence < old.snapshot.sequence
                    {
                        return None;
                    }
                    // A prior narrow read may already have seen this sequence
                    // without observing changes to the rest of the list.
                    if *snapshot == old.snapshot {
                        return Some(false);
                    }
                    old.reads.reconcile(
                        &old.snapshot,
                        &snapshot,
                        chrono::Utc::now().timestamp_millis(),
                    );
                    old.snapshot = *snapshot;
                } else {
                    items.push(ActivityComputer {
                        peer: source.peer.clone(),
                        label: source.label.clone(),
                        laptop: source.laptop,
                        snapshot: *snapshot,
                        reads: Default::default(),
                    });
                }
            }
            Self::Rows {
                ids,
                epoch,
                sequence,
                sessions,
            } => {
                let owner = current?;
                let snapshot = &mut owner.snapshot;
                if epoch != snapshot.epoch || sequence < snapshot.sequence {
                    return None;
                }
                let changed: HashSet<_> = ids.iter().map(String::as_str).collect();
                if !apply_rows(
                    snapshot,
                    &mut owner.reads,
                    &changed,
                    sessions,
                    sequence,
                    Remote::ACTIVITY_LIMIT,
                ) {
                    return None;
                }
            }
        }
        Some(true)
    }
}

/// A wait cursor belongs to one connection. Keep a single outstanding
/// wait per computer, whether Activity or just Archived is visible.
async fn next_changes(
    remote: &Remote,
    peer: &Peer,
    cursor: String,
) -> Option<(String, Option<Vec<String>>)> {
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if !remote.readable(peer) {
            return None;
        }
        let (next, ids) =
            tokio::time::timeout(Duration::from_secs(16), remote.wait(peer, cursor.clone()))
                .await
                .ok()?
                .ok()?;
        if next != cursor {
            return Some((next, ids));
        }
    }
}

pub enum ArchiveUpdate {
    Gap,
    Changed {
        epoch: String,
        sequence: u32,
        active: Option<Vec<String>>,
    },
}

impl ArchiveUpdate {
    /// With Activity parked, check only the changed IDs. A gap invalidates
    /// the visible archive prefix without reading a hidden active overview.
    pub async fn next(remote: Remote, peer: Peer, cursor: String) -> Option<(String, Self)> {
        owned_read(async move {
            let (next, ids) = next_changes(&remote, &peer, cursor).await?;
            let Some(ids) = ids.filter(|ids| !ids.is_empty() && ids.len() <= 32) else {
                return Some((next, Self::Gap));
            };
            let change = tokio::time::timeout(
                Duration::from_secs(4),
                ActivityChange::rows(ids, |session_ids| {
                    remote.peer_request(&peer, Call::SessionRows { session_ids })
                }),
            )
            .await
            .ok()??;
            Some((next, change.archive_update()))
        })
        .await
        .ok()
        .flatten()
    }
}

impl ActivityChange {
    fn archive_update(&self) -> ArchiveUpdate {
        let (epoch, sequence, active) = match self {
            Self::Full(s) => (&s.epoch, s.sequence, None),
            Self::Rows {
                ids,
                epoch,
                sequence,
                sessions,
            } => (
                epoch,
                *sequence,
                (ids.len() == sessions.len()).then(|| ids.clone()),
            ),
        };
        ArchiveUpdate::Changed {
            epoch: epoch.clone(),
            sequence,
            active,
        }
    }
}

impl ActivitySource {
    pub fn applied_cursor(&self) -> &str {
        &self.cursor
    }

    pub fn archive_update(&self) -> Option<ArchiveUpdate> {
        Some(self.pending.as_ref()?.1.archive_update())
    }

    /// Never advance the stream until its matching projection is installed.
    /// A new reader starts from a full overview captured after its cursor.
    pub async fn next(&mut self, remote: Remote, initial: bool) {
        let peer = self.peer.clone();
        let mut cursor = self.cursor.clone();
        self.pending = owned_read(async move {
            let ids = if initial {
                None
            } else {
                let (next, ids) = next_changes(&remote, &peer, cursor).await?;
                cursor = next;
                ids
            };
            if !remote.readable(&peer) {
                return None;
            }
            let change = tokio::time::timeout(
                Duration::from_secs(4),
                ActivityChange::fetch(ids, remote.activity_snapshot(&peer), |session_ids| {
                    remote.peer_request(&peer, Call::SessionRows { session_ids })
                }),
            )
            .await
            .ok()??;
            Some((cursor, change))
        })
        .await
        .ok()
        .flatten();
    }

    pub fn publish(
        &mut self,
        remote: &Remote,
        items: &mut Vec<ActivityComputer>,
        incoming: Option<&ReadTransfer>,
    ) -> Option<bool> {
        if !remote.readable(&self.peer) {
            self.pending = None;
            return None;
        }
        self.install(items, incoming)
    }

    fn install(
        &mut self,
        items: &mut Vec<ActivityComputer>,
        incoming: Option<&ReadTransfer>,
    ) -> Option<bool> {
        let (cursor, change) = self.pending.take()?;
        if let ActivityChange::Full(next) = &change
            && stale(next, incoming.and_then(|r| r.floor(&self.peer)).as_ref())
        {
            // Leave the cursor and transfer untouched for the next lease.
            return None;
        }
        let updated = change.apply(self, items)?;
        self.cursor = cursor;
        Some(updated)
    }
}

impl PeerView {
    pub fn clear_read_marks(&mut self, directory: Option<&crate::remote::Directory>) {
        if directory.is_none_or(|d| !d.lists(&self.peer)) {
            self.receipt.pause();
            self.activity_clock = None;
            if directory.is_none_or(|d| !d.retains_read_grant(&self.peer)) {
                self.receipt = Default::default();
                self.reads = Default::default();
                self.incoming_reads = None;
            }
        }
    }

    pub fn inherit_reads(&mut self, transfer: ReadTransfer) {
        if self.peer == transfer.peer
            && self.remote.readable(&self.peer)
            && self
                .reconnect_epoch
                .as_ref()
                .is_none_or(|epoch| epoch == &transfer.epoch)
        {
            self.incoming_reads = Some(transfer);
        }
    }

    pub fn take_reads(&mut self) -> Option<ReadTransfer> {
        self.activity_clock = None;
        if !self.remote.readable(&self.peer) {
            return None;
        }
        match &self.snapshot {
            Some(_) if self.disconnected => None,
            Some(snapshot) => ReadTransfer::take(&self.peer, snapshot, &mut self.reads),
            // Leaving during a retry must not consume an unaccepted handoff.
            None => self
                .incoming_reads
                .take_if(|r| r.retain_live(chrono::Utc::now().timestamp_millis())),
        }
    }

    pub fn open_project(&mut self, start: ProjectStart) {
        if !self.peer.permits(Scope::Operate) || self.snapshot.is_some() {
            return;
        }
        self.open_listed(start.epoch.clone(), start.session.clone(), false);
        if self.reconnect_epoch.as_ref() == Some(&start.epoch)
            && self.selected.as_ref() == Some(&start.session)
        {
            self.project_start = Some(start);
            self.starting = true;
        }
    }

    /// Only seed a new reader. Its normal lease and overview must still verify
    /// the exact grant, epoch and session before any detail can be displayed.
    pub fn open_listed(&mut self, epoch: String, session: String, archived: bool) {
        if self.snapshot.is_none() && self.reconnect_epoch.as_ref().is_none_or(|e| e == &epoch) {
            self.selected = Some(session);
            self.archived = archived;
            self.reconnect_epoch = Some(epoch);
        } else {
            self.notice = Some(
                "The remote session changed. Return to This computer and refresh Activity.".into(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linked() -> crate::remote::Status {
        let mut status =
            super::super::retention::tests::status("account", "host", "grant", &["read"]);
        status.client.origin = Some("server".into());
        status
    }

    fn snapshot(count: usize) -> Snapshot {
        let mut snapshot: Snapshot = serde_json::from_value(serde_json::json!({
            "epoch":"store","sequence":10,"providerUpdates":{"checksEnabled":false,"entries":[]},
            "projects":[],"sessions":[]
        }))
        .unwrap();
        snapshot.sessions = (0..count).map(|i| serde_json::from_value(serde_json::json!({
            "id":i.to_string(), "title":"Current", "workspace":"test","provider":"test","providerInstance":"test",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":1
        })).unwrap()).collect();
        snapshot
    }

    #[::core::prelude::v1::test]
    fn project_start_keeps_the_reviewed_source_and_never_substitutes_a_newer_one() {
        let peer = |scopes: &[&str]| {
            super::super::retention::tests::connected_peer("account", "host", "grant", scopes)
        };
        let mut owner = ActivityComputer {
            peer: peer(&["read"]),
            label: "Host".into(),
            laptop: false,
            snapshot: snapshot(3),
            reads: Default::default(),
        };
        owner
            .snapshot
            .projects
            .push(bytebite_code_contracts::Project {
                id: "p".into(),
                name: "Project".into(),
                root: "".into(),
                pinned: false,
                position: 0,
            });
        for (i, row) in owner.snapshot.sessions.iter_mut().enumerate() {
            row.created_at_ms = i as f64;
            if i < 2 {
                row.project_id = Some("p".into());
            }
        }
        assert!(owner.project_template("p").is_none());
        owner.peer = peer(&["read", "operate"]);
        let start = owner.project_template("p").unwrap();
        assert_eq!(start.session, "1");
        assert!(start.listed(&owner.snapshot));
        owner.snapshot.sessions[1].delegated_by = Some(bytebite_code_contracts::DelegatedBy {
            parent_session_id: "0".into(),
            task_id: "task".into(),
        });
        assert_eq!(owner.project_template("p").unwrap().session, "0");
        assert!(!start.listed(&owner.snapshot));
        owner.snapshot.sessions[1].delegated_by = None;
        owner.snapshot.sessions[1].workspace = "moved".into();
        assert!(!start.listed(&owner.snapshot));
        owner.snapshot.sessions[1].workspace = "test".into();
        owner.snapshot.sessions[1].project_id = None;
        assert!(!start.listed(&owner.snapshot));
        owner.snapshot.projects.clear();
        assert!(owner.project_template("p").is_none());
    }

    #[::core::prelude::v1::test]
    fn opening_a_different_project_preserves_the_first_drafts_source() {
        let mut owner = ActivityComputer {
            peer: super::super::retention::tests::connected_peer(
                "account",
                "host",
                "grant",
                &["read", "operate"],
            ),
            label: "Host".into(),
            laptop: false,
            snapshot: snapshot(2),
            reads: Default::default(),
        };
        let mut choices = ProjectStarts::default();
        for (i, project) in ["alpha", "beta"].into_iter().enumerate() {
            owner
                .snapshot
                .projects
                .push(bytebite_code_contracts::Project {
                    id: project.into(),
                    name: project.into(),
                    root: "".into(),
                    pinned: false,
                    position: 0,
                });
            owner.snapshot.sessions[i].project_id = Some(project.into());
            choices.remember(&owner.peer, choices.target(&owner, project).unwrap());
        }
        let mut newer = owner.snapshot.sessions[0].clone();
        newer.created_at_ms = 1.;
        newer.id = "newer".into();
        owner.snapshot.sessions.push(newer);
        assert_eq!(choices.target(&owner, "alpha").unwrap().session, "0");
        owner.snapshot.sessions[0].workspace = "another".into();
        assert!(choices.target(&owner, "alpha").is_err());
        assert_eq!(choices.target(&owner, "beta").unwrap().session, "1");
        owner.snapshot.sessions.remove(0);
        assert!(choices.target(&owner, "alpha").is_err());
    }

    #[::core::prelude::v1::test]
    fn read_transfer_preserves_the_deadline_only_on_the_same_grant_and_epoch() {
        use crate::activity::{ActivityFilters, ActivityGrouping, merged};
        let mut source = ActivityInventory::from_status(&linked(), |_| true)
            .sources
            .pop()
            .unwrap();
        let mut original = snapshot(1);
        let row = &mut original.sessions[0];
        row.pending_requests = 0;
        row.latest_turn_status = TurnStatus::Completed;
        row.unread = true;
        let mut items = vec![];
        ActivityChange::Full(Box::new(original))
            .apply(&source, &mut items)
            .unwrap();
        let mut read = items[0].snapshot.sessions[0].clone();
        read.unread = false;
        ActivityChange::Rows {
            ids: vec![read.id.clone()],
            epoch: "store".into(),
            sequence: 11,
            sessions: vec![read],
        }
        .apply(&source, &mut items)
        .unwrap();

        let project = |owner: &ActivityComputer, now| {
            let (groups, _, deadline) = merged(
                [(owner.peer.activity_id(), &owner.snapshot, &owner.reads)],
                ActivityGrouping {
                    attention: true,
                    last_activity: false,
                },
                now,
                &ActivityFilters::default(),
                None,
            );
            (groups[0].id.clone(), deadline)
        };
        let now = chrono::Utc::now().timestamp_millis();
        let (label, deadline) = project(&items[0], now);
        assert_eq!(label, "done");
        assert!(deadline > now && deadline <= now + 30_000);
        let transfer = items[0].take_reads().unwrap();
        let current = items.pop().unwrap().snapshot;
        let mut stale = current.clone();
        stale.sequence = 10;
        stale.sessions[0].unread = true;
        let previous_cursor = source.cursor.clone();
        source.pending = Some(("old".into(), ActivityChange::Full(Box::new(stale))));
        assert_eq!(source.install(&mut items, Some(&transfer)), None);
        assert!(items.is_empty());
        assert_eq!(source.cursor, previous_cursor);
        source.pending = Some(("current".into(), ActivityChange::Full(Box::new(current))));
        assert_eq!(source.install(&mut items, Some(&transfer)), Some(true));
        assert_eq!(source.cursor, "current");
        let mut next = items.pop().unwrap();
        next.resume_reads(transfer);
        assert_eq!(project(&next, deadline - 1), ("done".into(), deadline));
        let idle = (String::from("recent"), i64::MAX);
        assert_eq!(project(&next, deadline), idle);

        // The same session id must never recover a mark from another source.
        let mut changed =
            super::super::retention::tests::status("account", "host", "different", &["read"]);
        changed.client.origin = Some("server".into());
        let other = ActivityInventory::from_status(&changed, |_| true)
            .sources
            .pop()
            .unwrap()
            .peer;
        for (peer, epoch, sequence) in [
            (other, "store", 11),
            (source.peer.clone(), "replacement", 11),
            (source.peer.clone(), "store", 10),
        ] {
            let mut old = next.snapshot.clone();
            old.sessions[0].unread = true;
            let mut reads = ReadTimes::default();
            reads.reconcile(&old, &next.snapshot, now);
            let transfer = ReadTransfer::take(&source.peer, &next.snapshot, &mut reads).unwrap();
            let mut destination = ActivityComputer {
                peer,
                label: source.label.clone(),
                laptop: false,
                snapshot: next.snapshot.clone(),
                reads: Default::default(),
            };
            destination.snapshot.epoch = epoch.into();
            destination.snapshot.sequence = sequence;
            destination.resume_reads(transfer);
            assert_eq!(project(&destination, now), idle);
        }
    }

    #[tokio::test]
    async fn activity_stream_updates_only_hinted_rows_across_a_page_boundary() {
        let source = ActivityInventory::from_status(&linked(), |_| true)
            .sources
            .pop()
            .unwrap();
        let mut items = vec![];
        ActivityChange::Full(Box::new(snapshot(33)))
            .apply(&source, &mut items)
            .unwrap();
        let mut updated = items[0].snapshot.sessions[32].clone();
        updated.last_activity_at_ms = 100.;
        let change = ActivityChange::fetch(
            Some(vec!["0".into(), "32".into()]),
            async { panic!("A contiguous update must not page the host") },
            |ids| {
                assert_eq!(ids, ["0", "32"]);
                std::future::ready(Ok(Reply::SessionRows {
                    epoch: "store".into(),
                    sequence: 999,
                    sessions: vec![updated],
                }))
            },
        )
        .await
        .unwrap();
        assert_eq!(change.apply(&source, &mut items), Some(true));
        let rows = &items[0].snapshot.sessions;
        assert_eq!(rows.len(), 32);
        assert_eq!(rows[0].id, "32");
        assert!(!rows.iter().any(|r| r.id == "0"));
        // A gap may cover a change that happened during the narrow read.
        let mut full = snapshot(33);
        full.sequence = 999;
        let change = ActivityChange::fetch(None, async { Ok(full) }, |_| {
            std::future::ready(Err("Unexpected row request".into()))
        })
        .await
        .unwrap();
        assert_eq!(change.apply(&source, &mut items), Some(true));
        assert_eq!(items[0].snapshot.sessions.len(), 33);
    }

    #[tokio::test]
    async fn activity_rejects_foreign_rows_store_changes_and_overflow_before_mutation() {
        let source = ActivityInventory::from_status(&linked(), |_| true)
            .sources
            .pop()
            .unwrap();
        let mut items = vec![];
        ActivityChange::Full(Box::new(snapshot(Remote::ACTIVITY_LIMIT)))
            .apply(&source, &mut items)
            .unwrap();
        let first = items[0].snapshot.sessions[0].clone();
        for sessions in [vec![first.clone()], vec![first.clone(), first.clone()]] {
            let id = if sessions.len() == 1 { "foreign" } else { "0" };
            let change = ActivityChange::fetch(Some(vec![id.into()]), async { panic!() }, |_| {
                std::future::ready(Ok(Reply::SessionRows {
                    epoch: "store".into(),
                    sequence: 11,
                    sessions,
                }))
            })
            .await;
            assert!(change.is_none());
        }
        for (epoch, sequence, id) in [("other", 11, "0"), ("store", 9, "0"), ("store", 11, "new")] {
            let mut row = first.clone();
            row.id = id.into();
            let change = ActivityChange::Rows {
                ids: vec![id.into()],
                epoch: epoch.into(),
                sequence,
                sessions: vec![row],
            };
            assert_eq!(change.apply(&source, &mut items), None);
            assert_eq!(items[0].snapshot.sessions.len(), Remote::ACTIVITY_LIMIT);
            assert_eq!(items[0].snapshot.sequence, 10);
        }
    }

    #[::core::prelude::v1::test]
    fn activity_lease_survives_slow_dial_offline_and_lost_reader_until_removal() {
        let mut status = linked();
        let mut lease = ActivityLease::new(tokio::sync::watch::channel(None).1);
        let read = |s: &crate::remote::Status| ActivityInventory::from_status(s, |_| true);
        let regular = Some(Duration::from_secs(9));
        status.client.connections[0].connected = false;
        let dialing = read(&status);
        assert!(dialing.sources.is_empty() && dialing.incomplete);
        assert_eq!(lease.next_delay(&dialing), Some(Duration::from_secs(2)));
        assert_eq!(lease.next_delay(&dialing), regular);
        status.client.snapshot.as_mut().unwrap().bindings[0].active = false;
        status.client.snapshot.as_mut().unwrap().devices[0].online = false;
        let offline = read(&status);
        assert!(offline.sources.is_empty() && offline.incomplete);
        assert_eq!(lease.next_delay(&offline), regular);
        let mut available = read(&linked());
        assert_eq!(available.sources.len(), 1);
        available.sources.clear();
        assert_eq!(lease.next_delay(&available), regular);
        let restored = read(&linked());
        assert_eq!(restored.sources.len(), 1);
        assert_eq!(lease.next_delay(&restored), regular);
        status.client.snapshot.as_mut().unwrap().bindings.clear();
        let removed = read(&status);
        assert!(removed.sources.is_empty());
        assert_eq!(lease.next_delay(&removed), None);
        status = linked();
        status.client.connections[0].ended = true;
        let refused = read(&status);
        assert!(refused.sources.is_empty());
        assert_eq!(lease.next_delay(&refused), None);
    }

    #[::core::prelude::v1::test]
    fn uncertain_status_retries_only_a_previous_binding_and_recovers_without_stale_rows() {
        let mut lease = ActivityLease::new(tokio::sync::watch::channel(None).1);
        let mut status = linked();
        let available = ActivityInventory::from_status(&status, |_| true);
        status.client.message = Some("Offline".into());
        let failure = ActivityInventory::from_status(&status, |_| true);
        assert!(failure.sources.is_empty() && failure.incomplete);
        assert_eq!(lease.next_delay(&failure), None);
        assert_eq!(lease.next_delay(&available), Some(Duration::from_secs(9)));
        for seconds in [9, 18, 36, 60] {
            assert_eq!(
                lease.next_delay(&failure),
                Some(Duration::from_secs(seconds))
            );
        }
        assert_eq!(lease.next_delay(&failure), None);
        assert_eq!(lease.next_delay(&available), Some(Duration::from_secs(9)));
        assert_eq!(lease.next_delay(&failure), Some(Duration::from_secs(9)));
        status.client = Default::default();
        assert_eq!(
            lease.next_delay(&ActivityInventory::from_status(&status, |_| true)),
            None
        );
        assert_eq!(lease.next_delay(&failure), None);
    }

    #[::core::prelude::v1::test]
    fn activity_retries_a_grant_verified_during_an_inconclusive_first_read_only_until_exhausted() {
        let (grants, observed) = tokio::sync::watch::channel(None);
        let mut lease = ActivityLease::new(observed);
        let mut status = linked();
        status.client.connections[0].connected = false;
        let directory = crate::remote::Directory::read(&status.client, None).unwrap();
        assert!(!directory.has_readable());
        grants.send_replace(Some(directory));

        status.client.message = Some("Offline".into());
        let failure = ActivityInventory::from_status(&status, |_| true);
        assert!(failure.sources.is_empty() && failure.incomplete);
        for seconds in [9, 18, 36, 60] {
            assert_eq!(
                lease.next_delay(&failure),
                Some(Duration::from_secs(seconds))
            );
        }
        assert_eq!(lease.next_delay(&failure), None);
    }

    #[::core::prelude::v1::test]
    fn failed_status_and_unverified_grants_do_not_report_an_empty_complete_list() {
        let mut status = linked();
        status.client.label = Some("Old name".into());
        let snapshot = status.client.snapshot.as_mut().unwrap();
        snapshot.devices[1].kind = Some(RemoteDeviceKind::Laptop);
        // Include an inactive route, an unrelated outgoing client and five
        // live hosts. Device order would put "a" first and exclude "z".
        for id in ["offline", "z", "foreign", "a", "c", "b"] {
            let mut host = snapshot.devices[0].clone();
            host.endpoint_id = id.into();
            host.label = id.into();
            host.online = id != "offline";
            snapshot.devices.push(host);
            let mut binding = snapshot.bindings[0].clone();
            binding.host_id = id.into();
            binding.request_id = id.into();
            binding.active = id != "offline";
            if id == "foreign" {
                binding.client_id = "other".into();
            }
            snapshot.bindings.push(binding);
            let mut connection = status.client.connections[0].clone();
            connection.host_id = id.into();
            connection.grant_id = id.into();
            connection.connected = id != "offline";
            status.client.connections.push(connection);
        }
        let inventory = ActivityInventory::from_status(&status, |_| true);
        assert_eq!(inventory.local_label.as_deref(), Some("Here"));
        assert!(inventory.local_laptop && inventory.incomplete);
        assert_eq!(
            inventory
                .sources
                .iter()
                .map(|s| s.peer.activity_id())
                .collect::<Vec<_>>(),
            ["grant", "z", "a", "c"]
        );
        assert_eq!(
            inventory
                .archives
                .iter()
                .map(|a| a.label.as_str())
                .collect::<Vec<_>>(),
            ["Remote", "offline", "z", "a", "c", "b"]
        );
        assert!(inventory.archives[1].peer.is_none());
        let denied = ActivityInventory::from_status(&status, |_| false);
        assert!(denied.incomplete && denied.sources.is_empty());
        status.client = Default::default();
        let signed_out = ActivityInventory::from_status(&status, |_| false);
        assert!(!signed_out.incomplete && signed_out.sources.is_empty());
        assert!(signed_out.local_label.is_none());
        status.client.message = Some("Account unavailable".into());
        let failure = ActivityInventory::from_status(&status, |_| true);
        assert!(failure.incomplete && failure.sources.is_empty());
    }
}
