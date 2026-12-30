//! Focus ownership for transient views. Only a visible surface may subscribe to
//! live usage, offer suggestions or continue a pending branch switch.
use super::*;
use crate::remote::archive::Archived;

pub(super) enum Listed {
    Active { epoch: String, session: String },
    Archived(Archived),
    Search(Box<crate::search::PeerChoice>),
}

impl Listed {
    fn epoch(&self) -> &str {
        match self {
            Self::Active { epoch, .. } => epoch,
            Self::Archived(row) => &row.epoch,
            Self::Search(hit) => &hit.epoch,
        }
    }

    fn current(&self, desktop: &Desktop, peer: &crate::remote::Peer, cx: &Cx) -> bool {
        match self {
            Self::Active { epoch, session } => desktop.listed_peer(peer, epoch, session),
            Self::Archived(row) => &row.peer == peer && desktop.listed_archive(row, cx),
            Self::Search(hit) => {
                &hit.peer == peer
                    && desktop
                        .search
                        .as_ref()
                        .is_some_and(|s| s.read(cx).current_choice(hit, s.entity_id()))
            }
        }
    }
}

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
            self.sidebar_state.visiting_archive = false;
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

    // Either side of a split can cover the entire window. A parked file
    // must not keep blocking commands after its pane has disappeared.
    pub(super) fn expanded_preview(&self, cx: &App) -> bool {
        !self.conversation_replaced()
            && self
                .visible_tabs()
                .filter_map(|key| self.panel_for(key))
                .any(|panel| panel.read(cx).expanded_file())
    }

    pub(super) fn modal_blocks_input(&self, window: &mut Window, cx: &mut App) -> bool {
        use gpui_component::WindowExt;
        // Desktop::new focuses the initial draft before Root::new installs
        // the dialog state. No component dialog can exist at that point.
        window.has_active_prompt()
            || self.expanded_preview(cx)
            || (window.root::<gpui_component::Root>().is_some() && window.has_active_dialog(cx))
    }

    pub(super) fn covered(&self) -> bool {
        self.conversation_replaced() || self.search.is_some()
    }

    // Find is a small non-modal bar. The palette covers the conversation.
    // Side chats can be visible even though they are not top-level tabs.
    pub(super) fn can_copy_conversation(&self, key: TabId, cx: &App) -> bool {
        !self.closing()
            && !self.conversation_replaced()
            && !self.expanded_preview(cx)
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
        self.menu_return = None;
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
            None => return true,
            _ => {}
        }
        self.resume_initial_provider(cx);
        cx.notify();
        true
    }

    pub(super) fn dismiss_menu(&mut self, window: &mut Window, cx: &mut Cx) {
        let opener = self.menu_return.clone().filter(|_| !self.editing_session());
        if self.dismiss(cx) {
            if let Some(focus) = opener.filter(|focus| focus.is_rendered(window)) {
                focus.focus(window, cx);
            } else {
                self.focus_editor(window, cx);
            }
        }
    }

    pub(super) fn toggle(&mut self, which: Popover, window: &mut Window, cx: &mut Cx) {
        if self.search.is_some() && !self.visible_find(cx) {
            return;
        }
        if self.popover.as_ref() == Some(&which) {
            self.dismiss_menu(window, cx);
            return;
        }
        if !self.dismiss(cx) {
            return;
        }
        if which == Popover::Shortcuts {
            self.menu_return = window.focused(cx);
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
        target: Option<Listed>,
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
        if target
            .as_ref()
            .is_some_and(|row| !row.current(self, &peer, cx))
        {
            return;
        }
        let epoch = target.as_ref().map(Listed::epoch);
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
                            .is_none_or(|row| row.current(this, &peer, cx))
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
        target: Option<Listed>,
        retained: Retained,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.settings = false;
        self.library = false;
        self.search = None;
        self.sidebar_state.visiting_archive = matches!(target, Some(Listed::Archived(_)));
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
            match target {
                Some(Listed::Active { epoch, session }) => view.open_listed(epoch, session, false),
                Some(Listed::Archived(row)) => view.open_listed(row.epoch, row.session, true),
                Some(Listed::Search(choice)) => {
                    self.search_picks
                        .remember_peer(&choice.grant, &choice.query, &choice.session);
                    view.open_search(choice.epoch, choice.session, choice.hit);
                }
                None => {}
            }
            self.sidebar_state.transfer_to_reader(&peer, &mut view);
            view.set_window_visible(self.usage_watch.visible, cx);
            view
        });
        cx.subscribe_in(
            &view,
            window,
            |this, source, event: &PeerEvent, window, cx| {
                if this.peer.as_ref() != Some(source) {
                    return;
                }
                let archive = this.sidebar_state.visiting_archive
                    && this.sidebar
                    && this.preferences.read(cx).tray().is_some();
                match event {
                    PeerEvent::Archived(row) => this.confirm_peer_archive(row.clone(), window, cx),
                    _ if !this.leave_peer(cx) => return,
                    PeerEvent::Close => {
                        this.sync_surface(window, cx);
                        if archive {
                            this.archive_heading.focus(window, cx);
                        } else {
                            this.focus_editor(window, cx);
                        }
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
                self.host.workspace.clone(),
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
                this.menu_return = None;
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
                this.resume_initial_provider(cx);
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
}
