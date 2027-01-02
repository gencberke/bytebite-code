//! Projects, Activity and the open archive share one lease and one live list per peer.
//! Hiding the sidebar drops all tasks, including any pending transport reads.
use super::*;
use crate::peer::{
    ActivityComputer, ActivityInventory, ActivityLease, ActivitySource, ReadTransfer,
};
use crate::remote::{Peer, ReadGrant};
use bytebite_code_contracts::Snapshot;

#[derive(Default)]
pub(super) struct Computers {
    active: bool,
    pub(super) local_label: Option<String>,
    pub(super) local_laptop: bool,
    returning: Vec<ReadTransfer>,
    access: HashMap<ReadGrant, bool>,
    lease: Option<Task<()>>,
    // Computer order comes from the menu inventory, never network completion.
    watchers: HashMap<Peer, (usize, Task<()>)>,
    pub(super) items: Vec<ActivityComputer>,
    pub(super) incomplete: bool,
}

pub(super) struct Section<'a> {
    pub(super) owner: Option<&'a ActivityComputer>,
    pub(super) groups: Vec<activity::Group<activity::ActivityRow<'a>>>,
}

impl Computers {
    fn order_items(&mut self) {
        self.items
            .sort_by_key(|c| self.watchers.get(&c.peer).map(|(position, _)| *position));
    }

    pub(super) fn project_sections<'a>(
        &'a self,
        local: &'a Snapshot,
        sidebar: Option<&Value>,
    ) -> Vec<Section<'a>> {
        let mut sections = Vec::with_capacity(self.items.len() + 1);
        sections.push(Section {
            owner: None,
            groups: activity::sorted_project_rows(local, sidebar, None),
        });
        for owner in &self.items {
            let mut groups = activity::sorted_project_rows(
                &owner.snapshot,
                sidebar,
                Some(owner.peer.activity_id()),
            );
            groups.retain(|g| g.project_id.is_some() || !g.sessions.is_empty());
            // Keep empty slots until rendering. Their indices identify later
            // peers both in the list and during keyboard navigation.
            sections.push(Section {
                owner: Some(owner),
                groups,
            });
        }
        sections
    }

    fn park(&mut self, mut transfer: ReadTransfer) {
        let now = chrono::Utc::now().timestamp_millis();
        self.returning
            .retain_mut(|r| r.peer != transfer.peer && r.retain_live(now));
        if transfer.retain_live(now) {
            if self.returning.len() == ActivityInventory::MAX_COMPUTERS {
                self.returning.remove(0);
            }
            self.returning.push(transfer);
        }
    }

    fn take_reads(&mut self, peer: &Peer) -> Option<ReadTransfer> {
        let now = chrono::Utc::now().timestamp_millis();
        self.returning.retain_mut(|r| r.retain_live(now));
        let index = self.returning.iter().position(|r| &r.peer == peer)?;
        Some(self.returning.remove(index))
    }

    fn stop_following(&mut self) {
        self.watchers.clear();
        self.incomplete = false;
        for mut owner in std::mem::take(&mut self.items) {
            if let Some(reads) = owner.take_reads() {
                self.park(reads);
            }
        }
    }

    fn reset(&mut self, active: bool) -> bool {
        let had_rows = !self.items.is_empty();
        if self.active && !active {
            self.stop_following();
        }
        *self = Self {
            returning: std::mem::take(&mut self.returning),
            active,
            ..Default::default()
        };
        had_rows
    }

    fn should_wake(&mut self, next: HashMap<ReadGrant, bool>, signing_out: bool) -> bool {
        if signing_out {
            self.access.clear();
            return false;
        }
        let new_access = next.iter().any(|(grant, live)| {
            self.access
                .get(grant)
                .is_none_or(|was_live| *live && !was_live)
        });
        self.access = next;
        new_access && self.lease.is_none()
    }

    pub(super) fn source(&self, source: usize) -> Option<&ActivityComputer> {
        self.items.get(source.checked_sub(1)?)
    }

    pub(super) fn inputs<'a>(
        &'a self,
        model: &'a Model,
    ) -> impl Iterator<Item = (&'a str, &'a Snapshot, &'a activity::state::ReadTimes)> {
        std::iter::once(("local", &model.snapshot, &model.reads)).chain(
            self.items
                .iter()
                .map(|c| (c.peer.activity_id(), &c.snapshot, &c.reads)),
        )
    }
}

