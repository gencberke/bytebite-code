//! Feedback follows the request, including its original position on Retry.
use super::*;
use bytebite_code_contracts::EditorOpenRequest;
use gpui::{AnyElement, Role, div, px};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorOrigin {
    Conversation,
    Panel,
}

pub enum EditorStatus {
    Opening,
    Failed(String),
    Opened(Option<String>),
}

pub struct EditorAttempt {
    pub target: Rc<EditorOpenRequest>,
    pub origin: EditorOrigin,
    pub status: EditorStatus,
}

impl EditorAttempt {
    pub fn view(
        &self,
        p: Palette,
        retry: impl Fn(&mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let mut label = self.target.path.clone();
        for n in [self.target.line, self.target.column].into_iter().flatten() {
            label.push(':');
            label.push_str(&n.to_string());
        }
        let (text, error) = match &self.status {
            EditorStatus::Opening => ("Opening file…", false),
            EditorStatus::Opened(notice) => (
                notice
                    .as_deref()
                    .unwrap_or("The editor was asked to open the file."),
                false,
            ),
            EditorStatus::Failed(message) => (message.as_str(), true),
        };
        let mut card = div()
            .id("editor-attempt")
            .role(Role::Status)
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .px_3()
            .py_2()
            .text_size(px((p.ui_size - 2.).max(11.)))
            .text_color(p.muted)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .when(error, |item| item.text_color(p.danger))
                            .child(text.to_owned()),
                    )
                    .child(div().truncate().child(label.clone())),
            )
            .child(
                Button::new("copy-editor-target")
                    .ghost()
                    .small()
                    .icon(Icon::empty().path("icons/copy.svg"))
                    .accessibility_label("Copy file target")
                    .tooltip("Copy file target")
                    .on_click(move |_, _, cx| crate::clipboard::write(label.clone(), cx)),
            );
        if error {
            let button = Button::new("retry-editor").small().label("Retry editor");
            #[cfg(feature = "driver")]
            let button = button.key_context("DriverRetryEditor");
            card = card.child(button.on_click(move |_, w, cx| retry(w, cx)));
        }
        card.into_any_element()
    }
}

impl Inspector {
    pub fn set_editor_attempt(
        &mut self,
        attempt: Option<&Rc<EditorAttempt>>,
        cx: &mut Context<Self>,
    ) {
        let next = attempt.filter(|a| a.origin == EditorOrigin::Panel);
        if !matches!((&self.editor_attempt, next), (None, None))
            && !self
                .editor_attempt
                .as_ref()
                .zip(next)
                .is_some_and(|(a, b)| Rc::ptr_eq(a, b))
        {
            self.editor_attempt = next.cloned();
            cx.notify();
        }
    }

    pub fn visible_editor_attempt(&self) -> Option<&Rc<EditorAttempt>> {
        let attempt = self.editor_attempt.as_ref()?;
        (self.visible
            && !self.loading
            && self.error.is_none()
            && self.screen.page.checked
            && matches!(&self.screen.location, Location::File { .. })
            && self.session.as_ref()?.id == attempt.target.session_id
            && self.screen.page.title == attempt.target.path)
            .then_some(attempt)
    }

    pub(super) fn editor_notice(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let attempt = self.visible_editor_attempt()?.clone();
        let owner = cx.weak_entity();
        Some(attempt.clone().view(Palette::current(cx), move |_, cx| {
            let _ = owner.update(cx, |this, cx| {
                if this
                    .visible_editor_attempt()
                    .is_some_and(|shown| Rc::ptr_eq(shown, &attempt))
                {
                    cx.emit(InspectorEvent::RetryEditor(attempt.clone()));
                }
            });
        }))
    }
}
