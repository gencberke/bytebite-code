//! Freeze the visible response before any asynchronous work. The host owns
//! branch creation and the original session remains untouched.
use super::*;
use crate::remote::ForkTicket;
use bytebite_code_contracts::RemoteSessionAction;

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

fn eligible(view: &SessionView) -> bool {
    let row = &view.control.summary;
    row.archive.is_none()
        && row.delegated_by.is_none()
        && row.remote_fork.as_ref().is_some_and(|f| f.available)
        && view.template.is_some()
        && !view.revision.is_empty()
}

#[derive(Clone, PartialEq)]
struct Point {
    key: DraftKey,
    turn: String,
    revision: String,
}

fn matches_child(source: &str, turn: &str, child: &str, lineage: Option<(&str, &str)>) -> bool {
    !child.trim().is_empty() && child != source && lineage == Some((source, turn))
}

// Only an accepted receipt with the exact intent and a distinct child
// permits the local recovery choice. No branch deletion is inferred.
#[derive(Clone, PartialEq)]
pub(super) struct Recovery {
    key: DraftKey,
    turn: String,
    ticket: ForkTicket,
    child: String,
    confirming: bool,
}

impl Recovery {
    fn accepted(
        point: &Point,
        ticket: ForkTicket,
        receipt: &bytebite_code_contracts::CommandReceipt,
    ) -> Option<Self> {
        let id = receipt.session_id.as_ref()?;
        if !receipt.accepted
            || receipt.command_id != ticket.intent
            || id.trim().is_empty()
            || id == &point.key.session
        {
            return None;
        }
        Some(Self {
            key: point.key.clone(),
            turn: point.turn.clone(),
            ticket,
            child: id.clone(),
            confirming: false,
        })
    }

    // Re-check only the destination named by the matching receipt. In
    // particular this does not reserve another ticket or send SessionAction.
    async fn check(mut self, remote: Remote) -> Outcome {
        self.confirming = false;
        let key = &self.key;
        if !key.peer.can_fork() || remote.cursor(&key.peer).await.is_err() {
            return Outcome::Unconfirmed;
        }
        let Ok(child) = remote.control(&key.peer, &self.child, &key.epoch).await else {
            if remote.cursor(&key.peer).await.is_err() {
                return Outcome::Unconfirmed;
            }
            return Outcome::Unavailable(self);
        };
        let lineage = child
            .control
            .summary
            .fork
            .as_ref()
            .map(|f| (f.source_id.as_str(), f.turn_id.as_str()));
        if !matches_child(&key.session, &self.turn, &self.child, lineage) {
            return Outcome::Unconfirmed;
        }
        Outcome::Confirmed(self.ticket, Some(self.child))
    }
}

enum Outcome {
    Confirmed(ForkTicket, Option<String>),
    Unavailable(Recovery),
    Unconfirmed,
    Changed,
    Storage(&'static str),
}

impl Point {
    async fn create(&self, remote: Remote) -> Outcome {
        let key = &self.key;
        let peer = &key.peer;
        if !peer.can_fork() || remote.cursor(peer).await.is_err() {
            return Outcome::Changed;
        }
        let Ok(view) = remote.control(peer, &key.session, &key.epoch).await else {
            return Outcome::Changed;
        };
        if !eligible(&view) || view.revision != self.revision {
            return Outcome::Changed;
        }
        // On explicit retry, use the exact saved revision even if a new
        // epoch was reviewed. A fresh revision would create a different call.
        let ticket = match remote.drafts.reserve_fork(key, &self.turn, &self.revision) {
            Ok(ticket) => ticket,
            Err(error) => return Outcome::Storage(error),
        };
        let call = Call::SessionAction {
            session_id: key.session.clone(),
            intent_id: ticket.intent.clone(),
            action: RemoteSessionAction::Fork {
                revision: ticket.revision.clone(),
                turn_id: Some(self.turn.clone()),
            },
        };
        let Ok(Reply::SessionAction { receipt }) = remote.agent(peer, call).await else {
            return Outcome::Unconfirmed;
        };
        if !receipt.accepted
            && receipt.command_id == ticket.intent
            && receipt.session_id.as_deref() == Some(key.session.as_str())
        {
            return Outcome::Confirmed(ticket, None);
        }
        let Some(recovery) = Recovery::accepted(self, ticket, &receipt) else {
            return Outcome::Unconfirmed;
        };
        recovery.check(remote).await
    }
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
            && self.draft_key().as_ref() == Some(&expected.key)
            && self.peer.can_fork()
            && !self.disconnected
            && !self.archived
            && self.selected.as_ref() == Some(&expected.key.session)
            && self
                .snapshot
                .as_ref()
                .is_some_and(|s| s.epoch == expected.key.epoch)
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
                        match this.remote.drafts.finish_fork(&close.key, &close.turn, &close.ticket) {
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
                                retry.key.clone(),
                                retry.turn.clone(),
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
        let turn = point.turn.clone();
        self.await_fork(
            key,
            turn,
            tokio::spawn(async move { point.create(remote).await }),
            cx,
        );
    }

