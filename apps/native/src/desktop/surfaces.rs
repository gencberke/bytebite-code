//! Focus ownership for transient views. Only a visible surface may subscribe to
//! live usage, offer suggestions or continue a pending branch switch.
use super::*;

mod computers;
pub(super) use computers::Listed;

pub(super) const REMOTE_LOSS: &str = "Remote attachments, unsent answers, unsaved draft text and queue edits kept only in this window will be lost.";

impl Desktop {
    pub(super) fn visible_find(&self, cx: &App) -> bool {
        !self.state(cx).conversation_replaced()
            && self.search.as_ref().is_some_and(|s| s.read(cx).is_find())
    }

    // Either side of a split can cover the entire window. A parked file
    // must not keep blocking commands after its pane has disappeared.
    pub(super) fn expanded_preview(&self, cx: &App) -> bool {
        !self.state(cx).conversation_replaced()
            && self
                .state(cx)
                .visible_tabs(&self.tabs)
                .filter_map(|key| self.panel_for(key, cx))
                .any(|panel| panel.read(cx).expanded_file())
    }

    // The painted gallery belongs to a visible pane, which need not be active.
    pub(super) fn visible_gallery<'a>(
        &self,
        cx: &'a App,
    ) -> Option<&'a Entity<crate::media::Media>> {
        if self.state(cx).covered() || self.state(cx).popover.is_some() {
            return None;
        }
        self.state(cx)
            .visible_tabs(&self.tabs)
            .map(|key| &self.tabs[&key].read(cx).media)
            .find(|media| media.read(cx).gallery_open())
    }

    pub(super) fn modal_blocks_input(&self, window: &mut Window, cx: &mut App) -> bool {
        window_state::modal_blocks_input(
            &self.window_state,
            self.expanded_preview(cx),
            self.visible_gallery(cx).is_some(),
            window,
            cx,
        )
    }

    // Find is a small non-modal bar. The palette covers the conversation.
    // Side chats can be visible even though they are not top-level tabs.
    pub(super) fn can_copy_conversation(&self, key: TabId, cx: &App) -> bool {
        !self.closing()
            && !self.state(cx).conversation_replaced()
            && !self.expanded_preview(cx)
            && self
                .search
                .as_ref()
                .is_none_or(|search| search.read(cx).is_find())
            && self.visible_conversation(key, cx)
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
        self.sidebar.update(cx, |s, _| s.sidebar_state.dismiss());
        self.preparing = None;
        self.set_checkout(None, cx);
        match self.window_state.update(cx, |state, _| state.close_menu()) {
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
        let opener = self
            .state(cx)
            .menu_return
            .clone()
            .filter(|_| !self.sidebar.read(cx).editing_session());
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
        if self.state(cx).popover.as_ref() == Some(&which) {
            self.dismiss_menu(window, cx);
            return;
        }
        if !self.dismiss(cx) {
            return;
        }
        if which == Popover::Shortcuts {
            let focus = window.focused(cx);
            self.window_state
                .update(cx, |state, _| state.menu_return = focus);
        }
        self.pages.cover();
        self.suggestions.update(cx, |v, cx| v.hide(cx));
        match which {
            Popover::Detail => self.read_details(cx),
            Popover::Workspace(_) => self.open_workspace_picker(window, cx),
            _ => {}
        }
        self.window_state.update(cx, |state, _| {
            state.menu_anchor = Bounds::new(window.mouse_position(), Size::default())
        });
        self.window_state
            .update(cx, |state, _| state.popover = Some(which));
        self.sync_usage_watch(cx);
        cx.notify();
    }

    pub(super) fn show_extensions(
        &mut self,
        filter: Option<(&str, &str, &str, bool)>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.dismiss(cx)
            || self.state(cx).onboarding()
            || self.state(cx).settings && !self.preferences.read(cx).can_close()
            || !self.leave_peer(window, cx)
        {
            return;
        }
        // A delayed Back must not replace the session after this page closes.
        self.supersede_traversal();
        self.window_state
            .update(cx, |state, _| state.library = true);
        self.window_state
            .update(cx, |state, _| state.settings = false);
        self.set_search(None, cx);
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
        self.window_state
            .update(cx, |state, _| state.library = false);
        match event {
            ExtensionsEvent::OpenSession(session) => {
                self.open(Some(session.clone()), false, window, cx)
            }
            ExtensionsEvent::Ask(text) => {
                self.open(None, true, window, cx);
                let key = self.state(cx).active;
                if self.tab(key, cx).is_some_and(|t| t.session.is_none()) {
                    self.tabs[&key].update(cx, |tab, cx| {
                        tab.draft.append_text(text);
                        tab.input.update(cx, |input, cx| {
                            input.set_value(navigation::editor_text(&tab.draft.text), window, cx)
                        });
                    });

                    self.tabs[&self.state(cx).active].update(cx, |tab, cx| tab.persist(cx));
                }
            }
        }
        self.sync_surface(window, cx);
        self.focus_editor(window, cx);
    }

    pub(super) fn suggest(&self, window: &mut Window, cx: &mut Cx) {
        let editor = self
            .tab(self.state(cx).active, cx)
            .filter(|_| {
                !self.state(cx).covered()
                    && self
                        .tab(self.state(cx).active, cx)
                        .is_some_and(|t| !t.composer_read_only(cx))
                    && !self
                        .tab(self.state(cx).active, cx)
                        .is_some_and(|t| t.is_side(cx))
                    && !self.side_focused(window, cx)
                    && self.state(cx).popover.is_none()
            })
            .and_then(|tab| {
                let input = tab.input.read(cx);
                (!input.is_composing() && input.selected_range().is_empty())
                    .then_some((self.tabs[&self.state(cx).active].clone(), input.cursor()))
            });
        match editor {
            Some((view, cursor)) => view.update(cx, |tab, cx| {
                self.suggestions.update(cx, |list, cx| {
                    list.sync(
                        &self.model,
                        tab.session.as_deref(),
                        &tab.draft.text,
                        cursor,
                        Palette::current(cx),
                        window,
                        cx,
                    )
                })
            }),
            None => self.suggestions.update(cx, |list, cx| list.hide(cx)),
        }
    }

    pub(super) fn command_event(
        &mut self,
        event: &CommandsEvent,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.state(cx).covered() {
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
                let key = self.state(cx).active;
                let Some(tab) = self.tab(key, cx) else {
                    return;
                };
                if &tab.draft.text != expected || !text.is_char_boundary(*cursor_byte) {
                    return;
                }
                self.tabs[&key].update(cx, |tab, cx| {
                    if let Some(skill) = skill {
                        tab.draft.skills.retain(|s| s.name != skill.name);
                        tab.draft.skills.push(skill.clone());
                    }
                    tab.draft.text = text.clone();
                    tab.input.update(cx, |input, cx| {
                        input.set_value(navigation::editor_text(text), window, cx);
                        input.set_selected_range(*cursor_byte..*cursor_byte, cx);
                    });
                });

                self.tabs[&self.state(cx).active].update(cx, |tab, cx| tab.persist(cx));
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
        if !self.dismiss(cx) || self.state(cx).covered() {
            return;
        }
        let Some(tab) = self.tab(key, cx) else {
            return;
        };
        if tab.session.is_none() && self.submissions.read(cx).configuration.changing_draft() {
            self.notices
                .show("Wait for the previous selection to finish.".into(), cx);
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
                .read(cx)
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
                Palette::current(cx),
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
                this.set_checkout(None, cx);
                this.window_state.update(cx, |state, _| state.close_menu());
                match event {
                    CheckoutEvent::Switching | CheckoutEvent::Close => {}
                    CheckoutEvent::Choose(command, branch) => {
                        if this.submissions.send(
                            Purpose::WorkSettings,
                            command.as_ref().clone(),
                            cx,
                        ) && let Some(request) = branch
                        {
                            this.submissions.update(cx, |sub, _| {
                                sub.configuration
                                    .after_checkout(command.id(), key, request.clone())
                            });
                        }
                    }
                    CheckoutEvent::Notice(message) => this.notices.show(message.clone(), cx),
                    CheckoutEvent::Pending(request) => {
                        if !this.submissions.read(cx).configuration.changing_draft()
                            && this
                                .model
                                .read(cx)
                                .snapshot
                                .draft
                                .as_ref()
                                .is_some_and(|draft| {
                                    Some(&draft.work_mode_revision) == revision.as_ref()
                                        && draft.workspace_choice.is_none()
                                })
                            && this.tab(key, cx).is_some_and(|tab| tab.session.is_none())
                        {
                            this.submissions
                                .update(cx, |sub, _| sub.configuration.chose_current_checkout());
                            this.tabs[&key].as_mut(cx).pending_branch = request.clone();
                        } else {
                            this.notices
                                .show("The workspace changed. Choose the branch again.".into(), cx);
                        }
                    }
                    CheckoutEvent::Ready => {
                        if let Some(mut tab) = this.tabs.get(&key).map(|view| view.as_mut(cx)) {
                            tab.pending_branch = None;
                        }
                        if prepared.is_some_and(|(id, draft, revision)| {
                            id == key
                                && this.state(cx).focused_tab() == key
                                && this
                                    .tab(key, cx)
                                    .is_some_and(|tab| tab.session.is_none() && tab.draft == draft)
                                && this
                                    .model
                                    .read(cx)
                                    .snapshot
                                    .draft
                                    .as_ref()
                                    .is_some_and(|d| d.work_mode_revision == revision)
                        }) {
                            this.submit(key, false, window, cx);
                        } else {
                            this.notices.show(
                                "The draft changed. Check the branch and send again.".into(),
                                cx,
                            );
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
        self.window_state
            .update(cx, |state, _| state.popover = Some(Popover::Checkout));
        self.set_checkout(Some(editor.clone()), cx);
        if let Some(request) = request {
            editor.update(cx, |v, cx| v.prepare(request, cx));
        } else {
            editor.update(cx, |v, cx| v.focus_workspace(window, cx));
        }
        cx.notify();
    }
}
