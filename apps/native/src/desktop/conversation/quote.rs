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

pub(in crate::desktop) fn checked_comment(comment: &str) -> Result<&str, &'static str> {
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

    pub(super) fn current(&self, tab: &Conversation, cx: &App) -> bool {
        tab.generation == self.generation
            && tab.session == self.session
            && tab.archive.is_none()
            && (self.session.is_none()
                || tab
                    .summary(cx)
                    .is_some_and(|row| row.archive.is_none() && row.side_chat_parent_id.is_none()))
            && tab.opening.is_none()
            && self.matches(&tab.draft)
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

fn excerpt(text: &str) -> String {
    text.chars()
        .take(180)
        .collect::<String>()
        .replace(['\n', '\r'], " ")
}

/// The words of a saved comment on its pill.
pub(in crate::desktop) fn comment_face(entry: &ReviewComment, p: Palette) -> Div {
    match entry {
        ReviewComment::Reply { quote, comment } => row()
            .min_w_0()
            .gap(px(8.))
            .px(px(6.))
            .py(px(4.))
            .child(mark("followup", 14., p.muted))
            .child(
                column()
                    .min_w_0()
                    .max_w(px(256.))
                    .child(div().truncate().text_color(p.muted).child(excerpt(quote)))
                    .when(!comment.is_empty(), |words| {
                        words.child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(excerpt(comment)),
                        )
                    }),
            ),
        ReviewComment::Diff {
            path, layer, label, ..
        } => row()
            .min_w_0()
            .h(px(24.))
            .gap(px(4.))
            .px(px(6.))
            .font_weight(FontWeight::MEDIUM)
            .child(mark("chat", 12., p.foreground))
            .child(div().min_w_0().truncate().child(path.clone()))
            .child(div().flex_none().child(format!("{layer} · {label}"))),
    }
}

fn face_action(
    name: String,
    label: String,
    p: Palette,
    cx: &ViewCx,
    act: impl Fn(&mut Conversation, &mut Window, &mut ViewCx) + 'static,
) -> Stateful<Div> {
    action(name, label, p, cx, act)
        .flex_shrink(1.)
        .min_w_0()
        .h_auto()
        .rounded(px(8.))
}

/// The whole of a comment that cannot change now.
fn preview(entry: ReviewComment, window: &mut Window, cx: &mut App) {
    use gpui_component::WindowExt as _;
    let (title, about, comment, body) = match entry {
        ReviewComment::Reply { quote, comment } => {
            ("Reply quote", "Quoted passage".to_owned(), comment, quote)
        }
        ReviewComment::Diff {
            path,
            layer,
            label,
            comment,
            diff,
            ..
        } => (
            "Review comment",
            format!("{path} · {layer} · {label}"),
            comment,
            diff,
        ),
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let p = Palette::current(cx);
        dialog
            .title(title)
            .centered()
            .w(px(512.))
            .bg(p.popover)
            .p(px(24.))
            .rounded(px(16.))
            .child(
                column()
                    .gap(px(16.))
                    .text_size(px(p.ui_size))
                    .child(div().text_color(p.muted).child(about.clone()))
                    .when(!comment.is_empty(), |view| {
                        view.child(
                            div()
                                .id("comment-note")
                                .max_h(px(160.))
                                .overflow_y_scroll()
                                .child(comment.clone()),
                        )
                    })
                    .child(
                        div()
                            .id("comment-source")
                            .max_h(px(224.))
                            .overflow_y_scroll()
                            .p(px(12.))
                            .rounded(px(12.))
                            .bg(p.code)
                            .font_family(crate::scene::mono_font_family(cx))
                            .text_size(px((p.ui_size - 2.).max(10.)))
                            .child(body.clone()),
                    ),
            )
    });
}

impl Conversation {
    /// The quotes and review comments that the draft carries.
    pub(in crate::desktop) fn review_row(&self, cx: &ViewCx) -> Option<AnyElement> {
        if self.draft.comments.is_empty() {
            return None;
        }
        Some(
            row()
                .id(format!("draft-comments-{}", self.key))
                .role(Role::List)
                .aria_label("Review comments")
                .max_h(px(128.))
                .overflow_y_scroll()
                .flex_wrap()
                .gap(px(6.))
                .px(px(8.))
                .pt(px(6.))
                .children(self.review_controls(cx))
                .into_any_element(),
        )
    }

