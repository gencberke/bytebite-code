use super::*;
use bytebite_code_contracts::{
    ArchiveBlocker, ArchiveDelegatedTasks, ArchiveWaitState, RunningDelegatedTask,
};
use bytebite_code_native::submissions::Submit as _;
use gpui_component::{
    Sizable as _,
    input::{Input, InputState},
};

mod deletion;
mod keys;
use deletion::Deletion;

pub(super) struct Edit {
    session: String,
    title: String,
    epoch: String,
    action: SessionAction,
    pending: Option<String>,
    error: Option<String>,
}

enum Submit {
    Rename,
    Delete { remove_worktree: bool },
    Archive,
    Resolve(ArchiveDelegatedTasks),
}

enum SessionAction {
    Rename {
        field: Entity<InputState>,
        _listener: Subscription,
    },
    Delete(Deletion),
    Archive(Vec<RunningDelegatedTask>),
}

impl Edit {
    fn current(&self, model: &Model) -> bool {
        self.epoch == model.snapshot.epoch
            && model.session(&self.session).is_some_and(|s| {
                // A title that the provider gives meanwhile does not take the
                // typed one away.
                let renames = matches!(self.action, SessionAction::Rename { .. });
                s.archive.is_none()
                    && (renames || self.title == s.title)
                    && match &self.action {
                        SessionAction::Delete(d) => {
                            d.path.as_deref() == s.worktree.as_ref().map(|w| w.path.as_str())
                        }
                        _ => true,
                    }
            })
    }

    fn resolve(&mut self, token: &str, result: &Result<CommandReceipt, String>) -> bool {
        if self.pending.as_deref() != Some(token) {
            return false;
        }
        self.pending = None;
        let receipt = match result {
            Err(message) => {
                self.error = Some(message.clone());
                return true;
            }
            Ok(r)
                if r.command_id != token
                    || r.session_id.as_ref().is_some_and(|id| id != &self.session) =>
            {
                self.error = Some(
                    "Could not verify the archive request. Check the session before retrying."
                        .into(),
                );
                return true;
            }
            Ok(r) => r,
        };
        if receipt.accepted {
            self.error = None;
            return true;
        }
        if let Some(ArchiveBlocker::DelegatedTasks { tasks }) = &receipt.archive_blocker
            && !tasks.is_empty()
            && receipt.session_id.as_ref() == Some(&self.session)
        {
            self.action = SessionAction::Archive(tasks.clone());
            self.error = None;
        } else {
            self.error = Some(
                receipt
                    .error
                    .clone()
                    .unwrap_or_else(|| "Could not archive this session.".into()),
            );
        }
        true
    }
}

pub(in crate::desktop) fn waiting(s: &SessionSummary) -> bool {
    s.archive_wait
        .as_ref()
        .is_some_and(|w| w.state == ArchiveWaitState::Waiting)
}

impl Sidebar {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn archive_refused(&self) -> bool {
        self.sidebar_state
            .session_edit
            .as_ref()
            .is_some_and(|edit| {
                matches!(edit.action, SessionAction::Archive(_))
                    && edit.pending.is_none()
                    && edit.error.is_some()
            })
    }

    pub(in crate::desktop) fn editing_session(&self) -> bool {
        self.sidebar_state.session_edit.is_some()
    }

    pub(super) fn renaming_session(&self) -> Option<&str> {
        let edit = self.sidebar_state.session_edit.as_ref()?;
        matches!(edit.action, SessionAction::Rename { .. }).then_some(edit.session.as_str())
    }

    /// The title field of the Session that is renamed.
    fn session_title_field(&self, id: &str) -> Option<&Entity<InputState>> {
        let edit = self.sidebar_state.session_edit.as_ref()?;
        match &edit.action {
            SessionAction::Rename { field, .. } if edit.session == id => Some(field),
            _ => None,
        }
    }

    pub(in crate::desktop) fn renames_in_row(&self, cx: &App) -> bool {
        if !self.state(cx).sidebar && !self.state(cx).peeking() {
            return false;
        }
        match &self.state(cx).popover {
            Some(Popover::Session(id)) => self.session_title_field(id).is_some()
                && self.sidebar_rows.iter().any(
                    |row| matches!(row, Row::Session { source: 0, session, .. } if session == id),
                ),
            Some(Popover::Project(id)) => self.project_name_field(id).is_some(),
            _ => false,
        }
    }