impl State {
    pub(in crate::desktop) fn transfer_to_reader(&mut self, peer: &Peer, view: &mut PeerView) {
        if let Some(reads) = self.computers.take_reads(peer) {
            view.inherit_reads(reads);
        }
    }

    pub(in crate::desktop) fn return_reads(&mut self, reads: Option<ReadTransfer>) {
        if let Some(reads) = reads {
            self.computers.park(reads);
        }
    }
}

fn peer_archives_settled(
    visible: bool,
    tray_open: bool,
    visiting_archive: bool,
    kept: bool,
) -> bool {
    if visible && tray_open {
        kept
    } else if !visible && visiting_archive && tray_open {
        // The paused prefix stays while the reader owns the open tray.
        true
    } else {
        !kept
    }
}

impl Sidebar {
    /// Whether [`Self::sync_activity_computers`] has nothing left to change.
    pub(super) fn activity_computers_settled(&self, visible: bool, cx: &App) -> bool {
        let tray_open =
            self.archive.read(cx).tray().is_some() && !self.preferences.read(cx).signing_out();
        self.sidebar_state.checkouts.active == (visible && self.activity)
            && self.sidebar_state.computers.active == visible
            && peer_archives_settled(
                visible,
                tray_open,
                self.sidebar_state.visiting_archive,
                self.sidebar_state.peer_archives.is_some(),
            )
    }

    pub(in crate::desktop) fn sync_activity_computers(&mut self, visible: bool, cx: &mut Cx) {
        self.watch_activity_checkouts(visible && self.activity, cx);
        let prefs = self.preferences.read(cx);
        let tray_open = self.archive.read(cx).tray().is_some() && !prefs.signing_out();
        let archive = visible && tray_open;
        let opening = archive && self.sidebar_state.peer_archives.is_none();
        if !archive {
            if self.sidebar_state.visiting_archive && tray_open {
                // Keep only the loaded prefix while the reader owns this connection.
                // A grant change still purges these sections immediately.
                if let Some(sections) = &mut self.sidebar_state.peer_archives {
                    for section in sections.iter_mut().filter(|s| s.live().is_some()) {
                        section.pause();
                    }
                }
            } else {
                self.sidebar_state.peer_archives = None;
            }
        } else if opening {
            self.sidebar_state.peer_archives = Some(Vec::new());
        }
        let computers = &mut self.sidebar_state.computers;
        if !visible {
            if computers.active && computers.reset(false) {
                self.rebuild_sidebar(cx);
            }
            return;
        }
        let start = !computers.active || opening;
        computers.active = true;
        if start && !self.preferences.read(cx).signing_out() {
            self.start_activity_lease(cx);
        }
    }

    pub(in crate::desktop) fn suspend_activity_for_sign_out(&mut self, cx: &mut Cx) {
        let computers = &mut self.sidebar_state.computers;
        self.sidebar_state.peer_archives = None;
        computers.returning.clear();
        self.sidebar_state.project_starts = Default::default();
        // Keep the visit open without starting another read on the next paint.
        let had_rows = computers.reset(computers.active);
        if had_rows {
            self.rebuild_sidebar(cx);
        }
        cx.notify();
    }

