//! A tray visit owns one page reader per computer. Losing a transport can
//! keep the last confirmed rows. Losing the binding must forget them.
use super::*;
use crate::peer::{ActivitySource, ArchiveComputer, ArchiveUpdate};
use crate::remote::{
    Directory, Peer, ReadGrant,
    archive::Archived,
    lifecycle::{Request, ResultState},
    owned_read,
};
use bytebite_code_native_client::remote::archive::Archive;

pub(super) struct Section {
    pub(super) binding: ReadGrant,
    pub label: String,
    pub laptop: bool,
    pub page: Archive,
    pub(super) peer: Option<Peer>,
    failures: Vec<(Archived, &'static str)>,
    online: bool,
    read: Option<(String, Task<()>)>,
    watch: Option<Task<()>>,
    cursor: Option<String>,
    epoch: Option<String>,
}

impl Section {
    fn new(binding: ReadGrant) -> Self {
        Self {
            binding,
            label: String::new(),
            laptop: false,
            page: Archive::default(),
            peer: None,
            failures: Vec::new(),
            online: false,
            read: None,
            watch: None,
            cursor: None,
            epoch: None,
        }
    }

    pub(super) fn live(&self) -> Option<&Peer> {
        self.peer.as_ref().filter(|_| self.online)
    }

    pub(super) fn restore_error_count(&self) -> usize {
        self.failures.len()
    }

    pub(super) fn restore_error(&self, target: &Archived) -> Option<&'static str> {
        self.failures
            .iter()
            .find(|(row, _)| row == target)
            .map(|(_, message)| *message)
    }

    pub(super) fn pause(&mut self) {
        self.read = None;
        self.watch = None;
        if !self.page.cancel() {
            self.cursor = None;
        }
        self.online = false;
    }
}

pub(super) enum Load {
    Refresh,
    Next,
    Retry,
}

impl Desktop {
    pub(in crate::desktop) fn check_archive_grants(
        &mut self,
        directory: Option<&Directory>,
        cx: &mut Cx,
    ) {
        self.sidebar_state
            .peer_confirmations
            .retain(|peer, _| directory.is_some_and(|d| d.lists(peer)));
        let offers = &mut self.sidebar_state.peer_offers;
        let old = offers.len();
        offers.retain(|offer| directory.is_some_and(|d| d.lists(&offer.row.peer)));
        if old != offers.len() {
            cx.notify();
        }
        let Some(sections) = &mut self.sidebar_state.peer_archives else {
            return;
        };
        let mut changed = false;
        sections.retain_mut(|source| {
            let Some(directory) = directory.filter(|d| source.binding.retained_by(d)) else {
                changed = true;
                return false;
            };
            let Some(peer) = &source.peer else {
                // A label without a live route never carries Session data.
                return true;
            };
            if !directory.retains_read_grant(peer) {
                changed = true;
                return false;
            }
            if source.online && !directory.lists(peer) {
                changed = true;
                source.pause();
            }
            true
        });
        if changed {
            cx.notify();
        }
    }

    pub(super) fn reconcile_archives(
        &mut self,
        confirmed: bool,
        inventory: Vec<ArchiveComputer>,
        sources: &[ActivitySource],
        cx: &mut Cx,
    ) {
        let Some(sections) = &mut self.sidebar_state.peer_archives else {
            return;
        };
        if !confirmed {
            if sections.iter().any(|s| s.online) {
                for section in sections {
                    section.pause();
                }
                cx.notify();
            }
            return;
        }
        let following = self.sidebar_state.computers.following;
        let grants = self.remote.grant_changes();
        let mut prior = std::mem::take(sections);
        let mut refresh = Vec::new();
        let mut changed = prior.len() != inventory.len();
        for device in inventory {
            if !grants
                .borrow()
                .as_ref()
                .is_some_and(|d| device.binding.retained_by(d))
            {
                changed = true;
                continue;
            }
            let old = prior.iter().position(|s| s.binding == device.binding);
            changed |= old != Some(0);
            let mut section = old
                .map(|i| prior.remove(i))
                .unwrap_or_else(|| Section::new(device.binding.clone()));
            if let Some(peer) = &section.peer
                && !grants
                    .borrow()
                    .as_ref()
                    .is_some_and(|d| d.retains_read_grant(peer))
            {
                section = Section::new(device.binding);
                changed = true;
            }
            changed |= section.label != device.label || section.laptop != device.laptop;
            section.label = device.label;
            section.laptop = device.laptop;
            let next = device.peer.filter(|peer| self.remote.readable(peer));
            if let Some(peer) = next {
                if section.live() != Some(&peer) {
                    section.pause();
                    let same_peer = section.peer.as_ref() == Some(&peer);
                    if !same_peer {
                        section.failures.clear();
                    }
                    let resume =
                        same_peer && section.cursor.is_some() && section.cursor == device.cursor;
                    section.online = true;
                    section.peer = Some(peer.clone());
                    section.cursor = device.cursor;
                    if !resume {
                        section.epoch = None;
                        refresh.push(peer.clone());
                    }
                    changed = true;
                } else if section.cursor.is_none() && device.cursor.is_some() {
                    // A route can be readable before its first Wait cursor.
                    // Cover the unobserved interval before following it.
                    section.cursor = device.cursor;
                    if section.page.gap() {
                        refresh.push(peer.clone());
                    }
                }
                if following && sources.iter().any(|a| a.peer == peer) {
                    section.watch = None;
                } else if section.watch.is_none()
                    && let Some(mut cursor) = section.cursor.clone()
                {
                    let remote = self.remote.clone();
                    section.watch = Some(cx.spawn(async move |this, cx| {
                        loop {
                            let result =
                                ArchiveUpdate::next(remote.clone(), peer.clone(), cursor.clone())
                                    .await;
                            let keep = this.update(cx, |this, cx| {
                                let Some(section) = this.live_archive_mut(&peer) else {
                                    return false;
                                };
                                let Some((next, change)) = result else {
                                    section.watch = None;
                                    return false;
                                };
                                cursor = next;
                                this.update_peer_archive(&peer, Some(&cursor), change, cx);
                                true
                            });
                            if !matches!(keep, Ok(true)) {
                                break;
                            }
                        }
                    }));
                }
            } else if section.online {
                section.pause();
                changed = true;
            }
            sections.push(section);
        }
        for peer in refresh {
            self.load_peer_archive(&peer, Load::Refresh, cx);
        }
        if changed {
            cx.notify();
        }
    }

