use super::*;

impl Desktop {
    /// The inherited permissions can be inspected but cannot be changed here.
    pub(super) fn side_settings(&self, key: TabId, p: Palette, cx: &App) -> Div {
        let Some(s) = self.summary(key, cx) else {
            return div();
        };
        let active = s.latest_turn_status.is_active();
        let check = self.check(key, cx);
        let catalog = check.and_then(|c| c.work_mode_catalog.as_ref());
        let modes = if active {
            self.tabs[&key]
                .read(cx)
                .active_turn()
                .and_then(|t| t.work_modes.as_ref())
        } else {
            s.next_work_modes.as_ref()
        };
        let label = if active && self.tabs[&key].read(cx).active_turn().is_none() {
            "Checking permissions…".into()
        } else {
            modes
                .or_else(|| catalog.map(|c| &c.default_modes))
                .map(|m| {
                    catalog
                        .and_then(|c| c.label(m))
                        .unwrap_or_else(|| m.runtime_mode.clone())
                })
                .unwrap_or_else(|| "Provider defaults".into())
        };
        let model = if active {
            &s.latest_model_selection
        } else {
            s.next_model_selection
                .as_ref()
                .unwrap_or(&s.latest_model_selection)
        };
        let name = check
            .and_then(|c| c.availability.as_ref())
            .and_then(|a| a.models.iter().find(|m| m.id == model.model))
            .map_or(&model.model, |m| &m.label);
        let name = choices::model::selection_label(name, model);
        let plan = modes
            .is_some_and(|m| m.interaction_mode == bytebite_code_contracts::InteractionMode::Plan);
        let mode = modes
            .or_else(|| catalog.map(|c| &c.default_modes))
            .and_then(|m| {
                let known = &catalog?.runtime_modes;
                known.iter().find(|entry| entry.id == m.runtime_mode)
            });
        let (glyph, ink) = match mode {
            Some(mode) if !plan => (
                choices::permissions::permission_icon(mode),
                if choices::permissions::warning(mode) {
                    p.warning
                } else {
                    p.foreground
                },
            ),
            _ => ("hand-raised", p.foreground),
        };
        let face = row()
            .flex_none()
            .max_w(px(160.))
            .gap(px(6.))
            .px(px(8.))
            .h(px(24.))
            .text_color(ink)
            .child(mark(glyph, 14., ink))
            .child(div().min_w_0().truncate().child(label.clone()));
        let permissions = if let Some(mode) = mode {
            use crate::desktop::menus::choice_row::{ChoiceRow, choice_panel};
            let note = if plan {
                format!(
                    "Plan is active. {} is saved for execution after Plan.",
                    mode.label
                )
            } else {
                "Applies to the next message. Active and queued messages keep their permissions."
                    .into()
            };
            let info = ChoiceRow {
                id: mode.id.clone(),
                label: mode.label.clone(),
                description: mode.description.clone(),
                icon: Some(choices::permissions::permission_icon(mode)),
                warning: choices::permissions::warning(mode),
                checked: None,
            };
            gpui_base::Popover::new(format!("side-permissions-{key}"))
                .anchor(Anchor::BottomLeft)
                .offset(px(6.))
                .trigger_with(move |_, _, _| {
                    face.id("permission-mode")
                        .role(Role::Button)
                        .aria_label(format!("Permissions: {label}"))
                        .tab_index(0)
                        .cursor_pointer()
                        .rounded(px(6.))
                        .hover(move |item| item.bg(p.hover))
                        .focus_visible(move |item| item.shadow(p.focus_halo()))
                        .tooltip(move |w, cx| {
                            bytebite_code_native::tooltip::Tooltip::new(note.clone()).build(w, cx)
                        })
                        .into_any_element()
                })
                .content(move |_, _, _| choice_panel(p).child(info.content(p)))
                .into_any_element()
        } else {
            face.into_any_element()
        };
        row()
            .w_full()
            .h(px(36.))
            .gap(px(4.))
            .font_family(Theme::global(cx).font_family.clone())
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            .child(permissions)
            .child(fill())
            .child(
                row()
                    .min_w_0()
                    .gap(px(6.))
                    .px(px(8.))
                    .mr(px(8.))
                    .child(sidebar::provider_mark(
                        &s.provider,
                        cx.global::<Appearance>().preferences.provider_colors,
                        p,
                    ))
                    .child(div().min_w_0().truncate().child(name)),
            )
    }

