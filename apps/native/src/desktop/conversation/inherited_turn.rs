//! One Turn of the session that a fork came from, as its own transcript shows
//! it: the message, the Turn line with the work below it, the answer and the
//! times. It offers no copies and no actions, which belong to the source.
use super::*;

/// What the reader of the source adds to a Turn.
pub(in crate::desktop) struct Extras<'a> {
    /// Names the page that was read, for what it keeps in the window.
    pub(in crate::desktop) page: &'a str,
    /// Leads to the work before and after the part that was read.
    pub(in crate::desktop) earlier: Option<Stateful<Div>>,
    pub(in crate::desktop) later: Option<Stateful<Div>>,
    pub(in crate::desktop) attachments: &'a dyn Fn(&HistoryItem, &ViewCx) -> Vec<Div>,
}

impl Conversation {
    pub(in crate::desktop) fn inherited_turn(
        &self,
        turn: &TurnOverview,
        items: &[HistoryItem],
        extras: Extras,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let pref = SessionViewPreferences::from_setting(
            self.services.model.read(cx).setting("sessionView"),
        );
        let user = items
            .iter()
            .find(|item| item.kind == ItemKind::UserMessage)
            .or(turn.user_message.as_ref());
        let reply = answer(turn, items);
        let mut body = column().w_full().gap(px(12.));
        if let Some(message) = user {
            let attachments = (extras.attachments)(message, cx);
            body =
                body.child(self.inherited_message(extras.page, message, attachments, window, cx));
        }
        let fold = format!("turn-work-{}-inherited-{}", self.key, turn.id);
        let open = self.expanded.contains(&fold);
        body = body
            .children(line::automatic_resume(turn, p))
            .child(self.turn_line(turn, fold, open, window, cx));
        if open {
            let mut work = column().w_full().gap(px(4.)).children(extras.earlier);
            let mut at = 0;
            while at < items.len() {
                let item = &items[at];
                let run = work::run(items, at, pref, |_| false);
                at = run.end;
                if work::passed(item, pref)
                    || item.kind == ItemKind::UserMessage
                    || reply.is_some_and(|last| last.id == item.id)
                {
                    continue;
                }
                if work::headed(&items[run.clone()]) {
                    let items = &items[run];
                    work = work.child(self.run_heading(items, pref, &[], window, cx));
                    if self.run_fold(items, pref).open {
                        let mut lines = work::below(p);
                        for item in items.iter().filter(|item| work::member(item, pref)) {
                            lines = if work::tool(item) {
                                lines.child(self.tool_line(item, pref, false, window, cx))
                            } else {
                                lines.children(self.item(item, pref, window, cx))
                            };
                        }
                        work = work.child(lines);
                    }
                } else {
                    work = work.child(self.inherited_item(extras.page, item, pref, window, cx));
                }
            }
            body = body.child(work.children(extras.later));
        }
        if let Some(last) = reply {
            body = body.child(
                column()
                    .w_full()
                    .gap(px(4.))
                    .child(self.inherited_item(extras.page, last, pref, window, cx))
                    .child(
                        caption(timestamp(last.created_at_ms), p)
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .text_color(faint(p)),
                    ),
            );
        }
        body
    }

    fn inherited_message(
        &self,
        page: &str,
        item: &HistoryItem,
        attachments: Vec<Div>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let skills = message_copy::skill_line(item);
        let text = &item.text.preview;
        let mut bubble = column()
            .px(px(12.))
            .py(px(8.))
            .max_w(relative(0.8))
            .bg(p.user_message)
            .rounded(px(16.))
            .text_color(p.foreground);
        if !skills.is_empty() {
            bubble = bubble.child(
                caption(skills.clone(), p)
                    .text_size(px(p.code_size))
                    .font_family(crate::scene::mono_font_family(cx)),
            );
        }
        let id = format!("inherited-{}-{page}-{}", self.key, item.id);
        let (text, references) = self.sent_references(&id, text, item.text.complete, p, window, cx);
        bubble = bubble.children(references);
        if item.text.complete && !text.is_empty() {
            bubble = bubble.child(message::assistant(&id, text, true, p, window, cx));
        } else if !item.text.complete {
            bubble = bubble.child(text.to_owned()).child(partial(p));
        }
        let told = !skills.is_empty() || !item.text.preview.is_empty();
        column()
            .group("user-message")
            .w_full()
            .items_end()
            .gap(px(4.))
            .children(attachments)
            .when(told, |el| el.child(bubble))
            .child(
                caption(timestamp(item.created_at_ms), p)
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .text_color(faint(p))
                    .opacity(0.)
                    .group_hover("user-message", |s| s.opacity(1.)),
            )
    }

    fn inherited_item(
        &self,
        page: &str,
        item: &HistoryItem,
        pref: SessionViewPreferences,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let p = transcript(Palette::current(cx));
        let text = &item.text.preview;
        match item.kind {
            ItemKind::AssistantMessage if item.text.complete && item.completed => {
                let id = format!("inherited-{}-{page}-{}", self.key, item.id);
                return message::assistant(&id, text, true, p, window, cx);
            }
            ItemKind::Reasoning => {
                let row = self.item(item, pref, window, cx);
                return row.unwrap_or_else(|| Empty.into_any_element());
            }
            ItemKind::Notice => {
                if let Some(row) = self.inline_compaction(item, window, cx) {
                    return row;
                }
            }
            _ => {}
        }
        let words = match work::target(item) {
            Some(title) => caption(title, p),
            None => div().child(text.clone()),
        };
        column()
            .w_full()
            .child(words)
            .when(!item.text.complete, |el| el.child(partial(p)))
            .into_any_element()
    }
}

fn partial(p: Palette) -> Div {
    caption("Partial message preview", p)
}