    fn live_archive_mut(&mut self, peer: &Peer) -> Option<&mut Section> {
        self.sidebar_state
            .peer_archives
            .as_mut()?
            .iter_mut()
            .find(|s| s.live() == Some(peer))
    }

    pub(super) fn update_peer_archive(
        &mut self,
        peer: &Peer,
        cursor: Option<&str>,
        change: ArchiveUpdate,
        cx: &mut Cx,
    ) {
        let Some(section) = self.live_archive_mut(peer) else {
            return;
        };
        // Record the cursor whose delta we consumed. A status snapshot can
        // be ahead of the last installed Activity change during hand-off.
        if let Some(cursor) = cursor {
            section.cursor = Some(cursor.to_owned());
        }
        if let ArchiveUpdate::Changed {
            epoch,
            sequence,
            active,
        } = change
        {
            let replaced = section
                .page
                .epoch()
                .or(section.epoch.as_deref())
                .is_some_and(|prior| prior != epoch);
            section.epoch = Some(epoch);
            if replaced {
                section.page = Archive::default();
                section.failures.clear();
            } else if !section.page.changed(sequence, active) {
                return;
            }
        } else {
            // The cursor could now refer to a replacement store.
            section.epoch = None;
            if !section.page.gap() {
                return;
            }
        }
        self.load_peer_archive(peer, Load::Refresh, cx);
    }

    pub(super) fn archive_section(&self, peer: &Peer) -> Option<&Section> {
        self.sidebar_state
            .peer_archives
            .as_ref()?
            .iter()
            .find(|s| s.live() == Some(peer))
    }

    pub(super) fn load_peer_archive(&mut self, peer: &Peer, load: Load, cx: &mut Cx) {
        if self.closing()
            || self.preferences.read(cx).tray().is_none()
            || !self.remote.readable(peer)
        {
            return;
        }
        let remote = self.remote.clone();
        let Some(section) = self.live_archive_mut(peer) else {
            return;
        };
        let Some(offset) = (match load {
            Load::Refresh => Some(section.page.refresh()),
            Load::Next => section.page.more(),
            Load::Retry => section.page.retry(),
        }) else {
            return;
        };
        let token = id();
        let pending = token.clone();
        let peer = peer.clone();
        let reader = peer.clone();
        let read = cx.spawn(async move |this, cx| {
            let result = owned_read(async move { remote.archived_page(&reader, offset).await })
                .await
                .unwrap_or_else(|_| Err("Archive read stopped.".into()));
            let _ = this.update(cx, |this, cx| {
                let Some(section) = this
                    .sidebar_state
                    .peer_archives
                    .as_mut()
                    .and_then(|rows| rows.iter_mut().find(|s| s.live() == Some(&peer)))
                else {
                    return;
                };
                if !section
                    .read
                    .as_ref()
                    .is_some_and(|(key, _)| key == &pending)
                {
                    return;
                }
                section.read = None;
                if !this.remote.readable(&peer) || this.preferences.read(cx).tray().is_none() {
                    section.pause();
                } else {
                    let epoch = this
                        .sidebar_state
                        .computers
                        .items
                        .iter()
                        .find(|c| c.peer == peer)
                        .map(|c| c.snapshot.epoch.as_str());
                    let again =
                        section
                            .page
                            .finish(&peer, section.epoch.as_deref().or(epoch), result);
                    section
                        .failures
                        .retain(|(row, _)| section.page.find(row).is_some());
                    this.reconcile_peer_offer(&peer);
                    if again {
                        this.load_peer_archive(&peer, Load::Refresh, cx);
                    }
                }
                cx.notify();
            });
        });
        section.read = Some((token, read));
        cx.notify();
    }
}

