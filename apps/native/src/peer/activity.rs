//! A visible Activity list shares one lease across the connected computers.
//! Each computer has one cancellable reader and no composer or history view.
use super::*;
use bytebite_code_contracts::{RemoteDeviceKind, SessionSummary};
use std::collections::HashSet;

pub struct ActivityComputer {
    pub peer: Peer,
    pub label: String,
    pub laptop: bool,
    pub snapshot: Snapshot,
    pub reads: crate::activity::state::ReadTimes,
}

fn readable(remote: &Remote, peer: &Peer) -> bool {
    remote
        .grant_changes()
        .borrow()
        .as_ref()
        .is_some_and(|d| d.lists(peer))
}

impl ActivityComputer {
    pub fn current(&self, remote: &Remote) -> bool {
        readable(remote, &self.peer)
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

#[derive(Default)]
pub struct ActivityInventory {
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
                readable(&remote, peer)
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
    fn uncertain() -> Self {
        Self {
            incomplete: true,
            availability: Availability::Uncertain,
            sources: vec![],
        }
    }

    fn from_status(status: &crate::remote::Status, allowed: impl Fn(&Peer) -> bool) -> Self {
        const MAX_COMPUTERS: usize = 4;
        let mut result = Self::default();
        let client = &status.client;
        if client.message.is_some() {
            return Self::uncertain();
        }
        if client.client_id.is_none() {
            return result;
        }
        if crate::remote::Directory::read(client, None).is_none() {
            return Self::uncertain();
        }
        let mut seen = std::collections::HashSet::new();
        let mut bound = false;
        let mut dialing = false;
        for device in status.devices() {
            // A binding remains eligible while its host is offline. An
            // explicit refusal instead requires the user to connect again.
            let Some(binding) = device.binding.as_ref() else {
                continue;
            };
            if binding.request_id == "local"
                || !binding.scopes.contains(&Scope::Read)
                || !seen.insert(binding.request_id.clone())
                || client.connections.iter().any(|c| {
                    c.host_id == binding.host_id && c.grant_id == binding.request_id && c.ended
                })
            {
                result.incomplete = true;
                continue;
            }
            bound = true;
            let Some(peer) = device.peer else {
                result.incomplete = true;
                dialing |= binding.active && device.accepting;
                continue;
            };
            if !allowed(&peer) {
                result.incomplete = true;
                continue;
            }
            if result.sources.len() == MAX_COMPUTERS {
                result.incomplete = true;
                break;
            }
            let Some(cursor) = status.cursor(&peer) else {
                result.incomplete = true;
                continue;
            };
            let laptop = client.snapshot.as_ref().is_some_and(|s| {
                s.devices.iter().any(|d| {
                    d.endpoint_id == device.endpoint_id && d.kind == Some(RemoteDeviceKind::Laptop)
                })
            });
            result.sources.push(ActivitySource {
                peer,
                label: device.label,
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
        let mut seen = HashSet::new();
        if ids
            .iter()
            .any(|id| id.is_empty() || id.len() > 256 || !seen.insert(id.as_str()))
        {
            return None;
        }
        let Reply::SessionRows {
            epoch,
            sequence,
            sessions,
        } = rows(ids.clone()).await.ok()?
        else {
            return None;
        };
        if sessions.iter().any(|s| {
            !seen.remove(s.id.as_str()) || s.archive.is_some() || s.side_chat_parent_id.is_some()
        }) {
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
                let changed: HashSet<_> = ids.into_iter().collect();
                let unchanged = snapshot
                    .sessions
                    .iter()
                    .filter(|s| !changed.contains(&s.id))
                    .count();
                if unchanged + sessions.len() > Remote::ACTIVITY_LIMIT {
                    return None;
                }
                let now = chrono::Utc::now().timestamp_millis();
                snapshot.sessions.retain(|s| {
                    if !changed.contains(&s.id) {
                        return true;
                    }
                    if let Some(next) = sessions.iter().find(|next| next.id == s.id) {
                        owner.reads.changed(s, next, now);
                    } else {
                        owner.reads.forget(&s.id);
                    }
                    false
                });
                snapshot.sessions.extend(sessions);
                snapshot.sessions.sort_by(|a, b| {
                    b.last_activity_at_ms
                        .total_cmp(&a.last_activity_at_ms)
                        .then(a.id.cmp(&b.id))
                });
                snapshot.sequence = sequence;
            }
        }
        Some(true)
    }
}

impl ActivitySource {
    /// Never advance the stream until its matching projection is installed.
    /// A new reader starts from a full overview captured after its cursor.
    pub async fn next(&mut self, remote: Remote, initial: bool) {
        let peer = self.peer.clone();
        let mut cursor = self.cursor.clone();
        self.pending = owned_read(async move {
            let ids = if initial {
                None
            } else {
                loop {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    if !readable(&remote, &peer) {
                        return None;
                    }
                    let (next, ids) = tokio::time::timeout(
                        Duration::from_secs(16),
                        remote.wait(&peer, cursor.clone()),
                    )
                    .await
                    .ok()?
                    .ok()?;
                    if next != cursor {
                        cursor = next;
                        break ids;
                    }
                }
            };
            if !readable(&remote, &peer) {
                return None;
            }
            let change = tokio::time::timeout(
                Duration::from_secs(4),
                ActivityChange::fetch(ids, remote.activity_snapshot(&peer), |session_ids| {
                    remote.agent(&peer, Call::SessionRows { session_ids })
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

    pub fn publish(&mut self, remote: &Remote, items: &mut Vec<ActivityComputer>) -> Option<bool> {
        let (cursor, change) = self.pending.take()?;
        if !readable(remote, &self.peer) {
            return None;
        }
        let updated = change.apply(self, items)?;
        self.cursor = cursor;
        Some(updated)
    }
}

impl PeerView {
    /// Only seed a new reader. Its normal lease and overview must still verify
    /// the exact grant, epoch and session before any detail can be displayed.
    pub fn open_listed(&mut self, epoch: String, session: String) {
        if self.snapshot.is_none() && self.reconnect_epoch.as_ref().is_none_or(|e| e == &epoch) {
            self.selected = Some(session);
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
        assert_eq!(
            ActivityInventory::from_status(&status, |_| true)
                .sources
                .len(),
            1
        );
        let denied = ActivityInventory::from_status(&status, |_| false);
        assert!(denied.incomplete && denied.sources.is_empty());
        status.client = Default::default();
        let signed_out = ActivityInventory::from_status(&status, |_| false);
        assert!(!signed_out.incomplete && signed_out.sources.is_empty());
        status.client.message = Some("Account unavailable".into());
        let failure = ActivityInventory::from_status(&status, |_| true);
        assert!(failure.incomplete && failure.sources.is_empty());
    }
}