    fn await_fork(
        &mut self,
        key: DraftKey,
        turn: String,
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
                    this.finish_fork(&key, &turn, outcome, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_fork(
        &mut self,
        key: &DraftKey,
        turn: &str,
        outcome: Outcome,
        cx: &mut Context<Self>,
    ) {
        // Keep the ticket if this visit ended while the host was replying.
        // A later explicit click can then recover the very same child.
        self.fork_recovery = None;
        self.notice = match outcome {
            Outcome::Unavailable(recovery) => {
                self.fork_recovery = Some(recovery);
                None
            }
            Outcome::Confirmed(ticket, child) => {
                if self.remote.drafts.finish_fork(key, turn, &ticket).is_err() {
                    Some("Could not save the fork result. Check the same response again.".into())
                } else if let Some(id) = child {
                    if self.stopping.is_some() || self.files.is_some() || self.terminal.is_some() {
                        Some("Fork confirmed. Open it from the session list.".into())
                    } else {
                        self.clear_reader(cx);
                        self.selected = Some(id);
                        self.search = None;
                        self.stop_notice = None;
                        None
                    }
                } else {
                    Some(
                        "The host declined this fork. Review the current session and response."
                            .into(),
                    )
                }
            }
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
    use super::{TurnStatus::*, header_point, inline_point, matches_child};
    #[test]
    fn local_recovery_requires_an_accepted_matching_receipt_with_a_distinct_child() {
        use super::{DraftKey, ForkTicket, Point, Recovery};
        let point = Point {
            key: DraftKey::test_key(),
            turn: "response".into(),
            revision: "current".into(),
        };
        let ticket = ForkTicket {
            intent: "first".into(),
            revision: "original".into(),
        };
        let mut receipt = bytebite_code_contracts::CommandReceipt {
            command_id: "first".into(),
            session_id: Some("child".into()),
            accepted: true,
            project_id: None,
            provider_profile_id: None,
            turn_id: None,
            error: None,
            archive_blocker: None,
        };
        let recover = |r: &bytebite_code_contracts::CommandReceipt| {
            Recovery::accepted(&point, ticket.clone(), r)
        };
        let saved = recover(&receipt).unwrap();
        assert_eq!(saved.turn, point.turn);
        assert_eq!(saved.ticket.revision, "original");
        assert!(!saved.confirming);
        receipt.accepted = false;
        assert!(recover(&receipt).is_none());
        receipt.accepted = true;
        receipt.command_id = "wrong".into();
        assert!(recover(&receipt).is_none());
        receipt.command_id = "first".into();
        for child in [None, Some(String::new()), Some(point.key.session.clone())] {
            receipt.session_id = child;
            assert!(recover(&receipt).is_none());
        }
    }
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
    #[test]
    fn a_receipt_without_the_reviewed_lineage_cannot_open_a_branch() {
        assert!(matches_child("s", "t", "child", Some(("s", "t"))));
        for pair in [None, Some(("s", "other")), Some(("other", "t"))] {
            assert!(!matches_child("s", "t", "child", pair));
        }
        assert!(!matches_child("s", "t", "s", Some(("s", "t"))));
    }
}