impl Desktop {
    pub(in crate::desktop) fn listed_archive(&self, row: &Archived, cx: &Cx) -> bool {
        !self.closing()
            && (self.sidebar || self.sidebar_peeking())
            && self.peer.is_none()
            && self.preferences.read(cx).tray().is_some()
            && self.remote.readable(&row.peer)
            && self
                .archive_section(&row.peer)
                .is_some_and(|s| s.page.actionable() && s.page.find(row).is_some())
    }

    pub(super) fn read_peer_archive(&mut self, row: &Archived, w: &mut Window, cx: &mut Cx) {
        if !self.listed_archive(row, cx) || self.restoring_peer(row) || !self.can_select_tab(cx) {
            return;
        }
        if let Some(section) = self.archive_section(&row.peer) {
            self.open_peer_at(
                row.peer.clone(),
                section.label.clone(),
                Some(super::super::surfaces::Listed::Archived(row.clone())),
                w,
                cx,
            );
        }
    }

    pub(super) fn restoring_peer(&self, row: &Archived) -> bool {
        self.sidebar_state
            .peer_restores
            .iter()
            .any(|p| p.belongs_to(&row.peer) && p.epoch == row.epoch && p.session == row.session)
    }

    pub(super) fn restore_peer_archive(&mut self, row: &Archived, w: &mut Window, cx: &mut Cx) {
        if !self.listed_archive(row, cx)
            || self.restoring_peer(row)
            || !row.peer.manage()
            || !self.can_select_tab(cx)
        {
            return;
        }
        self.submit_peer_restore(row, w, cx);
    }

    pub(super) fn submit_peer_restore(&mut self, row: &Archived, w: &mut Window, cx: &mut Cx) {
        self.archive_heading.focus(w, cx);
        if self
            .sidebar_state
            .peer_confirmations
            .get(&row.peer)
            .is_some_and(|(id, _)| *id == row.session)
        {
            self.sidebar_state.peer_confirmations.remove(&row.peer);
        }
        self.sidebar_state.peer_offers.retain(|p| p.row != *row);
        let row = row.clone();
        if let Some(section) = self.live_archive_mut(&row.peer) {
            section.failures.retain(|(prior, _)| prior != &row);
        }
        self.sidebar_state.peer_restores.push(row.clone());
        let remote = self.remote.clone();
        // The confirmed action survives closing the list. Only the exact
        // computer and archive occurrence can receive a late error.
        cx.spawn(async move |this, cx| {
            let result = tokio::spawn({
                let row = row.clone();
                async move { Request::restore(remote, &row).await }
            })
            .await
            .unwrap_or(ResultState::Unknown);
            let _ = this.update(cx, |this, cx| {
                this.sidebar_state.peer_restores.retain(|p| p != &row);
                cx.notify();
                this.peer_restore_result(&row, result, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn peer_restore_result(&mut self, row: &Archived, result: ResultState, cx: &mut Cx) {
        let message = match result {
            ResultState::Changed => None,
            ResultState::Unknown => Some(
                "Restore could not be confirmed. Check the remote computer before trying again.",
            ),
            ResultState::Stale => {
                Some("The archived session or its access changed. Check the remote archive again.")
            }
            ResultState::Declined | ResultState::Blocked(_) => {
                Some("The remote computer declined Restore.")
            }
        };
        let visible = self.remote.readable(&row.peer) && self.preferences.read(cx).tray().is_some();
        let section = self.live_archive_mut(&row.peer).filter(|_| visible);
        let mut inline = false;
        if let Some(section) = section {
            section.failures.retain(|(other, _)| other != row);
            if let Some(message) = message
                && section.page.find(row).is_some()
            {
                section.failures.push((row.clone(), message));
                inline = section.page.actionable() && !section.page.loading();
            }
        }
        let refresh = !matches!(result, ResultState::Declined | ResultState::Blocked(_));
        // An uncertain outcome or a stale row can disappear on refresh. Do
        // not make feedback depend on the user keeping that page mounted.
        if let Some(message) = message
            && (!inline || refresh)
        {
            self.notice = Some(message.into());
        }
        if refresh
            && let Some(section) = self
                .sidebar_state
                .peer_archives
                .as_mut()
                .and_then(|sections| {
                    sections
                        .iter_mut()
                        .find(|s| s.peer.as_ref().is_some_and(|p| row.belongs_to(p)))
                })
        {
            // A disconnected or renegotiated device must not resume the
            // pre-Restore prefix. Only read through its current live route.
            if let Some(peer) = section.live().cloned()
                && self.remote.readable(&peer)
                && self.preferences.read(cx).tray().is_some()
            {
                self.load_peer_archive(&peer, Load::Refresh, cx);
            } else {
                section.cursor = None;
                section.pause();
            }
        }
    }
}
