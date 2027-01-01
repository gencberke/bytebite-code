//! Editable input, selections and explicitly granted attachment handles.
use super::conversation::{Event, ViewCx};
use super::delivery::Mode;
use super::*;
use bytebite_code_contracts::{InteractionMode, WorkspaceChoice};
use gpui_component::{
    Sizable as _,
    input::{Enter, IndentInline, MoveDown, MoveUp},
};

impl Conversation {
    pub(super) fn model_name(&self, narrow: bool, cx: &App) -> String {
        let provider = self.check(cx);
        self.selection(cx)
            .map(|s| {
                let label = provider
                    .and_then(|c| c.availability.as_ref())
                    .and_then(|a| a.models.iter().find(|m| m.id == s.model))
                    .map_or(&s.model, |m| &m.label);
                match s.effort.as_ref().filter(|e| !e.is_empty()) {
                    Some(effort) if !narrow => {
                        format!("{label} · {}", choices::model::effort_label(effort))
                    }
                    _ => label.clone(),
                }
            })
            .unwrap_or_else(|| "Choose model".to_string())
    }

    pub(super) fn continuation_block<'a>(&self, cx: &'a App) -> Option<&'a str> {
        let row = self.summary(cx)?;
        let reason = row.continuation_unavailable_reason.as_deref()?;
        let removed = &self.services.model.read(cx).snapshot.removed_providers;
        // A new provider conversation may still be awaiting its reference.
        let confirming = row.provider_conversation_reference.is_none()
            && row.latest_turn_status.is_active()
            && !removed
                .iter()
                .any(|p| p.provider_instance == row.provider_instance);
        (!confirming).then_some(reason)
    }

    pub(super) fn composer_read_only(&self, cx: &App) -> bool {
        self.services.model.read(cx).storage_unavailable()
            || !self.editor.loaded()
            || self.continuation_block(cx).is_some()
            || self.editing_saved_comment()
            || self.editing_queue()
    }

    pub(super) fn can_change_context(&self, cx: &App) -> bool {
        self.editor.loaded()
            && (!self.uncertain
                || (!self.is_side(cx) && self.receipts.independent_edit(&self.draft)))
    }

    /// The Turn a Stop is ending, before or after the engine confirms it.
    pub(super) fn stopping_turn(&self, cx: &App) -> Option<String> {
        let turn = self.active_turn()?;
        let submissions = self.services.submissions.read(cx);
        submissions.stops.stopping_turn_id(&turn.session_id, turn)
    }

    pub(super) fn follow_up_modes(&self, cx: &App) -> (Mode, Mode) {
        self.services.model.read(cx).follow_up_modes(
            self.summary(cx),
            self.active_turn(),
            self.stopping_turn(cx).is_some(),
            &self.draft,
            &self.draft_files,
        )
    }

    pub(super) fn delivery_keys(&self, cx: &App) -> edits::Shortcuts {
        let (primary, modified) = self.follow_up_modes(cx);
        self.receipts
            .shortcuts(&self.draft, self.latest_delivery_turn(), primary, modified)
    }

    pub(super) fn sync_composer_hint(&self, window: &mut Window, cx: &mut App) {
        if self.is_side(cx) || self.archive.is_some() {
            return;
        }
        let hint = if self.active_turn().is_none() {
            "Message ByteBite Code"
        } else if self.stopping_turn(cx).is_some() {
            "Queue a message, then choose Resume"
        } else if self.follow_up_modes(cx).0 == Mode::Steer {
            "Steer the current turn"
        } else {
            "Queue a message"
        };
        // set_placeholder notifies the view. Only a transition needs an update.
        if self.input.read(cx).presentation().placeholder().as_str() != hint {
            self.input
                .clone()
                .update(cx, |input, cx| input.set_placeholder(hint, window, cx));
        }
    }
}

fn composer_surface(cx: &App) -> Hsla {
    let p = Palette::current(cx);
    p.background
        .blend(p.foreground.opacity(if p.dark { 0.075 } else { 0.025 }))
}

