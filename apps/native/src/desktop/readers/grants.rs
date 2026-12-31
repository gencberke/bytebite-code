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
        let old = self.focused_tab();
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
        self.navigation.revision += 1;
        self.supersede_traversal();
        // A hash map must not decide which neighboring tab survives.
        gone.sort_unstable();
        let displaced = self
            .layout
            .panes
            .iter()
            .filter(|p| gone.binary_search(&p.current).is_ok())
            .map(|p| p.slot)
            .collect::<Vec<_>>();
        let mut focus = Some(old);
        for key in gone {
            let next = self.layout.remove(key);
            if focus == Some(key) {
                focus = next;
            }
            self.pages.remove_tab(key);
        }
        // Never open a different computer as a side effect of revocation.
        // A surviving mounted pane can keep focus. A hidden remote-only
        // neighbor remains a destination with an explicit retry.
        for pane in &mut self.layout.panes {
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
        if focus.is_none()
            && let Some(key) = self.make_tab(None, window, cx)
        {
            if self.layout.open(0, key, false) {
                focus = Some(key);
            } else {
                self.tabs.remove(&key);
            }
        }
        let changed = focus != Some(old);
        if changed {
            self.branches.navigated();
            self.escape = None;
            self.readers.focused = focus.filter(|&key| self.readers.contains(key));
            self.sidebar_state.visiting_archive =
                self.readers.selected().is_some_and(|(_, t)| t.archived);
            if !self.on_remote_tab() {
                self.active = focus.unwrap_or_default();
                self.resume_local_selection(cx);
            }
        }
        self.rebuild_sidebar(cx);
        self.sync_surface(window, cx);
        if changed && self.popover.is_none() && self.search.is_none() {
            self.focus_editor(window, cx);
        }
        cx.notify();
    }
}
