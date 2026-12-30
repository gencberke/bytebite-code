//! A sole reader can review the whole grant. Siblings settle only their own Sessions.
//! Neither a check nor a Stop can construct or replay a message.
use super::*;
use crate::remote::delivery::{Completion, Outcome};

type Delivery = (DraftKey, String, bool);

pub(super) struct Deliveries {
    id: Uuid,
    hidden: bool,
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
                        let result =
                            owned_read(async move { remote.stop_peer_turn(&key, &turn_id).await })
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

    // Only positive ownership is safe while split. A sibling can own files
    // and a newer failed save even when its current editor shows another Session.
    fn delivery_sessions(&self) -> Option<Vec<String>> {
        self.sibling_epoch().map(|epoch| {
            self.retained
                .protected_sessions(&self.peer, epoch, self.selected.as_deref())
        })
    }

    fn owns_delivery(&self, key: &DraftKey) -> bool {
        !self.disconnected
            && self.peer == key.peer
            && self.peer.permits(Scope::Operate)
            && self.remote.readable(&self.peer)
            && self.snapshot.as_ref().is_some_and(|s| s.epoch == key.epoch)
            && self.sibling_epoch().is_none_or(|epoch| epoch == key.epoch)
            && self
                .delivery_sessions()
                .is_none_or(|ids| ids.contains(&key.session))
    }

    fn current_row(&self, id: Uuid, row: &Delivery) -> bool {
        self.window_visible
            && !self.reader_paused
            && self
                .deliveries
                .as_ref()
                .is_some_and(|d| d.id == id && d.rows.contains(row))
            && self.owns_delivery(&row.0)
    }

    pub(super) fn load_deliveries(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if self.disconnected
            || !self.peer.permits(Scope::Operate)
            || !self.remote.readable(&self.peer)
            || self
                .sibling_epoch()
                .is_some_and(|epoch| epoch != snapshot.epoch)
        {
            return;
        }
        match self.remote.deliveries(&self.peer, &snapshot.epoch) {
            Ok(mut rows) => {
                let count = rows.len();
                if let Some(ids) = self.delivery_sessions() {
                    rows.retain(|(key, _, _)| ids.contains(&key.session));
                }
                self.deliveries = Some(Deliveries {
                    id: Uuid::new_v4(),
                    hidden: rows.len() != count,
                    rows,
                    reading: None,
                })
            }
            Err(error) => self.notice = Some(error.into()),
        }
    }

