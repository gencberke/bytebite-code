//! Before a first Send there is no engine Session. Retain this editor in the
//! window, and reserve the exact outgoing message only on explicit submission.
use super::*;
use edits::ReviewComment;

pub(super) struct Editor {
    pub input: Entity<TextareaState>,
    pub draft: Draft,
    // A reloaded launch contains only wire text, never inferred quote chips.
    pub submitted: Option<String>,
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
                || this.branches.pending(&owner, false).is_some()
            {
                return;
            }
            match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    let editor = this.branches.cards.drafts.get_mut(&owner).unwrap();
                    if editor.draft.text != text {
                        editor.draft.text = text;
                        this.retire_undo(&owner, cx);
                        cx.notify();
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

    pub(super) fn start_side(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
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
        if editor.input.read(cx).is_composing()
            || editor.input.read(cx).value().as_ref() != editor.draft.text
        {
            return;
        }
        let text = editor.draft.outgoing_text();
        if text.trim().is_empty() {
            return;
        }
        // The first editor leaves the tree during admission. Hold focus in
        // the card so the new editor can inherit it only if the user stays.
        let transfer_focus = editor.input.focus_handle(cx).is_focused(w);
        self.launch(key, &session_id, Intent::SideChat { text }, cx);
        if let Some(token) = self
            .branches
            .pending(&session_id, false)
            .map(|op| op.token().to_owned())
            && let Some(editor) = self.branches.cards.drafts.get_mut(&session_id)
        {
            editor.submitted = Some(token);
        }
        if transfer_focus
            && self.branches.pending(&session_id, false).is_some()
            && let Some(focus) = self.branches.cards.focus.get(&session_id)
        {
            focus.focus(w, cx);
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
        let mut quotes = vec![];
        for (index, comment) in editor.draft.comments.iter().enumerate() {
            if !matches!(comment, ReviewComment::Reply { .. }) {
                continue;
            }
            let owner = parent.to_owned();
            let expected = comment.clone();
            quotes.push(
                composer::pill(p)
                    .pr(px(4.))
                    .child(conversation::quote::comment_face(comment, p))
                    .child(composer::pill_cross(
                        format!("remove-side-quote-{key}-{index}"),
                        format!("Remove quote {}", index + 1),
                        "Remove quote",
                        p,
                        cx,
                        move |s: &mut Self, _, cx| {
                            if s.state(cx).active == key
                                && s.side_shown(key, cx)
                                && s.summary(key, cx).is_some_and(|row| row.id == owner)
                                && s.branches.pending(&owner, false).is_none()
                                && let Some(e) = s.branches.cards.drafts.get_mut(&owner)
                                && e.draft.comments.get(index) == Some(&expected)
                            {
                                e.draft.comments.remove(index);
                                cx.notify();
                            }
                        },
                    )),
            );
        }
        let reason = self
            .submissions
            .read(cx)
            .configuration
            .blocked(Some(parent))
            .or_else(|| {
                let online = self.submissions.read(cx).online;
                (!online).then_some("Connecting to the engine…")
            });
        let ready = reason.is_none() && !editor.draft.outgoing_text().trim().is_empty();
        let send = composer::round_button(
            format!("first-send-{key}"),
            "Send",
            "arrow-up",
            ready,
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
