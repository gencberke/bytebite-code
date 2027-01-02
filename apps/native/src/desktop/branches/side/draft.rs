//! Before a first Send there is no engine Session. Retain this editor in the
//! window, and reserve the exact outgoing message only on explicit submission.
use super::*;
use edits::ReviewComment;

pub(super) struct Editor {
    pub input: Entity<TextareaState>,
    pub draft: Draft,
    // A reloaded launch contains only wire text, never inferred quote chips.
    pub submitted: Option<(String, Draft)>,
    pub accepted: Option<String>,
    pub changed: bool,
    pub waiting_for_commit: Option<Subscription>,
    _listen: Subscription,
}

impl Desktop {
    pub(in crate::desktop::branches) fn new_side_editor(
        &mut self,
        parent: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let text = match self
            .branches
            .client()
            .and_then(|client| client.initial_question(parent))
        {
            Ok(value) => value,
            Err(error) => {
                self.notices.show(error, cx);
                cx.notify();
                return false;
            }
        };
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder("Ask a side question")
                .default_value(text.clone())
        });
        let owner = parent.to_owned();
        let listen = cx.subscribe_in(&input, w, move |this, input, event: &InputEvent, w, cx| {
            let key = this.state(cx).active;
            if !this
                .branches
                .cards
                .drafts
                .get(&owner)
                .is_some_and(|e| &e.input == input)
            {
                return;
            }
            match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    let editor = this.branches.cards.drafts.get_mut(&owner).unwrap();
                    if editor.draft.text != text {
                        editor.draft.text = text;
                        editor.changed = true;
                        this.retire_undo(&owner, cx);
                        App::notify(cx, this.frame.entity_id());
                    }
                }
                InputEvent::PressEnter { shift: false, .. }
                    if this.summary(key, cx).is_some_and(|s| s.id == owner)
                        && input.focus_handle(cx).is_focused(w) =>
                {
                    this.start_side(key, w, cx)
                }
                InputEvent::Focus => {
                    this.suggestions.update(cx, |l, cx| l.hide(cx));
                    cx.notify();
                }
                InputEvent::Blur => cx.notify(),
                _ => {}
            }
        });
        self.branches.cards.drafts.insert(
            parent.into(),
            Editor {
                input,
                draft: Draft {
                    text,
                    ..Default::default()
                },
                submitted: None,
                accepted: None,
                changed: false,
                waiting_for_commit: None,
                _listen: listen,
            },
        );
        true
    }

    fn retire_undo(&mut self, parent: &str, cx: &App) {
        self.branches.cards.undo.remove(parent);
        if let Some(chat) = self.side_row(parent, true, cx).map(|s| s.id.clone()) {
            self.branches.cards.retired.insert(chat);
        }
    }

    pub(in crate::desktop) fn start_side_quote(
        &mut self,
        key: TabId,
        text: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let Some(expected) = self.quote_side_target(key, cx) else {
            return false;
        };
        self.open_side(key, w, cx);
        if !self.side_shown(key, cx) || self.state(cx).active != key || self.state(cx).covered() {
            return false;
        }
        let Some(parent) = self.summary(key, cx).map(|s| s.id.clone()) else {
            return false;
        };
        let result = if let Some(chat) = expected {
            let Some(target) = self
                .side_key(&parent, cx)
                .filter(|id| self.summary(*id, cx).is_some_and(|row| row.id == chat))
            else {
                return false;
            };
            self.tabs[&target].update(cx, |tab, cx| tab.save_quote(text, "", cx))
        } else {
            let Some(editor) = self.branches.cards.drafts.get_mut(&parent) else {
                return false;
            };
            if editor.input.read(cx).is_composing() {
                return false;
            }
            conversation::quote::add(&mut editor.draft, text, "")
                .map(|_| ())
                .map_err(str::to_owned)
        };
        if let Err(e) = result {
            self.notices.show(e, cx);
            cx.notify();
            return false;
        }
        self.retire_undo(&parent, cx);
        cx.notify();
        true
    }

    pub(super) fn start_side(&mut self, key: TabId, _w: &mut Window, cx: &mut Cx) {
        if self.state(cx).active != key
            || !self.side_shown(key, cx)
            || self.state(cx).popover.is_some()
            || self.pages.read(cx).is_expanded()
            || self.quote_side_target(key, cx) != Some(None)
        {
            return;
        }
        let Some(session_id) = self.summary(key, cx).map(|s| s.id.clone()) else {
            return;
        };
        let Some(editor) = self.branches.cards.drafts.get(&session_id) else {
            return;
        };
        if editor.accepted.is_some()
            || editor.input.read(cx).is_composing()
            || editor.input.read(cx).value().as_ref() != editor.draft.text
        {
            return;
        }
        let text = editor.draft.outgoing_text();
        if text.trim().is_empty() {
            return;
        }
        self.launch(key, &session_id, Intent::SideChat { text }, cx);
        if let Some(token) = self
            .branches
            .pending(&session_id, false)
            .map(|op| op.token().to_owned())
            && let Some(editor) = self.branches.cards.drafts.get_mut(&session_id)
        {
            editor.submitted = Some((token, editor.draft.clone()));
            editor.changed = false;
        }
    }

    pub(super) fn close_initial_side(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if !self.side_shown(key, cx) || self.state(cx).active != key || self.state(cx).covered() {
            return;
        }
        let Some(parent) = self.summary(key, cx).map(|s| s.id.clone()) else {
            return;
        };
        if self.side_row(&parent, false, cx).is_some()
            || self.branches.pending(&parent, false).is_some()
        {
            return;
        }
        if self
            .branches
            .client()
            .and_then(|client| client.discard_initial_question(&parent))
            .is_err()
        {
            self.notices.show(STORAGE.into(), cx);
            cx.notify();
            return;
        }
        if let Some(editor) = self.branches.cards.drafts.remove(&parent)
            && editor.draft != Draft::default()
        {
            let timeout = Duration::from_secs(10);
            let until = Instant::now() + timeout;
            self.branches
                .cards
                .undo
                .insert(parent.clone(), (until, editor));
            let parent = parent.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(timeout).await;
                let _ = this.update(cx, |s, cx| {
                    if s.branches
                        .cards
                        .undo
                        .get(&parent)
                        .is_some_and(|(at, _)| *at == until)
                    {
                        s.branches.cards.undo.remove(&parent);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.side_closed(&parent, w, cx);
    }

    pub(in crate::desktop::branches) fn can_undo_side(
        &self,
        parent: &str,
        chat: &str,
        cx: &App,
    ) -> bool {
        !self.branches.cards.retired.contains(chat)
            && self.branches.pending(parent, false).is_none()
            && self.side_row(parent, false, cx).is_none()
            && self
                .branches
                .cards
                .drafts
                .get(parent)
                .is_none_or(|e| e.draft == Draft::default())
            && self.side_row(parent, true, cx).is_some_and(|s| {
                s.id == chat
                    && s.side_chat_expires_at_ms.is_some_and(|deadline| {
                        deadline > chrono::Utc::now().timestamp_millis() as f64
                    })
            })
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn side_undo_available(&self, cx: &App) -> bool {
        let Some(parent) = self.summary(self.state(cx).active, cx).map(|s| &s.id) else {
            return false;
        };
        !self.branches.closing.contains_key(parent)
            && (self
                .branches
                .cards
                .undo
                .get(parent)
                .is_some_and(|(until, _)| *until > Instant::now())
                || self
                    .side_row(parent, true, cx)
                    .is_some_and(|s| self.can_undo_side(parent, &s.id, cx)))
    }

    pub(in crate::desktop::branches) fn undo_side_draft(
        &self,
        key: TabId,
        p: Palette,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        let parent = self.summary(key, cx)?.id.clone();
        let until = self.branches.cards.undo.get(&parent)?.0;
        if until <= Instant::now() {
            return None;
        }
        Some(button(
            format!("undo-draft-{key}"),
            "Undo (10s)",
            p,
            cx,
            move |s, w, cx| {
                if s.state(cx).active != key
                    || s.state(cx).covered()
                    || s.summary(key, cx).is_none_or(|row| row.id != parent)
                    || s.side_row(&parent, false, cx).is_some()
                    || s.branches.pending(&parent, false).is_some()
                    || s.branches
                        .cards
                        .drafts
                        .get(&parent)
                        .is_some_and(|e| e.draft != Draft::default())
                    || s.branches
                        .cards
                        .undo
                        .get(&parent)
                        .is_none_or(|(at, _)| *at != until || *at <= Instant::now())
                {
                    return;
                }
                let (_, editor) = s.branches.cards.undo.remove(&parent).unwrap();
                s.branches.cards.drafts.insert(parent.clone(), editor);
                s.open_side(key, w, cx);
            },
        ))
    }

    pub(super) fn side_quotes(
        &self,
        key: TabId,
        input: &Entity<TextareaState>,
        draft: &Draft,
        fixed: bool,
        p: Palette,
        cx: &Cx,
    ) -> Vec<Div> {
        let owner = input.entity_id();
        draft
            .comments
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let face = conversation::quote::comment_face(entry, p);
                if fixed || !matches!(entry, ReviewComment::Reply { .. }) {
                    return composer::pill(p).child(face);
                }
                let expected = entry.clone();
                let remove = composer::pill_cross(
                    format!("side-quote-{key}-{index}"),
                    format!("Remove quote {}", index + 1),
                    "Remove quote",
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.change_side_note(owner, index, &expected, None, cx) {
                            if let Some(foot) = this
                                .tab(key, cx)
                                .filter(|tab| tab.is_side(cx))
                                .map(|tab| tab.foot.entity_id())
                            {
                                App::notify(cx, foot);
                            } else {
                                App::notify(cx, this.frame.entity_id());
                            }
                        }
                    },
                );
                composer::pill(p)
                    .pr(px(4.))
                    .child(self.side_quote_face(owner, index, entry, face, p, cx))
                    .child(remove)
            })
            .collect()
    }

    fn side_quote_face(
        &self,
        owner: EntityId,
        index: usize,
        entry: &ReviewComment,
        face: Div,
        p: Palette,
        cx: &Cx,
    ) -> AnyElement {
        let desktop = cx.weak_entity();
        let entry = entry.clone();
        gpui_base::Popover::new(format!("side-note-{owner:?}-{index}"))
            .anchor(Anchor::BottomLeft)
            .offset(px(6.))
            .overlay_closable(false)
            .trigger_with(move |_, _, _| {
                face.id("edit-note")
                    .role(Role::Button)
                    .aria_label(format!("Edit quote {}", index + 1))
                    .tab_index(0)
                    .rounded(px(8.))
                    .cursor_default()
                    .hover(move |face| face.bg(p.hover))
                    .focus_visible(move |face| face.shadow(p.focus_halo()))
                    .into_any_element()
            })
            .content(move |_, w, cx| {
                let view = w.current_view();
                let state =
                    w.use_keyed_state(format!("quote-field-{owner:?}-{index}"), cx, |w, cx| {
                        let ReviewComment::Reply { comment, .. } = &entry else {
                            unreachable!()
                        };
                        let field = cx.new(|cx| {
                            TextareaState::new(w, cx)
                                .auto_grow(1, 7)
                                .submit_on_enter(true)
                                .placeholder("Ask about this…")
                                .default_value(comment.clone())
                        });
                        let focus = field.clone();
                        w.defer(cx, move |w, cx| {
                            focus.update(cx, |input, cx| {
                                let end = input.value().len();
                                input.set_selected_range(end..end, cx);
                                input.focus(w, cx);
                            })
                        });
                        (field, entry)
                    });
                let (field, expected) = state.read(cx);
                let ReviewComment::Reply { quote, .. } = expected else {
                    unreachable!()
                };
                let text = quote.clone();
                let input = composer::field_text(field, p, cx).aria_label("Quote comment");
                let save =
                    move |popover: &mut gpui_base::PopoverState,
                          w: &mut Window,
                          cx: &mut Context<gpui_base::PopoverState>| {
                        let (field, expected) = state.read(cx);
                        if field.read(cx).is_composing() {
                            return;
                        }
                        let value = field.read(cx).value().to_string();
                        let expected = expected.clone();
                        if desktop
                            .update(cx, |this, cx| {
                                this.change_side_note(owner, index, &expected, Some(&value), cx)
                            })
                            .unwrap_or(false)
                        {
                            popover.dismiss(w, cx);
                            App::notify(cx, view);
                        }
                    };
                let enter = save.clone();
                let editor = div()
                    .flex_1()
                    .min_w_0()
                    .capture_action(cx.listener(
                        move |popover, action: &gpui_component::input::Enter, w, cx| {
                            if !action.shift {
                                cx.stop_propagation();
                                enter(popover, w, cx);
                            }
                        },
                    ))
                    .child(input);
                let cancel = icon(
                    "cancel-side-note",
                    "Cancel",
                    "x",
                    p,
                    cx,
                    move |popover, w, cx| {
                        popover.dismiss(w, cx);
                        App::notify(cx, view);
                    },
                );
                let quote = caption(text, p)
                    .id("side-note-quote")
                    .flex_1()
                    .min_w_0()
                    .max_h(px(112.))
                    .overflow_y_scroll();
                let save = composer::round_button(
                    "save-side-note".into(),
                    "Save changes",
                    "check",
                    true,
                    p,
                    cx,
                    save,
                );
                column()
                    .w(px(320.))
                    .gap(px(4.))
                    .p(px(8.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.popover)
                    .shadow(p.floating_shadow())
                    .child(row().items_start().gap(px(8.)).child(quote).child(cancel))
                    .child(
                        row()
                            .items_end()
                            .gap(px(4.))
                            .child(editor)
                            .child(save.size(px(28.))),
                    )
            })
            .into_any_element()
    }

    fn change_side_note(
        &mut self,
        owner: EntityId,
        index: usize,
        expected: &ReviewComment,
        value: Option<&str>,
        cx: &mut Cx,
    ) -> bool {
        let key = self.state(cx).active;
        let Some(parent) = self.summary(key, cx).map(|row| row.id.clone()) else {
            return false;
        };
        if !self.side_shown(key, cx) || self.branches.pending(&parent, false).is_some() {
            return false;
        }
        let value = match value.map(conversation::quote::checked_comment).transpose() {
            Ok(value) => value,
            Err(error) => {
                self.notices.show(error.into(), cx);
                return false;
            }
        };
        let apply = |draft: &mut Draft| {
            if draft.comments.get(index) != Some(expected) {
                return false;
            }
            let Some(value) = value else {
                draft.comments.remove(index);
                return true;
            };
            let ReviewComment::Reply { comment, .. } = &mut draft.comments[index] else {
                return false;
            };
            value.clone_into(comment);
            true
        };
        if let Some(child) = self.side_of(key, cx) {
            if self
                .summary(child, cx)
                .is_none_or(|chat| self.closing_side(&chat.id))
            {
                return false;
            }
            self.tabs[&child].update(cx, |tab, _| {
                tab.input.entity_id() == owner
                    && !tab.uncertain
                    && tab.sending.is_none()
                    && apply(&mut tab.draft)
            })
        } else {
            self.branches
                .cards
                .drafts
                .get_mut(&parent)
                .is_some_and(|editor| editor.input.entity_id() == owner && apply(&mut editor.draft))
        }
    }

    pub(super) fn first_side_composer(
        &self,
        key: TabId,
        parent: &str,
        p: Palette,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let Some(editor) = self.branches.cards.drafts.get(parent) else {
            return caption("Reopen Side chat to continue.", p);
        };
        let input = editor.input.clone();
        let hint = if editor.draft.comments.is_empty() {
            "Ask a side question"
        } else {
            "Ask about this quote"
        };
        if input.read(cx).presentation().placeholder().as_str() != hint {
            input.update(cx, |input, cx| input.set_placeholder(hint, w, cx));
        }
        let in_use = input.focus_handle(cx).is_focused(w);
        let fixed = self.branches.pending(parent, false).is_some();
        let quotes = self.side_quotes(key, &input, &editor.draft, fixed, p, cx);
        let reason = self
            .submissions
            .read(cx)
            .configuration
            .blocked(Some(parent))
            .or_else(|| {
                let online = self.submissions.read(cx).online;
                (!online).then_some("Connecting to the engine…")
            });
        let drafted = !editor.draft.outgoing_text().trim().is_empty();
        let ready = self.branches.pending(parent, false).is_none()
            && editor.accepted.is_none()
            && reason.is_none()
            && drafted;
        let slot = if ready {
            composer::Slot::Ready("arrow-up")
        } else if drafted {
            composer::Slot::Held("arrow-up")
        } else {
            composer::Slot::Empty
        };
        let send = composer::slot_button(
            format!("first-send-{key}"),
            "Send",
            slot,
            p,
            cx,
            move |s: &mut Self, w, cx| {
                if ready {
                    s.start_side(key, w, cx)
                }
            },
        )
        .when_some(reason, |send, reason| {
            send.tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(reason).build(w, cx)
            })
        });
        let field = composer::field_text(&input, p, cx);
        let card = self.side_frame(key, quote_row(quotes), field, in_use, send, cx);
        column()
            .w_full()
            .gap(px(6.))
            .children(reason.map(|reason| caption(reason, p).px(px(8.))))
            .child(card)
    }
}
