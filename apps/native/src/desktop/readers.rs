//! Pane keys belong to the window. A local editor keeps its engine cursor
//! while a remote tab is focused. Only visible remote tabs own a reader.
use super::*;
use crate::{peer::Destination, remote::Peer};
mod grants;

pub(super) enum ReaderInput {
    Parked(Retained),
    Shared {
        owner: Entity<PeerView>,
        replacing: Option<TabId>,
    },
}

#[derive(Default)]
pub(super) struct ReaderTabs {
    entries: HashMap<TabId, ReaderTab>,
}

pub(super) struct ReaderFace {
    pub title: String,
    pub computer: String,
    pub laptop: bool,
    pub offline: bool,
    pub actions: Option<Popover>,
    pub provider: Option<String>,
}

struct ReaderTab {
    peer: Peer,
    label: String,
    destination: Destination,
    view: Option<Entity<PeerView>>,
}

impl ReaderTabs {
    pub(super) fn contains(&self, key: TabId) -> bool {
        self.entries.contains_key(&key)
    }

    pub(super) fn remove(&mut self, key: TabId) {
        let old = self.entries.remove(&key);
        debug_assert!(old.is_none_or(|t| t.view.is_none()));
    }

    pub(super) fn live(&self) -> Vec<(Peer, String)> {
        self.entries
            .values()
            .filter(|t| t.view.is_some())
            .map(|t| (t.peer.clone(), t.label.clone()))
            .collect()
    }

    pub(super) fn selected_label(&self, focused: Option<TabId>) -> Option<&str> {
        Some(&self.entries.get(&focused?)?.label)
    }

    pub(super) fn selected(&self, focused: Option<TabId>) -> Option<(&Peer, &Destination)> {
        let tab = self.entries.get(&focused?)?;
        Some((&tab.peer, &tab.destination))
    }

    pub(super) fn existing(&self, peer: &Peer, target: &Destination, cx: &App) -> Option<TabId> {
        self.entries
            .iter()
            .filter_map(|(&key, t)| {
                if &t.peer != peer {
                    return None;
                }
                let current = t.view.as_ref().map(|v| v.read(cx).destination());
                let current = current.as_ref().unwrap_or(&t.destination);
                (current == target
                    || (current.session.is_none()
                        && target.session.is_none()
                        && target.epoch.is_none()))
                .then_some((t.view.is_none(), key))
            })
            .min()
            .map(|(_, key)| key)
    }

    pub(super) fn register(
        &mut self,
        key: TabId,
        peer: Peer,
        label: String,
        view: Entity<PeerView>,
        cx: &App,
    ) {
        let tab = ReaderTab {
            peer,
            label,
            destination: view.read(cx).destination(),
            view: Some(view),
        };
        let old = self.entries.insert(key, tab);
        debug_assert!(old.is_none_or(|t| t.view.is_none()));
    }
}

impl Desktop {
    pub(super) fn focused_peer(&self, cx: &App) -> Option<&Entity<PeerView>> {
        self.reader_for(self.state(cx).remote?)
    }

    #[cfg(feature = "driver")]
    pub(super) fn remote_tab_count(&self) -> usize {
        self.readers.entries.len()
    }

    pub(super) fn reader_for(&self, key: TabId) -> Option<&Entity<PeerView>> {
        self.readers.entries.get(&key)?.view.as_ref()
    }

    pub(super) fn mounted_readers(&self) -> impl Iterator<Item = &Entity<PeerView>> {
        self.readers
            .entries
            .values()
            .filter_map(|t| t.view.as_ref())
    }

    /// How a tab names work on another computer: the computer is a mark
    /// beside the title, as in `TabComputer`.
    pub(super) fn reader_face(&self, key: TabId, cx: &App) -> Option<ReaderFace> {
        let tab = self.readers.entries.get(&key)?;
        let sidebar = self.sidebar.read(cx);
        let listed = sidebar.listed_reader(&tab.peer, &tab.destination);
        let title = tab
            .view
            .as_ref()
            .and_then(|v| v.read(cx).tab_title())
            .or_else(|| listed.map(|s| s.title.as_str()).filter(|t| !t.is_empty()));
        Some(ReaderFace {
            title: match title {
                Some(title) => title.to_owned(),
                None if tab.destination.starting => "New session".into(),
                None => tab.label.clone(),
            },
            computer: tab.label.clone(),
            laptop: sidebar.on_laptop(&tab.peer),
            offline: !self.remote.readable(&tab.peer)
                || tab
                    .view
                    .as_ref()
                    .is_some_and(|v| v.read(cx).offline_for_tab()),
            actions: self.reader_actions(key),
            provider: listed.map(|s| s.provider.clone()),
        })
    }

    pub(super) fn reader_actions(&self, key: TabId) -> Option<Popover> {
        let tab = self.readers.entries.get(&key)?;
        let target = &tab.destination;
        if target.starting || target.archived || !self.remote.readable(&tab.peer) {
            return None;
        }
        Some(Popover::ReaderSession(
            key,
            target.epoch.clone()?,
            target.session.clone()?,
        ))
    }

