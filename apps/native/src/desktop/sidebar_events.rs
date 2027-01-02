use super::*;

impl Desktop {
    pub(super) fn sidebar_event(&mut self, event: &SidebarEvent, w: &mut Window, cx: &mut Cx) {
        use SidebarEvent::*;
        match event {
            Dismiss => {
                self.dismiss(cx);
            }
            FocusEditor => self.focus_editor(w, cx),
            CoverPages => self.pages.update(cx, |pages, _| pages.cover()),
            SaveLayout => self.schedule_layout(w, cx),
            ToggleArchive => {
                if self.dismiss(cx) {
                    self.archive.update(cx, |archive, cx| {
                        archive.set_tray(archive.tray().is_none(), cx)
                    });
                }
            }
            Activity(value) => {
                if self.dismiss(cx) {
                    self.sidebar
                        .update(cx, |s, cx| s.sidebar_setting(*value, None, cx));
                }
            }
            ActivityOptions(bounds) => {
                let opener = w.focused(cx);
                self.toggle(Popover::Activity, w, cx);
                if self.state(cx).popover == Some(Popover::Activity) {
                    self.anchor(*bounds, "activity-options".into(), cx);
                    self.sidebar.update(cx, |s, cx| s.prepare_filter_labels(cx));
                    if w.last_input_was_keyboard() {
                        self.window_state.update(cx, |s, _| s.menu_return = opener);
                        let first = cx.focus_handle();
                        first.focus(w, cx);
                        self.sidebar
                            .update(cx, |s, _| s.sidebar_state.view_first = Some(first));
                    }
                }
            }
            AddProject => {
                if self.dismiss(cx) {
                    self.launch
                        .update(cx, |launch, cx| launch.choose_folder(true, w, cx));
                }
            }
            Search => {
                if self.dismiss(cx) {
                    self.show_search(false, w, cx);
                }
            }
            Extensions => {
                if self.dismiss(cx) {
                    self.show_extensions(None, w, cx);
                }
            }
            New => {
                if self.dismiss(cx) {
                    self.open(None, false, w, cx);
                }
            }
            StartIn(project) => {
                if !self.dismiss(cx) {
                    return;
                }
                let root = if let Some(id) = project {
                    let Some(row) = self
                        .model
                        .read(cx)
                        .snapshot
                        .projects
                        .iter()
                        .find(|p| &p.id == id)
                    else {
                        return;
                    };
                    row.root.clone()
                } else {
                    String::new()
                };
                self.open(None, false, w, cx);
                if self
                    .tab(self.state(cx).active, cx)
                    .is_some_and(|t| t.session.is_none() && t.sending.is_none() && !t.intake.busy())
                {
                    self.launch.update(cx, |launch, cx| {
                        launch.configure_workspace(root, project.clone(), cx)
                    });
                }
            }
            Select(session) => {
                if self.dismiss(cx) {
                    self.open(Some(session.clone()), false, w, cx);
                }
            }
            Open(session, new) => {
                self.open(Some(session.clone()), *new, w, cx);
            }
            QuickArchive(session) => {
                self.toggle(Popover::Session(session.clone()), w, cx);
                self.sidebar
                    .update(cx, |s, cx| s.request_session_archive(session, w, cx));
            }
            Fork(target) => self.fork_from_menu(target, w, cx),
            Peer(peer, label, target) => {
                self.open_peer_at(peer.clone(), label.clone(), target.clone(), w, cx)
            }
            Tray(target, restore) => {
                if self.can_select_tab(cx) {
                    self.sidebar.update(cx, |s, cx| match (target, restore) {
                        (sidebar::ArchiveTarget::Local(id, stamp), false) => {
                            s.read_from_tray(id, stamp, w, cx)
                        }
                        (sidebar::ArchiveTarget::Local(id, stamp), true) => {
                            s.restore_from_tray(id, stamp, w, cx)
                        }
                        (sidebar::ArchiveTarget::Peer(row), false) => {
                            s.read_peer_archive(row, w, cx)
                        }
                        (sidebar::ArchiveTarget::Peer(row), true) => {
                            s.restore_peer_archive(row, w, cx)
                        }
                    });
                }
            }
            ReadArchive(row) => self.open_archived(row.clone(), w, cx),
            CancelWait(request) => self.cancel_wait(request, None, w, cx),
            Toggle(which) => {
                let opener = w.focused(cx);
                self.toggle(which.clone(), w, cx);
                if matches!(which, Popover::Project(_))
                    && w.last_input_was_keyboard()
                    && self.state(cx).popover.as_ref() == Some(which)
                {
                    self.window_state.update(cx, |s, _| s.menu_return = opener);
                }
            }
            SessionMenu(which) => self.session_actions(which.clone(), w, cx),
            Anchor(bounds, name) => self.anchor(*bounds, name.clone(), cx),
            MenuAction(action) => {
                if self.dismiss_action(w, cx) {
                    self.sidebar.update(cx, |s, cx| action(s, w, cx));
                    cx.notify();
                }
            }
        }
    }
    pub(super) fn session_actions(&mut self, which: Popover, w: &mut Window, cx: &mut Cx) {
        let focus = w.focused(cx);
        self.toggle(which.clone(), w, cx);
        if w.last_input_was_keyboard() && self.state(cx).popover.as_ref() == Some(&which) {
            self.window_state.update(cx, |s, _| s.menu_return = focus);
            self.sidebar
                .read(cx)
                .session_menu_rename
                .clone()
                .focus(w, cx);
        }
    }
    pub(super) fn toggle_sidebar(&mut self, window: &Window, cx: &mut Cx) {
        self.window_state
            .update(cx, |state, _| state.peek = Default::default());
        let shown = self.window_state.update(cx, |s, _| {
            s.sidebar = !s.sidebar;
            s.sidebar
        });
        self.schedule_layout(window, cx);
        if !shown {
            self.archive
                .update(cx, |archive, cx| archive.set_tray(false, cx));
        }
        cx.notify();
    }
    pub(super) fn settle_archive_undo(&mut self, window: &mut Window, cx: &mut Cx) {
        if let Some(session) = self.sidebar.update(cx, |s, cx| {
            s.publish_undo(self.state(cx).navigation_revision, window, cx)
        }) && self.submissions.read(cx).online
            && !self.closing()
            && !self.state(cx).covered()
            && self.state(cx).popover.is_none()
            && !self.pages.read(cx).is_expanded()
            && self.can_select_tab(cx)
            && self
                .model
                .read(cx)
                .session(&session)
                .is_some_and(|s| s.archive.is_none() && s.side_chat_parent_id.is_none())
        {
            // Keep the fallback tab and its draft intact.
            self.open(Some(session), true, window, cx);
        }
    }
    /// Returns whether it found another selection than the last call.
    pub(super) fn sync_selection(&self, cx: &mut App) -> bool {
        let state = self.state(cx);
        let tab = self.tab(state.active, cx);
        let peer_selection = self
            .readers
            .selected(state.remote)
            .map(|(p, d)| (p.clone(), d.clone()));
        let reader = self.focused_peer(cx).map(Entity::downgrade);
        let attachment = self.attachment_open(cx);
        let expanded = self.expanded_preview(cx);
        let gallery = state
            .visible_tabs(&self.tabs)
            .any(|key| self.tabs[&key].read(cx).media.read(cx).gallery_open());
        let find = self.visible_find(cx);
        let visible: Vec<_> = state
            .visible_tabs(&self.tabs)
            .flat_map(|key| std::iter::once(key).chain(self.side_of(key, cx)))
            .filter(|key| self.visible_conversation(*key, cx))
            .collect();
        let active_views = visible
            .iter()
            .copied()
            .filter(|key| self.active_conversation(*key, cx))
            .collect();
        let side_focus = self.side_focus(cx).cloned();
        let session = tab.and_then(|t| t.session.clone());
        let draft = tab.is_some_and(|t| t.session.is_none());
        let archive =
            tab.and_then(|t| t.archive.as_ref())
                .map(|a| window_state::ArchiveSelection {
                    epoch: a.epoch.clone(),
                    observed: a.observed,
                    archived_at_ms: a.details.archived_at_ms,
                });
        self.window_state.update(cx, |s, _| {
            let moved = s.session != session
                || s.reader != reader
                || s.find != find
                || s.visible != visible
                || s.active_views != active_views;
            s.session = session;
            s.draft = draft;
            s.archive = archive;

            s.peer_selection = peer_selection;
            s.reader = reader;
            s.side_focus = side_focus;
            s.find = find;
            s.visible = visible;
            s.active_views = active_views;
            s.attachment = attachment;
            s.expanded = expanded;
            s.gallery = gallery;
            moved
        })
    }
    pub(super) fn rebuild_sidebar(&self, cx: &mut App) {
        self.sync_selection(cx);
        self.sidebar.update(cx, |s, cx| s.rebuild_sidebar(cx));
    }
    pub(super) fn session_menu(&self, id: &str, p: Palette, w: &mut Window, cx: &mut Cx) -> Div {
        let fork = self
            .model
            .read(cx)
            .session(id)
            .and_then(|row| self.menu_fork_target(row, cx));
        self.sidebar
            .update(cx, |s, cx| s.session_menu(id, fork, p, w, cx))
    }
}
