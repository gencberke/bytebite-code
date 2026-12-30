use super::*;
use crate::activity::{
    self as sidebar, preview as tip,
    state::{SessionState, session_state},
};
use gpui_component::{
    IconName,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
};

impl PeerView {
    pub(super) fn note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_color(self.palette.muted)
            .text_size(px((self.palette.ui_size - 1.).max(11.)))
            .child(text.into())
    }

    fn copy_listed_id(
        &mut self,
        visit: &str,
        target: &tip::PeerRow,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.visit != visit {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        // The reader can still have a Session in its snapshot after a parent
        // or project change removed it from the current list.
        let matches = |s: &bytebite_code_contracts::SessionSummary| {
            target.matches(&self.peer, &snapshot.epoch, &s.id)
        };
        let listed = if self.activity {
            sidebar::listed_sessions(snapshot).into_iter().any(matches)
        } else {
            sidebar::project_rows(snapshot)
                .into_iter()
                .any(|g| g.sessions.into_iter().any(|r| matches(r.session)))
        };
        if listed && let Err(message) = target.copy_id(self, w, cx) {
            self.notice = Some(message);
            cx.notify();
        }
    }

    fn sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let visible = window.is_visible();
        if self.reader_paused || self.snapshot.is_none() || self.search.is_some() {
            self.activity_clock = None;
        }
        let p = self.palette;
        let mut sidebar = div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .w(px(258.))
            .flex_shrink_0()
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p_2()
                    .child(
                        Button::new("local")
                            .small()
                            .ghost()
                            .label("This computer")
                            .map(|button| {
                                #[cfg(feature = "driver")]
                                let button = button
                                    .children((cx.global::<ArchiveProbe>().0)("return-local", cx));
                                button
                            })
                            .disabled(!self.can_close(cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.can_close(cx) {
                                    cx.emit(PeerEvent::Close);
                                }
                            })),
                    )
                    .child(
                        Button::new("settings")
                            .small()
                            .ghost()
                            .label("Settings")
                            .disabled(!self.can_close(cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.can_close(cx) {
                                    cx.emit(PeerEvent::Settings);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .px_3()
                    .py_2()
                    .gap_1()
                    .child(self.note("Remote computer"))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.label.clone()),
                    ),
            );
        if self.upload_in_progress(cx) {
            sidebar = sidebar.child(self.note("Finish or cancel the upload first.").px_3());
        }
        if self.reader_paused {
            return sidebar;
        }
        let Some(snapshot) = &self.snapshot else {
            return sidebar;
        };
        let mut tabs = div().flex().flex_wrap().gap_1().p_2();
        for (activity, title) in [(false, "Projects"), (true, "Activity")] {
            tabs = tabs.child(
                Button::new(title)
                    .small()
                    .ghost()
                    .label(title)
                    .selected(self.search.is_none() && self.activity == activity)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.search = None;
                        this.activity = activity;
                        cx.notify();
                    })),
            );
        }
        tabs = tabs.child(
            Button::new("remote-search")
                .small()
                .ghost()
                .label("Search")
                .selected(self.search.as_ref().is_some_and(|s| s.archive.is_none()))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_search(false, window, cx))),
        );
        tabs = tabs.child(
            Button::new("remote-archive")
                .small()
                .ghost()
                .label("Archived")
                .selected(self.search.as_ref().is_some_and(|s| s.archive.is_some()))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_search(true, window, cx))),
        );
        sidebar = sidebar.child(tabs);
        if let Some(search) = &self.search {
            return sidebar.child(self.search_panel(search, snapshot, cx));
        }
        let mut list = div()
            .id("remote-sidebar")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_2();
        let now = chrono::Utc::now().timestamp_millis();
        let (groups, _, mut deadline) = if self.activity {
            sidebar::merged(
                [(self.peer.activity_id(), snapshot, &self.reads)],
                sidebar::ActivityGrouping::default(),
                now,
                &sidebar::ActivityFilters::default(),
                None,
            )
        } else {
            (sidebar::project_rows(snapshot), 0, i64::MAX)
        };
        for group in groups {
            list = list.child(self.note(group.title).px_2().py_2().truncate());
            for item in group.sessions {
                let row = item.session;
                let id = &row.id;
                let active = self.project_start.is_none() && self.selected.as_ref() == Some(id);
                let mut entry = div()
                    .id(format!("remote-row-{}-{id}", group.id))
                    .flex()
                    .items_center()
                    .gap_1()
                    .min_w_0()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .when(active, |d| d.bg(p.selected))
                    .child(div().flex_1().min_w_0().truncate().child(row.title.clone()));
                if row.pinned {
                    entry = entry.child(self.note("Pinned"));
                }
                if row.pending_requests > 0 {
                    entry = entry.child(self.note("Needs input").text_color(p.warning));
                } else if row.latest_turn_status.is_active() {
                    entry = entry.child(self.note("Working").text_color(p.success));
                } else if row.unread {
                    entry = entry.child(self.note("New").text_color(p.accent));
                }
                let state = session_state(row, item.background);
                let mark = match state {
                    SessionState::Done => Some(("Done", "icons/check-circle.svg", p.success)),
                    SessionState::Failed => Some(("Failed", "icons/record.svg", p.danger)),
                    _ => None,
                };
                if let Some((label, path, color)) = mark {
                    let until = self.reads.expiry(row, state).unwrap_or(i64::MAX);
                    if until > now {
                        deadline = deadline.min(until);
                        entry = entry.aria_description(label).child(
                            svg()
                                .path(path)
                                .size(px(16.))
                                .flex_shrink_0()
                                .text_color(color),
                        );
                    }
                }
                if self.can_close(cx) {
                    let id = id.clone();
                    entry = entry
                        .tab_index(0)
                        .role(Role::Button)
                        .aria_label(row.title.clone())
                        .focus_visible(move |d| d.border_1().border_color(p.accent))
                        .cursor_pointer()
                        .hover(move |d| d.bg(p.hover))
                        .on_click(cx.listener(move |this, _, _, cx| this.select(id.clone(), cx)));

                    let identity = format!(
                        "peer-preview-{}-{}-{}-{}",
                        self.visit, self.activity, snapshot.epoch, row.id
                    );
                    let (entry, mounted) = tip::trigger(
                        entry,
                        identity,
                        || tip::Key {
                            slot: 0.into(),
                            session: row.id.clone(),
                            epoch: snapshot.epoch.clone(),
                            peer: Some(self.peer.clone()),
                            activity: self.activity,
                        },
                        window,
                        cx,
                    );
                    let weak = cx.weak_entity();
                    let visit = self.visit.clone();
                    let actions =
                        move |menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
                            let weak = weak.clone();
                            let target = mounted.clone();
                            let visit = visit.clone();
                            let item = PopupMenuItem::new("Copy session ID")
                                .icon(IconName::Copy)
                                .on_click(move |_, w, cx| {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.copy_listed_id(&visit, &target, w, cx)
                                    });
                                });
                            menu.item(item)
                        };
                    let button = Button::new(format!(
                        "peer-actions-{}-{}-{}",
                        self.visit, group.id, row.id
                    ))
                    .small()
                    .ghost()
                    .tab_index(0)
                    .icon(IconName::Ellipsis)
                    .tooltip(format!("Actions for {}", row.title))
                    .opacity(if window.last_input_was_touch() {
                        1.
                    } else {
                        0.
                    })
                    .group_hover("peer-session-row", |s| s.opacity(1.))
                    .focus_visible(|s| s.opacity(1.))
                    .dropdown_menu_with_anchor(Anchor::TopRight, actions.clone());
                    list = list.child(
                        div()
                            .group("peer-session-row")
                            .flex()
                            .items_center()
                            .w_full()
                            .child(entry.flex_1().context_menu(actions))
                            .child(button),
                    );
                    continue;
                }
                list = list.child(entry);
            }
        }
        let visible = visible
            && self.window_visible
            && !self.disconnected
            && self.remote.readable(&self.peer);
        sidebar::sync_clock(self, |view| &mut view.activity_clock, visible, deadline, cx);
        sidebar.child(list)
    }
}