    fn start_activity_lease(&mut self, cx: &mut Cx) {
        let remote = self.remote.clone();
        self.sidebar_state.computers.lease = Some(cx.spawn(async move |this, cx| {
            let mut renewal = ActivityLease::new(remote.grant_changes());
            loop {
                let inventory = renewal.read(remote.clone()).await;
                let delay = renewal.next_delay(&inventory);
                let update = this.update(cx, |this, cx| {
                    this.reconcile_activity(inventory, cx);
                    if delay.is_none() {
                        this.sidebar_state.computers.lease = None;
                    }
                });
                let (Ok(()), Some(delay)) = (update, delay) else {
                    break;
                };
                cx.background_executor().timer(delay).await;
            }
        }));
    }

    fn reconcile_activity(&mut self, inventory: ActivityInventory, cx: &mut Cx) {
        let confirmed = inventory.confirmed();
        self.reconcile_archives(confirmed, inventory.archives, &inventory.sources, cx);
        let computers = &mut self.sidebar_state.computers;
        let now = chrono::Utc::now().timestamp_millis();
        computers.returning.retain_mut(|r| {
            r.retain_live(now) && inventory.sources.iter().any(|s| s.peer == r.peer)
        });
        let mut changed = computers.incomplete != inventory.incomplete
            || computers.local_label != inventory.local_label
            || computers.local_laptop != inventory.local_laptop;
        computers.local_label = inventory.local_label;
        computers.local_laptop = inventory.local_laptop;
        computers.incomplete = inventory.incomplete;
        computers
            .watchers
            .retain(|peer, _| inventory.sources.iter().any(|s| &s.peer == peer));
        computers.items.retain_mut(|item| {
            let Some(source) = inventory.sources.iter().find(|s| s.peer == item.peer) else {
                changed = true;
                return false;
            };
            if item.label != source.label || item.laptop != source.laptop {
                changed = true;
                item.label.clone_from(&source.label);
                item.laptop = source.laptop;
            }
            true
        });
        for (position, source) in inventory.sources.into_iter().enumerate() {
            if let Some((old, _)) = computers.watchers.get_mut(&source.peer) {
                changed |= *old != position;
                *old = position;
                continue;
            }
            let remote = self.remote.clone();
            let peer = source.peer.clone();
            let mut source = source;
            let task = cx.spawn(async move |this, cx| {
                let mut initial = true;
                loop {
                    source.next(remote.clone(), initial).await;
                    initial = false;
                    let keep = this.update(cx, |this, cx| this.publish_activity(&mut source, cx));
                    if !matches!(keep, Ok(true)) {
                        break;
                    }
                }
            });
            computers.watchers.insert(peer, (position, task));
        }
        if changed {
            computers.order_items();
            self.rebuild_sidebar(cx);
            cx.notify();
        }
    }

    fn publish_activity(&mut self, source: &mut ActivitySource, cx: &mut Cx) -> bool {
        let computers = &mut self.sidebar_state.computers;
        if !computers.watchers.contains_key(&source.peer) {
            return false;
        }
        let archive = self
            .sidebar_state
            .peer_archives
            .as_ref()
            .and_then(|_| source.archive_update());
        let incoming = computers.returning.iter().find(|r| r.peer == source.peer);
        let keep = match source.publish(&self.remote, &mut computers.items, incoming) {
            Some(false) => {
                if let Some(update) = archive {
                    self.update_peer_archive(
                        &source.peer,
                        Some(source.applied_cursor()),
                        update,
                        cx,
                    );
                }
                return true;
            }
            Some(true) => {
                computers.order_items();
                if let Some(reads) = computers.take_reads(&source.peer)
                    && let Some(owner) = computers.items.iter_mut().find(|s| s.peer == source.peer)
                {
                    owner.resume_reads(reads);
                }
                true
            }
            None => {
                // Grant changes prune parked reads independently. A stale first
                // response must not consume them before the next lease.
                computers.watchers.remove(&source.peer);
                computers.items.retain(|c| c.peer != source.peer);
                computers.incomplete = true;
                false
            }
        };
        self.reconcile_peer_offer(&source.peer);
        if let Some(update) = archive {
            // Preserve invalidation on an epoch mismatch, but never commit
            // a Wait that Activity rejected.
            self.update_peer_archive(
                &source.peer,
                keep.then_some(source.applied_cursor()),
                update,
                cx,
            );
        }
        self.rebuild_sidebar(cx);
        cx.notify();
        keep
    }

