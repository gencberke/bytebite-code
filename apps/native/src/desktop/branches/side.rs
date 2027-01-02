//! A side conversation uses the normal message, history and request paths,
//! but its editor never joins the main tab strip or selects an engine Session.
use super::*;
mod card;
mod draft;
mod sent;

#[derive(Default)]
pub(super) struct Cards {
    sent: HashMap<String, sent::Request>,
    edited: HashSet<String>,
    shown: HashSet<String>,
    // The same parent can host a fresh draft before an older close is acknowledged.
    bound: HashMap<String, String>,
    reopen: HashSet<String>,
    narrow: HashSet<TabId>,
    focus: HashMap<String, FocusHandle>,
    drafts: HashMap<String, draft::Editor>,
    undo: HashMap<String, (Instant, draft::Editor)>,
    retired: HashSet<String>,
}

/// What kept a message of the chat from being sent.
fn failure(
    key: TabId,
    error: impl Into<SharedString>,
    actions: Vec<Stateful<Div>>,
    p: Palette,
) -> Stateful<Div> {
    let said = notices::Said {
        body: Some(error.into().into_any_element()),
        actions,
        details: None,
    };
    let id = format!("side-failure-{key}");
    notices::toned(id, notices::Tone::Error, "Side chat", said, p)
}

impl Desktop {
    pub(in crate::desktop) fn composing_initial_side(&self, cx: &Cx) -> bool {
        self.branches
            .cards
            .drafts
            .values()
            .any(|editor| editor.input.read(cx).is_composing())
    }

    // Initial and follow-up editors are deliberately window-local.
    pub(in crate::desktop) fn unsaved_side_drafts(&self, cx: &App) -> HashMap<String, Draft> {
        let initial = self
            .branches
            .cards
            .drafts
            .iter()
            .filter(|(parent, editor)| {
                editor.changed || self.branches.pending(parent, false).is_none()
            })
            .map(|(parent, editor)| (format!("opening/{parent}"), &editor.draft));
        let followups = self
            .tabs
            .values()
            .map(|view| view.read(cx))
            .filter(|tab| {
                tab.archive.is_none()
                    && tab.is_side(cx)
                    && ((tab.sending.is_none() && !tab.uncertain)
                        || tab.session.as_ref().is_some_and(|id| {
                            self.branches.cards.edited.contains(id)
                                || self
                                    .branches
                                    .cards
                                    .sent
                                    .get(id)
                                    .is_some_and(|r| r.retry.is_some())
                        }))
            })
            .map(|tab| {
                (
                    format!("session/{}", tab.session.as_deref().unwrap()),
                    &tab.draft,
                )
            });
        initial
            .chain(followups)
            .filter(|(_, draft)| *draft != &Draft::default())
            .map(|(id, draft)| (id, draft.clone()))
            .collect()
    }

