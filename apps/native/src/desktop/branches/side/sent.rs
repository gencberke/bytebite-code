//! Only the accepted Side request can be edited or tried again. Quoted
//! paragraphs on the wire cannot distinguish chips from literal Markdown.
use super::*;
use bytebite_code_contracts::ProviderUpdateState;
use bytebite_code_native_client::workspace_access::{LocalTarget, retry::original};

pub(super) struct Request {
    pub(super) parent: String,
    turn: String,
    draft: Draft,
    // A deliberate retry owns its own payload, never the current editor.
    pub(super) retry: Option<String>,
}

// Replacing the entire message with identical words is a fresh draft.
pub(super) fn remaining_draft(current: &Draft, sent: &Draft, edited: bool) -> Option<Draft> {
    if edited && current == sent {
        return None;
    }
    current.after_acceptance(sent)
}

pub(super) fn show_remaining_text(
    input: &Entity<TextareaState>,
    draft: &Draft,
    w: &mut Window,
    cx: &mut App,
) {
    let text = navigation::editor_text(&draft.text);
    input.update(cx, |field, cx| {
        let end = text.len();
        field.set_value(text, w, cx);
        field.set_selected_range(end..end, cx);
    });
}

impl Cards {
    pub(in crate::desktop::branches) fn accepted(
        &mut self,
        parent: &str,
        receipt: Option<&CommandReceipt>,
    ) {
        self.undo.remove(parent);
        if let (Some(editor), Some(receipt)) = (self.drafts.get_mut(parent), receipt)
            && let Some(session) = receipt.session_id.as_deref()
            && receipt.accepted
            && let Some((token, draft)) = editor.submitted.as_ref()
            && token == &receipt.command_id
        {
            editor.accepted = Some(session.to_owned());
            let sent = draft.clone();
            self.remember(parent, session, receipt, sent);
        }
    }

    fn remember(&mut self, parent: &str, session: &str, receipt: &CommandReceipt, draft: Draft) {
        if !receipt.accepted || receipt.session_id.as_deref() != Some(session) {
            return;
        }
        let Some(turn) = receipt.turn_id.as_ref().filter(|id| !id.is_empty()) else {
            self.sent.remove(session);
            return;
        };
        self.sent.insert(
            session.to_owned(),
            Request {
                parent: parent.to_owned(),
                turn: turn.clone(),
                draft,
                retry: None,
            },
        );
    }

    fn settled(
        &mut self,
        parent: &str,
        session: &str,
        receipt: &CommandReceipt,
        sent: Draft,
        current: &Draft,
    ) -> Option<Draft> {
        let repeated = self.sent.get_mut(session).is_some_and(|request| {
            request.retry.take().as_deref() == Some(receipt.command_id.as_str())
        });
        let edited = self.edited.remove(session);
        let rest = if repeated || !receipt.accepted {
            None
        } else {
            remaining_draft(current, &sent, edited)
        };
        self.remember(parent, session, receipt, sent);
        rest
    }
}

impl Desktop {
    pub(in crate::desktop) fn side_typed(&mut self, key: TabId, cx: &App) {
        let Some(tab) = self.tabs.get(&key).map(|tab| tab.read(cx)) else {
            return;
        };
        if (tab.sending.is_some() || tab.uncertain)
            && tab.is_side(cx)
            && let Some(session) = &tab.session
        {
            self.branches.cards.edited.insert(session.clone());
        }
    }