    pub(in crate::desktop) fn check_activity_grants(
        &mut self,
        directory: &crate::remote::Directory,
        cx: &mut Cx,
    ) {
        self.sidebar_state.project_starts.reconcile(directory);
        let computers = &mut self.sidebar_state.computers;
        let now = chrono::Utc::now().timestamp_millis();
        computers
            .returning
            .retain_mut(|r| directory.lists(&r.peer) && r.retain_live(now));
        if !computers.active {
            return;
        }
        let old = computers.watchers.len();
        computers.watchers.retain(|peer, _| directory.lists(peer));
        computers.items.retain(|item| directory.lists(&item.peer));
        let signing_out = self.preferences.read(cx).signing_out();
        let wake = computers.should_wake(directory.read_access(), signing_out);
        if !directory.has_bindings() {
            // Confirmed removal has no reason to run another status read.
            computers.lease = None;
            computers.local_label = None;
            computers.local_laptop = false;
        }
        if computers.watchers.len() != old || (!directory.has_bindings() && computers.incomplete) {
            computers.incomplete = directory.has_bindings();
            self.rebuild_sidebar(cx);
            cx.notify();
        }
        // An independently verified transition may wake an idle visit. A
        // publication from our own live lease never starts another one.
        if wake {
            self.start_activity_lease(cx);
        }
    }

    pub(in crate::desktop) fn listed_peer(
        &self,
        peer: &Peer,
        epoch: &str,
        session: &str,
        cx: &App,
    ) -> bool {
        let computers = &self.sidebar_state.computers;
        if !computers.active {
            return false;
        }
        let Some((i, item)) = computers
            .items
            .iter()
            .enumerate()
            .find(|(_, c)| &c.peer == peer)
        else {
            return false;
        };
        if item.snapshot.epoch != epoch || !item.current(&self.remote) {
            return false;
        }
        let shown = self.sidebar_rows.iter().any(|r| {
            matches!(r, Row::Session {source, session: id, ..} if *source == i + 1 && id == session)
        });
        let adjacent = |direction| {
            self.adjacent_target(direction, false, cx)
                .is_some_and(|(source, id)| source == i + 1 && id == session)
        };
        // Projects keyboard navigation also crosses folded and paged shelves.
        shown || adjacent(0) || (!self.activity && (adjacent(-1) || adjacent(1)))
    }

    fn project_owner(&self, peer: &Peer, epoch: &str, project: &str) -> Option<&ActivityComputer> {
        let computers = &self.sidebar_state.computers;
        if self.activity
            || !computers.active
            || !peer.permits(bytebite_code_contracts::RemoteScope::Operate)
        {
            return None;
        }
        self.sidebar_rows.iter().find_map(|row| {
            let Row::Heading {
                source,
                project: Some(id),
                ..
            } = row
            else {
                return None;
            };
            let owner = computers.source(*source)?;
            (id == project
                && &owner.peer == peer
                && owner.snapshot.epoch == epoch
                && owner.current(&self.remote))
            .then_some(owner)
        })
    }

    pub(in crate::desktop) fn listed_project(
        &self,
        peer: &Peer,
        start: &crate::peer::ProjectStart,
    ) -> bool {
        self.project_owner(peer, &start.epoch, &start.project)
            .is_some_and(|owner| start.listed(&owner.snapshot))
    }

    pub(super) fn open_peer_project(
        &mut self,
        peer: &Peer,
        epoch: &str,
        project: &str,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(owner) = self.project_owner(peer, epoch, project) else {
            self.services
                .notices
                .show("This remote project is no longer available.".into(), cx);
            cx.notify();
            return;
        };
        let start = match self.sidebar_state.project_starts.target(owner, project) {
            Ok(start) => start,
            Err(message) => {
                self.services.notices.show(message.into(), cx);
                cx.notify();
                return;
            }
        };
        self.open_peer_at(
            peer.clone(),
            owner.label.clone(),
            Some(super::super::surfaces::Listed::Project(start)),
            window,
            cx,
        );
    }

