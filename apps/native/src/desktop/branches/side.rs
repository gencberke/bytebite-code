//! A side conversation uses the normal message, history and request paths,
//! but its editor never joins the main tab strip or selects an engine Session.
use super::*;
mod card;
mod draft;

#[derive(Default)]
pub(super) struct Cards {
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

impl Desktop {
    pub(in crate::desktop) fn composing_initial_side(&self, cx: &Cx) -> bool {
        self.branches
            .cards
            .drafts
            .values()
            .any(|editor| editor.input.read(cx).is_composing())
    }

    // Initial and follow-up editors are deliberately window-local.
    pub(in crate::desktop) fn unsaved_side_drafts(&self) -> HashMap<String, Draft> {
        let initial = self
            .branches
            .cards
            .drafts
            .iter()
            .filter(|(parent, _)| self.branches.pending(parent, false).is_none())
            .map(|(parent, editor)| (format!("opening/{parent}"), &editor.draft));
        let followups = self
            .tabs
            .iter()
            .filter(|(key, tab)| {
                tab.archive.is_none()
                    && tab.sending.is_none()
                    && !tab.uncertain
                    && self.is_side(**key)
            })
            .map(|(_, tab)| {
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

    pub(super) fn side_row(&self, parent: &str, closed: bool) -> Option<&SessionSummary> {
        relative(&self.model.snapshot.sessions, parent, closed)
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_side_editor(&self, w: &Window, cx: &gpui::App) -> bool {
        let key = self.active;
        if self.covered() || self.popover.is_some() || !self.side_focused(w, cx) {
            return false;
        }
        if let Some(side) = self.side_of(key) {
            return self
                .tabs
                .get(&side)
                .is_some_and(|tab| tab.input.focus_handle(cx).is_focused(w));
        }
        self.summary(key)
            .and_then(|s| self.branches.cards.drafts.get(&s.id))
            .is_some_and(|editor| editor.input.focus_handle(cx).is_focused(w))
    }

    pub(in crate::desktop) fn side_tool_available(&self, key: TabId) -> bool {
        self.summary(key).is_some_and(|row| {
            row.side_chat_parent_id.is_none()
                && row.archive.is_none()
                && (self.side_row(&row.id, false).is_some() || self.can_side(key))
        })
    }

    pub(super) fn can_side(&self, key: TabId) -> bool {
        self.summary(key)
            .is_some_and(|s| ready(s) && !self.ambiguous_side(&s.id))
            && self
                .check(key)
                .is_some_and(|p| p.capabilities.interrupt && p.capabilities.continuation)
    }

    // None is unavailable, Some(None) is the first side question.
    pub(in crate::desktop) fn quote_side_target(&self, key: TabId) -> Option<Option<String>> {
        let parent = &self.summary(key)?.id;
        if !self.can_side(key)
            || self.restoring_side(parent)
            || self.branches.pending(parent, false).is_some()
        {
            return None;
        }
        match self.side_row(parent, false) {
            Some(side) if side.archive.is_none() && !self.closing_side(&side.id) => {
                Some(Some(side.id.clone()))
            }
            Some(_) => None,
            None => Some(None),
        }
    }

    // Follow-ups go through the existing durable composer journal. Never let
    // its general queue/steer fallback redirect a side-chat submission.
    pub(in crate::desktop) fn submit_side(
        &mut self,
        key: TabId,
        retry: Option<&Command>,
        cx: &mut Cx,
    ) -> bool {
        let Some(chat) = self.summary(key) else {
            return false;
        };
        let tab = &self.tabs[&key];
        if chat.side_chat_parent_id.is_none() {
            if retry.is_none()
                && chat.provider_conversation_reference.is_none()
                && let Some(fork) = &chat.fork
                && self
                    .model
                    .session(&fork.source_id)
                    .is_some_and(|s| s.latest_turn_status.is_active())
            {
                self.notice =
                    Some("Wait for the source session to finish its turn before sending.".into());
                cx.notify();
                return true;
            }
            return false;
        }
        if let Some(block) = self
            .configuration
            .blocked(chat.side_chat_parent_id.as_deref())
        {
            self.notice = Some(block.into());
            cx.notify();
            return true;
        }
        let allowed = if chat.side_chat_expires_at_ms.is_some()
            || self.closing_side(&chat.id)
            || chat
                .side_chat_parent_id
                .as_deref()
                .is_some_and(|owner| self.branches.pending(owner, false).is_some())
            || !self.active_conversation(key)
            || self.covered()
        {
            false
        } else {
            can_follow_up(
                chat,
                &tab.draft,
                tab.active_turn().is_some() || tab.pending_branch.is_some(),
                tab.uncertain,
                retry,
            )
        };
        if !allowed {
            self.notice=Some("Wait for Side chat to finish and resolve any requests. Only text and quoted replies are supported.".into());
            cx.notify();
        }
        !allowed
    }

    pub(in crate::desktop) fn side_composer(&self, key: TabId, p: Palette, cx: &Cx) -> Option<Div> {
        let chat = self.summary(key)?;
        let parent = chat.side_chat_parent_id.as_deref()?;
        let pending = self.branches.pending(parent, false).is_some();
        let tab = &self.tabs[&key];
        let mut body = panel(p).w_full().p(px(10.)).gap(px(6.));
        if chat.side_chat_expires_at_ms.is_some() {
            return Some(body.child(caption(
                "Side chat closed. Undo from the main session before it expires.",
                p,
            )));
        }
        if let Some(error) = &tab.fault {
            body = body.child(caption(error.clone(), p).text_color(p.danger));
        }
        if !tab.editor.loaded() {
            body = body.child(self.draft_recovery(key, p, cx));
        }
        for (index, comment) in tab.draft.comments.iter().enumerate() {
            let expected = comment.clone();
            let label = match comment {
                edits::ReviewComment::Reply { quote, .. } => quote,
                edits::ReviewComment::Diff { label, .. } => label,
            };
            body = body.child(
                row()
                    .child(caption(label.clone(), p).truncate().flex_1())
                    .child(icon(
                        format!("side-quote-{key}-{index}"),
                        "Remove comment",
                        "x",
                        p,
                        cx,
                        move |this, _, cx| {
                            if this.active_conversation(key)
                                && let Some(tab) = this.tabs.get_mut(&key)
                                && !tab.uncertain
                                && tab.sending.is_none()
                                && tab.draft.comments.get(index) == Some(&expected)
                            {
                                tab.draft.comments.remove(index);
                                cx.notify();
                            }
                        },
                    )),
            );
        }
        let closing = self.closing_side(&chat.id);
        body = body.child(
            div()
                .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                .child(
                    Textarea::new(&tab.input)
                        .disabled(
                            !tab.editor.loaded()
                                || closing
                                || pending
                                || tab.uncertain
                                || tab.sending.is_some(),
                        )
                        .aria_label("Side chat message")
                        .appearance(false)
                        .bordered(false),
                ),
        );
        let mut controls = row().gap(px(5.)).flex_wrap().child(fill());
        if closing {
            return Some(body.child(self.close_controls(key, p, cx)));
        }
        let block = self.configuration.blocked(Some(parent));
        if let Some(reason) = block {
            controls = controls.child(caption(reason, p));
        } else if tab.sending.is_some() {
            controls = controls.child(caption("Sending…", p));
        } else if tab.uncertain {
            controls = controls.child(button(
                format!("side-retry-{key}"),
                "Retry original message",
                p,
                cx,
                move |this, w, cx| this.submit(key, false, w, cx),
            ));
        }
        let active = self.side_stop_turn(key);
        if active.is_some_and(|turn| {
            self.stops
                .stopping_turn_id(&turn.session_id, turn)
                .is_some()
        }) {
            controls = controls.child(caption("Stopping…", p));
        } else if let Some(turn) = active.filter(|t| t.status == TurnStatus::Working) {
            if let Some(hint) = self.offline_stop_hint(tab, p) {
                body = body.child(hint);
            }
            let turn = turn.id.clone();
            controls = controls.child(button(
                format!("side-stop-{key}"),
                "Stop",
                p,
                cx,
                move |this, _, cx| {
                    if this.active_conversation(key)
                        && this
                            .side_stop_turn(key)
                            .is_some_and(|current| current.id == turn)
                    {
                        this.interrupt(key, &turn, cx)
                    }
                },
            ));
        } else if chat.latest_turn_status == TurnStatus::Working {
            controls = controls.child(button(
                format!("side-control-{key}"),
                "Check stop status",
                p,
                cx,
                move |this, w, cx| {
                    if this.active_conversation(key) {
                        this.read_fallback_control(key, w, cx);
                    }
                },
            ));
        } else if tab.editor.loaded()
            && !pending
            && block.is_none()
            && tab.sending.is_none()
            && !tab.uncertain
            && !chat.latest_turn_status.is_active()
            && chat.pending_requests == 0
            && !tab.draft.outgoing_text().trim().is_empty()
        {
            controls = controls.child(
                button(
                    format!("side-send-{key}"),
                    "Send",
                    p,
                    cx,
                    move |this, w, cx| this.submit(key, false, w, cx),
                )
                .bg(p.accent)
                .text_color(p.accent_text),
            );
        }
        Some(body.child(self.side_settings(key, p)).child(controls))
    }
}

impl Desktop {
    pub(in crate::desktop) fn side_shown(&self, key: TabId) -> bool {
        self.summary(key).is_some_and(|s| {
            s.side_chat_parent_id.is_none()
                && s.archive.is_none()
                && self.branches.cards.shown.contains(&s.id)
        }) && self.panel_for(key).is_none()
    }

    fn side_key(&self, parent: &str) -> Option<TabId> {
        let chat = self.side_row(parent, false)?;
        if chat.archive.is_some() {
            return None;
        }
        self.tabs.iter().find_map(|(&key, tab)| {
            (tab.session.as_ref() == Some(&chat.id) && self.layout.pane(key).is_none())
                .then_some(key)
        })
    }

    pub(in crate::desktop) fn side_of(&self, key: TabId) -> Option<TabId> {
        if !self.side_shown(key) {
            return None;
        }
        self.side_key(&self.summary(key)?.id)
    }

    pub(in crate::desktop) fn active_conversation(&self, key: TabId) -> bool {
        (self.active == key && !self.side_replaces(key)) || self.side_of(self.active) == Some(key)
    }

    pub(in crate::desktop) fn visible_conversation(&self, key: TabId) -> bool {
        self.visible_tabs()
            .any(|k| (k == key && !self.side_replaces(k)) || self.side_of(k) == Some(key))
    }

    fn ambiguous_side(&self, parent: &str) -> bool {
        self.model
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

    pub(in crate::desktop) fn side_replaces(&self, key: TabId) -> bool {
        self.branches.cards.narrow.contains(&key) && self.side_shown(key)
    }

    pub(in crate::desktop) fn reopen_side(&self, key: TabId) -> bool {
        self.summary(key).is_some_and(|s| {
            (self.branches.cards.reopen.contains(&s.id)
                || self
                    .panel_store
                    .get(&s.id)
                    .is_some_and(|saved| saved.side()))
                && self.side_tool_available(key)
        })
    }

    pub(in crate::desktop) fn side_needs_answer(&self, key: TabId) -> bool {
        self.summary(key)
            .and_then(|s| self.side_row(&s.id, false))
            .is_some_and(|chat| chat.pending_requests > 0)
    }

    pub(in crate::desktop) fn side_focused(&self, w: &Window, cx: &gpui::App) -> bool {
        self.side_shown(self.active)
            && self
                .summary(self.active)
                .and_then(|s| self.branches.cards.focus.get(&s.id))
                .is_some_and(|focus| focus.contains_focused(w, cx))
    }

    pub(in crate::desktop) fn focus_conversation(&self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if self.modal_blocks_input(w, cx) {
            return;
        }
        if self.active_conversation(key)
            && !self.covered()
            && !self.pages.is_expanded()
            && let Some(tab) = self.tabs.get(&key)
        {
            tab.input.update(cx, |editor, cx| editor.focus(w, cx));
        }
    }

    pub(in crate::desktop) fn open_side(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if self.covered() || self.active != key || !self.dismiss(cx) {
            return;
        }
        let Some(parent) = self
            .summary(key)
            .filter(|s| s.side_chat_parent_id.is_none() && s.archive.is_none())
            .map(|s| s.id.clone())
        else {
            return;
        };
        if self.restoring_side(&parent) || self.ambiguous_side(&parent) {
            return;
        }
        if self.branches.pending(&parent, false).is_none()
            || self.side_row(&parent, false).is_some()
        {
            if self.side_row(&parent, false).is_some() {
                if !self.ensure_side(&parent, w, cx) {
                    return;
                }
            } else if !self.branches.cards.drafts.contains_key(&parent) {
                if !self.can_side(key) {
                    self.notice = Some("Side chat is unavailable for this session.".into());
                    cx.notify();
                    return;
                }
                if !self.new_side_editor(&parent, w, cx) {
                    return;
                }
            }
        }
        if let Some(chat) = self.side_row(&parent, false).map(|row| row.id.clone()) {
            self.branches.cards.bound.insert(parent.clone(), chat);
        } else {
            self.branches.cards.bound.remove(&parent);
        }
        self.pages.collapse();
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
        if let Some(chat) = self.side_key(&parent) {
            self.focus_conversation(chat, w, cx);
        } else if let Some(editor) = self.branches.cards.drafts.get(&parent)
            && self.branches.pending(&parent, false).is_none()
        {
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
        let key = self.active;
        if self.summary(key).is_none_or(|s| s.id != parent)
            || self.branches.pending(parent, false).is_some()
            || self.covered()
        {
            return;
        }
        if !self.side_shown(key) {
            self.open_side(key, w, cx);
        }
        if !self.side_shown(key) {
            return;
        }
        if let Some(child) = self.side_of(key) {
            self.ask_close_side(child, w, cx);
        } else {
            self.close_initial_side(key, w, cx);
        }
    }

    pub(in crate::desktop) fn hide_side(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        let Some(parent) = self.summary(key).map(|s| s.id.clone()) else {
            return;
        };
        if self.branches.cards.shown.remove(&parent) {
            self.branches.cards.reopen.insert(parent);
        }
        if self.active == key {
            self.focus_editor(w, cx);
        }
        self.escape = None;
        self.sync_surface(w, cx);
    }

    pub(in crate::desktop) fn forget_side(&mut self, session: &str) {
        let cards = &mut self.branches.cards;
        cards.shown.remove(session);
        cards
            .bound
            .retain(|parent, chat| parent != session && chat != session);
        self.branches.closing.remove(session);
        cards.reopen.remove(session);
        cards.focus.remove(session);
        cards.drafts.remove(session);
        cards.undo.remove(session);
        cards.retired.remove(session);
        if let Some(parent) = self
            .model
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
            self.notice = Some(STORAGE.into());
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

    pub(super) fn accepted(&mut self, parent: &str) {
        self.drafts.remove(parent);
        self.undo.remove(parent);
    }
}

impl Desktop {
    fn ensure_side(&mut self, parent: &str, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(chat) = self
            .side_row(parent, false)
            .filter(|s| s.archive.is_none())
            .map(|s| s.id.clone())
        else {
            return false;
        };
        if self.side_key(parent).is_some() {
            self.branches.cards.bound.insert(parent.to_owned(), chat);
            return true;
        }
        if self
            .tabs
            .values()
            .any(|t| t.session.as_ref() == Some(&chat))
        {
            self.notice = Some("Side chat is already open in another view.".into());
            cx.notify();
            return false;
        }
        let Some(id) = self.make_tab(Some(chat.clone()), w, cx) else {
            return false;
        };
        self.branches.cards.bound.insert(parent.to_owned(), chat);
        self.tabs[&id]
            .input
            .update(cx, |f, cx| f.set_placeholder("Ask a follow-up", w, cx));
        self.load(id, None, w, cx);
        true
    }

    pub(super) fn mount_sent_side(&mut self, parent: &str, w: &mut Window, cx: &mut Cx) {
        if !self.branches.cards.shown.contains(parent) || self.side_key(parent).is_some() {
            return;
        }
        let focused = self.side_focused(w, cx);
        if self.ensure_side(parent, w, cx)
            && focused
            && self.summary(self.active).is_some_and(|s| s.id == parent)
            && let Some(child) = self.side_of(self.active)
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
        if shown && self.summary(self.active).is_some_and(|s| s.id == parent) && !self.covered() {
            self.focus_editor(w, cx);
        }
        self.sync_surface(w, cx);
    }

    pub(in crate::desktop) fn side_width_changed(&mut self, key: TabId, narrow: bool) {
        if narrow {
            self.branches.cards.narrow.insert(key);
        } else {
            self.branches.cards.narrow.remove(&key);
        }
    }

    pub(in crate::desktop) fn focus_main_after_quote(
        &mut self,
        key: TabId,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.active != key {
            self.activate(key, w, cx);
        }
        if self.active != key {
            return;
        }
        if self.side_shown(key) && self.branches.cards.narrow.contains(&key) {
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

fn can_follow_up(
    chat: &SessionSummary,
    draft: &Draft,
    busy: bool,
    uncertain: bool,
    retry: Option<&Command>,
) -> bool {
    if chat.side_chat_parent_id.is_none()
        || chat.archive.is_some()
        || chat.side_chat_expires_at_ms.is_some()
    {
        return false;
    }
    if let Some(command) = retry {
        return uncertain
            && matches!(command,Command::SendMessage{session_id,..} if session_id==&chat.id);
    }
    !uncertain
        && !busy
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
    fn follow_ups_never_queue_or_retry_a_different_session() {
        let mut row = chat("main", "side", None);
        let draft = Draft {
            text: "Next".into(),
            ..Default::default()
        };
        assert!(can_follow_up(&row, &draft, false, false, None));
        row.pending_requests = 1;
        assert!(!can_follow_up(&row, &draft, false, false, None));
        row.pending_requests = 0;
        row.latest_turn_status = TurnStatus::Working;
        assert!(!can_follow_up(&row, &draft, false, false, None));
        let original = |owner: &str| Command::SendMessage {
            command_id: "same-id".into(),
            session_id: owner.into(),
            text: "Next".into(),
        };
        assert!(!can_follow_up(
            &row,
            &draft,
            true,
            true,
            Some(&original("main"))
        ));
        assert!(can_follow_up(
            &row,
            &draft,
            true,
            true,
            Some(&original("side"))
        ));
        row.latest_turn_status = TurnStatus::Completed;
        assert!(!can_follow_up(&row, &draft, false, true, None));
        row.side_chat_expires_at_ms = Some(10.);
        assert!(!can_follow_up(
            &row,
            &draft,
            false,
            true,
            Some(&original("side"))
        ));
    }
}