    pub(super) fn can_add_tab(&self, key: TabId, cx: &App) -> bool {
        let Some(tab) = self.readers.entries.get(&key) else {
            return true;
        };
        tab.peer
            .permits(bytebite_code_contracts::RemoteScope::Operate)
            && self.remote.readable(&tab.peer)
            && tab
                .view
                .as_ref()
                .is_some_and(|v| v.read(cx).can_start_here())
    }

    pub(super) fn add_reader_draft(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if !self.can_select_tab(cx) || !self.can_add_tab(key, cx) || !self.dismiss(cx) {
            return;
        }
        let Some(tab) = self.readers.entries.get(&key) else {
            return;
        };
        let Some(view) = &tab.view else {
            return;
        };
        let mut target = view.read(cx).destination();
        target.starting = true;
        if let Some(existing) = self.readers.existing(&tab.peer, &target, cx) {
            self.focus_reader(existing, w, cx);
        } else {
            self.open_related_reader(tab.peer.clone(), tab.label.clone(), target, w, cx);
        }
    }

    pub(super) fn observe_reader(&mut self, key: TabId, view: &Entity<PeerView>, cx: &mut Cx) {
        let mut shown = view.read(cx).tab_title().map(str::to_owned);
        let mut availability = (
            view.read(cx).offline_for_tab(),
            view.read(cx).can_start_here(),
        );
        cx.observe(view, move |desktop, source, cx| {
            let Some(tab) = desktop
                .readers
                .entries
                .get_mut(&key)
                .filter(|tab| tab.view.as_ref() == Some(&source))
            else {
                return;
            };
            let next = source.read(cx).destination();
            let changed = next != tab.destination;
            if changed {
                tab.destination = next;
            }
            // The tab strip keeps its last frame while only the page changes.
            let title = source.read(cx).tab_title();
            let next_availability = (
                source.read(cx).offline_for_tab(),
                source.read(cx).can_start_here(),
            );
            if shown.as_deref() != title || availability != next_availability {
                availability = next_availability;
                shown = title.map(str::to_owned);
                if let Some(slot) = desktop.state(cx).layout.pane(key).map(|p| p.slot) {
                    App::notify(cx, desktop.strips[slot].region.entity_id());
                }
            }
            if desktop.state(cx).focused_tab() == key {
                if changed {
                    desktop.moved(cx);
                    desktop.supersede_traversal();
                    desktop.rebuild_sidebar(cx);
                }
                if desktop.record_reader_place(cx) {
                    cx.notify();
                }
            }
            if changed {
                cx.notify();
            }
        })
        .detach();
    }

