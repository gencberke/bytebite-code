//! Session navigation keeps tab identity stable while the visible groups change.
use super::*;
mod close;
mod history;
use history::Place;
mod layout;
mod loading;
pub(super) use loading::{Destination, Loading};
mod paging;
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

// A draft is a place in its own right. Keep the cursor on the last confirmed
// place until the engine accepts the request, even when tabs change quickly.
#[derive(Default)]
pub(super) struct Navigation {
    // An archive undo may return focus only while the user stays put.
    // Only defer an actual change. Re-selecting on every subscription
    // would mark a deliberately unread session as read.
    deferred_selection: bool,
    // Keep the local editor parked without telling the engine it is being read.
    local_suspended: bool,
    places: Vec<Place>,
    index: usize,
    pending: Option<(String, Pending)>,
}

enum Pending {
    Visible,
    History(Traversal),
    Close {
        close: close::Close,
        displaced: bool,
    },
    Search(Box<search_host::Selection>),
}

enum Activation {
    Request,
    History(usize),
    Accepted,
}

#[derive(Clone, Copy)]
struct Traversal {
    origin: TabId,
    index: usize,
    superseded: bool,
}

impl Conversation {
    pub(super) fn set_archive(
        &mut self,
        entry: Option<bytebite_code_native_client::workspace_access::LocalArchiveEntry>,
        submissions: &Entity<Submissions>,
        cx: &mut App,
    ) {
        if let Some(old) = self.archive.take() {
            submissions.update(cx, |s, _| s.archive_changed(&old.details.session_id, false));
        }
        if let Some(row) = &entry {
            submissions.update(cx, |s, _| s.archive_changed(&row.details.session_id, true));
        }
        self.archive = entry;
    }

    pub(super) fn ordinary_session(&self) -> Option<&str> {
        self.session.as_deref().filter(|_| self.archive.is_none())
    }
}

impl Navigation {
    #[cfg(feature = "driver")]
    pub(super) fn selecting(&self) -> bool {
        self.pending.is_some() || self.deferred_selection
    }

    pub(super) fn cancel_unavailable(&mut self, active: Option<&str>, gone: impl Fn(&str) -> bool) {
        // Ordinary selection follows the visible editor, even when it is
        // waiting for dispatch capacity. A guarded close may leave it open.
        if active.is_some_and(&gone) {
            self.pending = None;
            self.deferred_selection = false;
            return;
        }
        // A removed destination stays invalid even if the same Session
        // reappears before the receipt. Never apply it to a new visit.
        let target = match self.pending.as_mut().map(|(_, p)| p) {
            Some(Pending::History(traversal)) => self
                .places
                .get(traversal.index)
                .and_then(Place::local_session),
            Some(Pending::Close { close, .. }) => close.session.as_deref(),
            Some(Pending::Search(selection)) => {
                // The palette needs the receipt to release its waiting state.
                selection.expired |= gone(&selection.session);
                return;
            }
            _ => None,
        };
        if target.is_some_and(gone) {
            self.pending = None;
            self.deferred_selection = true;
        }
    }
}

impl Desktop {
    pub(super) fn cancel_selection_for(&mut self, session: &str, cx: &App) {
        let active = self
            .tab(self.state(cx).focused_tab(), cx)
            .and_then(Conversation::ordinary_session);
        self.navigation
            .cancel_unavailable(active, |id| id == session);
    }

