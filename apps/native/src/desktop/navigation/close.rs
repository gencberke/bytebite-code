//! A user close that changes the visible editor must wait for the engine.
//! Removing a vanished Session is a separate reconciliation path.
use super::*;

const CLOSE_BUSY: &str = "The engine is busy or disconnected. Try closing again.";

#[derive(PartialEq, Eq)]
pub(super) struct Close {
    origin: TabId,
    revision: u64,
    epoch: String,
    find: Option<(gpui::EntityId, u64)>,
    pane: bool,
    keys: Vec<TabId>,
    next: Option<TabId>,
    pub(super) session: Option<String>,
}

impl Desktop {
    fn close_target(&self, pane: bool, cx: &App) -> Option<Close> {
        // A pre-existing Find bar shares the conversation. A new search
        // or another surface opened after the click must stay visible.
        if self.state(cx).covered() && !self.visible_find(cx) {
            return None;
        }
        let origin = self.state(cx).active;
        let keys = if pane {
            if !self.state(cx).layout.split() {
                return None;
            }
            self.state(cx).layout.pane(origin)?.tabs.clone()
        } else {
            vec![origin]
        };
        let mut remaining = self.state(cx).layout.clone();
        let mut next = None;
        for &key in &keys {
            next = remaining.remove(key);
        }
        let session = match next {
            Some(key) if self.readers.contains(key) => None,
            Some(key) => self.tab(key, cx)?.ordinary_session().map(str::to_owned),
            None => None,
        };
        Some(Close {
            origin,
            revision: self.state(cx).navigation_revision,
            epoch: self.model.read(cx).snapshot.epoch.clone(),
            find: self
                .search
                .as_ref()
                .map(|s| (s.entity_id(), s.read(cx).generation())),
            pane,
            keys,
            next,
            session,
        })
    }

    fn request_close_selection(&mut self, pane: bool, cx: &mut Cx) {
        if self.state(cx).popover.is_some() || !self.can_select_tab(cx) {
            return;
        }
        let Some(close) = self.close_target(pane, cx) else {
            return;
        };
        if matches!(&self.navigation.pending, Some((_, Pending::Close { close: prior, .. })) if *prior == close)
            || !close.keys.iter().all(|&key| self.ready_to_remove(key, cx))
        {
            return;
        }
        let token = id();
        let command = Command::SelectSession {
            command_id: token.clone(),
            session_id: close.session.clone(),
        };
        if self.submissions.send(Purpose::Selection, command, cx) {
            let nav = &mut self.navigation;
            let displaced = nav.deferred_selection || nav.pending.is_some();
            nav.deferred_selection = false;
            nav.pending = Some((token, Pending::Close { close, displaced }));
        } else {
            // Distinguish a refused close from a message that failed to send.
            self.notices.show(CLOSE_BUSY.into(), cx);
        }
    }

    pub(super) fn finish_close(&mut self, close: Close, w: &mut Window, cx: &mut Cx) -> bool {
        // A later edit, reordered pane, replacement Session or changed
        // epoch invalidates the entire operation, including any focus move.
        if self.state(cx).popover.is_some()
            || !self.can_select_tab(cx)
            || self.close_target(close.pane, cx).as_ref() != Some(&close)
            || !close.keys.iter().all(|&key| self.can_remove_tab(key, cx))
        {
            return false;
        }
        let next = match close.next {
            Some(key) => key,
            None => {
                // Keep the old tab until the replacement draft can be opened.
                let Some(key) = self.make_tab(None, w, cx) else {
                    return false;
                };
                if !self.insert_editor(close.origin, key, false, cx) {
                    return false;
                }
                key
            }
        };
        let mut next_layout = self.state(cx).layout.clone();
        for &key in &close.keys {
            next_layout.remove(key);
        }
        if !self.prepare_readers(&next_layout, w, cx) {
            return false;
        }
        if self.notices.read(cx).text.as_deref() == Some(CLOSE_BUSY) {
            self.notices.clear(cx);
        }
        self.remove_tabs(&close.keys, cx);
        self.activate_place(next, Activation::Accepted, w, cx);
        self.focus_editor(w, cx);
        true
    }

