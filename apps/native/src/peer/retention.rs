//! Local, per-window retention only. Attachment bytes never cross an epoch,
//! grant, draft kind, session or batch. Never evict another draft on intake.
use super::*;
use crate::remote::Draft;

struct Saved {
    parked: Uuid,
    key: DraftKey,
    draft: Draft,
    files: attachments::DraftFiles,
    unsaved: Option<&'static str>,
}

#[derive(Default)]
pub struct Retained {
    drafts: Vec<Saved>,
    edits: Vec<(DraftKey, queue::SavedEdit)>,
    pub(super) questions: requests::Drafts,
}

/// One record per fully parked owner. Desktop supplies all live reservations
/// (even empty readers) at admission and again after every prompt.
#[derive(Default)]
pub struct Parked(Vec<Visit>);

struct Visit {
    review: Review,
    work: Retained,
}

// Re-parking even the same owner and epoch invalidates an outstanding choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    id: Uuid,
    pub label: String,
}

impl Review {
    // The prompt names a computer. A unique visit ID alone cannot tell
    // the user which of two similarly named computers would lose work.
    fn name(label: &str) -> String {
        label
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }

    pub fn identifiable(&self, visits: &[Self]) -> bool {
        let name = Self::name(&self.label);
        !name.is_empty()
            && !self.label.chars().any(char::is_control)
            && visits
                .iter()
                .all(|other| other.id == self.id || Self::name(&other.label) != name)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Switch {
    // Transfer through the live reader, never offer its data for discard.
    Mounted,
    Conflict(Review),
    Full(Vec<Review>),
}

impl Parked {
    const LIMIT: usize = 4;

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Only the last reader parks. If the outgoing work conflicts, keep
    /// it with the caller until the owner can be reconciled.
    #[must_use]
    pub fn put(&mut self, label: String, work: &mut Retained) -> bool {
        let Some(key) = work.key() else {
            return true;
        };
        if self.0.len() >= Self::LIMIT
            || self.0.iter().any(|visit| {
                visit
                    .work
                    .key()
                    .is_some_and(|k| k.peer.same_draft_owner(&key.peer))
            })
        {
            return false;
        }
        self.0.push(Visit {
            review: Review {
                id: Uuid::new_v4(),
                label,
            },
            work: std::mem::take(work),
        });
        true
    }

    pub fn reconcile(&mut self, directory: &crate::remote::Directory) {
        self.0.retain(|visit| {
            visit
                .work
                .key()
                .is_some_and(|key| directory.retains_read_grant(&key.peer))
        });
    }

    fn plan(
        &self,
        peer: &Peer,
        epoch: Option<&str>,
        live: &[(Peer, String)],
    ) -> Result<Option<usize>, Switch> {
        if live.iter().any(|(p, _)| p.same_draft_owner(peer)) {
            return Err(Switch::Mounted);
        }
        for (index, visit) in self.0.iter().enumerate() {
            let Some(key) = visit.work.key() else {
                continue;
            };
            if key.peer.same_draft_owner(peer) {
                if &key.peer == peer && epoch == Some(key.epoch.as_str()) {
                    return Ok(Some(index));
                }
                return Err(Switch::Conflict(visit.review.clone()));
            }
        }
        let mut owners: Vec<&Peer> = self
            .0
            .iter()
            .filter_map(|v| v.work.key().map(|key| &key.peer))
            .collect();
        for (reader, _) in live {
            if !owners.iter().any(|p| p.same_draft_owner(reader)) {
                owners.push(reader);
            }
        }
        if owners.len() >= Self::LIMIT {
            let choices = self
                .0
                .iter()
                .filter(|v| {
                    v.work.key().is_some_and(|key| {
                        live.iter().all(|(p, name)| {
                            !p.same_draft_owner(&key.peer)
                                && Review::name(name) != Review::name(&v.review.label)
                        })
                    })
                })
                .map(|v| v.review.clone())
                .collect();
            return Err(Switch::Full(choices));
        }
        Ok(None)
    }

    /// Check the complete transition without taking any work or detaching
    /// the current editor. A dirty outgoing reader keeps its reservation.
    pub fn can_resume<'a>(
        &self,
        peer: &Peer,
        epoch: Option<&str>,
        readers: impl Iterator<Item = (bool, &'a PeerView)>,
        cx: &App,
    ) -> bool {
        let mut reserved = Vec::new();
        for (leaving, reader) in readers {
            if leaving && reader.peer.same_draft_owner(peer) {
                if &reader.peer != peer || reader.work_epoch() != epoch {
                    return false;
                }
            } else if !leaving || reader.has_volatile_work(cx) {
                reserved.push(reader.reservation());
            }
        }
        self.plan(peer, epoch, &reserved).is_ok()
    }

    pub fn pending(&self, peer: &Peer, live: &[(Peer, String)]) -> Option<Switch> {
        self.plan(peer, None, live).err()
    }

    pub fn review(&self, peer: &Peer, epoch: &str, live: &[(Peer, String)]) -> Option<Switch> {
        self.plan(peer, Some(epoch), live).err()
    }

    pub fn take_for_epoch(
        &mut self,
        peer: &Peer,
        epoch: Option<&str>,
        live: &[(Peer, String)],
    ) -> Result<Retained, Switch> {
        Ok(self
            .plan(peer, epoch, live)?
            .map(|i| self.0.swap_remove(i).work)
            .unwrap_or_default())
    }

    /// Consume a decision once, after the live directory has been reconciled.
    /// A changed set of visits invalidates a pending confirmation.
    pub fn resolve(
        &mut self,
        peer: &Peer,
        epoch: &str,
        original: &Switch,
        choice: Option<&Review>,
        live: &[(Peer, String)],
    ) -> Option<Retained> {
        if self.pending(peer, live).as_ref() != Some(original) {
            return None;
        }
        match choice {
            None => self.take_for_epoch(peer, Some(epoch), live).ok(),
            Some(visit) if self.discard(peer, epoch, visit, live) => Some(Retained::default()),
            _ => None,
        }
    }

    fn discard(
        &mut self,
        peer: &Peer,
        epoch: &str,
        chosen: &Review,
        live: &[(Peer, String)],
    ) -> bool {
        let Some(reason) = self.review(peer, epoch, live) else {
            return false;
        };
        let allowed = match reason {
            Switch::Mounted => false,
            Switch::Conflict(old) => &old == chosen,
            Switch::Full(visits) => visits.contains(chosen) && chosen.identifiable(&visits),
        };
        if !allowed {
            return false;
        }
        let Some(i) = self.0.iter().position(|v| &v.review == chosen) else {
            return false;
        };
        self.0.swap_remove(i);
        true
    }

    #[cfg(test)]
    fn usage(&self) -> (usize, usize) {
        self.0
            .iter()
            .map(|visit| visit.work.usage())
            .fold((0, 0), |(n, bytes), (m, size)| (n + m, bytes + size))
    }
}

// Immutable while parked. Remounting and parking even identical data
// creates a new identity, invalidating a review of the previous copy.
pub(super) struct LocalItem<'a> {
    pub id: Uuid,
    pub key: &'a DraftKey,
    pub work: LocalWork<'a>,
}

pub(super) enum LocalWork<'a> {
    Files(&'a [attachments::Attachment]),
    Queue(&'a SharedString),
}

impl Saved {
    fn removable(&self) -> bool {
        self.draft.pending.is_none() && !self.files.is_empty()
    }
}

impl Retained {
    pub(super) fn local_items(&self) -> impl Iterator<Item = LocalItem<'_>> {
        self.drafts
            .iter()
            .filter(|s| s.removable())
            .map(|s| LocalItem {
                id: s.parked,
                key: &s.key,
                work: LocalWork::Files(&s.files),
            })
            .chain(self.edits.iter().map(|(key, edit)| LocalItem {
                id: edit.parked,
                key,
                work: LocalWork::Queue(&edit.text),
            }))
    }

    // Never touch persistent drafts, receipts, or the host queue. A failed
    // save still owns its text and missing-file marker after releasing bytes.
    pub(super) fn remove_local(&mut self, key: &DraftKey, id: Uuid) -> bool {
        if let Some(i) = self
            .drafts
            .iter()
            .position(|s| &s.key == key && s.parked == id && s.removable())
        {
            if self.drafts[i].unsaved.is_some() {
                self.drafts[i].files.clear();
            } else {
                self.drafts.swap_remove(i);
            }
            return true;
        }
        if let Some(i) = self
            .edits
            .iter()
            .position(|(k, edit)| k == key && edit.parked == id)
        {
            self.edits.swap_remove(i);
            return true;
        }
        false
    }

    // All drafts, questions and queue edits in one visit have the same owner.
    pub(super) fn key(&self) -> Option<&DraftKey> {
        self.drafts
            .first()
            .map(|d| &d.key)
            .or_else(|| self.edits.first().map(|(k, _)| k))
            .or_else(|| self.questions.key())
    }

    fn keys(&self) -> impl Iterator<Item = &DraftKey> {
        self.questions
            .keys()
            .chain(self.edits.iter().map(|(key, _)| key))
            .chain(self.drafts.iter().map(|saved| &saved.key))
    }

    // Session ownership includes the project-start draft and every held
    // intent. Never split by draft kind or move just the visible editor.
    pub(super) fn take_session(&mut self, peer: &Peer, epoch: &str, session: &str) -> Option<Self> {
        (!session.is_empty() && self.belongs_to(peer, epoch)).then(|| self.detach_session(session))
    }

    pub(super) fn belongs_to(&self, peer: &Peer, epoch: &str) -> bool {
        !epoch.is_empty()
            && self
                .keys()
                .all(|key| &key.peer == peer && key.epoch == epoch)
    }

    pub(super) fn detach_session(&mut self, session: &str) -> Self {
        Self {
            drafts: self
                .drafts
                .extract_if(.., |d| d.key.session == session)
                .collect(),
            edits: self
                .edits
                .extract_if(.., |(key, _)| key.session == session)
                .collect(),
            questions: self.questions.take_session(session),
        }
    }

    pub(super) fn merge(&mut self, peer: &Peer, epoch: &str, incoming: &mut Self) -> bool {
        if !self.belongs_to(peer, epoch)
            || !incoming.belongs_to(peer, epoch)
            || incoming
                .keys()
                .any(|key| self.keys().any(|k| k.session == key.session))
        {
            return false;
        }
        self.append(incoming);
        true
    }

    pub(super) fn append(&mut self, incoming: &mut Self) {
        self.drafts.append(&mut incoming.drafts);
        self.edits.append(&mut incoming.edits);
        self.questions.append(&mut incoming.questions);
    }

    pub(super) fn protected_sessions(
        &self,
        peer: &Peer,
        epoch: &str,
        selected: Option<&str>,
    ) -> Vec<String> {
        selected
            .into_iter()
            .chain(
                self.keys()
                    .filter(|key| &key.peer == peer && key.epoch == epoch)
                    .map(|key| key.session.as_str()),
            )
            .map(str::to_owned)
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.key().is_none()
    }

    pub fn reconcile(&mut self, directory: &crate::remote::Directory) {
        if self
            .key()
            .is_some_and(|key| !directory.retains_read_grant(&key.peer))
        {
            *self = Self::default();
        }
    }

    pub(super) fn has_unsaved(&self, key: &DraftKey) -> bool {
        self.drafts
            .iter()
            .any(|d| &d.key == key && d.unsaved.is_some())
    }

    pub(super) fn has_start(&self, key: &DraftKey) -> bool {
        let start = DraftKey {
            starting: true,
            ..key.clone()
        };
        self.drafts.iter().any(|d| d.key == start)
    }
    #[cfg(test)]
    pub(super) fn usage(&self) -> (usize, usize) {
        self.drafts
            .iter()
            .flat_map(|d| d.files.iter())
            .fold((0, 0), |(n, total), file| (n + 1, total + file.bytes.len()))
    }

    pub(super) fn recover(
        &mut self,
        key: &DraftKey,
        stored: Result<Draft, &'static str>,
    ) -> Result<(Draft, Option<attachments::DraftFiles>, Option<&'static str>), &'static str> {
        let index = self.drafts.iter().position(|s| {
            s.key == *key
                && (s.unsaved.is_some()
                    || stored
                        .as_ref()
                        .is_ok_and(|d| d.attachment_set == s.draft.attachment_set))
        });
        if let Some(index) = index {
            let saved = self.drafts.swap_remove(index);
            if saved.unsaved.is_some() {
                return Ok((saved.draft, Some(saved.files), saved.unsaved));
            }
            return Ok((stored?, Some(saved.files), None));
        }
        Ok((stored?, None, None))
    }

    pub(super) fn has_held_files(&self, key: &DraftKey, intent: &str) -> bool {
        self.drafts.iter().any(|saved| {
            &saved.key == key
                && saved.draft.pending.as_deref() == Some(intent)
                && saved.unsaved.is_none()
                && !saved.files.is_empty()
        })
    }

    // Only release local copies when the durable, read-only row owns the
    // message. Never clear an unsaved revision or another attachment batch.
    pub(super) fn release_held_files(&mut self, key: &DraftKey, intent: &str) {
        self.drafts.retain(|saved| {
            &saved.key != key
                || saved.draft.pending.as_deref() != Some(intent)
                || saved.unsaved.is_some()
        });
    }

    pub(super) fn accepted(&mut self, key: &DraftKey, intent: &str) {
        self.drafts
            .retain(|s| s.key != *key || s.draft.pending.as_deref() != Some(intent));
    }
}

impl PeerView {
    pub fn reservation(&self) -> (Peer, String) {
        (self.peer.clone(), self.label.clone())
    }

    pub(super) fn owns_editor(&self, session: &str) -> bool {
        self.selected.as_deref() == Some(session)
            || self
                .session
                .as_ref()
                .is_some_and(|s| s.control.session_id == session)
            || self
                .composer
                .as_ref()
                .is_some_and(|c| c.key.session == session)
    }

    // Desktop checks all mounted siblings before this synchronous handoff.
    pub(super) fn take_session_work(
        &mut self,
        peer: &Peer,
        epoch: &str,
        session: &str,
        cx: &mut Context<Self>,
    ) -> Option<Retained> {
        if &self.peer != peer
            || self.disconnected
            || !self.remote.readable(peer)
            || self.snapshot.as_ref().is_none_or(|s| s.epoch != epoch)
            || self.owns_editor(session)
            || self.sending
            || self.local_work.checking()
        {
            return None;
        }
        let work = self.retained.take_session(peer, epoch, session)?;
        if !work.is_empty() {
            self.changed_work(cx);
        }
        Some(work)
    }

    fn work_epoch(&self) -> Option<&str> {
        self.snapshot
            .as_ref()
            .map(|s| s.epoch.as_str())
            .or(self.reconnect_epoch.as_deref())
    }

    /// Does not expose an editor or authorize a host action. Offline return
    /// is safe only to a sibling still bound to the original store.
    #[must_use]
    fn accept_work(&mut self, work: &mut Retained, cx: &mut Context<Self>) -> bool {
        if work.is_empty() {
            return true;
        }
        let Some(epoch) = self
            .snapshot
            .as_ref()
            .map(|s| s.epoch.as_str())
            .or(self.reconnect_epoch.as_deref())
        else {
            return false;
        };
        if self.sending
            || self.local_work.checking()
            || work.keys().any(|key| self.owns_editor(&key.session))
            || !self.retained.merge(&self.peer, epoch, work)
        {
            return false;
        }
        self.changed_work(cx);
        true
    }

    fn changed_work(&mut self, cx: &mut Context<Self>) {
        self.local_work.close();
        self.deliveries = None;
        self.refresh_local_work();
        cx.notify();
    }

    pub fn has_volatile_work(&self, cx: &App) -> bool {
        !self.retained.is_empty()
            || self.edit.is_some()
            || self.questions.values().any(|form| form.edited(cx))
            || self
                .composer
                .as_ref()
                .is_some_and(|c| !c.attachments.is_empty() || c.unsaved.is_some())
    }

    pub fn can_park(&self, cx: &App) -> bool {
        self.can_close(cx) && !self.local_work.checking()
    }

    /// The caller must keep this reader mounted on failure. Preserve its
    /// detached work even if the destination changed during tab reordering.
    #[must_use]
    pub fn park_into(
        &mut self,
        parked: &mut Parked,
        sibling: Option<&Entity<Self>>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_park(cx) || sibling.is_some_and(|other| other.entity_id() == cx.entity_id()) {
            return false;
        }
        if let Some(other) = sibling {
            let reader = other.read(cx);
            if !self.linked_to(other)
                || !reader.linked_to(&cx.entity())
                || reader.peer != self.peer
                || !reader.can_bind_sibling(None)
                || self.work_epoch() != reader.work_epoch()
                || self
                    .selected
                    .as_deref()
                    .is_some_and(|id| reader.owns_editor(id))
            {
                return false;
            }
        }
        let (label, mut work) = self.leave(cx);
        let moved = match sibling {
            Some(other) => other.update(cx, |reader, cx| {
                if !reader.accept_work(&mut work, cx) {
                    return false;
                }
                reader.install_sibling(None, cx);
                true
            }),
            None => parked.put(label, &mut work),
        };
        if moved {
            self.sibling = None;
        } else {
            self.retained = work;
            self.changed_work(cx);
            self.reload(None, cx);
        }
        moved
    }

    fn leave(&mut self, cx: &mut Context<Self>) -> (String, Retained) {
        self.clear_reader(cx);
        // The notification may have arrived while this reader was active.
        if let Some(directory) = self.remote.grant_changes().borrow().as_ref() {
            self.retained.reconcile(directory);
        }
        (self.label.clone(), std::mem::take(&mut self.retained))
    }

    pub(super) fn park_composer(&mut self) {
        if let Some(c) = self.composer.take()
            && (!c.attachments.is_empty() || c.unsaved.is_some())
        {
            self.retained.drafts.push(Saved {
                parked: Uuid::new_v4(),
                key: c.key,
                draft: c.draft,
                files: c.attachments,
                unsaved: c.unsaved,
            });
        }
    }

    pub(super) fn park_edit(&mut self, cx: &App) {
        if let Some(mut key) = self.draft_key()
            && let Some(edit) = self.edit.take()
        {
            key.starting = false;
            self.retained.edits.push((key, edit.save(cx)));
        }
    }

    pub(super) fn restore_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.retained.edits.is_empty()
            || self.edit.is_some()
            || self.archived
            || !self.peer.manage()
        {
            return;
        }
        if let Some(mut key) = self.draft_key() {
            key.starting = false;
            if let Some(i) = self.retained.edits.iter().position(|(k, _)| k == &key) {
                self.edit = Some(self.retained.edits.swap_remove(i).1.mount(window, cx));
            }
        }
    }
}

#[cfg(test)]
pub(in crate::peer) mod tests {
    use super::{
        Draft, DraftKey, Palette, Parked, PeerView, Remote, Retained, Saved, Switch, Uuid,
        attachments::Attachment, queue::SavedEdit,
    };

