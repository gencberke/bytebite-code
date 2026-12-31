use super::*;
use bytebite_code_contracts::HistoryTextRef;
use recall::Recall;

pub(super) fn review_comments(text: &str) -> bool {
    text.split("\n\nReview comments\n\n")
        .skip(1)
        .chain(text.strip_prefix("Review comments\n\n"))
        .any(|part| {
            part.lines()
                .next()
                .is_some_and(|line| line.len() >= 3 && line.bytes().all(|c| c == b'`'))
        })
}

impl Desktop {
    // Side chat owns a separate, transient draft. Only main Sessions can
    // adopt saved files through the durable recall path.
    fn stopped_message<'a>(&self, key: TabId, cx: &'a Cx) -> Option<&'a HistoryItem> {
        if !self.tab(key, cx).is_some_and(|t| t.is_side(cx)) {
            return self
                .recall_candidate(key, Recall::Stopped, cx)
                .filter(|_| !self.tabs[&key].read(cx).recalling());
        }
        let tab = self.tab(key, cx)?;
        let turn = tab.history.as_ref()?.control.latest_turn.as_ref()?;
        self.stopped_side_request(key, &turn.id, cx)?;
        turn.user_message.as_ref()
    }

    pub(super) fn edit_stopped(&self, key: TabId, cx: &Cx) -> Option<Stateful<Div>> {
        let item = self.stopped_message(key, cx)?;
        let revision = item.text.text_ref.clone();
        let p = transcript(Palette::current(cx));
        Some(
            action(
                format!("edit-stopped-{key}"),
                "Edit stopped message",
                p,
                cx,
                move |this, w, cx| this.begin_edit_stopped(key, &revision, w, cx),
            )
            .self_start()
            .h(px(32.))
            .px(px(12.))
            .gap(px(8.))
            .text_size(px(p.ui_size))
            .child(mark("square-pen", 16., p.foreground))
            .child("Edit stopped message"),
        )
    }

    fn begin_edit_stopped(
        &mut self,
        key: TabId,
        revision: &HistoryTextRef,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.pages_covered(window, cx)
            || self.pages.is_expanded()
            || !self.visible_conversation(key, cx)
        {
            return;
        }
        let Some(item) = self
            .stopped_message(key, cx)
            .filter(|m| m.text.text_ref == *revision)
        else {
            return;
        };
        if !self.tab(key, cx).is_some_and(|t| t.is_side(cx)) {
            self.activate(key, window, cx);
            self.focus_conversation(key, window, cx);
            self.recall_from(key, Recall::Stopped, window, cx);
            return;
        }
        let Some(draft) = self.stopped_side_request(key, &item.turn_id, cx).cloned() else {
            return;
        };
        self.tabs[&key].update(cx, |tab, cx| {
            tab.draft = draft;
            tab.input.update(cx, |input, cx| {
                let visible = navigation::editor_text(&tab.draft.text);
                let end = visible.len();
                input.set_value(visible, window, cx);
                input.set_selected_range(end..end, cx);
            });
        });
        self.focus_conversation(key, window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::review_comments;
    #[test]
    fn avoids_flattening_sent_review_comments() {
        assert!(review_comments(
            "Please fix this.\n\nReview comments\n\n````\nfile"
        ));
        assert!(review_comments("Review comments\n\n```\nfile"));
        assert!(!review_comments("Review comments in the document"));
    }
}
