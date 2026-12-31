use super::*;

impl PeerView {
    pub(super) fn note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_color(self.palette.muted)
            .text_size(px((self.palette.ui_size - 1.).max(11.)))
            .child(text.into())
    }

    fn heading(&self, cx: &Context<Self>) -> Div {
        let mut identity = div().flex_1().min_w_0().flex().flex_col().child(
            self.note(self.label.clone())
                .truncate()
                .id("remote-computer")
                .aria_label(format!("Remote computer {}", self.label)),
        );
        if !self.reader_paused {
            let title = match (&self.project_start, &self.session) {
                (Some(_), _) => Some(format!("New session on {}", self.label)),
                (_, Some(session)) => Some(session.control.summary.title.clone()),
                _ => None,
            };
            if let Some(title) = title {
                identity = identity.child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                );
            }
        }
        div()
            .flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .flex_shrink_0()
            .px_2()
            .py_1()
            .child(identity)
            .child(
                Button::new("local")
                    .tab_index(0)
                    .small()
                    .ghost()
                    .label("This computer")
                    .map(|button| {
                        #[cfg(feature = "driver")]
                        let button = button.children((cx.global::<ArchiveProbe>().0)(
                            &format!("return-local-{}", cx.entity_id()),
                            cx,
                        ));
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
                    .tab_index(0)
                    .small()
                    .ghost()
                    .label("Settings")
                    .disabled(!self.can_close(cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.can_close(cx) {
                            cx.emit(PeerEvent::Settings);
                        }
                    })),
            )
    }

    fn actions(&self, cx: &Context<Self>) -> Div {
        let mut tools = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_2()
            .pb_1();
        tools = tools.child(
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

        if self.project_start.is_none()
            && self.session.is_some()
            && self.files.is_none()
            && self.terminal.is_none()
            && self.chunk.is_none()
        {
            tools = tools.child(self.subagent_button(cx));
        }
        if self.project_start.is_none() && self.files_allowed() {
            tools = tools.child(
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
            tools = tools.child(
                Button::new("terminal")
                    .small()
                    .ghost()
                    .label("Terminal")
                    .selected(self.terminal.is_some())
                    .disabled(self.upload_in_progress(cx))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_terminal(w, cx))),
            );
        }
        if self.peer.permits(Scope::Operate) {
            tools = tools.child(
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
        if let Some(button) = self.fork_button(None, cx) {
            tools = tools.child(button);
        }
        if let Some(button) = self.management_button(cx) {
            tools = tools.child(button);
        }
        tools
    }

    fn controls(&self, window: &mut Window, cx: &mut Context<Self>) -> (Div, bool) {
        let mut controls = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .min_w_0()
            .border_b_1()
            .border_color(self.palette.border)
            .child(self.heading(cx));
        if self.upload_in_progress(cx) {
            controls = controls.child(self.note("Finish or cancel the upload first.").px_2());
        }
        if self.reader_paused {
            return (controls, false);
        }
        let mut header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_2()
            .pb_1();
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
        if self.disconnected || self.snapshot.is_none() {
            return (controls.child(header), false);
        }
        let expanded =
            window.use_keyed_state(format!("reader-actions-{}", self.visit), cx, |_, _| false);
        let open = *expanded.read(cx);
        for (id, label, archived) in [
            ("remote-search", "Search", false),
            ("remote-archive", "Archived", true),
        ] {
            let expanded = expanded.clone();
            let selected = self
                .search
                .as_ref()
                .is_some_and(|s| s.archive.is_some() == archived);
            header = header.child(
                Button::new(id)
                    .tab_index(0)
                    .small()
                    .ghost()
                    .label(label)
                    .selected(!open && selected)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        expanded.update(cx, |value, _| *value = false);
                        if open && selected {
                            cx.notify();
                        } else {
                            this.toggle_search(archived, window, cx);
                        }
                    })),
            );
        }
        header = header.child(
            Button::new("reader-actions")
                .tab_index(0)
                .small()
                .ghost()
                .label("Actions")
                .selected(open)
                .on_click(cx.listener(move |_, _, _, cx| {
                    expanded.update(cx, |value, _| *value = !*value);
                    cx.notify();
                })),
        );
        if self.peer.permits(Scope::Operate)
            && self.project_start.is_none()
            && let Some(button) = self.stop_button(cx)
        {
            header = header.child(button);
        }
        if let Some(button) = self.local_work_button(cx) {
            header = header.child(button);
        }
        if self.archived && self.session.is_some() {
            header = header.child(self.note("Archived · Read only"));
        }
        (
            controls
                .child(header)
                .when(open, |area| area.child(self.actions(cx))),
            open,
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
        let (controls, actions_open) = self.controls(window, cx);
        let mut pane = div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .bg(p.background)
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            .relative()
            .child(controls);
        let mut main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden();
        if self.reader_paused {
            return pane.child(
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
        // Expanding Actions keeps the search query and results for the return.
        if !actions_open && let (Some(search), Some(snapshot)) = (&self.search, &self.snapshot) {
            pane = pane.child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .h(relative(0.38))
                    .max_h(px(224.))
                    .min_h(px(116.))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(p.border)
                    .child(self.search_panel(search, snapshot, cx)),
            );
        }
        main = main.children(self.import_confirmation(cx));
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
            // Only its own output and caret draw it again. A reused frame has
            // no accessibility nodes, so their readers get a new one.
            main = main.child(if window.is_a11y_active() {
                terminal.clone().into_any_element()
            } else {
                let place = gpui::StyleRefinement::default();
                terminal
                    .clone()
                    .cached(place.size_full().min_w_0().min_h_0())
                    .into_any_element()
            });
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
                    // A narrow pane can wrap the model, attachment and send
                    // controls onto several lines. Keep both regions reachable.
                    let composer = self.composer(window, cx);
                    let max_height = if self.project_start.is_some() {
                        1.
                    } else {
                        0.65
                    };
                    let viewport = div()
                        .id("reader-composer")
                        .min_w_0()
                        .min_h_0()
                        .max_h(relative(max_height))
                        .overflow_y_scroll()
                        .child(composer);
                    #[cfg(feature = "driver")]
                    let viewport = viewport
                        .relative()
                        .children((cx.global::<ArchiveProbe>().0)(
                            &format!("peer-composer-{}", cx.entity_id()),
                            cx,
                        ));
                    main = main.child(viewport);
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
        pane.capture_key_down(cx.listener(Self::import_key))
            .child(main)
            .children(self.import_overlay(window, cx))
    }
}