    pub(super) fn open_listed_peer(
        &mut self,
        peer: &Peer,
        epoch: &str,
        session: &str,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.listed_peer(peer, epoch, session, cx) {
            self.services
                .notices
                .show("This remote session is no longer available.".into(), cx);
            cx.notify();
            return;
        }
        if let Some(owner) = self
            .sidebar_state
            .computers
            .items
            .iter()
            .find(|c| &c.peer == peer)
        {
            self.open_peer_at(
                peer.clone(),
                owner.label.clone(),
                Some(super::super::surfaces::Listed::Active {
                    epoch: epoch.to_owned(),
                    session: session.to_owned(),
                }),
                window,
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Computers, peer_archives_settled};

    fn linked(host: &str) -> crate::remote::Status {
        use serde_json::{from_value, json};
        crate::remote::Status {
                host: from_value(json!({
                    "mode":"off","grants":[],"connected":[],"devices":[],"pending":[],
                    "activity":[],"pendingRevocations":0
                })).unwrap(),
                client: from_value(json!({
                    "available":true,"origin":"server","clientId":"client",
                    "connections":[{"hostId":host,"grantId":host,"connected":true,"ended":false,"cursor":""}],
                    "snapshot":{
                        "accountId":"account","username":"user","language":"en","theme":"system",
                        "version":1,"leaseUntilMs":1,"pending":[],
                        "devices":[{"endpointId":"client","role":"client","label":"Here","online":true,"suspended":false,"lastSeenMs":0},{"endpointId":host,"role":"host","label":"Remote","online":true,
                            "suspended":false,"lastSeenMs":0}],
                        "bindings":[{"hostId":host,"clientId":"client","requestId":host,
                            "active":true,"scopes":["read"]}]
                    }
                })).unwrap(),
            }
    }

    fn owner(host: &str, at: i64) -> super::ActivityComputer {
        use super::ActivityComputer;
        use crate::activity::state::ReadTimes;
        use serde_json::{from_value, json};

        let status = linked(host);
        let peer = status.devices().into_iter().find_map(|d| d.peer).unwrap();
        let snapshot: super::Snapshot = from_value(json!({
                "epoch":"store","sequence":10,"providerUpdates":{"checksEnabled":false,"entries":[]},
                "projects":[],"sessions":[{
                    "id":"same", "title":"Session","workspace":"test","provider":"test","providerInstance":"test",
                    "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"completed",
                    "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
                }]
            })).unwrap();
        let mut old = snapshot.clone();
        old.sessions[0].unread = true;
        let mut reads = ReadTimes::default();
        reads.reconcile(&old, &snapshot, at);
        ActivityComputer {
            peer,
            label: host.into(),
            laptop: false,
            snapshot,
            reads,
        }
    }

    #[test]
    fn projects_keep_folded_shelves_and_identical_session_ids_on_their_own_computer() {
        use super::super::{Row, list_rows};
        let mut empty = owner("empty", 0);
        empty.snapshot.sessions.clear();
        let local = empty.snapshot.clone();
        let folder = |host| {
            let mut computer = owner(host, 0);
            computer.snapshot.sessions[0].project_id = Some("shared".into());
            computer
                .snapshot
                .projects
                .push(bytebite_code_contracts::Project {
                    id: "shared".into(),
                    name: "Folder".into(),
                    root: "Folder".into(),
                    pinned: false,
                    position: 0,
                });
            computer
        };
        let visit = Computers {
            items: vec![folder("A"), empty, folder("B")],
            ..Default::default()
        };
        let list = |collapsed| {
            list_rows(
                visit.project_sections(&local, None),
                false,
                "compact",
                None,
                None,
                &collapsed,
                &Default::default(),
            )
        };
        let rows = list(Default::default());
        let devices = rows
            .iter()
            .filter_map(|r| match r {
                Row::Computer { source } => Some(*source),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(devices, [0, 1, 3]);
        assert!(matches!(&rows[1], Row::Projects { source: 0 }));
        assert!(matches!(
            &rows[2],
            Row::Heading {
                source: 0,
                count: 0,
                ..
            }
        ));
        let first = rows
            .iter()
            .find_map(|r| match r {
                Row::Heading { source: 1, key, .. } => Some(key.clone()),
                _ => None,
            })
            .unwrap();
        let folded = list([first].into());
        let sessions = folded
            .iter()
            .filter_map(|r| match r {
                Row::Session {
                    source, session, ..
                } => Some((*source, session.as_str())),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(sessions, [(3, "same")]);
    }

    #[test]
    fn hiding_and_visiting_a_peer_preserves_both_computers_read_deadlines() {
        use crate::activity::state::SessionState;

        let now = chrono::Utc::now().timestamp_millis();
        let mut visit = Computers {
            active: true,
            items: vec![owner("A", now), owner("B", now - 5_000)],
            ..Default::default()
        };
        let mut a = owner("A", 0);
        let mut b = owner("B", 0);
        assert!(visit.reset(false));
        assert!(visit.items.is_empty());
        let incoming = visit.take_reads(&a.peer).unwrap();
        // Repeated hidden paints and an immediate exit before the first overview.
        visit.reset(false);
        visit.park(incoming);
        visit.reset(true);
        b.resume_reads(visit.take_reads(&b.peer).unwrap());
        a.resume_reads(visit.take_reads(&a.peer).unwrap());
        assert_eq!(
            a.reads.expiry(&a.snapshot.sessions[0], SessionState::Done),
            Some(now + 30_000)
        );
        assert_eq!(
            b.reads.expiry(&b.snapshot.sessions[0], SessionState::Done),
            Some(now + 25_000)
        );
    }

    #[test]
    fn visible_activity_ignores_queued_grants_then_wakes_once_after_sign_in() {
        let mut visit = Computers {
            active: true,
            ..Default::default()
        };
        let first = crate::remote::Directory::read(&linked("A").client, None).unwrap();
        let second = crate::remote::Directory::read(&linked("B").client, None).unwrap();
        let a = first.read_access();
        let b = second.read_access();
        let grant = b.keys().next().unwrap();
        assert!(!grant.retained_by(&first));
        let mut both = a.clone();
        both.insert(grant.clone(), false);
        assert!(visit.should_wake(a.clone(), false));
        visit.reset(visit.active);
        assert!(visit.active);
        assert!(!visit.should_wake(a.clone(), true));
        assert!(visit.should_wake(a.clone(), false));
        assert!(!visit.should_wake(a.clone(), false));
        // A stays connected throughout B's approval, dial and removal.
        assert!(visit.should_wake(both.clone(), false));
        assert!(!visit.should_wake(both.clone(), false));
        both.extend(b);
        assert!(visit.should_wake(both, false));
        assert!(!visit.should_wake(a, false));
    }
    #[test]
    fn retained_archive_sections_settle_while_hidden() {
        // A hidden sidebar keeps the paused prefix while visiting an open tray.
        assert!(peer_archives_settled(false, true, true, true));
        assert!(peer_archives_settled(false, true, true, false));
        // Without that preserved visit or a tray, absence is required.
        assert!(!peer_archives_settled(false, true, false, true));
        assert!(peer_archives_settled(false, true, false, false));
        assert!(!peer_archives_settled(false, false, true, true));
        assert!(peer_archives_settled(false, false, true, false));
        // A visible open tray needs its sections loaded; no tray drops them.
        assert!(peer_archives_settled(true, true, false, true));
        assert!(!peer_archives_settled(true, true, false, false));
        assert!(peer_archives_settled(true, false, false, false));
        assert!(!peer_archives_settled(true, false, false, true));
    }
}