    // A second Session from a mounted computer must obtain its own
    // selection, even when opening it replaces the first pane.
    pub(super) fn open_related_reader(
        &mut self,
        peer: Peer,
        label: String,
        destination: Destination,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<TabId> {
        let mut next = self.state(cx).layout.clone();
        let key = self.next_tab;
        let same_session = self.readers.entries.iter().find_map(|(&key, tab)| {
            let view = tab.view.as_ref()?.read(cx);
            (tab.peer == peer
                && destination.session.is_some()
                && view.destination().session == destination.session)
                .then_some(key)
        });
        if !next.open(
            same_session.unwrap_or(self.state(cx).focused_tab()),
            key,
            false,
        ) {
            return None;
        }
        self.readers.entries.insert(
            key,
            ReaderTab {
                peer,
                label,
                destination,
                view: None,
            },
        );
        if !self.prepare_readers(&next, w, cx) {
            self.readers.remove(key);
            if self.state(cx).remote == Some(key) {
                self.window_state.update(cx, |state, _| state.remote = None);
            }
            return None;
        }
        self.next_tab += 1;
        self.window_state.update(cx, |state, _| state.layout = next);
        self.reader_focused(key, w, cx);
        Some(key)
    }

    pub(super) fn park_reader(&mut self, key: TabId, cx: &mut Cx) -> bool {
        let Some(tab) = self.readers.entries.get(&key) else {
            return true;
        };
        let Some(view) = tab.view.clone() else {
            return true;
        };
        let sibling = self.readers.entries.iter().find_map(|(&id, other)| {
            (id != key && tab.peer.same_draft_owner(&other.peer))
                .then_some(other.view.as_ref())
                .flatten()
        });
        let target = view.read(cx).destination();
        if !view.update(cx, |reader, cx| {
            reader.park_into(&mut self.remote_drafts, sibling, cx)
        }) {
            self.notices.show(
                "Finish the pending operation before hiding this tab.".into(),
                cx,
            );
            cx.notify();
            return false;
        }
        self.reader_parked(key, target, cx);
        true
    }

    pub(super) fn reader_parked(&mut self, key: TabId, target: Destination, cx: &mut Cx) {
        if let Some(tab) = self.readers.entries.get_mut(&key)
            && let Some(view) = tab.view.take()
        {
            tab.destination = target;
            self.sidebar.update(cx, |s, cx| {
                s.sidebar_state
                    .return_reads(view.update(cx, |v, _| v.take_reads()))
            });
        }
    }

    // Validate both sides before changing the layout. A busy transfer or
    // replaced grant must leave the original pane and focus intact.
    pub(super) fn prepare_readers(
        &mut self,
        next: &navigation::Layout,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        self.prepare_layout(next, None, w, cx)
    }

    // A checked sidebar or search result brings its own retained work. It
    // still has to release the previous reader in the destination pane.
    pub(super) fn prepare_layout(
        &mut self,
        next: &navigation::Layout,
        supplied: Option<TabId>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let shown = |key| next.panes.iter().any(|p| p.current == key);
        let mut leaving = Vec::new();
        for (&key, tab) in &self.readers.entries {
            if !shown(key)
                && let Some(view) = &tab.view
            {
                if !view.read(cx).can_park(cx) {
                    self.notices.show(
                        "Finish the pending operation before hiding this tab.".into(),
                        cx,
                    );
                    cx.notify();
                    return false;
                }
                leaving.push(key);
            }
        }
        // A selection or drop introduces at most one previously hidden reader.
        let mut incoming = next.panes.iter().filter_map(|pane| {
            let tab = self.readers.entries.get(&pane.current)?;
            (supplied != Some(pane.current) && tab.view.is_none()).then_some((pane.current, tab))
        });
        let mount = if let Some((key, tab)) = incoming.next() {
            if incoming.next().is_some() || !self.remote.readable(&tab.peer) {
                self.notices.show(
                    "Check the connection before opening this computer.".into(),
                    cx,
                );
                cx.notify();
                return false;
            }
            let sibling = self.readers.entries.iter().find_map(|(&id, other)| {
                (shown(id) && other.peer.same_draft_owner(&tab.peer))
                    .then_some(other.view.as_ref())
                    .flatten()
                    .cloned()
            });
            let ready = if let Some(owner) = &sibling {
                owner.read(cx).may_share(&tab.peer, &tab.destination)
            } else {
                let readers = self.readers.entries.iter().filter_map(|(id, tab)| {
                    Some((leaving.contains(id), tab.view.as_ref()?.read(cx)))
                });
                self.remote_drafts.can_resume(
                    &tab.peer,
                    tab.destination.epoch.as_deref(),
                    readers,
                    cx,
                )
            };
            if !ready {
                self.notices.show(
                    "Reopen this computer from the sidebar to review unsaved work.".into(),
                    cx,
                );
                cx.notify();
                return false;
            }
            Some((
                key,
                tab.peer.clone(),
                tab.label.clone(),
                tab.destination.clone(),
                sibling,
            ))
        } else {
            None
        };
        if let Some((key, peer, label, destination, Some(owner))) = mount {
            if leaving.len() > 1 {
                return false;
            }
            let input = ReaderInput::Shared {
                owner,
                replacing: leaving.first().copied(),
            };
            return self.mount_reader(key, peer, label, input, w, cx, |view| {
                view.resume(destination)
            });
        }
        for key in leaving {
            if !self.park_reader(key, cx) {
                return false;
            }
        }
        if let Some((key, peer, label, destination, None)) = mount {
            let Ok(work) = self.remote_drafts.take_for_epoch(
                &peer,
                destination.epoch.as_deref(),
                &self.readers.live(),
            ) else {
                self.notices.show(
                    "Review unsaved work before opening this computer.".into(),
                    cx,
                );
                cx.notify();
                return false;
            };
            return self.mount_reader(key, peer, label, ReaderInput::Parked(work), w, cx, |view| {
                view.resume(destination)
            });
        }
        true
    }

    pub(super) fn focus_reader(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        let mut next = self.state(cx).layout.clone();
        if next.select(key).is_none() || !self.dismiss(cx) || !self.prepare_readers(&next, w, cx) {
            return;
        }
        self.window_state.update(cx, |state, _| state.layout = next);
        self.reader_focused(key, w, cx);
    }

    pub(super) fn reader_focused(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        self.moved(cx);
        self.supersede_traversal();
        self.branches.navigated();
        self.window_state.update(cx, |state, _| {
            state.settings = false;
            state.library = false;
        });
        self.set_search(None, cx);
        self.pages.update(cx, |pages, _| pages.collapse());
        self.escape = None;
        self.window_state
            .update(cx, |state, _| state.remote = Some(key));
        self.record_reader_place(cx);
        self.sidebar.update(cx, |s, cx| {
            s.sidebar_state.visiting_archive = self
                .reader_for(key)
                .is_some_and(|v| v.read(cx).destination().archived)
        });
        self.rebuild_sidebar(cx);
        let rows = self.sidebar.read(cx).session_rows.entity_id();
        cx.defer(move |cx| cx.notify(rows));
        self.focus.focus(w, cx);
        self.sync_surface(w, cx);
    }

    pub(super) fn leave_peer(&mut self, window: &mut Window, cx: &mut Cx) -> bool {
        if self.closing() || self.state(cx).switching_peer {
            return false;
        }
        if self.state(cx).remote.is_some() {
            if self.state(cx).layout.pane(self.state(cx).active).is_some() {
                self.activate(self.state(cx).active, window, cx);
            } else {
                self.open(None, true, window, cx);
            }
        }
        self.state(cx).remote.is_none()
    }
}
