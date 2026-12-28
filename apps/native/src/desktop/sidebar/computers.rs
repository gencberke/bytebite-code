//! One visible Activity list owns one lease and one reader per live peer.
//! Hiding the sidebar drops all tasks, including any pending transport reads.
use super::*;
use crate::peer::{ActivityComputer, ActivityInventory, ActivityLease, ActivitySource};
use crate::remote::Peer;
use bytebite_code_contracts::Snapshot;

#[derive(Default)]
pub(super) struct Computers {
    active: bool,
    suspended: bool,
    readable: bool,
    lease: Option<Task<()>>,
    watchers: HashMap<Peer, Task<()>>,
    pub(super) items: Vec<ActivityComputer>,
    pub(super) incomplete: bool,
}

impl Computers {
    pub(super) fn source(&self, source: usize) -> Option<&ActivityComputer> {
        self.items.get(source.checked_sub(1)?)
    }

    pub(super) fn inputs<'a>(
        &'a self,
        model: &'a Model,
    ) -> impl Iterator<Item = (&'a str, &'a Snapshot)> {
        std::iter::once(("local", &model.snapshot)).chain(
            self.items
                .iter()
                .map(|c| (c.peer.activity_id(), &c.snapshot)),
        )
    }
}

impl Desktop {
    pub(in crate::desktop) fn sync_activity_computers(&mut self, visible: bool, cx: &mut Cx) {
        let computers = &mut self.sidebar_state.computers;
        if visible == computers.active {
            return;
        }
        let had_rows = !computers.items.is_empty();
        *computers = Computers::default();
        if visible {
            computers.active = true;
            self.start_activity_lease(cx);
        }
        if had_rows {
            self.rebuild_sidebar();
        }
    }

    pub(in crate::desktop) fn suspend_activity_for_sign_out(&mut self, cx: &mut Cx) {
        let visible = self.sidebar_state.computers.active;
        self.sync_activity_computers(false, cx);
        // Do not let a pending pre-sign-out directory wake this visit.
        self.sidebar_state.computers.active = visible;
        self.sidebar_state.computers.suspended = visible;
        cx.notify();
    }

    fn start_activity_lease(&mut self, cx: &mut Cx) {
        let remote = self.remote.clone();
        self.sidebar_state.computers.lease = Some(cx.spawn(async move |this, cx| {
            let mut renewal = ActivityLease::new(&remote);
            loop {
                let inventory = ActivityInventory::read(remote.clone()).await;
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
        let computers = &mut self.sidebar_state.computers;
        let mut changed = computers.incomplete != inventory.incomplete;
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
        for source in inventory.sources {
            if computers.watchers.contains_key(&source.peer) {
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
            computers.watchers.insert(peer, task);
        }
        if changed {
            self.rebuild_sidebar();
            cx.notify();
        }
    }

    fn publish_activity(&mut self, source: &mut ActivitySource, cx: &mut Cx) -> bool {
        let computers = &mut self.sidebar_state.computers;
        if !computers.watchers.contains_key(&source.peer) {
            return false;
        }
        let keep = match source.publish(&self.remote, &mut computers.items) {
            Some(false) => return true,
            Some(true) => true,
            None => {
                computers.watchers.remove(&source.peer);
                computers.items.retain(|c| c.peer != source.peer);
                computers.incomplete = true;
                false
            }
        };
        self.rebuild_sidebar();
        cx.notify();
        keep
    }

    pub(in crate::desktop) fn check_activity_grants(
        &mut self,
        directory: &crate::remote::Directory,
        cx: &mut Cx,
    ) {
        let computers = &mut self.sidebar_state.computers;
        if !computers.active || computers.suspended {
            return;
        }
        let old = computers.watchers.len();
        computers.watchers.retain(|peer, _| directory.lists(peer));
        computers.items.retain(|item| directory.lists(&item.peer));
        let became_readable = !computers.readable && directory.has_readable();
        computers.readable = directory.has_readable();
        if !directory.has_bindings() {
            // Confirmed removal has no reason to run another status read.
            computers.lease = None;
        }
        let wake = became_readable && computers.lease.is_none();
        if computers.watchers.len() != old || (!directory.has_bindings() && computers.incomplete) {
            computers.incomplete = directory.has_bindings();
            self.rebuild_sidebar();
            cx.notify();
        }
        // An independently verified transition may wake an idle visit. A
        // publication from our own live lease never starts another one.
        if wake {
            self.start_activity_lease(cx);
        }
    }

    pub(in crate::desktop) fn listed_peer(&self, peer: &Peer, epoch: &str, session: &str) -> bool {
        let computers = &self.sidebar_state.computers;
        if !self.activity || !computers.active || self.peer.is_some() {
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
        shown
            || self
                .adjacent_target(0, false)
                .is_some_and(|(source, id)| source == i + 1 && id == session)
    }

    pub(super) fn open_listed_peer(
        &mut self,
        peer: &Peer,
        epoch: &str,
        session: &str,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.listed_peer(peer, epoch, session) {
            self.notice =
                Some("This remote session is no longer available. Refresh Activity.".into());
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
                Some((epoch.to_owned(), session.to_owned())),
                window,
                cx,
            );
        }
    }
}
