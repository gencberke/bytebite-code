//! Local copies only. A missing active row can mean archive, deletion or
//! an incomplete scan. Never infer deletion or replay anything on the host.
use super::*;
use retention::{LocalItem, LocalWork};

#[derive(Default)]
pub(super) struct Review {
    missing: std::collections::HashSet<Uuid>,
    panel: Option<Panel>,
}

impl Review {
    pub(super) fn checking(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| p.checking.is_some())
    }

    pub(super) fn close(&mut self) {
        self.panel = None;
    }
}

struct Panel {
    id: Uuid,
    checking: Option<Task<()>>,
}

impl PeerView {
    // Reconcile only on overview changes, after any disappearing editor has
    // been parked. Typing or scrolling should never rescan the host list.
    pub(super) fn refresh_local_work(&mut self) {
        let review = &mut self.local_work;
        review.missing.clear();
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let mut rows = self.retained.local_items().peekable();
        if rows.peek().is_some() {
            let active: std::collections::HashSet<_> = snapshot
                .sessions
                .iter()
                .map(|row| row.id.as_str())
                .collect();
            review.missing.extend(
                rows.filter(|item| {
                    item.key.peer == self.peer
                        && item.key.epoch == snapshot.epoch
                        && !active.contains(item.key.session.as_str())
                })
                .map(|item| item.id),
            );
        }
        if review.missing.is_empty() {
            if review.checking() {
                self.notice = Some("The session list changed. Local work was kept.".into());
            }
            review.close();
        }
    }