    fn parked(unsaved: Option<&'static str>) -> Saved {
        let mut files = super::attachments::WindowBudget::default().empty();
        files
            .adopt(vec![Attachment {
                name: "pasted.png".into(),
                bytes: vec![1, 2, 3].into(),
            }])
            .unwrap();
        Saved {
            parked: Uuid::new_v4(),
            key: DraftKey::test_key(),
            draft: Draft {
                text: "local revision".into(),
                attachment_set: Some("batch".into()),
                ..Default::default()
            },
            files,
            unsaved,
        }
    }

    pub(in crate::peer) fn status(
        account: &str,
        host: &str,
        grant: &str,
        scopes: &[&str],
    ) -> crate::remote::Status {
        use serde_json::{from_value, json};
        crate::remote::Status {
            host: from_value(json!({
                "mode":"off","grants":[],"connected":[],"devices":[],"pending":[],
                "activity":[],"pendingRevocations":0
            })).unwrap(),
            client: from_value(json!({
                "available":true,"clientId":"client",
                "connections":[{"hostId":host,"grantId":grant,"connected":true,"ended":false,"cursor":""}],
                "snapshot":{
                    "accountId":account,"username":"user","language":"en","theme":"system",
                    "version":1,"leaseUntilMs":1,"pending":[],
                    "devices":[{"endpointId":host,"role":"host","label":"Remote","online":true,
                        "suspended":false,"lastSeenMs":0},{"endpointId":"client","role":"client",
                        "label":"Here","online":true,"suspended":false,"lastSeenMs":0}],
                    "bindings":[{"hostId":host,"clientId":"client","requestId":grant,
                        "active":true,"scopes":scopes}]
                }
            })).unwrap(),
        }
    }

