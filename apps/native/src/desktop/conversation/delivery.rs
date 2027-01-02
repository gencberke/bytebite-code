//! Send one saved draft and settle its own receipt. The window decides only
//! where a first message leads.
use super::*;
use crate::connection::CommandOutcome;
use bytebite_code_native_client::workspace_access::LocalTarget;
use edits::Mode;

/// Only a proven acceptance can replace editor text. Leave the original
/// send pending until its marked input has committed or been cancelled.
pub(in crate::desktop) struct Deferred {
    pub(in crate::desktop) outcome: CommandOutcome,
    pub(in crate::desktop) blocked: TabId,
    _events: gpui::Subscription,
    _changed: gpui::Subscription,
    _released: gpui::Subscription,
}

impl Conversation {
    fn proposal(&self, mode: Mode, cx: &App) -> Result<Command, String> {
        let destination = if let Some(session) = self.session.as_deref() {
            let summary = self
                .services
                .model
                .read(cx)
                .session(session)
                .ok_or("This session is unavailable.")?;
            if self.opening.is_some() || self.history.is_none() {
                return Err("Wait for the session to finish opening.".into());
            }
            let active = self.active_turn();
            edits::Destination::Session {
                summary,
                active,
                stopping_turn_id: active.and_then(|turn| {
                    self.services
                        .submissions
                        .read(cx)
                        .stops
                        .stopping_turn_id(session, turn)
                }),
            }
        } else {
            edits::Destination::New
        };
        self.services.model.read(cx).propose_message(
            id(),
            &self.draft,
            mode,
            destination,
            &self.draft_files,
        )
    }

    /// Whether the window and this composer allow a send right now.
    pub(in crate::desktop) fn ready_to_send(&self, window: &mut Window, cx: &mut ViewCx) -> bool {
        let state = self.state(cx);
        let submissions = self.services.submissions.read(cx);
        if !submissions.online
            || submissions.closing()
            || state.attachment
            || state.covered()
            || state.popover.is_some()
            || self.composer_read_only(cx)
            || self.pages.read(cx).is_expanded()
            || !self.visible_conversation(cx)
            || self.archive.is_some()
            || self.sending.is_some()
            || self.input.read(cx).is_composing()
            || self.modal_blocks_input(window, cx)
        {
            return false;
        }
        if self.send_block(cx).is_some() {
            self.changed(cx);
            return false;
        }
        true
    }

    pub(in crate::desktop) fn send_draft(
        &mut self,
        alternate: bool,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        if self.intake.busy() {
            self.wait_for_intake(alternate, cx);
            return;
        }
        if !self.persist(cx) {
            self.changed(cx);
            return;
        }
        let editor = self.editor.clone();
        if self.uncertain && self.receipts.is_empty() {
            // A failed hint read must not offer a fresh action in place of a
            // receipt check. Refresh and let the user see the current choice.
            self.set_uncertain(self.composers.has_pending(&editor));
            self.fault = Some("Check the previous delivery before sending.".into());
            self.changed(cx);
            return;
        }
        let (action, alternate) = self.delivery_keys(cx).select(alternate);
        let retry = if self.uncertain {
            match self
                .composers
                .earlier_message(&editor, action.mode, self.latest_delivery_turn())
            {
                Ok(retry) if retry.is_some() == action.checking => retry,
                Ok(_) => {
                    self.set_uncertain(self.composers.has_pending(&editor));
                    self.fault = Some("Delivery changed. Review the draft and try again.".into());
                    self.changed(cx);
                    return;
                }
                Err(error) => {
                    self.fault = Some(error);
                    self.changed(cx);
                    return;
                }
            }
        } else {
            None
        };
        if self.pending_branch.is_some() && retry.is_none() {
            if let Err(error) = self.proposal(action.mode, cx) {
                self.fault = Some(error);
                self.changed(cx);
                return;
            }
            cx.emit(Event::BranchThenSend);
            return;
        }
        let result = (|| {
            let prior = retry.is_some();
            let command = match retry {
                Some(command) => command,
                None => self.proposal(action.mode, cx)?,
            };
            if let Some(session) = self.session.as_deref()
                && let Some(turn) = self.active_turn()
                && let Some(stopping) = self
                    .services
                    .submissions
                    .read(cx)
                    .stops
                    .stopping_turn_id(session, turn)
                && !bytebite_code_native::submissions::stops::can_submit(
                    &command, session, &stopping,
                )
            {
                return Err("Wait for Stop to finish before retrying the earlier message.".into());
            }
            if prior {
                return self.composers.check_earlier(
                    &editor,
                    action.mode,
                    self.latest_delivery_turn(),
                    command.id(),
                );
            }
            let observed = if let Some(session) = self.session.as_deref() {
                let row = self
                    .services
                    .model
                    .read(cx)
                    .session(session)
                    .ok_or("This session is unavailable.")?;
                let control = self
                    .control()
                    .filter(|c| {
                        c.epoch == self.services.model.read(cx).snapshot.epoch
                            && c.session_id == session
                    })
                    .ok_or("Check the latest turn before sending.")?;
                Some(
                    LocalTarget::message(&control.epoch, row, control.latest_turn.as_ref())
                        .ok_or("The session changed. Review the latest turn before sending.")?,
                )
            } else {
                None
            };
            self.composers.send(
                &editor,
                &self.draft,
                command,
                alternate,
                observed,
                self.latest_delivery_turn(),
            )
        })();
        match result {
            Ok(edits::Submitted { token, checking }) => {
                self.supersede_retry();
                self.checking_delivery = checking;
                self.sending = Some(token);
                self.fault = None;
                // A fresh proposal uses the selected mode for both plain and
                // attached messages. A saved attempt only checks its receipt.
                if !checking && action.mode != Mode::Queue {
                    self.jump_latest(window, cx);
                }
                cx.emit(Event::FocusInput);
            }
            Err(error) => {
                self.set_uncertain(self.composers.has_pending(&editor));
                self.fault = Some(error);
            }
        }
        self.changed(cx);
    }

