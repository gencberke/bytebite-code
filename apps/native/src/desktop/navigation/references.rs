//! Session references are reserved trailing paragraphs in storage and on the
//! wire. Only the message body belongs to the editor's cursor coordinates.
use super::*;
use crate::commands::{split_session_references, with_session_reference};

pub(in crate::desktop) fn editor_text(text: &str) -> String {
    split_session_references(text).0.to_owned()
}

pub(in crate::desktop) fn edited_text(text: &str, mut body: String) -> String {
    let (previous, refs) = split_session_references(text);
    if !refs.is_empty() {
        let suffix = &text[previous.len()..];
        if !body.is_empty() {
            body.push_str("\n\n");
        }
        body.push_str(suffix.strip_prefix("\n\n").unwrap_or(suffix));
    }
    body
}

fn remove(text: &str, index: usize, expected: &str) -> Option<String> {
    let (body, ids) = split_session_references(text);
    if ids.get(index).copied() != Some(expected) {
        return None;
    }
    let mut next = body.to_owned();
    for (position, id) in ids.into_iter().enumerate() {
        if position == index {
            continue;
        }
        if !next.is_empty() {
            next.push_str("\n\n");
        }
        next.push_str(&with_session_reference("", id)?);
    }
    Some(next)
}

impl Desktop {
    fn edit_reference(&mut self, key: TabId, id: &str, remove_at: Option<usize>, cx: &mut Cx) {
        if self.state(cx).covered()
            || self.closing()
            || !self.state(cx).visible_tabs(&self.tabs).any(|k| k == key)
        {
            return;
        }
        let Some(tab) = self.tab(key, cx) else {
            return;
        };
        let input = tab.input.read(cx);
        if tab.sending.is_some()
            || !self.tabs[&key].read(cx).can_change_context(cx)
            || tab.intake.busy()
            || input.is_composing()
            || input.value().as_ref() != split_session_references(&tab.draft.text).0
        {
            self.notices.show(
                "Finish editing or confirming delivery before changing session references.".into(),
                cx,
            );
            cx.notify();
            return;
        }
        let text = if let Some(index) = remove_at {
            remove(&tab.draft.text, index, id)
        } else if !self.tab(key, cx).is_some_and(|t| t.is_side(cx))
            && self
                .model
                .read(cx)
                .session(id)
                .is_some_and(|s| s.archive.is_none())
        {
            with_session_reference(&tab.draft.text, id)
        } else {
            None
        };
        if let Some(text) = text {
            self.tabs[&key].as_mut(cx).draft.text = text;
            self.tabs[&key].update(cx, |tab, cx| tab.persist(cx));
            cx.notify();
        }
    }

    pub(in crate::desktop) fn reference_target(&self, key: TabId, body: Div, cx: &Cx) -> Div {
        let p = Palette::current(cx);
        let (_, ids) = split_session_references(&self.tabs[&key].read(cx).draft.text);
        let enabled = !self.tab(key, cx).is_some_and(|t| t.is_side(cx));
        let mut content = column()
            .w_full()
            .gap(px(4.))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<TabDrag>, _, cx| {
                if e.bounds.contains(&e.event.position)
                    && this
                        .window_state
                        .update(cx, |state, _| state.layout.preview.take())
                        .is_some()
                {
                    cx.notify();
                }
            }))
            .drag_over::<TabDrag>(move |style, drag, _, _| {
                if enabled && matches!(drag, TabDrag::Sidebar(_)) {
                    style.bg(p.accent.opacity(0.12))
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, drag: &TabDrag, _, cx| {
                // A tab handle never splits a pane over its composer.
                if let TabDrag::Sidebar(id) = drag {
                    this.edit_reference(key, id, None, cx);
                }
            }));
        if !ids.is_empty() {
            let mut tray = row().flex_wrap().gap(px(4.));
            for (index, id) in ids.into_iter().enumerate() {
                let title = self.model.read(cx).session(id).map_or_else(
                    || format!("Unavailable session ({id})"),
                    |s| s.title.clone(),
                );
                let name = format!("reference-{key}-{index}");
                let target = id.to_owned();
                let remove = target.clone();
                let mut chip = row().max_w_full().rounded(px(8.)).bg(p.selected).px(px(4.));
                if self.model.read(cx).session(id).is_some() {
                    chip = chip.child(
                        action(
                            name,
                            format!("Open session {title}"),
                            p,
                            cx,
                            move |this, w, cx| this.open(Some(target.clone()), false, w, cx),
                        )
                        .flex_shrink(1.)
                        .child(mark("message-circle", 14., p.muted))
                        .child(div().truncate().child(title.clone())),
                    );
                } else {
                    chip = chip.child(caption(title.clone(), p).truncate());
                }
                tray = tray.child(
                    chip.child(
                        icon(
                            format!("remove-reference-{key}-{index}"),
                            format!("Remove session reference {title}"),
                            "x",
                            p,
                            cx,
                            move |this, _, cx| this.edit_reference(key, &remove, Some(index), cx),
                        )
                        .size(px(20.)),
                    ),
                );
            }
            content = content.child(tray);
        }
        content.child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn clearing_then_retyping_keeps_links_in_order_until_explicit_removal() {
        let text = with_session_reference("initial", "a").unwrap();
        let text = with_session_reference(&text, "b").unwrap();
        let cleared = edited_text(&text, String::new());
        assert_eq!(editor_text(&cleared), "");
        let changed = edited_text(&cleared, "héllo\n".into());
        assert_eq!(
            split_session_references(&changed),
            ("héllo\n", vec!["a", "b"])
        );
        assert_eq!(remove(&changed, 0, "b"), None);
        let removed = remove(&changed, 0, "a").unwrap();
        assert_eq!(split_session_references(&removed), ("héllo\n", vec!["b"]));
    }
}
