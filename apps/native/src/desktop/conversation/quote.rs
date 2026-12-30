//! Save selected passages and complete Side chat replies as removable draft comments.
use super::*;
use drafts::ReviewComment;

fn quoted(draft: &Draft, text: &str) -> bool {
    draft
        .comments
        .iter()
        .any(|comment| matches!(comment,ReviewComment::Reply{quote,..} if quote==text))
}

pub(in crate::desktop) fn add(
    draft: &mut Draft,
    text: &str,
    comment: &str,
) -> Result<bool, &'static str> {
    let comment = comment.trim();
    if comment.encode_utf16().take(16001).count() > 16000 {
        return Err("Shorten the comment to 16,000 characters.");
    }
    if (comment.is_empty() && quoted(draft,text)) || draft.comments.iter().any(|entry|
        matches!(entry, ReviewComment::Reply{quote, comment:old} if quote==text && old==comment)) {
        return Ok(false);
    }
    if text.trim().is_empty() || text.encode_utf16().take(32001).count() > 32000 {
        return Err("This reply is too long or empty. Copy a shorter passage instead.");
    }
    draft.comments.push(ReviewComment::Reply {
        quote: text.to_owned(),
        comment: comment.to_owned(),
    });
    Ok(true)
}

impl Desktop {
    // Opening history is asynchronous, but make_tab restores the input and
    // draft synchronously. A newly opened target may still be loading.
    pub(in crate::desktop) fn save_quote(
        &mut self,
        key: TabId,
        text: &str,
        comment: &str,
        cx: &mut Cx,
    ) -> Result<(), String> {
        self.edit_comments(key, cx, |draft| add(draft, text, comment))
    }

    pub(in crate::desktop) fn edit_comments(
        &mut self,
        key: TabId,
        cx: &mut Cx,
        edit: impl FnOnce(&mut Draft) -> Result<bool, &'static str>,
    ) -> Result<(), String> {
        let tab = &self.tabs[&key];
        if tab.archive.is_some()
            || self.editing_queue(key)
            || tab.sending.is_some()
            || tab.uncertain
            || tab.intake.busy()
            || tab.pending_branch.is_some()
            || tab.input.read(cx).is_composing()
            || tab.conversation.queue.busy()
            || tab.input.read(cx).value().as_ref()
                != crate::commands::split_session_references(&tab.draft.text).0
        {
            return Err("Could not add to the draft. Finish sending or editing first.".into());
        }
        let mut next = tab.draft.clone();
        if edit(&mut next)? {
            if !self.is_side(key) {
                self.store
                    .save(LOCAL, &tab.key(), &next)
                    .map_err(|err| format!("Could not save the draft. {err}"))?;
            }
            let tab = self.tabs.get_mut(&key).unwrap();
            tab.saving = Default::default();
            tab.draft = next;
        }
        Ok(())
    }

    pub(super) fn quote_reply(
        &self,
        key: TabId,
        item: &HistoryItem,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        let chat = self.summary(key)?;
        let parent = chat.side_chat_parent_id.as_ref()?;
        if chat.side_chat_expires_at_ms.is_some()
            || !item.completed
            || !item.text.complete
            || item.session_id != chat.id
            || item.child_item_id.is_some()
            || item.text.preview.trim().is_empty()
            || self.model.session(parent)?.side_chat_parent_id.is_some()
        {
            return None;
        }
        let saved = self.tabs.values().any(|tab| {
            tab.session.as_ref() == Some(parent) && quoted(&tab.draft, &item.text.preview)
        });
        let parent = parent.clone();
        let turn_id = item.turn_id.clone();
        let revision = item.text.text_ref.clone();
        let p = transcript(self.palette);
        let label = if saved {
            "In main draft"
        } else {
            "Add to main draft"
        };
        Some(
            action(
                format!("quote-{key}-{}", item.id),
                label,
                p,
                cx,
                move |this, w, cx| {
                    if this.covered()
                        || !this.active_conversation(key)
                        || this.closing()
                        || !this.online
                    {
                        return;
                    }
                    let Some(chat) = this.summary(key).filter(|s| {
                        s.side_chat_parent_id.as_ref() == Some(&parent)
                            && s.side_chat_expires_at_ms.is_none()
                    }) else {
                        return;
                    };
                    let Some(history) = this.tabs[&key]
                        .history
                        .as_ref()
                        .filter(|h| h.control.session_id == chat.id)
                    else {
                        return;
                    };
                    let Some(turn) = history.turns.iter().find(|t| t.id == turn_id) else {
                        return;
                    };
                    let items = history
                        .items
                        .get(&turn.id)
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    let Some(reply) = answer(turn, items).filter(|r| {
                        r.completed
                            && r.text.complete
                            && r.text.text_ref == revision
                            && r.session_id == chat.id
                    }) else {
                        return;
                    };
                    let Some(target) = this
                        .model
                        .session(&parent)
                        .filter(|s| s.archive.is_none() && s.side_chat_parent_id.is_none())
                    else {
                        return;
                    };
                    let Some(main) = this.tabs.iter().find_map(|(&id, t)| {
                        (t.session.as_ref() == Some(&target.id)).then_some(id)
                    }) else {
                        this.notice = Some("Open the main session before adding a quote.".into());
                        cx.notify();
                        return;
                    };
                    let text = reply.text.preview.clone();
                    if this.tabs[&main].opening.is_some() {
                        this.notice = Some("Wait for the main session to finish opening.".into());
                        cx.notify();
                        return;
                    }
                    if let Err(error) = this.save_quote(main, &text, "", cx) {
                        this.notice = Some(error);
                        cx.notify();
                        return;
                    }
                    this.focus_main_after_quote(main, w, cx);
                    cx.notify();
                },
            )
            .h(px(24.))
            .px(px(5.))
            .gap(px(4.))
            .text_color(faint(p))
            .child(mark(if saved { "check" } else { "reply" }, 14., faint(p)))
            .child(label),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, add};
    #[test]
    fn adding_a_side_reply_preserves_the_draft_and_never_duplicates_a_quote() {
        let mut draft = Draft {
            text: "Keep this".into(),
            attachment_ids: vec!["existing".into()],
            ..Default::default()
        };
        assert_eq!(add(&mut draft, "One\nTwo", ""), Ok(true));
        assert_eq!(add(&mut draft, "One\nTwo", ""), Ok(false));
        assert_eq!(draft.comments.len(), 1);
        assert_eq!(draft.text, "Keep this");
        assert_eq!(draft.attachment_ids, vec!["existing"]);
        assert_eq!(draft.outgoing_text(), "Keep this\n\n> One\n> Two");
        assert!(add(&mut draft, &"🚀".repeat(16001), "").is_err());
        assert_eq!(draft.comments.len(), 1);
    }

    #[test]
    fn comments_are_trimmed_retry_safe_and_count_utf16_units() {
        let mut draft = Draft::default();
        assert_eq!(add(&mut draft, "why?", " first "), Ok(true));
        assert_eq!(add(&mut draft, "why?", "first"), Ok(false));
        assert!(add(&mut draft, "why?", &"🚀".repeat(8001)).is_err());
        assert_eq!(draft.outgoing_text(), "> why?\n\nfirst");
        assert_eq!(add(&mut draft, "why?", "second"), Ok(true));
        assert_eq!(draft.comments.len(), 2);
    }
}
