//! The question before a quit that stops work or discards something. It lies
//! over the whole window and owns its keys until it is answered.
use super::*;
use gpui_base::FocusTrapElement;

pub(in crate::desktop) struct Question {
    title: &'static str,
    detail: String,
    confirm: &'static str,
    answer: async_channel::Sender<bool>,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
}

impl Desktop {
    /// The receiver ends without an answer if the window closes first.
    pub(super) fn ask(
        &mut self,
        (title, detail, confirm): (&'static str, String, &'static str),
        window: &mut Window,
        cx: &mut Cx,
    ) -> async_channel::Receiver<bool> {
        let (answer, answered) = async_channel::bounded(1);
        let focus = cx.focus_handle();
        let previous = window.focused(cx);
        focus.focus(window, cx);
        self.question = Some(Question {
            title,
            detail,
            confirm,
            answer,
            focus,
            previous,
        });
        cx.notify();
        answered
    }

    pub(in crate::desktop) fn answer_question(
        &mut self,
        confirmed: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(question) = self.question.take() else {
            return;
        };
        if let Some(previous) = question.previous {
            previous.focus(window, cx);
        }
        let _ = question.answer.try_send(confirmed);
        cx.notify();
    }

    /// Whether the question took the key. Its buttons still receive theirs.
    pub(in crate::desktop) fn question_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        if self.question.is_none() {
            return false;
        }
        if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
            self.answer_question(false, window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
        true
    }

    pub(in crate::desktop) fn question_overlay(&self, cx: &Cx) -> Option<AnyElement> {
        let question = self.question.as_ref()?;
        let p = Palette::current(cx);
        let choice = |id: &'static str, label: &'static str, confirmed: bool| {
            button(id, label, p, cx, move |this, window, cx| {
                this.answer_question(confirmed, window, cx)
            })
            .h(px(32.))
            .px(px(12.))
            .font_weight(FontWeight::MEDIUM)
        };
        let ink = if p.dark { rgb(0x450a0a) } else { rgb(0xffffff) };
        let card = column()
            .id("quit-question")
            .w_full()
            .max_w(px(448.))
            .gap(px(16.))
            .p(px(24.))
            .rounded(px(16.))
            .border_1()
            .border_color(p.border)
            .bg(p.popover)
            .shadow(p.floating_shadow())
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            .child(
                column()
                    .gap(px(8.))
                    .child(div().font_weight(FontWeight::MEDIUM).child(question.title))
                    .child(div().text_color(p.muted).child(question.detail.clone())),
            )
            .child(
                row()
                    .justify_end()
                    .gap(px(8.))
                    .child(choice("quit-cancel", "Cancel", false))
                    .child(
                        choice("quit-confirm", question.confirm, true)
                            .bg(p.danger)
                            .text_color(ink)
                            .hover(move |button| button.bg(p.danger.opacity(0.9))),
                    ),
            );
        // Over an expanded file and a dialog of the window too.
        Some(
            gpui::deferred(
                div()
                    .id("quit-question-layer")
                    .role(Role::AlertDialog)
                    .aria_label(question.title)
                    .tab_group()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(16.))
                    .bg(black().opacity(if p.dark { 0.56 } else { 0.36 }))
                    .child(bytebite_code_native::motion::dialog(
                        "quit-question-arrives",
                        card,
                        p.motion,
                        cx,
                    ))
                    .focus_trap("quit-question-layer", &question.focus),
            )
            .with_priority(100)
            .into_any_element(),
        )
    }
}