    pub(super) fn set_aside(&mut self, key: &DraftKey, intent: &str, cx: &mut Context<Self>) {
        if !self.can_act()
            || !self.owns_delivery(key)
            || !self
                .composer
                .as_ref()
                .is_some_and(|c| &c.key == key && c.draft.pending.as_deref() == Some(intent))
        {
            return;
        }
        match self.remote.set_aside(key, intent) {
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
        let panel_id = deliveries.id;
        if deliveries.hidden {
            list = list.child(self.note("Some deliveries are in other sessions. Check the other tab or close it to review all deliveries."));
        } else if rows.is_empty() {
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
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .when(*held, |row_view| {
                        let target = row.clone();
                        row_view.child(
                            Button::new(format!("review-{panel_id}-{index}"))
                                .small()
                                .ghost()
                                .label(if selected.is_some() {
                                    "Hide message"
                                } else {
                                    "View message"
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.review_held(panel_id, &target, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new(format!("receipt-{panel_id}-{index}"))
                            .small()
                            .label("Check delivery")
                            .disabled(self.sending)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.lookup_delivery(panel_id, check.clone(), cx)
                            })),
                    ),
            );
            if let Some((_, text)) = selected {
                if text.is_empty() {
                    list = list.child(self.note("This message only contains attachments."));
                } else {
                    let id = SharedString::from(format!("held-{panel_id}-{index}"));
                    list = list
                        .child(gpui_base::SelectableText::new(id, text.clone()).in_paint_order());
                }
                if self.retained.has_held_files(key, intent) {
                    list = list.child(
                        Button::new(format!("release-{panel_id}-{index}"))
                            .small()
                            .ghost()
                            .label("Remove local attachment copies…")
                            .disabled(self.sending)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_release(panel_id, row.clone(), window, cx);
                            })),
                    );
                }
            }
        }
        div().child(list)
    }

    fn review_held(&mut self, id: Uuid, row: &Delivery, cx: &mut Context<Self>) {
        if !row.2 || !self.current_row(id, row) {
            return;
        }
        let Some(panel) = self.deliveries.as_mut() else {
            return;
        };
        panel.id = Uuid::new_v4();
        if !panel.reading.take().is_some_and(|(old, _)| old == *row) {
            match self.remote.held_message(&row.0, &row.1) {
                Ok(text) => panel.reading = Some((row.clone(), text.into())),
                Err(error) => self.notice = Some(error.into()),
            }
        }
        cx.notify();
    }

    fn can_release(&self, id: Uuid, row: &Delivery) -> bool {
        row.2
            && !self.sending
            && self.current_row(id, row)
            && self
                .deliveries
                .as_ref()
                .and_then(|p| p.reading.as_ref())
                .is_some_and(|(open, _)| open == row)
            && self.retained.has_held_files(&row.0, &row.1)
    }

    fn confirm_release(
        &mut self,
        id: Uuid,
        row: Delivery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_release(id, &row) {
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
                if !this.can_release(id, &row) || this.remote.held_message(&row.0, &row.1).is_err()
                {
                    return;
                }
                this.retained.release_held_files(&row.0, &row.1);
                cx.notify();
            });
        })
        .detach();
    }

    fn lookup_delivery(&mut self, id: Uuid, row: Delivery, cx: &mut Context<Self>) {
        if self.sending || !self.current_row(id, &row) {
            return;
        }
        let (key, intent, held) = row;
        let Ok(action) = self.remote.check_delivery(&key, &intent, held) else {
            return;
        };
        self.sending = true;
        let visit = self.visit.clone();
        let epoch = self.sibling_epoch().map(str::to_owned);
        // The client may close an unseen intent on an explicit check. Its
        // durable address does not include a store epoch. Fence both sides
        // of that operation when two readers have pinned the same store.
        let shared = epoch.as_ref().map(|_| {
            (
                self.remote.clone(),
                self.peer.clone(),
                self.label.clone(),
                key.epoch.clone(),
            )
        });
        let job = tokio::spawn(async move {
            let Some((remote, peer, label, expected)) = shared else {
                return Some(action.run().await);
            };
            let current = || async {
                tokio::time::timeout(Duration::from_secs(8), remote.visit_epoch(&peer, &label))
                    .await
                    .is_ok_and(|result| result.as_ref() == Ok(&expected))
            };
            if !current().await {
                return None;
            }
            let completion = action.run().await;
            current().await.then_some(completion)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                if this.visit != visit
                    || this.sibling_epoch() != epoch.as_deref()
                    || !this.owns_delivery(&key)
                {
                    if !this.disconnected {
                        this.notice = Some(
                            "Delivery remains unconfirmed. Check it in the original session."
                                .into(),
                        );
                        this.reload(None, cx);
                    }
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
        result: Option<Completion>,
    ) -> &'static str {
        let uncertain = "Delivery remains uncertain or the receipt has expired. Check the host before sending the same request again.";
        let Some(result) = result else {
            return uncertain;
        };
        let accepted = match result.outcome() {
            Outcome::Accepted(_) => true,
            Outcome::Refused => false,
            _ => return uncertain,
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
        if let Err(error) = result.publish() {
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

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::{DraftKey, Palette, PeerView, Remote, Retained, attachments, retention};
    use crate::remote::Draft;
    use gpui::{AppContext, Context, TestAppContext};

    #[gpui::test]
    fn split_review_follows_the_held_batch_and_invalidates_the_original_panel(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_component::init);
        Remote::with_local_account(|remote| {
            let mut status =
                retention::tests::status("account", "host", "grant", &["read", "operate"]);
            status.client.origin = Some("server".into());
            status.client.connections[0].features = Some(vec!["sessionControls".into()]);
            remote.test_reader_directory(&status.client);
            let peer = status.devices().pop().unwrap().peer.unwrap();
            let key = DraftKey {
                peer: peer.clone(),
                epoch: "store".into(),
                session: "b".into(),
                starting: false,
            };
            let draft = Draft {
                text: "keep this".into(),
                attachment_set: Some("batch".into()),
                ..Default::default()
            };
            let file = attachments::Attachment {
                name: "only.txt".into(),
                bytes: vec![7].into(),
            };
            remote.edit_composer(&key, &draft).unwrap();
            let pending = remote
                .prepare_message(&key, "review", &draft, std::slice::from_ref(&file), false)
                .unwrap();
            let intent = pending.intent().unwrap().to_owned();
            drop(pending); // Leave the reserved row in place without dispatching.
            let cx = cx.add_empty_window();
            let budget = attachments::WindowBudget::default();
            cx.update(|window, cx| {
                let reader = |cx: &mut Context<PeerView>| {
                    let mut view = PeerView::new(remote.clone(), peer.clone(), "Remote".into(),
                        Palette::new(false, false), Retained::default(), budget.clone(), cx);
                    view.lease = None;
                    view.snapshot = Some(serde_json::from_value(serde_json::json!({
                        "epoch":"store","sequence":42,"providerUpdates":{"checksEnabled":false,"entries":[]},
                        "projects":[], "sessions":[]
                    })).unwrap());
                    view
                };
                let a = cx.new(reader);
                let b = cx.new(reader);
                let row = (key.clone(), intent.clone(), true);
                let reviewed = a.update(cx, |a, cx| {
                    a.selected = Some("b".into());
                    a.ensure_composer(&key, window, cx).unwrap();
                    a.composer.as_mut().unwrap().attachments.adopt(vec![file]).unwrap();
                    remote.set_aside(&key, &intent).unwrap();
                    a.park_composer();
                    a.selected = Some("a".into());
                    a.load_deliveries();
                    let panel = a.deliveries.as_ref().unwrap().id;
                    a.review_held(panel, &row, cx);
                    let reviewed = a.deliveries.as_ref().unwrap().id;
                    assert!(a.can_release(reviewed, &row));
                    a.sending = true;
                    reviewed
                });
                b.update(cx, |view,cx| {
                    view.selected = Some("b".into());
                    assert!(!view.share_with(&a, None, cx));
                    a.update(cx, |v,_| v.sending = false);
                    view.snapshot.as_mut().unwrap().epoch = "replacement".into();
                    assert!(!view.share_with(&a, None, cx));
                    view.snapshot.as_mut().unwrap().epoch = "store".into();
                    assert!(view.share_with(&a, None, cx));
                    assert!(!view.claim_session("a", cx));
                });
                a.update(cx, |view, cx| {
                    assert!(!view.can_release(reviewed, &row));
                    assert!(!view.claim_session("b", cx));
                    view.load_deliveries();
                    assert!(view.deliveries.as_ref().unwrap().rows.is_empty());
                    assert!(!view.owns_delivery(&key));
                    view.sending = true;
                });
                let mut parked = retention::Parked::default();
                b.update(cx, |view, cx| {
                    view.load_deliveries();
                    let panel = view.deliveries.as_ref().unwrap().id;
                    view.review_held(panel, &row, cx);
                    assert!(view.can_release(view.deliveries.as_ref().unwrap().id, &row));
                    assert!(!view.park_into(&mut parked, Some(&a), cx));
                    a.update(cx, |v,_| v.sending = false);
                });
                let next = cx.new(reader);
                next.update(cx, |view, cx| {
                    // A stale row cannot detach the current reader. A valid
                    // third Session can replace it and return the held file.
                    view.selected = Some("a".into());
                    assert!(!view.share_with(&a, Some((&b, &mut parked)), cx));
                    assert!(b.read(cx).owns_delivery(&key));
                    assert!(b.read(cx).retained.has_held_files(&key, &intent));
                    view.selected = Some("c".into());
                    assert!(view.share_with(&a, Some((&b, &mut parked)), cx));
                    assert!(a.read(cx).owns_delivery(&key));
                    assert!(view.park_into(&mut parked, Some(&a), cx));
                });
                assert!(parked.is_empty());
                a.update(cx, |view, _| {
                    assert!(view.sibling_epoch().is_none());
                    assert!(view.retained.has_held_files(&key, &intent));
                    view.load_deliveries();
                    assert!(view.deliveries.as_ref().unwrap().rows.as_slice() == std::slice::from_ref(&row));
                    assert!(!view.can_release(reviewed, &row));
                });
                assert_eq!(remote.held_message(&key, &intent).unwrap(), draft.text);
            });
            // Let canceled reader leases release their database handles.
            cx.run_until_parked();
        });
    }
}
