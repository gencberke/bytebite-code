use super::*;
use bytebite_code_contracts::WorkspaceCheckout;

/// Activity observes the local Git HEADs only while the list is on screen.
/// A burst of events during one read needs just one more pass.
#[derive(Default)]
pub(super) struct Checkouts {
    pub(super) values: HashMap<String, WorkspaceCheckout>,
    pub(super) active: bool,
    reading: bool,
    pending: bool,
}

impl Sidebar {
    pub(super) fn watch_activity_checkouts(&mut self, visible: bool, cx: &mut Cx) {
        let state = &mut self.sidebar_state.checkouts;
        if state.active == visible {
            return;
        }
        state.active = visible;
        if visible {
            self.refresh_activity_checkouts(cx);
        } else {
            state.pending = false;
        }
    }

    pub(in crate::desktop) fn new_activity_workspace(&self, workspace: &str, cx: &App) -> bool {
        self.sidebar_state.checkouts.active
            && !workspace.is_empty()
            && !self
                .services
                .model
                .read(cx)
                .snapshot
                .sessions
                .iter()
                .any(|old| old.workspace == workspace && old.archive.is_none())
    }

    pub(in crate::desktop) fn refresh_activity_checkouts(&mut self, cx: &mut Cx) {
        let state = &mut self.sidebar_state.checkouts;
        if !state.active || !self.activity {
            return;
        }
        if state.reading {
            state.pending = true;
            return;
        }
        state.reading = true;
        let engine = self.host.workspace.clone();
        let read = tokio::task::spawn_blocking(move || engine.read_session_checkouts());
        cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.sidebar_state.checkouts;
                state.reading = false;
                if !state.active || !this.activity {
                    state.pending = false;
                    return;
                }
                if std::mem::take(&mut state.pending) {
                    this.refresh_activity_checkouts(cx);
                    return;
                }
                if let Ok(Ok(entries)) = result {
                    let values = entries
                        .into_iter()
                        .map(|entry| (entry.workspace, entry.checkout))
                        .collect::<HashMap<_, _>>();
                    if state.values != values {
                        state.values = values;
                        this.rebuild_sidebar(cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(in crate::desktop) fn activity_worktree(&self, workspace: &str) -> Option<&str> {
        if !self.activity {
            return None;
        }
        self.sidebar_state
            .checkouts
            .values
            .get(workspace)
            .filter(|checkout| checkout.is_worktree && !checkout.label.trim().is_empty())
            .map(|checkout| checkout.label.as_str())
    }
}
