//! Save selected passages and complete Side chat replies as removable draft comments.
use super::*;
use edits::ReviewComment;
use std::{borrow::Cow, rc::Rc};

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
    // Re-delivery from a side chat is idempotent. A new explicit selection
    // in the main conversation is a new note even if its words match.
    if (comment.trim().is_empty() && quoted(draft, text))
        || draft.comments.iter().any(|entry| {
            matches!(entry, ReviewComment::Reply { quote, comment: old }
                if quote == text && old == comment.trim())
        })
    {
        return Ok(false);
    }
    append(draft, text, comment)
}

fn checked_comment(comment: &str) -> Result<&str, &'static str> {
    let comment = comment.trim();
    if comment.encode_utf16().take(16_001).count() > 16_000 {
        return Err("Shorten the comment to 16,000 characters.");
    }
    Ok(comment)
}

pub(super) fn append(draft: &mut Draft, text: &str, comment: &str) -> Result<bool, &'static str> {
    let comment = checked_comment(comment)?;
    if text.trim().is_empty() || text.encode_utf16().take(32001).count() > 32000 {
        return Err("This reply is too long or empty. Copy a shorter passage instead.");
    }
    draft.comments.push(ReviewComment::Reply {
        quote: text.to_owned(),
        comment: comment.to_owned(),
    });
    Ok(true)
}

/// One snapshot shared by every control in the tray. A removed identical
/// predecessor must not silently retarget an old click or an open editor.
#[derive(Clone)]
pub(super) struct Saved {
    session: Option<String>,
    generation: u64,
    index: usize,
    entries: Rc<[ReviewComment]>,
}

impl Saved {
    fn matches(&self, draft: &Draft) -> bool {
        self.index < self.entries.len() && draft.comments.starts_with(&self.entries)
    }

    pub(super) fn current(&self, desktop: &Desktop, key: TabId, cx: &App) -> bool {
        desktop.tab(key, cx).is_some_and(|tab| {
            tab.generation == self.generation
                && tab.session == self.session
                && tab.archive.is_none()
                && self.session.as_ref().is_none_or(|id| {
                    desktop.summary(key, cx).is_some_and(|row| {
                        &row.id == id && row.archive.is_none() && row.side_chat_parent_id.is_none()
                    })
                })
                && tab.opening.is_none()
                && self.matches(&tab.draft)
        })
    }

    pub(super) fn is_diff(&self) -> bool {
        matches!(&self.entries[self.index], ReviewComment::Diff { .. })
    }

    pub(super) fn label(&self) -> Cow<'_, str> {
        match &self.entries[self.index] {
            ReviewComment::Reply { quote, .. } => Cow::Borrowed(quote),
            ReviewComment::Diff {
                path, layer, label, ..
            } => Cow::Owned(format!("{path} · {layer} · {label}")),
        }
    }

    pub(super) fn comment(&self) -> &str {
        match &self.entries[self.index] {
            ReviewComment::Reply { comment, .. } | ReviewComment::Diff { comment, .. } => comment,
        }
    }

    pub(super) fn apply(
        &self,
        draft: &mut Draft,
        value: Option<&str>,
    ) -> Result<bool, &'static str> {
        if !self.matches(draft) {
            return Err("The draft changed. Open the comment again.");
        }
        let Some(value) = value else {
            draft.comments.remove(self.index);
            return Ok(true);
        };
        let value = checked_comment(value)?;
        let comment = match &mut draft.comments[self.index] {
            ReviewComment::Reply { comment, .. } => comment,
            ReviewComment::Diff { comment, .. } => {
                if value.is_empty() {
                    return Err("Enter a comment or remove it from the draft.");
                }
                comment
            }
        };
        if comment.as_str() == value {
            return Ok(false);
        }
        *comment = value.to_owned();
        Ok(true)
    }
}