    /// The field that stands in this Session's row. Without the row, a dialog
    /// asks for the title.
    pub(super) fn title_in_row(&self, id: &str, cx: &App) -> Option<&Entity<InputState>> {
        self.session_title_field(id)
            .filter(|_| self.renames_in_row(cx))
    }

    /// The same for the row of a project.
    pub(super) fn name_in_row(&self, id: &str, cx: &App) -> Option<&Entity<InputState>> {
        self.project_name_field(id)
            .filter(|_| self.renames_in_row(cx))
    }

    /// The field of a title in the sidebar. Leaving it saves.
    pub(super) fn title_field(field: &Entity<InputState>, label: &'static str, p: Palette) -> Div {
        div()
            .flex_1()
            .min_w_0()
            // The row under it opens the Session.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Input::new(field)
                    .aria_label(label)
                    .with_size(gpui_component::Size::XSmall)
                    .text_size(px(p.ui_size)),
            )
    }

    pub(in crate::desktop) fn save_session_title(&mut self, cx: &mut Cx) {
        self.submit_session_action(Submit::Rename, cx);
    }

    fn begin_session_action(&mut self, session: &str, action: SessionAction, cx: &mut Cx) {
        let Some(s) = self
            .services
            .model
            .read(cx)
            .session(session)
            .filter(|s| s.archive.is_none())
        else {
            return;
        };
        if !matches!(&self.state(cx).popover,Some(Popover::Session(id)) if id==session) {
            return;
        }
        self.sidebar_state.session_edit = Some(Edit {
            session: s.id.clone(),
            title: s.title.clone(),
            epoch: self.services.model.read(cx).snapshot.epoch.clone(),
            action,
            pending: None,
            error: None,
        });
        cx.notify();
    }

    fn resolve_archive(&mut self, choice: ArchiveDelegatedTasks, window: &mut Window, cx: &mut Cx) {
        // The pressed button unmounts while submitting. Keep Escape routed
        // to the dialog while pending and after an unsuccessful resolution.
        self.focus.focus(window, cx);
        self.submit_session_action(Submit::Resolve(choice), cx);
    }

    fn submit_session_action(&mut self, choice: Submit, cx: &mut Cx) {
        let Some(edit) = self.sidebar_state.session_edit.as_ref() else {
            return;
        };
        if matches!(edit.action, SessionAction::Rename { .. })
            && !edit.current(self.services.model.read(cx))
        {
            self.services.notices.show(
                "The session changed. Reopen its menu and try again.".into(),
                cx,
            );
            cx.emit(SidebarEvent::Dismiss);
            return;
        }
        if edit.pending.is_some()
            || !edit.current(self.services.model.read(cx))
            || !matches!(&self.state(cx).popover,Some(Popover::Session(id)) if id==&edit.session)
        {
            return;
        }
        let session_id = edit.session.clone();
        let command_id = id();
        let command = match (&edit.action, choice) {
            (SessionAction::Rename { field, .. }, Submit::Rename) => {
                let title = field.read(cx).value().trim().to_owned();
                if title.is_empty() || title == edit.title {
                    cx.emit(SidebarEvent::Dismiss);
                    return;
                }
                Command::RenameSession {
                    session_id,
                    command_id,
                    title,
                }
            }
            (SessionAction::Delete(deletion), Submit::Delete { remove_worktree })
                if remove_worktree == deletion.removing() =>
            {
                Command::DeleteSession {
                    session_id,
                    command_id,
                    remove_worktree,
                }
            }
            (SessionAction::Archive(tasks), Submit::Archive) if tasks.is_empty() => {
                Command::ArchiveSession {
                    session_id,
                    command_id,
                }
            }
            (SessionAction::Archive(running), Submit::Resolve(tasks))
                if !running.is_empty() && edit.error.is_none() =>
            {
                Command::ArchiveWithDelegatedTasks {
                    session_id,
                    command_id,
                    tasks,
                }
            }
            _ => return,
        };
        let archive = matches!(edit.action, SessionAction::Archive(_));
        let token = command.id().to_owned();
        // A second window can start another task on the same child while
        // this dialog stays open. Bind both choices to the displayed tasks.
        let sent = if matches!(&command, Command::ArchiveSession { .. }) {
            self.send_archive(command, edit.title.clone(), cx)
        } else if let SessionAction::Archive(reviewed) = &edit.action {
            let observed =
                bytebite_code_native_client::workspace_access::LocalTarget::archive_delegated(
                    &edit.epoch,
                    &edit.session,
                    reviewed,
                );
            self.services.submissions.send_observed(
                Purpose::SessionAction,
                command,
                Some(observed),
                cx,
            )
        } else {
            self.services.submissions.send(Purpose::Other, command, cx)
        };
        if sent {
            if archive {
                let edit = self.sidebar_state.session_edit.as_mut().unwrap();
                edit.pending = Some(token);
                edit.error = None;
            } else {
                cx.emit(SidebarEvent::Dismiss);
            }
        } else if let Some(edit) = &mut self.sidebar_state.session_edit {
            edit.error = self.services.notices.read(cx).text.clone();
        }
    }

    pub(in crate::desktop) fn session_action_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        cx: &mut Cx,
    ) -> Option<bool> {
        let edit = self.sidebar_state.session_edit.as_mut()?;
        if !edit.resolve(token, result) {
            return None;
        }
        let dismiss = edit.error.is_none() && result.as_ref().is_ok_and(|r| r.accepted);
        cx.notify();
        Some(dismiss)
    }

    fn session_dialog(&self, edit: &Edit, p: Palette, cx: &Cx) -> Div {
        let mut body = if matches!(edit.action, SessionAction::Delete(_)) {
            confirmation(p)
        } else {
            panel(p).w(px(420.)).p_4().gap_2()
        };
        let cancel = button(
            "session-cancel",
            if edit.pending.is_some() {
                "Close"
            } else {
                "Cancel"
            },
            p,
            cx,
            |_, _, cx| {
                cx.emit(SidebarEvent::Dismiss);
                cx.emit(SidebarEvent::FocusEditor);
            },
        );
        if !edit.current(self.services.model.read(cx)) {
            return body
                .child("The session changed. Reopen the menu to review it.")
                .child(cancel);
        }
        if edit.pending.is_some() {
            return body.child("Requesting archive…").child(cancel);
        }
        let mut footer = row().flex_wrap().justify_end().gap_1().child(cancel);
        match &edit.action {
            SessionAction::Rename { field, .. } => {
                body = body
                    .child("Session title")
                    .child(Input::new(field).aria_label("Session title"));
                footer = footer.child(
                    button("save-session", "Save", p, cx, |this, _, cx| {
                        this.submit_session_action(Submit::Rename, cx)
                    })
                    .bg(p.accent)
                    .text_color(p.accent_text),
                );
            }
            SessionAction::Delete(deletion) => {
                body = body
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("Delete “{}”?", edit.title)),
                    )
                    .child(deletion.view(p, cx));
                let remove_worktree = deletion.removing();
                footer = footer.child(
                    button(
                        "confirm-session-delete",
                        if deletion.removing() {
                            "Delete and remove worktree"
                        } else {
                            "Delete"
                        },
                        p,
                        cx,
                        move |this, _, cx| {
                            this.submit_session_action(Submit::Delete { remove_worktree }, cx)
                        },
                    )
                    .map(|button| destructive(button, p)),
                );
            }
            SessionAction::Archive(tasks) => {
                body = body.child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("Archive “{}”?", edit.title)),
                );
                if !tasks.is_empty() && edit.error.is_some() {
                    body = body.child("Reopen the session menu to review the current tasks.");
                } else if !tasks.is_empty() {
                    let one = tasks.len() == 1;
                    body = body.child(if one {
                        "This session has a delegated task running.".to_owned()
                    } else {
                        format!("This session has {} delegated tasks running.", tasks.len())
                    });
                    if self
                        .services
                        .model
                        .read(cx)
                        .session(&edit.session)
                        .is_some_and(waiting)
                    {
                        body = body.child(if one {
                            "Its archive already waits for it to end."
                        } else {
                            "Its archive already waits for them to end."
                        });
                    }
                    body = body.child(if one {
                        "Either way, its result is not sent to this session’s agent."
                    } else {
                        "Either way, their results are not sent to this session’s agent."
                    });
                    let mut rows = column()
                        .id("archive-tasks")
                        .max_h(px(124.))
                        .overflow_y_scroll();
                    for task in tasks {
                        rows = rows.child(
                            row()
                                .gap_2()
                                .child(caption(provider_label(&task.provider).to_owned(), p))
                                .child(div().truncate().child(task.title.clone())),
                        );
                    }
                    body = body.child(rows);
                    footer = footer
                        .child(
                            button(
                                "stop-and-archive",
                                "Stop and archive",
                                p,
                                cx,
                                |this, window, cx| {
                                    this.resolve_archive(
                                        ArchiveDelegatedTasks::StopThem,
                                        window,
                                        cx,
                                    )
                                },
                            )
                            .text_color(p.danger),
                        )
                        .child(
                            button(
                                "archive-after",
                                if tasks.len() == 1 {
                                    "Archive when it ends"
                                } else {
                                    "Archive when they end"
                                },
                                p,
                                cx,
                                |this, window, cx| {
                                    this.resolve_archive(
                                        ArchiveDelegatedTasks::AfterTheyEnd,
                                        window,
                                        cx,
                                    )
                                },
                            )
                            .bg(p.accent)
                            .text_color(p.accent_text),
                        );
                }
            }
        }
        if let Some(error) = &edit.error {
            body = body.child(caption(error.clone(), p).text_color(p.danger));
        }
        body.child(footer)
    }
    pub(in crate::desktop) fn rename_session_input(
        &mut self,
        target: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(s) = self.services.model.read(cx).session(target) else {
            return;
        };
        let title = s.title.clone();
        let field = cx.new(|cx| InputState::new(w, cx).default_value(title));
        let listener = cx.subscribe(&field, |this, _, event: &InputEvent, cx| {
            let left = matches!(event, InputEvent::Blur) && this.renames_in_row(cx);
            if left || matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_session_action(Submit::Rename, cx);
            }
        });
        if !self.state(cx).sidebar && !self.state(cx).peeking() {
            self.services.window_state.update(cx, |state, _| {
                state.sidebar = true;
                state.peek = Default::default();
            });
            cx.emit(SidebarEvent::SaveLayout);
        }
        self.begin_session_action(
            target,
            SessionAction::Rename {
                field: field.clone(),
                _listener: listener,
            },
            cx,
        );
        self.unfold_session(target, w, cx);
        self.rebuild_sidebar(cx);
        self.reveal_row(target);
        field.update(cx, |input, cx| {
            input.focus(w, cx);
            input.select_all(w, cx);
        });
    }

    pub(in crate::desktop) fn request_session_archive(
        &mut self,
        session: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.editing_session()
            || !matches!(&self.state(cx).popover, Some(Popover::Session(id)) if id == session)
        {
            return;
        }
        self.focus.focus(w, cx);
        self.begin_session_action(session, SessionAction::Archive(Vec::new()), cx);
        self.submit_session_action(Submit::Archive, cx);
    }

    pub(in crate::desktop) fn palette_session_dialog(
        &mut self,
        session: &str,
        action: &crate::search::PaletteAction,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        use crate::search::PaletteAction;
        match action {
            PaletteAction::Rename => self.rename_session_input(session, w, cx),
            PaletteAction::Delete => self.begin_deletion(session, w, cx),
            PaletteAction::Archive => self.request_session_archive(session, w, cx),
            _ => {}
        }
    }

    pub(super) fn toggle_peer_actions(&mut self, row: &tip::PeerRow, w: &mut Window, cx: &mut Cx) {
        let which = Popover::PeerSession(row.clone());
        if self.state(cx).popover.as_ref() != Some(&which) && !row.current(self, w, cx) {
            return;
        }
        cx.emit(SidebarEvent::SessionMenu(which));
    }

    pub(in crate::desktop) fn peer_session_menu(
        &self,
        target: &tip::PeerRow,
        p: Palette,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let row = target.clone();
        let mut keys = keys::MenuKeys::new(window, p);
        // menu_item dismisses the menu before the mounted-row check.
        let item = menu_item(
            "copy-peer-session",
            "Copy session ID",
            "copy",
            p,
            cx,
            move |this, w, cx| {
                if !this.state(cx).switching_peer
                    && !this.preferences.read(cx).signing_out()
                    && let Err(message) = row.copy_id(this, w, cx)
                {
                    this.services.notices.show(message, cx);
                }
            },
        )
        .h(px(28.));
        let menu = panel(p).w(px(214.)).p(px(4.)).child(keys.item(
            item,
            "copy-peer-session",
            Some(&self.session_menu_rename),
            cx,
        ));
        keys.finish(menu, cx)
    }

    pub(in crate::desktop) fn session_menu(
        &self,
        session: &str,
        fork: Option<branches::fork::MenuFork>,
        p: Palette,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        if let Some(edit) = &self.sidebar_state.session_edit {
            return self.session_dialog(edit, p, cx);
        }
        let from_tab = self
            .state(cx)
            .menu_trigger
            .as_ref()
            .is_some_and(|id| id.starts_with("tab-actions-"));
        let menu_width = (214. * p.ui_size / 14.).max(208.);
        let mut menu = panel(p)
            .w(px(menu_width))
            .gap_0()
            .p(px(4.))
            .font_weight(FontWeight::NORMAL);
        let Some(s) = self.services.model.read(cx).session(session) else {
            return menu.child(caption("Session unavailable", p));
        };
        let pinned = s.pinned;
        let unread = s.unread;
        if self.state(cx).menu_trigger.is_none() {
            // At the pointer, the menu names what it acts on.
            menu = menu
                .child(
                    caption(s.title.clone(), p)
                        .font_weight(FontWeight::MEDIUM)
                        .px_2()
                        .pt(px(6.))
                        .pb(px(4.))
                        .truncate(),
                )
                .child(separator(p));
        }

        let folder = s.project_id.is_none().then(|| s.workspace.clone());
        let thread = s.provider_conversation_reference.clone();
        let cancel = self
            .services
            .model
            .read(cx)
            .archive_wait_observed(session)
            .filter(|_| waiting(s))
            .map(|sequence| {
                (sequence, {
                    let request = std::rc::Rc::new(archive_wait::CancelWait::new(
                        s,
                        sequence,
                        self.services.model.read(cx),
                    ));
                    move |_: &mut Sidebar, _: &mut Window, cx: &mut Cx| {
                        cx.emit(SidebarEvent::CancelWait(request.clone()))
                    }
                })
            });
        let target = session.to_owned();
        let rename = action("session-rename", "Rename", p, cx, move |this, w, cx| {
            this.rename_session_input(&target, w, cx);
        })
        .w_full()
        .px_2()
        .gap_2()
        .h(px(28.))
        .child(mark("pencil", 16., p.muted))
        .child("Rename");
        let mut keys = keys::MenuKeys::new(window, p);
        menu = menu.child(keys.item(rename, "rename", Some(&self.session_menu_rename), cx));
        let target = session.to_owned();

        menu = menu.child(
            menu_item(
                "session-pin",
                if pinned { "Unpin" } else { "Pin" },
                if pinned { "unpin" } else { "pin" },
                p,
                cx,
                move |this, _, cx| {
                    this.services.submissions.send(
                        Purpose::Other,
                        Command::PinSession {
                            command_id: id(),
                            session_id: target.clone(),
                            pinned: !pinned,
                        },
                        cx,
                    );
                },
            )
            .h(px(28.))
            .map(|button| keys.item(button, "pin", None, cx)),
        );
        let target = session.to_owned();

        menu = menu.child(
            menu_item(
                "session-mark",
                if unread {
                    "Mark as read"
                } else {
                    "Mark as unread"
                },
                "mail",
                p,
                cx,
                move |this, _, cx| {
                    this.services.submissions.send(
                        Purpose::Other,
                        Command::MarkSession {
                            command_id: id(),
                            session_id: target.clone(),
                            unread: !unread,
                        },
                        cx,
                    );
                },
            )
            .h(px(28.))
            .map(|button| keys.item(button, "mark", None, cx)),
        );

        if let Some(target) = fork {
            menu = menu.child(
                menu_item(
                    "session-fork",
                    "Fork",
                    "branch-alt",
                    p,
                    cx,
                    move |_, _, cx| cx.emit(SidebarEvent::Fork(target.clone())),
                )
                .h(px(28.))
                .map(|button| keys.item(button, "fork", None, cx)),
            );
        }
        if !from_tab {
            let target = session.to_owned();
            menu = menu.child(
                menu_item(
                    "open-tab",
                    "Open in new tab",
                    "chat",
                    p,
                    cx,
                    move |_, _, cx| {
                        cx.emit(SidebarEvent::Open(target.clone(), true));
                    },
                )
                .h(px(28.))
                .map(|button| keys.item(button, "new-tab", None, cx)),
            );
        }
        if let Some(folder) = folder {
            let target = session.to_owned();

            menu = menu.child(
                menu_item(
                    "session-promote",
                    "Make this folder a project",
                    "folder-plus",
                    p,
                    cx,
                    move |this, _, cx| {
                        if this
                            .services
                            .model
                            .read(cx)
                            .session(&target)
                            .is_some_and(|s| s.project_id.is_none() && s.workspace == folder)
                        {
                            this.services.submissions.send(
                                Purpose::Other,
                                Command::PromoteFolder {
                                    command_id: id(),
                                    folder: folder.clone(),
                                },
                                cx,
                            );
                        } else {
                            this.services
                                .notices
                                .show("The session’s project changed. Reopen its menu.".into(), cx);
                        }
                    },
                )
                .h(px(28.))
                .map(|button| keys.item(button, "promote", None, cx)),
            );
        }
        menu = menu.child(keys.separator());
        for (key, label, value) in [
            ("copy-session", "Copy session ID", Some(session)),
            ("copy-thread", "Copy thread ID", thread.as_deref()),
        ] {
            if let Some(value) = value.filter(|id| !id.is_empty()).map(str::to_owned) {
                menu = menu.child(
                    menu_item(key, label, "copy", p, cx, move |_, _, cx| {
                        crate::clipboard::write(value.clone(), cx)
                    })
                    .h(px(28.))
                    .map(|button| keys.item(button, key, None, cx)),
                );
            }
        }
        menu = menu.child(keys.separator());
        if let Some((sequence, cancel)) = cancel {
            menu = menu.child(
                menu_item(
                    format!(
                        "cancel-archive-menu-{}-{}-{sequence}",
                        self.services.model.read(cx).snapshot.epoch,
                        session
                    ),
                    "Cancel archive",
                    "archive",
                    p,
                    cx,
                    cancel,
                )
                .h(px(28.))
                .map(|button| keys.item(button, "cancel-archive", None, cx)),
            );
        }
        let target = session.to_owned();
        let delete = session.to_owned();
        let menu = menu
            .child(
                action("session-archive", "Archive", p, cx, move |this, w, cx| {
                    this.request_session_archive(&target, w, cx);
                })
                .w_full()
                .px_2()
                .gap_2()
                .h(px(28.))
                .child(mark("archive", 16., p.muted))
                .child("Archive")
                .map(|button| {
                    #[cfg(feature = "driver")]
                    let button = button.relative().child(acceptance::control_target(
                        self.state(cx).active,
                        acceptance::Control::Archive(acceptance::ArchiveControl::Archive),
                    ));
                    keys.item(button, "archive", None, cx)
                }),
            )
            .child(
                action("session-delete", "Delete…", p, cx, move |this, w, cx| {
                    this.begin_deletion(&delete, w, cx)
                })
                .w_full()
                .px_2()
                .gap_2()
                .h(px(28.))
                .text_color(p.danger)
                .child(mark("trash", 16., p.danger))
                .child("Delete…")
                .map(|button| keys.item(button, "delete", None, cx)),
            );
        keys.finish(menu, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{ArchiveBlocker, CommandReceipt, Edit, RunningDelegatedTask, SessionAction};
    #[test]
    fn only_the_requested_archive_can_offer_to_stop_tasks() {
        let mut edit = Edit {
            session: "parent".into(),
            title: "Example".into(),
            epoch: "one".into(),
            pending: Some("request".into()),
            action: SessionAction::Archive(vec![]),
            error: None,
        };
        let receipt = |session: &str| {
            Ok(CommandReceipt {
                provider_profile_id: None,
                project_id: None,
                command_id: "request".into(),
                accepted: false,
                session_id: Some(session.into()),
                turn_id: None,
                error: Some("Tasks are running".into()),
                archive_blocker: Some(ArchiveBlocker::DelegatedTasks {
                    tasks: vec![RunningDelegatedTask {
                        task_id: "child".into(),
                        title: "Review".into(),
                        provider: "codex".into(),
                        started_at_ms: 0.,
                    }],
                }),
                refusal: None,
            })
        };
        assert!(!edit.resolve("old", &receipt("parent")));
        assert!(edit.resolve("request", &receipt("elsewhere")));
        assert!(edit.error.is_some());
        assert!(matches!(&edit.action,SessionAction::Archive(tasks) if tasks.is_empty()));
        edit.pending = Some("request".into());
        assert!(edit.resolve("request", &receipt("parent")));
        assert!(matches!(&edit.action,SessionAction::Archive(tasks) if tasks[0].title=="Review"));
        assert!(!edit.resolve("request", &receipt("parent")));
    }
}
