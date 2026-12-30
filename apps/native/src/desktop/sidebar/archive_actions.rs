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
    pub(super) title: String,
    pub(super) token: String,
    pub(super) until: Instant,
    pub(super) focus: FocusHandle,
    _expiry: Task<()>,
}

impl Desktop {
    pub(super) fn archive_peer_activity(
        &mut self,
        candidate: &ArchiveCandidate,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let peer = &candidate.peer;
        let session = &candidate.session;
        if self.closing()
            || self.popover.is_some()
            || !peer.manage()
            || !self.listed_peer(peer, &candidate.epoch, session)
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
                this.notice=Some(message.into());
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
        // Start the deadline at acceptance. Late reads cannot extend it or
        // displace a more recent offer for the same computer.
        cx.spawn_in(window, async move |this, cx| {
            let title = candidate.title.clone();
            let Ok(Some(row)) = owned_read(async move { candidate.confirmed(&remote).await }).await
            else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(left) = until.checked_duration_since(Instant::now()) else {
                    return;
                };
                if this.closing()
                    || !this.remote.readable(&row.peer)
                    || this.restoring_peer(&row)
                    || this
                        .sidebar_state
                        .peer_offers
                        .iter()
                        .any(|p| p.row.peer == row.peer && p.until >= until)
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
                    title,
                    token,
                    until,
                    focus: cx.focus_handle().tab_stop(true),
                    _expiry: expiry,
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn remove_peer_offer(&mut self, token: &str, window: &mut Window, cx: &mut Cx) {
        let offers = &mut self.sidebar_state.peer_offers;
        if let Some(index) = offers.iter().position(|p| p.token == token) {
            let offer = offers.remove(index);
            if offer.focus.is_focused(window)
                && self.peer.is_none()
                && (self.sidebar || self.sidebar_peeking())
            {
                self.archive_heading.focus(window, cx);
            }
            cx.notify();
        }
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_activity_archive(&self) -> Option<(String, &str)> {
        let [computer] = self.sidebar_state.computers.items.as_slice() else {
            return None;
        };
        let [row] = computer.snapshot.sessions.as_slice() else {
            return None;
        };
        let epoch = &computer.snapshot.epoch;
        let peer = &computer.peer;
        (self.listed_peer(peer, epoch, &row.id) && peer.manage())
            .then(|| (button_id(peer, epoch, &row.id), row.id.as_str()))
    }
}
