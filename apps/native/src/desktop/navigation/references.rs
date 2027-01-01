//! Session references are reserved trailing paragraphs in storage and on the
//! wire. Only the message body belongs to the editor's cursor coordinates.
use super::conversation::{Event, ViewCx};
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

pub(in crate::desktop) fn without_reference(
    text: &str,
    index: usize,
    expected: &str,
) -> Option<String> {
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

impl Conversation {
    fn edit_reference(&mut self, id: &str, remove_at: Option<usize>, cx: &mut ViewCx) {
        if self.state(cx).covered() || self.closing(cx) || !self.state(cx).shows(self.key) {
            return;
        }
        let input = self.input.read(cx);
        if self.sending.is_some()
            || !self.can_change_context(cx)
            || self.intake.busy()
            || input.is_composing()
            || input.value().as_ref() != split_session_references(&self.draft.text).0
        {
            self.services.notices.show(
                "Finish editing or confirming delivery before changing session references.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        let text = if let Some(index) = remove_at {
            without_reference(&self.draft.text, index, id)
        } else if !self.is_side(cx)
            && self
                .services
                .model
                .read(cx)
                .session(id)
                .is_some_and(|s| s.archive.is_none())
        {
            with_session_reference(&self.draft.text, id)
        } else {
            None
        };
        if let Some(text) = text {
            self.draft.text = text;
            self.persist(cx);
            self.changed(cx);
        }
    }

    /// The sessions that the draft names, in the message frame.
    pub(in crate::desktop) fn reference_row(
        &self,
        read_only: bool,
        p: Palette,
        cx: &ViewCx,
    ) -> Option<AnyElement> {
        let key = self.key;
        let (_, ids) = split_session_references(&self.draft.text);
        if ids.is_empty() {
            return None;
        }
        let fixed = read_only || self.sending.is_some();
        let mut tray = row()
            .id(format!("references-{key}"))
            .role(Role::List)
            .aria_label("Session references")
            .flex_wrap()
            .gap(px(6.))
            .px(px(4.))
            .py(px(4.));
        for (index, id) in ids.into_iter().enumerate() {
            let known = self.services.model.read(cx).session(id);
            let title = known.map_or_else(
                || format!("Unavailable session ({id})"),
                |session| session.title.clone(),
            );
            let name: SharedString = format!("reference-{key}-{index}").into();
            let target = id.to_owned();
            let remove = target.clone();
            let chip = composer::pill(p).font_weight(FontWeight::MEDIUM);
            let chip = if known.is_some() {
                chip.child(
                    action(
                        name.clone(),
                        format!("Open session {title}"),
                        within_row(p),
                        cx,
                        move |_, _, cx| cx.emit(Event::Open(target.clone())),
                    )
                    .group(name.clone())
                    .flex_shrink(1.)
                    .min_w_0()
                    .h(px(24.))
                    .px(px(6.))
                    .gap(px(4.))
                    .child(mark("chat", 14., p.foreground))
                    .child(
                        div()
                            .truncate()
                            .group_hover(name, |title| title.underline())
                            .child(title.clone()),
                    ),
                )
            } else {
                chip.child(
                    row()
                        .min_w_0()
                        .h(px(24.))
                        .px(px(6.))
                        .gap(px(4.))
                        .opacity(0.5)
                        .child(mark("chat", 14., p.foreground))
                        .child(div().truncate().child(title.clone())),
                )
            };
            tray = tray.child(chip.when(!fixed, |chip| {
                chip.child(
                    composer::pill_cross(
                        format!("remove-reference-{key}-{index}"),
                        format!("Remove session reference {title}"),
                        "Remove",
                        p,
                        cx,
                        move |this, _, cx| this.edit_reference(&remove, Some(index), cx),
                    )
                    .size(px(24.)),
                )
            }));
        }
        Some(tray.into_any_element())
    }

    /// Takes a session from the sidebar into the draft.
    pub(in crate::desktop) fn reference_target(&self, body: Div, cx: &ViewCx) -> Div {
        let p = Palette::current(cx);
        let enabled = !self.is_side(cx);
        column()
            .w_full()
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<TabDrag>, _, cx| {
                if e.bounds.contains(&e.event.position)
                    && this
                        .services
                        .window_state
                        .update(cx, |state, _| state.layout.preview.take())
                        .is_some()
                {
                    this.changed(cx);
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
                    this.edit_reference(id, None, cx);
                }
            }))
            .child(body)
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
        assert_eq!(without_reference(&changed, 0, "b"), None);
        let removed = without_reference(&changed, 0, "a").unwrap();
        assert_eq!(split_session_references(&removed), ("héllo\n", vec!["b"]));
    }
}