    /// Called only after the client verified and settled the exact Side ID.
    /// A late acceptance cannot consume a replacement or even an identical
    /// draft typed independently before Try again.
    pub(in crate::desktop) fn finish_side_request(
        &mut self,
        key: TabId,
        receipt: &CommandReceipt,
        sent: Draft,
        cx: &mut Cx,
    ) -> bool {
        let tab = self.tabs[&key].read(cx);
        let Some(session) = tab.session.as_deref() else {
            return true;
        };
        let Some(parent) = self
            .model
            .read(cx)
            .session(session)
            .and_then(|s| s.side_chat_parent_id.as_deref())
        else {
            return true;
        };
        let Some(rest) = self
            .branches
            .cards
            .settled(parent, session, receipt, sent, &tab.draft)
        else {
            return true;
        };
        // The Side journal returns an empty draft. Let normal delivery install
        // it only when nothing remains in the window-local editor.
        if rest == Draft::default() {
            return false;
        }
        let view = self.tabs[&key].downgrade();
        let input = tab.input.clone();
        let before = tab.draft.clone();
        let owner = cx.entity_id();
        cx.defer(move |cx| {
            cx.with_window(owner, |w, cx| {
                let _ = view.update(cx, |tab, cx| {
                    if tab.input != input || tab.draft != before || input.read(cx).is_composing() {
                        return;
                    }
                    tab.draft = rest;
                    show_remaining_text(&input, &tab.draft, w, cx);
                    tab.changed(cx);
                });
            });
        });
        true
    }