pub(super) fn composer_frame(cx: &App) -> Div {
    column()
        .w_full()
        .rounded(px(23.))
        .bg(composer_surface(cx).opacity(cx.global::<Appearance>().composer_opacity))
        .border_1()
        .border_color(Palette::current(cx).border)
        .p(px(8.))
}

/// The room a message field takes in the composer. The small editor supplies
/// 8px horizontal and 2px vertical padding. Center the first line on the 36px
/// track and reserve a second line.
pub(super) fn field_frame(p: Palette) -> Div {
    let reading = p.chat_size + 1.;
    let line = reading * 1.4;
    let inset = ((36. - line) / 2. - 2.).max(0.);
    div()
        .w_full()
        .pt(px(4. + inset))
        .pb(px(inset))
        .min_h(px(40. + line))
        .text_size(px(reading))
}

pub(super) fn field_text(input: &Entity<TextareaState>, p: Palette, cx: &App) -> Textarea {
    let reading = p.chat_size + 1.;
    Textarea::new(input)
        .small()
        .appearance(false)
        .bordered(false)
        .text_size(px(reading))
        .font_family(cx.global::<Appearance>().conversation.clone())
        .line_height(px(reading * 1.4))
}

/// The one filled control at the end of the composer.
pub(super) fn round_button(
    name: String,
    label: &'static str,
    glyph: &'static str,
    ready: bool,
    p: Palette,
    cx: &ViewCx,
    act: impl Fn(&mut Conversation, &mut Window, &mut ViewCx) + 'static,
) -> Stateful<Div> {
    let ink = if ready {
        p.accent_text
    } else {
        disabled_ink(p, cx)
    };
    action(name, label, primary(p, ready), cx, act)
        .size(px(36.))
        .rounded_full()
        .bg(p.accent)
        .justify_center()
        .child(mark(glyph, if glyph == "clock" { 16. } else { 20. }, ink))
        .when(!ready, |el| {
            el.bg(p.accent.opacity(0.5))
                .cursor_default()
                .tab_stop(false)
        })
}

impl Conversation {
    pub(super) fn suggestion_key(&self, key: &str, window: &mut Window, cx: &mut ViewCx) -> bool {
        if self.key == self.state(cx).active
            && self.suggestions.read(cx).is_open()
            && !self.state(cx).covered()
            && self.input.focus_handle(cx).is_focused(window)
            && !self.input.read(cx).is_composing()
            && self.suggestions.update(cx, |v, cx| v.key(key, window, cx))
        {
            cx.stop_propagation();
            return true;
        }
        false
    }

    pub(super) fn draft_recovery(&self, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        row()
            .gap(px(8.))
            .px(px(8.))
            .child(caption("Could not open the saved draft. Editing is paused.", p).flex_1())
            .child(button(
                format!("reopen-draft-{key}"),
                "Retry",
                p,
                cx,
                move |this, w, cx| this.reopen_draft(w, cx),
            ))
    }

    pub(super) fn offline_stop_hint(&self, p: Palette, cx: &App) -> Option<Div> {
        let history = self.history.as_ref()?;
        (!self.services.submissions.read(cx).online && history.latest_outside_page()).then(|| {
            caption(
                "Stop applies to a newer turn. Jump to latest to view it.",
                p,
            )
        })
    }