    pub(in crate::peer) fn connected_peer(
        account: &str,
        host: &str,
        grant: &str,
        scopes: &[&str],
    ) -> super::Peer {
        status(account, host, grant, scopes)
            .devices()
            .pop()
            .unwrap()
            .peer
            .unwrap()
    }

    #[test]
    fn parked_files_survive_an_inactive_lease_but_not_a_scope_change_or_removal() {
        use crate::remote::Directory;
        let mut status = status("account", "host", "grant", &["read", "operate"]);
        status.client.origin = Some("server".into());
        let peer = status.devices().pop().unwrap().peer.unwrap();
        let mut window = Retained::default();
        for remove in [false, true] {
            let mut saved = parked(Some("disk full"));
            saved.key.peer = peer.clone();
            window.drafts.push(saved);
            let mut client = status.client.clone();
            client.snapshot.as_mut().unwrap().bindings[0].active = false;
            let offline = Directory::read(&client, None).unwrap();
            window.reconcile(&offline);
            assert_eq!(window.usage(), (1, 3));
            let bindings = &mut client.snapshot.as_mut().unwrap().bindings;
            if remove {
                bindings.clear();
            } else {
                bindings[0].scopes.pop();
            }
            window.reconcile(&Directory::read(&client, Some(&offline)).unwrap());
            assert!(window.is_empty());
        }
    }