    pub(super) fn side_row<'a>(
        &self,
        parent: &str,
        closed: bool,
        cx: &'a App,
    ) -> Option<&'a SessionSummary> {
        relative(&self.model.read(cx).snapshot.sessions, parent, closed)
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_side_editor(&self, w: &Window, cx: &gpui::App) -> bool {
        let key = self.state(cx).active;
        if self.state(cx).covered() || self.state(cx).popover.is_some() || !self.side_focused(w, cx)
        {
            return false;
        }
        if let Some(side) = self.side_of(key, cx) {
            return self
                .tab(side, cx)
                .is_some_and(|tab| tab.input.focus_handle(cx).is_focused(w));
        }
        self.summary(key, cx)
            .and_then(|s| self.branches.cards.drafts.get(&s.id))
            .is_some_and(|editor| editor.input.focus_handle(cx).is_focused(w))
    }

    pub(in crate::desktop) fn side_tool_available(&self, key: TabId, cx: &App) -> bool {
        self.summary(key, cx).is_some_and(|row| {
            row.side_chat_parent_id.is_none()
                && row.archive.is_none()
                && (self.side_row(&row.id, false, cx).is_some() || self.can_side(key, cx))
        })
    }

    pub(super) fn can_side(&self, key: TabId, cx: &App) -> bool {
        self.summary(key, cx)
            .is_some_and(|s| ready(s) && !self.ambiguous_side(&s.id, cx))
            && self
                .check(key, cx)
                .is_some_and(|p| p.capabilities.interrupt && p.capabilities.continuation)
    }

    // None is unavailable, Some(None) is the first side question.
    pub(in crate::desktop) fn quote_side_target(
        &self,
        key: TabId,
        cx: &App,
    ) -> Option<Option<String>> {
        let parent = &self.summary(key, cx)?.id;
        if !self.can_side(key, cx)
            || self.restoring_side(parent)
            || self.branches.pending(parent, false).is_some()
        {
            return None;
        }
        match self.side_row(parent, false, cx) {
            Some(side) if side.archive.is_none() && !self.closing_side(&side.id) => {
                Some(Some(side.id.clone()))
            }
            Some(_) => None,
            None => Some(None),
        }
    }

    // Follow-ups go through the existing durable composer journal. Never let
    // its general queue/steer fallback redirect a side-chat submission.
    pub(in crate::desktop) fn block_side_send(&mut self, key: TabId, cx: &mut Cx) -> bool {
        let Some(chat) = self.summary(key, cx) else {
            return false;
        };
        let Some(parent) = &chat.side_chat_parent_id else {
            return false;
        };
        let tab = self.tabs[&key].read(cx);
        if let Some(block) = self
            .submissions
            .read(cx)
            .configuration
            .blocked(Some(parent))
        {
            self.notices.show(block.into(), cx);
            cx.notify();
            return true;
        }
        let allowed = !self
            .branches
            .cards
            .drafts
            .get(parent)
            .is_some_and(|editor| editor.accepted.as_ref() == Some(&chat.id))
            && !self.closing_side(&chat.id)
            && self.branches.pending(parent, false).is_none()
            && self.active_conversation(key, cx)
            && !self.state(cx).covered()
            && !tab.uncertain
            && tab.active_turn().is_none()
            && tab.pending_branch.is_none()
            && can_follow_up(chat, &tab.draft);
        if allowed {
            self.branches.cards.edited.remove(&chat.id);
        }
        if !allowed {
            self.notices.show("Wait for Side chat to finish and resolve any requests. Only text and quoted replies are supported.".into(), cx);
            cx.notify();
        }
        !allowed
    }

    /// The message frame that both of Side chat's fields stand in.
    fn side_frame(
        &self,
        key: TabId,
        rows: Vec<AnyElement>,
        field: Textarea,
        in_use: bool,
        send: Stateful<Div>,
        cx: &App,
    ) -> Div {
        let p = Palette::current(cx);
        let draft = column()
            .w_full()
            .children(composer::above_field(rows))
            .child(
                composer::field_frame(p)
                    .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                    .child(field.aria_label("Side chat message")),
            );
        let body = composer::composer_frame(cx).child(composer::message_line(
            None,
            draft,
            Some(send.into_any_element()),
        ));
        column()
            .w_full()
            .child(composer::lifted(in_use, body, p, cx))
            .child(self.side_settings(key, p, cx))
    }

    /// Whether Send in a Side chat would reach the engine.
    fn side_ready(&self, key: TabId, cx: &App) -> bool {
        let (Some(chat), Some(tab)) = (self.summary(key, cx), self.tab(key, cx)) else {
            return false;
        };
        let parent = chat.side_chat_parent_id.as_deref().unwrap_or_default();
        let configuration = &self.submissions.read(cx).configuration;
        tab.editor.loaded()
            && tab.refusal(cx).is_none()
            && configuration.blocked(Some(parent)).is_none()
            && !self.closing_side(&chat.id)
            && self.branches.pending(parent, false).is_none()
            && tab.sending.is_none()
            && !tab.uncertain
            && can_follow_up(chat, &tab.draft)
            && !tab.draft.outgoing_text().trim().is_empty()
    }

    pub(in crate::desktop) fn side_composer(
        &self,
        key: TabId,
        tray: Option<AnyElement>,
        p: Palette,
        window: &Window,
        cx: &mut Cx,
    ) -> Div {
        let recovery = self.tabs[&key].update(cx, |tab, cx| {
            (!tab.editor.loaded()).then(|| tab.draft_recovery(p, cx))
        });
        let mut status = column().w_full().gap(px(6.));
        let Some(chat) = self.summary(key, cx) else {
            return status;
        };
        let parent = chat.side_chat_parent_id.as_deref().unwrap_or_default();
        let opening = self
            .branches
            .cards
            .drafts
            .get(parent)
            .filter(|e| e.submitted.is_some() || e.accepted.as_deref() == Some(&chat.id));
        let tab = self.tabs[&key].read(cx);
        if chat.side_chat_expires_at_ms.is_some() {
            return status.child(
                caption(
                    "Side chat closed. Undo from the main session before it expires.",
                    p,
                )
                .px(px(8.)),
            );
        }
        if let Some(error) = &tab.fault {
            status = status.child(failure(key, error.clone(), vec![], p));
        }
        status = status.children(recovery);
        let closing = self.closing_side(&chat.id);
        let fixed = closing || opening.is_some() || tab.uncertain || tab.sending.is_some();
        let input = opening.map_or(&tab.input, |e| &e.input);
        let draft = opening.map_or(&tab.draft, |editor| &editor.draft);
        let quotes = self.side_quotes(key, input, draft, fixed, p, cx);
        let block = self
            .submissions
            .read(cx)
            .configuration
            .blocked(Some(parent));
        let refusal = tab.refusal(cx);
        if closing {
            status = status.child(self.close_controls(key, p, cx).px(px(8.)));
        } else if let Some(reason) = block {
            status = status.child(caption(reason, p).px(px(8.)));
        } else if tab.checking_delivery {
            status = status.child(caption("Checking delivery…", p).px(px(8.)));
        } else if tab.uncertain && tab.sending.is_none() {
            let check = button(
                format!("side-retry-{key}"),
                "Check send",
                p,
                cx,
                move |this, w, cx| {
                    if this.submissions.read(cx).online && this.active_conversation(key, cx) {
                        this.tabs[&key].update(cx, |tab, cx| tab.check_delivery(w, cx));
                        this.focus_conversation(key, w, cx);
                    }
                },
            );
            let actions = vec![notices::outlined(check, p)];
            let error = "The earlier delivery is unconfirmed.";
            status = status.child(failure(key, error, actions, p));
        } else if let Some(reason) = refusal.clone() {
            status = status.child(caption(reason, p).px(px(8.)));
        }
        let drafted = !tab.draft.outgoing_text().trim().is_empty();
        let active = tab.side_stop_turn(cx);
        let stopping = active.is_some_and(|turn| {
            self.submissions
                .read(cx)
                .stops
                .stopping_turn_id(&turn.session_id, turn)
                .is_some()
        });
        let send = if stopping {
            composer::slot_button(
                format!("side-stopping-{key}"),
                "Stopping…",
                composer::Slot::Held("clock"),
                p,
                cx,
                |_: &mut Self, _, _| {},
            )
        } else if let Some(turn) = active.filter(|t| t.status == TurnStatus::Working) {
            if !closing && let Some(hint) = tab.offline_stop_hint(p, cx) {
                status = status.child(hint.px(px(8.)));
            }
            let turn = turn.id.clone();
            composer::slot_button(
                format!("side-stop-{key}"),
                "Stop the agent",
                if closing {
                    composer::Slot::Held("stop")
                } else {
                    composer::Slot::Ready("stop")
                },
                p,
                cx,
                move |this: &mut Self, _, cx| {
                    if !closing
                        && this.active_conversation(key, cx)
                        && this
                            .tab(key, cx)
                            .and_then(|tab| tab.side_stop_turn(cx))
                            .is_some_and(|current| current.id == turn)
                    {
                        this.stop_turn(key, &turn, cx);
                    }
                },
            )
            .when(drafted, |stop| {
                stop.tooltip(|w, cx| {
                    bytebite_code_native::tooltip::Tooltip::new(
                        "Wait for the answer or stop it to send this.",
                    )
                    .build(w, cx)
                })
            })
        } else {
            let unread = chat.latest_turn_status == TurnStatus::Working;
            if unread && !closing {
                status = status.child(row().px(px(8.)).child(button(
                    format!("side-control-{key}"),
                    "Check stop status",
                    p,
                    cx,
                    move |this, w, cx| {
                        if this.active_conversation(key, cx) {
                            this.tabs[&key].update(cx, |tab, cx| tab.read_fallback_control(w, cx));
                        }
                    },
                )));
            }
            let ready = opening.is_none() && self.side_ready(key, cx);
            let reason = if tab.uncertain && tab.sending.is_none() {
                Some("Check the previous send first.".to_owned())
            } else if chat.latest_turn_status.is_active() {
                Some("Waiting for Side chat.".to_owned())
            } else {
                block.map(str::to_owned).or(refusal)
            };
            let sending = tab.sending.is_some();
            let slot = if ready {
                composer::Slot::Ready("arrow-up")
            } else if sending {
                composer::Slot::Held("clock")
            } else if drafted {
                composer::Slot::Held("arrow-up")
            } else {
                composer::Slot::Empty
            };
            composer::slot_button(
                format!("side-send-{key}"),
                if sending { "Sending…" } else { "Send" },
                slot,
                p,
                cx,
                move |this: &mut Self, w, cx| {
                    if ready {
                        this.submit(key, false, w, cx)
                    }
                },
            )
            .when_some(reason, |send, reason| {
                send.tooltip(move |w, cx| {
                    bytebite_code_native::tooltip::Tooltip::new(reason.clone()).build(w, cx)
                })
            })
        };
        let field = composer::field_text(input, p, cx).disabled(!tab.editor.loaded() || closing);
        let in_use = input.focus_handle(cx).is_focused(window);
        let card = self.side_frame(key, quote_row(quotes), field, in_use, send, cx);
        status.children(tray).child(card)
    }
}