    pub(in crate::desktop) fn interrupt(&self, expected: &str, cx: &mut ViewCx) -> Option<String> {
        let turn = self.active_turn().filter(|turn| turn.id == expected)?;
        let token = self.services.submissions.update(cx, |submissions, cx| {
            let epoch = self.services.model.read(cx).snapshot.epoch.clone();
            submissions.interrupt(turn, &epoch, cx)
        });
        self.changed(cx);
        token
    }

    /// Settle what belongs to this conversation. Return what may move a draft.
    pub(in crate::desktop) fn message_received(
        &mut self,
        token: &str,
        outcome: Result<CommandOutcome, String>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Result<CommandOutcome, String>> {
        if self.retry_receipt(token, outcome.as_ref().ok()) {
            self.changed(cx);
            return None;
        }
        match outcome {
            Ok(proof) if proof.awaiting_fork() => {
                self.wait_for_fork(token, proof, window, cx).err().map(Err)
            }
            result => Some(result),
        }
    }

    // Subscriptions exist only while a receipt waits. Cancellation may
    // notify without Change. Defer until any committed Change has reached
    // the draft, then resolve the destination again in case it moved.
    pub(in crate::desktop) fn defer_delivery(
        &mut self,
        blocked: TabId,
        input: &Entity<TextareaState>,
        outcome: CommandOutcome,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        fn resume(window: &mut Window, cx: &mut ViewCx) {
            cx.defer_in(window, |_, _, cx| cx.emit(Event::ResumeDelivery));
        }
        let events = cx.subscribe_in(input, window, |_, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change | InputEvent::Blur) {
                resume(window, cx);
            }
        });
        let changed = cx.observe_in(input, window, |_, input, window, cx| {
            if !input.read(cx).is_composing() {
                resume(window, cx);
            }
        });
        let released = cx.observe_release_in(input, window, |_, _, window, cx| resume(window, cx));
        self.deferred_delivery = Some(Box::new(Deferred {
            outcome,
            blocked,
            _events: events,
            _changed: changed,
            _released: released,
        }));
    }

    /// Continue from the saved draft that remains after this receipt.
    pub(in crate::desktop) fn install_delivery(
        &mut self,
        next: edits::Opened,
        receipt: &CommandReceipt,
        keep_draft: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        self.editor = next.editor;
        self.set_uncertain(next.uncertain);
        if !receipt.accepted {
            let refused = receipt.error.clone();
            self.fault = Some(refused.unwrap_or_else(|| "Your message was not accepted.".into()));
            return;
        }
        self.fault = None;
        if keep_draft {
            return;
        }
        if self.draft.text != next.draft.text {
            self.input.update(cx, |input, cx| {
                input.set_value(navigation::editor_text(&next.draft.text), window, cx)
            });
        }
        self.draft = next.draft;
        self.draft_files
            .retain(|id, _| self.draft.attachment_ids.contains(id));
    }
}
