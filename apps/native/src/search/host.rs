//! Connect palette choices to the same guarded actions used by the window.
use super::*;
use crate::desktop::conversation::loading::Reveal;
use crate::search::{PaletteAction, SearchContext};
use bytebite_code_native::notices::NoticeSink;

/// The palette can outlive a request, change query, or be replaced entirely.
/// Keep only the identity and the checked hit until selection is confirmed.
pub(super) struct Selection {
    view: gpui::EntityId,
    generation: u64,
    origin: TabId,
    revision: u64,
    epoch: String,
    pub(super) session: String,
    hit: Option<Box<bytebite_code_contracts::SessionFindResults>>,
    pub(super) displaced: bool,
    pub(super) expired: bool,
}

impl Desktop {
    pub(in crate::desktop) fn set_search(
        &mut self,
        search: Option<Entity<SearchView>>,
        cx: &mut App,
    ) -> Option<Entity<SearchView>> {
        self.window_state.update(cx, |state, _| {
            state.searching = search.is_some();
            if !state.searching {
                state.search_return = None;
            }
        });
        std::mem::replace(&mut self.search, search)
    }
    /// Find follows the conversation it searches.
    pub(in crate::desktop) fn refresh_find(
        &self,
        events: &[EngineEvent],
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(search) = &self.search else {
            return;
        };
        let Some(session) = search.read(cx).find_session() else {
            return;
        };
        let message = |kind: &ItemKind| {
            matches!(
                kind,
                ItemKind::UserMessage | ItemKind::AssistantMessage | ItemKind::Plan
            )
        };
        let tab = self.tab(self.state(cx).focused_tab(), cx);
        let history = tab.and_then(|tab| tab.history.as_ref());
        let changed = events.iter().any(|event| match &event.update {
            EngineUpdate::ItemChanged { session_id, item } => {
                session_id == session && item.child_item_id.is_none() && message(&item.kind)
            }
            EngineUpdate::ContentAppended {
                session_id,
                item_id,
                field: bytebite_code_contracts::ContentField::Text,
                ..
            } => {
                // An Item outside the loaded page can be a reply too.
                session_id == session
                    && history
                        .and_then(|history| history.item(item_id))
                        .is_none_or(|item| message(&item.kind))
            }
            _ => false,
        });
        if changed {
            search.update(cx, |view, cx| view.content_changed(window, cx));
        }
    }

    fn load_found(&self, key: TabId, window: &Window, cx: &mut Cx) {
        let reveal = self.search.as_ref().and_then(|s| Reveal::of(s, cx));
        if let (Some(view), Some(reveal)) = (self.tabs.get(&key), reveal) {
            view.update(cx, |tab, cx| tab.load_found(reveal, window, cx));
        }
    }

    /// Find shares the workspace with editable fields. A click outside the
    /// bar has already chosen where the next keystroke should go.
    pub(in crate::desktop) fn close_search(&mut self, window: &mut Window, cx: &mut Cx) {
        let opener = self.state(cx).search_return.clone();
        let Some(search) = self.set_search(None, cx) else {
            return;
        };
        let restore = !search.read(cx).is_find() || search.read(cx).focused(window, cx);
        self.sync_surface(window, cx);
        if restore {
            if let Some(handle) =
                opener.filter(|h| !search.read(cx).is_find() && h.is_rendered(window))
            {
                handle.focus(window, cx);
            } else {
                self.focus_editor(window, cx);
            }
        }
    }

