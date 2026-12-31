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

    pub(in crate::desktop) fn set_uncertain(&mut self, uncertain: bool, composers: &Composers) {
        self.uncertain = uncertain;
        self.checking_delivery = false;
        self.receipts = receipt_hints(uncertain, &self.editor, composers);
    }
}

impl Desktop {
    pub(in crate::desktop) fn can_change_context(&self, key: TabId, cx: &App) -> bool {
        let tab = self.tabs[&key].read(cx);
        tab.editor.loaded()
            && (!tab.uncertain
                || (!self.is_side(key, cx) && tab.receipts.independent_edit(&tab.draft)))
    }

    /// An explicit receipt check never dispatches the saved message. Stay on
    /// the ordinary lane so an earlier workspace check cannot race this read.
    pub(in crate::desktop) fn check_delivery(
        &mut self,
        key: TabId,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.closing()
            || self.state(cx).covered()
            || self.pages.is_expanded()
            || self.attachment_open(cx)
            || self.state(cx).popover.is_some()
            || !self.visible_conversation(key, cx)
            || !self.tab(key, cx).is_some_and(|tab| {
                tab.uncertain
                    && !tab.checking_delivery
                    && tab.sending.is_none()
                    && !tab.intake.busy()
                    && tab.archive.is_none()
            })
        {
            return;
        }
        if !self.persist(key, cx) {
            cx.notify();
            return;
        }
        let tab = self.tabs[&key].read(cx);
        let read = match self.composers.check_pending(&tab.editor) {
            Ok(pending) => pending,
            Err(error) => {
                self.tabs[&key].as_mut(cx).fault = Some(error);
                cx.notify();
                return;
            }
        };
        let target = tab.editor.clone();
        let token = read.token().to_owned();
        self.tabs[&key].update(cx, |tab, _| {
            tab.sending = Some(token.clone());
            tab.checking_delivery = true;
            tab.fault = None;
        });

        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let checked = read.wait(Duration::from_secs(10)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(_) = this.tab(key, cx).filter(|tab| {
                    tab.editor.same_editor(&target) && tab.sending.as_deref() == Some(&token)
                }) else {
                    return;
                };
                match checked.and_then(|proof| {
                    this.tabs[&key].update(cx, |tab, _| {
                        this.composers.finish_check(&mut tab.editor, proof)
                    })
                }) {
                    Ok(edits::CheckStatus::Received(receipt)) => {
                        // Route the proof by its real delivery ID after
                        // matching the separate check request above.
                        let delivery = receipt.receipt().command_id.clone();
                        this.tabs[&key].as_mut(cx).sending = Some(delivery.clone());
                        this.received(Purpose::Message, &delivery, Ok(receipt), window, cx)
                    }
                    Ok(edits::CheckStatus::Unclaimed { remaining }) => {
                        this.tabs[&key].update(cx, |tab, _| {
                            tab.sending = None;
                            tab.set_uncertain(remaining, &this.composers);
                        });

                        this.notices.show(
                            "The earlier message was not sent. Review your draft before sending."
                                .into(),
                            cx,
                        );
                    }
                    Err(error) => {
                        this.tabs[&key].update(cx, |tab, _| {
                            tab.sending = None;
                            tab.checking_delivery = false;
                            tab.fault = Some(error);
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
