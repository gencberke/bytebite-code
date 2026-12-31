//! Read the outcome of a previous send without starting provider work.
use super::*;

/// Refresh only when the journal changes. Hints never authorize a command.
pub(in crate::desktop) fn receipt_hints(
    uncertain: bool,
    editor: &Editor,
    composers: &Composers,
) -> edits::ReceiptHints {
    if uncertain {
        composers.receipt_hints(editor).unwrap_or_default()
    } else {
        edits::ReceiptHints::default()
    }
}

impl Conversation {
    pub(in crate::desktop) fn latest_delivery_turn(&self) -> Option<&str> {
        let control = self.control()?;
        let turn = control.latest_turn.as_ref()?;
        (self.session.as_ref() == Some(&control.session_id)
            && turn.session_id == control.session_id)
            .then_some(turn.id.as_str())
    }

    pub(in crate::desktop) fn set_uncertain(&mut self, uncertain: bool) {
        self.uncertain = uncertain;
        self.checking_delivery = false;
        self.receipts = receipt_hints(uncertain, &self.editor, &self.composers);
    }

    /// An explicit receipt check never dispatches the saved message. Stay on
    /// the ordinary lane so an earlier workspace check cannot race this read.
    pub(in crate::desktop) fn check_delivery(&mut self, window: &mut Window, cx: &mut ViewCx) {
        let state = self.state(cx);
        if self.closing(cx)
            || state.covered()
            || state.attachment
            || state.popover.is_some()
            || self.pages.read(cx).is_expanded()
            || !self.visible_conversation(cx)
            || !self.uncertain
            || self.checking_delivery
            || self.sending.is_some()
            || self.intake.busy()
            || self.archive.is_some()
        {
            return;
        }
        if !self.persist(cx) {
            self.changed(cx);
            return;
        }
        let read = match self.composers.check_pending(&self.editor) {
            Ok(pending) => pending,
            Err(error) => {
                self.fail(error, cx);
                return;
            }
        };
        let target = self.editor.clone();
        let token = read.token().to_owned();
        self.sending = Some(token.clone());
        self.checking_delivery = true;
        self.fault = None;
        self.changed(cx);
        cx.spawn_in(window, async move |this, cx| {
            let checked = read.wait(Duration::from_secs(10)).await;
            let _ = this.update(cx, |this, cx| {
                if !this.editor.same_editor(&target) || this.sending.as_deref() != Some(&token) {
                    return;
                }
                match checked.and_then(|proof| this.composers.finish_check(&mut this.editor, proof))
                {
                    Ok(edits::CheckStatus::Received(receipt)) => {
                        // Route the proof by its real delivery ID after
                        // matching the separate check request above.
                        this.sending = Some(receipt.receipt().command_id.clone());
                        this.proof = Some(Ok(receipt));
                        cx.emit(Event::Checked);
                    }
                    Ok(edits::CheckStatus::Unclaimed { remaining }) => {
                        this.sending = None;
                        this.set_uncertain(remaining);
                        this.services.notices.show(
                            "The earlier message was not sent. Review your draft before sending."
                                .into(),
                            cx,
                        );
                    }
                    Err(error) => {
                        this.sending = None;
                        this.checking_delivery = false;
                        this.fault = Some(error);
                    }
                }
                this.changed(cx);
            });
        })
        .detach();
    }

    /// The receipt a check or fork confirmed, with the delivery it answers.
    pub(in crate::desktop) fn take_proof(
        &mut self,
    ) -> Option<(String, Result<crate::connection::CommandOutcome, String>)> {
        Some((self.sending.clone()?, self.proof.take()?))
    }
}