    fn side_request(
        &self,
        key: TabId,
        turn: &str,
        status: TurnStatus,
        cx: &Cx,
    ) -> Option<&Request> {
        let tab = self.tab(key, cx)?;
        let row = self.summary(key, cx)?;
        let parent = row.side_chat_parent_id.as_deref()?;
        let request = self.branches.cards.sent.get(&row.id)?;
        let control = &tab.history.as_ref()?.control;
        let latest = control.latest_turn.as_ref()?;
        if request.parent != parent
            || request.turn != turn
            || latest.id != turn
            || latest.status != status
            || request.retry.is_some()
            || !self.submissions.read(cx).online
            || self.closing()
            || !self.active_conversation(key, cx)
            || self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx))
            || self.closing_side(&row.id)
            || self.branches.pending(parent, false).is_some()
            || !self.model.read(cx).session(parent).is_some_and(ready)
            || self
                .side_row(parent, false, cx)
                .is_none_or(|chat| chat.id != row.id)
            || tab.opening.is_some()
            || tab.intake.busy()
            || tab.archive.is_some()
            || tab.pending_branch.is_some()
            || tab.sending.is_some()
            || tab.uncertain
            || tab.input.read(cx).is_composing()
            || !matches_control(
                control,
                row,
                &self.model.read(cx).snapshot.epoch,
                Some(parent),
            )
            || !can_follow_up(row, &request.draft)
            || original(control).is_none()
        {
            return None;
        }
        Some(request)
    }

    pub(in crate::desktop) fn stopped_side_request(
        &self,
        key: TabId,
        turn: &str,
        cx: &Cx,
    ) -> Option<&Draft> {
        let tab = self.tab(key, cx)?;
        if tab.draft != Draft::default() || tab.input.read(cx).text().len() != 0 {
            return None;
        }
        Some(
            &self
                .side_request(key, turn, TurnStatus::Interrupted, cx)?
                .draft,
        )
    }

    fn failed_side_request(&self, key: TabId, turn: &str, cx: &Cx) -> Option<&Request> {
        let request = self.side_request(key, turn, TurnStatus::Failed, cx)?;
        let control = &self.tabs[&key].read(cx).history.as_ref()?.control;
        let latest = control.latest_turn.as_ref()?;
        let row = self.summary(key, cx)?;
        let snapshot = &self.model.read(cx).snapshot;
        if !self
            .check(key, cx)
            .is_some_and(|check| check.capabilities.continuation)
            || latest.error.is_none()
            || latest.limit.is_some()
            || latest.compaction.is_some()
            || row.limit.is_some()
            || control.runtime_present
            || control.restart_continuation.is_some()
            || control.waiting_for_background_tasks == Some(true)
            || self.state(cx).covered()
            || self.pages.read(cx).is_expanded()
            || self.attachment_open(cx)
            || self.state(cx).popover.is_some()
            || self.state(cx).checkout
            || snapshot.runtime_recovery_error.is_some()
            || self
                .submissions
                .read(cx)
                .configuration
                .blocked(Some(&request.parent))
                .is_some()
            || snapshot.provider_updates.entries.iter().any(|e| {
                e.provider_instance == row.provider_instance
                    && e.state == ProviderUpdateState::Updating
            })
        {
            return None;
        }
        Some(request)
    }

    pub(in crate::desktop) fn retryable_side_turn(&self, key: TabId, cx: &Cx) -> Option<String> {
        let turn = &self
            .tab(key, cx)?
            .history
            .as_ref()?
            .control
            .latest_turn
            .as_ref()?
            .id;
        self.failed_side_request(key, turn, cx)?;
        Some(turn.clone())
    }
}
impl Conversation {
    pub(in crate::desktop) fn side_try_again(
        &self,

        turn: &TurnOverview,
        p: Palette,
        cx: &crate::desktop::conversation::ViewCx,
    ) -> Option<Stateful<Div>> {
        let key = self.key;
        if self.controls.side_retry.as_ref() != Some(&turn.id) {
            return None;
        }

        if self.session.as_ref() != Some(&turn.session_id) {
            return None;
        }
        let turn = turn.id.clone();
        let generation = self.generation;
        Some(
            button(
                format!("retry-turn-{key}-{turn}"),
                "Try again",
                p,
                cx,
                move |_, _, cx| cx.emit(conversation::Event::RetrySide(generation, turn.clone())),
            )
            .self_start(),
        )
    }
}
impl Desktop {
    pub(in crate::desktop) fn retry_side_request(
        &mut self,
        key: TabId,
        turn: &str,
        window: &Window,
        cx: &mut Cx,
    ) {
        let Some(request) = self.failed_side_request(key, turn, cx) else {
            return;
        };
        let tab = self.tabs[&key].read(cx);
        let row = self.summary(key, cx).unwrap();
        let control = &tab.history.as_ref().unwrap().control;
        let Some(target) = LocalTarget::message(&control.epoch, row, control.latest_turn.as_ref())
        else {
            return;
        };
        let session = row.id.clone();
        let result = self.composers.send(
            &tab.editor,
            &request.draft,
            Command::SendMessage {
                command_id: id(),
                session_id: session.clone(),
                text: request.draft.outgoing_text(),
            },
            false,
            Some(target),
            Some(turn),
        );
        self.tabs[&key].update(cx, |tab, cx| match result {
            Ok(edits::Submitted { token, checking }) => {
                if let Some(request) = self.branches.cards.sent.get_mut(&session) {
                    request.retry = Some(token.clone());
                }
                tab.sending = Some(token);
                tab.checking_delivery = checking;
                tab.fault = None;
                if !checking {
                    tab.jump_latest(window, cx);
                }
            }
            Err(error) => {
                tab.set_uncertain(self.composers.has_pending(&tab.editor));
                tab.fault = Some(error);
            }
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_side_retry_never_consumes_even_an_identical_new_draft() {
        let mut cards = Cards::default();
        let original = Draft {
            text: "> literal text".into(),
            comments: vec![edits::ReviewComment::Reply {
                quote: "A\nB".into(),
                comment: String::new(),
            }],
            ..Default::default()
        };
        let receipt = |id: &str, turn: &str| -> CommandReceipt {
            serde_json::from_value(serde_json::json!({
                "commandId": id, "accepted": true, "sessionId": "side", "turnId": turn
            }))
            .unwrap()
        };
        assert!(
            cards
                .settled(
                    "parent",
                    "side",
                    &receipt("first", "t1"),
                    original.clone(),
                    &original
                )
                .is_some()
        );
        // Replacing the draft with identical words still starts a new revision.
        cards.edited.insert("side".into());
        assert!(
            cards
                .settled(
                    "parent",
                    "side",
                    &receipt("typed", "t1"),
                    original.clone(),
                    &original
                )
                .is_none()
        );
        cards.sent.get_mut("side").unwrap().retry = Some("again".into());
        assert!(
            cards
                .settled(
                    "parent",
                    "side",
                    &receipt("again", "t2"),
                    original.clone(),
                    &original
                )
                .is_none()
        );
        assert_eq!(cards.sent["side"].turn, "t2");
        assert_eq!(cards.sent["side"].draft, original);
        assert!(
            cards
                .settled(
                    "parent",
                    "side",
                    &receipt("later", "t3"),
                    original,
                    &Draft::default()
                )
                .is_none()
        );
    }
}
