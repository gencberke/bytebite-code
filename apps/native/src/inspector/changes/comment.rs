//! The dialog for one comment. It owns the patch it was opened on, so reading
//! Changes again cannot move it onto replacement lines.
use super::{
    Listing, file_id, layer,
    patch::{Diff, Excerpt},
};
use crate::{
    inspector::{Inspector, InspectorEvent},
    theme::Palette,
};
use bytebite_code_contracts::{WorkspaceChangeKind, WorkspaceFileChange};
use bytebite_code_native_client::delivery::ReviewComment;
use gpui::{
    Anchor, App, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, Render, SharedString,
    Subscription, WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, WindowExt,
    button::{Button, ButtonVariants},
    dialog::DialogId,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    menu::{DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
};
use std::{rc::Rc, sync::Arc};

const LIMIT: usize = 16_000;

/// The route by section, side and number, for a comment opened from a heading.
struct Picker {
    diff: Diff,
    section: usize,
    removed: bool,
    line: Entity<InputState>,
}

pub(in crate::inspector) struct CommentEditor {
    owner: WeakEntity<Inspector>,
    file: Arc<WorkspaceFileChange>,
    excerpt: Option<Excerpt>,
    picker: Option<Picker>,
    message: Option<&'static str>,
    input: Entity<TextareaState>,
    /// The listed diff is no longer the one this comment was opened on.
    outdated: bool,
    failed: bool,
    back: FocusHandle,
    focus: FocusHandle,
    _changes: Vec<Subscription>,
}

/// The comment on screen. Without one its text stays with the session.
pub(in crate::inspector) struct Shown {
    id: DialogId,
    editor: Entity<CommentEditor>,
}

/// Whether the message draft can take a comment now. Only its owner knows.
pub(in crate::inspector) type DraftCheck = Rc<dyn Fn(&App) -> bool>;

impl CommentEditor {
    pub(in crate::inspector) fn input(&self) -> &Entity<TextareaState> {
        &self.input
    }

    fn compare(&mut self, listing: &Listing) -> bool {
        let id = file_id(&self.file);
        let listed = listing.files.iter().any(|file| {
            Arc::ptr_eq(file, &self.file) || (file_id(file) == id && file.patch == self.file.patch)
        });
        std::mem::replace(&mut self.outdated, !listed) == listed
    }

    fn too_long(&self, cx: &App) -> bool {
        self.input.read(cx).value().encode_utf16().count() > LIMIT
    }

    fn ready(&self, cx: &App) -> bool {
        self.excerpt.is_some()
            && !self.input.read(cx).value().trim().is_empty()
            && !self.too_long(cx)
            && self.draft_available(cx)
    }

    fn draft_available(&self, cx: &App) -> bool {
        self.owner
            .upgrade()
            .is_some_and(|owner| owner.read(cx).draft_available(cx))
    }

    fn start(&self, window: &mut Window, cx: &mut App) {
        match &self.picker {
            Some(picker) if self.excerpt.is_none() => {
                picker.line.update(cx, |line, cx| line.focus(window, cx))
            }
            _ => self.input.update(cx, |input, cx| input.focus(window, cx)),
        }
    }

    fn pick(&mut self, change: impl FnOnce(&mut Picker), cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        change(picker);
        let text = picker.line.read(cx).value();
        let text = text.trim();
        (self.excerpt, self.message) = (None, None);
        cx.notify();
        if text.is_empty() {
            return;
        }
        let line = text
            .parse()
            .ok()
            .and_then(|number| picker.diff.find(picker.section, picker.removed, number));
        match line.map(|line| picker.diff.excerpt(line..=line)) {
            Some(Ok(excerpt)) => self.excerpt = Some(excerpt),
            Some(Err(message)) => self.message = Some(message),
            None => self.message = Some("That line is not shown on this side of the diff."),
        }
    }

    pub(super) fn submit(&self, cx: &mut Context<Self>) {
        let Some(excerpt) = self.excerpt.clone().filter(|_| self.ready(cx)) else {
            return;
        };
        let comment = ReviewComment::Diff {
            path: self.file.path.clone(),
            layer: layer(&self.file.layer).to_ascii_lowercase(),
            section_index: excerpt.section,
            label: excerpt.label,
            diff: excerpt.diff,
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
        let _ = self
            .owner
            .update(cx, |owner, cx| owner.cancel_comment(window, cx));
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        let submit = if cfg!(target_os = "macos") {
            mods.platform
        } else {
            mods.control
        };
        if event.keystroke.key != "enter"
            || !submit
            || mods.shift
            || mods.alt
            || self.input.read(cx).is_composing()
        {
            return;
        }
        cx.stop_propagation();
        if !event.is_held {
            self.submit(cx);
        }
    }

    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn driver_state(&self, cx: &App) -> serde_json::Value {
        let excerpt = self.excerpt.as_ref();
        serde_json::json!({
            "label": excerpt.map(|e| &e.label),
            "diff": excerpt.map(|e| e.diff.chars().take(128).collect::<String>()),
            "comment": self.input.read(cx).value().chars().take(128).collect::<String>()
        })
    }

    /// The form of a select in Settings, at the height of a dialog's fields.
    fn select<T: Copy + PartialEq + 'static>(
        name: &'static str,
        selected: T,
        choices: Vec<(T, SharedString)>,
        p: Palette,
        cx: &Context<Self>,
        change: impl Fn(&mut Picker, T) + Clone + 'static,
    ) -> Div {
        let current = choices
            .iter()
            .find(|(value, _)| *value == selected)
            .map(|(_, label)| label.clone())
            .unwrap_or_default();
        let weak = cx.weak_entity();
        let button = Button::new(name)
            .w_full()
            .h(px(32.))
            .px(px(12.))
            .rounded(px(8.))
            .bg(field(p))
            .border_color(p.input)
            .text_color(p.foreground)
            .accessibility_label(format!("{name}, {current}"))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(p.ui_size))
                    .line_height(px(20.))
                    .font_weight(FontWeight::NORMAL)
                    .child(div().flex_1().min_w_0().truncate().child(current))
                    .child(crate::inspector::tabs::strip::glyph(
                        "chevron-down-md",
                        14.,
                        p.muted,
                    )),
            )
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |mut menu, _, _| {
                menu = menu.max_h(px(320.)).scrollable(true);
                for (value, label) in &choices {
                    let (value, weak, change) = (*value, weak.clone(), change.clone());
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(value == selected)
                            .on_click(move |_, _, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.pick(|picker| change(picker, value), cx)
                                });
                            }),
                    );
                }
                menu
            });
        div().flex_1().min_w_0().child(button)
    }

    fn line_picker(picker: &Picker, p: Palette, cx: &Context<Self>) -> Div {
        let sections = picker.diff.sections();
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(sections > 1, |row| {
                let choices = (0..sections)
                    .map(|section| (section, format!("Section {}", section + 1).into()))
                    .collect();
                row.child(Self::select(
                    "Diff section",
                    picker.section,
                    choices,
                    p,
                    cx,
                    |picker, section| picker.section = section,
                ))
            })
            .child(Self::select(
                "Diff side",
                picker.removed,
                vec![(false, "New or unchanged".into()), (true, "Removed".into())],
                p,
                cx,
                |picker, removed| picker.removed = removed,
            ))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&picker.line)
                        .h(px(32.))
                        .rounded(px(8.))
                        .bg(field(p))
                        .border_color(p.input)
                        .text_size(px(p.ui_size))
                        .aria_label("Line number"),
                ),
            )
    }
}

