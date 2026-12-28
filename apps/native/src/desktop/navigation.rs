//! Session navigation keeps tab identity stable while the visible groups change.
use super::*;
mod layout;
mod panels;
mod references;
#[path = "../search/host.rs"]
mod search_host;
pub(super) use layout::{Layout, Pane, Placement};
pub(super) use panels::OtherPanel;
pub(super) use references::{edited_text, editor_text};

#[derive(Clone)]
pub(super) enum TabDrag {
    Tab(TabId),
    Sidebar(String),
}

impl Desktop {
    pub(super) fn visible_tabs(&self) -> impl Iterator<Item = TabId> {
        self.layout.panes.iter().map(|p| p.current)
    }

    pub(super) fn other_tab(&self) -> Option<TabId> {
        self.visible_tabs().find(|k| *k != self.active)
    }

    pub(super) fn make_tab(
        &mut self,
        session: Option<String>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Option<TabId> {
        let target = key_for(session.as_deref());
        let (draft, uncertain) = match self.store.composer(LOCAL, &target) {
            Ok((_, false))
                if session
                    .as_deref()
                    .and_then(|id| self.model.session(id))
                    .is_some_and(|s| s.side_chat_parent_id.is_some()) =>
            {
                (Draft::default(), false)
            }
            Ok(state) => state,
            Err(error) => {
                self.notice = Some(format!("Could not open the saved draft. {error}"));
                cx.notify();
                return None;
            }
        };
        let key = self.next_tab;
        self.next_tab += 1;
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 10)
                .submit_on_enter(true)
                .placeholder(if session.is_some() {
                    "Message ByteBite Code"
                } else {
                    "Describe a task or ask a question"
                })
                .default_value(editor_text(&draft.text))
        });
        let listen = cx.subscribe_in(
            &input,
            window,
            move |this, input, event: &InputEvent, window, cx| {
                if this.tabs.get(&key).is_none_or(|tab| tab.archive.is_some()) {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        let value = input.read(cx).value().to_string();
                        let tab = this.tabs.get_mut(&key).unwrap();
                        if crate::commands::split_session_references(&tab.draft.text).0 != value {
                            tab.draft.text = edited_text(&tab.draft.text, value.clone());
                            let visible =
                                crate::commands::split_session_references(&tab.draft.text).0;
                            if visible != value {
                                input.update(cx, |editor, cx| {
                                    editor.set_value(visible.to_owned(), window, cx)
                                });
                            }
                            if !this.is_side(key) {
                                this.schedule_save(key, window, cx);
                            }
                            if this.active == key {
                                this.suggest(window, cx);
                            }
                            this.escape = None;
                            cx.notify();
                        }
                    }
                    InputEvent::PressEnter { secondary, shift }
                        if !shift && this.active_conversation(key) =>
                    {
                        if !this.covered()
                            && !this.pages.is_expanded()
                            && this.popover.is_none()
                            && !this.suggestions.read(cx).is_open()
                        {
                            this.submit(key, *secondary && !this.is_side(key), window, cx);
                        }
                    }
                    InputEvent::Focus if this.is_side(key) => {
                        this.suggestions.update(cx, |list, cx| list.hide(cx))
                    }
                    InputEvent::Focus if this.other_tab() == Some(key) => {
                        this.activate(key, window, cx)
                    }
                    _ => {}
                }
            },
        );
        let list = ListState::new(0, ListAlignment::Top, px(680.));
        let weak = cx.weak_entity();
        list.set_scroll_handler(move |event, window, cx| {
            let weak = weak.clone();
            let scrolled = event.is_scrolled;
            let older =
                event.visible_range.start <= 2 && event.is_scrolled && !event.is_following_tail;
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if scrolled {
                        this.reader_scrolled(key, window, cx);
                        this.clear_selection_bar(key, cx);
                    }
                    if older {
                        this.older(key, window, cx);
                    }
                    this.prune_pages(key, cx);
                });
            });
        });
        let media = cx.new(|cx| crate::media::Media::new(self.host.engine.clone(), cx));
        cx.observe(&media, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &media,
            window,
            move |this, _, event: &crate::media::MediaEvent, window, cx| {
                let crate::media::MediaEvent::OpenFile { session_id, path } = event;
                if this.summary(key).is_some_and(|s| &s.id == session_id) {
                    this.inspect(key, path.clone(), window, cx);
                }
            },
        )
        .detach();
        self.tabs.insert(
            key,
            Tab {
                archive: None,
                archive_restore: None,
                media,
                conversation: Default::default(),
                session,
                input,
                _listen: listen,
                draft,
                sending: None,
                saving: None,
                intake: Default::default(),
                file_names: HashMap::new(),
                uncertain,
                fault: None,
                history: None,
                side_control: None,
                generation: 0,
                opening: None,
                paging: false,
                list,
                expanded: HashSet::new(),
                pending_branch: None,
            },
        );
        self.restore_file_names(key, cx);
        Some(key)
    }

    pub(super) fn focus_editor(&self, window: &mut Window, cx: &mut Cx) {
        if self.covered() || self.pages.is_expanded() {
            return;
        }
        if let Some(tab) = self
            .tabs
            .get(&self.active)
            .filter(|tab| tab.archive.is_none() && !self.composer_read_only(self.active))
        {
            tab.input.update(cx, |editor, cx| editor.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
    }

    pub(super) fn open_archived(
        &mut self,
        entry: bytebite_code_contracts::ArchivedSession,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let session = entry.session_id.clone();
        if !self.online || self.model.session(&session).is_some() || !self.dismiss(cx) {
            self.notice = Some("The archive changed. Reopen Archived sessions.".into());
            self.sync_surface(w, cx);
            cx.notify();
            return;
        }
        let existing = self
            .tabs
            .iter()
            .find_map(|(&k, t)| (t.session.as_ref() == Some(&session)).then_some(k));
        let key = if let Some(key) = existing {
            if self.tabs[&key].archive.is_none() {
                self.notice = Some("Finish closing the previous session tab first.".into());
                self.sync_surface(w, cx);
                cx.notify();
                return;
            }
            key
        } else {
            let Some(key) = self.make_tab(Some(session), w, cx) else {
                self.sync_surface(w, cx);
                return;
            };
            self.layout.open(self.active, key, false);
            key
        };
        let tab = self.tabs.get_mut(&key).unwrap();
        tab.archive = Some(entry);
        tab.history = None;
        tab.list.reset(0);
        self.load(key, None, w, cx);
        self.activate(key, w, cx);
        self.focus_editor(w, cx);
    }

    pub(super) fn open(
        &mut self,
        session: Option<String>,
        new_tab: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.select(session, self.active, new_tab, true, window, cx);
    }

    fn select(
        &mut self,
        session: Option<String>,
        anchor: TabId,
        new_tab: bool,
        record: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.dismiss(cx) || self.settings && !self.preferences.read(cx).can_close() {
            return;
        }
        if let Some(parent) = session
            .as_deref()
            .and_then(|s| self.model.session(s))
            .filter(|s| s.side_chat_expires_at_ms.is_none())
            .and_then(|s| s.side_chat_parent_id.clone())
        {
            if self
                .model
                .session(&parent)
                .is_some_and(|s| s.side_chat_parent_id.is_none() && s.archive.is_none())
            {
                self.select(Some(parent.clone()), anchor, new_tab, record, window, cx);
                if self.summary(self.active).is_some_and(|s| s.id == parent) {
                    self.open_side(self.active, window, cx);
                }
            }
            return;
        }
        if session
            .as_deref()
            .and_then(|s| self.model.session(s))
            .is_some_and(|s| s.side_chat_parent_id.is_some())
        {
            return;
        }
        let old = self.tabs.get(&self.active).map(|tab| tab.session.clone());
        if session
            .as_ref()
            .is_some_and(|s| self.model.session(s).is_none())
        {
            self.notice = Some("This session is no longer available.".into());
            cx.notify();
            return;
        }
        let existing = self
            .tabs
            .iter()
            .find_map(|(&key, tab)| (tab.session == session).then_some(key));
        let key = if let Some(key) = existing {
            key
        } else {
            let Some(key) = self.make_tab(session.clone(), window, cx) else {
                return;
            };
            let replace = !new_tab && self.can_remove_tab(anchor, cx);
            self.layout.open(anchor, key, replace);
            if replace {
                self.tabs.remove(&anchor);
                self.pages.remove_tab(anchor);
            }
            if session.is_some() {
                self.load(key, None, window, cx);
            }
            key
        };
        if record
            && let Some(old) = old
            && old != session
        {
            if self.back.len() >= 100 {
                self.back.remove(0);
            }
            self.back.push(old);
            self.forward.clear();
        }
        self.settings = false;
        self.library = false;
        self.search = None;
        self.activate(key, window, cx);
        self.focus_editor(window, cx);
    }

    pub(super) fn activate(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let Some(target) = self.tabs.get(&key) else {
            return;
        };
        let session_id = target.session.clone();
        let Some(slot) = self.layout.select(key) else {
            return;
        };
        self.pages.collapse();
        self.focus_panel(slot, window, cx);
        self.pages
            .retain_tabs(&self.visible_tabs().collect::<Vec<_>>());
        if self.active != key {
            self.clear_selection_bar(self.active, cx);
            self.branches.navigated();
            let returning = self.active != 0;
            self.active = key;
            self.reveal_sidebar_selection();
            self.escape = None;
            if session_id.is_some() {
                self.remember_session_project();
            } else if returning {
                // Explicit project buttons choose their target in this same turn.
                self.restore_when_returning(key, window, cx);
            }
            self.send(
                Command::SelectSession {
                    command_id: id(),
                    session_id: self.selection_target(session_id),
                },
                cx,
            );
        }
        self.dismiss(cx);
        self.sync_surface(window, cx);
    }

    pub(super) fn navigate(&mut self, back: bool, window: &mut Window, cx: &mut Cx) {
        let current = self.tabs.get(&self.active).map(|tab| tab.session.clone());
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        while let Some(session) = from.pop() {
            if session
                .as_ref()
                .is_some_and(|s| self.model.session(s).is_none())
            {
                continue;
            }
            if let Some(current) = current {
                to.push(current);
            }
            self.select(session, self.active, false, false, window, cx);
            return;
        }
        cx.notify();
    }

    pub(super) fn cycle(&mut self, reverse: bool, window: &mut Window, cx: &mut Cx) {
        let keys = self.layout.keys();
        if keys.len() < 2 {
            return;
        }
        if let Some(index) = keys.iter().position(|key| *key == self.active) {
            let n = keys.len();
            let i = (index + if reverse { n - 1 } else { 1 }) % n;
            self.activate(keys[i], window, cx);
            self.focus_editor(window, cx);
        }
    }

    pub(super) fn draft_beside(&mut self, anchor: TabId, w: &mut Window, cx: &mut Cx) {
        if self.visible_tabs().any(|id| id == anchor) {
            self.select(None, anchor, true, true, w, cx);
        }
    }

    fn can_remove_tab(&mut self, key: TabId, cx: &mut Cx) -> bool {
        let Some(tab) = self.tabs.get(&key) else {
            return false;
        };
        if tab.sending.is_some() || tab.intake.busy() {
            self.notice =
                Some("Waiting for delivery confirmation. You can switch tabs meanwhile.".into());
            cx.notify();
            return false;
        }
        self.allow_queue_close(key, cx) && self.persist(key)
    }

    pub(super) fn close_tab(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        if self.layout.keys().len() == 1 && self.tabs.get(&key).is_some_and(|t| t.session.is_none())
        {
            return;
        }
        if !self.can_remove_tab(key, cx) {
            cx.notify();
            return;
        }
        self.forget_tab(key, None, window, cx);
    }

    pub(super) fn close_pane(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if !self.layout.split() || self.covered() || !self.dismiss(cx) {
            return;
        }
        let Some(pane) = self.layout.pane(key) else {
            return;
        };
        let keys = pane.tabs.clone();
        // All drafts and queued edits must be safe before removing the first tab.
        if !keys.iter().all(|id| self.can_remove_tab(*id, cx)) {
            cx.notify();
            return;
        }
        for id in keys {
            self.layout.remove(id);
            self.tabs.remove(&id);
            self.pages.remove_tab(id);
        }
        self.activate(self.layout.panes[0].current, w, cx);
        self.focus_editor(w, cx);
    }

    pub(super) fn forget_tab(
        &mut self,
        key: TabId,
        preferred: Option<TabId>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.tabs.remove(&key).is_none() {
            return;
        }
        self.pages.remove_tab(key);
        if self.layout.pane(key).is_none() {
            return;
        }
        let next = self.layout.remove(key);
        if let Some(next) = next {
            let focused = if self.active == key {
                preferred.unwrap_or(next)
            } else {
                self.active
            };
            if focused != self.active {
                self.activate(focused, window, cx);
                self.focus_editor(window, cx);
            } else {
                self.pages
                    .retain_tabs(&self.visible_tabs().collect::<Vec<_>>());
                self.sync_surface(window, cx);
            }
        } else {
            self.active = 0;
            self.open(None, true, window, cx);
        }
    }

    pub(super) fn toggle_split(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.layout.split() {
            self.layout.join(self.active);
        } else if let Some(other) = self
            .layout
            .keys()
            .into_iter()
            .rev()
            .find(|k| *k != self.active)
        {
            let slot = self.layout.panes[0].slot;
            if let Some((layout, _)) =
                self.layout
                    .placed(other, slot, Placement::Right, false, self.active)
            {
                self.layout = layout;
            }
        } else {
            let other = if self
                .tabs
                .get(&self.active)
                .is_some_and(|t| t.session.is_some())
            {
                None
            } else if let Some(session) = self
                .model
                .snapshot
                .sessions
                .iter()
                .find(|s| s.side_chat_parent_id.is_none())
            {
                Some(session.id.clone())
            } else {
                return;
            };
            let first = self.active;
            self.open(other, true, window, cx);
            if first == self.active || first == 0 {
                return;
            }
            let slot = self.layout.panes[0].slot;
            if let Some((layout, _)) =
                self.layout
                    .placed(self.active, slot, Placement::Right, false, self.active)
            {
                self.layout = layout;
            }
        }
        self.activate(self.active, window, cx);
    }

    pub(super) fn drag_key(&self, drag: &TabDrag) -> Option<TabId> {
        match drag {
            TabDrag::Tab(key) => self.layout.pane(*key).map(|_| *key),
            TabDrag::Sidebar(session) => {
                self.model
                    .session(session)
                    .filter(|s| s.archive.is_none() && s.side_chat_parent_id.is_none())?;
                Some(
                    self.tabs
                        .iter()
                        .find_map(|(&key, t)| (t.session.as_ref() == Some(session)).then_some(key))
                        .unwrap_or(self.next_tab),
                )
            }
        }
    }

    pub(super) fn place_tab(
        &mut self,
        drag: &TabDrag,
        slot: usize,
        drop: Placement,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.covered() || !self.dismiss(cx) {
            return;
        }
        let Some(key) = self.drag_key(drag) else {
            return;
        };
        let sidebar = matches!(drag, TabDrag::Sidebar(_));
        let Some((layout, focus)) = self.layout.placed(key, slot, drop, sidebar, self.active)
        else {
            return;
        };
        if key == self.next_tab {
            let TabDrag::Sidebar(session) = drag else {
                return;
            };
            let Some(new) = self.make_tab(Some(session.clone()), w, cx) else {
                return;
            };
            debug_assert_eq!(new, key);
            self.load(key, None, w, cx);
        }
        self.layout = layout;
        self.activate(focus, w, cx);
        self.focus_editor(w, cx);
    }

    pub(super) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.side_shown(self.active) {
            self.hide_side(self.active, window, cx);
            return;
        }
        if !self.show_inspector
            && (self.reopen_side(self.active) || self.side_needs_answer(self.active))
        {
            self.open_side(self.active, window, cx);
            return;
        }
        self.show_inspector = !self.show_inspector;
        self.sync_surface(window, cx);
    }

    pub(super) fn show_settings(&mut self, providers: bool, window: &mut Window, cx: &mut Cx) {
        if !self.dismiss(cx) || !self.leave_peer(cx) {
            return;
        }
        self.search = None;
        self.library = false;
        self.settings = true;
        self.track_section(chrome::Section::Settings);
        self.focus.focus(window, cx);
        self.sync_surface(window, cx);
        if providers {
            self.preferences
                .update(cx, |view, cx| view.open_providers(cx));
        }
    }

    pub(super) fn load(&mut self, key: TabId, position: Option<u32>, window: &Window, cx: &mut Cx) {
        self.load_destination(key, position, None, window, cx);
    }

    pub(super) fn load_destination(
        &mut self,
        key: TabId,
        position: Option<u32>,
        destination: Option<conversation::navigator::Destination>,
        window: &Window,
        cx: &mut Cx,
    ) {
        let Some(tab) = self.tabs.get_mut(&key) else {
            return;
        };
        let Some(session) = tab.session.clone() else {
            return;
        };
        tab.conversation.navigator.begin(destination.is_some());
        tab.generation += 1;
        let generation = tab.generation;
        tab.opening = Some(Vec::new());
        tab.paging = false;
        if tab.history.is_none() && self.is_side(key) {
            self.read_side_control(key, window, cx);
        }
        let engine = self.host.engine.clone();
        #[cfg(feature = "driver")]
        let fail_side = self.is_side(key) && acceptance::side_history_fault();
        let task = tokio::task::spawn_blocking(move || {
            #[cfg(feature = "driver")]
            if fail_side {
                return Err("The side transcript could not be read.".to_owned());
            }
            match position {
                None => History::load(&engine, &session),
                Some(at) => History::jump(&engine, &session, at),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await.map_err(|e| e.to_string()).and_then(|x| x);
            let _ = this.update_in(cx, |this, _, cx| {
                let cancelled = destination
                    .as_ref()
                    .is_some_and(|d| !d.valid(this, key, generation));
                let Some(tab) = this
                    .tabs
                    .get_mut(&key)
                    .filter(|t| t.generation == generation)
                else {
                    return;
                };
                let events = tab.opening.take().unwrap_or_default();
                if let Some(d) = &destination {
                    tab.conversation.navigator.begin(false);
                    if cancelled {
                        cx.notify();
                        return;
                    }
                    if !result.as_ref().is_ok_and(|h| d.accepts(h)) {
                        tab.fault = Some("Could not open this turn. Select it to retry.".into());
                        cx.notify();
                        return;
                    }
                }
                match result {
                    Ok(mut history) => {
                        for event in events {
                            history.apply(&event);
                        }
                        if let Some(row) = &tab.archive
                            && (history.control.epoch != this.model.snapshot.epoch
                                || history.control.session_id != row.session_id
                                || history.control.summary.id != row.session_id
                                || history.control.summary.archive.is_none_or(|archive| {
                                    archive.archived_at_ms != row.archived_at_ms
                                }))
                        {
                            tab.fault =
                                Some("The archive changed. Reopen Archived sessions.".into());
                            tab.history = None;
                            tab.list.reset(0);
                            cx.notify();
                            return;
                        }
                        if let Some(d) = &destination {
                            if !d.accepts(&history) {
                                tab.fault =
                                    Some("Could not open this turn. Select it to retry.".into());
                                cx.notify();
                                return;
                            }
                            tab.conversation.navigator.choose(d.position);
                        }
                        tab.list.reset(history.turns.len());
                        if let Some(index) = position
                            .and_then(|p| history.turns.iter().position(|t| t.position == p))
                        {
                            tab.list.set_follow_mode(FollowMode::Normal);
                            tab.list.scroll_to(ListOffset {
                                item_ix: index,
                                offset_in_item: px(0.),
                            });
                        } else {
                            tab.list.set_follow_mode(FollowMode::Tail);
                            tab.list.scroll_to_end();
                        }
                        tab.side_control = None;
                        tab.history = Some(history);
                        tab.fault = None;
                    }
                    Err(error) => tab.fault = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn older(&mut self, key: TabId, window: &Window, cx: &mut Cx) {
        let Some(tab) = self
            .tabs
            .get_mut(&key)
            .filter(|t| !t.paging && t.opening.is_none())
        else {
            return;
        };
        let Some(session) = tab.session.clone() else {
            return;
        };
        let Some(cursor) = tab.history.as_ref().and_then(|h| h.before.clone()) else {
            return;
        };
        let generation = tab.generation;
        tab.paging = true;
        let engine = self.host.engine.clone();
        let job = tokio::task::spawn_blocking(move || History::older(&engine, &session, cursor));
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await.map_err(|e| e.to_string()).and_then(|x| x);
            let _ = this.update_in(cx, |this, _, cx| {
                let Some(tab) = this
                    .tabs
                    .get_mut(&key)
                    .filter(|t| t.generation == generation)
                else {
                    return;
                };
                tab.paging = false;
                match result {
                    Ok(page) => tab.update_history(|h| {
                        h.prepend(page);
                    }),
                    Err(error) => tab.fault = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
