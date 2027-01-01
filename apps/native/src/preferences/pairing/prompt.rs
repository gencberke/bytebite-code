//! One window-owned prompt, independent of the Settings page and its client
//! status reads. Only an active request needs a countdown.
use super::{incoming::Review, *};
use gpui_component::{WindowExt, dialog::DialogId};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Notify, watch};

pub(in crate::preferences) struct Incoming {
    pub(super) requests: watch::Receiver<Vec<RemotePairRequest>>,
    pub(super) review: Option<Review>,
    postponed: Vec<RemotePairRequest>,
    failure: Option<String>,
    dialog: Option<(DialogId, EntityId)>,
    interrupted_until: Option<u64>,
    wake: Arc<Notify>,
    _returns: [Subscription; 2],
    _watch: Task<()>,
}

impl Incoming {
    pub(in crate::preferences) fn watch(
        requests: watch::Receiver<Vec<RemotePairRequest>>,
        window: &mut Window,
        cx: &mut Context<Preferences>,
    ) -> Self {
        let mut changes = requests.clone();
        let wake = Arc::new(Notify::new());
        let event = wake.clone();
        let activation = wake.clone();
        let activation = cx.observe_window_activation(window, move |_, _, _| {
            activation.notify_one();
        });
        // A display can wake behind an app that stayed active.
        let shown = wake.clone();
        let shown = cx.observe_window_visibility(window, move |_, _, _, _| {
            shown.notify_one();
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                changes.borrow_and_update();
                let Ok(counting) = this.update_in(cx, |this, window, cx| {
                    this.sync_incoming(window, cx)
                }) else { break };
                tokio::select! {
                    result = changes.changed() => if result.is_err() { break },
                    _ = event.notified() => {},
                    _ = async { cx.background_executor().timer(Duration::from_secs(1)).await }, if counting => {},
                }
            }
        });
        Self {
            requests,
            review: None,
            failure: None,
            dialog: None,
            interrupted_until: None,
            postponed: Vec::new(),
            wake,
            _returns: [activation, shown],
            _watch: task,
        }
    }

    pub(in crate::preferences) fn finish(&mut self, failure: Option<String>) {
        self.failure = failure;
        self.wake.notify_one();
    }

    fn postpone(&mut self) {
        if let Some(review) = self.review.take() {
            self.postponed.push(review.request);
        }
        self.dialog = None;
        self.interrupted_until = None;
        self.failure = None;
        self.wake.notify_one();
    }
}

fn next_request<'a>(
    pending: &'a [RemotePairRequest],
    postponed: &[RemotePairRequest],
) -> Option<&'a RemotePairRequest> {
    pending
        .iter()
        .find(|r| remaining(r) > 0 && !postponed.contains(r))
}

impl Preferences {
    /// The isolated driver can substitute only the pending list. It never
    /// installs a host key, a route or permission to dispatch work.
    #[cfg(feature = "driver")]
    pub fn driver_pairing_feed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> watch::Sender<Vec<RemotePairRequest>> {
        let (send, receive) = watch::channel(Vec::new());
        self.incoming = Incoming::watch(receive, window, cx);
        send
    }

    #[cfg(feature = "driver")]
    pub fn driver_pairing_sample(&self) -> Option<u8> {
        let request = &self.incoming.review.as_ref()?.request;
        (request.host_id == "driver-host")
            .then(|| {
                request
                    .request_id
                    .strip_prefix("driver-request-")?
                    .parse()
                    .ok()
            })
            .flatten()
    }

    pub(super) fn can_review_request(&self) -> bool {
        !self.account.busy()
            && !self.account.locked()
            && !(self.visible && self.onboarding && self.setup_read_only)
    }