    fn review_controls(&self, cx: &ViewCx) -> Vec<Stateful<Div>> {
        let key = self.key;
        let p = Palette::current(cx);
        let entries: Rc<[ReviewComment]> = self.draft.comments.clone().into();
        let editable = !self.composer_read_only(cx)
            && self.archive.is_none()
            && self.sending.is_none()
            && self.can_change_context(cx)
            && !self.editing_queue()
            && !self.editing_passage();
        let mut controls = Vec::with_capacity(entries.len());
        for index in 0..entries.len() {
            let saved = Saved {
                session: self.session.clone(),
                generation: self.generation,
                entries: entries.clone(),
                index,
            };
            let target = if saved.is_diff() {
                format!("comment on {}", saved.label())
            } else {
                format!("quote {}", index + 1)
            };
            let chip = composer::pill(p).id(format!("review-{key}-{index}"));
            let face = comment_face(&entries[index], p);
            if !editable {
                let entries = entries.clone();
                controls.push(
                    chip.child(
                        face_action(
                            format!("preview-review-{key}-{index}"),
                            format!("Preview {target}"),
                            p,
                            cx,
                            move |_, w, cx| preview(entries[index].clone(), w, cx),
                        )
                        .child(face),
                    ),
                );
                continue;
            }
            let edit = saved.clone();
            let bounds = Rc::new(std::cell::Cell::new(Bounds::default()));
            let painted = bounds.clone();
            controls.push(
                chip.pr(px(4.))
                    .child(
                        face_action(
                            format!("edit-review-{key}-{index}"),
                            format!("Edit {target}"),
                            p,
                            cx,
                            move |this, w, cx| {
                                this.saved_comment(edit.clone(), Some(bounds.get()), w, cx)
                            },
                        )
                        .relative()
                        .child(
                            canvas(|_, _, _| (), move |area, _, _, _| painted.set(area))
                                .absolute()
                                .inset_0()
                                .size_full(),
                        )
                        .child(face),
                    )
                    .child(composer::pill_cross(
                        format!("remove-review-{key}-{index}"),
                        format!("Remove {target}"),
                        if saved.is_diff() {
                            "Remove comment"
                        } else {
                            "Remove quote"
                        },
                        p,
                        cx,
                        move |this, w, cx| this.saved_comment(saved.clone(), None, w, cx),
                    )),
            );
        }
        controls
    }

    // Opening history is asynchronous, but make_tab restores the input and
    // draft synchronously. A newly opened target may still be loading.
    pub(in crate::desktop) fn save_quote(
        &mut self,
        text: &str,
        comment: &str,
        cx: &App,
    ) -> Result<(), String> {
        self.edit_comments(cx, |draft| add(draft, text, comment))
    }

    pub(in crate::desktop) fn edit_comments(
        &mut self,
        cx: &App,
        edit: impl FnOnce(&mut Draft) -> Result<bool, &'static str>,
    ) -> Result<(), String> {
        let input = self.input.read(cx);
        if !self.editor.loaded()
            || self.archive.is_some()
            || self.editing_queue()
            || self.sending.is_some()
            || !self.can_change_context(cx)
            || self.intake.busy()
            || self.pending_branch.is_some()
            || input.is_composing()
            || self.conversation.queue.busy()
            || input.value().as_ref() != navigation::editor_text(&self.draft.text)
        {
            return Err("Could not add to the draft. Finish sending or editing first.".into());
        }
        let mut next = self.draft.clone();
        if edit(&mut next)? {
            if !self.is_side(cx) {
                self.composers
                    .edit(&self.editor, &next)
                    .map_err(|err| format!("Could not save the draft. {err}"))?;
            }
            self.saving = Default::default();
            self.draft = next;
        }
        Ok(())
    }

    pub(super) fn quote_reply(&self, item: &HistoryItem, cx: &ViewCx) -> Option<Stateful<Div>> {
        let key = self.key;
        let chat = self.summary(cx)?;
        let parent = chat.side_chat_parent_id.as_ref()?;
        if chat.side_chat_expires_at_ms.is_some()
            || !item.completed
            || !item.text.complete
            || item.session_id != chat.id
            || item.child_item_id.is_some()
            || item.text.preview.trim().is_empty()
            || self
                .services
                .model
                .read(cx)
                .session(parent)?
                .side_chat_parent_id
                .is_some()
        {
            return None;
        }
        let saved = self.controls.quotes.iter().any(|q| q == &item.text.preview);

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
                move |this, _, cx| {
                    if this.state(cx).covered()
                        || !this.active_conversation(cx)
                        || this.closing(cx)
                        || !this.services.submissions.read(cx).online
                    {
                        return;
                    }
                    let Some(chat) = this.summary(cx).filter(|s| {
                        s.side_chat_parent_id.as_ref() == Some(&parent)
                            && s.side_chat_expires_at_ms.is_none()
                    }) else {
                        return;
                    };
                    let Some(history) = this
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
                    cx.emit(Event::Quote(parent.clone(), reply.text.preview.clone()));
                },
            )
            .h(px(24.))
            .px(px(5.))
            .gap(px(4.))
            .text_color(faint(p))
            .child(mark(
                if saved { "check" } else { "followup" },
                14.,
                faint(p),
            ))
            .child(label),
        )
    }
}

impl Desktop {
    pub(super) fn quote_into_main(
        &mut self,
        parent: &str,
        text: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(target) = self
            .model
            .read(cx)
            .session(parent)
            .filter(|s| s.archive.is_none() && s.side_chat_parent_id.is_none())
        else {
            return;
        };
        let Some(main) = self
            .tabs
            .iter()
            .find_map(|(&id, t)| (t.read(cx).session.as_ref() == Some(&target.id)).then_some(id))
        else {
            self.notices
                .show("Open the main session before adding a quote.".into(), cx);
            cx.notify();
            return;
        };
        if self.tabs[&main].read(cx).opening.is_some() {
            self.notices
                .show("Wait for the main session to finish opening.".into(), cx);
            cx.notify();
            return;
        }
        if let Err(error) = self.tabs[&main].update(cx, |tab, cx| tab.save_quote(text, "", cx)) {
            self.notices.show(error, cx);
            cx.notify();
            return;
        }
        self.focus_main_after_quote(main, w, cx);
        cx.notify();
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