    pub(in crate::desktop) fn show_search(
        &mut self,
        current: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let from_peer = self.state(cx).on_remote_tab();
        if (self.state(cx).settings && (current || !self.preferences.read(cx).can_close()))
            || self.state(cx).onboarding()
            || (current && from_peer)
            || !self.dismiss(cx)
        {
            return;
        }
        // While reading a peer, active is only the parked local cursor.
        let origin = self.state(cx).focused_tab();
        let revision = self.state(cx).navigation_revision;
        let local = self.tab(origin, cx).filter(|_| !from_peer);
        let active = local.and_then(|t| t.session.clone());
        if current && active.is_none() {
            return;
        }
        let epoch = self.model.read(cx).snapshot.epoch.clone();
        let turn = local
            .and_then(Conversation::active_turn)
            .filter(|turn| turn.status == TurnStatus::Working)
            .map(|turn| turn.id.clone());
        let mut context = SearchContext::new(
            self.model.read(cx),
            active.clone(),
            local.and_then(|_| self.sidebar.read(cx).adjacent_session(0, cx)),
            turn,
            local.and_then(|_| self.tab(origin, cx)?.fork_point(None, cx)),
            sidebar::provider_mark,
            self.search_picks.clone(),
        );
        if from_peer {
            context.restrict_to_window();
        } else if self.state(cx).settings {
            context.hide_conversation_tools();
        }
        let session = if current { active.clone() } else { None };
        let opener = window.focused(cx);
        self.window_state
            .update(cx, |state, _| state.search_return = opener);
        let search = cx.new(|cx| {
            SearchView::new(
                self.host.workspace.clone(),
                self.remote.clone(),
                context,
                session,
                Palette::current(cx),
                window,
                cx,
            )
        });
        cx.subscribe_in(
            &search,
            window,
            move |this, source, event: &SearchEvent, window, cx| {
                // Dismissal, switching tabs and replacing the engine all invalidate
                // a delayed lookup, even if its query text happens to match.
                if this.search.as_ref() != Some(source) {
                    return;
                }
                let focused = this.state(cx).focused_tab();
                let peer = this.state(cx).on_remote_tab();
                let selected = this
                    .tab(focused, cx)
                    .filter(|_| !peer)
                    .and_then(|t| t.session.as_deref());
                let finding = source.read(cx).find_session();
                // Opening a message converts this same palette into Find on
                // the accepted local destination, which now owns its events.
                let stale = finding.is_none()
                    && (origin != focused
                        || revision != this.state(cx).navigation_revision
                        || from_peer != peer);
                if matches!(event, SearchEvent::Close)
                    || stale
                    || epoch != this.model.read(cx).snapshot.epoch
                    || selected != finding.or(active.as_deref())
                {
                    this.close_search(window, cx);
                    return;
                }
                match event {
                    SearchEvent::Close => return,
                    SearchEvent::ClearReveal => return cx.notify(),
                    SearchEvent::OpenPeer(choice) => {
                        if finding.is_some()
                            || !source.read(cx).current_choice(choice, source.entity_id())
                        {
                            source.update(cx, |view, cx| view.unavailable(window, cx));
                            return;
                        }
                        this.open_peer_at(
                            choice.peer.clone(),
                            choice.label.clone(),
                            Some(crate::desktop::surfaces::Listed::Search(choice.clone())),
                            window,
                            cx,
                        );
                    }
                    SearchEvent::Open { session_id, hit } => {
                        // Find in an archive names a Session that no list holds.
                        let archive = finding.is_some()
                            && (this.tab(focused, cx)).is_some_and(|t| t.archive.is_some());
                        if !(archive
                            || SearchContext::available(&this.model.read(cx).snapshot, session_id))
                            || finding.is_some_and(|id| id != session_id)
                        {
                            source.update(cx, |view, cx| view.unavailable(window, cx));
                            return;
                        }
                        if finding.is_some() {
                            // Find shares focus with the active editor.
                            this.load_found(focused, window, cx);
                            return;
                        }
                        let selection = Selection {
                            view: source.entity_id(),
                            generation: source.read(cx).generation(),
                            origin,
                            revision,
                            epoch: epoch.clone(),
                            session: session_id.clone(),
                            hit: hit.clone(),
                            expired: false,
                            displaced: this.navigation.pending.is_some()
                                || this.navigation.deferred_selection,
                        };
                        if selected == Some(session_id.as_str()) && !selection.displaced {
                            this.finish_search(selection, true, window, cx);
                        } else {
                            let token = id();
                            source.update(cx, |view, cx| view.wait_for_selection(cx));
                            if this.submissions.send(
                                Purpose::Selection,
                                Command::SelectSession {
                                    command_id: token.clone(),
                                    session_id: Some(session_id.clone()),
                                },
                                cx,
                            ) {
                                this.navigation.deferred_selection = false;
                                this.navigation.pending =
                                    Some((token, Pending::Search(Box::new(selection))));
                            } else {
                                source.update(cx, |view, cx| view.selection_refused(cx));
                            }
                        }
                    }
                    SearchEvent::Run(action) => {
                        if finding.is_some() || (peer && !action.window_command()) {
                            return;
                        }
                        this.close_search(window, cx);
                        this.run_search_action(action, window, cx);
                    }
                }
                this.sync_surface(window, cx);
            },
        )
        .detach();
        self.set_search(Some(search), cx);
        self.pages.update(cx, |pages, _| pages.clear());
        self.sync_surface(window, cx);
    }

    pub(super) fn finish_search(
        &mut self,
        choice: Selection,
        accepted: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let Some(source) = self.search.clone().filter(|s| {
            s.entity_id() == choice.view && s.read(cx).generation() == choice.generation
        }) else {
            return false;
        };
        if choice.expired
            || self.state(cx).focused_tab() != choice.origin
            || self.state(cx).navigation_revision != choice.revision
            || choice.epoch != self.model.read(cx).snapshot.epoch
            || !SearchContext::available(&self.model.read(cx).snapshot, &choice.session)
        {
            source.update(cx, |view, cx| view.unavailable(window, cx));
            return false;
        }
        if accepted {
            self.select(
                Some(choice.session.clone()),
                choice.origin,
                self.state(cx).on_remote_tab(),
                Activation::Accepted,
                window,
                cx,
            );
        }
        let focused = self.state(cx).focused_tab();
        if !accepted
            || self.state(cx).on_remote_tab()
            || self
                .tab(focused, cx)
                .and_then(Conversation::ordinary_session)
                != Some(choice.session.as_str())
        {
            source.update(cx, |view, cx| view.selection_refused(cx));
            return false;
        }
        self.search_picks
            .remember(source.read(cx).query(), &choice.session);
        if let Some(hit) = choice.hit {
            self.set_search(Some(source.clone()), cx);
            source.update(cx, |view, cx| view.reveal_hit(&hit, window, cx));
            self.load_found(focused, window, cx);
        }
        self.sync_surface(window, cx);
        true
    }