    /// `queue` is the tray that the message frame partly covers.
    pub(super) fn composer(&self, narrow: bool, queue: Option<AnyElement>, cx: &ViewCx) -> Div {
        let p = Palette::current(cx);
        #[cfg(feature = "driver")]
        self.composer_renders.set(self.composer_renders.get() + 1);
        // Each looks its Session and delivery journal up. One answer serves a frame.
        let read_only = self.composer_read_only(cx);
        let keys = self.delivery_keys(cx);
        let mut body = composer_frame(cx)
            .when(self.in_use, |frame| frame.border_color(p.ring.opacity(0.7)))
            .children(self.editor_notice(cx));
        // A queued message takes the frame. The Session's draft waits out of
        // it with its files, and the edit's own field owns Enter.
        let editing = self.queue_edit_fields(cx);
        let edits = editing.is_some();
        body = match editing {
            Some(fields) => body.child(fields),
            None => body
                .children(self.draft_tray(p, cx))
                .child(self.message_field(read_only, p, cx)),
        };
        let mut tools = self.message_settings(narrow, read_only, p, cx);
        if let Some(turn) = self.active_turn() {
            if self.controls.armed.as_ref() == Some(&turn.id) {
                tools = tools.child(caption("Esc again to stop", p));
            }
            tools = tools.child(self.stop_button(turn, &keys, read_only, p, cx));
        } else if edits {
            tools = tools.children(self.save_edit_button(cx));
        } else {
            tools = tools.child(self.send_button(&keys, read_only, p, cx));
        }
        let outer = self.delivery_status(&keys, p, cx).children(queue);
        if edits {
            return outer.child(self.lifted(body.child(tools), p, cx));
        }
        if self.controls.dropping {
            body = body.border_color(p.accent).child(
                caption("Drop files to attach", p)
                    .text_color(p.accent)
                    .px(px(8.)),
            );
        }
        let card = self.lifted(body.child(tools), p, cx);
        self.reference_target(outer.child(card), cx)
    }