fn quote_row(quotes: Vec<Div>) -> Vec<AnyElement> {
    if quotes.is_empty() {
        return vec![];
    }
    vec![
        row()
            .id("side-quotes")
            .role(Role::List)
            .aria_label("Review comments")
            .max_h(px(128.))
            .overflow_y_scroll()
            .flex_wrap()
            .gap(px(6.))
            .px(px(8.))
            .pt(px(6.))
            .children(quotes)
            .into_any_element(),
    ]
}

impl Desktop {
    pub(in crate::desktop) fn side_shown(&self, key: TabId, cx: &App) -> bool {
        self.summary(key, cx).is_some_and(|s| {
            s.side_chat_parent_id.is_none()
                && s.archive.is_none()
                && self.branches.cards.shown.contains(&s.id)
        }) && self.panel_for(key, cx).is_none()
    }

    fn side_key(&self, parent: &str, cx: &App) -> Option<TabId> {
        let chat = self.side_row(parent, false, cx)?;
        if chat.archive.is_some() {
            return None;
        }
        self.tabs
            .iter()
            .map(|(key, view)| (key, view.read(cx)))
            .find_map(|(&key, tab)| {
                (tab.session.as_ref() == Some(&chat.id)
                    && self.state(cx).layout.pane(key).is_none())
                .then_some(key)
            })
    }

