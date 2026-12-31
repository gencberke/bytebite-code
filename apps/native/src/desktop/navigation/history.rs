//! Window-local visit order. Keep only a checked route, never a reader,
//! conversation, or draft. A local receipt and a remote read have separate
//! authorities but must still settle the same traversal before moving focus.
use super::*;
use crate::peer::Destination;
use crate::remote::{Directory, Peer};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Place {
    Local(Option<String>),
    Reader(Box<Visit>),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Visit {
    peer: Peer,
    label: String,
    target: Destination,
}

impl Place {
    pub(super) fn local_session(&self) -> Option<&str> {
        match self {
            Self::Local(id) => id.as_deref(),
            Self::Reader(_) => None,
        }
    }
}

impl Navigation {
    pub(super) fn record(&mut self, place: Place) {
        if self.places.get(self.index) == Some(&place) {
            return;
        }
        self.places.truncate(self.index + 1);
        self.places.push(place);
        if self.places.len() > 100 {
            self.places.remove(0);
        }
        self.index = self.places.len() - 1;
    }

    pub(in crate::desktop) fn retain_grants(&mut self, directory: Option<&Directory>) {
        let mut before = 0;
        let mut retained = 0;
        self.places.retain(|place| {
            let keep = match place {
                Place::Local(_) => true,
                Place::Reader(r) => directory.is_some_and(|d| d.retains_read_grant(&r.peer)),
            };
            if before <= self.index && keep {
                retained += 1usize;
            }
            before += 1;
            keep
        });
        if before != self.places.len() {
            self.index = retained.saturating_sub(1);
            if let Some((_, Pending::History(traversal))) = &mut self.pending {
                traversal.superseded = true;
            }
        }
    }
}

impl Desktop {
    pub(in crate::desktop) fn record_reader_place(&mut self, cx: &App) -> bool {
        let Some((peer, target)) = self.readers.selected(self.state(cx).remote) else {
            return false;
        };
        if matches!(self.navigation.places.get(self.navigation.index), Some(Place::Reader(r))
            if &r.peer == peer && &r.target == target)
            || !self
                .focused_peer(cx)
                .is_some_and(|view| view.read(cx).confirmed_destination())
            || !self.remote.readable(peer)
        {
            return false;
        }
        let Some(label) = self.readers.selected_label(self.state(cx).remote) else {
            return false;
        };
        self.navigation.record(Place::Reader(Box::new(Visit {
            peer: peer.clone(),
            label: label.to_owned(),
            target: target.clone(),
        })));
        true
    }

    fn available_place(&self, index: usize, cx: &App) -> bool {
        match self.navigation.places.get(index) {
            Some(Place::Local(session)) => {
                if session.as_deref().is_some_and(|id| {
                    self.model.read(cx).session(id).is_none_or(|row| {
                        row.archive.is_some() || row.side_chat_parent_id.is_some()
                    })
                }) {
                    return false;
                }
                !self
                    .tabs
                    .iter()
                    .map(|(key, view)| (key, view.read(cx)))
                    .any(|(&key, tab)| {
                        tab.session == *session
                            && (tab.archive.is_some() || self.state(cx).layout.pane(key).is_none())
                    })
            }
            Some(Place::Reader(r)) => {
                self.remote.readable(&r.peer)
                    && self
                        .sidebar
                        .read(cx)
                        .reader_history_current(&r.peer, &r.target)
            }
            None => false,
        }
    }

    pub(in crate::desktop) fn navigation_target(&self, back: bool, cx: &App) -> Option<usize> {
        let nav = &self.navigation;
        if !self.submissions.read(cx).online
            || nav.deferred_selection
            || nav.pending.is_some()
            || self.closing()
            || (back && self.state(cx).workspace_covered())
            || self.search.is_some()
            || self.state(cx).switching_peer
        {
            return None;
        }
        let eligible = |&index: &usize| {
            let current = match &nav.places[index] {
                Place::Local(id) => {
                    !self.state(cx).on_remote_tab()
                        && self
                            .tab(self.state(cx).active, cx)
                            .is_some_and(|t| t.session == *id)
                }
                Place::Reader(r) => {
                    self.readers.selected(self.state(cx).remote) == Some((&r.peer, &r.target))
                }
            };
            !current && self.available_place(index, cx)
        };
        // An archived or unconfirmed tab has no visit of its own.
        let index = if back {
            (0..nav.places.len().min(nav.index + 1))
                .rev()
                .find(eligible)
        } else {
            (nav.index + 1..nav.places.len()).find(eligible)
        }?;
        self.page_allows_history(index, cx).then_some(index)
    }

    // Forward can uncover Settings or Extensions when the engine accepts
    // a local selection. Other destinations require a visible workspace.
    fn page_allows_history(&self, index: usize, cx: &App) -> bool {
        !self.state(cx).workspace_covered()
            || ((self.state(cx).settings || self.state(cx).library)
                && !self.state(cx).onboarding()
                && self.external.is_none()
                && matches!(self.navigation.places.get(index), Some(Place::Local(_))))
    }

    pub(super) fn can_finish_traversal(
        &self,
        origin: TabId,
        index: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        origin == self.state(cx).focused_tab()
            && self.submissions.read(cx).online
            && !self.closing()
            && self.page_allows_history(index, cx)
            && self.can_leave_page(cx)
            && self.search.is_none()
            && self.state(cx).popover.is_none()
            && !self.pages.read(cx).is_expanded()
            && !self.modal_blocks_input(w, cx)
            && self.can_select_tab(cx)
            && self.available_place(index, cx)
    }

    fn can_leave_page(&self, cx: &App) -> bool {
        !self.state(cx).library || self.extensions.read(cx).can_leave()
    }

    pub(in crate::desktop) fn navigate(&mut self, back: bool, w: &mut Window, cx: &mut Cx) {
        let Some(index) = self.navigation_target(back, cx) else {
            return;
        };
        if !self.can_select_tab(cx) || !self.can_leave_page(cx) || !self.dismiss(cx) {
            return;
        }
        self.moved(cx);
        let visit = match self.navigation.places[index].clone() {
            Place::Local(session) => return self.request_selection(session, Some(index), cx),
            Place::Reader(visit) => visit,
        };
        let origin = self.state(cx).focused_tab();
        let token = id();
        self.navigation.pending = Some((
            token.clone(),
            Pending::History(Traversal {
                origin,
                index,
                superseded: false,
            }),
        ));
        let remote = self.remote.clone();
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let valid = crate::remote::owned_read(async move {
                let (Some(epoch), Some(session)) = (&visit.target.epoch, &visit.target.session)
                else {
                    return false;
                };
                // Control is a bounded read. The client checks both the exact
                // epoch and Session ID in the host reply.
                let read = remote.control(&visit.peer, session, epoch);
                let Ok(Ok(view)) =
                    tokio::time::timeout(std::time::Duration::from_secs(8), read).await
                else {
                    return false;
                };
                view.control.summary.archive.is_none()
                    && visit
                        .target
                        .project
                        .as_ref()
                        .is_none_or(|project| project.accepts(&view))
            })
            .await
            .unwrap_or(false);
            let _ = this.update_in(cx, |this, w, cx| {
                let Some((_, Pending::History(traversal))) = this
                    .navigation
                    .pending
                    .take_if(|(current, _)| current == &token)
                else {
                    return;
                };
                cx.notify();
                if traversal.superseded || !this.can_finish_traversal(origin, index, w, cx) {
                    return;
                }
                if !valid {
                    this.notices.show(
                        "This remote session is unavailable. Check the connection and try again."
                            .into(),
                        cx,
                    );
                    return;
                }
                this.visit_reader(index, w, cx);
            });
        })
        .detach();
    }

    fn visit_reader(&mut self, index: usize, w: &mut Window, cx: &mut Cx) {
        let Place::Reader(visit) = &self.navigation.places[index] else {
            return;
        };
        // Focus can synchronously confirm an already-mounted reader. Align
        // the cursor for that notification without clearing Forward.
        let previous = std::mem::replace(&mut self.navigation.index, index);
        let opened = if let Some(key) = self.readers.existing(&visit.peer, &visit.target, cx) {
            self.focus_reader(key, w, cx);
            self.state(cx).focused_tab() == key
        } else {
            self.open_related_reader(
                visit.peer.clone(),
                visit.label.clone(),
                visit.target.clone(),
                w,
                cx,
            )
            .is_some()
        };
        if !opened {
            self.navigation.index = previous;
        }
    }
}