impl tip::List for PeerView {
    fn preview(&mut self) -> &mut Option<tip::Preview> {
        &mut self.preview
    }

    fn row<'a>(
        &'a self,
        key: &tip::Key,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<tip::Row<'a>> {
        if self.activity != key.activity
            || key.peer.as_ref() != Some(&self.peer)
            || self.disconnected
            || self.reader_paused
            || !self.window_visible
            || !self.can_close(cx)
            || self.management.is_some()
            || self.import.is_some()
            || self.search.is_some()
            || !self.remote.readable(&self.peer)
        {
            return None;
        }
        let snapshot = self.snapshot.as_ref().filter(|s| s.epoch == key.epoch)?;
        let session = snapshot
            .sessions
            .iter()
            .find(|s| s.id == key.session && s.archive.is_none())?;
        let background = snapshot
            .background_task_sessions
            .iter()
            .flatten()
            .any(|id| id == &session.id);
        Some(tip::Row {
            session,
            background,
            sequence: snapshot.sequence,
            palette: self.palette,
        })
    }

    fn request(
        &self,
        key: &tip::Key,
        row: &tip::Row<'_>,
    ) -> bytebite_code_native_client::session_preview::Request {
        bytebite_code_native_client::session_preview::Request::peer(
            &self.remote,
            &self.peer,
            &key.epoch,
            row.sequence,
            row.session,
        )
    }
}

