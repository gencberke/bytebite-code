//! Read the outcome of a previous send without starting provider work.
use super::*;

/// Compute availability when delivery state changes, never on each frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::desktop) enum AttachmentCheck {
    Ready,
    Checking,
}

impl AttachmentCheck {
    pub(in crate::desktop) fn for_target(
        uncertain: bool,
        key: &str,
        store: &DraftStore,
    ) -> Option<Self> {
        (uncertain && store.attachment_to_check(key).is_ok()).then_some(Self::Ready)
    }
}

impl Tab {
    pub(in crate::desktop) fn set_uncertain(&mut self, uncertain: bool, store: &DraftStore) {
        self.uncertain = uncertain;
        self.attachment_check = AttachmentCheck::for_target(uncertain, &self.key(), store);
    }
}

impl Desktop {
    /// An explicit receipt check never dispatches the saved message. Stay on
    /// the ordinary lane so an earlier workspace check cannot race this read.
    pub(in crate::desktop) fn check_attachment_delivery(
        &mut self,
        key: TabId,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.closing()
            || self.covered()
            || self.pages.is_expanded()
            || self.attachment_open()
            || self.popover.is_some()
            || !self.visible_conversation(key)
            || self.is_side(key)
            || !self.tabs.get(&key).is_some_and(|tab| {
                tab.attachment_check == Some(AttachmentCheck::Ready)
                    && tab.sending.is_none()
                    && !tab.intake.busy()
                    && tab.archive.is_none()
            })
        {
            return;
        }
        if !self.persist(key) {
            cx.notify();
            return;
        }
        let target = self.tabs[&key].key();
        let pending = self.store.attachment_to_check(&target).and_then(|command| {
            let token = command.id().to_owned();
            self.dispatch
                .check_attachment(command)
                .map(|read| (token, read))
        });
        let tab = self.tabs.get_mut(&key).unwrap();
        let (token, read) = match pending {
            Ok(pending) => pending,
            Err(error) => {
                tab.fault = Some(error);
                cx.notify();
                return;
            }
        };
        tab.sending = Some(token.clone());
        tab.attachment_check = Some(AttachmentCheck::Checking);
        tab.fault = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let checked = read.wait(Duration::from_secs(10)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(tab) = this.tabs.get_mut(&key).filter(|tab| {
                    tab.key() == target && tab.sending.as_deref() == Some(&token)
                }) else { return };
                tab.attachment_check = Some(AttachmentCheck::Ready);
                match checked {
                    Ok(Some(receipt)) => this.received(&token, Ok(receipt), window, cx),
                    Ok(None) => {
                        tab.sending = None;
                        match this.store.release_unclaimed(&target, &token) {
                            Ok(remaining) => {
                                tab.set_uncertain(remaining, &this.store);
                                this.notice = Some("The earlier message was not sent. Review your draft before sending.".into());
                            }
                            Err(error) => tab.fault = Some(error),
                        }
                    }
                    Err(error) => {
                        tab.sending = None;
                        tab.fault = Some(error);
                    }
                }
                cx.notify();
            });
        }).detach();
    }
}