impl Desktop {
    pub(in crate::desktop) fn review_controls(&self, key: TabId, cx: &Cx) -> Vec<Stateful<Div>> {
        let tab = self.tabs[&key].read(cx);
        let p = Palette::current(cx);
        let entries: Rc<[ReviewComment]> = tab.draft.comments.clone().into();
        let editable = !self.composer_read_only(key, cx)
            && tab.archive.is_none()
            && tab.sending.is_none()
            && self.can_change_context(key, cx)
            && !self.editing_queue(key, cx)
            && !self.editing_passage(key, cx);
        let excerpt = |text: &str| {
            text.chars()
                .take(180)
                .collect::<String>()
                .replace(['\n', '\r'], " ")
        };
        let mut controls = Vec::with_capacity(entries.len());
        for index in 0..entries.len() {
            let saved = Saved {
                session: tab.session.clone(),
                generation: tab.generation,
                entries: entries.clone(),
                index,
            };
            let label = saved.label();
            let comment = saved.comment();
            let target = if saved.is_diff() {
                format!("comment {}, {label}", index + 1)
            } else {
                format!("quote {}", index + 1)
            };
            let preview = column()
                .max_w(px(220.))
                .child(caption(excerpt(&label), p).truncate())
                .when(!comment.is_empty(), |view| {
                    view.child(
                        caption(excerpt(comment), p)
                            .text_color(p.foreground)
                            .truncate(),
                    )
                });
            let chip = row()
                .id(format!("review-{key}-{index}"))
                .rounded(px(8.))
                .bg(p.code)
                .aria_label(target.clone());
            if !editable {
                controls.push(chip.px(px(8.)).child(preview));
                continue;
            }
            let edit = saved.clone();
            controls.push(
                chip.child(
                    action(
                        format!("edit-review-{key}-{index}"),
                        format!("Edit {target}"),
                        p,
                        cx,
                        move |this, w, cx| this.saved_comment(key, edit.clone(), false, w, cx),
                    )
                    .px(px(8.))
                    .h(px(if comment.is_empty() { 28. } else { 44. }))
                    .child(preview),
                )
                .child(icon(
                    format!("remove-review-{key}-{index}"),
                    format!("Remove {target}"),
                    "x",
                    p,
                    cx,
                    move |this, w, cx| this.saved_comment(key, saved.clone(), true, w, cx),
                )),
            );
        }
        controls
    }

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
        let tab = self.tabs[&key].read(cx);
        if !tab.editor.loaded()
            || tab.archive.is_some()
            || self.editing_queue(key, cx)
            || tab.sending.is_some()
            || !self.can_change_context(key, cx)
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
            if !self.is_side(key, cx) {
                self.composers
                    .edit(&tab.editor, &next)
                    .map_err(|err| format!("Could not save the draft. {err}"))?;
            }
            let mut tab = self.tabs[&key].as_mut(cx);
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
        let chat = self.summary(key, cx)?;
        let parent = chat.side_chat_parent_id.as_ref()?;
        if chat.side_chat_expires_at_ms.is_some()
            || !item.completed
            || !item.text.complete
            || item.session_id != chat.id
            || item.child_item_id.is_some()
            || item.text.preview.trim().is_empty()
            || self
                .model
                .read(cx)
                .session(parent)?
                .side_chat_parent_id
                .is_some()
        {
            return None;
        }
        let saved = self.tabs.values().map(|view| view.read(cx)).any(|tab| {
            tab.session.as_ref() == Some(parent) && quoted(&tab.draft, &item.text.preview)
        });
        let parent = parent.clone();
        let turn_id = item.turn_id.clone();
        let revision = item.text.text_ref.clone();
        let p = transcript(Palette::current(cx));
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
                    if this.state(cx).covered()
                        || !this.active_conversation(key, cx)
                        || this.closing()
                        || !this.submissions.read(cx).online
                    {
                        return;
                    }
                    let Some(chat) = this.summary(key, cx).filter(|s| {
                        s.side_chat_parent_id.as_ref() == Some(&parent)
                            && s.side_chat_expires_at_ms.is_none()
                    }) else {
                        return;
                    };
                    let Some(history) = this.tabs[&key]
                        .read(cx)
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
                        .read(cx)
                        .session(&parent)
                        .filter(|s| s.archive.is_none() && s.side_chat_parent_id.is_none())
                    else {
                        return;
                    };
                    let Some(main) = this
                        .tabs
                        .iter()
                        .map(|(key, view)| (key, view.read(cx)))
                        .find_map(|(&id, t)| {
                            (t.session.as_ref() == Some(&target.id)).then_some(id)
                        })
                    else {
                        this.notices
                            .show("Open the main session before adding a quote.".into(), cx);
                        cx.notify();
                        return;
                    };
                    let text = reply.text.preview.clone();
                    if this.tabs[&main].read(cx).opening.is_some() {
                        this.notices
                            .show("Wait for the main session to finish opening.".into(), cx);
                        cx.notify();
                        return;
                    }
                    if let Err(error) = this.save_quote(main, &text, "", cx) {
                        this.notices.show(error, cx);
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
    use super::{Draft, ReviewComment, Saved, add, append};

    fn saved(draft: &Draft, index: usize) -> Saved {
        Saved {
            session: Some("session".into()),
            generation: 1,
            entries: draft.comments.clone().into(),
            index,
        }
    }

    #[test]
    fn explicit_repeated_quotes_edit_independently_and_reject_stale_actions() {
        let mut draft = Draft {
            text: "Keep".into(),
            attachment_ids: vec!["image".into()],
            ..Default::default()
        };
        append(&mut draft, "same", "").unwrap();
        append(&mut draft, "same", "").unwrap();
        let first = saved(&draft, 0);
        let second = saved(&draft, 1);
        let mut shifted = draft.clone();
        first.apply(&mut shifted, None).unwrap();
        assert!(first.apply(&mut shifted, None).is_err());
        assert_eq!(shifted.comments.len(), 1);
        assert_eq!(second.apply(&mut draft, Some(" second ")), Ok(true));
        assert_eq!(draft.outgoing_text(), "Keep\n\n> same\n\n> same\n\nsecond");
        assert!(second.apply(&mut draft, None).is_err());
        assert!(first.apply(&mut draft, Some("stale")).is_err());
        saved(&draft, 0).apply(&mut draft, None).unwrap();
        assert_eq!(draft.outgoing_text(), "Keep\n\n> same\n\nsecond");
        assert_eq!(draft.attachment_ids, vec!["image"]);
    }

    #[test]
    fn editing_a_diff_changes_only_the_note_and_validates_before_mutation() {
        let mut draft = Draft::default();
        draft.comments.push(ReviewComment::Diff {
            path: "src/main.rs".into(),
            layer: "working".into(),
            section_index: 3,
            label: "line 10".into(),
            diff: "-old\n+new".into(),
            comment: "original".into(),
        });
        let before = draft.outgoing_text();
        let target = saved(&draft, 0);
        assert_eq!(target.label(), "src/main.rs · working · line 10");
        assert!(target.apply(&mut draft, Some("  ")).is_err());
        assert!(target.apply(&mut draft, Some(&"a".repeat(16_001))).is_err());
        assert_eq!(draft.outgoing_text(), before);
        target.apply(&mut draft, Some("corrected")).unwrap();
        assert_eq!(
            draft.outgoing_text(),
            before.replace("original", "corrected")
        );
    }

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