fn field(p: Palette) -> gpui::Hsla {
    if p.dark {
        p.foreground.opacity(0.045)
    } else {
        gpui::transparent_black()
    }
}

impl Render for CommentEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(cx);
        let note = |text: &'static str, color| div().text_color(color).child(text);
        let mut about = format!("{} · {}", self.file.path, layer(&self.file.layer));
        if let Some(excerpt) = &self.excerpt {
            about = format!("{about} · {}", excerpt.label);
        }
        let writing = gpui::Focusable::focus_handle(&self.input, cx).is_focused(window);
        let add = Button::new("add-review");
        #[cfg(feature = "driver")]
        let add = add.key_context("DriverAddReview");
        div()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .flex()
            .flex_col()
            .gap(px(16.))
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .text_color(p.foreground)
            .child(div().w_full().text_color(p.muted).child(about))
            .children(
                self.picker
                    .as_ref()
                    .map(|picker| Self::line_picker(picker, p, cx)),
            )
            .children(self.excerpt.as_ref().map(|excerpt| {
                div()
                    .id("review-excerpt")
                    .aria_label("Selected lines")
                    .w_full()
                    .max_h(px(160.))
                    .overflow_y_scrollbar()
                    .rounded(px(12.))
                    .bg(p.code)
                    .p(px(12.))
                    .font_family(crate::scene::mono_font_family(cx))
                    .text_size(px(p.code_size))
                    .line_height(px((p.code_size * 16. / 12.).round()))
                    .child(gpui_base::SelectableText::new(
                        "review-lines",
                        excerpt.diff.clone(),
                    ))
            }))
            .children(self.message.map(|text| note(text, p.muted)))
            .when(self.outdated, |form| {
                form.child(note(
                    "The diff changed. This comment will keep the original lines.",
                    p.warning,
                ))
            })
            .child(
                div()
                    .rounded(px(12.))
                    .bg(p.code)
                    .px(px(4.))
                    .when(writing, |area| area.shadow(p.focus_ring()))
                    .child(
                        Textarea::new(&self.input)
                            .appearance(false)
                            .h(px(76.))
                            .aria_label("Review comment"),
                    ),
            )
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
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        Button::new("cancel-review")
                            .h(px(32.))
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx))),
                    )
                    .child(
                        add.h(px(32.))
                            .primary()
                            .label("Add to draft")
                            .disabled(!self.ready(cx))
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    ),
            )
    }
}