    fn remove_tabs(&mut self, keys: &[TabId], cx: &mut App) {
        for &id in keys {
            self.window_state
                .update(cx, |state, _| state.layout.remove(id));
            self.readers.remove(id);
            if self.state(cx).remote == Some(id) {
                self.window_state.update(cx, |state, _| state.remote = None);
            }
            self.remove_tab(id, cx);
            if id == self.state(cx).active {
                self.window_state.update(cx, |state, _| state.active = 0);
            }
            self.pages.update(cx, |pages, _| pages.remove_tab(id));
        }
    }

    pub(in crate::desktop) fn close_tab(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if self.readers.contains(key) {
            if !self.can_select_tab(cx) || !self.dismiss(cx) {
                return;
            }
            if self.state(cx).layout.keys().len() == 1 {
                self.open(None, true, w, cx);
                if self.state(cx).focused_tab() == key {
                    return;
                }
            }
            self.close_reader_tabs(&[key], w, cx);
            return;
        }
        if self.state(cx).layout.keys().len() == 1
            && self.tab(key, cx).is_some_and(|t| t.session.is_none())
        {
            return;
        }
        if self.state(cx).on_remote_tab()
            || (self.state(cx).focused_tab() != key
                && self
                    .state(cx)
                    .layout
                    .pane(key)
                    .is_some_and(|p| p.current == key))
        {
            self.close_reader_tabs(&[key], w, cx);
        } else if self.state(cx).active == key {
            self.request_close_selection(false, cx);
        } else {
            self.retire_tab(key, w, cx);
        }
    }

    fn close_reader_tabs(&mut self, keys: &[TabId], w: &mut Window, cx: &mut Cx) {
        if !self.can_select_tab(cx) || !self.dismiss(cx) {
            return;
        }
        if !keys
            .iter()
            .all(|&key| self.readers.contains(key) || self.can_remove_tab(key, cx))
        {
            return;
        }
        let mut layout = self.state(cx).layout.clone();
        let mut focus = Some(self.state(cx).focused_tab());
        for &key in keys {
            let next = layout.remove(key);
            if focus == Some(key) {
                focus = next;
            }
        }
        let Some(focus) = focus else {
            return;
        };
        if !self.prepare_readers(&layout, w, cx) {
            return;
        }
        let changed = self.state(cx).focused_tab() != focus;
        self.remove_tabs(keys, cx);
        if changed {
            self.activate(focus, w, cx);
            self.focus_editor(w, cx);
        } else {
            self.sync_surface(w, cx);
        }
    }

    pub(in crate::desktop) fn close_pane(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if !self.state(cx).layout.split() || !self.can_select_tab(cx) || !self.dismiss(cx) {
            return;
        }
        let Some(pane) = self.state(cx).layout.pane(key) else {
            return;
        };
        if pane.current != key {
            return;
        }
        if self.state(cx).on_remote_tab() || self.readers.contains(pane.current) {
            return self.close_reader_tabs(&pane.tabs.clone(), w, cx);
        }
        if pane.tabs.contains(&self.state(cx).active) {
            self.request_close_selection(true, cx);
            return;
        }
        let keys = pane.tabs.clone();
        if !keys.iter().all(|&id| self.can_remove_tab(id, cx)) {
            cx.notify();
            return;
        }
        self.remove_tabs(&keys, cx);
        self.activate(self.state(cx).active, w, cx);
        self.focus_editor(w, cx);
    }

    pub(in crate::desktop) fn retire_tab(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if self.can_remove_tab(key, cx) {
            self.forget_tab(key, None, w, cx);
        } else {
            cx.notify();
        }
    }
}