    pub(in crate::desktop) fn side_of(&self, key: TabId, cx: &App) -> Option<TabId> {
        if !self.side_shown(key, cx) {
            return None;
        }
        self.side_key(&self.summary(key, cx)?.id, cx)
    }

    pub(in crate::desktop) fn active_conversation(&self, key: TabId, cx: &App) -> bool {
        let state = self.state(cx);
        state.active_conversation(
            key,
            self.side_replaces(key, cx),
            self.side_of(state.active, cx),
        )
    }

    pub(in crate::desktop) fn visible_conversation(&self, key: TabId, cx: &App) -> bool {
        let state = self.state(cx);
        state.visible_conversation(
            key,
            self.side_replaces(key, cx),
            &self.tabs,
            state
                .visible_tabs(&self.tabs)
                .find(|&main| self.side_of(main, cx) == Some(key)),
        )
    }

    fn ambiguous_side(&self, parent: &str, cx: &App) -> bool {
        self.model
            .read(cx)
            .snapshot
            .sessions
            .iter()
            .filter(|s| {
                s.side_chat_parent_id.as_deref() == Some(parent)
                    && s.side_chat_expires_at_ms.is_none()
            })
            .nth(1)
            .is_some()
    }

    pub(in crate::desktop) fn side_replaces(&self, key: TabId, cx: &App) -> bool {
        self.branches.cards.narrow.contains(&key) && self.side_shown(key, cx)
    }

    pub(in crate::desktop) fn reopen_side(&self, key: TabId, cx: &App) -> bool {
        self.summary(key, cx).is_some_and(|s| {
            (self.branches.cards.reopen.contains(&s.id)
                || self
                    .panel_store
                    .get(&s.id)
                    .is_some_and(|saved| saved.side()))
                && self.side_tool_available(key, cx)
        })
    }

    pub(in crate::desktop) fn side_needs_answer(&self, key: TabId, cx: &App) -> bool {
        self.summary(key, cx)
            .and_then(|s| self.side_row(&s.id, false, cx))
            .is_some_and(|chat| chat.pending_requests > 0)
    }

    /// Focus of the Side chat beside the active Session, if it is shown.
    pub(in crate::desktop) fn side_focus(&self, cx: &App) -> Option<&FocusHandle> {
        let main = self.state(cx).active;
        self.summary(main, cx)
            .filter(|_| self.side_shown(main, cx))
            .and_then(|s| self.branches.cards.focus.get(&s.id))
    }

    pub(in crate::desktop) fn side_focused(&self, w: &Window, cx: &App) -> bool {
        self.side_focus(cx)
            .is_some_and(|focus| focus.contains_focused(w, cx))
    }

    pub(in crate::desktop) fn focus_conversation(&self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if self.modal_blocks_input(w, cx) {
            return;
        }
        if self.active_conversation(key, cx)
            && !self.state(cx).covered()
            && !self.pages.read(cx).is_expanded()
            && let Some(tab) = self.tab(key, cx)
        {
            let opening = self
                .summary(key, cx)
                .and_then(|chat| chat.side_chat_parent_id.as_ref())
                .and_then(|parent| self.branches.cards.drafts.get(parent))
                .filter(|editor| editor.submitted.is_some() || editor.accepted.is_some());
            opening
                .map_or_else(|| tab.writing_field(), |e| &e.input)
                .clone()
                .update(cx, |editor, cx| editor.focus(w, cx));
        }
    }