    #[test]
    fn removing_one_grant_keeps_the_other_owners_work_even_while_offline() {
        use crate::remote::Directory;
        let mut window = Parked::default();
        let mut current = status("account", "B", "B", &["read", "operate"]);
        current.client.origin = Some("server".into());
        for host in ["A", "B"] {
            let mut owner = status("account", host, host, &["read", "operate"]);
            owner.client.origin = Some("server".into());
            let mut visit = saved_visit(host);
            visit.drafts[0].key.peer = owner.devices().pop().unwrap().peer.unwrap();
            assert!(window.put(host.into(), &mut visit));
        }
        let peer = current.devices().pop().unwrap().peer.unwrap();
        current.client.snapshot.as_mut().unwrap().bindings[0].active = false;
        window.reconcile(&Directory::read(&current.client, None).unwrap());
        assert_eq!(window.usage(), (1, 3));
        let mut visit = window.take_for_epoch(&peer, Some("old"), &[]).unwrap();
        assert_eq!(visit.drafts[0].draft.text, "B");
        assert!(window.put("B".into(), &mut visit));
        current.client.snapshot.as_mut().unwrap().account_id = "other".into();
        window.reconcile(&Directory::read(&current.client, None).unwrap());
        assert!(window.is_empty());
    }

    fn saved_visit(host: &str) -> Retained {
        let mut visit = Retained::default();
        let mut draft = parked(Some("disk full"));
        draft.key.peer = connected_peer("account", host, host, &["read", "operate"]);
        draft.draft.text = host.into();
        visit.drafts.push(draft);
        visit
    }