impl Render for PeerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(c) = &self.composer {
            c.drop_area.set(None);
        }
        self.sync_read_receipt(window.is_visible(), cx);
        let p = self.palette;
        let mut main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_hidden();
        if self.reader_paused {
            return div()
                .size_full()
                .flex()
                .bg(p.background)
                .text_color(p.foreground)
                .child(self.sidebar(window, cx))
                .child(
                    main.items_center()
                        .justify_center()
                        .gap_2()
                        .child(self.note("Connecting…"))
                        .when(self.has_paused_transfer(cx), |area| {
                            area.child(
                                Button::new("cancel-paused-transfer")
                                    .small()
                                    .label("Cancel transfer")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.reader_paused && this.has_paused_transfer(cx) {
                                            this.close_files(cx);
                                        }
                                    })),
                            )
                        }),
                );
        }
        let title = match (&self.project_start, &self.session) {
            (Some(_), _) => format!("New session on {}", self.label),
            (_, Some(session)) => session.control.summary.title.clone(),
            _ => self.label.clone(),
        };
        let mut header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            );
        if self.snapshot.is_none() && (self.lease.is_some() || self.paused_files.is_some()) {
            header = header
                .child(self.note(if self.lease.is_none() {
                    "Transfer paused"
                } else if self.retry_count > 0 {
                    "Reconnecting…"
                } else {
                    "Connecting…"
                }))
                .child(
                    Button::new("cancel-remote-retry")
                        .small()
                        .ghost()
                        .label(if self.lease.is_none() {
                            "Cancel transfer"
                        } else if self.paused_files.is_some() {
                            "Cancel transfer and retries"
                        } else {
                            "Cancel"
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.stop_reconnecting(cx))),
                );
        }
        if self.disconnected {
            header = header.child(
                Button::new("reconnect")
                    .small()
                    .label("Reconnect")
                    .disabled(self.sending)
                    .on_click(cx.listener(|this, _, _, cx| this.connect(cx))),
            );
        } else if self.snapshot.is_some() {
            header = header.child(
                Button::new("refresh")
                    .small()
                    .ghost()
                    .label("Refresh")
                    .disabled(self.loading.is_some() || self.sending || self.reading.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.items = None;
                        this.timeline_scroll = None;
                        this.text_return = None;
                        this.jump = None;
                        this.chunk = None;
                        this.highlight = None;
                        this.receipt.pause();
                        this.page = None;
                        this.notice = None;
                        this.stop_notice = None;
                        this.reload(None, cx);
                    })),
            );
        }
        if self.locating {
            header = header.child(self.note("Finding message…")).child(
                Button::new("cancel-hit")
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.locating {
                            this.reading = None;
                            this.locating = false;
                            this.reload(None, cx);
                        }
                    })),
            );
        }
        if self.project_start.is_none()
            && self.session.is_some()
            && self.files.is_none()
            && self.terminal.is_none()
            && self.chunk.is_none()
        {
            header = header.child(self.subagent_button(cx));
        }
        if self.project_start.is_none() && self.files_allowed() {
            header = header.child(
                Button::new("remote-files")
                    .small()
                    .ghost()
                    .label("Files")
                    .selected(self.files.is_some())
                    .disabled(self.upload_in_progress(cx) || (self.files.is_none() && self.sending))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_files(cx))),
            );
        }
        if !self.disconnected
            && !self.archived
            && self.session.is_some()
            && self.project_start.is_none()
            && self.peer.permits(Scope::Terminal)
        {
            header = header.child(
                Button::new("terminal")
                    .small()
                    .ghost()
                    .label("Terminal")
                    .selected(self.terminal.is_some())
                    .disabled(self.upload_in_progress(cx))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_terminal(w, cx))),
            );
        }
        if self.archived && self.session.is_some() {
            header = header.child(self.note("Archived · Read only"));
        }
        if self.snapshot.is_some() && !self.disconnected && self.peer.permits(Scope::Operate) {
            if self.project_start.is_none()
                && let Some(button) = self.stop_button(cx)
            {
                header = header.child(button);
            }
            header = header.child(
                Button::new("deliveries")
                    .small()
                    .ghost()
                    .label("Deliveries")
                    .disabled(self.local_work.checking())
                    .selected(self.deliveries.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.local_work.checking() {
                            return;
                        }
                        if this.deliveries.take().is_none() {
                            this.local_work.close();
                            this.load_deliveries();
                        }
                        cx.notify();
                    })),
            );
        }
        if let Some(button) = self.local_work_button(cx) {
            header = header.child(button);
        }
        if let Some(button) = self.fork_button(None, cx) {
            header = header.child(button);
        }
        if let Some(button) = self.management_button(cx) {
            header = header.child(button);
        }
        main = main.child(header).children(self.import_confirmation(cx));
        if let Some(panel) = self.fork_recovery_panel(cx) {
            main = main.child(panel);
        }
        if let Some(panel) = self.management_panel(cx) {
            main = main.child(panel);
        }
        if let Some(rows) = &self.deliveries {
            main = main.child(self.delivery_panel(rows, cx));
        }
        if let Some(panel) = self.local_work_panel(cx) {
            main = main.child(panel);
        }
        if let Some(message) = self.stop_notice {
            main = main.child(self.note(message).px_4().py_2().text_color(p.warning));
        } else if self.stopping.is_some() && self.session.is_none() {
            main = main.child(self.note("Stopping turn…").px_4().py_2());
        }
        if self.upload_unconfirmed {
            main = main.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .child(self.note(files::UNCONFIRMED).text_color(p.warning))
                    .child(
                        Button::new("dismiss-upload-warning")
                            .small()
                            .ghost()
                            .label("Dismiss")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.upload_unconfirmed = false;
                                cx.notify();
                            })),
                    ),
            );
        }
        if let Some(notice) = self.notice.as_ref() {
            main = main.child(
                self.note(notice.clone())
                    .px_4()
                    .py_2()
                    .text_color(p.warning),
            );
        }
        if let Some(files) = &self.files {
            main = main.child(files.clone());
        } else if let Some(terminal) = &self.terminal {
            main = main.child(terminal.clone());
        } else if !self.disconnected {
            if self.session.is_some() {
                let live = self.live_history();
                // Project + reviews a new draft. Its template is not an opened
                // conversation and must not acknowledge unread replies.
                let mut feed = div().id("remote-history").flex_1().min_h_0();
                if self.project_start.is_none() {
                    feed = feed
                        .track_scroll(&self.scroll)
                        .overflow_y_scroll()
                        .child(self.history(window, cx));
                }
                if live
                    && !self.starting
                    && let Some(card) = self.request_card(window, cx)
                {
                    feed = feed.child(div().p_4().child(card));
                }
                if live && !self.starting {
                    self.restore_edit(window, cx);
                    if let Some(queue) = self.queue(cx) {
                        feed = feed.child(queue);
                    }
                }
                main = main.child(feed);
                if self.composer_ready() {
                    let composer = self.composer(window, cx);
                    #[cfg(feature = "driver")]
                    let composer = composer
                        .relative()
                        .children((cx.global::<ArchiveProbe>().0)("peer-composer", cx));
                    main = main.child(composer);
                }
            } else {
                let message = match &self.snapshot {
                    None => "Connecting…",
                    Some(_) if self.loading.is_some() => "Opening session…",
                    Some(s) if s.sessions.is_empty() => "No active sessions on this computer.",
                    _ => "Choose a remote session.",
                };
                main = main.child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(self.note(message)),
                );
            }
        }
        div()
            .size_full()
            .flex()
            .min_h_0()
            .min_w_0()
            .bg(p.background)
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            .relative()
            .capture_key_down(cx.listener(Self::import_key))
            .child(self.sidebar(window, cx))
            .child(main)
            .children(tip::overlay(self, window, cx))
            .children(self.import_overlay(window, cx))
    }
}
