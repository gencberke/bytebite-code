//! Revocation removes a registration as a whole, including hidden tabs.
//! It is not a user close: no prompts, automatic reconnection or transfer
//! of private work to the next computer.
use super::*;

impl Desktop {
    // None means explicit local sign-out. An inconclusive directory refresh
    // can suspend listing, but never authorizes destroying a visit.
    pub(in crate::desktop) fn retire_readers(
        &mut self,
        directory: Option<&crate::remote::Directory>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.navigation.retain_grants(directory);
        let old = self.state(cx).focused_tab();
        let mut gone = Vec::new();
        self.readers.entries.retain(|&key, tab| {
            if directory.is_some_and(|d| d.retains_read_grant(&tab.peer)) {
                return true;
            }
            if let Some(view) = &tab.view {
                view.update(cx, |v, cx| v.end_access(cx));
            }
            gone.push(key);
            false
        });
        if gone.is_empty() {
            return;
        }
        self.moved(cx);
        self.supersede_traversal();
        // A hash map must not decide which neighboring tab survives.
        gone.sort_unstable();
        let displaced = self
            .state(cx)
            .layout
            .panes
            .iter()
            .filter(|p| gone.binary_search(&p.current).is_ok())
            .map(|p| p.slot)
            .collect::<Vec<_>>();
        let mut focus = Some(old);
        for key in gone {
            let next = self
                .window_state
                .update(cx, |state, _| state.layout.remove(key));
            if focus == Some(key) {
                focus = next;
            }
            self.pages.update(cx, |pages, _| pages.remove_tab(key));
        }
        // Never open a different computer as a side effect of revocation.
        // A surviving mounted pane can keep focus. A hidden remote-only
        // neighbor remains a destination with an explicit retry.
        self.window_state.update(cx, |state, _| {
            for pane in &mut state.layout.panes {
                if displaced.contains(&pane.slot)
                    && self
                        .readers
                        .entries
                        .get(&pane.current)
                        .is_some_and(|t| t.view.is_none())
                    && let Some(&local) = pane.tabs.iter().find(|k| self.tabs.contains_key(k))
                {
                    if focus == Some(pane.current) {
                        focus = Some(local);
                    }
                    pane.current = local;
                }
            }
        });
        if focus.is_none()
            && let Some(key) = self.make_tab(None, window, cx)
        {
            if self
                .window_state
                .update(cx, |state, _| state.layout.open(0, key, false))
            {
                focus = Some(key);
            } else {
                self.remove_tab(key, cx);
            }
        }
        let changed = focus != Some(old);
        if changed {
            self.branches.navigated();
            self.escape = None;
            let remote = focus.filter(|&key| self.readers.contains(key));
            self.window_state
                .update(cx, |state, _| state.remote = remote);
            self.sidebar.update(cx, |s, cx| {
                s.sidebar_state.visiting_archive = self
                    .readers
                    .selected(self.state(cx).remote)
                    .is_some_and(|(_, t)| t.archived)
            });
            if !self.state(cx).on_remote_tab() {
                self.window_state
                    .update(cx, |state, _| state.active = focus.unwrap_or_default());
                self.resume_local_selection(cx);
            }
        }
        self.rebuild_sidebar(cx);
        self.sync_surface(window, cx);
        if changed && self.state(cx).popover.is_none() && self.search.is_none() {
            self.focus_editor(window, cx);
        }
        cx.notify();
    }
}