    pub(in crate::desktop) fn side_card(
        &mut self,
        key: TabId,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let p = Palette::current(cx);
        let Some(parent) = self.summary(key, cx).map(|s| s.id.clone()) else {
            return div();
        };
        let mut card = column()
            .size_full()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(bytebite_code_native::appearance::page(cx))
            .font_family(cx.global::<Appearance>().conversation.clone());
        if let Some(focus) = self.branches.cards.focus.get(&parent) {
            card = card.track_focus(focus);
        }
        let child = self.side_key(&parent, cx);
        if let Some(inspector) = self.strip_for(key, cx) {
            card = card.child(inspector.update(cx, |view, cx| view.tabs(cx)));
        }
        if let Some(op) = self.branches.pending(&parent, false) {
            let mut info = column().px(px(12.)).pt(px(8.)).gap(px(8.));
            if let Some(text) = op.question() {
                info = info.child(div().truncate().child(text.to_owned()));
            }
            if op.sending() || op.destination().is_some() {
                info = info.child(caption("Opening side chat…", p));
            } else {
                let token = op.token().to_owned();
                let parent_id = parent.clone();
                info = info
                    .child(caption(
                        "Delivery is unconfirmed. Checking won’t resend the question.",
                        p,
                    ))
                    .child(button(
                        format!("check-side-{key}"),
                        "Check delivery",
                        p,
                        cx,
                        move |s, w, cx| {
                            if s.state(cx).active == key && s.side_shown(key, cx) {
                                s.check_launch(key, &token, cx);
                                // The check button leaves the tree immediately.
                                // Keep focus in this card without stealing it on a late reply.
                                if let Some(child) = s.side_of(key, cx) {
                                    s.focus_conversation(child, w, cx);
                                } else if let Some(focus) = s.branches.cards.focus.get(&parent_id) {
                                    focus.focus(w, cx);
                                }
                            }
                        },
                    ));
            }
            card = card.child(info.flex_shrink_0());
            if child.is_none() && !self.branches.cards.drafts.contains_key(&parent) {
                return card;
            }
        }
        if let Some(child) = child {
            let time = self
                .summary(child, cx)
                .and_then(|s| chrono::DateTime::from_timestamp_millis(s.created_at_ms as i64))
                .map(|date| {
                    date.with_timezone(&chrono::Local)
                        .format("%-I:%M %p")
                        .to_string()
                })
                .unwrap_or_default();
            card = card.child(
                div()
                    .flex_none()
                    .px(px(12.))
                    .pt(px(8.))
                    .child(notices::plain(
                        Some(mark("clock", 16., p.muted)),
                        format!(
                            "Recent messages copied at {time}. Newer messages aren’t included."
                        ),
                        p,
                    )),
            );
            return card.child(
                fill()
                    .min_h_0()
                    .child(self.conversation(child, width, w, cx)),
            );
        }
        if self.side_row(&parent, false, cx).is_some()
            && !self.branches.cards.drafts.contains_key(&parent)
        {
            return card.child(button(
                format!("reload-side-{key}"),
                "Open side chat",
                p,
                cx,
                move |s, w, cx| s.open_side(key, w, cx),
            ));
        }
        let introduction=column().id(format!("intro-{key}")).flex_1().min_h_0().overflow_y_scroll()
            .gap(px(4.)).px(px(16.)).pt(px(8.)).pb(px(24.)).child(fill())
            .child(div().font_weight(FontWeight::MEDIUM).child("Ask without interrupting this Session"))
            .child(caption("Your first message brings in recent messages from this Session. Side chat uses the same folder, model and permissions for edits and commands.",p));
        card.child(introduction).child(
            column()
                .px(px(12.))
                .pb(px(12.))
                .flex_shrink_0()
                .child(self.first_side_composer(key, &parent, p, w, cx)),
        )
    }
}

impl Desktop {
    pub(in crate::desktop) fn side_status(&self, key: TabId, cx: &App) -> &'static str {
        let Some(row) = self.summary(key, cx) else {
            return "New";
        };
        let parent = &row.id;
        let child = self.side_row(parent, false, cx);
        let draft = if let Some(chat) = child {
            self.tabs
                .values()
                .map(|view| view.read(cx))
                .find(|t| t.session.as_ref() == Some(&chat.id))
                .map(|t| &t.draft)
        } else {
            self.branches.cards.drafts.get(parent).map(|e| &e.draft)
        };
        match child {
            Some(chat) if chat.pending_requests > 0 => "Needs reply",
            Some(chat) if chat.latest_turn_status == TurnStatus::Stopping => "Stopping",
            Some(chat) if chat.latest_turn_status == TurnStatus::Working => "Working",
            _ if self.branches.pending(parent, false).is_some() => "Checking send",
            _ if draft.is_some_and(|d| *d != Draft::default()) => "Draft",
            Some(chat) if chat.latest_turn_status == TurnStatus::Interrupted => "Stopped",
            Some(chat) if chat.latest_turn_status == TurnStatus::Failed => "Failed",
            Some(_) => "Done",
            None => "New",
        }
    }

    pub(in crate::desktop) fn side_detail(
        &self,
        key: TabId,
        p: Palette,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        let parent = &self.summary(key, cx)?.id;
        let child = self.side_row(parent, false, cx);
        let opening = self.branches.pending(parent, false);
        let draft = if let Some(chat) = child {
            self.tabs
                .values()
                .map(|view| view.read(cx))
                .find(|t| t.session.as_ref() == Some(&chat.id))
                .map(|t| &t.draft)
        } else {
            self.branches.cards.drafts.get(parent).map(|e| &e.draft)
        };
        if draft.is_none() && child.is_none() && opening.is_none() {
            return None;
        }
        let status = self.side_status(key, cx);
        let preview = draft
            .and_then(|d| {
                if !d.text.trim().is_empty() {
                    Some(d.text.as_str())
                } else if let Some(edits::ReviewComment::Reply { quote, .. }) = d.comments.first() {
                    Some(quote.as_str())
                } else {
                    None
                }
            })
            .or_else(|| child?.latest_turn_preview.as_deref())
            .unwrap_or("Ask a side question");
        let preview = preview
            .chars()
            .take(160)
            .collect::<String>()
            .replace(['\n', '\r'], " ");
        let quiet = matches!(status, "New" | "Done");
        let state = (!quiet).then(|| caption(status, p));
        let value = row().flex_none().gap(px(4.)).children(state).child(mark(
            "chevron-right-md",
            16.,
            p.muted,
        ));
        Some(details::filled(
            action(
                format!("side-details-{key}"),
                if quiet {
                    format!("Open side chat, {preview}")
                } else {
                    format!("Open side chat, {status}, {preview}")
                },
                p,
                cx,
                move |s, w, cx| s.open_side(key, w, cx),
            ),
            Some(mark("chats", 16., p.muted).into_any_element()),
            preview,
            Some(value.into_any_element()),
        ))
    }
}