    fn unavailable_work(&self) -> impl Iterator<Item = LocalItem<'_>> {
        self.retained.local_items().filter(|item| {
            self.local_work.missing.contains(&item.id)
                && (self.archived || self.selected.as_ref() != Some(&item.key.session))
                && self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.epoch == item.key.epoch)
                && item.key.peer == self.peer
        })
    }

    fn local_review_allowed(&self) -> bool {
        !self.disconnected
            && !self.reader_paused
            && self.window_visible
            && self.peer.manage()
            && self.remote.readable(&self.peer)
            && self.files.is_none()
            && self.terminal.is_none()
            && self.management.is_none()
            && self.import.is_none()
    }

    #[cfg(feature = "driver")]
    pub fn driver_local_files(&self) -> Option<usize> {
        self.local_work.panel.as_ref()?;
        if !self.local_review_allowed() {
            return None;
        }
        self.unavailable_work().find_map(|item| match item.work {
            LocalWork::Files(files) if self.selected.as_ref() == Some(&item.key.session) => {
                Some(files.len())
            }
            _ => None,
        })
    }

    pub(super) fn local_work_button(&self, cx: &Context<Self>) -> Option<Button> {
        if self.local_work.missing.is_empty()
            || !self.local_review_allowed()
            || self.unavailable_work().next().is_none()
        {
            return None;
        }
        Some(
            Button::new("local-work")
                .small()
                .ghost()
                .label(if self.local_work.checking() {
                    "Checking local draft…"
                } else {
                    "Local drafts"
                })
                .disabled(self.local_work.checking())
                .map(|button| {
                    #[cfg(feature = "driver")]
                    let button = button.children((cx.global::<ArchiveProbe>().0)(
                        &format!("local-work-{}", cx.entity_id()),
                        cx,
                    ));
                    button
                })
                .selected(self.local_work.panel.is_some())
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.local_work.checking() {
                        return;
                    }
                    if this.local_work.panel.take().is_none() && this.local_review_allowed() {
                        this.local_work.panel = Some(Panel {
                            id: Uuid::new_v4(),
                            checking: None,
                        });
                        this.deliveries = None;
                    }
                    cx.notify();
                })),
        )
    }

    pub(super) fn local_work_panel(&self, cx: &Context<Self>) -> Option<Div> {
        let panel = self.local_work.panel.as_ref()?;
        if !self.local_review_allowed() {
            return None;
        }
        let mut items = self.unavailable_work().peekable();
        items.peek()?;
        let mut list = div()
            .id("local-drafts")
            .max_h(px(156.))
            .overflow_y_scroll()
            .px_3()
            .child(self.note(
                "These sessions aren’t in the active list. Check Archived or reconnect before removing local work.",
            ));
        for item in items {
            let (title, action) = match item.work {
                LocalWork::Files(files) => {
                    let noun = if files.len() == 1 {
                        "local attachment"
                    } else {
                        "local attachments"
                    };
                    (format!("{} {noun}", files.len()), "Remove copies…")
                }
                LocalWork::Queue(_) => ("Local queue edit".to_owned(), "Discard edit…"),
            };
            let token = panel.id;
            let id = item.id;
            list = list
                .child(self.note(self.local_draft_label(item.key)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.note(title))
                        .child(
                            Button::new(format!("release-{id}"))
                                .small()
                                .ghost()
                                .label(action)
                                .disabled(
                                    panel.checking.is_some()
                                        || !self.can_close(cx)
                                        || self.loading.is_some(),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.review_local(token, id, window, cx)
                                })),
                        ),
                );
            if let LocalWork::Files(files) = item.work {
                list = list.child(
                    self.note(
                        files
                            .iter()
                            .map(|f| f.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    ),
                );
            }
            if let LocalWork::Queue(text) = item.work {
                let name = SharedString::from(format!("local-edit-{id}"));
                list =
                    list.child(gpui_base::SelectableText::new(name, text.clone()).in_paint_order());
            }
        }
        Some(div().child(list))
    }

    fn local_draft_label(&self, key: &DraftKey) -> String {
        let kind = if key.starting {
            "New session draft from"
        } else {
            "Session"
        };
        let source = self
            .session
            .as_ref()
            .filter(|view| {
                view.control.session_id == key.session && view.control.epoch == key.epoch
            })
            .map(|view| format!("{} ({})", view.control.summary.title, key.session))
            .unwrap_or_else(|| key.session.clone());
        format!("{} · {kind} {source}", self.label)
    }

    fn review_local(&mut self, token: Uuid, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if !self.local_review_allowed()
            || !self.can_close(cx)
            || self.loading.is_some()
            || !self
                .local_work
                .panel
                .as_ref()
                .is_some_and(|p| p.id == token && p.checking.is_none())
        {
            return;
        }
        let Some(item) = self.unavailable_work().find(|item| item.id == id) else {
            return;
        };
        let key = item.key.clone();
        let (title, action, effect, success) = match item.work {
            LocalWork::Files(_) => (
                "Remove local attachment copies?",
                "Remove copies",
                "These may be the only copies. Draft text, delivery records and original files are unchanged. You’ll need to attach the files again.",
                "Local attachment copies removed.",
            ),
            LocalWork::Queue(_) => (
                "Discard this local queue edit?",
                "Discard edit",
                "Your edited text will be lost. The host queue won’t change.",
                "Local queue edit discarded.",
            ),
        };
        let mut detail = format!("{}\n{effect}", self.local_draft_label(&key));
        if let LocalWork::Files(files) = item.work {
            // Keep the native prompt usable with a full batch of long names.
            for file in files.iter().take(3) {
                detail.push('\n');
                detail.push_str(&file.name);
            }
            if files.len() > 3 {
                detail.push_str(&format!("\nand {} more files", files.len() - 3));
            }
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            title,
            Some(&detail),
            &[PromptButton::cancel("Cancel"), PromptButton::new(action)],
            cx,
        );
        let remote = self.remote.clone();
        let label = self.label.clone();
        let visit = self.visit.clone();
        let task = cx.spawn(async move |this, cx| {
            let confirmed = answer.await == Ok(1);
            let checked = if confirmed {
                let (client, draft, name) = (remote.clone(), key.clone(), label.clone());
                owned_read(async move {
                    tokio::time::timeout(Duration::from_secs(8), client.inactive_session(&draft, &name))
                        .await.ok().flatten()
                }).await.ok().flatten()
            } else {
                None
            };
            let _ = this.update(cx, |this, cx| {
                let Some(panel) = this.local_work.panel.as_mut().filter(|p| p.id == token) else {
                    return;
                };
                panel.checking = None;
                cx.notify();
                if !confirmed {
                    return;
                }
                let current = this.visit == visit
                    && this.label == label
                    && this.local_review_allowed()
                    && this.can_close(cx)
                    && this.loading.is_none()
                    && this.snapshot.as_ref().is_some_and(|s| {
                        checked.is_some_and(|seq| seq >= s.sequence)
                    })
                    && this.unavailable_work().any(|i| i.id == id && *i.key == key);
                let grants = remote.grant_changes();
                let directory = grants.borrow();
                let removed = current
                    && directory.as_ref().is_some_and(|d| d.lists(&key.peer))
                    && this.retained.remove_local(&key, id);
                drop(directory);
                if !removed {
                    this.notice = Some(if checked.is_some() {
                        "The session or draft changed. Nothing was removed. Review it again."
                    } else {
                        "Couldn’t verify this draft. Check the connection and session, then review it again."
                    }.into());
                } else {
                    this.notice = Some(success.into());
                    this.local_work.missing.remove(&id);
                    if this.unavailable_work().next().is_none() {
                        this.local_work.close();
                    }
                }
            });
        });
        if let Some(panel) = &mut self.local_work.panel {
            panel.checking = Some(task);
        }
        cx.notify();
    }
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::{
        DraftKey, Palette, Panel, PeerView, Remote, Retained, Uuid, attachments::Attachment,
        retention,
    };
    use gpui::AppContext;

    #[gpui::test]
    fn cancel_or_a_hidden_window_preserves_the_only_local_copy(cx: &mut gpui::TestAppContext) {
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
                session: "source".into(),
                starting: true,
            };
            let cx = cx.add_empty_window();
            let view = cx.update(|window, cx| cx.new(|cx| {
                let mut view = PeerView::new(remote, peer, "Remote".into(), Palette::new(false, false), Retained::default(), Default::default(), cx);
                view.lease = None;
                view.snapshot = Some(serde_json::from_value(serde_json::json!({
                    "epoch":"store", "sequence":42, "providerUpdates":{"checksEnabled":false,"entries":[]},
                    "projects":[], "sessions":[]
                })).unwrap());
                view.ensure_composer(&key, window, cx).unwrap();
                let composer = view.composer.as_mut().unwrap();
                composer.draft.attachment_set = Some("batch".into());
                composer.attachments.adopt(vec![Attachment {name: "only.txt".into(), bytes: vec![7,8,9].into()}]).unwrap();
                view.park_composer();
                view.refresh_local_work();
                view
            }));
            for hide in [false, true] {
                cx.update(|window, cx| {
                    view.update(cx, |view, cx| {
                        let item = view.unavailable_work().next().unwrap().id;
                        let token = Uuid::new_v4();
                        view.local_work.panel = Some(Panel {
                            id: token,
                            checking: None,
                        });
                        view.review_local(token, item, window, cx);
                    })
                });
                let (_, detail) = cx.cx.pending_prompt().unwrap();
                assert!(detail.contains("only.txt") && detail.contains(&key.session));
                if hide {
                    cx.update(|_, cx| {
                        view.update(cx, |view, cx| view.set_window_visible(false, cx))
                    });
                    cx.run_until_parked();
                    cx.cx.simulate_prompt_answer("Remove copies");
                } else {
                    cx.cx.simulate_prompt_answer("Cancel");
                }
                cx.run_until_parked();
                cx.update(|_, cx| {
                    assert_eq!(view.read(cx).retained.usage(), (1, 3));
                    assert!(!view.read(cx).local_work.checking());
                });
            }
        });
    }
}
