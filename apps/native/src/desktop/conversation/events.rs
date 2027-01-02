use super::*;
use crate::links::FileReference;
pub(in crate::desktop) enum Event {
    ActivatePage(pages::Page),
    PageSource(pages::Page),
    PageVisibility(pages::Page, bool),
    OpenSource(String, String),
    Attachment(String, String, bytebite_code_contracts::MessageAttachment),
    DraftAttachment(bytebite_code_contracts::MessageAttachment),
    Quote(String, String),
    Fork(String, String),
    VisitFork(String, String, bytebite_code_contracts::ForkMarker),
    RetrySide(u64, String),
    YieldFind,
    Changed,
    // The composer edited its draft. Work that would steal the selection is stale.
    Edited,
    Typed,
    Enter(bool),
    Blurred,
    Focused,
    // A saved, empty new Session can follow the default provider again.
    Emptied,
    // A notice that spans tabs may have lost its last cause.
    Settled,
    // Prepared files joined the draft. Send it if the waiting Enter still holds.
    FilesReady(Option<bool>),
    Focus,
    HistoryRead,
    SideControlRead,
    Prune,
    ShowTask(String, String),
    File(String, FileReference),
    // The file of a card and the focus that it gives back.
    OpenCard(String, String, Option<WeakFocusHandle>),
    Subagent(String, String),
    Subagents(String),
    CancelWait(std::rc::Rc<archive_wait::CancelWait>, u64),
    Passage(String, selection::Choice),
    Submit,
    // Stop was requested from the composer.
    Stopped,
    BranchThenSend,
    // `proof` holds the receipt a check or a fork confirmed.
    Checked,
    ForkBound,
    ResumeDelivery,
    FocusEditor,
    FocusInput,
    FocusSteeredDraft,
    QueueFocused,
    QueueTyped,
    // The tray alone draws again. The transcript shows none of this.
    QueueChanged,
    CommentSaved,
    Open(String),
    OpenReference(String),
    Toggle(Popover),
    Anchor(Bounds<Pixels>, SharedString),
    Branch,
    Environments,
    Import(std::rc::Rc<external::Target>),
    RetryEditor(std::rc::Rc<EditorAttempt>),
}
impl EventEmitter<Event> for Conversation {}
impl MenuHost for Conversation {
    fn menu_state(&self) -> &Entity<WindowState> {
        &self.services.window_state
    }
    fn anchor(&mut self, bounds: Bounds<Pixels>, name: SharedString, cx: &mut ViewCx) {
        cx.emit(Event::Anchor(bounds, name));
    }
}
impl Conversation {
    pub(in crate::desktop) fn visible_conversation(&self, cx: &App) -> bool {
        self.state(cx).visible.contains(&self.key)
    }
    pub(in crate::desktop) fn active_conversation(&self, cx: &App) -> bool {
        self.state(cx).active_views.contains(&self.key)
    }
    pub(in crate::desktop) fn closing(&self, cx: &App) -> bool {
        self.services.submissions.read(cx).closing()
    }
    // Find is a small non-modal bar. The palette covers the conversation.
    // Side chats can be visible even though they are not top-level tabs.
    pub(in crate::desktop) fn can_copy_conversation(&self, cx: &App) -> bool {
        let state = self.state(cx);
        !self.closing(cx)
            && !state.conversation_replaced()
            && !state.expanded
            && (!state.searching || state.find)
            && self.visible_conversation(cx)
    }
    pub(in crate::desktop) fn modal_blocks_input(&self, w: &mut Window, cx: &mut App) -> bool {
        window_state::modal_blocks_input(
            &self.services.window_state,
            self.state(cx).expanded,
            self.state(cx).gallery,
            w,
            cx,
        )
    }
    /// Something is in front of the page this conversation shows.
    pub(in crate::desktop) fn page_covered(&self, w: &mut Window, cx: &mut App) -> bool {
        use gpui_component::WindowExt;
        let state = self.state(cx);
        !w.is_visible()
            || self.closing(cx)
            || state.covered()
            || state.peeking()
            || state.expanded
            || state.attachment
            || state.popover.is_some()
            || state.gallery
            || w.has_active_dialog(cx)
    }
    pub(in crate::desktop) fn file_link(
        &self,
        session: &str,
        reference: FileReference,
        _w: &mut Window,
        cx: &mut ViewCx,
    ) {
        cx.emit(Event::File(session.into(), reference))
    }
}
impl Desktop {
    pub(super) fn release_find(&self, key: TabId, cx: &mut Cx) {
        if key == self.state(cx).active
            && self.visible_find(cx)
            && let Some(search) = &self.search
        {
            search.update(cx, |view, cx| view.yield_reveal(cx));
            cx.notify();
        }
    }

