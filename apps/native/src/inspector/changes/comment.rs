//! A comment written where the lines are. It owns the lines it was opened on,
//! so reading the file again cannot move it onto their replacements.
use crate::{
    inspector::{Inspector, InspectorEvent, Location, source::Excerpt, viewer::text_button},
    theme::Palette,
};
use bytebite_code_native_client::delivery::ReviewComment;
use gpui::{
    App, Context, Entity, FocusHandle, KeyDownEvent, Render, Subscription, WeakEntity, Window, div,
    prelude::*, px,
};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use std::rc::Rc;

const LIMIT: usize = 16_000;

/// The lines of a file that a comment is about. It stands under the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::inspector) struct Place {
    pub from: usize,
    pub to: usize,
}

pub(in crate::inspector) struct CommentEditor {
    owner: WeakEntity<Inspector>,
    path: String,
    place: Place,
    excerpt: Excerpt,
    /// "Line 14", as it was when the comment was opened.
    lines: String,
    input: Entity<TextareaState>,
    /// The file no longer has the lines that this comment was opened on.
    outdated: bool,
    failed: bool,
    back: FocusHandle,
    _typing: Subscription,
}

/// Whether the message draft can take a comment now. Only its owner knows.
pub(in crate::inspector) type DraftCheck = Rc<dyn Fn(&App) -> bool>;

impl CommentEditor {
    pub(in crate::inspector) fn input(&self) -> &Entity<TextareaState> {
        &self.input
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(in crate::inspector) fn outdated(&self) -> bool {
        self.outdated
    }

    fn too_long(&self, cx: &App) -> bool {
        self.input.read(cx).value().encode_utf16().count() > LIMIT
    }

    fn ready(&self, cx: &App) -> bool {
        !self.input.read(cx).value().trim().is_empty()
            && !self.too_long(cx)
            && self.draft_available(cx)
    }

    fn draft_available(&self, cx: &App) -> bool {
        self.owner
            .upgrade()
            .is_some_and(|owner| owner.read(cx).draft_available(cx))
    }

    pub(in crate::inspector) fn submit(&self, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let comment = ReviewComment::Diff {
            path: self.path.clone(),
            layer: "uncommitted".into(),
            section_index: 0,
            label: self.excerpt.label.clone(),
            diff: self.excerpt.diff.clone(),
            comment: self.input.read(cx).value().trim().into(),
        };
        let _ = self.owner.update(cx, |owner, cx| {
            if let Some(session) = &owner.session {
                cx.emit(InspectorEvent::Comment {
                    session_id: session.id.clone(),
                    workspace: session.workspace.clone(),
                    comment,
                });
            }
        });
    }

    fn cancel(&self, window: &mut Window, cx: &mut Context<Self>) {
        // The owner cannot read this editor while the editor handles its event.
        let back = self.back.clone();
        let _ = (self.owner).update(cx, |owner, cx| owner.cancel_comment(&back, window, cx));
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        if self.input.read(cx).is_composing() || mods.shift || mods.alt {
            return;
        }
        match event.keystroke.key.as_str() {
            "enter" if mods.secondary(cx) => {
                if !event.is_held {
                    self.submit(cx);
                }
            }
            // What was written is thrown away only by Cancel.
            "escape" if !mods.modified() => {
                if self.input.read(cx).value().is_empty() {
                    self.cancel(window, cx);
                } else {
                    self.back.focus(window, cx);
                }
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn driver_state(&self, cx: &App) -> serde_json::Value {
        serde_json::json!({
            "label": self.excerpt.label,
            "diff": self.excerpt.diff.chars().take(128).collect::<String>(),
            "comment": self.input.read(cx).value().chars().take(128).collect::<String>()
        })
    }
}

impl Render for CommentEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(cx);
        let small = px((p.ui_size - 2.).max(10.));
        let writing = gpui::Focusable::focus_handle(&self.input, cx).is_focused(window);
        let note = |text: &'static str, color| {
            div()
                .px(px(6.))
                .text_size(small)
                .line_height(px(16.))
                .text_color(color)
                .child(text)
        };
        let add = cx.weak_entity();
        let add = text_button(
            "add-review",
            "Add to message",
            true,
            self.ready(cx),
            p,
            move |_, cx| {
                let _ = add.update(cx, |this, cx| this.submit(cx));
            },
        );
        #[cfg(feature = "driver")]
        let add = add.key_context("DriverAddReview");
        let cancel = cx.weak_entity();
        let cancel = text_button(
            "cancel-review",
            "Cancel",
            false,
            true,
            p,
            move |window, cx| {
                let _ = cancel.update(cx, |this, cx| this.cancel(window, cx));
            },
        );
        div()
            .id("line-comment")
            .occlude()
            .capture_key_down(cx.listener(Self::key))
            .flex()
            .flex_col()
            .gap(px(4.))
            .w_full()
            .p(px(8.))
            .rounded(px(8.))
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .shadow(p.floating_shadow())
            .text_color(p.foreground)
            .child(
                div()
                    .rounded(px(6.))
                    .when(writing && window.last_input_was_keyboard(), |area| {
                        area.shadow(p.focus_ring())
                    })
                    .child(
                        Textarea::new(&self.input)
                            .appearance(false)
                            .px(px(6.))
                            .py(px(4.))
                            .text_size(px(p.ui_size))
                            .line_height(px(20.))
                            .aria_label("Comment"),
                    ),
            )
            .when(self.outdated, |form| {
                form.child(note(
                    "These lines changed. The comment keeps the ones it was written on.",
                    p.warning,
                ))
            })
            .when(self.too_long(cx), |form| {
                form.child(note(
                    "Enter a comment of up to 16,000 characters.",
                    p.danger,
                ))
            })
            .when(!self.draft_available(cx), |form| {
                form.child(note(
                    "Finish sending or editing the queued message before adding this comment.",
                    p.muted,
                ))
            })
            .when(self.failed, |form| {
                form.child(note(
                    "Could not add this comment to the current draft. Check the session and try again.",
                    p.danger,
                ))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .px(px(6.))
                            .text_size(small)
                            .line_height(px(16.))
                            .text_color(p.muted)
                            .child(self.lines.clone()),
                    )
                    .child(cancel)
                    .child(add),
            )
    }
}

impl Inspector {
    /// Tells the editor whether the draft is busy. Read while it is drawn.
    pub fn set_draft_check(&mut self, check: impl Fn(&App) -> bool + 'static) {
        self.draft_check = Some(Rc::new(check));
    }

