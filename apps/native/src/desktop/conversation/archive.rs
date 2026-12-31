//! Archive reads share the bounded history and cursor machinery, never the
//! live composer, request controls, attachment loaders or rich embedded reply hosts.
use super::*;

impl Conversation {
    pub(super) fn archive_timeline(&self, cx: &ViewCx) -> Div {
        let key = self.key;

        let p = transcript(Palette::current(cx));
        let weak = cx.weak_entity();
        let mut body = column().size_full().min_w_0().overflow_hidden();
        if let Some(history) = &self.history {
            if history.turns.is_empty() {
                body = body.child(fill().child(caption("No messages yet.", p)));
            } else {
                body = body.child(
                    list(self.list.clone(), move |index, window, cx| {
                        weak.update(cx, |this, cx| this.archive_turn(index, window, cx))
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
                if self.opening.is_some() {
                    "Opening session…"
                } else {
                    "Could not open this archive."
                },
                p,
            )));
        }
        if let Some(error) = &self.fault {
            body = body.child(caption(error.clone(), p).text_color(p.danger).p_3());
        }
        let generation = self.generation;
        let mut bar = row().w_full().gap_2();
        if self.archive_restore.is_some()
            || self
                .session
                .as_deref()
                .is_some_and(|session| self.local_archive.read(cx).restoring(session))
        {
            bar = bar.child(caption("Restoring…", p));
        } else if self.services.submissions.read(cx).online && self.opening.is_none() {
            if self.history.is_some() {
                let restore = action(
                    format!("restore-archive-{key}"),
                    "Restore",
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.state(cx).covered()
                            || !this.services.submissions.read(cx).online
                            || this.closing(cx)
                            || !this.visible_conversation(cx)
                        {
                            return;
                        }
                        if !(this.generation == generation
                            && this.opening.is_none()
                            && this.archive_restore.is_none())
                        {
                            return;
                        }
                        let (Some(archive), Some(history)) = (&this.archive, &this.history) else {
                            return;
                        };
                        if this
                            .local_archive
                            .read(cx)
                            .restoring(&archive.details.session_id)
                            || archive.epoch != this.services.model.read(cx).snapshot.epoch
                            || history.control.session_id != archive.details.session_id
                            || history.control.epoch != this.services.model.read(cx).snapshot.epoch
                            || history
                                .control
                                .summary
                                .archive
                                .is_none_or(|a| a.archived_at_ms != archive.details.archived_at_ms)
                        {
                            return;
                        }
                        let token = id();
                        let session = archive.details.session_id.clone();
                        let command = Command::RestoreSession {
                            command_id: token.clone(),
                            session_id: session.clone(),
                        };
                        if this.services.submissions.send_observed(
                            Purpose::TranscriptRestore,
                            command,
                            Some(archive.restore_target()),
                            cx,
                        ) {
                            this.local_archive.update(cx, |archive, cx| {
                                archive.track_external_restore(token.clone(), &session, cx)
                            });
                            this.archive_restore = Some(token);
                            this.fault = None;
                            cx.emit(Event::Focus);
                        }
                    },
                )
                .px(px(9.))
                .text_size(px(p.ui_size))
                .child(mark("archive", 16., p.muted))
                .child("Restore");
                #[cfg(feature = "driver")]
                let restore = restore.relative().child(acceptance::control_target(
                    key,
                    acceptance::Control::Archive(acceptance::ArchiveControl::Restore),
                ));
                bar = bar.child(restore);
            } else {
                bar = bar.child(button(
                    format!("retry-archive-{key}"),
                    "Retry",
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.archive.is_some() && this.generation == generation {
                            cx.emit(Event::Reload)
                        }
                    },
                ));
            }
        }
        let frame = composer::composer_frame(cx)
            .gap(px(8.))
            .child(
                div()
                    .p(px(8.))
                    .text_size(px(p.ui_size))
                    .text_color(p.muted)
                    .child("This session is archived. Restore it before sending."),
            )
            .child(bar);
        body.child(
            row()
                .w_full()
                .justify_center()
                .flex_shrink_0()
                .p_3()
                .child(frame.max_w(px(COLUMN))),
        )
    }

    fn archive_turn(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let key = self.key;

        let row_id = &self.archive.as_ref()?.details.session_id;
        let history = self.history.as_ref()?;

        let turn = history
            .turns
            .get(index)
            .filter(|t| &t.session_id == row_id)?;
        let p = transcript(Palette::current(cx));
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
                move |_, _, cx| cx.emit(Event::Older),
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
        let view = SessionViewPreferences::from_setting(
            self.services.model.read(cx).setting("sessionView"),
        );
        let fold = disclosure(key, &turn.id);
        let expanded = self.expanded.contains(&fold);
        let text = |item: &HistoryItem, label: String, window: &mut Window, cx: &mut ViewCx| {
            let mut block = column().gap_1().child(caption(label, p));
            if !item.text.complete {
                let preview = column().child(
                    gpui_base::SelectableText::new(
                        SharedString::from(format!("archive-{key}-{}", item.id)),
                        item.text.preview.clone(),
                    )
                    .in_paint_order(),
                );
                block = block.child(self.more_text(item, &item.text, preview, window, cx));
            } else if !item.text.preview.is_empty() {
                let id = format!("archive-{key}-{}-{}", item.id, item.text.text_ref.revision);
                let text = &item.text.preview;
                let starts = work::segments(text);
                if starts.len() == 1 {
                    block = block.child(
                        gpui_base::SelectableText::new(SharedString::from(id), text.clone())
                            .in_paint_order(),
                    );
                } else {
                    let page = window.use_keyed_state(format!("page-{id}"), cx, |_, _| 0usize);
                    let index = (*page.read(cx)).min(starts.len() - 1);
                    let end = starts.get(index + 1).copied().unwrap_or(text.len());
                    let slice = &text[starts[index]..end];
                    let name = format!("{id}-{index}");
                    block = block
                        .child(
                            history_page::reader(format!("body-{name}"), p, window, cx)
                                .max_h(px(256.))
                                .child(
                                    gpui_base::SelectableText::new(
                                        SharedString::from(name),
                                        slice.to_owned(),
                                    )
                                    .in_paint_order(),
                                ),
                        )
                        .child(work::pager(&id, page, index, starts.len(), p, cx));
                }
            }
            if let Some(attachments) = &item.attachments
                && !attachments.is_empty()
            {
                block = block.child(caption(format!("Attachments: {}", attachments.len()), p));
            }
            block
        };
        // Keep the bounded pager for long messages. A slice may start in the
        // middle of a fence or a table, so only parse intact messages.
        let single_page =
            |item: &HistoryItem| item.text.complete && item.text.preview.len() <= work::PAGE_BYTES;
        if let Some(user) = user {
            body = if single_page(user) {
                body.child(self.user_bubble(user, window, cx))
            } else {
                body.child(text(
                    user,
                    format!("You · {}", timestamp(user.created_at_ms)),
                    window,
                    cx,
                ))
            };
        }
        let work = items.iter().filter(|item| {
            item.child_item_id.is_none()
                && !user.is_some_and(|r| r.id == item.id)
                && !reply.is_some_and(|r| r.id == item.id)
                && !(item.kind == ItemKind::Reasoning && view.reasoning == ReasoningDetail::Hidden)
        });
        let requests = history
            .requests
            .get(&turn.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let receipts = history.request_count(turn) > 0;
        if receipts || work.clone().next().is_some() || history.item_before.contains_key(&turn.id) {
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
                    move |this, _, cx| this.fold(&fold, cx),
                )
                .self_start()
                .map(|button| {
                    #[cfg(feature = "driver")]
                    let button = button.relative().child(acceptance::control_target(
                        key,
                        acceptance::Control::Archive(acceptance::ArchiveControl::Activity),
                    ));
                    button
                }),
            );
            if expanded {
                if let Some(cursor) = history.item_before.get(&turn.id).cloned() {
                    let turn_id = turn.id.clone();
                    body = body.child(button(
                        format!("archived-items-{key}-{turn_id}"),
                        "Load earlier activity",
                        p,
                        cx,
                        move |_, _, cx| cx.emit(Event::OlderItems(turn_id.clone(), cursor.clone())),
                    ));
                }
                for item in work {
                    if work::tool(item)
                        || (item.kind == ItemKind::FileChange && item.work.is_some())
                    {
                        body = body.child(self.tool_line(item, view, false, window, cx));
                        continue;
                    }
                    body = body.child(text(
                        item,
                        format!("Activity · {}", timestamp(item.created_at_ms)),
                        window,
                        cx,
                    ))
                }
                if receipts {
                    body = body.child(self.history_receipts(turn, requests, window, cx));
                }
            }
        }
        if let Some(reply) = reply {
            let content = if single_page(reply) && reply.kind == ItemKind::AssistantMessage {
                message::assistant(
                    &format!(
                        "archive-reply-{key}-{}-{}",
                        reply.id, reply.text.text_ref.revision
                    ),
                    &reply.text.preview,
                    reply.completed,
                    p,
                    window,
                    cx,
                )
            } else {
                text(reply, "Assistant".into(), window, cx).into_any_element()
            };
            body = body.child(
                column()
                    .w_full()
                    .gap(px(4.))
                    .child(content)
                    .child(self.reply_footer(reply, window, cx)),
            );
        }
        body = body.children(outcome::unsaved_message(turn, p));
        body = body.children(self.failure_notice(turn, false, window, cx));
        Some(
            row()
                .w_full()
                .justify_center()
                .child(body)
                .into_any_element(),
        )
    }
}
