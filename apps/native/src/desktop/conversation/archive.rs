//! Archive reads share the bounded history and cursor machinery, never the
//! live composer, requests, attachment loaders or rich embedded reply hosts.
use super::*;

impl Desktop {
    pub(super) fn archive_timeline(&self, key: TabId, cx: &Cx) -> Div {
        let tab = &self.tabs[&key];
        let p = transcript(self.palette);
        let weak = cx.weak_entity();
        let mut body = column().size_full().min_w_0().overflow_hidden();
        if let Some(history) = &tab.history {
            if history.turns.is_empty() {
                body = body.child(fill().child(caption("No messages yet.", p)));
            } else {
                body = body.child(
                    list(tab.list.clone(), move |index, _, cx| {
                        weak.update(cx, |this, cx| this.archive_turn(key, index, cx))
                            .ok()
                            .flatten()
                            .unwrap_or_else(|| div().into_any_element())
                    })
                    .w_full()
                    .flex_1()
                    .min_h_0(),
                );
            }
        } else {
            body = body.child(fill().flex().items_center().justify_center().child(caption(
                if tab.opening.is_some() {
                    "Opening session…"
                } else {
                    "Could not open this archive."
                },
                p,
            )));
        }
        if let Some(error) = &tab.fault {
            body = body.child(caption(error.clone(), p).text_color(p.danger).p_3());
        }
        let generation = tab.generation;
        let mut bar = row()
            .w_full()
            .gap_2()
            .p_3()
            .child(caption("This session is archived. Restore it before sending.", p).flex_1());
        if tab.archive_restore.is_some() {
            bar = bar.child(caption("Restoring…", p));
        } else if self.online && tab.opening.is_none() {
            if tab.history.is_some() {
                bar = bar.child(button(
                    format!("restore-archive-{key}"),
                    "Restore",
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.covered()
                            || !this.online
                            || this.closing()
                            || !this.visible_tabs().any(|k| k == key)
                        {
                            return;
                        }
                        let Some(tab) = this.tabs.get(&key).filter(|t| {
                            t.generation == generation
                                && t.opening.is_none()
                                && t.archive_restore.is_none()
                        }) else {
                            return;
                        };
                        let (Some(archive), Some(history)) = (&tab.archive, &tab.history) else {
                            return;
                        };
                        if history.control.session_id != archive.session_id
                            || history.control.epoch != this.model.snapshot.epoch
                            || history
                                .control
                                .summary
                                .archive
                                .is_none_or(|a| a.archived_at_ms != archive.archived_at_ms)
                        {
                            return;
                        }
                        let token = id();
                        let command = Command::RestoreSession {
                            command_id: token.clone(),
                            session_id: archive.session_id.clone(),
                        };
                        if this.send(command, cx) {
                            let tab = this.tabs.get_mut(&key).unwrap();
                            tab.archive_restore = Some(token);
                            tab.fault = None;
                        }
                    },
                ));
            } else {
                bar = bar.child(button(
                    format!("retry-archive-{key}"),
                    "Retry",
                    p,
                    cx,
                    move |this, w, cx| {
                        if this
                            .tabs
                            .get(&key)
                            .is_some_and(|t| t.archive.is_some() && t.generation == generation)
                        {
                            this.load(key, None, w, cx)
                        }
                    },
                ));
            }
        }
        body.child(bar)
    }

    fn archive_turn(&self, key: TabId, index: usize, cx: &Cx) -> Option<AnyElement> {
        let tab = self.tabs.get(&key)?;
        let row_id = &tab.archive.as_ref()?.session_id;
        let history = tab.history.as_ref()?;
        let turn = history
            .turns
            .get(index)
            .filter(|t| &t.session_id == row_id)?;
        let p = transcript(self.palette);
        let mut body = column()
            .w_full()
            .max_w(px(COLUMN))
            .gap_3()
            .p_3()
            .text_size(px(p.chat_size))
            .line_height(relative(1.6));
        if index == 0 && history.before.is_some() {
            body = body.child(button(
                format!("archive-older-{key}"),
                "Load earlier messages",
                p,
                cx,
                move |this, w, cx| this.older(key, w, cx),
            ));
        }
        if let Some(day) = line::day_label(history, index) {
            body = body.child(caption(day, p));
        }
        let items = history
            .items
            .get(&turn.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let user = turn
            .user_message
            .as_ref()
            .map(|first| items.iter().find(|r| r.id == first.id).unwrap_or(first))
            .or_else(|| items.iter().find(|r| r.kind == ItemKind::UserMessage));
        let reply = answer(turn, items);
        let view = SessionViewPreferences::from_setting(self.model.setting("sessionView"));
        let fold = disclosure(key, &turn.id);
        let expanded = tab.expanded.contains(&fold);
        let text = |item: &HistoryItem, label: String| {
            let mut block = column().gap_1().child(caption(label, p));
            if !item.text.preview.is_empty() {
                let name = SharedString::from(format!("archive-{key}-{}", item.id));
                block = block.child(
                    gpui_base::SelectableText::new(name, item.text.preview.clone())
                        .in_paint_order(),
                );
            }
            if let Some(attachments) = &item.attachments
                && !attachments.is_empty()
            {
                block = block.child(caption(format!("Attachments: {}", attachments.len()), p));
            }
            if !item.text.complete {
                block = block.child(self.more_text(key, &item.text, cx));
            }
            block
        };
        if let Some(user) = user {
            body = body.child(text(
                user,
                format!("You · {}", timestamp(user.created_at_ms)),
            ))
        }
        let work = items.iter().filter(|item| {
            item.child_item_id.is_none()
                && !user.is_some_and(|r| r.id == item.id)
                && !reply.is_some_and(|r| r.id == item.id)
                && !(item.kind == ItemKind::Reasoning && view.reasoning == ReasoningDetail::Hidden)
        });
        if work.clone().next().is_some() || history.item_before.contains_key(&turn.id) {
            body = body.child(
                button(
                    format!("archive-work-{key}-{}", turn.id),
                    if expanded {
                        "Hide activity"
                    } else {
                        "Show activity"
                    },
                    p,
                    cx,
                    move |this, _, cx| this.fold(key, &fold, cx),
                )
                .self_start(),
            );
            if expanded {
                if let Some(cursor) = history.item_before.get(&turn.id).cloned() {
                    let turn_id = turn.id.clone();
                    body = body.child(button(
                        format!("archived-items-{key}-{turn_id}"),
                        "Load earlier activity",
                        p,
                        cx,
                        move |this, w, cx| {
                            this.older_items(key, turn_id.clone(), cursor.clone(), w, cx)
                        },
                    ));
                }
                for item in work {
                    body = body.child(text(
                        item,
                        format!("Activity · {}", timestamp(item.created_at_ms)),
                    ))
                }
            }
        }
        if let Some(reply) = reply {
            body = body.child(text(
                reply,
                format!("Assistant · {}", timestamp(reply.created_at_ms)),
            ))
        }
        if let Some(err) = &turn.error {
            body = body.child(caption(err.preview.clone(), p).text_color(p.danger))
        }
        Some(
            row()
                .w_full()
                .justify_center()
                .child(body)
                .into_any_element(),
        )
    }
}
