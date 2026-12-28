//! Focus ownership for transient views. Only a visible surface may subscribe to
//! live usage, offer suggestions or continue a pending branch switch.
use super::*;

pub(super) const REMOTE_LOSS: &str = "Remote attachments, unsent answers, unsaved draft text and queue edits kept only in this window will be lost.";

impl Desktop {
    pub(super) fn leave_peer(&mut self, cx: &mut Cx) -> bool {
        if self.closing() || self.switching_peer {
            return false;
        }
        if let Some(peer) = &self.peer {
            if !peer.read(cx).can_close(cx) {
                return false;
            }
            let (drafts, reads) = peer.update(cx, |view, cx| (view.leave(cx), view.take_reads()));
            self.remote_drafts = drafts;
            self.sidebar_state.return_reads(reads);
            self.peer = None;
        }
        true
    }

    fn conversation_replaced(&self) -> bool {
        self.external.is_some()
            || self.settings
            || self.onboarding()
            || self.library
            || self.peer.is_some()
    }

    pub(super) fn visible_find(&self, cx: &App) -> bool {
        !self.conversation_replaced() && self.search.as_ref().is_some_and(|s| s.read(cx).is_find())
    }

    pub(super) fn covered(&self) -> bool {
        self.conversation_replaced() || self.search.is_some()
    }

    // Find is a small non-modal bar. The palette covers the conversation.
    // Side chats can be visible even though they are not top-level tabs.
    pub(super) fn can_copy_conversation(&self, key: TabId, cx: &App) -> bool {
        !self.closing()
            && !self.conversation_replaced()
            && self
                .search
                .as_ref()
                .is_none_or(|search| search.read(cx).is_find())
            && self.visible_conversation(key)
    }

    pub(super) fn dismiss(&mut self, cx: &mut Cx) -> bool {
        if !self.dismiss_import(cx) {
            return false;
        }
        if self
            .checkout
            .as_ref()
            .is_some_and(|v| !v.read(cx).can_close())
        {
            return false;
        }
        self.dismiss_attachment(cx);
        self.sidebar_state.dismiss();
        self.menu_trigger = None;
        self.session_menu_return = None;
        self.preparing = None;
        self.checkout = None;
        match self.popover.take() {
            Some(Popover::Detail) => self.details = None,
            Some(Popover::Model(_)) => self.model_picker = None,
            Some(Popover::Workspace(_)) => self.close_workspace_picker(),
            Some(Popover::Environment) => {
                self.environment.dismiss();
            }
            Some(Popover::Usage | Popover::Resources) => self.sync_usage_watch(cx),
            Some(Popover::Archive) => {
                self.archives = None;
                self.archive_generation += 1;
            }
            None => return true,
            _ => {}
        }
        cx.notify();
        true
    }

    pub(super) fn toggle(&mut self, which: Popover, window: &mut Window, cx: &mut Cx) {
        if self.search.is_some() && !self.visible_find(cx) {
            return;
        }
        let closing = self.popover.as_ref() == Some(&which);
        if !self.dismiss(cx) {
            return;
        }
        if closing {
            self.focus_editor(window, cx);
            return;
        }
        self.pages.cover();
        self.suggestions.update(cx, |v, cx| v.hide(cx));
        match which {
            Popover::Detail => self.read_details(cx),
            Popover::Workspace(_) => self.open_workspace_picker(window, cx),
            _ => {}
        }
        self.menu_anchor = Bounds::new(window.mouse_position(), Size::default());
        self.popover = Some(which);
        self.sync_usage_watch(cx);
        cx.notify();
    }

    pub(super) fn open_peer(
        &mut self,
        peer: crate::remote::Peer,
        label: String,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.open_peer_at(peer, label, None, window, cx);
    }