    pub(in crate::desktop) fn open_side(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if self.state(cx).covered() || self.state(cx).active != key || !self.dismiss(cx) {
            return;
        }
        let Some(parent) = self
            .summary(key, cx)
            .filter(|s| s.side_chat_parent_id.is_none() && s.archive.is_none())
            .map(|s| s.id.clone())
        else {
            return;
        };
        if self.restoring_side(&parent) || self.ambiguous_side(&parent, cx) {
            return;
        }
        if self.branches.pending(&parent, false).is_none()
            || self.side_row(&parent, false, cx).is_some()
        {
            if self.side_row(&parent, false, cx).is_some() {
                if !self.ensure_side(&parent, w, cx) {
                    return;
                }
            } else if !self.branches.cards.drafts.contains_key(&parent) {
                if !self.can_side(key, cx) {
                    self.notices
                        .show("Side chat is unavailable for this session.".into(), cx);
                    cx.notify();
                    return;
                }
                if !self.new_side_editor(&parent, w, cx) {
                    return;
                }
            }
        }
        if let Some(chat) = self.side_row(&parent, false, cx).map(|row| row.id.clone()) {
            self.branches.cards.bound.insert(parent.clone(), chat);
        } else {
            self.branches.cards.bound.remove(&parent);
        }
        self.pages.update(cx, |pages, _| pages.collapse());
        self.show_inspector = false;
        self.escape = None;
        self.branches.cards.reopen.remove(&parent);
        self.branches.cards.shown.insert(parent.clone());
        self.branches
            .cards
            .focus
            .entry(parent.clone())
            .or_insert_with(|| cx.focus_handle());
        self.sync_surface(w, cx);
        self.suggestions.update(cx, |list, cx| list.hide(cx));
        if let Some(chat) = self.side_key(&parent, cx) {
            self.focus_conversation(chat, w, cx);
        } else if let Some(editor) = self.branches.cards.drafts.get(&parent) {
            editor.input.update(cx, |f, cx| f.focus(w, cx));
        } else {
            self.branches.cards.focus[&parent].focus(w, cx);
        }
    }

    pub(in crate::desktop) fn select_inspector_tab(&mut self, parent: &str) {
        self.branches.cards.shown.remove(parent);
        self.branches.cards.reopen.remove(parent);
    }

    pub(in crate::desktop) fn close_side_tab(&mut self, parent: &str, w: &mut Window, cx: &mut Cx) {
        let key = self.state(cx).active;
        if self.summary(key, cx).is_none_or(|s| s.id != parent)
            || self.branches.pending(parent, false).is_some()
            || self.state(cx).covered()
        {
            return;
        }
        if !self.side_shown(key, cx) {
            self.open_side(key, w, cx);
        }
        if !self.side_shown(key, cx) {
            return;
        }
        if let Some(child) = self.side_of(key, cx) {
            self.ask_close_side(child, w, cx);
        } else {
            self.close_initial_side(key, w, cx);
        }
    }

    pub(in crate::desktop) fn hide_side(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        let Some(parent) = self.summary(key, cx).map(|s| s.id.clone()) else {
            return;
        };
        if self.branches.cards.shown.remove(&parent) {
            self.branches.cards.reopen.insert(parent);
        }
        if self.state(cx).active == key {
            self.focus_editor(w, cx);
        }
        self.escape = None;
        self.sync_surface(w, cx);
    }

    pub(in crate::desktop) fn forget_side(&mut self, session: &str, cx: &mut App) {
        let cards = &mut self.branches.cards;
        cards
            .sent
            .retain(|chat, request| chat != session && request.parent != session);
        cards.shown.remove(session);
        cards
            .bound
            .retain(|parent, chat| parent != session && chat != session);
        self.branches.closing.remove(session);
        cards.reopen.remove(session);
        cards.focus.remove(session);
        cards.drafts.remove(session);
        cards.edited.remove(session);
        cards.undo.remove(session);
        cards.retired.remove(session);
        if let Some(parent) = self
            .model
            .read(cx)
            .session(session)
            .filter(|s| s.side_chat_expires_at_ms.is_none())
            .and_then(|s| s.side_chat_parent_id.as_ref())
            && !cards.drafts.contains_key(parent)
        {
            cards.shown.remove(parent);
        }
        if let Some(client) = &self.branches.client
            && client.discard_initial_question(session).is_err()
        {
            self.notices.show(STORAGE.into(), cx);
        }
    }
}

impl Cards {
    pub(super) fn represents(&self, parent: &str, chat: &str) -> bool {
        self.bound.get(parent).is_some_and(|id| id == chat)
    }

