//! Freeze the visible response before any asynchronous work. The host owns
//! branch creation and the original session remains untouched.
use super::*;
pub(super) use crate::remote::branch::Recovery;
use crate::remote::branch::{Outcome, Point, eligible};

fn inline_point(status: TurnStatus, boundary: bool, latest: bool) -> bool {
    status == TurnStatus::Completed && (boundary || latest)
}

fn header_point<'a>(
    latest: Option<(&'a str, TurnStatus)>,
    earlier: Option<&'a str>,
) -> Option<&'a str> {
    match latest {
        Some((id, TurnStatus::Completed)) => Some(id),
        _ => earlier,
    }
    .filter(|id| !id.is_empty())
}

impl PeerView {
    fn fork_point(&self, index: Option<usize>) -> Option<Point> {
        let view = self.session.as_ref()?;
        let key = self.draft_key()?;
        if !self.peer.can_fork()
            || self.disconnected
            || self.archived
            || key.starting
            || self.files.is_some()
            || self.terminal.is_some()
            || self.items.is_some()
            || self.chunk.is_some()
            || self.snapshot.as_ref()?.epoch != key.epoch
            || self.selected.as_ref() != Some(&key.session)
            || !eligible(view)
        {
            return None;
        }
        let latest = view.control.latest_turn.as_ref();
        let turn = match index {
            None => header_point(
                latest.map(|t| (t.id.as_str(), t.status)),
                view.control.summary.earlier_fork_point.as_deref(),
            )?,
            Some(i) => {
                let page = self.page.as_ref()?;
                let t = page.entries.get(i)?;
                if page.session_id != key.session
                    || page.epoch != key.epoch
                    || t.session_id != key.session
                    || t.id.is_empty()
                    || !inline_point(
                        t.status,
                        t.has_native_boundary == Some(true)
                            || t.native_boundary.as_ref().is_some_and(|s| !s.is_empty()),
                        latest.is_some_and(|last| {
                            last.id == t.id && last.status == TurnStatus::Completed
                        }),
                    )
                {
                    return None;
                }
                &t.id
            }
        };
        Some(Point {
            key,
            turn: turn.to_owned(),
            revision: view.revision.clone(),
        })
    }

