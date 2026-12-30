//! Two visible panes can share a grant, never an editable Session. A
//! synchronous handoff moves all local work before selection or rendering.
use super::*;

pub(super) struct Sibling {
    epoch: String,
    reader: WeakEntity<PeerView>,
}

impl PeerView {
    pub(super) fn sibling_epoch(&self) -> Option<&str> {
        self.sibling.as_ref().map(|link| link.epoch.as_str())
    }

    // Desktop preflights both readers, then binds/unbinds them synchronously.
    // Never reopen the whole grant while a receipt check can still publish.
    pub(super) fn can_bind_sibling(&self, epoch: Option<&str>) -> bool {
        !self.sending
            && !self.local_work.checking()
            && epoch.is_none_or(|epoch| {
                !epoch.is_empty()
                    && !self.disconnected
                    && self.sibling_epoch().is_none_or(|old| old == epoch)
                    && self.remote.readable(&self.peer)
                    && self
                        .snapshot
                        .as_ref()
                        .map(|s| s.epoch.as_str())
                        .or(self.reconnect_epoch.as_deref())
                        == Some(epoch)
                    && self
                        .retained
                        .key()
                        .is_none_or(|k| k.peer == self.peer && k.epoch == epoch)
            })
    }

    pub(super) fn linked_to(&self, other: &Entity<Self>) -> bool {
        self.sibling
            .as_ref()
            .is_some_and(|link| link.reader.entity_id() == other.entity_id())
    }

    pub(super) fn install_sibling(
        &mut self,
        link: Option<(&str, WeakEntity<Self>)>,
        cx: &mut Context<Self>,
    ) {
        self.sibling = link.map(|(epoch, reader)| Sibling {
            epoch: epoch.to_owned(),
            reader,
        });
        self.deliveries = None;
        self.local_work.close();
        cx.notify();
    }

    pub fn may_share(&self, peer: &Peer, target: &Destination) -> bool {
        let (Some(epoch), Some(session)) = (&target.epoch, &target.session) else {
            return false;
        };
        &self.peer == peer
            && !session.is_empty()
            && !self.owns_editor(session)
            && self.snapshot.as_ref().is_some_and(|s| &s.epoch == epoch)
            && self.can_bind_sibling(Some(epoch))
    }

    /// The incoming reader has only its checked route. No handling of a
    /// receipt or a file is possible until this update finishes.
    pub fn share_with(&mut self, owner: &Entity<Self>, cx: &mut Context<Self>) -> bool {
        let target = self.destination();
        let (Some(epoch), Some(session)) = (&target.epoch, &target.session) else {
            return false;
        };
        if self.sibling.is_some()
            || !self.retained.is_empty()
            || !self.can_bind_sibling(Some(epoch))
            || owner.entity_id() == cx.entity_id()
        {
            return false;
        }
        let incoming = cx.weak_entity();
        let Some(work) = owner.update(cx, |first, cx| {
            if first.sibling.is_some() || !first.may_share(&self.peer, &target) {
                return None;
            }
            let work = first.take_session_work(&self.peer, epoch, session, cx)?;
            // All checks and both assignments are synchronous. No pending
            // receipt can cross this handoff.
            first.install_sibling(Some((epoch, incoming)), cx);
            Some(work)
        }) else {
            return false;
        };
        self.retained = work;
        self.install_sibling(Some((epoch, owner.downgrade())), cx);
        true
    }

    /// Both panes can navigate independently. Never detach a parked batch
    /// from a busy sibling, or replace an editor that already owns its key.
    pub(super) fn claim_session(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        if self.selected.as_deref() == Some(id) {
            return true;
        }
        let Some(link) = &self.sibling else {
            return true;
        };
        let Some(other) = link.reader.upgrade() else {
            return false;
        };
        if !self.can_bind_sibling(Some(&link.epoch)) {
            return false;
        }
        let epoch = link.epoch.clone();
        let ok = other.update(cx, |reader, cx| {
            if reader.sibling_epoch() != Some(&epoch) || !reader.can_bind_sibling(Some(&epoch)) {
                return false;
            }
            let Some(mut work) = reader.take_session_work(&self.peer, &epoch, id, cx) else {
                return false;
            };
            if !self.retained.merge(&self.peer, &epoch, &mut work) {
                // Data came from this reader in the same update, so its
                // original Session slot is still available.
                reader.retained.append(&mut work);
                return false;
            }
            true
        });
        if !ok {
            self.notice = Some("This session is open or busy in the other pane.".into());
            cx.notify();
        }
        ok
    }
}
