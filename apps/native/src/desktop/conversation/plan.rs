//! A plan document of the agent. A long one opens on request.
use super::*;

const LONG: usize = 12;
const FOLDED: f32 = 240.;

impl Conversation {
    pub(super) fn plan_card(
        &self,
        item: &HistoryItem,
        row_id: &str,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        if !item.completed && item.text.preview.is_empty() {
            return None;
        }
        let p = transcript(Palette::current(cx));
        let text = &item.text.preview;
        let fold = format!("plan-{}-{}", self.key, item.id);
        let hit = self.find_message(item, cx);
        // Many short lines can still fit, and then there is nothing to unfold.
        let many = item.text.complete && text.split('\n').nth(LONG).is_some();
        let long = many && self.overflows(&fold, true);
        let open = hit.is_some() || self.expanded.contains(&fold);
        let header = row()
            .h(px(32.))
            .flex_shrink_0()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(4.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(faint(p))
            .child(mark("notepad", 14., faint(p)))
            .child(
                fill()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Plan"),
            )
            .child(self.message_copy(item, "Copy plan", String::new(), window, cx));
        let card = column()
            .id(format!("card-{fold}"))
            .role(Role::Region)
            .aria_label("Plan")
            .w_full()
            .rounded(px(12.))
            .bg(p.code)
            .child(header);
        if !item.text.complete {
            // A preview may end inside a table or a fence.
            let preview = column().px(px(12.)).py(px(8.)).child(text.clone());
            let preview = self.more_text(item, &item.text, preview, window, cx);
            return Some(card.child(preview).into_any_element());
        }
        let content = if let Some(hit) = &hit {
            self.reads_item(&item.id);
            message::found(row_id, item, p, hit, window, cx)
        } else {
            let document = self.document(row_id, &item.turn_id, text, cx);
            let run = self.history.as_ref().and_then(|h| h.text_run(item));
            let text = message::Text::of(&item.text, run);
            let files = self.text_files(item, cx);
            message::owned(
                row_id,
                &document,
                text,
                item.completed,
                files,
                p,
                window,
                cx,
            )
        };
        let content = div().px(px(12.)).py(px(8.)).child(content);
        let card = card.child(if many {
            let foot = fold::Foot {
                height: FOLDED,
                shown: !open,
                // The well is a wash, so its color is known only where the
                // window behind it is opaque. Elsewhere a patch would show.
                fade: (cx.global::<Appearance>().surface_opacity >= 1.)
                    .then(|| (px(24.), p.background.blend(p.code))),
            };
            self.foldable(&fold, long, content, foot, cx)
        } else {
            div().w_full().child(content)
        });
        if !long {
            return Some(card.into_any_element());
        }
        let label = if open { "Show less" } else { "Show full plan" };
        let toggle = button(fold.clone(), label, p, cx, move |this, _, cx| {
            this.fold(&fold, cx)
        });
        let toggle = notices::sized(toggle, 24., p)
            .aria_expanded(open)
            .text_color(faint(p))
            .self_start();
        Some(
            card.child(column().p(px(4.)).child(toggle))
                .into_any_element(),
        )
    }
}