    fn run_search_action(&mut self, action: &PaletteAction, window: &mut Window, cx: &mut Cx) {
        use PaletteAction::*;
        match action {
            Waiting(session) => {
                if self.sidebar.read(cx).adjacent_session(0, cx).as_ref() == Some(session) {
                    self.open(Some(session.clone()), false, window, cx);
                }
            }
            NewSession => self.open(None, false, window, cx),
            Project(project) => {
                let Some(root) = self
                    .model
                    .read(cx)
                    .snapshot
                    .projects
                    .iter()
                    .find(|p| p.id == *project)
                    .map(|p| p.root.clone())
                else {
                    return;
                };
                self.open(None, false, window, cx);
                if self
                    .tab(self.state(cx).active, cx)
                    .is_some_and(|t| t.session.is_none() && t.sending.is_none() && !t.intake.busy())
                {
                    self.launch.update(cx, |launch, cx| {
                        launch.configure_workspace(root, Some(project.clone()), cx)
                    });
                }
            }
            AddProject => self
                .launch
                .update(cx, |launch, cx| launch.choose_folder(true, window, cx)),
            Settings(page) => {
                self.show_settings(false, window, cx);
                if self.state(cx).settings
                    && let Some(page) = page
                {
                    self.preferences
                        .update(cx, |view, cx| view.select(*page, cx));
                }
            }
            Theme(mode) => {
                if !self.submissions.read(cx).online
                    || self.closing()
                    || !self
                        .preferences
                        .update(cx, |prefs, cx| prefs.choose_theme(&self.model, *mode, cx))
                {
                    self.notices.show(
                        "The engine is busy or disconnected. Nothing was sent.".into(),
                        cx,
                    );
                }
                cx.notify();
            }
            ToggleSidebar => self.toggle_sidebar(window, cx),
            Sidebar(activity) => self
                .sidebar
                .update(cx, |rail, cx| rail.sidebar_setting(*activity, None, cx)),
            Shortcuts => self.toggle(Popover::Shortcuts, window, cx),
            _ => {
                let Some(s) = self
                    .summary(self.state(cx).active, cx)
                    .filter(|s| s.archive.is_none())
                else {
                    return;
                };
                let session_id = s.id.clone();
                match action {
                    Stop(turn) => {
                        self.stop_turn(self.state(cx).active, turn, cx);
                    }
                    Find => self.show_search(true, window, cx),
                    Changes => self.toggle_changes(window, cx),
                    Files => {
                        self.show_inspector = true;
                        self.sync_surface(window, cx);
                        self.inspector
                            .update(cx, |view, cx| view.browse_files(window, cx));
                    }
                    _ if s.delegated_by.is_some() => {}
                    Fork(point) => {
                        self.create_fork(self.state(cx).active, &session_id, point, false, cx)
                    }
                    Pin(pinned) if s.pinned != *pinned => {
                        self.submissions.send(
                            Purpose::Other,
                            Command::PinSession {
                                command_id: id(),
                                session_id,
                                pinned: *pinned,
                            },
                            cx,
                        );
                    }
                    Unread(unread) if s.unread != *unread => {
                        self.submissions.send(
                            Purpose::Other,
                            Command::MarkSession {
                                command_id: id(),
                                session_id,
                                unread: *unread,
                            },
                            cx,
                        );
                    }
                    Promote(folder) if s.project_id.is_none() && s.workspace == *folder => {
                        self.submissions.send(
                            Purpose::Other,
                            Command::PromoteFolder {
                                command_id: id(),
                                folder: folder.clone(),
                            },
                            cx,
                        );
                    }
                    CopySession => crate::clipboard::write(session_id, cx),
                    CopyThread(thread)
                        if s.provider_conversation_reference.as_ref() == Some(thread) =>
                    {
                        crate::clipboard::write(thread.clone(), cx)
                    }
                    Rename | Delete | Archive => {
                        self.toggle(Popover::Session(session_id.clone()), window, cx);
                        self.sidebar.update(cx, |rail, cx| {
                            rail.palette_session_dialog(&session_id, action, window, cx)
                        });
                    }
                    _ => {}
                }
            }
        }
    }
}