    fn draft_available(&self, cx: &App) -> bool {
        self.session.as_ref().is_some_and(|s| !s.archived)
            && self.draft_check.as_ref().is_none_or(|check| check(cx))
    }

    /// Lines stay readable in an archived session, but nothing can take a comment.
    pub(in crate::inspector) fn can_comment(&self) -> bool {
        self.error.is_none()
            && self
                .session
                .as_ref()
                .is_some_and(|session| !session.archived)
    }

    /// The comment of the open file, if one is being written, and its lines.
    pub(in crate::inspector) fn comment_here(
        &self,
        cx: &App,
    ) -> Option<(Entity<CommentEditor>, Place)> {
        let entity = self.editor.as_ref()?;
        let editor = entity.read(cx);
        (matches!(self.screen.location, Location::File { .. })
            && editor.path == self.screen.page.title)
            .then(|| (entity.clone(), editor.place))
    }

    pub(in crate::inspector) fn write_comment(
        &mut self,
        place: Place,
        back: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = &self.screen.page;
        let Some(source) = page.source.as_ref().filter(|_| self.can_comment()) else {
            return;
        };
        let excerpt = match source.excerpt(place.from, place.to, self.screen.show_changes) {
            Ok(excerpt) => excerpt,
            Err(message) => {
                self.screen.page.notice = message.into();
                cx.notify();
                return;
            }
        };
        let (path, lines) = (page.title.clone(), source.spoken(place.from, place.to));
        // Only one is written at a time. Another line takes over its text.
        let input = match self.editor.take() {
            Some(editor) => editor.read(cx).input.clone(),
            None => cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(2)
                    .placeholder("Ask for a change or leave a note")
            }),
        };
        if !input.read(cx).value().is_empty() {
            self.keep_current_file(cx);
        }
        let owner = cx.weak_entity();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.editor = Some(cx.new::<CommentEditor>(|cx| CommentEditor {
            owner,
            path,
            place,
            excerpt,
            lines,
            outdated: false,
            failed: false,
            back,
            _typing: cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let _ = this
                        .owner
                        .update(cx, |owner, cx| owner.keep_current_file(cx));
                    cx.notify();
                }
            }),
            input,
        }));
        cx.notify();
    }

    pub(in crate::inspector) fn cancel_comment(
        &mut self,
        back: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.take().is_some() {
            back.focus(window, cx);
            cx.notify();
        }
    }

    // Keep the input and its frozen lines until the owning draft has been saved.
    pub fn comment_result(&mut self, saved: bool, _: &mut Window, cx: &mut Context<Self>) {
        if saved {
            self.editor = None;
        } else if let Some(editor) = &self.editor {
            editor.update(cx, |editor, cx| {
                editor.failed = true;
                cx.notify();
            });
        }
        cx.notify();
    }

    /// Finds the comment's lines in a file that was read again.
    pub(in crate::inspector) fn place_comment(&mut self, cx: &mut Context<Self>) {
        let Some((entity, _)) = self.comment_here(cx) else {
            return;
        };
        let Some(source) = &self.screen.page.source else {
            return;
        };
        entity.update(cx, |editor, cx| {
            let (place, same) = source.trace(editor.place, &editor.excerpt);
            editor.place = place;
            editor.outdated = !same;
            cx.notify();
        });
    }
}
