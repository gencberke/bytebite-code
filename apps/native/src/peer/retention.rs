//! Local, per-window retention only. Attachment bytes never cross an epoch,
//! grant, draft kind, session or batch. Never evict another draft on intake.
use super::*;
use crate::remote::Draft;

struct Saved {
    key: DraftKey,
    draft: Draft,
    files: Vec<attachments::Attachment>,
    unsaved: Option<&'static str>,
}

#[derive(Default)]
pub struct Retained {
    drafts: Vec<Saved>,
    edits: Vec<(DraftKey, queue::Edit)>,
    pub(super) questions: requests::Drafts,
}

impl Retained {
    // The window moves this single pool between visits. Its owner is checked
    // before reopening and its epoch before restoring any session state.
    pub(super) fn key(&self) -> Option<&DraftKey> {
        self.drafts
            .first()
            .map(|d| &d.key)
            .or_else(|| self.edits.first().map(|(k, _)| k))
            .or_else(|| self.questions.key())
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
                self.questions
                    .keys()
                    .chain(self.edits.iter().map(|(key, _)| key))
                    .chain(self.drafts.iter().map(|saved| &saved.key))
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
        if self.key().is_some_and(|key| directory.revoked(&key.peer)) {
            *self = Self::default();
        }
    }

    pub fn take_for(&mut self, peer: &Peer) -> Option<Self> {
        self.take_for_epoch(peer, None)
    }

    pub fn take_for_epoch(&mut self, peer: &Peer, epoch: Option<&str>) -> Option<Self> {
        if self
            .key()
            .is_some_and(|key| &key.peer != peer || epoch.is_some_and(|e| key.epoch != e))
        {
            return None;
        }
        Some(std::mem::take(self))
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
    pub(super) fn usage(&self) -> (usize, usize) {
        self.drafts
            .iter()
            .flat_map(|d| &d.files)
            .fold((0, 0), |(n, total), file| (n + 1, total + file.bytes.len()))
    }

    pub(super) fn recover(
        &mut self,
        key: &DraftKey,
        stored: Result<Draft, &'static str>,
    ) -> Result<(Draft, Vec<attachments::Attachment>, Option<&'static str>), &'static str> {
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
                return Ok((saved.draft, saved.files, saved.unsaved));
            }
            return Ok((stored?, saved.files, None));
        }
        Ok((stored?, vec![], None))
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
    pub fn has_volatile_work(&self, cx: &App) -> bool {
        !self.retained.is_empty()
            || self.edit.is_some()
            || self.questions.values().any(|form| form.edited(cx))
            || self
                .composer
                .as_ref()
                .is_some_and(|c| !c.attachments.is_empty() || c.unsaved.is_some())
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) -> Retained {
        self.clear_reader(cx);
        // The notification may have arrived while this reader was active.
        if let Some(directory) = self.remote.grant_changes().borrow().as_ref() {
            self.retained.reconcile(directory);
        }
        std::mem::take(&mut self.retained)
    }

    pub(super) fn park_composer(&mut self) {
        if let Some(c) = self.composer.take()
            && (!c.attachments.is_empty() || c.unsaved.is_some())
        {
            self.retained.drafts.push(Saved {
                key: c.key,
                draft: c.draft,
                files: c.attachments,
                unsaved: c.unsaved,
            });
        }
    }

    pub(super) fn park_edit(&mut self) {
        if let Some(mut key) = self.draft_key()
            && let Some(edit) = self.edit.take()
        {
            key.starting = false;
            self.retained.edits.push((key, edit));
        }
    }

    pub(super) fn restore_edit(&mut self) {
        if self.edit.is_some() || self.archived || !self.peer.manage() {
            return;
        }
        if let Some(mut key) = self.draft_key() {
            key.starting = false;
            if let Some(i) = self.retained.edits.iter().position(|(k, _)| k == &key) {
                self.edit = Some(self.retained.edits.swap_remove(i).1);
            }
        }
    }
}

#[cfg(test)]
pub(in crate::peer) mod tests {
    use super::{Draft, DraftKey, Retained, Saved, attachments::Attachment};

    fn parked(unsaved: Option<&'static str>) -> Saved {
        Saved {
            key: DraftKey::test_key(),
            draft: Draft {
                text: "local revision".into(),
                attachment_set: Some("batch".into()),
                ..Default::default()
            },
            files: vec![Attachment {
                name: "pasted.png".into(),
                bytes: vec![1, 2, 3].into(),
            }],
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
    fn a_cancelled_switch_preserves_the_only_pool_until_the_exact_connection_returns() {
        let mut window = Retained::default();
        let draft = parked(Some("disk full"));
        let key = draft.key.clone();
        window.drafts.push(draft);
        let scopes = &["read", "operate"];
        for other in [
            connected_peer("other", "host", "grant", scopes),
            connected_peer("account", "other", "grant", scopes),
            connected_peer("account", "host", "other", scopes),
            connected_peer("account", "host", "grant", &["read"]),
        ] {
            assert!(window.take_for(&other).is_none());
            assert_eq!(window.usage(), (1, 3));
        }
        let original = connected_peer("account", "host", "grant", scopes);
        let mut visit = window.take_for(&original).unwrap();
        assert!(window.is_empty());
        assert_eq!(visit.usage(), (1, 3));
        let (draft, files, error) = visit.recover(&key, Err("disk full")).unwrap();
        assert_eq!(draft.text, "local revision");
        assert_eq!(files[0].bytes.as_slice(), &[1, 2, 3]);
        assert_eq!(error, Some("disk full"));
        assert!(visit.is_empty());
    }

    #[test]
    fn activity_cannot_take_parked_files_for_a_replacement_store() {
        let mut window = Retained::default();
        let saved = parked(Some("disk full"));
        let key = saved.key.clone();
        window.drafts.push(saved);
        assert!(
            window
                .take_for_epoch(&key.peer, Some("replacement"))
                .is_none()
        );
        assert_eq!(window.usage(), (1, 3));
        let mut visit = window.take_for_epoch(&key.peer, Some(&key.epoch)).unwrap();
        let (draft, files, _) = visit.recover(&key, Err("disk full")).unwrap();
        assert_eq!(draft.text, "local revision");
        assert_eq!(files[0].bytes.as_slice(), &[1, 2, 3]);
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
        assert_eq!(files[0].bytes.as_slice(), &[1, 2, 3]);
        assert_eq!(retry, Some("locked"));
        assert_eq!(memory.usage(), (0, 0));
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
    fn set_aside_files_follow_only_the_original_batch_and_receipt() {
        let mut memory = Retained::default();
        let mut original = parked(None);
        original.draft.pending = Some("old".into());
        let key = original.key.clone();
        let draft = original.draft.clone();
        memory.drafts.push(original);
        let (_, files, _) = memory.recover(&key, Ok(Draft::default())).unwrap();
        assert!(files.is_empty());
        memory.accepted(&key, "new");
        assert_eq!(memory.usage(), (1, 3));
        let (_, files, _) = memory.recover(&key, Ok(draft)).unwrap();
        assert_eq!(files.len(), 1);
    }
}
