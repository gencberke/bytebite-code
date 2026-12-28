//! Keep the inspector's file editor, history and task watches in its own pane.
//! The active inspector remains the destination for existing editor actions.
use super::*;

pub(in crate::desktop) struct OtherPanel {
    slot: usize,
    pub(in crate::desktop) view: Entity<Inspector>,
    shown: bool,
    owner: Option<(String, String)>,
    side: bool,
}

impl Desktop {
    pub(super) fn focus_panel(&mut self, slot: usize, window: &mut Window, cx: &mut Cx) {
        let current = self.other_panel.as_ref().map_or(0, |p| 1 - p.slot);
        if current == slot {
            return;
        }
        let panel = self.other_panel.get_or_insert_with(|| OtherPanel {
            slot,
            view: Self::make_inspector(&self.host, window, cx),
            shown: false,
            owner: None,
            side: false,
        });
        std::mem::swap(&mut self.inspector, &mut panel.view);
        std::mem::swap(&mut self.show_inspector, &mut panel.shown);
        std::mem::swap(&mut self.panel_owner, &mut panel.owner);
        std::mem::swap(&mut self.panel_side, &mut panel.side);
        if self.panel_side {
            // The inactive pane cannot mount a side conversation until focused.
            self.panel_owner = None;
        }
        panel.slot = current;
    }

    pub(in crate::desktop) fn panel_for(&self, key: TabId) -> Option<Entity<Inspector>> {
        self.summary(key)?;
        if key == self.active {
            return self.show_inspector.then(|| self.inspector.clone());
        }
        self.other_panel
            .as_ref()
            .filter(|p| p.shown && self.other_tab() == Some(key))
            .map(|p| p.view.clone())
    }

    pub(in crate::desktop) fn sync_other_panel(
        &mut self,
        covered: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let key = self.other_tab();
        let owner = key
            .and_then(|k| self.summary(k))
            .filter(|s| {
                s.side_chat_parent_id.is_none() && s.remote_fork.is_none() && s.archive.is_none()
            })
            .map(|s| (s.id.clone(), s.workspace.clone()));
        if !covered
            && self.other_panel.as_ref().is_some_and(|p| p.owner != owner)
            && let Some((id, workspace)) = &owner
        {
            self.panel_store.bind(id, workspace);
            self.save_panels(cx);
        }
        let Some(other) = &mut self.other_panel else {
            return;
        };
        if !covered && other.owner != owner {
            other.owner = owner;
            let saved = other
                .owner
                .as_ref()
                .and_then(|(id, _)| self.panel_store.get(id));
            other.shown = saved.is_some_and(|p| p.open && !p.side());
            other.side = saved.is_some_and(|p| p.open && p.side());
        }
        if covered || (!other.shown && !other.side) {
            other.view.update(cx, |panel, cx| panel.hide(cx));
            return;
        }
        let view = other.view.clone();
        let summary = key.and_then(|id| self.summary(id));
        let side = key.is_some_and(|key| self.side_shown(key) || self.side_tool_available(key));
        let side_status = key.map_or("New", |key| self.side_status(key));
        view.update(cx, |panel, cx| {
            panel.set_tools(side, side_status, cx);
            panel.sync(
                summary,
                summary.and_then(|s| self.panel_store.get(&s.id)),
                self.palette,
                window,
                cx,
            )
        });
    }

    pub(in crate::desktop) fn other_has_side(&self, source: &Entity<Inspector>) -> bool {
        self.other_panel
            .as_ref()
            .is_some_and(|p| p.side && &p.view == source)
    }

    pub(in crate::desktop) fn strip_for(&self, key: TabId) -> Option<Entity<Inspector>> {
        if key == self.active {
            return (self.panel_side || self.show_inspector).then(|| self.inspector.clone());
        }
        self.other_panel
            .as_ref()
            .filter(|p| (p.side || p.shown) && self.other_tab() == Some(key))
            .map(|p| p.view.clone())
    }

    pub(in crate::desktop) fn focus_inspector_source(
        &mut self,
        source: &Entity<Inspector>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        if self.covered() {
            return false;
        }
        if &self.inspector != source {
            let Some(key) = self
                .other_tab()
                .filter(|key| self.strip_for(*key).as_ref() == Some(source))
            else {
                return false;
            };
            if !self.dismiss(cx) {
                return false;
            }
            self.activate(key, window, cx);
        }
        (self.show_inspector || self.side_shown(self.active)) && &self.inspector == source
    }
}

impl Desktop {
    pub(in crate::desktop) fn reset_panels(&mut self, cx: &mut Cx) {
        self.panel_owner = None;
        self.inspector.update(cx, |v, cx| v.reset_panels(cx));
        if let Some(other) = &mut self.other_panel {
            other.owner = None;
            other.view.update(cx, |v, cx| v.reset_panels(cx));
        }
    }