    pub(in crate::desktop) fn handle_conversation(
        &mut self,
        key: TabId,
        event: &Event,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        use Event::*;
        match event {
            ActivatePage(p) => self.activate_card(p, w, cx),
            PageSource(p) => self.page_source(p, w, cx),
            PageVisibility(p, visible) => self.page_visibility(p.clone(), *visible, w, cx),
            OpenSource(ticket, dest) => self.open_source(key, ticket.clone(), dest.clone(), w, cx),
            Attachment(session, item, file) => {
                self.inspect_attachment(key, session, item, file, w, cx)
            }
            DraftAttachment(file) => self.inspect_draft_attachment(key, file, w, cx),
            Quote(parent, text) => self.quote_into_main(parent, text, w, cx),
            Fork(source, point) => self.create_fork(key, source, point, true, cx),
            VisitFork(epoch, source, marker) => {
                self.visit_fork(key, epoch.clone(), source.clone(), marker.clone(), w, cx)
            }
            RetrySide(generation, turn) => {
                if self
                    .tab(key, cx)
                    .is_some_and(|t| t.generation == *generation)
                    && !self.pages_covered(w, cx)
                {
                    self.retry_side_request(key, turn, w, cx);
                }
            }
            YieldFind => self.release_find(key, cx),
            Changed => cx.notify(),
            Edited => self.edit_in_place(key, cx),
            Typed => {
                self.side_typed(key, cx);
                self.edit_in_place(key, cx);
                if self.state(cx).active == key {
                    self.suggest(w, cx);
                }
                // The field draws its own text, and a frame with it.
                if self.escape.take().is_some() {
                    cx.notify();
                }
            }
            Enter(alternate) => {
                if self.active_conversation(key, cx)
                    && !self.state(cx).covered()
                    && !self.pages.read(cx).is_expanded()
                    && self.state(cx).popover.is_none()
                    && !self.suggestions.read(cx).takes_enter()
                {
                    self.submit(key, *alternate, w, cx);
                }
            }
            Blurred => {
                if self.escape.as_ref().is_some_and(|armed| armed.tab == key) {
                    self.escape = None;
                    cx.notify();
                }
            }
            Focused => {
                if self.tab(key, cx).is_some_and(|t| t.is_side(cx)) {
                    self.suggestions.update(cx, |list, cx| list.hide(cx))
                } else if self.state(cx).focused_tab() != key
                    && self.state(cx).visible_tabs(&self.tabs).any(|k| k == key)
                {
                    self.activate(key, w, cx)
                }
            }
            Emptied => {
                if self.state(cx).active == key {
                    self.sync_initial_provider(cx);
                }
            }
            Settled => self.settle_draft_notices(cx),
            FilesReady(send) => {
                if let Some(alternate) = send {
                    self.submit(key, *alternate, w, cx);
                }
                if self
                    .tabs
                    .get(&key)
                    .is_some_and(|v| v.update(cx, |t, cx| t.intake_target(w, cx).is_some()))
                {
                    self.focus_editor(w, cx);
                }
            }
            Focus => self.focus.focus(w, cx),
            HistoryRead => {
                self.mark_shown_children(cx);
                if self.usage_watch.visible
                    && let Some(details) = &self.details
                {
                    details.update(cx, |view, cx| view.resume_tasks(key, cx));
                }
            }
            SideControlRead => self.sync_close(w, cx),
            Prune => self.prune_pages(key, cx),
            ShowTask(session, task) => {
                if self.state(cx).on_remote_tab()
                    || self.tab(key, cx).and_then(|t| t.session.as_ref()) != Some(session)
                {
                    return;
                }
                self.activate(key, w, cx);
                if self.state(cx).active != key {
                    return;
                }
                self.show_inspector = true;
                self.sync_surface(w, cx);
                self.inspector
                    .update(cx, |view, cx| view.show_task(session, task, w, cx));
            }
            File(session, reference) => self.file_link(key, session, reference.clone(), w, cx),
            OpenCard(session, path, card) => {
                let card = card.clone().unwrap_or_else(|| self.focus.downgrade());
                self.open_file_viewer(key, session, path.clone(), card, w, cx)
            }
            Subagents(session) => {
                if self.state(cx).on_remote_tab()
                    || self.tab(key, cx).and_then(|t| t.session.as_ref()) != Some(session)
                    || !self.shown_tabs(cx).contains(&key)
                {
                    return;
                }
                self.activate(key, w, cx);
                if self.reveal_details(key, session, w, cx) {
                    self.tabs[&key].update(cx, |tab, cx| {
                        if tab.history.as_ref().is_some_and(History::children_unread) {
                            tab.retry_children(w, cx);
                        }
                    });
                    self.inspector
                        .update(cx, |view, cx| view.show_subagents(w, cx));
                }
            }
            Subagent(session, item) => self.view_subagent(key, session, item, w, cx),
            CancelWait(request, generation) => {
                self.cancel_wait(request, Some((key, *generation)), w, cx)
            }
            Passage(token, choice) => self.quote_passage(key, token, choice, w, cx),
            Submit => self.submit(key, false, w, cx),
            Stopped => {
                self.escape = None;
                if self.state(cx).active == key
                    && !self.tab(key, cx).is_some_and(|t| t.editing_queue())
                {
                    self.focus_editor(w, cx);
                }
            }
            BranchThenSend => self.branch(key, true, w, cx),
            Checked | ForkBound => {
                let proof = self.tabs[&key].update(cx, |tab, _| tab.take_proof());
                let Some((token, proof)) = proof else {
                    return;
                };
                if matches!(event, Checked) {
                    self.received(Purpose::Message, &token, proof, w, cx);
                } else {
                    self.finish_delivery(key, &token, proof, w, cx);
                }
            }
            ResumeDelivery => self.resume_delivery(key, w, cx),
            FocusEditor => self.focus_editor(w, cx),
            FocusInput => self.focus_conversation(key, w, cx),
            FocusSteeredDraft => {
                if self.visible_conversation(key, cx)
                    && !self.state(cx).covered()
                    && !self.modal_blocks_input(w, cx)
                {
                    // Keyboard activation can start in the other pane. Close
                    // completion before another Enter can choose its first row.
                    if self.state(cx).other_tab(&self.tabs) == Some(key) {
                        self.activate(key, w, cx);
                    }
                    self.suggestions.update(cx, |list, cx| list.hide(cx));
                    self.focus_conversation(key, w, cx);
                }
            }
            QueueChanged => self.redraw(cx),
            QueueTyped => {
                if self.state(cx).active == key {
                    self.suggest(w, cx);
                }
            }
            QueueFocused => {
                if self.state(cx).other_tab(&self.tabs) == Some(key) {
                    self.activate(key, w, cx);
                }
                if self.state(cx).active == key {
                    self.suggest(w, cx);
                }
                self.escape = None;
            }
            CommentSaved => self.focus_main_after_quote(key, w, cx),
            OpenReference(session) => self.open_reference(session, w, cx),
            Open(session) => self.open(Some(session.clone()), false, w, cx),
            Toggle(menu) => self.toggle(menu.clone(), w, cx),
            Anchor(bounds, name) => self.anchor(*bounds, name.clone(), cx),
            Branch => self.branch(key, false, w, cx),
            Environments => self.environments(w, cx),
            Import(target) => self.open_import(key, target, w, cx),
            RetryEditor(attempt) => {
                if !self.state(cx).covered() && self.state(cx).shows(key) {
                    self.activate(key, w, cx);
                    self.retry_editor(key, attempt, cx);
                }
            }
        }
    }
}
