//! Editable input, selections and explicitly granted attachment handles.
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

impl Desktop {
    pub(super) fn suggestion_key(
        &self,
        target: TabId,
        key: &str,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        if target == self.state(cx).active
            && self.suggestions.read(cx).is_open()
            && !self.state(cx).covered()
            && self.tab(target, cx).is_some_and(|t| {
                t.input.focus_handle(cx).is_focused(window) && !t.input.read(cx).is_composing()
            })
            && self.suggestions.update(cx, |v, cx| v.key(key, window, cx))
        {
            cx.stop_propagation();
            return true;
        }
        false
    }

    pub(super) fn draft_recovery(&self, key: TabId, p: Palette, cx: &Cx) -> Div {
        row()
            .gap(px(8.))
            .px(px(8.))
            .child(caption("Could not open the saved draft. Editing is paused.", p).flex_1())
            .child(button(
                format!("reopen-draft-{key}"),
                "Retry",
                p,
                cx,
                move |this, w, cx| this.tabs[&key].update(cx, |tab, cx| tab.reopen_draft(w, cx)),
            ))
    }

    pub(super) fn offline_stop_hint(
        &self,
        tab: &Conversation,
        p: Palette,
        cx: &App,
    ) -> Option<Div> {
        (!self.submissions.read(cx).online
            && tab
                .history
                .as_ref()
                .is_some_and(|h| h.latest_outside_page()))
        .then(|| {
            caption(
                "Stop applies to a newer turn. Jump to latest to view it.",
                p,
            )
        })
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
impl Desktop {
    pub(super) fn composer(&self, key: TabId, narrow: bool, cx: &Cx) -> Div {
        let p = Palette::current(cx);
        #[cfg(feature = "driver")]
        self.composer_renders.set(self.composer_renders.get() + 1);
        if let Some(side) = self.side_composer(key, p, cx) {
            return side;
        }
        let tab = self.tabs[&key].read(cx);
        let mut body = composer_frame(cx).children(self.conversation_editor_notice(key, cx));
        if !tab.draft.comments.is_empty()
            || !tab.draft.attachment_ids.is_empty()
            || !tab.draft.skills.is_empty()
        {
            let mut tray = row()
                .id(format!("draft-tray-{key}-{}", tab.generation))
                .w_full()
                .max_h(px(184.))
                .overflow_y_scroll()
                .flex_wrap()
                .gap(px(8.))
                .py(px(6.))
                .px(px(4.));
            for (index, file) in tab.draft.attachment_ids.iter().enumerate() {
                let label = tab
                    .draft_files
                    .get(file)
                    .map(|entry| entry.name.clone())
                    .unwrap_or_else(|| format!("Attachment {}", index + 1));
                let file = file.clone();
                let remove = format!("Remove {label}");
                let tile = self.draft_tile(key, &file, label.clone(), index + 1, p, cx);
                tray = tray.child(
                    div()
                        .relative()
                        .flex_none()
                        .child(
                            tile.id(format!("draft-file-{key}-{file}"))
                                .aria_label(label.clone())
                                .tooltip(move |w, cx| {
                                    gpui_component::tooltip::Tooltip::new(label.clone())
                                        .build(w, cx)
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
                                        move |this, w, cx| {
                                            this.tabs[&key]
                                                .update(cx, |tab, cx| tab.detach_file(&file, w, cx))
                                        },
                                    )
                                    .size(px(20.))
                                    .rounded_full(),
                                ),
                        ),
                );
            }
            if !tab.draft.comments.is_empty() {
                tray = tray.children(self.review_controls(key, cx));
            }
            for (index, skill) in tab.draft.skills.iter().enumerate() {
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
                                if let Some(tab) = this.tab(key, cx)
                                    && index < tab.draft.skills.len()
                                {
                                    this.tabs[&key].as_mut(cx).draft.skills.remove(index);
                                    this.tabs[&key].update(cx, |tab, cx| tab.persist(cx));
                                    cx.notify();
                                }
                            },
                        )),
                );
            }
            body = body.child(tray);
        }
        let read_only = self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx));
        let desktop = cx.weak_entity();
        let reading = p.chat_size + 1.;
        let line = reading * 1.4;
        // The small editor supplies 8px horizontal and 2px vertical padding.
        // Center the first line on the 36px track and reserve a second line.
        let inset = ((36. - line) / 2. - 2.).max(0.);
        body = body.child(
            div()
                .w_full()
                .pt(px(4. + inset))
                .pb(px(inset))
                .min_h(px(40. + line))
                .map(|body| {
                    #[cfg(feature = "driver")]
                    let body = body
                        .relative()
                        .child(acceptance::control_target(
                            key,
                            acceptance::Control::Archive(acceptance::ArchiveControl::Composer),
                        ))
                        .children(acceptance::render::editor(key, self, cx));
                    body
                })
                .text_size(px(reading))
                // Bound input actions run before the raw keyboard listener.
                .capture_action(cx.listener(move |this, _: &MoveUp, w, cx| {
                    if this.suggestions.read(cx).is_open() {
                        this.suggestion_key(key, "up", w, cx);
                    } else if this.tabs[&key]
                        .update(cx, |tab, cx| tab.recall(conversation::Recall::Up, w, cx))
                    {
                        cx.stop_propagation();
                    }
                }))
                .capture_action(cx.listener(move |this, _: &MoveDown, w, cx| {
                    this.suggestion_key(key, "down", w, cx);
                }))
                .capture_action(cx.listener(move |this, _: &IndentInline, w, cx| {
                    this.suggestion_key(key, "tab", w, cx);
                }))
                .capture_action(cx.listener(move |this, action: &Enter, w, cx| {
                    if !action.shift && !action.secondary {
                        this.suggestion_key(key, "enter", w, cx);
                    }
                }))
                // The input already emitted PressEnter. Don't insert a second newline.
                .on_action(|_: &Enter, _, cx| cx.stop_propagation())
                .child(
                    Textarea::new(&tab.input)
                        .readonly(read_only)
                        .on_paste(move |item, w, cx| {
                            desktop
                                .update(cx, |this, cx| {
                                    this.tabs[&key]
                                        .update(cx, |tab, cx| tab.paste_attachments(item, w, cx))
                                })
                                .unwrap_or(true)
                        })
                        .small()
                        .aria_label("Message")
                        .appearance(false)
                        .bordered(false)
                        .text_size(px(reading))
                        .font_family(cx.global::<Appearance>().conversation.clone())
                        .line_height(px(line))
                        .when(p.dark && tab.draft.text.is_empty(), |input| {
                            input.opacity(0.83)
                        }),
                ),
        );
        let selected = self.tab(key, cx).and_then(|t| t.selection(cx));
        let provider = self.check(key, cx);
        let model_name = self.tabs[&key].read(cx).model_name(narrow, cx);
        let permission = self
            .tab(key, cx)
            .and_then(|t| t.work_modes(cx))
            .and_then(|modes| {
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
        let mut tools = row()
            .gap(px(4.))
            .w_full()
            .h(px(36.))
            .font_family(Theme::global(cx).font_family.clone())
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            .child(
                action(
                    format!("attach-{key}"),
                    "Attach file",
                    p,
                    cx,
                    move |this, w, cx| {
                        this.tabs[&key].update(cx, |tab, cx| tab.pick_attachments(w, cx))
                    },
                )
                .size(px(36.))
                .rounded_full()
                .justify_center()
                .child(mark("plus", 18., p.foreground))
                .when(read_only, |v| {
                    v.tab_stop(false).cursor_default().opacity(0.5)
                }),
            )
            .when_some(permission, |tools, (permission, glyph, ink, note)| {
                let open = self.state(cx).popover == Some(Popover::Permissions(key));
                let hint = if narrow { permission.to_owned() } else { note };
                tools.child(
                    menu_action(
                        format!("permissions-{key}"),
                        format!("Permissions: {permission}"),
                        p,
                        cx,
                        move |this, w, cx| this.toggle(Popover::Permissions(key), w, cx),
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
                    move |this, w, cx| this.toggle(Popover::Model(key), w, cx),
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
            );
        let has_message = tab.intake.preparing()
            || !tab.draft.text.trim().is_empty()
            || !tab.draft.attachment_ids.is_empty()
            || !tab.draft.comments.is_empty()
            || !tab.draft.skills.is_empty();
        let keys = self.tabs[&key].read(cx).delivery_keys(cx);
        let primary_check = keys.primary.checking;
        let blocked = self
            .submissions
            .read(cx)
            .configuration
            .blocked(tab.session.as_deref());
        let primary = |enabled| Palette {
            hover: p.accent.opacity(if enabled { 0.9 } else { 0.5 }),
            ..p
        };
        let disabled_ink = composer_surface(cx).blend(p.accent_text.opacity(0.5));
        // Keep Stop mounted, but leave the Session draft and all its controls
        // out of the edit. The queue field owns Enter until the edit ends.
        let editing_queue = self.tab(key, cx).is_some_and(|t| t.editing_queue());
        if editing_queue {
            tools = row()
                .w_full()
                .gap(px(6.))
                .child(caption("Finish editing to add files or send your draft.", p).flex_1());
        }
        if let Some(turn) = tab.active_turn() {
            let stopping = tab.stopping_turn(cx).is_some();
            let turn_id = turn.id.clone();
            if self
                .escape
                .as_ref()
                .is_some_and(|armed| armed.matches(key, &turn_id))
            {
                tools = tools.child(caption("Esc again to stop", p));
            }
            let stop = action(
                format!("stop-{key}"),
                if stopping {
                    "Stopping…"
                } else {
                    "Stop the agent"
                },
                primary(!stopping),
                cx,
                move |this, w, cx| {
                    if !stopping {
                        this.interrupt(key, &turn_id, cx);
                        if this.state(cx).active == key
                            && !this.tab(key, cx).is_some_and(|t| t.editing_queue())
                        {
                            this.focus_editor(w, cx);
                        }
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
            let stop = stop.relative().child(super::acceptance::stop_target(key));
            let stop = stop.when(!stopping && has_message && !read_only, |el| {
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
            });
            tools = tools.child(stop);
        } else if !editing_queue {
            let ready = self.submissions.read(cx).online
                && !read_only
                && !self.closing()
                && blocked.is_none()
                && has_message
                && tab.sending.is_none()
                && !tab.intake.waiting()
                && (!tab.intake.busy() || tab.intake.preparing())
                && tab.opening.is_none();
            let label = if tab.checking_delivery {
                "Checking…"
            } else if tab.sending.is_some() {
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
            let ink = if ready { p.accent_text } else { disabled_ink };
            let send = action(
                format!("send-{key}"),
                label,
                primary(ready),
                cx,
                move |this, w, cx| {
                    if ready {
                        this.submit(key, false, w, cx);
                    }
                },
            )
            .size(px(36.))
            .rounded_full()
            .bg(p.accent)
            .justify_center()
            .child(if tab.sending.is_some() {
                mark("clock", 16., ink)
            } else {
                mark(if primary_check { "clock" } else { "arrow-up" }, 20., ink)
            })
            .when(!ready, |el| {
                el.bg(p.accent.opacity(0.5))
                    .cursor_default()
                    .tab_stop(false)
            });
            tools = tools.child(send);
        }
        let mut outer = column().w_full().gap(px(6.));
        if tab.active_turn().is_some()
            && let Some(hint) = self.offline_stop_hint(tab, p, cx)
        {
            outer = outer.child(hint.px(px(8.)));
        }
        if let Some(status) = blocked {
            outer = outer.child(caption(status, p).px(px(8.)));
        }
        if !tab.editor.loaded() {
            outer = outer.child(self.draft_recovery(key, p, cx));
        }
        if let Some(fault) = &tab.fault {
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
                            if let Some(mut t) = this.tabs.get(&key).map(|view| view.as_mut(cx)) {
                                t.fault = None;
                            }
                            cx.notify();
                        },
                    )),
            );
        }
        if tab.checking_delivery {
            outer = outer.child(caption("Checking delivery…", p).px(px(8.)));
        } else if tab.uncertain && tab.sending.is_none() {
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
            } else if tab.receipts.has_files() {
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
                        if tab.editor.has_earlier_checks() {
                            "Check earlier deliveries"
                        } else {
                            "Check delivery"
                        },
                        p,
                        cx,
                        move |this, window, cx| this.check_delivery(key, window, cx),
                    )),
            );
        }
        if tab.intake.waiting() {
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
                        move |s, _, cx| s.tabs[&key].update(cx, |tab, cx| tab.cancel_file_send(cx)),
                    )),
            );
        } else if tab.intake.preparing() {
            outer = outer.child(caption("Preparing attachments…", p).px(px(8.)));
        } else if tab.recalling() {
            outer = outer.child(caption("Restoring message…", p).px(px(8.)));
        } else if tab.retry_preparing() {
            outer = outer.child(caption("Preparing message…", p).px(px(8.)));
        }
        if editing_queue {
            return outer.child(tools);
        }
        if self.file_drag_over(key) {
            body = body.border_color(p.accent).child(
                caption("Drop files to attach", p)
                    .text_color(p.accent)
                    .px(px(8.)),
            );
        }
        self.reference_target(key, outer.child(body.child(tools)), cx)
    }

    pub(super) fn welcome(&self, key: TabId, width: f32, window: &Window, cx: &mut Cx) -> Div {
        column()
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .child(self.scene.clone())
            .child(self.welcome_content(key, width, window, cx))
    }

    pub(super) fn welcome_content(
        &self,
        key: TabId,
        width: f32,
        window: &Window,
        cx: &mut Cx,
    ) -> Div {
        let p = Palette::current(cx);
        let selection = self.selection_controls(key, cx);
        let draft = self.model.read(cx).snapshot.draft.as_ref();
        let place = draft
            .and_then(|d| d.project_id.as_ref())
            .and_then(|id| {
                self.model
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
            button("waiting", label, p, cx, move |this, w, cx| {
                this.open(Some(session_id.clone()), false, w, cx)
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
                    move |this, w, cx| this.toggle(Popover::Workspace(key), w, cx),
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
                        self.tabs[&key]
                            .read(cx)
                            .pending_branch
                            .as_ref()
                            .map_or(&checkout.label, |v| &v.branch)
                            .clone(),
                    ),
                };
                let branch =
                    menu_action("select-branch", "Workspace", p, cx, move |this, w, cx| {
                        this.branch(key, false, w, cx)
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
                        move |this, w, cx| this.toggle(Popover::Workspace(key), w, cx),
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
        input = input.child(self.composer(key, narrow, cx)).child(
            row()
                .justify_center()
                .children(self.import_trigger(key, cx))
                .child(
                    menu_action(
                        format!("environment-{key}"),
                        "Environment, This computer",
                        p,
                        cx,
                        |s, w, cx| s.environments(w, cx),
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
        if let Some(error) = draft.and_then(|d| d.error.as_ref()) {
            input = input.child(caption(error.clone(), p).px(px(14.)).text_color(p.warning));
        }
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
}