    pub(in crate::desktop) fn connect_panels(&mut self, cx: &mut Cx) {
        self.panel_store.connect(&self.model);
        self.reset_panels(cx);
        self.save_panels(cx);
        let candidates = self.panel_store.unknown(&self.model);
        if candidates.is_empty() {
            return;
        }
        let connection = self.panel_store.connection;
        let engine = self.host.engine.clone();
        let job = tokio::task::spawn_blocking(move || {
            let mut ids = HashSet::new();
            let mut cursor = None;
            for _ in 0..50 {
                let page = engine
                    .read_archived_sessions(bytebite_code_contracts::ArchivedSessionQuery {
                        cursor,
                        limit: Some(200),
                    })
                    .ok()?;
                ids.extend(page.sessions.into_iter().map(|s| s.session_id));
                cursor = page.next_cursor;
                if cursor.is_none() {
                    return Some(ids);
                }
            }
            None
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(archived)) = job.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.panel_store.connection != connection || this.closing() || !this.online {
                    return;
                }
                this.panel_store.archived.extend(archived);
                for id in candidates {
                    if this.model.session(&id).is_none() && !this.panel_store.archived.contains(&id)
                    {
                        this.panel_store.remove(&id);
                    }
                }
                this.save_panels(cx);
            });
        })
        .detach();
    }

    pub(in crate::desktop) fn closed_side_panel(&mut self, parent: &str) {
        let show = self
            .panel_store
            .get(parent)
            .is_some_and(|p| p.open && !p.side());
        if self
            .panel_owner
            .as_ref()
            .is_some_and(|(id, _)| id == parent)
        {
            self.show_inspector = show;
            self.panel_side = false;
        }
        if let Some(other) = &mut self.other_panel
            && other.owner.as_ref().is_some_and(|(id, _)| id == parent)
        {
            other.shown = show;
            other.side = false;
        }
    }

    pub(in crate::desktop) fn sync_panel_owner(&mut self, w: &mut Window, cx: &mut Cx) {
        let owner = self
            .summary(self.active)
            .filter(|s| {
                s.side_chat_parent_id.is_none() && s.remote_fork.is_none() && s.archive.is_none()
            })
            .map(|s| (s.id.clone(), s.workspace.clone()));
        let changed = self.panel_owner != owner;
        self.panel_owner = owner.clone();
        let Some((id, workspace)) = owner else {
            self.show_inspector = false;
            self.panel_side = false;
            return;
        };
        if changed {
            self.panel_store.bind(&id, &workspace);
            let saved = self.panel_store.get(&id);
            self.show_inspector = saved.is_some_and(|p| p.open && !p.side());
            self.panel_side = saved.is_some_and(|p| p.open && p.side());
            self.save_panels(cx);
        }
        let side = self.side_shown(self.active);
        if self.panel_side
            && !side
            && !self.show_inspector
            && changed
            && self.side_tool_available(self.active)
        {
            let active = self.active;
            cx.defer_in(w, move |this, w, cx| {
                if this.active == active
                    && this.panel_side
                    && !this.show_inspector
                    && !this.covered()
                    && this
                        .summary(active)
                        .is_some_and(|s| s.id == id && s.workspace == workspace)
                    && this.side_tool_available(active)
                {
                    this.open_side(active, w, cx);
                }
            });
            return;
        }
        self.panel_side = side;
        let open = self.show_inspector || side;
        if !changed
            && self.panel_store.get(&id).map_or(open, |saved| {
                saved.open != open || (open && saved.side() != side)
            })
        {
            self.panel_store.visibility(&id, &workspace, open, side);
            self.save_panels(cx);
        }
    }

    pub(in crate::desktop) fn panel_changed(
        &mut self,
        source: &Entity<Inspector>,
        id: &str,
        workspace: &str,
        panel: &crate::inspector::SavedPanel,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.peer.is_some() || !self.online || self.closing() {
            return;
        }
        let valid = self.visible_tabs().any(|key| {
            self.strip_for(key).as_ref() == Some(source)
                && self.summary(key).is_some_and(|s| {
                    s.id == id
                        && s.workspace == workspace
                        && s.side_chat_parent_id.is_none()
                        && s.archive.is_none()
                        && s.remote_fork.is_none()
                })
        });
        if valid {
            self.panel_store.update(id, panel.clone());
            self.save_panels(cx);
            if !panel.side()
                && self.panel_side
                && &self.inspector == source
                && self.panel_store.get(id).is_some_and(|saved| !saved.side())
            {
                self.select_inspector_tab(id);
                self.show_inspector = true;
                self.panel_side = false;
                self.sync_surface(w, cx);
            }
        }
    }

    // One complete setting in flight. The engine sequence is captured on the
    // same worker after the command, so an earlier echo cannot roll back a
    // newer selection, even if its receipt reaches the window first.
    pub(in crate::desktop) fn save_panels(&mut self, cx: &mut Cx) {
        if self
            .model
            .snapshot
            .storage
            .as_ref()
            .is_some_and(|s| s.error.is_some())
        {
            return;
        }
        let Some(command) = self.panel_store.start() else {
            return;
        };
        let token = command.id().to_owned();
        let pending = token.clone();
        let engine = self.host.engine.clone();
        let job = tokio::task::spawn_blocking(move || {
            let receipt = engine.dispatch(command);
            if receipt.accepted && receipt.command_id == token {
                engine.event_sequence().ok()
            } else {
                None
            }
        });
        cx.spawn(async move |this, cx| {
            let through = job.await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                if this.panel_store.finish(&pending, through) {
                    this.save_panels(cx);
                }
                if !this.panel_store.saving()
                    && let Some(tx) = this.panel_drained.take()
                {
                    let _ = tx.try_send(());
                }
                if through.is_none() {
                    this.notice = Some(
                        "Could not save the panel layout. Your open tabs have not changed.".into(),
                    );
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