    pub(super) fn open_peer_at(
        &mut self,
        peer: crate::remote::Peer,
        label: String,
        target: Option<(String, String)>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.closing()
            || self.switching_peer
            || self.peer.is_some()
            || !self.dismiss(cx)
            || !self.preferences.read(cx).can_close()
        {
            return;
        }
        let epoch = target.as_ref().map(|(epoch, _)| epoch.as_str());
        let Some(retained) = self.remote_drafts.take_for_epoch(&peer, epoch) else {
            self.switching_peer = true;
            let answer = window.prompt(
                PromptLevel::Warning,
                "Discard unsaved work from the previous remote connection?",
                Some(REMOTE_LOSS),
                &[
                    PromptButton::cancel("Cancel"),
                    PromptButton::new("Discard and switch"),
                ],
                cx,
            );
            cx.spawn_in(window, async move |this, cx| {
                let discard = answer.await == Ok(1);
                let _ = this.update_in(cx, |this, window, cx| {
                    this.switching_peer = false;
                    if discard
                        && !this.closing()
                        && this.preferences.read(cx).can_close()
                        && target
                            .as_ref()
                            .is_none_or(|(epoch, session)| this.listed_peer(&peer, epoch, session))
                    {
                        this.remote_drafts = Retained::default();
                        this.enter_peer(peer, label, target, Retained::default(), window, cx);
                    } else if discard && target.is_some() {
                        this.notice = Some("The remote session changed. Your unsaved work is still in this window.".into());
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        };
        self.enter_peer(peer, label, target, retained, window, cx);
    }

    fn enter_peer(
        &mut self,
        peer: crate::remote::Peer,
        label: String,
        target: Option<(String, String)>,
        retained: Retained,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.settings = false;
        self.library = false;
        self.search = None;
        self.sync_activity_computers(false, cx);
        let view = cx.new(|cx| {
            let mut view = PeerView::new(
                self.remote.clone(),
                peer.clone(),
                label,
                self.palette,
                retained,
                cx,
            );
            if let Some((epoch, session)) = target {
                view.open_listed(epoch, session);
            }
            self.sidebar_state.transfer_to_reader(&peer, &mut view);
            view.set_window_visible(self.usage_watch.visible, cx);
            view
        });
        cx.subscribe_in(
            &view,
            window,
            |this, source, event: &PeerEvent, window, cx| {
                if this.peer.as_ref() != Some(source) || !this.leave_peer(cx) {
                    return;
                }
                match event {
                    PeerEvent::Close => {
                        this.sync_surface(window, cx);
                        this.focus_editor(window, cx);
                    }
                    PeerEvent::Settings => this.show_settings(false, window, cx),
                }
            },
        )
        .detach();
        self.peer = Some(view);
        self.focus.focus(window, cx);
        self.sync_surface(window, cx);
    }

    pub(super) fn show_extensions(
        &mut self,
        filter: Option<(&str, &str, &str, bool)>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.dismiss(cx)
            || self.onboarding()
            || self.settings && !self.preferences.read(cx).can_close()
            || !self.leave_peer(cx)
        {
            return;
        }
        // A delayed Back must not replace the session after this page closes.
        self.supersede_traversal();
        self.library = true;
        self.settings = false;
        self.search = None;
        self.focus.focus(window, cx);
        self.sync_surface(window, cx);
        if let Some((instance, workspace, query, no_match)) = filter {
            self.extensions.update(cx, |view, cx| {
                view.show_commands(instance, workspace, query, no_match, window, cx)
            });
        }
    }

    pub(super) fn extension_event(
        &mut self,
        event: &ExtensionsEvent,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.library = false;
        match event {
            ExtensionsEvent::OpenSession(session) => {
                self.open(Some(session.clone()), false, window, cx)
            }
            ExtensionsEvent::Ask(text) => {
                self.open(None, true, window, cx);
                if let Some(tab) = self
                    .tabs
                    .get_mut(&self.active)
                    .filter(|t| t.session.is_none())
                {
                    tab.draft.append_text(text);
                    tab.input.update(cx, |input, cx| {
                        input.set_value(navigation::editor_text(&tab.draft.text), window, cx)
                    });
                    self.persist(self.active);
                }
            }
        }
        self.sync_surface(window, cx);
        self.focus_editor(window, cx);
    }

    pub(super) fn suggest(&self, window: &mut Window, cx: &mut Cx) {
        let editor = self
            .tabs
            .get(&self.active)
            .filter(|_| {
                !self.covered()
                    && !self.composer_read_only(self.active)
                    && !self.is_side(self.active)
                    && !self.side_focused(window, cx)
                    && self.popover.is_none()
            })
            .and_then(|tab| {
                let input = tab.input.read(cx);
                (!input.is_composing() && input.selected_range().is_empty())
                    .then_some((&tab.draft.text, input.cursor()))
            });
        self.suggestions.update(cx, |list, cx| match editor {
            Some((text, cursor)) => list.sync(
                &self.model,
                self.summary(self.active),
                text,
                cursor,
                self.palette,
                window,
                cx,
            ),
            None => list.hide(cx),
        });
    }

    pub(super) fn command_event(
        &mut self,
        event: &CommandsEvent,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.covered() {
            return;
        }
        match event {
            CommandsEvent::Close => {}
            CommandsEvent::Replace {
                expected,
                text,
                cursor_byte,
                skill,
            } => {
                let Some(tab) = self.tabs.get_mut(&self.active) else {
                    return;
                };
                if &tab.draft.text != expected || !text.is_char_boundary(*cursor_byte) {
                    return;
                }
                if let Some(skill) = skill {
                    tab.draft.skills.retain(|s| s.name != skill.name);
                    tab.draft.skills.push(skill.clone());
                }
                tab.draft.text = text.clone();
                tab.input.update(cx, |input, cx| {
                    input.set_value(navigation::editor_text(text), window, cx);
                    input.set_selected_range(*cursor_byte..*cursor_byte, cx);
                });
                self.persist(self.active);
            }
            CommandsEvent::Manage {
                instance,
                workspace,
                query,
                no_match,
            } => {
                self.show_extensions(Some((instance, workspace, query, *no_match)), window, cx);
                return;
            }
        }
        self.focus_editor(window, cx);
        cx.notify();
    }

    pub(super) fn branch(&mut self, key: TabId, prepare: bool, window: &mut Window, cx: &mut Cx) {
        if !self.dismiss(cx) || self.covered() {
            return;
        }
        let Some(tab) = self.tabs.get(&key) else {
            return;
        };
        if tab.session.is_none() && self.configuration.changing_draft() {
            self.notice = Some("Wait for the previous selection to finish.".into());
            cx.notify();
            return;
        }
        let target = tab
            .session
            .clone()
            .map(|session_id| BranchTarget::Session { session_id })
            .unwrap_or(BranchTarget::Draft);
        let revision = if tab.session.is_none() {
            self.model
                .snapshot
                .draft
                .as_ref()
                .map(|d| d.work_mode_revision.clone())
        } else {
            None
        };
        let request = if prepare {
            let (Some(request), Some(revision)) = (tab.pending_branch.clone(), revision.clone())
            else {
                return;
            };
            self.preparing = Some((key, tab.draft.clone(), revision));
            Some(request)
        } else {
            None
        };
        let editor = cx.new(|cx| {
            Checkout::new(
                self.host.engine.clone(),
                target,
                revision.clone(),
                self.palette,
                window,
                cx,
            )
        });
        cx.subscribe_in(
            &editor,
            window,
            move |this, source, event: &CheckoutEvent, window, cx| {
                if this.checkout.as_ref() != Some(&source) {
                    return;
                }
                if matches!(event, CheckoutEvent::Switching) {
                    this.before_checkout(cx);
                    return;
                }
                let prepared = this.preparing.take();
                this.checkout = None;
                this.menu_trigger = None;
                this.session_menu_return = None;
                this.popover = None;
                match event {
                    CheckoutEvent::Switching | CheckoutEvent::Close => {}
                    CheckoutEvent::Choose(command, branch) => {
                        if this.send(command.as_ref().clone(), cx)
                            && let Some(request) = branch
                        {
                            this.configuration
                                .after_checkout(command.id(), key, request.clone());
                        }
                    }
                    CheckoutEvent::Notice(message) => this.notice = Some(message.clone()),
                    CheckoutEvent::Pending(request) => {
                        if !this.configuration.changing_draft()
                            && this.model.snapshot.draft.as_ref().is_some_and(|draft| {
                                Some(&draft.work_mode_revision) == revision.as_ref()
                                    && draft.workspace_choice.is_none()
                            })
                            && let Some(tab) =
                                this.tabs.get_mut(&key).filter(|tab| tab.session.is_none())
                        {
                            this.configuration.chose_current_checkout();
                            tab.pending_branch = request.clone();
                        } else {
                            this.notice =
                                Some("The workspace changed. Choose the branch again.".into());
                        }
                    }
                    CheckoutEvent::Ready => {
                        if let Some(tab) = this.tabs.get_mut(&key) {
                            tab.pending_branch = None;
                        }
                        if prepared.is_some_and(|(id, draft, revision)| {
                            id == key
                                && this.active == key
                                && this
                                    .tabs
                                    .get(&key)
                                    .is_some_and(|tab| tab.session.is_none() && tab.draft == draft)
                                && this
                                    .model
                                    .snapshot
                                    .draft
                                    .as_ref()
                                    .is_some_and(|d| d.work_mode_revision == revision)
                        }) {
                            this.submit(key, false, window, cx);
                        } else {
                            this.notice =
                                Some("The draft changed. Check the branch and send again.".into());
                        }
                    }
                }
                this.focus_editor(window, cx);
                cx.notify();
            },
        )
        .detach();
        self.pages.cover();
        self.popover = Some(Popover::Checkout);
        self.checkout = Some(editor.clone());
        if let Some(request) = request {
            editor.update(cx, |v, cx| v.prepare(request, cx));
        } else {
            editor.update(cx, |v, cx| v.focus_workspace(window, cx));
        }
        cx.notify();
    }

    pub(super) fn open_archive(
        &mut self,
        cursor: Option<String>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if cursor.is_none() {
            self.toggle(Popover::Archive, window, cx);
            if self.popover != Some(Popover::Archive) {
                return;
            }
        }
        self.archive_generation += 1;
        let generation = self.archive_generation;
        let engine = self.host.engine.clone();
        let job = tokio::task::spawn_blocking(move || {
            engine.read_archived_sessions(bytebite_code_contracts::ArchivedSessionQuery {
                cursor,
                limit: Some(40),
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job
                .await
                .unwrap_or_else(|_| Err("Failed to open the archive.".into()));
            let _ = this.update_in(cx, |this, _, cx| {
                if generation != this.archive_generation || this.popover != Some(Popover::Archive) {
                    return;
                }
                match result {
                    Ok(page) => {
                        if let Some(old) = &mut this.archives {
                            old.sessions.extend(page.sessions);
                            old.next_cursor = page.next_cursor;
                        } else {
                            this.archives = Some(page);
                        }
                    }
                    Err(error) => {
                        this.dismiss(cx);
                        this.notice = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