    #[test]
    fn a_full_window_can_resume_each_owner_without_losing_unsaved_work() {
        let mut window = Parked::default();
        let peer = |id: &str| connected_peer("account", id, id, &["read", "operate"]);
        for host in ["A", "B", "C", "D"] {
            assert!(
                window
                    .take_for_epoch(&peer(host), None, &[])
                    .unwrap()
                    .is_empty()
            );
            assert!(window.put(host.into(), &mut saved_visit(host)));
        }
        assert!(matches!(
            window.take_for_epoch(&peer("E"), None, &[]),
            Err(Switch::Full(_))
        ));
        assert_eq!(window.usage(), (4, 12));
        for host in ["D", "A", "C", "B"] {
            let mut visit = window
                .take_for_epoch(&peer(host), Some("old"), &[])
                .unwrap();
            let key = DraftKey {
                peer: peer(host),
                ..DraftKey::test_key()
            };
            let (draft, files, error) = visit.recover(&key, Err("disk full")).unwrap();
            assert_eq!(draft.text, host);
            assert_eq!(files.unwrap()[0].bytes.as_slice(), &[1, 2, 3]);
            assert_eq!(error, Some("disk full"));
            assert!(window.put(host.into(), &mut visit));
        }
        assert!(window.is_empty());
    }

