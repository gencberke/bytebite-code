//! Activity and Manage can both archive a remote Session. The host owns
//! admission. A receipt and a matching manual archive are needed for Undo.
use super::archive_undo::OFFER;
use super::*;
use crate::remote::{
    Peer,
    archive::{ArchiveCandidate, Archived},
    lifecycle::{Request, ResultState},
    owned_read,
};

pub(super) fn button_id(peer: &Peer, epoch: &str, session: &str) -> String {
    format!(
        "archive-remote-{}",
        json!([peer.activity_id(), epoch, session])
    )
}

pub(super) struct Offer {
    pub(super) row: Archived,
    observed: u32,
    pub(super) title: String,
    pub(super) token: String,
    pub(super) until: Instant,
    pub(super) focus: FocusHandle,
    _expiry: Task<()>,
}

impl Sidebar {
    pub(super) fn archive_peer_activity(
        &mut self,
        candidate: &ArchiveCandidate,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let peer = &candidate.peer;
        let session = &candidate.session;
        if !self.activity
            || self.services.submissions.read(cx).closing()
            || self.state(cx).popover.is_some()
            || !peer.manage()
            || !self.listed_peer(peer, &candidate.epoch, session, cx)
            || !self
                .sidebar_state
                .computers
                .items
                .iter()
                .find(|o| o.peer == *peer)
                .is_some_and(|o| {
                    o.snapshot.sessions.iter().any(|s| {
                        &s.id == session && s.title == candidate.title && s.archive.is_none()
                    })
                })
            || self
                .sidebar_state
                .peer_archiving
                .iter()
                .any(|r| r.peer == *peer && r.session == *session)
        {
            return;
        }
        let row = candidate.clone();
        self.sidebar_state.peer_archiving.push(row.clone());
        let remote = self.remote.clone();
        cx.spawn_in(window,async move |this,cx| {
            let result=tokio::spawn({
                let row=row.clone();
                async move { Request::archive_listed(remote,&row).await }
            }).await.unwrap_or(ResultState::Unknown);
            let _=this.update_in(cx,|this,w,cx| {
                this.sidebar_state.peer_archiving.retain(|r|r!=&row);
                let message=match result {
                    ResultState::Changed => {
                        this.confirm_peer_archive(row,w,cx);
                        cx.notify();
                        return;
                    }
                    ResultState::Blocked(_) => "Delegated tasks are running. Open the session and choose Manage to review them.",
                    ResultState::Declined => "The remote computer declined Archive. Check for unfinished work.",
                    ResultState::Unknown => "Archive could not be confirmed. Check the remote computer before trying again.",
                    ResultState::Stale => "The session or its access changed. Check Activity and try again.",
                };
                this.services.notices.show(message.into(), cx);
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::desktop) fn confirm_peer_archive(
        &mut self,
        candidate: ArchiveCandidate,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let remote = self.remote.clone();
        let until = Instant::now() + OFFER;
        // One owned read per computer. Replacing the task on a newer
        // receipt cancels the previous read, even if the newer Undo
        // has already been used when the old reply would have arrived.
        let peer = candidate.peer.clone();
        let session = candidate.session.clone();
        let read = cx.spawn_in(window, async move |this, cx| {
            let title = candidate.title.clone();
            let owner = candidate.peer.clone();
            let result = owned_read(async move { candidate.confirmed(&remote).await }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.sidebar_state.peer_confirmations.remove(&owner);
                let Ok(Some((row, observed))) = result else {
                    return;
                };
                let Some(left) = until.checked_duration_since(Instant::now()) else {
                    return;
                };
                if this.services.submissions.read(cx).closing()
                    || !this.remote.readable(&row.peer)
                    || this.restoring_peer(&row)
                    || this.archive_superseded(&row, observed)
                {
                    return;
                }
                let token = id();
                let key = token.clone();
                let expiry = cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(left).await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.remove_peer_offer(&key, window, cx);
                    });
                });
                this.sidebar_state
                    .peer_offers
                    .retain(|p| p.row.peer != row.peer);
                this.sidebar_state.peer_offers.push(Offer {
                    row,
                    observed,
                    title,
                    token,
                    until,
                    focus: cx.focus_handle().tab_stop(true),
                    _expiry: expiry,
                });
                cx.notify();
            });
        });
        self.sidebar_state
            .peer_confirmations
            .insert(peer, (session, read));
    }

    fn archive_superseded(&self, row: &Archived, observed: u32) -> bool {
        self.sidebar_state
            .computers
            .items
            .iter()
            .find(|owner| owner.peer == row.peer)
            .is_some_and(|owner| {
                let snapshot = &owner.snapshot;
                snapshot.epoch != row.epoch
                    || (snapshot.sequence >= observed
                        && snapshot
                            .sessions
                            .iter()
                            .any(|s| s.id == row.session && s.archive.is_none()))
            })
            || self
                .archive_section(&row.peer)
                .is_some_and(|s| s.page.supersedes(row, observed))
    }

    pub(super) fn reconcile_peer_offer(&mut self, peer: &Peer) {
        let offers = &self.sidebar_state.peer_offers;
        if let Some(i) = offers.iter().position(|offer| {
            offer.row.peer == *peer && self.archive_superseded(&offer.row, offer.observed)
        }) {
            self.sidebar_state.peer_offers.remove(i);
        }
    }

    pub(super) fn remove_peer_offer(&mut self, token: &str, window: &mut Window, cx: &mut Cx) {
        let offers = &mut self.sidebar_state.peer_offers;
        if let Some(index) = offers.iter().position(|p| p.token == token) {
            let offer = offers.remove(index);
            if offer.focus.is_focused(window)
                && !self.state(cx).on_remote_tab()
                && (self.state(cx).sidebar || self.state(cx).peeking())
            {
                self.archive_heading.focus(window, cx);
            }
            cx.notify();
        }
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_activity_archive(
        &self,
        owner: Option<&str>,
        cx: &App,
    ) -> Option<(String, &str)> {
        let computers = self.sidebar_state.computers.items.as_slice();
        let computer = match (owner, computers) {
            (None, [only]) => only,
            (Some(label), [only]) if only.label == label => only,
            (Some(label), [a, b]) if a.label != b.label => {
                computers.iter().find(|c| c.label == label)?
            }
            _ => return None,
        };
        let [row] = computer.snapshot.sessions.as_slice() else {
            return None;
        };
        let epoch = &computer.snapshot.epoch;
        let peer = &computer.peer;
        ((owner.is_some() || self.activity)
            && self.listed_peer(peer, epoch, &row.id, cx)
            && peer.manage())
        .then(|| {
            let id = if owner.is_some() {
                format!(
                    "remote-session-{}",
                    json!([peer.activity_id(), epoch, row.id])
                )
            } else {
                button_id(peer, epoch, &row.id)
            };
            (id, row.id.as_str())
        })
    }
}
