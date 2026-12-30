//! Connect palette choices to the same guarded actions used by the window.
use super::*;
use crate::search::{PaletteAction, SearchContext};

impl Desktop {
    /// Find shares the workspace with editable fields. A click outside the
    /// bar has already chosen where the next keystroke should go.
    pub(in crate::desktop) fn close_search(&mut self, window: &mut Window, cx: &mut Cx) {
        let Some(search) = self.search.take() else {
            return;
        };
        let restore = !search.read(cx).is_find() || search.read(cx).focused(window, cx);
        self.sync_surface(window, cx);
        if restore {
            self.focus_editor(window, cx);
        }
    }

    pub(in crate::desktop) fn show_search(
        &mut self,
        current: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.settings || self.onboarding() || self.peer.is_some() || !self.dismiss(cx) {
            return;
        }
        let mut active = self.tabs.get(&self.active).and_then(|t| t.session.clone());
        if current && active.is_none() {
            return;
        }
        let mut finding = current;
        let epoch = self.model.snapshot.epoch.clone();
        let turn = self
            .tabs
            .get(&self.active)
            .and_then(Tab::active_turn)
            .filter(|turn| turn.status == TurnStatus::Working)
            .map(|turn| turn.id.clone());
        let context = SearchContext::new(
            &self.model,
            active.clone(),
            self.adjacent_session(0),
            turn,
            self.fork_point(self.active, None),
            sidebar::provider_mark,
            self.search_picks.clone(),
        );
        let session = if current { active.clone() } else { None };
        let search = cx.new(|cx| {
            SearchView::new(
                self.host.workspace.clone(),
                self.remote.clone(),
                context,
                session,
                self.palette,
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
                let selected = this.tabs.get(&this.active).and_then(|t| t.session.clone());
                if matches!(event, SearchEvent::Close)
                    || epoch != this.model.snapshot.epoch
                    || selected != active
                {
                    this.close_search(window, cx);
                    return;
                }
                match event {
                    SearchEvent::Close => return,
                    SearchEvent::ClearReveal => return cx.notify(),
                    SearchEvent::OpenPeer(choice) => {
                        if finding || !source.read(cx).current_choice(choice, source.entity_id()) {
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
                    SearchEvent::Open {
                        session_id,
                        turn_position,
                        hit,
                    } => {
                        if !SearchContext::available(&this.model.snapshot, session_id)
                            || (finding && active.as_ref() != Some(session_id))
                        {
                            source.update(cx, |view, cx| view.unavailable(window, cx));
                            return;
                        }
                        if !finding {
                            this.open(Some(session_id.clone()), false, window, cx);
                            if this.tabs.get(&this.active).and_then(|t| t.session.as_ref())
                                != Some(session_id)
                            {
                                source.update(cx, |view, cx| view.unavailable(window, cx));
                                return;
                            }
                            this.search_picks
                                .remember(source.read(cx).query(), session_id);
                            active = Some(session_id.clone());
                        }
                        if let Some(position) = turn_position {
                            finding = true;
                            this.search = Some(source.clone());
                            // An ordinary Find result can arrive after the user
                            // moved to another editor. Only the transition
                            // from the modal palette owns keyboard focus.
                            if let Some(hit) = hit {
                                source.update(cx, |view, cx| view.reveal_hit(hit, window, cx));
                            }
                            this.load(this.active, Some(*position), window, cx);
                        }
                    }
                    SearchEvent::Run(action) => {
                        this.search = None;
                        this.focus_editor(window, cx);
                        this.run_search_action(action, window, cx);
                    }
                }
                this.sync_surface(window, cx);
            },
        )
        .detach();
        self.search = Some(search);
        self.pages.clear();
        self.sync_surface(window, cx);
    }

    fn run_search_action(&mut self, action: &PaletteAction, window: &mut Window, cx: &mut Cx) {
        use PaletteAction::*;
        match action {
            Waiting(session) => {
                if self.adjacent_session(0).as_ref() == Some(session) {
                    self.open(Some(session.clone()), false, window, cx);
                }
            }
            NewSession => self.open(None, false, window, cx),
            Project(project) => {
                let Some(root) = self
                    .model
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
                    .tabs
                    .get(&self.active)
                    .is_some_and(|t| t.session.is_none() && t.sending.is_none() && !t.intake.busy())
                {
                    self.configure_workspace(root, Some(project.clone()), cx);
                }
            }
            AddProject => self.choose_folder(true, window, cx),
            Settings(page) => {
                self.show_settings(false, window, cx);
                if let Some(page) = page {
                    self.preferences
                        .update(cx, |view, cx| view.select(*page, cx));
                }
            }
            Theme(mode) => {
                let mut prefs = theme::appearance_from_settings(&self.model.settings);
                prefs.mode = *mode;
                self.send(
                    Command::SaveSetting {
                        command_id: id(),
                        setting: Setting {
                            key: bytebite_code_contracts::APPEARANCE_SETTING_KEY.into(),
                            value: serde_json::json!(prefs),
                        },
                    },
                    cx,
                );
            }
            ToggleSidebar => self.toggle_sidebar(window, cx),
            Sidebar(activity) => self.sidebar_setting(*activity, None, cx),
            Shortcuts => self.toggle(Popover::Shortcuts, window, cx),
            _ => {
                let Some(s) = self.summary(self.active).filter(|s| s.archive.is_none()) else {
                    return;
                };
                let session_id = s.id.clone();
                match action {
                    Stop(turn) => self.interrupt(self.active, turn, cx),
                    Find => self.show_search(true, window, cx),
                    Changes => self.toggle_changes(window, cx),
                    Files => {
                        self.show_inspector = true;
                        self.sync_surface(window, cx);
                        self.inspector
                            .update(cx, |view, cx| view.browse_files(window, cx));
                    }
                    _ if s.delegated_by.is_some() => {}
                    Fork(point) => self.create_fork(self.active, &session_id, point, false, cx),
                    Pin(pinned) if s.pinned != *pinned => {
                        self.send(
                            Command::PinSession {
                                command_id: id(),
                                session_id,
                                pinned: *pinned,
                            },
                            cx,
                        );
                    }
                    Unread(unread) if s.unread != *unread => {
                        self.send(
                            Command::MarkSession {
                                command_id: id(),
                                session_id,
                                unread: *unread,
                            },
                            cx,
                        );
                    }
                    Promote(folder) if s.project_id.is_none() && s.workspace == *folder => {
                        self.send(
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
                        self.palette_session_dialog(&session_id, action, window, cx);
                    }
                    _ => {}
                }
            }
        }
    }
}
