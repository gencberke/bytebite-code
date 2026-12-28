//! Delivery lookup belongs to a grant, not the session currently displayed.
//! Neither a check nor a Stop can construct or replay a message.
use super::actions::{Outcome, check_delivery};
use super::*;

type Delivery = (DraftKey, String, bool);

pub(super) struct Deliveries {
    rows: Vec<Delivery>,
    reading: Option<(Delivery, SharedString)>,
}

impl PeerView {
    pub(super) fn stop_button(&self, cx: &Context<Self>) -> Option<Button> {
        let key = self.draft_key()?;
        let view = self.session.as_ref()?;
        let turn = view.control.latest_turn.as_ref()?;
        if self.archived
            || view.control.summary.archive.is_some()
            || turn.status != TurnStatus::Working
            || turn.session_id != key.session
            || self.selected.as_ref() != Some(&key.session)
        {
            return None;
        }
        let turn_id = turn.id.clone();
        Some(
            Button::new("stop")
                .small()
                .label(if self.stopping.is_some() {
                    "Stopping…"
                } else {
                    "Stop turn"
                })
                .disabled(self.stopping.is_some())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.stopping.is_some()
                        || this.disconnected
                        || this.archived
                        || !this.peer.permits(Scope::Operate)
                        || this.draft_key().is_none_or(|current| {
                            current.session != key.session
                                || current.peer != key.peer
                                || current.epoch != key.epoch
                        })
                        || !this
                            .session
                            .as_ref()
                            .and_then(|s| s.control.latest_turn.as_ref())
                            .is_some_and(|t| t.id == turn_id && t.status == TurnStatus::Working)
                    {
                        return;
                    }
                    let remote = this.remote.clone();
                    let key = key.clone();
                    let turn_id = turn_id.clone();
                    this.stop_notice = None;
                    this.stopping = Some(cx.spawn(async move |this, cx| {
                        let result = owned_read(async move {
                            remote.cursor(&key.peer).await.ok()?;
                            let current = remote
                                .control(&key.peer, &key.session, &key.epoch)
                                .await
                                .ok()?;
                            let latest = current.control.latest_turn.as_ref()?;
                            if current.control.epoch != key.epoch
                                || current.control.session_id != key.session
                                || latest.session_id != key.session
                                || current.control.summary.archive.is_some()
                                || latest.id != turn_id
                                || latest.status != TurnStatus::Working
                            {
                                return None;
                            }
                            remote
                                .agent(
                                    &key.peer,
                                    Call::Stop {
                                        session_id: key.session,
                                        turn_id,
                                    },
                                )
                                .await
                                .ok()
                        })
                        .await;
                        let _ = this.update(cx, |this, cx| {
                            this.stopping = None;
                            this.stop_notice =
                                Some(if matches!(result, Ok(Some(Reply::Accepted))) {
                                    "Stop requested."
                                } else {
                                    "Stop was not confirmed. Check the current turn."
                                });
                            this.reload(None, cx);
                            cx.notify();
                        });
                    }));
                    cx.notify();
                })),
        )
    }

    pub(super) fn load_deliveries(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if self.disconnected || !self.peer.permits(Scope::Operate) {
            return;
        }
        match self.remote.drafts.deliveries(&self.peer, &snapshot.epoch) {
            Ok(rows) => {
                self.deliveries = Some(Deliveries {
                    rows,
                    reading: None,
                })
            }
            Err(error) => self.notice = Some(error.into()),
        }
    }

    pub(super) fn set_aside(&mut self, key: &DraftKey, intent: &str, cx: &mut Context<Self>) {
        if !self.can_act()
            || !self
                .composer
                .as_ref()
                .is_some_and(|c| &c.key == key && c.draft.pending.as_deref() == Some(intent))
        {
            return;
        }
        match self.remote.drafts.set_aside(key, intent) {
            Ok(()) => {
                self.park_composer();
                self.notice=Some("Previous message saved in Deliveries. Check the host before sending the same request again.".into());
                self.load_deliveries();
            }
            Err(error) => self.notice = Some(error.into()),
        }
        cx.notify();
    }

    pub(super) fn delivery_panel(&self, deliveries: &Deliveries, cx: &Context<Self>) -> Div {
        let mut list = div()
            .id("delivery-list")
            .max_h(px(156.))
            .overflow_y_scroll()
            .px_3();
        let rows = &deliveries.rows;
        if rows.is_empty() {
            list = list.child(self.note("No messages awaiting confirmation."));
        }
        for (index, (key, intent, held)) in rows.iter().enumerate() {
            let title = self
                .snapshot
                .as_ref()
                .and_then(|s| s.sessions.iter().find(|r| r.id == key.session))
                .map_or(key.session.as_str(), |r| r.title.as_str());
            let kind = if key.starting {
                "New session"
            } else {
                "Message"
            };
            let label = format!(
                "{kind} · {title} · {}",
                intent.chars().take(8).collect::<String>()
            );
            let row = (key.clone(), intent.clone(), *held);
            let selected = deliveries.reading.as_ref().filter(|(open, _)| open == &row);
            let check = row.clone();
            list =
                list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .py_1()
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .when(*held, |row_view| {
                            let target = row.clone();
                            row_view.child(
                                Button::new(format!("review-{index}"))
                                    .small()
                                    .ghost()
                                    .label(if selected.is_some() {
                                        "Hide message"
                                    } else {
                                        "View message"
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.review_held(&target, cx)
                                    })),
                            )
                        })
                        .child(
                            Button::new(format!("receipt-{index}"))
                                .small()
                                .label("Check delivery")
                                .disabled(self.sending)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.lookup_delivery(check.clone(), cx)
                                })),
                        ),
                );
            if let Some((_, text)) = selected {
                if text.is_empty() {
                    list = list.child(self.note("This message only contains attachments."));
                } else {
                    let id = SharedString::from(format!("held-{}-{index}", self.visit));
                    list = list
                        .child(gpui_base::SelectableText::new(id, text.clone()).in_paint_order());
                }
                if self.retained.has_held_files(key, intent) {
                    list = list.child(
                        Button::new(format!("release-{index}"))
                            .small()
                            .ghost()
                            .label("Remove local attachment copies…")
                            .disabled(self.sending)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_release(row.clone(), window, cx);
                            })),
                    );
                }
            }
        }
        div().child(list)
    }

    fn held_visible(&self, row: &Delivery) -> bool {
        row.2
            && !self.disconnected
            && self.peer == row.0.peer
            && self.peer.permits(Scope::Operate)
            && self
                .snapshot
                .as_ref()
                .is_some_and(|s| s.epoch == row.0.epoch)
            && self
                .deliveries
                .as_ref()
                .is_some_and(|d| d.rows.contains(row))
    }

    fn review_held(&mut self, row: &Delivery, cx: &mut Context<Self>) {
        if !self.held_visible(row) {
            return;
        }
        let Some(panel) = self.deliveries.as_mut() else {
            return;
        };
        if !panel.reading.take().is_some_and(|(old, _)| old == *row) {
            match self.remote.drafts.held_text(&row.0, &row.1) {
                Ok(text) => panel.reading = Some((row.clone(), text.into())),
                Err(error) => self.notice = Some(error.into()),
            }
        }
        cx.notify();
    }

    fn confirm_release(&mut self, row: Delivery, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending || !self.held_visible(&row) || !self.retained.has_held_files(&row.0, &row.1)
        {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Remove local attachment copies?",
            Some("You will need to attach the files again if the message was refused. The original files, message and delivery record will stay intact."),
            &[PromptButton::cancel("Cancel"), PromptButton::new("Remove copies")],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(1) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                if this.sending
                    || !this.held_visible(&row)
                    || this.remote.drafts.held_text(&row.0, &row.1).is_err()
                {
                    return;
                }
                this.retained.release_held_files(&row.0, &row.1);
                cx.notify();
            });
        })
        .detach();
    }

    fn lookup_delivery(&mut self, row: (DraftKey, String, bool), cx: &mut Context<Self>) {
        if self.sending
            || self.disconnected
            || !self.peer.permits(Scope::Operate)
            || self.peer != row.0.peer
            || self
                .snapshot
                .as_ref()
                .is_none_or(|s| s.epoch != row.0.epoch)
            || !self
                .remote
                .drafts
                .deliveries(&self.peer, &row.0.epoch)
                .is_ok_and(|rows| rows.contains(&row))
        {
            return;
        }
        let (key, intent, held) = row;
        self.sending = true;
        let job = tokio::spawn(check_delivery(
            self.remote.clone(),
            key.clone(),
            intent.clone(),
        ));
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or(Outcome::Unknown);
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                if this.disconnected
                    || this.peer != key.peer
                    || this.snapshot.as_ref().is_none_or(|s| s.epoch != key.epoch)
                {
                    cx.notify();
                    return;
                }
                this.notice = Some(this.apply_delivery(&key, &intent, held, result).into());
                if this.deliveries.is_some() {
                    this.load_deliveries();
                }
                this.reload(None, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn apply_delivery(
        &mut self,
        key: &DraftKey,
        intent: &str,
        held: bool,
        result: Outcome,
    ) -> &'static str {
        let accepted = match result {
            Outcome::Accepted(_) => true,
            Outcome::Refused => false,
            _ => {
                return "Delivery remains uncertain or the receipt has expired. Check the host before sending the same request again.";
            }
        };
        if held
            && !accepted
            && (self.retained.has_unsaved(key)
                || self
                    .composer
                    .as_ref()
                    .is_some_and(|c| &c.key == key && c.unsaved.is_some()))
        {
            return "Save or finish the newer draft before restoring this message.";
        }
        let db = &self.remote.drafts;
        let settled = if held {
            db.settle_aside(key, intent, accepted)
        } else {
            db.settle(key, intent, accepted)
        };
        if let Err(error) = settled {
            return error;
        }
        if accepted {
            self.retained.accepted(key, intent);
            if self
                .composer
                .as_ref()
                .is_some_and(|c| &c.key == key && c.draft.pending.as_deref() == Some(intent))
            {
                self.composer = None;
            }
            "Delivery confirmed."
        } else {
            if self.composer.as_ref().is_some_and(|c| {
                &c.key == key && (held || c.draft.pending.as_deref() == Some(intent))
            }) {
                self.park_composer();
            }
            "Message was not delivered. Review the original draft before sending again."
        }
    }
}