    pub(super) fn has_draft(&self, parent: &str) -> bool {
        self.drafts.contains_key(parent)
    }
}

impl Desktop {
    fn ensure_side(&mut self, parent: &str, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(chat) = self
            .side_row(parent, false, cx)
            .filter(|s| s.archive.is_none())
            .map(|s| s.id.clone())
        else {
            return false;
        };
        if let Some(id) = self.side_key(parent, cx) {
            self.inherit_side_editor(parent, id, w, cx);
            self.branches.cards.bound.insert(parent.to_owned(), chat);
            return true;
        }
        if self
            .tabs
            .values()
            .map(|view| view.read(cx))
            .any(|t| t.session.as_ref() == Some(&chat))
        {
            self.notices
                .show("Side chat is already open in another view.".into(), cx);
            cx.notify();
            return false;
        }
        let Some(id) = self.make_tab(Some(chat.clone()), w, cx) else {
            return false;
        };
        self.branches.cards.bound.insert(parent.to_owned(), chat);
        self.tabs[&id]
            .read(cx)
            .input
            .clone()
            .update(cx, |f, cx| f.set_placeholder("Ask a follow-up", w, cx));
        self.inherit_side_editor(parent, id, w, cx);
        self.tabs[&id].update(cx, |tab, cx| tab.load(w, cx));
        true
    }

    // Keep the same input, including marked text, across the first receipt.
    fn inherit_side_editor(&mut self, parent: &str, key: TabId, w: &mut Window, cx: &mut Cx) {
        let tab = self.tabs[&key].read(cx);
        let Some(editor) = self.branches.cards.drafts.get_mut(parent) else {
            return;
        };
        if editor.accepted.is_none()
            || editor.accepted != tab.session
            || !tab.editor.loaded()
            || tab.draft != Draft::default()
        {
            return;
        }
        if editor.input.read(cx).is_composing() {
            if editor.waiting_for_commit.is_none() {
                let parent = parent.to_owned();
                editor.waiting_for_commit =
                    Some(cx.observe_in(&editor.input, w, move |_, field, w, cx| {
                        if !field.read(cx).is_composing() {
                            let parent = parent.clone();
                            cx.defer_in(w, move |this, w, cx| this.mount_sent_side(&parent, w, cx));
                        }
                    }));
            }
            return;
        }
        let editor = self.branches.cards.drafts.remove(parent).unwrap();
        let field = editor.input;
        let mut draft = editor.draft;
        draft.text = field.read(cx).value().to_string();
        if let Some((_, sent)) = editor.submitted
            && let Some(rest) = sent::remaining_draft(&draft, &sent, editor.changed)
        {
            draft = rest;
            sent::show_remaining_text(&field, &draft, w, cx);
        }
        field.update(cx, |input, cx| {
            input.set_placeholder("Ask a follow-up", w, cx)
        });
        self.tabs[&key].update(cx, |tab, cx| {
            tab._listen = cx.subscribe_in(&field, w, Conversation::input_event);
            tab._caret = cx.observe(&field, Conversation::caret_drawn);
            tab.input = field;
            tab.draft = draft;
            App::notify(cx, tab.foot.entity_id());
        });
    }

    pub(super) fn mount_sent_side(&mut self, parent: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(key) = self.side_key(parent, cx) {
            self.inherit_side_editor(parent, key, w, cx);
            return;
        }
        if !self.branches.cards.shown.contains(parent) {
            return;
        }
        let focused = self.side_focused(w, cx);
        if self.ensure_side(parent, w, cx)
            && focused
            && self
                .summary(self.state(cx).active, cx)
                .is_some_and(|s| s.id == parent)
            && let Some(child) = self.side_of(self.state(cx).active, cx)
        {
            self.focus_conversation(child, w, cx);
        }
    }

    pub(super) fn side_closed(&mut self, parent: &str, w: &mut Window, cx: &mut Cx) {
        self.branches.cards.reopen.remove(parent);
        self.branches.cards.bound.remove(parent);
        let shown = self.branches.cards.shown.remove(parent);
        self.panel_store.close_side(parent);
        self.save_panels(cx);
        self.closed_side_panel(parent);
        if shown
            && self
                .summary(self.state(cx).active, cx)
                .is_some_and(|s| s.id == parent)
            && !self.state(cx).covered()
        {
            self.focus_editor(w, cx);
        }
        self.sync_surface(w, cx);
    }

    // A pane too narrow for both shows the Side chat alone. Decide it before
    // the frame asks which conversations are visible.
    pub(in crate::desktop) fn settle_side_width(&mut self, window: &Window, cx: &App) {
        for key in self.state(cx).visible_tabs(&self.tabs) {
            if self.side_shown(key, cx) && self.panel_covers_chat(key, window, cx) {
                self.branches.cards.narrow.insert(key);
            } else {
                self.branches.cards.narrow.remove(&key);
            }
        }
    }