    pub(super) fn make_tab(
        &mut self,
        session: Option<String>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Option<TabId> {
        let edits::Opened {
            editor,
            draft,
            uncertain,
        } = match self
            .composers
            .open_editor(session.as_deref(), self.model.read(cx))
        {
            Ok(state) => state,
            Err(error) => {
                let Some(controls) = session
                    .as_deref()
                    .and_then(|id| self.composers.active_controls(id, self.model.read(cx)))
                else {
                    self.notices
                        .show(format!("Could not open the saved draft. {error}"), cx);
                    cx.notify();
                    return None;
                };
                controls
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
                if this
                    .tab(key, cx)
                    .is_none_or(|tab| tab.archive.is_some() || !tab.editor.loaded())
                {
                    return;
                }
                if matches!(event, InputEvent::Blur | InputEvent::Change)
                    && this.tabs[&key].read(cx).recalling()
                {
                    this.tabs[&key].as_mut(cx).cancel_recall();
                    cx.notify();
                }
                match event {
                    InputEvent::Change => {
                        let value = input.read(cx).text().to_string();
                        let tab = this.tabs[&key].read(cx);
                        if crate::commands::split_session_references(&tab.draft.text).0 != value {
                            this.tabs[&key].update(cx, |tab, cx| {
                                tab.draft.text = edited_text(&tab.draft.text, value.clone());
                                let visible =
                                    crate::commands::split_session_references(&tab.draft.text).0;
                                if visible != value {
                                    input.update(cx, |editor, cx| {
                                        editor.set_value(visible.to_owned(), window, cx)
                                    });
                                }
                            });

                            this.edit_in_place(key, cx);
                            if !this.tab(key, cx).is_some_and(|t| t.is_side(cx)) {
                                this.schedule_save(key, window, cx);
                            }
                            if this.state(cx).active == key {
                                this.suggest(window, cx);
                            }
                            this.escape = None;
                            cx.notify();
                        }
                    }
                    InputEvent::PressEnter { secondary, shift }
                        if !shift && this.active_conversation(key, cx) =>
                    {
                        if !this.state(cx).covered()
                            && !this.pages.is_expanded()
                            && this.state(cx).popover.is_none()
                            && !this.suggestions.read(cx).is_open()
                        {
                            this.submit(
                                key,
                                *secondary && !this.tab(key, cx).is_some_and(|t| t.is_side(cx)),
                                window,
                                cx,
                            );
                        }
                    }
                    InputEvent::Blur
                        if this.escape.as_ref().is_some_and(|armed| armed.tab == key) =>
                    {
                        this.escape = None;
                        cx.notify();
                    }
                    InputEvent::Focus if this.tab(key, cx).is_some_and(|t| t.is_side(cx)) => {
                        this.suggestions.update(cx, |list, cx| list.hide(cx))
                    }
                    InputEvent::Focus
                        if this.state(cx).focused_tab() != key
                            && this
                                .state(cx)
                                .visible_tabs(&this.tabs)
                                .any(|visible| visible == key) =>
                    {
                        this.activate(key, window, cx)
                    }
                    _ => {}
                }
            },
        );
        let media = cx.new(|cx| crate::media::Media::new(self.host.workspace.clone(), cx));
        cx.observe(&media, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &media,
            window,
            move |this, _, event: &crate::media::MediaEvent, window, cx| {
                let crate::media::MediaEvent::OpenFile { session_id, path } = event;
                if this.summary(key, cx).is_some_and(|s| &s.id == session_id) {
                    this.inspect(key, path.clone(), window, cx);
                }
            },
        )
        .detach();
        let view = cx.new(|cx| Conversation {
            pages: self.pages.replies(key),
            controls: Default::default(),
            local_archive: self.archive.clone(),
            key,
            services: Services {
                model: self.model.clone(),
                submissions: self.submissions.clone(),
                window_state: self.window_state.clone(),
                notices: self.notices.clone(),
            },
            workspace: self.host.workspace.clone(),
            width: 0.,
            #[cfg(feature = "driver")]
            transcript_renders: self.transcript_renders.clone(),
            editor_attempt: None,
            archive: None,
            archive_restore: None,
            media,
            conversation: Default::default(),
            session,
            input,
            _listen: listen,
            draft,
            sending: None,
            deferred_delivery: None,
            saving: Default::default(),
            intake: Default::default(),
            draft_files: HashMap::new(),
            uncertain,
            receipts: delivery::receipt_hints(uncertain, &editor, &self.composers),
            checking_delivery: false,
            editor,
            fault: None,
            history: None,
            fallback_control: None,
            control_reading: false,
            control_floor: self.model.read(cx).snapshot.sequence,
            retained_stop: None,
            generation: 0,
            opening: None,
            loading: Default::default(),
            paging: false,
            list: Conversation::timeline(cx),
            expanded: HashSet::new(),
            pending_branch: None,
        });
        cx.subscribe_in(
            &view,
            window,
            move |this, view, event: &conversation::Event, w, cx| {
                if this.tabs.get(&key) == Some(&view) {
                    this.handle_conversation(key, event, w, cx);
                }
            },
        )
        .detach();
        self.tabs.insert(key, view);
        self.restore_draft_files(key, cx);
        Some(key)
    }

    pub(super) fn reopen_draft(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let Some(tab) = self
            .tab(key, cx)
            .filter(|tab| !tab.editor.loaded() && tab.archive.is_none())
        else {
            return;
        };
        let state = match self
            .composers
            .open_editor(tab.session.as_deref(), self.model.read(cx))
        {
            Ok(state) => state,
            Err(error) => {
                self.notices
                    .show(format!("Could not open the saved draft. {error}"), cx);
                cx.notify();
                return;
            }
        };
        self.tabs[&key].update(cx, |tab, cx| {
            tab.editor = state.editor;
            tab.draft = state.draft;
            tab.set_uncertain(state.uncertain, &self.composers);
            tab.input.update(cx, |input, cx| {
                input.set_value(editor_text(&tab.draft.text), window, cx)
            });
        });

        self.restore_draft_files(key, cx);
        cx.notify();
    }

    pub(super) fn focus_editor(&self, window: &mut Window, cx: &mut Cx) {
        if self.modal_blocks_input(window, cx) {
            return;
        }
        if self.state(cx).popover.is_none()
            && self.visible_find(cx)
            && let Some(search) = &self.search
        {
            search.update(cx, |view, cx| view.focus(window, cx));
            return;
        }
        if let Some(reader) = self.focused_peer(cx).filter(|_| {
            self.search.is_none() && !self.state(cx).settings && !self.state(cx).library
        }) {
            if !reader.update(cx, |v, cx| v.focus_composer(window, cx)) {
                self.focus.focus(window, cx);
            }
            return;
        }
        if self.state(cx).covered() || self.pages.is_expanded() {
            return;
        }
        if self.panel_covers_editor(window, cx) {
            self.focus.focus(window, cx);
            return;
        }
        if let Some(tab) = self.tab(self.state(cx).active, cx).filter(|tab| {
            tab.archive.is_none()
                && self
                    .tab(self.state(cx).active, cx)
                    .is_some_and(|t| !t.composer_read_only(cx))
        }) {
            tab.input
                .clone()
                .update(cx, |editor, cx| editor.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
    }

    // A fresh editor is not part of the strip until the insertion succeeds.
    // A stale destination must leave every pre-existing tab and page alone.
    fn insert_editor(&mut self, anchor: TabId, key: TabId, replace: bool, cx: &mut App) -> bool {
        if !self
            .window_state
            .update(cx, |state, _| state.layout.open(anchor, key, replace))
        {
            self.remove_tab(key, cx);
            return false;
        }
        if replace {
            self.remove_tab(anchor, cx);
            self.pages.remove_tab(anchor);
        }
        true
    }

    pub(super) fn open_archived(
        &mut self,
        entry: bytebite_code_native_client::workspace_access::LocalArchiveEntry,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let session = entry.details.session_id.clone();
        // Keep the user's current surface and selection on any refusal. The
        // connection bar or the in-progress action already explains a block.
        if !self.submissions.read(cx).online || !self.dismiss(cx) {
            return;
        }
        if self.model.read(cx).session(&session).is_some() {
            self.archive.update(cx, |archive, cx| archive.refresh(cx));
            self.notices
                .show("This session has already been restored.".into(), cx);
            self.sync_surface(w, cx);
            cx.notify();
            return;
        }
        let existing = self
            .tabs
            .iter()
            .map(|(key, view)| (key, view.read(cx)))
            .find_map(|(&k, t)| (t.session.as_ref() == Some(&session)).then_some(k));
        let key = if let Some(key) = existing {
            if self.tabs[&key].read(cx).archive.is_none() {
                self.notices
                    .show("Finish closing the previous session tab first.".into(), cx);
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
            if !self.insert_editor(self.state(cx).active, key, false, cx) {
                self.sync_surface(w, cx);
                return;
            }
            key
        };
        self.tabs[&key].update(cx, |tab, cx| {
            tab.set_archive(Some(entry), &self.submissions, cx);
            tab.history = None;
            tab.list.reset(0);
        });
        self.load(key, None, w, cx);
        self.reveal_tab(cx);
        self.activate(key, w, cx);
        self.focus_editor(w, cx);
    }

    pub(super) fn open_notification(&mut self, session: String, window: &mut Window, cx: &mut Cx) {
        if self.closing() || self.state(cx).onboarding() {
            return;
        }
        if self.state(cx).settings && !self.preferences.read(cx).can_close() {
            return;
        }
        if !self.leave_peer(window, cx) {
            return;
        }
        if self.model.read(cx).session(&session).is_some() {
            self.open(Some(session), false, window, cx);
        } else {
            self.open(None, false, window, cx);
            self.notices
                .show("This session no longer exists.".into(), cx);
            cx.notify();
        }
    }

    pub(super) fn open(
        &mut self,
        session: Option<String>,
        new_tab: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.select(
            session,
            self.state(cx).focused_tab(),
            new_tab || self.state(cx).on_remote_tab(),
            Activation::Request,
            window,
            cx,
        );
    }

    fn select(
        &mut self,
        session: Option<String>,
        anchor: TabId,
        new_tab: bool,
        activation: Activation,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.dismiss(cx) || self.state(cx).settings && !self.preferences.read(cx).can_close() {
            return;
        }
        if let Some(parent) = session
            .as_deref()
            .and_then(|s| self.model.read(cx).session(s))
            .filter(|s| s.side_chat_expires_at_ms.is_none())
            .and_then(|s| s.side_chat_parent_id.clone())
        {
            if self
                .model
                .read(cx)
                .session(&parent)
                .is_some_and(|s| s.side_chat_parent_id.is_none() && s.archive.is_none())
            {
                self.select(
                    Some(parent.clone()),
                    anchor,
                    new_tab,
                    activation,
                    window,
                    cx,
                );
                if self
                    .summary(self.state(cx).active, cx)
                    .is_some_and(|s| s.id == parent)
                {
                    self.open_side(self.state(cx).active, window, cx);
                }
            }
            return;
        }
        if session
            .as_deref()
            .and_then(|s| self.model.read(cx).session(s))
            .is_some_and(|s| s.side_chat_parent_id.is_some())
        {
            return;
        }
        if session.as_ref().is_some_and(|s| {
            self.model
                .read(cx)
                .session(s)
                .is_none_or(|row| row.archive.is_some())
        }) {
            self.notices
                .show("This session is no longer available.".into(), cx);
            cx.notify();
            return;
        }
        let existing = self
            .tabs
            .iter()
            .map(|(key, view)| (key, view.read(cx)))
            .find_map(|(&key, tab)| (tab.session == session).then_some(key));
        let key = if let Some(key) = existing {
            if self.state(cx).layout.pane(key).is_none()
                || self.tabs[&key].read(cx).archive.is_some()
            {
                return;
            }
            key
        } else {
            let Some(key) = self.make_tab(session.clone(), window, cx) else {
                return;
            };
            let replace = !new_tab && self.can_remove_tab(anchor, cx);
            if self.readers.contains(anchor) {
                let mut next = self.state(cx).layout.clone();
                if !next.open(anchor, key, false) || !self.prepare_readers(&next, window, cx) {
                    self.remove_tab(key, cx);
                    return;
                }
            }
            if !self.insert_editor(anchor, key, replace, cx) {
                return;
            }
            if session.is_some() {
                self.load(key, None, window, cx);
            }
            key
        };
        self.reveal_tab(cx);
        // New session (including a project shortcut) may reuse the active
        // draft. That is still an explicit choice after archiving a Session.
        if self.state(cx).active == key {
            self.moved(cx);
        }
        self.activate_place(key, activation, window, cx);
        self.focus_editor(window, cx);
    }

    pub(super) fn reveal_tab(&mut self, cx: &mut App) {
        // Choosing the tab underneath a page is a new decision even if it
        // doesn't change the active key or enqueue another selection.
        self.supersede_traversal();
        self.window_state.update(cx, |state, _| {
            state.settings = false;
            state.library = false;
        });
        self.set_search(None, cx);
    }

    pub(super) fn activate(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        self.activate_place(key, Activation::Request, window, cx);
    }

    fn activate_place(
        &mut self,
        key: TabId,
        activation: Activation,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.readers.contains(key) {
            return self.focus_reader(key, window, cx);
        }
        let Some(target) = self.tab(key, cx) else {
            return;
        };
        let session_id = target.session.clone();
        let mut next = self.state(cx).layout.clone();
        let Some(slot) = next.select(key) else { return };
        if !self.prepare_readers(&next, window, cx) {
            return;
        }
        let from_reader = self
            .window_state
            .update(cx, |state, _| state.remote.take())
            .is_some();
        self.sidebar
            .update(cx, |s, _| s.sidebar_state.visiting_archive = false);
        self.window_state.update(cx, |state, _| state.layout = next);
        self.pages.collapse();
        self.focus_panel(slot, window, cx);
        self.pages
            .retain_tabs(&self.state(cx).visible_tabs(&self.tabs).collect::<Vec<_>>());
        if self.state(cx).active != key || from_reader {
            self.set_search(None, cx);
            if self
                .tabs
                .get(&self.state(cx).active)
                .is_some_and(|view| view.update(cx, |tab, _| tab.cancel_message_copies()))
            {
                self.copy_cancelled(cx);
            }
            self.clear_selection_bar(self.state(cx).active, cx);
            self.branches.navigated();
            self.moved(cx);
            let returning = self.state(cx).active != 0;
            self.window_state.update(cx, |state, _| state.active = key);
            // The rail opens and scrolls to the Session chosen in this update.
            self.sync_selection(cx);
            self.sidebar
                .update(cx, |rail, cx| rail.reveal_sidebar_selection(window, cx));
            self.escape = None;
            if session_id.is_some() {
                self.remember_session_project(cx);
            } else if returning {
                // Explicit project buttons choose their target in this same turn.
                self.restore_when_returning(key, window, cx);
            }
            if !matches!(activation, Activation::Request) {
                self.navigation.local_suspended = false;
            }
            match activation {
                Activation::History(index) => self.navigation.index = index,
                Activation::Accepted => self.record_active_place(cx),
                Activation::Request => {
                    if !returning && self.navigation.places.is_empty() {
                        self.record_active_place(cx);
                    }
                    self.request_selection(self.selection_target(session_id, cx), None, cx);
                }
            }
        }
        self.dismiss(cx);
        self.sync_surface(window, cx);
    }

    // A fresh launch selects the session, a replayed receipt does not.
    // A newer Back or Forward is already in the FIFO and takes precedence.
    pub(super) fn session_started(&mut self, cx: &mut Cx) {
        self.moved(cx);
        let active = self.state(cx).active;
        let nav = &mut self.navigation;
        if let Some((_, Pending::History(traversal))) = &nav.pending {
            // The draft in this tab became a Session while Back was in flight.
            // Preserve the requested index and update the place we are leaving,
            // so Forward can return to the actual conversation.
            if traversal.origin == active
                && let Some(place @ Place::Local(None)) = nav.places.get_mut(nav.index)
                && let Some(session) = self
                    .tabs
                    .get(&active)
                    .map(|v| v.read(cx))
                    .filter(|tab| tab.archive.is_none())
                    .and_then(|tab| tab.session.as_ref())
            {
                *place = Place::Local(Some(session.clone()));
            }
        } else {
            self.reselect_active(cx);
        }
    }

    // Typing after clicking Back must not move later keystrokes to a
    // different editor. Reconcile only once, when the old selection settles.
    pub(super) fn edit_in_place(&mut self, key: TabId, cx: &mut App) {
        if self.active_conversation(key, cx) {
            self.moved(cx);
            self.supersede_traversal();
        }
    }

    pub(super) fn supersede_traversal(&mut self) {
        if let Some((_, Pending::History(traversal))) = &mut self.navigation.pending {
            traversal.superseded = true;
        }
    }

    pub(super) fn sync_local_selection(&mut self, cx: &mut Cx) {
        let away = self.state(cx).on_remote_tab()
            && !self
                .state(cx)
                .visible_tabs(&self.tabs)
                .any(|k| k == self.state(cx).active);
        if self.navigation.local_suspended == away || (!away && self.state(cx).covered()) {
            return;
        }
        self.moved(cx);
        self.navigation.local_suspended = away;
        // A peer round trip invalidates a pending Back or Close even if its
        // origin is once again visible when the old receipt arrives. Replace
        // its token and reconcile in FIFO order, including under backpressure.
        if self.navigation.pending.is_some()
            || self.navigation.deferred_selection
            || self
                .tab(self.state(cx).active, cx)
                .and_then(Conversation::ordinary_session)
                .is_some()
        {
            self.reselect_active(cx);
        }
    }

    pub(super) fn flush_selection(&mut self, cx: &mut Cx) {
        if self.submissions.read(cx).online
            && !self.closing()
            && self.navigation.deferred_selection
            && self.navigation.pending.is_none()
        {
            self.reselect_active(cx);
        }
    }

    pub(super) fn resume_local_selection(&mut self, cx: &mut Cx) {
        self.navigation.local_suspended = false;
        self.reselect_active(cx);
    }

    fn reselect_active(&mut self, cx: &mut Cx) {
        if self.navigation.local_suspended {
            self.request_selection(None, None, cx);
            return;
        }
        let Some(tab) = self.tab(self.state(cx).active, cx) else {
            return;
        };
        self.request_selection(self.selection_target(tab.session.clone(), cx), None, cx);
    }

    fn record_active_place(&mut self, cx: &App) {
        if self.navigation.local_suspended || self.state(cx).on_remote_tab() {
            return;
        }
        let Some(tab) = self
            .tab(self.state(cx).active, cx)
            .filter(|tab| tab.archive.is_none())
        else {
            return;
        };
        self.navigation.record(Place::Local(tab.session.clone()));
    }

    fn request_selection(
        &mut self,
        session_id: Option<String>,
        destination: Option<usize>,
        cx: &mut Cx,
    ) {
        if !self.state(cx).covered() {
            self.navigation.local_suspended = false;
        }
        let token = id();
        let command = Command::SelectSession {
            command_id: token.clone(),
            session_id: if destination.is_none() && self.navigation.local_suspended {
                None
            } else {
                session_id
            },
        };
        // A tab switch already happened locally. Coalesce unsent selections
        // and retry only the current one when the ordinary lane has room.
        // Back and Forward still require admission before moving the cursor.
        let sent = if destination.is_none() {
            self.submissions
                .read(cx)
                .passive(Purpose::Selection, command)
        } else {
            self.submissions.send(Purpose::Selection, command, cx)
        };
        self.navigation.deferred_selection = !sent && destination.is_none();
        let traversal = destination.map(|index| Traversal {
            origin: self.state(cx).focused_tab(),
            index,
            superseded: false,
        });
        self.navigation.pending =
            sent.then_some((token, traversal.map_or(Pending::Visible, Pending::History)));
        cx.notify();
    }

    pub(super) fn selection_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some((_, destination)) = self
            .navigation
            .pending
            .take_if(|(pending, _)| pending == token)
        else {
            return;
        };
        let accepted = result
            .as_ref()
            .ok()
            .filter(|r| r.command_id == token && r.accepted);
        // A guarded selection cannot replace the visible editor behind Quit.
        if self.closing() && !matches!(destination, Pending::Visible) {
            if let Pending::Search(selection) = destination {
                // Quit may be cancelled. Keep the same query usable on return.
                self.finish_search(*selection, false, w, cx);
            }
            self.navigation.deferred_selection = true;
            return;
        }
        if let Pending::Search(selection) = destination {
            let applied = accepted
                .is_some_and(|receipt| receipt.session_id.as_ref() == Some(&selection.session));
            let displaced = selection.displaced;
            if !self.finish_search(*selection, applied, w, cx)
                && (accepted.is_some() || result.is_err() || displaced)
            {
                self.reselect_active(cx);
            }
        } else if let Pending::Close { close, displaced } = destination {
            // A refused Close may have overtaken an unconfirmed Back or
            // a deferred ordinary switch. Only then reassert the editor.
            let reconcile = match accepted {
                Some(receipt) => {
                    receipt.session_id != close.session || !self.finish_close(close, w, cx)
                }
                None => displaced || result.is_err(),
            };
            if reconcile {
                self.reselect_active(cx);
            }
        } else if let Pending::History(Traversal {
            origin,
            index,
            superseded,
        }) = destination
        {
            if let Some(receipt) = accepted
                && !superseded
                && self.can_finish_traversal(origin, index, w, cx)
                && matches!(&self.navigation.places[index], Place::Local(session) if *session == receipt.session_id)
            {
                self.select(
                    receipt.session_id.clone(),
                    origin,
                    self.state(cx).on_remote_tab(),
                    Activation::History(index),
                    w,
                    cx,
                );
                if !self.state(cx).on_remote_tab()
                    && self.navigation.index == index
                    && self
                        .tab(self.state(cx).active, cx)
                        .is_some_and(|t| t.session == receipt.session_id)
                {
                    return;
                }
            }
            // The target may have vanished, or opening it may have failed.
            // Reconcile once with the editor that actually stayed visible.
            self.reselect_active(cx);
        } else if let Some(receipt) = accepted
            && self
                .tab(self.state(cx).active, cx)
                .is_some_and(|t| t.session == receipt.session_id)
        {
            self.record_active_place(cx);
        }
    }

    pub(super) fn cycle(&mut self, reverse: bool, window: &mut Window, cx: &mut Cx) {
        let keys = self.state(cx).layout.keys();
        if keys.len() < 2 {
            return;
        }
        if let Some(index) = keys
            .iter()
            .position(|key| *key == self.state(cx).focused_tab())
        {
            let n = keys.len();
            let i = (index + if reverse { n - 1 } else { 1 }) % n;
            self.activate(keys[i], window, cx);
            self.focus_editor(window, cx);
        }
    }

    pub(super) fn draft_beside(&mut self, anchor: TabId, w: &mut Window, cx: &mut Cx) {
        if self
            .state(cx)
            .visible_tabs(&self.tabs)
            .any(|id| id == anchor)
        {
            self.select(None, anchor, true, Activation::Request, w, cx);
        }
    }

    fn ready_to_remove(&mut self, key: TabId, cx: &mut Cx) -> bool {
        if self.readers.contains(key) {
            return self
                .reader_for(key)
                .is_none_or(|r| r.read(cx).can_close(cx));
        }
        let Some(tab) = self.tab(key, cx) else {
            return false;
        };
        if tab.input.read(cx).is_composing() {
            self.notices
                .show("Finish composing the draft before closing.".into(), cx);
            cx.notify();
            return false;
        }
        if tab.sending.is_some() || tab.intake.busy() {
            self.notices.show(
                "Waiting for delivery confirmation. You can switch tabs meanwhile.".into(),
                cx,
            );
            cx.notify();
            return false;
        }
        self.allow_queue_close(key, cx)
    }

    fn can_remove_tab(&mut self, key: TabId, cx: &mut Cx) -> bool {
        self.ready_to_remove(key, cx) && (self.readers.contains(key) || self.persist(key, cx))
    }

    pub(super) fn remove_tab(&mut self, key: TabId, cx: &mut App) -> Option<Entity<Conversation>> {
        let tab = self.tabs.remove(&key)?;
        tab.update(cx, |tab, cx| tab.set_archive(None, &self.submissions, cx));
        Some(tab)
    }

    pub(super) fn forget_tab(
        &mut self,
        key: TabId,
        preferred: Option<TabId>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.remove_tab(key, cx).is_none() {
            return;
        }
        self.pages.remove_tab(key);
        if self.state(cx).layout.pane(key).is_none() {
            return;
        }
        let old_focus = self.state(cx).focused_tab();
        if self.state(cx).active == key {
            self.window_state.update(cx, |state, _| state.active = 0);
        }
        let mut layout = self.state(cx).layout.clone();
        let Some(neighbor) = layout.remove(key) else {
            self.window_state
                .update(cx, |state, _| state.layout = layout);
            self.open(None, true, window, cx);
            return;
        };
        let focus = if old_focus == key {
            preferred
                .filter(|&id| layout.pane(id).is_some())
                .unwrap_or(neighbor)
        } else {
            old_focus
        };
        // A removed local Session cannot stay in the layout. An offline
        // neighbor remains a remote destination even if it cannot mount.
        let ready = self.prepare_readers(&layout, window, cx);
        self.window_state
            .update(cx, |state, _| state.layout = layout);
        if old_focus != focus {
            if !ready && self.readers.contains(focus) {
                self.reader_focused(focus, window, cx);
            } else {
                self.activate(focus, window, cx);
            }
            self.focus_editor(window, cx);
        } else {
            self.pages
                .retain_tabs(&self.state(cx).visible_tabs(&self.tabs).collect::<Vec<_>>());
            self.sync_surface(window, cx);
        }
    }

    pub(super) fn toggle_split(&mut self, window: &mut Window, cx: &mut Cx) {
        let focused = self.state(cx).focused_tab();
        let mut next = self.state(cx).layout.clone();
        if next.split() {
            if !next.join(focused) {
                return;
            }
        } else if let Some(other) = self
            .state(cx)
            .layout
            .keys()
            .into_iter()
            .rev()
            .find(|k| *k != focused)
        {
            let slot = self.state(cx).layout.panes[0].slot;
            let Some((layout, _)) =
                self.state(cx)
                    .layout
                    .placed(other, slot, Placement::Right, false, focused)
            else {
                return;
            };
            next = layout;
        } else {
            let other = if self
                .tab(self.state(cx).active, cx)
                .is_some_and(|t| t.session.is_some())
            {
                None
            } else if let Some(session) = self
                .model
                .read(cx)
                .snapshot
                .sessions
                .iter()
                .find(|s| s.side_chat_parent_id.is_none())
            {
                Some(session.id.clone())
            } else {
                return;
            };
            let first = self.state(cx).active;
            self.open(other, true, window, cx);
            if first == self.state(cx).active || first == 0 {
                return;
            }
            let slot = self.state(cx).layout.panes[0].slot;
            if let Some((layout, _)) = self.state(cx).layout.placed(
                self.state(cx).active,
                slot,
                Placement::Right,
                false,
                self.state(cx).active,
            ) {
                next = layout;
            } else {
                return;
            }
        }
        if !self.prepare_readers(&next, window, cx) {
            return;
        }
        self.window_state.update(cx, |state, _| state.layout = next);
        self.activate(self.state(cx).focused_tab(), window, cx);
    }

    pub(super) fn drag_key(&self, drag: &TabDrag, cx: &App) -> Option<TabId> {
        match drag {
            TabDrag::Tab(key) => self.state(cx).layout.pane(*key).map(|_| *key),
            TabDrag::Sidebar(session) => {
                self.model
                    .read(cx)
                    .session(session)
                    .filter(|s| s.archive.is_none() && s.side_chat_parent_id.is_none())?;
                Some(
                    self.tabs
                        .iter()
                        .map(|(key, view)| (key, view.read(cx)))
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
        if !self.can_select_tab(cx) || !self.dismiss(cx) {
            return;
        }
        let Some(key) = self.drag_key(drag, cx) else {
            return;
        };
        let sidebar = matches!(drag, TabDrag::Sidebar(_));
        let Some((layout, focus)) =
            self.state(cx)
                .layout
                .placed(key, slot, drop, sidebar, self.state(cx).focused_tab())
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
        if !self.prepare_readers(&layout, w, cx) {
            if !self.state(cx).layout.keys().contains(&key) {
                self.remove_tab(key, cx);
            }
            return;
        }
        self.window_state
            .update(cx, |state, _| state.layout = layout);
        self.activate(focus, w, cx);
        self.focus_editor(w, cx);
    }

    pub(super) fn toggle_changes(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.show_inspector && self.inspector.read(cx).changes_selected() {
            self.toggle_panel(window, cx);
        } else {
            self.show_inspector = true;
            self.sync_surface(window, cx);
            self.inspector
                .update(cx, |view, cx| view.show_changes(window, cx));
        }
        // A shortcut can unmount the focused file action or the command
        // palette itself. Keep the next shortcut on the active desktop.
        self.focus_editor(window, cx);
    }

    pub(super) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.side_shown(self.state(cx).active, cx) {
            self.hide_side(self.state(cx).active, window, cx);
            return;
        }
        if !self.show_inspector
            && (self.reopen_side(self.state(cx).active, cx)
                || self.side_needs_answer(self.state(cx).active, cx))
        {
            self.open_side(self.state(cx).active, window, cx);
            return;
        }
        self.show_inspector = !self.show_inspector;
        self.sync_surface(window, cx);
    }

    pub(super) fn show_settings(&mut self, providers: bool, window: &mut Window, cx: &mut Cx) {
        if !self.dismiss(cx) || !self.leave_peer(window, cx) {
            return;
        }
        self.set_search(None, cx);
        self.supersede_traversal();
        self.window_state
            .update(cx, |state, _| state.library = false);
        self.window_state
            .update(cx, |state, _| state.settings = true);
        if self.state(cx).layout.settings_slot.is_none() {
            self.window_state.update(cx, |state, _| {
                state.layout.settings_slot = state.layout.pane(state.active).map(|p| p.slot)
            });
        }
        self.focus.focus(window, cx);
        self.sync_surface(window, cx);
        if providers {
            self.preferences
                .update(cx, |view, cx| view.open_providers(cx));
        }
    }
}