    pub(super) fn dismiss_incoming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.incoming.dialog {
            self.incoming.postpone();
            window.close_dialog_by_id(id, cx);
            cx.notify();
        }
    }

    fn sync_incoming(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let watched = window.is_window_active() && window.is_visible();
        let incoming = &mut self.incoming;
        incoming.postponed.retain(|r| remaining(r) > 0);
        if let Some(review) = &incoming.review {
            if review.current(&incoming.requests.borrow()) {
                if watched {
                    cx.notify();
                }
                return watched;
            }
            incoming.interrupted_until = incoming
                .review
                .take()
                .map(|review| review.request.expires_at_ms);
            if let Some((id, _)) = incoming.dialog.take() {
                window.close_dialog_by_id(id, cx);
            }
        }
        if incoming.dialog.is_some() {
            return false;
        }
        let next = next_request(&incoming.requests.borrow(), &incoming.postponed).cloned();
        if incoming.failure.is_none() && next.is_none() {
            return false;
        }
        // Preserve an unrelated prompt and its focus. A return to the window
        // wakes the watcher without polling a hidden window.
        if !watched {
            return false;
        }
        if window.has_active_prompt() || window.has_active_dialog(cx) || !self.can_review_request()
        {
            return true;
        }
        if self.incoming.failure.is_none() {
            self.incoming.review = next.as_ref().map(Review::new);
        }
        let replaced = self
            .incoming
            .interrupted_until
            .take()
            .is_some_and(|expires| {
                expires.saturating_add(1000) > chrono::Utc::now().timestamp_millis().max(0) as u64
            });
        let owner = cx.entity();
        let content = cx.new(|cx| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            Prompt {
                owner: owner.downgrade(),
                opened: Instant::now(),
                replaced,
            }
        });
        let weak = owner.downgrade();
        let prompt = content.entity_id();
        // The dialog normally focuses its first enabled control, which can
        // be Close while consent is locked. Give each request a neutral
        // reading position so an in-flight Enter cannot activate a button.
        let initial = cx.focus_handle().tab_stop(true);
        let reading = initial.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let weak = weak.clone();
            let height = (window.viewport_size().height - px(112.)).max(px(96.));
            dialog
                .centered()
                .w(px(512.))
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if this
                            .incoming
                            .dialog
                            .is_some_and(|(_, current)| current == prompt)
                        {
                            this.incoming.postpone();
                            cx.notify();
                        }
                    });
                })
                .child(
                    div()
                        .id("pairing-content")
                        .track_focus(&reading)
                        .aria_label("Connection request")
                        .max_h(height)
                        .child(content.clone())
                        .overflow_y_scrollbar(),
                )
        });
        self.incoming.dialog = Some((id, prompt));
        initial.focus(window, cx);
        self.incoming.review.is_some()
    }

    pub(super) fn deferred_requests(
        &self,
        mut page: Div,
        status: &Status,
        cx: &Context<Self>,
    ) -> Div {
        for request in &self.incoming.postponed {
            if remaining(request) == 0
                || !status.host.pending.contains(request)
                || !self.incoming.requests.borrow().contains(request)
            {
                continue;
            }
            let target = request.clone();
            let review = decision_button(
                format!("review-{}", request.request_id),
                "Review",
                cx,
                move |this, cx| {
                    if this
                        .pairing_status()
                        .is_some_and(|s| s.host.pending.contains(&target))
                        && this.incoming.requests.borrow().contains(&target)
                        && remaining(&target) > 0
                    {
                        this.incoming.postponed.retain(|r| r != &target);
                        this.incoming.wake.notify_one();
                        cx.notify();
                    }
                },
            )
            .disabled(self.account.busy());
            page = page.child(self.card(cx).child(self.row(
                format!("{} wants to use this computer", request.label),
                &format!("Expires in {}s", remaining(request)),
                review,
                cx,
            )));
        }
        page
    }
}

struct Prompt {
    owner: WeakEntity<Preferences>,
    opened: Instant,
    replaced: bool,
}

impl Render for Prompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prompt = cx.entity_id();
        self.owner
            .update(cx, |this, cx| {
                if !this
                    .incoming
                    .dialog
                    .is_some_and(|(_, current)| current == prompt)
                {
                    return div();
                }
                let mut body = div()
                    .text_color(Palette::current(cx).foreground)
                    .text_size(px(Palette::current(cx).ui_size));
                if let Some(message) = &this.incoming.failure {
                    return body
                        .child(this.heading("Check the connection request", cx))
                        .child(this.error(message.clone(), cx))
                        .child(button(
                            "acknowledge-pairing",
                            "OK",
                            cx,
                            |this, window, cx| {
                                this.dismiss_incoming(window, cx);
                            },
                        ));
                }
                if let Some(review) = &this.incoming.review {
                    if self.replaced {
                        body = body.child(
                            this.note("The previous request ended. Compare the number again.", cx),
                        );
                    }
                    // A click already in motion when another device replaces
                    // the prompt must not authorize (or deny) the new request.
                    let ready = self.opened.elapsed() >= Duration::from_millis(500);
                    return body.child(this.approve_card(review, ready, cx));
                }
                body
            })
            .unwrap_or_else(|_| div())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn postponing_one_request_exposes_the_next_without_hiding_changed_requests() {
        let mut first = RemotePairRequest {
            request_id: "phone".into(),
            host_id: "host".into(),
            client_id: "client".into(),
            label: "Phone".into(),
            scopes: vec![Scope::Read],
            digits: "12345678".into(),
            expires_at_ms: u64::MAX,
        };
        let later = vec![first.clone()];
        let second = RemotePairRequest {
            request_id: "tablet".into(),
            ..first.clone()
        };
        let expired = RemotePairRequest {
            expires_at_ms: 0,
            ..first.clone()
        };
        let list = vec![expired, first.clone(), second.clone()];
        assert_eq!(next_request(&list, &later), Some(&second));
        assert_eq!(next_request(&list[..2], &later), None);
        first.scopes.push(Scope::Operate);
        assert_eq!(
            next_request(std::slice::from_ref(&first), &later),
            Some(&first)
        );
    }
}