    /// The shadow of the card in use. Every frame of the scene behind a new
    /// session draws it again, so only what the card leaves visible is drawn.
    fn lifted(&self, card: Div, p: Palette, cx: &App) -> Div {
        // Glass would show the shadow's part below the card's round corners.
        if !self.in_use || cx.global::<Appearance>().composer_opacity < 1. {
            return card;
        }
        let shadow = canvas(
            |_, _, _| (),
            move |card, _, window, _| {
                let shadows = p.lifted_shadow();
                // Farther out the cast shadow changes no color by half a step.
                let all =
                    Bounds::new(card.origin + point(px(0.), px(12.)), card.size).dilate(px(27.));
                // Lies within the round corners, whose radius is 23.
                let hidden = card.dilate(px(-8.));
                let sides = [
                    Bounds::from_corners(all.origin, point(all.right(), hidden.top())),
                    Bounds::from_corners(point(all.left(), hidden.bottom()), all.bottom_right()),
                    Bounds::from_corners(
                        point(all.left(), hidden.top()),
                        point(hidden.left(), hidden.bottom()),
                    ),
                    Bounds::from_corners(
                        point(hidden.right(), hidden.top()),
                        point(all.right(), hidden.bottom()),
                    ),
                ];
                for bounds in sides {
                    window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                        window.paint_drop_shadows(card, px(23.).into(), &shadows)
                    });
                }
            },
        )
        .absolute()
        .inset_0();
        div().relative().w_full().child(shadow).child(card)
    }

    fn has_message(&self) -> bool {
        self.intake.preparing()
            || !self.draft.text.trim().is_empty()
            || !self.draft.attachment_ids.is_empty()
            || !self.draft.comments.is_empty()
            || !self.draft.skills.is_empty()
    }

    fn send_block(&self, cx: &App) -> Option<&'static str> {
        let submissions = self.services.submissions.read(cx);
        submissions.configuration.blocked(self.session.as_deref())
    }

    fn draft_tray(&self, p: Palette, cx: &ViewCx) -> Option<Stateful<Div>> {
        let key = self.key;
        if self.draft.comments.is_empty()
            && self.draft.attachment_ids.is_empty()
            && self.draft.skills.is_empty()
        {
            return None;
        }
        let mut tray = row()
            .id(format!("draft-tray-{key}-{}", self.generation))
            .w_full()
            .max_h(px(184.))
            .overflow_y_scroll()
            .flex_wrap()
            .gap(px(8.))
            .py(px(6.))
            .px(px(4.));
        for (index, file) in self.draft.attachment_ids.iter().enumerate() {
            let label = self
                .draft_files
                .get(file)
                .map(|entry| entry.name.clone())
                .unwrap_or_else(|| format!("Attachment {}", index + 1));
            let file = file.clone();
            let remove = format!("Remove {label}");
            let tile = self.draft_tile(&file, label.clone(), index + 1, p, cx);
            tray = tray.child(
                div()
                    .relative()
                    .flex_none()
                    .child(
                        tile.id(format!("draft-file-{key}-{file}"))
                            .aria_label(label.clone())
                            .tooltip(move |w, cx| {
                                gpui_component::tooltip::Tooltip::new(label.clone()).build(w, cx)
                            }),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(-5.))
                            .right(px(-4.))
                            .size(px(20.))
                            .rounded_full()
                            .bg(p.popover)
                            .child(
                                icon(
                                    format!("detach-{file}"),
                                    remove,
                                    "x",
                                    p,
                                    cx,
                                    move |this, w, cx| this.detach_file(&file, w, cx),
                                )
                                .size(px(20.))
                                .rounded_full(),
                            ),
                    ),
            );
        }
        if !self.draft.comments.is_empty() {
            tray = tray.children(self.review_controls(cx));
        }
        for (index, skill) in self.draft.skills.iter().enumerate() {
            tray = tray.child(
                row()
                    .pl(px(8.))
                    .rounded(px(8.))
                    .bg(p.code)
                    .child(caption(skill.name.clone(), p))
                    .child(icon(
                        format!("remove-skill-{key}-{index}"),
                        "Remove skill",
                        "x",
                        p,
                        cx,
                        move |this, _, cx| {
                            if index < this.draft.skills.len() {
                                this.draft.skills.remove(index);
                                this.persist(cx);
                                this.changed(cx);
                            }
                        },
                    )),
            );
        }
        Some(tray)
    }

    fn message_field(&self, read_only: bool, p: Palette, cx: &ViewCx) -> Div {
        let weak = cx.weak_entity();
        field_frame(p)
            .map(|body| {
                #[cfg(feature = "driver")]
                let body = body
                    .relative()
                    .child(acceptance::control_target(
                        self.key,
                        acceptance::Control::Archive(acceptance::ArchiveControl::Composer),
                    ))
                    .children(acceptance::render::editor(self, cx));
                body
            })
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.accept_enter()))
            .capture_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, _| {
                if event.keystroke.key == "enter" {
                    this.enter_released();
                }
            }))
            // Bound input actions run before the raw keyboard listener.
            .capture_action(cx.listener(move |this, _: &MoveUp, w, cx| {
                if this.suggestions.read(cx).is_open() {
                    this.suggestion_key("up", w, cx);
                } else if this.recall(conversation::Recall::Up, w, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(move |this, _: &MoveDown, w, cx| {
                this.suggestion_key("down", w, cx);
            }))
            .capture_action(cx.listener(move |this, _: &IndentInline, w, cx| {
                this.suggestion_key("tab", w, cx);
            }))
            .capture_action(cx.listener(move |this, action: &Enter, w, cx| {
                if !action.shift && !action.secondary {
                    this.suggestion_key("enter", w, cx);
                }
            }))
            // The input already emitted PressEnter. Don't insert a second newline.
            .on_action(|_: &Enter, _, cx| cx.stop_propagation())
            .child(
                field_text(&self.input, p, cx)
                    .readonly(read_only)
                    .on_paste(move |item, w, cx| {
                        weak.update(cx, |this, cx| this.paste_attachments(item, w, cx))
                            .unwrap_or(true)
                    })
                    .aria_label("Message")
                    .when(p.dark && self.draft.text.is_empty(), |input| {
                        input.opacity(0.83)
                    }),
            )
    }

    fn message_settings(&self, narrow: bool, read_only: bool, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        let selected = self.selection(cx);
        let provider = self.check(cx);
        let model_name = self.model_name(narrow, cx);
        let permission = self.work_modes(cx).and_then(|modes| {
            let catalog = provider?.work_mode_catalog.as_ref()?;
            let mode = catalog
                .runtime_modes
                .iter()
                .find(|entry| entry.id == modes.runtime_mode)
                .or_else(|| catalog.runtime_modes.first())?;
            if modes.interaction_mode == InteractionMode::Plan {
                return Some((
                    catalog.plan_runtime_label.as_deref().unwrap_or("Plan"),
                    "hand-raised",
                    p.foreground,
                    format!(
                        "Plan is active. {} is saved for execution after Plan.",
                        mode.label
                    ),
                ));
            }
            Some((
                mode.label.as_str(),
                choices::permissions::permission_icon(mode),
                if choices::permissions::warning(mode) {
                    p.warning
                } else {
                    p.foreground
                },
                "Applies to the next message. Active and queued messages keep their permissions."
                    .to_owned(),
            ))
        });
        let provider = provider
            .map(|check| check.provider.as_str())
            .or_else(|| selected.map(|s| s.provider.as_str()))
            .unwrap_or("");
        row()
            .gap(px(4.))
            .w_full()
            .h(px(36.))
            .font_family(Theme::global(cx).font_family.clone())
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            // An edit keeps its message's files and takes no new ones.
            .when(!self.editing_queue(), |tools| {
                tools.child(
                    action(
                        format!("attach-{key}"),
                        "Attach file",
                        p,
                        cx,
                        move |this, w, cx| this.pick_attachments(w, cx),
                    )
                    .size(px(36.))
                    .rounded_full()
                    .justify_center()
                    .child(mark("plus", 18., p.foreground))
                    .when(read_only, |v| {
                        v.tab_stop(false).cursor_default().opacity(0.5)
                    }),
                )
            })
            .when_some(permission, |tools, (permission, glyph, ink, note)| {
                let open = self.state(cx).popover == Some(Popover::Permissions(key));
                let hint = if narrow { permission.to_owned() } else { note };
                tools.child(
                    menu_action(
                        format!("permissions-{key}"),
                        format!("Permissions: {permission}"),
                        p,
                        cx,
                        move |_, _, cx| cx.emit(Event::Toggle(Popover::Permissions(key))),
                    )
                    .px(px(6.))
                    .rounded_full()
                    .aria_expanded(open)
                    .font_weight(FontWeight::NORMAL)
                    .when(open, |el| el.bg(p.hover))
                    .text_color(ink)
                    .child(mark(glyph, 14., ink))
                    .when(!narrow, |el| {
                        el.child(div().truncate().child(permission.to_owned()))
                    })
                    .max_w(px(160.))
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                    }),
                )
            })
            .child(fill())
            .child(
                menu_action(
                    format!("model-{key}"),
                    format!("Model and options, {}", provider_label(provider)),
                    p,
                    cx,
                    move |_, _, cx| cx.emit(Event::Toggle(Popover::Model(key))),
                )
                .flex_shrink(1.)
                .min_w_0()
                .px(px(8.))
                .mr(px(8.))
                .rounded_full()
                .child(sidebar::provider_mark(
                    provider,
                    cx.global::<Appearance>().preferences.provider_colors,
                    p,
                ))
                .child(div().truncate().min_w_0().child(model_name)),
            )
    }

    fn stop_button(
        &self,
        turn: &TurnOverview,
        keys: &edits::Shortcuts,
        read_only: bool,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let key = self.key;
        let blocked = self.send_block(cx);
        let disabled_ink = disabled_ink(p, cx);
        let stopping = self.stopping_turn(cx).is_some();
        let turn_id = turn.id.clone();
        let stop = action(
            format!("stop-{key}"),
            if stopping {
                "Stopping…"
            } else {
                "Stop the agent"
            },
            primary(p, !stopping),
            cx,
            move |this, _, cx| {
                if !stopping {
                    this.interrupt(&turn_id, cx);
                    cx.emit(Event::Stopped);
                }
            },
        )
        .rounded_full()
        .size(px(36.))
        .justify_center()
        .bg(p.accent)
        .child(if stopping {
            mark("clock", 16., disabled_ink)
        } else {
            mark("stop", 20., p.accent_text)
        })
        .when(stopping, |el| {
            el.bg(p.accent.opacity(0.5))
                .cursor_default()
                .tab_stop(false)
        });
        #[cfg(feature = "driver")]
        let stop = stop.relative().child(acceptance::stop_target(key));
        stop.when(!stopping && self.has_message() && !read_only, |el| {
            let hint = if let Some(reason) = blocked {
                reason.to_string()
            } else {
                let verb = |action: edits::Action| match action {
                    edits::Action { checking: true, .. } => "check delivery",
                    edits::Action {
                        mode: Mode::Send, ..
                    } => "send",
                    edits::Action {
                        mode: Mode::Steer, ..
                    } => "steer",
                    edits::Action {
                        mode: Mode::Queue, ..
                    } => "queue",
                };
                let mut hint = format!("Enter to {}", verb(keys.primary));
                if let Some(alternate) = keys.alternate {
                    hint.push_str(&format!(" · {} to {}", shortcut("Enter"), verb(alternate)));
                }
                hint
            };
            el.tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(hint.clone()).build(window, cx)
            })
        })
    }

    fn send_button(
        &self,
        keys: &edits::Shortcuts,
        read_only: bool,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let key = self.key;
        let primary_check = keys.primary.checking;
        let blocked = self.send_block(cx);
        let ready = self.services.submissions.read(cx).online
            && !read_only
            && !self.closing(cx)
            && blocked.is_none()
            && self.has_message()
            && self.sending.is_none()
            && !self.intake.waiting()
            && (!self.intake.busy() || self.intake.preparing())
            && self.opening.is_none();
        let label = if self.checking_delivery {
            "Checking…"
        } else if self.sending.is_some() {
            "Sending…"
        } else if primary_check {
            "Check earlier delivery"
        } else {
            match keys.primary.mode {
                Mode::Send => "Send",
                Mode::Steer => "Steer",
                Mode::Queue => "Queue",
            }
        };
        let glyph = if self.sending.is_some() || primary_check {
            "clock"
        } else {
            "arrow-up"
        };
        round_button(
            format!("send-{key}"),
            label,
            glyph,
            ready,
            p,
            cx,
            move |_, _, cx| {
                if ready {
                    cx.emit(Event::Submit);
                }
            },
        )
    }

    /// What keeps this draft from being sent, and the last delivery's state.
    fn delivery_status(&self, keys: &edits::Shortcuts, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        let primary_check = keys.primary.checking;
        let mut outer = column().w_full().gap(px(6.));
        if self.active_turn().is_some()
            && let Some(hint) = self.offline_stop_hint(p, cx)
        {
            outer = outer.child(hint.px(px(8.)));
        }
        if let Some(status) = self.send_block(cx) {
            outer = outer.child(caption(status, p).px(px(8.)));
        }
        if !self.editor.loaded() {
            outer = outer.child(self.draft_recovery(p, cx));
        }
        if let Some(fault) = &self.fault {
            outer = outer.child(
                row()
                    .gap(px(6.))
                    .px(px(8.))
                    .child(caption(fault.clone(), p).text_color(p.danger).flex_1())
                    .child(icon(
                        format!("dismiss-error-{key}"),
                        "Dismiss",
                        "x",
                        p,
                        cx,
                        move |this, _, cx| {
                            this.fault = None;
                            this.changed(cx);
                        },
                    )),
            );
        }
        if self.checking_delivery {
            outer = outer.child(caption("Checking delivery…", p).px(px(8.)));
        } else if self.uncertain && self.sending.is_none() {
            let warning = if primary_check && keys.alternate.is_some_and(|a| a.checking) {
                format!(
                    "Enter and {} check earlier deliveries without resending.",
                    shortcut("Enter")
                )
            } else if primary_check {
                "Enter checks the earlier delivery without resending. New text stays in the draft."
                    .to_owned()
            } else if keys.alternate.is_some_and(|a| a.checking) {
                format!(
                    "{} checks the earlier delivery without resending. New text stays in the draft.",
                    shortcut("Enter")
                )
            } else if self.receipts.has_files() {
                "The earlier attachment delivery is unconfirmed. Checking won’t resend it."
                    .to_owned()
            } else {
                "Check the earlier delivery without sending this draft.".to_owned()
            };
            outer = outer.child(
                row()
                    .flex_wrap()
                    .gap(px(6.))
                    .px(px(8.))
                    .child(caption(warning, p).text_color(p.warning))
                    .child(button(
                        format!("check-attachment-delivery-{key}"),
                        if self.editor.has_earlier_checks() {
                            "Check earlier deliveries"
                        } else {
                            "Check delivery"
                        },
                        p,
                        cx,
                        |this, w, cx| this.check_delivery(w, cx),
                    )),
            );
        }
        if self.intake.waiting() {
            outer = outer.child(
                row()
                    .gap(px(8.))
                    .px(px(8.))
                    .child(caption("Sending after attachments are ready…", p))
                    .child(button(
                        "cancel-attachment-send",
                        "Cancel send",
                        p,
                        cx,
                        move |s, _, cx| s.cancel_file_send(cx),
                    )),
            );
        } else if self.intake.preparing() {
            outer = outer.child(caption("Preparing attachments…", p).px(px(8.)));
        } else if self.recalling() {
            outer = outer.child(caption("Restoring message…", p).px(px(8.)));
        } else if self.retry_preparing() {
            outer = outer.child(caption("Preparing message…", p).px(px(8.)));
        }
        outer
    }

    pub(super) fn welcome_content(&self, width: f32, window: &Window, cx: &ViewCx) -> Div {
        let key = self.key;
        let p = Palette::current(cx);
        let selection = self.selection_controls(cx);
        let draft = self.services.model.read(cx).snapshot.draft.as_ref();
        let place = draft
            .and_then(|d| d.project_id.as_ref())
            .and_then(|id| {
                self.services
                    .model
                    .read(cx)
                    .snapshot
                    .projects
                    .iter()
                    .find(|proj| &proj.id == id)
            })
            .map(|pr| pr.name.clone())
            .or_else(|| {
                draft
                    .filter(|d| !d.workspace.is_empty())
                    .map(|d| folder(&d.workspace))
            })
            .or_else(|| choices::workspace::managed().then(|| "without a project".to_owned()));
        let waiting: Vec<_> = self
            .services
            .model
            .read(cx)
            .snapshot
            .sessions
            .iter()
            .filter(|s| s.pending_requests > 0)
            .collect();
        let greeting = if let Some(next) = waiting.first() {
            let label = if waiting.len() == 1 {
                "1 session needs you".into()
            } else {
                format!("{} sessions need you", waiting.len())
            };
            let session_id = next.id.clone();
            button("waiting", label, p, cx, move |_, _, cx| {
                cx.emit(Event::Open(session_id.clone()))
            })
            .into_any_element()
        } else {
            div()
                .text_size(px(p.ui_size))
                .line_height(px(20.))
                .text_color(p.chat_faint())
                .child("Welcome back")
                .into_any_element()
        };
        let title_font = p.ui_size + if width < 570. { 4. } else { 6. };
        let mut title = row()
            .justify_center()
            .flex_wrap()
            .text_size(px(title_font))
            .line_height(px(28.))
            .font_weight(FontWeight::MEDIUM)
            .child(if place.is_none() {
                "What should we work on?"
            } else if draft.is_none_or(|d| d.workspace.is_empty()) {
                "What should we work on "
            } else {
                "What should we work on in "
            });
        let selected = place.is_some();
        if let Some(place) = place {
            title = title.child(
                menu_action(
                    format!("headline-place-{key}"),
                    "Choose workspace",
                    p,
                    cx,
                    move |_, _, cx| cx.emit(Event::Toggle(Popover::Workspace(key))),
                )
                .max_w(px(width * 0.64))
                .rounded(px(4.))
                .child(
                    div()
                        .truncate()
                        .border_b_1()
                        .border_color(p.chat_faint())
                        .child(place),
                ),
            );
            if let Some(checkout) = draft.and_then(|d| d.checkout.as_ref()) {
                let (lead, words) = match draft.and_then(|d| d.workspace_choice.as_ref()) {
                    Some(WorkspaceChoice::NewWorktree { base }) => {
                        (" using ", format!("a new worktree from {base}"))
                    }
                    Some(WorkspaceChoice::ExistingWorktree { path }) => (" using ", folder(path)),
                    _ => (
                        " on ",
                        self.pending_branch
                            .as_ref()
                            .map_or(&checkout.label, |v| &v.branch)
                            .clone(),
                    ),
                };
                let branch = menu_action("select-branch", "Workspace", p, cx, move |_, _, cx| {
                    cx.emit(Event::Branch)
                });
                #[cfg(feature = "driver")]
                let branch = branch.child(acceptance::control_target(
                    key,
                    acceptance::Control::Workspace,
                ));
                title = title
                    .child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.chat_faint())
                            .child(lead),
                    )
                    .child(
                        branch
                            .max_w(px(288.))
                            .rounded(px(4.))
                            .text_color(p.chat_faint())
                            .font_weight(FontWeight::NORMAL)
                            .child(
                                div()
                                    .truncate()
                                    .border_b_1()
                                    .border_color(p.chat_faint())
                                    .child(words),
                            ),
                    );
            }
            title = title.child("?");
        }
        let mut input = column().w_full().gap(px(8.));
        if !selected {
            input = input.child(
                row().justify_center().child(
                    menu_action(
                        format!("choose-workspace-{key}"),
                        "Choose folder",
                        p,
                        cx,
                        move |_, _, cx| cx.emit(Event::Toggle(Popover::Workspace(key))),
                    )
                    .px(px(9.))
                    .child("Choose folder")
                    .child(mark("chevron-down", 13., p.muted)),
                ),
            );
        }
        let narrow = width < 470.;
        if self.state(cx).active == key && self.suggestions.read(cx).is_open() {
            input = input.child(self.suggestions.clone());
        }
        if let Some(bar) = selection {
            input = input.child(bar);
        }
        input = input.child(self.composer(narrow, None, cx)).child(
            row()
                .justify_center()
                .children(self.import_trigger(cx))
                .child(
                    menu_action(
                        format!("environment-{key}"),
                        "Environment, This computer",
                        p,
                        cx,
                        |_, _, cx| cx.emit(Event::Environments),
                    )
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(4.))
                    .text_size(px(p.ui_size - 2.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(self.state(cx).popover == Some(Popover::Environment), |el| {
                        el.bg(p.hover)
                    })
                    .child(mark("desktop", 14., p.foreground))
                    .child("This computer"),
                ),
        );
        input = input.children(self.launch_notices(cx));
        let compact = window.viewport_size().height < px(640.);
        column().size_full().items_center().justify_center().child(
            column()
                .w_full()
                .px(px(18.))
                .max_w(px(932.))
                .gap(px(if compact { 18. } else { 32. }))
                .when(!compact, |el| el.pt(px(144.)))
                .child(
                    column()
                        .items_center()
                        .gap(px(4.))
                        .child(greeting)
                        .child(title),
                )
                .child(input),
        )
    }

    fn import_trigger(&self, cx: &ViewCx) -> Option<Stateful<Div>> {
        let shown = self.controls.import.clone()?;
        let p = Palette::current(cx);
        Some(
            button(
                format!("import-session-{}", self.key),
                "Import session",
                p,
                cx,
                move |_, _, cx| cx.emit(Event::Import(shown.clone())),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .h(px(24.))
            .text_size(px(p.ui_size - 2.))
            .font_weight(FontWeight::MEDIUM),
        )
    }
}

fn primary(p: Palette, enabled: bool) -> Palette {
    Palette {
        hover: p.accent.opacity(if enabled { 0.9 } else { 0.5 }),
        ..p
    }
}

fn disabled_ink(p: Palette, cx: &App) -> Hsla {
    composer_surface(cx).blend(p.accent_text.opacity(0.5))
}