    #[test]
    fn live_reservations_count_distinct_owners_and_never_become_discard_choices() {
        let peer = |id: &str| connected_peer("account", id, id, &["read", "operate"]);
        let mut window = Parked::default();
        assert!(window.put("C".into(), &mut saved_visit("C")));
        let mut live = vec![
            (peer("A"), "A".into()),
            (peer("A"), "A".into()),
            (peer("B"), "B".into()),
        ];
        assert!(
            window
                .take_for_epoch(&peer("D"), Some("old"), &live)
                .is_ok()
        );
        live.push((peer("D"), "D".into()));
        let initial = window.pending(&peer("E"), &live).unwrap();
        let Switch::Full(choices) = &initial else {
            panic!()
        };
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].label, "C");
        assert_eq!(
            window.review(&peer("A"), "replacement", &live),
            Some(Switch::Mounted)
        );
        live.pop();
        assert!(
            window
                .resolve(&peer("E"), "old", &initial, choices.first(), &live)
                .is_none()
        );
        assert_eq!(window.usage(), (1, 3));
        let active_only = ["A", "B", "C", "D"].map(|id| (peer(id), id.to_owned()));
        assert_eq!(
            Parked::default().pending(&peer("E"), &active_only),
            Some(Switch::Full(vec![]))
        );
    }

    #[gpui::test]
    fn replacing_the_fourth_reader_cannot_strand_its_unsaved_work(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext;
        let peer = |id: &str| connected_peer("account", id, id, &["read", "operate"]);
        Remote::with_local_account(|remote| {
            // Release the GPUI entity before the fixture removes its open
            // SQLite files. Windows cannot unlink a live database handle.
            cx.update(|cx| {
                let mut window = Parked::default();
                for id in ["A", "B", "C"] {
                    assert!(window.put(id.into(), &mut saved_visit(id)));
                }
                let reader = cx.new(|cx| {
                    let mut view = PeerView::new(
                        remote,
                        peer("D"),
                        "D".into(),
                        Palette::new(false, false),
                        saved_visit("D"),
                        Default::default(),
                        cx,
                    );
                    view.lease = None;
                    view
                });
                reader.update(cx, |view, cx| {
                    let may_switch = |id, view: &PeerView| {
                        window.can_resume(&peer(id), Some("old"), [(true, view)].into_iter(), cx)
                    };
                    assert!(!may_switch("E", view));
                    assert!(may_switch("B", view));
                    assert!(may_switch("D", view));
                    assert_eq!(view.retained.usage(), (1, 3));
                    view.retained = Retained::default();
                    assert!(may_switch("E", view));
                });
            });
            cx.run_until_parked();
        });
    }

    #[test]
    fn sibling_transfer_is_whole_session_and_rejects_overlap_or_store_change() {
        let mut home = saved_visit("A");
        let original = home.key().unwrap().clone();
        let mut other = saved_visit("A");
        other.drafts[0].key.session = "other".into();
        let key = other.key().unwrap().clone();
        let mut start = parked(None);
        start.key = DraftKey {
            starting: true,
            ..key.clone()
        };
        start.draft.pending = Some("held".into());
        other.drafts.push(start);
        other.edits.push((
            key.clone(),
            SavedEdit::new("entry".into(), "old".into(), "private edit".into()),
        ));
        assert!(home.merge(&key.peer, "old", &mut other));
        assert!(other.is_empty());
        assert!(
            home.take_session(&key.peer, "replacement", "other")
                .is_none()
        );
        let mut borrowed = home.take_session(&key.peer, "old", "other").unwrap();
        assert_eq!(home.usage(), (1, 3));
        assert_eq!(borrowed.usage(), (2, 6));
        assert!(borrowed.has_start(&key));
        assert_eq!(&*borrowed.edits[0].1.text, "private edit");
        assert!(
            home.take_session(&key.peer, "old", "other")
                .unwrap()
                .is_empty()
        );
        assert!(!home.merge(&key.peer, "replacement", &mut borrowed));
        let stranger = connected_peer("other", "A", "A", &["read", "operate"]);
        assert!(!home.merge(&stranger, "old", &mut borrowed));
        let mut collision = saved_visit("A");
        collision.drafts[0].key = key.clone();
        assert!(!collision.merge(&key.peer, "old", &mut borrowed));
        assert_eq!(borrowed.usage(), (2, 6));
        assert!(home.merge(&key.peer, "old", &mut borrowed));
        assert!(borrowed.is_empty());
        assert_eq!(home.usage(), (3, 9));
        assert!(home.has_unsaved(&original));
    }

    #[test]
    fn changed_capabilities_or_store_need_consent_for_the_same_parked_work() {
        let mut window = Parked::default();
        assert!(window.put("A".into(), &mut saved_visit("A")));
        let mut route = status("account", "A", "A", &["read", "operate"]);
        let original = route.devices().pop().unwrap().peer.unwrap();
        route.client.connections[0].features = Some(vec!["catalog".into()]);
        let changed = route.devices().pop().unwrap().peer.unwrap();
        let Some(Switch::Conflict(choice)) = window.review(&changed, "old", &[]) else {
            panic!()
        };
        assert!(window.take_for_epoch(&original, None, &[]).is_err());
        assert!(!window.discard(&original, "old", &choice, &[]));
        let mut visit = window.take_for_epoch(&original, Some("old"), &[]).unwrap();
        assert_eq!(visit.usage(), (1, 3));
        assert!(window.put("A".into(), &mut visit));
        assert!(!window.discard(&changed, "old", &choice, &[]));
        let Some(Switch::Conflict(new)) = window.review(&original, "replacement", &[]) else {
            panic!()
        };
        assert!(window.discard(&original, "replacement", &new, &[]));
        assert!(window.is_empty());
    }

    #[test]
    fn only_the_confirmed_visit_frees_a_slot_and_only_while_full() {
        let mut window = Parked::default();
        for host in ["A", "B", "C", "D"] {
            assert!(window.put(host.into(), &mut saved_visit(host)));
        }
        // Two different machines can have the same name in a dialog.
        window.0[2].review.label = " a ".into();
        let next = connected_peer("account", "E", "E", &["read", "operate"]);
        let Some(Switch::Full(choices)) = window.review(&next, "new", &[]) else {
            panic!()
        };
        assert!(!window.discard(&next, "new", &choices[0], &[]));
        let b = choices.iter().find(|v| v.label == "B").unwrap();
        assert!(window.discard(&next, "new", b, &[]));
        assert!(!window.discard(&next, "new", &choices[0], &[]));
        assert_eq!(window.usage(), (3, 9));
        let removed = connected_peer("account", "B", "B", &["read", "operate"]);
        assert!(
            window
                .take_for_epoch(&removed, Some("old"), &[])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn retry_save_survives_a_failed_reload_without_leaking_into_another_draft() {
        let mut memory = Retained::default();
        let key = DraftKey::test_key();
        memory.drafts.push(parked(Some("locked")));
        for other in [
            DraftKey {
                starting: true,
                ..key.clone()
            },
            DraftKey {
                epoch: "replacement".into(),
                ..key.clone()
            },
            DraftKey {
                session: "other".into(),
                ..key.clone()
            },
        ] {
            assert!(memory.recover(&other, Err("locked")).is_err());
        }
        assert_eq!(memory.usage(), (1, 3));
        let (draft, files, retry) = memory.recover(&key, Err("locked")).unwrap();
        assert_eq!(draft.text, "local revision");
        assert_eq!(files.unwrap()[0].bytes.as_slice(), &[1, 2, 3]);
        assert_eq!(retry, Some("locked"));
        assert_eq!(memory.usage(), (0, 0));
    }

    #[test]
    fn removing_local_copies_preserves_failed_text_and_pending_batches() {
        let mut memory = Retained::default();
        let saved = parked(Some("disk full"));
        let key = saved.key.clone();
        let mut pending = parked(None);
        pending.draft.pending = Some("unconfirmed".into());
        let protected = pending.parked;
        memory.drafts.extend([pending, saved]);
        let id = memory.local_items().next().unwrap().id;
        assert!(!memory.remove_local(&key, protected));
        assert!(memory.remove_local(&key, id));
        assert!(!memory.remove_local(&key, id));
        assert_eq!(memory.usage(), (1, 3));
        assert!(memory.has_held_files(&key, "unconfirmed"));
        let (draft, files, error) = memory.recover(&key, Err("locked")).unwrap();
        assert!(files.unwrap().is_empty());
        assert_eq!(draft.text, "local revision");
        assert_eq!(draft.attachment_set.as_deref(), Some("batch"));
        assert_eq!(error, Some("disk full"));
    }

    #[test]
    fn a_review_cannot_release_another_owner_or_a_reparked_batch() {
        let mut memory = Retained::default();
        let saved = parked(None);
        let key = saved.key.clone();
        let id = saved.parked;
        memory.drafts.push(saved);
        let mut other = key.clone();
        other.peer = connected_peer("other", "host", "grant", &["read", "operate"]);
        assert!(!memory.remove_local(&other, id));
        let (draft, files, _) = memory.recover(&key, Ok(parked(None).draft)).unwrap();
        memory.drafts.push(Saved {
            draft,
            files: files.unwrap(),
            ..parked(None)
        });
        assert!(!memory.remove_local(&key, id));
        assert_eq!(memory.usage(), (1, 3));
        let current = memory.local_items().next().unwrap().id;
        assert!(memory.remove_local(&key, current));
        assert!(memory.is_empty());
    }

    #[test]
    fn discarding_one_queue_edit_preserves_replacements_and_message_files() {
        let mut memory = Retained::default();
        let draft = parked(None);
        let key = draft.key.clone();
        memory.drafts.push(draft);
        let edit = |text: &str| SavedEdit::new("entry".into(), "original".into(), text.into());
        let first = edit("private text");
        let old = first.parked;
        memory.edits.push((key.clone(), first));
        assert!(memory.remove_local(&key, old));
        memory.edits.push((key.clone(), edit("later text")));
        assert!(!memory.remove_local(&key, old));
        assert_eq!(&*memory.edits[0].1.text, "later text");
        assert_eq!(memory.usage(), (1, 3));
    }

    #[test]
    fn releasing_held_files_leaves_newer_work_and_unsaved_bytes_alone() {
        let mut memory = Retained::default();
        let mut held = parked(None);
        held.draft.pending = Some("held".into());
        let key = held.key.clone();
        memory.drafts.push(held);
        memory.drafts.push(parked(Some("locked")));
        assert!(memory.has_held_files(&key, "held"));
        memory.release_held_files(&key, "other");
        let other = DraftKey {
            starting: true,
            ..key.clone()
        };
        memory.release_held_files(&other, "held");
        assert_eq!(memory.usage(), (2, 6));
        memory.release_held_files(&key, "held");
        assert_eq!(memory.usage(), (1, 3));
        assert!(!memory.has_held_files(&key, "held"));
        assert!(memory.has_unsaved(&key));
    }

    #[test]
    fn parked_visits_keep_their_charge_until_the_exact_copies_are_released() {
        let budget = super::attachments::WindowBudget::default();
        let file = Attachment {
            name: "part.txt".into(),
            bytes: vec![1].into(),
        };
        let mut window = Parked::default();
        for host in ["A", "B"] {
            let mut visit = saved_visit(host);
            let saved = &mut visit.drafts[0];
            saved.files = budget.empty();
            saved.files.adopt(vec![file.clone(); 100]).unwrap();
            saved.unsaved = None;
            if host == "A" {
                saved.draft.pending = Some("one".into());
            }
            assert!(window.put(host.into(), &mut visit));
        }
        let mut other = budget.empty();
        let peer = |host| connected_peer("account", host, host, &["read", "operate"]);
        let mut a = window.take_for_epoch(&peer("A"), Some("old"), &[]).unwrap();
        let key = a.key().unwrap().clone();
        a.accepted(&key, "wrong");
        assert!(other.adopt(vec![file.clone()]).is_err());
        a.accepted(&key, "one");
        other.adopt(vec![file.clone(); 100]).unwrap();
        let mut b = window.take_for_epoch(&peer("B"), Some("old"), &[]).unwrap();
        let key = b.key().unwrap().clone();
        let (_, mounted, _) = b.recover(&key, Ok(parked(None).draft)).unwrap();
        let mut third = budget.empty();
        assert!(third.adopt(vec![file.clone()]).is_err());
        let saved = Saved {
            key: key.clone(),
            files: mounted.unwrap(),
            ..parked(None)
        };
        let id = saved.parked;
        b.drafts.push(saved);
        assert!(b.remove_local(&key, id));
        third.adopt(vec![file; 100]).unwrap();
    }

    #[test]
    fn set_aside_files_follow_only_the_original_batch_and_receipt() {
        let mut memory = Retained::default();
        let mut original = parked(None);
        original.draft.pending = Some("old".into());
        let key = original.key.clone();
        let draft = original.draft.clone();
        memory.drafts.push(original);
        let (_, files, _) = memory.recover(&key, Ok(Draft::default())).unwrap();
        assert!(files.is_none());
        memory.accepted(&key, "new");
        assert_eq!(memory.usage(), (1, 3));
        let (_, files, _) = memory.recover(&key, Ok(draft)).unwrap();
        assert_eq!(files.unwrap().len(), 1);
    }
}