    pub(in crate::desktop) fn focus_main_after_quote(
        &mut self,
        key: TabId,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.state(cx).active != key {
            self.activate(key, w, cx);
        }
        if self.state(cx).active != key {
            return;
        }
        if self.side_shown(key, cx) && self.branches.cards.narrow.contains(&key) {
            self.hide_side(key, w, cx);
        }
        self.focus_editor(w, cx);
    }
}

// A current side conversation must be unique. Never choose an arbitrary
// writer from an inconsistent snapshot or substitute a different parent.
fn relative<'a>(
    rows: &'a [SessionSummary],
    parent: &str,
    closed: bool,
) -> Option<&'a SessionSummary> {
    let mut candidates = rows.iter().filter(|s| {
        s.side_chat_parent_id.as_deref() == Some(parent)
            && s.side_chat_expires_at_ms.is_some() == closed
    });
    if closed {
        candidates.max_by(|a, b| {
            a.side_chat_expires_at_ms
                .partial_cmp(&b.side_chat_expires_at_ms)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    } else {
        let chat = candidates.next()?;
        candidates.next().is_none().then_some(chat)
    }
}

fn can_follow_up(chat: &SessionSummary, draft: &Draft) -> bool {
    chat.side_chat_parent_id.is_some()
        && chat.archive.is_none()
        && chat.side_chat_expires_at_ms.is_none()
        && !chat.latest_turn_status.is_active()
        && chat.pending_requests == 0
        && !chat.queue.paused
        && chat.queue.entries.is_empty()
        && draft.attachment_ids.is_empty()
        && draft.skills.is_empty()
        && draft
            .comments
            .iter()
            .all(|c| matches!(c, edits::ReviewComment::Reply { .. }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(parent: &str, id: &str, expires: Option<u32>) -> SessionSummary {
        serde_json::from_value(serde_json::json!({
            "id":id,"sideChatParentId":parent,"sideChatExpiresAtMs":expires,"title":"Side chat",
            "workspace":"/test","provider":"test","providerInstance":"test",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"completed",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
        }))
        .unwrap()
    }

    #[::core::prelude::v1::test]
    fn closing_a_previous_chat_cannot_hide_a_fresh_editor_or_another_parent() {
        let mut cards = Cards::default();
        cards.bound.insert("A".into(), "old".into());
        cards.bound.insert("B".into(), "other".into());
        assert!(cards.represents("A", "old"));
        cards.bound.remove("A");
        assert!(!cards.represents("A", "old"));
        cards.bound.insert("A".into(), "new".into());
        assert!(!cards.represents("A", "old"));
        assert!(cards.represents("B", "other"));
    }

    #[::core::prelude::v1::test]
    fn switching_parents_never_redirects_a_closed_or_duplicate_chat() {
        let mut rows = vec![
            chat("a", "a-1", Some(10)),
            chat("b", "b-1", None),
            chat("a", "a-2", Some(20)),
        ];
        assert_eq!(relative(&rows, "a", true).unwrap().id, "a-2");
        assert!(relative(&rows, "a", false).is_none());
        assert_eq!(relative(&rows, "b", false).unwrap().id, "b-1");
        rows.push(chat("a", "a-3", None));
        assert_eq!(relative(&rows, "a", false).unwrap().id, "a-3");
        rows.push(chat("a", "a-4", None));
        assert!(relative(&rows, "a", false).is_none());
    }

    #[::core::prelude::v1::test]
    fn side_follow_ups_wait_for_an_open_idle_chat() {
        let mut row = chat("main", "side", None);
        let draft = Draft {
            text: "Next".into(),
            ..Default::default()
        };
        assert!(can_follow_up(&row, &draft));
        row.pending_requests = 1;
        assert!(!can_follow_up(&row, &draft));
        row.pending_requests = 0;
        row.latest_turn_status = TurnStatus::Working;
        assert!(!can_follow_up(&row, &draft));
        row.latest_turn_status = TurnStatus::Completed;
        row.queue.paused = true;
        assert!(!can_follow_up(&row, &draft));
        row.queue.paused = false;
        row.side_chat_expires_at_ms = Some(10.);
        assert!(!can_follow_up(&row, &draft));
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window {
    use super::super::super::test_window::{Shown, on_a_window};
    use serde_json::{Value, json};

    fn chat(extra: Value) -> Value {
        let mut session = json!({
            "id":"one","title":"One","workspace":"/test","provider":"codex",
            "providerInstance":"codex","createdAtMs":1,"lastActivityAtMs":2,
            "latestTurnStatus":"completed","pendingRequests":0,
            "latestModelSelection":{"provider":"codex","model":"test"},
            "sideChatParentId":"main","providerConversationReference":"thread"
        });
        let fields = extra.as_object().unwrap().clone();
        session.as_object_mut().unwrap().extend(fields);
        json!({"kind":"sessionChanged","session":session})
    }

    #[test]
    fn accepting_the_first_question_preserves_later_typing() {
        let name =
            "desktop::branches::side::window::accepting_the_first_question_preserves_later_typing";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.event(chat(json!({})));
            shown.act(|this, w, cx| {
                assert!(this.new_side_editor("main", w, cx));
                let editor = this.branches.cards.drafts.get_mut("main").unwrap();
                editor.draft.text = "First".into();
                editor.submitted = Some(("send".into(), editor.draft.clone()));
                editor
                    .input
                    .update(cx, |field, cx| field.set_value("Next", w, cx));
            });
            shown.act(|this, w, cx| {
                let key = this.state(cx).active;
                let receipt = serde_json::from_value(json!({
                    "commandId":"send", "accepted":true, "sessionId":"one", "turnId":"turn"
                }))
                .unwrap();
                this.branches.cards.accepted("main", Some(&receipt));
                this.inherit_side_editor("main", key, w, cx);
                let tab = this.tabs[&key].read(cx);
                assert_eq!(tab.input.read(cx).value().as_ref(), "Next");
                assert_eq!(tab.draft.text, "Next");
            });
        });
    }

    #[test]
    fn side_receipts_remove_only_the_accepted_text_and_quotes() {
        use super::{Draft, edits::ReviewComment};
        let name = "desktop::branches::side::window::side_receipts_remove_only_the_accepted_text_and_quotes";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.event(chat(json!({})));
            let sent = Draft {
                text: "First".into(),
                comments: vec![ReviewComment::Reply {
                    quote: "Earlier".into(),
                    comment: String::new(),
                }],
                ..Default::default()
            };
            for first in [true, false] {
                shown.act(|this, w, cx| {
                    let key = this.state(cx).active;
                    let receipt = serde_json::from_value(json!({
                        "commandId":if first {"open"} else {"follow"}, "accepted":true,
                        "sessionId":"one", "turnId":if first {"turn"} else {"next"}
                    }))
                    .unwrap();
                    let mut current = sent.clone();
                    current.text.push_str(" Second");
                    if first {
                        assert!(this.new_side_editor("main", w, cx));
                        let editor = this.branches.cards.drafts.get_mut("main").unwrap();
                        editor.submitted = Some(("open".into(), sent.clone()));
                        editor.changed = true;
                        editor
                            .input
                            .update(cx, |field, cx| field.set_value(current.text.clone(), w, cx));
                        editor.draft = current;
                        this.branches.cards.accepted("main", Some(&receipt));
                        this.inherit_side_editor("main", key, w, cx);
                    } else {
                        this.tabs[&key].update(cx, |tab, cx| {
                            tab.input.update(cx, |field, cx| {
                                field.set_value(current.text.clone(), w, cx)
                            });
                            tab.draft = current;
                        });
                        this.branches.cards.edited.insert("one".into());
                        assert!(this.finish_side_request(key, &receipt, sent.clone(), cx));
                    }
                });
                shown.read(|this, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    assert_eq!(tab.input.read(cx).value().as_ref(), "Second");
                    assert_eq!(tab.draft.outgoing_text(), "Second");
                });
            }
        });
    }

    #[test]
    fn a_side_chat_that_cannot_send_never_offers_it() {
        let name = "desktop::branches::side::window::a_side_chat_that_cannot_send_never_offers_it";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.event(chat(json!({})));
            shown.act(|this, _, cx| {
                let key = this.state(cx).active;
                this.tabs[&key].update(cx, |tab, _| tab.draft.text = "Why?".into());
            });
            let ready = |shown: &mut Shown| {
                shown.read(|this, cx| {
                    let key = this.state(cx).active;
                    let refusal = this.tabs[&key].read(cx).refusal(cx);
                    (this.side_ready(key, cx), refusal)
                })
            };
            let connect = |shown: &mut Shown, online: bool| {
                shown.act(|this, _, cx| this.submissions.update(cx, |sub, _| sub.online = online));
            };
            assert_eq!(ready(shown), (true, None));
            connect(shown, false);
            let reason = Some("Connecting to the engine…".to_owned());
            assert_eq!(ready(shown), (false, reason));
            connect(shown, true);
            shown.event(chat(json!({"continuationUnavailableReason":"It ended."})));
            assert_eq!(ready(shown), (false, Some("It ended.".to_owned())));
        });
    }
}