impl Inspector {
    /// Tells the dialog whether the draft is busy. Read while it is drawn.
    pub fn set_draft_check(&mut self, check: impl Fn(&App) -> bool + 'static) {
        self.draft_check = Some(Rc::new(check));
    }

    fn draft_available(&self, cx: &App) -> bool {
        self.session.as_ref().is_some_and(|s| !s.archived)
            && self.draft_check.as_ref().is_none_or(|check| check(cx))
    }

    pub(super) fn write_comment(
        &mut self,
        file: Arc<WorkspaceFileChange>,
        excerpt: Option<Excerpt>,
        back: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = cx.weak_entity();
        let editor = cx.new(|cx| {
            let input = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(3)
                    .placeholder("Write a comment…")
            });
            let picker = excerpt.is_none().then(|| Picker {
                diff: Diff::new(file.clone()),
                section: 0,
                removed: file.change == WorkspaceChangeKind::Deleted,
                line: cx.new(|cx| InputState::new(window, cx).placeholder("Line")),
            });
            let mut changes = vec![cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })];
            changes.extend(picker.as_ref().map(|picker| {
                cx.subscribe(
                    &picker.line,
                    |this: &mut CommentEditor, _, event: &InputEvent, cx| {
                        if matches!(event, InputEvent::Change) {
                            this.pick(|_| (), cx);
                        }
                    },
                )
            }));
            CommentEditor {
                owner,
                file,
                excerpt,
                picker,
                message: None,
                input,
                outdated: false,
                failed: false,
                back,
                focus: cx.focus_handle(),
                _changes: changes,
            }
        });
        self.editor = Some(editor);
        cx.notify();
    }

    /// Runs after every change of the panel. The dialog is open exactly while
    /// Changes shows the session the comment belongs to, so leaving that
    /// session or closing the panel keeps the text and coming back shows it.
    pub(in crate::inspector) fn sync_comment_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self
            .editor
            .as_ref()
            .filter(|_| self.visible && self.changes_selected());
        if self.comment_dialog.as_ref().map(|shown| &shown.editor) == editor {
            return;
        }
        let editor = editor.cloned();
        self.park_comment(window, cx);
        let Some(editor) = editor else { return };
        if window.has_active_prompt() || window.has_active_dialog(cx) {
            return;
        }
        let (view, owner) = (editor.clone(), cx.weak_entity());
        let id = window.open_dialog(cx, move |dialog, _, cx| {
            let p = Palette::current(cx);
            // A press beside the dialog must not throw away what was written.
            let empty = view.read(cx).input.read(cx).value().is_empty();
            let (owner, view) = (owner.clone(), view.clone());
            let closing = view.entity_id();
            dialog
                .title("Comment on diff")
                .centered()
                .w(px(512.))
                .bg(p.popover)
                .p(px(24.))
                .rounded(px(16.))
                .overlay_closable(empty)
                .on_ok(|_, _, _| false)
                .on_close(move |_, window, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        if this
                            .editor
                            .as_ref()
                            .is_some_and(|editor| editor.entity_id() == closing)
                        {
                            this.cancel_comment(window, cx);
                        }
                    });
                })
                .child(view)
        });
        editor.update(cx, |editor, cx| editor.start(window, cx));
        self.comment_dialog = Some(Shown { id, editor });
    }

    /// Closes the dialog of this panel, if one is open, and keeps its text. Call
    /// it before the panel goes away, because the message field refuses the
    /// focus while a dialog is open.
    pub fn park_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Shown { id, editor }) = self.comment_dialog.take() else {
            return;
        };
        // Closing returns the focus to where it was before. Whoever took it
        // from the dialog in the meantime keeps it.
        let taken = window
            .focused(cx)
            .filter(|_| !editor.read(cx).focus.contains_focused(window, cx));
        window.close_dialog_by_id(id, cx);
        if let Some(focus) = taken {
            focus.focus(window, cx);
        }
    }

    pub(super) fn cancel_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.take() {
            self.park_comment(window, cx);
            editor.read(cx).back.clone().focus(window, cx);
            cx.notify();
        }
    }

    // Keep the input and its frozen diff until the owning draft has been saved.
    pub fn comment_result(&mut self, saved: bool, window: &mut Window, cx: &mut Context<Self>) {
        if saved {
            self.editor = None;
            self.park_comment(window, cx);
        } else if let Some(editor) = &self.editor {
            editor.update(cx, |editor, cx| {
                editor.failed = true;
                cx.notify();
            });
        }
        cx.notify();
    }

    /// Call after a read of Changes was installed.
    pub(in crate::inspector) fn compare_comment(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.clone() {
            let listing = &self.screen.page.changes;
            editor.update(cx, |editor, cx| {
                if editor.compare(listing) {
                    cx.notify();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The picker reads the patch it opened on, so the field alone decides.
    #[gpui::test]
    fn a_heading_comment_takes_the_line_named_by_number_and_side(cx: &mut gpui::TestAppContext) {
        let files = vec![super::super::tests::edit("a", "one")];
        let (view, cx) = super::super::tests::open(files, cx);
        view.update_in(cx, |view, window, cx| {
            let file = view.screen.page.changes.files[0].clone();
            view.write_comment(file, None, cx.focus_handle(), window, cx);
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone().unwrap());
        let line = editor.read_with(cx, |editor, _| editor.picker.as_ref().unwrap().line.clone());
        let mut write = |text: &'static str| {
            line.update_in(cx, |line, window, cx| line.set_value(text, window, cx));
            line.update(cx, |_, cx| cx.emit(InputEvent::Change));
            cx.run_until_parked();
            editor.read_with(cx, |editor, _| {
                (
                    editor.excerpt.as_ref().map(|e| e.label.clone()),
                    editor.message,
                )
            })
        };
        assert_eq!(write("1"), (Some("+1".into()), None));
        let (excerpt, message) = write("7");
        assert!(excerpt.is_none() && message.is_some());
    }
}
