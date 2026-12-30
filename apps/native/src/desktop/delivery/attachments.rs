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
        editor: &Editor,
        composers: &Composers,
    ) -> Option<Self> {
        (uncertain && composers.can_check_files(editor)).then_some(Self::Ready)
    }
}

impl Tab {
    pub(in crate::desktop) fn set_uncertain(&mut self, uncertain: bool, composers: &Composers) {
        self.uncertain = uncertain;
        self.attachment_check = AttachmentCheck::for_target(uncertain, &self.editor, composers);
    }
}

impl Desktop {
    /// An explicit receipt check never dispatches the saved message. Stay on
    /// the ordinary lane so an earlier workspace check cannot race this read.
    pub(in crate::desktop) fn check_delivery(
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
            || !self.tabs.get(&key).is_some_and(|tab| {
                tab.uncertain
                    && tab.attachment_check != Some(AttachmentCheck::Checking)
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
        let target = self.tabs[&key].editor.clone();
        if self.tabs[&key].attachment_check.is_none() {
            let tab = self.tabs.get_mut(&key).unwrap();
            match self.composers.check_latest(&target) {
                Ok(token) => {
                    tab.sending = Some(token);
                    tab.fault = None;
                }
                Err(error) => tab.fault = Some(error),
            }
            cx.notify();
            return;
        }
        let pending = self.composers.check_files(&target);
        let tab = self.tabs.get_mut(&key).unwrap();
        let read = match pending {
            Ok(pending) => pending,
            Err(error) => {
                tab.fault = Some(error);
                cx.notify();
                return;
            }
        };
        let token = read.token().to_owned();
        tab.sending = Some(token.clone());
        tab.attachment_check = Some(AttachmentCheck::Checking);
        tab.fault = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let checked = read.wait(Duration::from_secs(10)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(tab) = this.tabs.get_mut(&key).filter(|tab| {
                    tab.editor.same_editor(&target) && tab.sending.as_deref() == Some(&token)
                }) else {
                    return;
                };
                tab.attachment_check = Some(AttachmentCheck::Ready);
                match checked.and_then(|proof| this.composers.files_checked(&target, proof)) {
                    Ok(edits::AttachmentStatus::Received(receipt)) => {
                        this.received(&token, Ok(receipt), window, cx)
                    }
                    Ok(edits::AttachmentStatus::Unclaimed { remaining }) => {
                        tab.sending = None;
                        tab.set_uncertain(remaining, &this.composers);
                        this.notice = Some(
                            "The earlier message was not sent. Review your draft before sending."
                                .into(),
                        );
                    }
                    Err(error) => {
                        tab.sending = None;
                        tab.fault = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