    pub(super) fn fork_button(&self, index: Option<usize>, cx: &Context<Self>) -> Option<Button> {
        if self.fork_recovery.is_some() {
            return None;
        }
        let point = self.fork_point(index)?;
        let id = index.map_or_else(|| "fork-session".into(), |i| format!("fork-response-{i}"));
        Some(
            Button::new(id)
                .small()
                .ghost()
                .label(if index.is_some() {
                    "Fork from response"
                } else {
                    "Fork"
                })
                .disabled(!self.management_ready())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.fork_recovery.is_none()
                        && this.management_ready()
                        && this.fork_point(index).as_ref() == Some(&point)
                    {
                        this.create_fork(point.clone(), cx);
                    }
                })),
        )
    }

    fn recovery_visible(&self, expected: &Recovery) -> bool {
        self.fork_recovery.as_ref() == Some(expected)
            && self.draft_key().as_ref() == Some(expected.key())
            && self.peer.can_fork()
            && !self.disconnected
            && !self.archived
            && self.selected.as_ref() == Some(&expected.key().session)
            && self
                .snapshot
                .as_ref()
                .is_some_and(|s| s.epoch == expected.key().epoch)
            && self.files.is_none()
            && self.terminal.is_none()
    }

    pub(super) fn fork_recovery_panel(&self, cx: &Context<Self>) -> Option<Div> {
        let saved = self
            .fork_recovery
            .as_ref()
            .filter(|r| self.recovery_visible(r))?;
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(self.palette.border);
        let mut actions = div().flex().flex_wrap().gap_2();
        let disabled = !self.management_ready();
        let close = saved.clone();
        if saved.confirming {
            let warning = "The fork may already exist on the host. Closing this local request removes the link to its receipt. Choosing Fork again could create a duplicate.";
            panel = panel.child(self.note(warning).text_color(self.palette.warning));
            actions = actions.child(
                Button::new("close-local-fork")
                    .small()
                    .label("Close local request")
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.management_ready() || !this.recovery_visible(&close) {
                            return;
                        }
                        match close.close_local(&this.remote) {
                            Ok(()) => {
                                this.fork_recovery = None;
                                let message = "Local request closed. No host changes were made. Choose Fork separately to create another branch.";
                                this.notice = Some(message.into());
                            }
                            Err(error) => this.notice = Some(error.into()),
                        }
                        cx.notify();
                    })),
            );
        } else {
            let message = "The host accepted this fork, but its session could not be opened. Check the session named by the receipt or keep the saved request for later.";
            panel = panel.child(self.note(message));
            let retry = saved.clone();
            actions = actions
                .child(
                    Button::new("check-fork-child")
                        .small()
                        .label("Check existing fork")
                        .disabled(disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.management_ready() || !this.recovery_visible(&retry) {
                                return;
                            }
                            let remote = this.remote.clone();
                            let check = retry.clone();
                            this.await_fork(
                                retry.key().clone(),
                                tokio::spawn(check.check(remote)),
                                cx,
                            );
                        })),
                )
                .child(
                    Button::new("review-close-fork")
                        .small()
                        .ghost()
                        .label("Close request…")
                        .disabled(disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.management_ready()
                                && this.recovery_visible(&close)
                                && let Some(saved) = &mut this.fork_recovery
                            {
                                saved.confirming = true;
                                cx.notify();
                            }
                        })),
                );
        }
        let keep = saved.clone();
        actions = actions.child(
            Button::new("keep-fork")
                .small()
                .ghost()
                .label("Keep request")
                .disabled(self.sending)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.sending && this.recovery_visible(&keep) {
                        this.fork_recovery = None;
                        this.notice = Some(
                            "Request saved. Choose Fork on the same response to check it later."
                                .into(),
                        );
                        cx.notify();
                    }
                })),
        );
        Some(panel.child(actions))
    }

    fn create_fork(&mut self, point: Point, cx: &mut Context<Self>) {
        let remote = self.remote.clone();
        let key = point.key.clone();
        self.await_fork(
            key,
            tokio::spawn(async move { point.create(remote).await }),
            cx,
        );
    }

    fn await_fork(
        &mut self,
        key: DraftKey,
        job: tokio::task::JoinHandle<Outcome>,
        cx: &mut Context<Self>,
    ) {
        let visit = self.visit.clone();
        self.sending = true;
        self.notice = Some("Checking fork on the host…".into());
        cx.spawn(async move |this, cx| {
            let outcome = job.await.unwrap_or(Outcome::Unconfirmed);
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                if !this.disconnected
                    && this.visit == visit
                    && this.draft_key().as_ref() == Some(&key)
                {
                    this.finish_fork(outcome, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_fork(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        // Keep the ticket if this visit ended while the host was replying.
        // A later explicit click can then recover the very same child.
        self.fork_recovery = None;
        self.notice = match outcome {
            Outcome::Unavailable(recovery) => {
                self.fork_recovery = Some(recovery);
                None
            }
            Outcome::Confirmed(confirmation) => match confirmation.publish() {
                Err(_) => {
                    Some("Could not save the fork result. Check the same response again.".into())
                }
                Ok(Some(id)) => {
                    if self.stopping.is_some()
                        || self.files.is_some()
                        || self.terminal.is_some()
                        || !self.claim_session(&id, cx)
                    {
                        Some("Fork confirmed. Open it from the session list.".into())
                    } else {
                        self.clear_reader(cx);
                        self.selected = Some(id);
                        self.search = None;
                        self.stop_notice = None;
                        None
                    }
                }
                Ok(None) => Some(
                    "The host declined this fork. Review the current session and response.".into(),
                ),
            },
            Outcome::Unconfirmed => Some(
                "Fork unconfirmed. Choose Fork on the same response to check the original request."
                    .into(),
            ),
            Outcome::Changed => {
                Some("Session or access changed. Review the response before forking.".into())
            }
            Outcome::Storage(message) => Some(message.into()),
        };
        self.reload(None, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{TurnStatus::*, header_point, inline_point};
    #[test]
    fn only_completed_responses_with_a_known_fork_point_are_offered() {
        assert!(inline_point(Completed, false, true));
        assert!(inline_point(Completed, true, false));
        assert!(!inline_point(Completed, false, false));
        assert!(!inline_point(Interrupted, true, true));
        assert_eq!(
            header_point(Some(("new", Completed)), Some("old")),
            Some("new")
        );
        assert_eq!(
            header_point(Some(("new", Failed)), Some("old")),
            Some("old")
        );
        assert_eq!(header_point(Some(("new", Working)), None), None);
    }
}
