//! The current session control is the authority for each response. A delegated
//! request is displayed in the ancestor dock but stays owned by its child.
mod controls;

use super::*;
use bytebite_code_contracts::{ApprovalRequest, RequestStatus, SessionControl};
use bytebite_code_native::answers::{actionable, valid_answer};
pub(super) use controls::Responses;
use controls::Target;
use gpui_component::input::{Input, InputState};

struct Submission {
    command: Box<Command>,
    unconfirmed: bool,
}
impl Submission {
    fn retry(&self) -> Option<&Command> {
        (self.unconfirmed && matches!(self.command.as_ref(), Command::AnswerQuestion { .. }))
            .then_some(self.command.as_ref())
    }
}
struct Form {
    // Never reuse a pressed control when an earlier card disappears.
    instance: String,
    target: Arc<Target>,
    through: u32,
    selections: Vec<Vec<String>>,
    editors: Vec<Option<Entity<InputState>>>,
    submitted: Option<Submission>,
}

impl Form {
    fn new(target: Arc<Target>, through: u32, window: &mut Window, cx: &mut App) -> Self {
        let mut form = Self {
            instance: id(),
            target,
            through,
            selections: vec![],
            editors: vec![],
            submitted: None,
        };
        if let Some(question) = &form.target.request.question {
            for q in question.questions.iter().take(128) {
                form.selections.push(vec![]);
                form.editors.push(
                    q.allow_free_text.then(|| {
                        cx.new(|cx| InputState::new(window, cx).placeholder("Your answer"))
                    }),
                );
            }
        }
        form
    }

    fn answers(&self, cx: &App) -> Option<Vec<QuestionAnswer>> {
        let questions = &self.target.request.question.as_ref()?.questions;
        if questions.is_empty() || questions.len() != self.editors.len() {
            return None;
        }
        Some(
            questions
                .iter()
                .enumerate()
                .map(|(index, q)| QuestionAnswer {
                    question_id: q.id.clone(),
                    option_ids: self.selections[index].clone(),
                    text: self.editors[index]
                        .as_ref()
                        .map_or_else(String::new, |e| e.read(cx).value().to_string()),
                })
                .collect(),
        )
    }

    fn choose(&mut self, index: usize, option: &str, window: &mut Window, cx: &mut Cx) {
        let Some(q) = self
            .target
            .request
            .question
            .as_ref()
            .and_then(|r| r.questions.get(index))
        else {
            return;
        };
        if self.submitted.is_some() || !q.options.iter().any(|o| o.id == option) {
            return;
        }
        let choices = &mut self.selections[index];
        if let Some(pos) = choices.iter().position(|o| o == option) {
            choices.remove(pos);
        } else {
            if !q.multi_select {
                choices.clear();
                if let Some(editor) = &self.editors[index] {
                    editor.update(cx, |e, cx| e.set_value("", window, cx));
                }
            }
            choices.push(option.into());
        }
        cx.notify();
    }
}

impl Desktop {
    fn request_control(&self, key: TabId) -> Option<&SessionControl> {
        let tab = self.tabs.get(&key)?;
        let control = tab.control()?;
        (self.online
            && !self.closing()
            && tab.archive.is_none()
            && tab.opening.is_none()
            && self.visible_conversation(key)
            && !self
                .model
                .snapshot
                .storage
                .as_ref()
                .is_some_and(|s| s.error.is_some())
            && tab.session.as_ref() == Some(&control.session_id)
            && control.session_id == control.summary.id
            && self.model.session(&control.session_id).is_some()
            && control.epoch == self.model.snapshot.epoch)
            .then_some(control)
    }

    fn current(&self, key: TabId, expected: &Target) -> bool {
        self.responses
            .forms
            .get(&expected.key)
            .is_some_and(|form| form.submitted.is_none())
            && self.live_target(key, expected)
    }

    fn live_target(&self, key: TabId, expected: &Target) -> bool {
        actionable(&expected.request)
            && self
                .responses
                .forms
                .get(&expected.key)
                .is_some_and(|form| form.target.request == expected.request)
            && self.request_control(key).is_some_and(|control| {
                self.responses
                    .dock(control)
                    .targets
                    .iter()
                    .any(|t| t.as_ref() == expected)
            })
    }

    fn answer(&mut self, key: TabId, expected: &Target, option: Option<String>, cx: &mut Cx) {
        if !self.current(key, expected) {
            self.notice =
                Some("This request changed. Review the current request before answering.".into());
            cx.notify();
            return;
        }
        let answers = self.responses.forms[&expected.key].answers(cx);
        let Some(command) = expected.command(id(), option, answers) else {
            self.notice=Some("Review each required question. For single choice, pick one option or enter your own answer.".into());
            cx.notify();
            return;
        };
        self.submit_response(command, expected, cx);
    }

    fn submit_response(&mut self, command: Command, expected: &Target, cx: &mut Cx) {
        if self.send(command.clone(), cx)
            && let Some(form) = self.responses.forms.get_mut(&expected.key)
        {
            form.submitted = Some(Submission {
                command: Box::new(command),
                unconfirmed: false,
            });
        }
        cx.notify();
    }

    pub(super) fn request_card(
        &mut self,
        key: TabId,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Option<AnyElement> {
        let control = self.request_control(key)?;
        let dock = self.responses.dock(control);
        let root = self.tabs[&key].control()?;
        self.responses.reconcile(root);
        for target in &dock.targets {
            self.responses.prepare(target.clone(), root, window, cx);
        }
        let p = self.palette;
        let waiting = dock.waiting || !dock.missing.is_empty();
        self.read_children(dock.missing, cx);
        if dock.targets.is_empty() && !waiting && dock.failed.is_empty() {
            return None;
        }
        let mut cards = column()
            .id(format!("request-{key}"))
            .max_h(px(305.))
            .overflow_y_scroll()
            .w_full()
            .gap(px(8.));
        for target in &dock.targets {
            cards = cards.child(self.response_card(key, target, cx));
        }
        if waiting {
            cards = cards.child(caption("Waiting for the latest request status…", p));
        }
        if !dock.failed.is_empty() {
            let failed = dock.failed;
            cards = cards.child(
                row()
                    .gap(px(8.))
                    .child(caption("Could not verify a delegated request.", p))
                    .child(button(
                        format!("request-retry-{key}"),
                        "Retry",
                        p,
                        cx,
                        move |this, _, cx| {
                            this.responses.retry(&failed);
                            cx.notify();
                        },
                    )),
            );
        }
        Some(cards.into_any_element())
    }

    fn response_card(&self, key: TabId, target: &Arc<Target>, cx: &Cx) -> Div {
        let p = self.palette;
        let request = &target.request;
        let form = &self.responses.forms[&target.key];
        let slot = &form.instance;
        let busy = form.submitted.is_some() || !actionable(request);
        let mut card = column()
            .flex_shrink_0()
            .w_full()
            .rounded(px(16.))
            .bg(p.panel)
            .border_1()
            .border_color(p.border)
            .p(px(14.))
            .gap(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(request.title.clone()),
            );
        if let Some(title) = &target.title {
            card = card.child(caption(title.clone(), p));
        }
        if let Some(child) = &request.child_title {
            card = card.child(caption(child.clone(), p));
        }
        for value in [
            &request.subject,
            &request.reason,
            &request.scope,
            &request.details,
        ] {
            if !value.trim().is_empty() {
                card = card.child(
                    div()
                        .w_full()
                        .when(request.is_command, |el| {
                            el.font_family(
                                theme::Fonts::from_settings(&self.model.settings)
                                    .code
                                    .families[0],
                            )
                            .bg(p.code)
                            .rounded(px(7.))
                            .p(px(8.))
                            .text_size(px(p.code_size))
                        })
                        .child(value.clone()),
                );
            }
        }
        if let Some(submission) = &form.submitted
            && submission.unconfirmed
        {
            card = card.child(caption("Delivery is unconfirmed.", p));
            if submission.retry().is_some() && actionable(request) {
                let expected = target.clone();
                card = card.child(button(
                    format!("retry-answer-{key}-{slot}"),
                    "Retry answer",
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.live_target(key, &expected)
                            && let Some(command) = this.responses.forms[&expected.key]
                                .submitted
                                .as_ref()
                                .and_then(Submission::retry)
                                .cloned()
                        {
                            this.submit_response(command, &expected, cx);
                        }
                    },
                ));
            }
            return card;
        }
        if busy {
            return card.child(caption(
                if request.uncertain {
                    "Delivery is unconfirmed. Check the request before continuing."
                } else {
                    "Waiting for confirmation…"
                },
                p,
            ));
        }
        if let Some(questions) = &request.question {
            for (index, q) in questions.questions.iter().take(128).enumerate() {
                if let Some(header) = &q.header {
                    card = card.child(caption(header.clone(), p));
                }
                card = card.child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(q.prompt.clone()),
                );
                if q.optional {
                    card = card.child(caption("Optional", p));
                }
                if q.multi_select {
                    card = card.child(caption("Select all that apply.", p));
                }
                for (n, option) in q.options.iter().enumerate() {
                    let selected = form.selections[index].contains(&option.id);
                    let option_id = option.id.clone();
                    let expected = target.clone();
                    let select = action(
                        format!("choice-{key}-{slot}-{index}-{n}"),
                        option.label.clone(),
                        p,
                        cx,
                        move |this, window, cx| {
                            if this.current(key, &expected)
                                && let Some(form) = this.responses.forms.get_mut(&expected.key)
                            {
                                form.choose(index, &option_id, window, cx);
                            }
                        },
                    )
                    .h_auto()
                    .min_h(px(30.))
                    .w_full()
                    .px(px(6.))
                    .gap(px(7.))
                    .when(selected, |el| el.bg(p.selected))
                    .child(mark(
                        if selected {
                            "check"
                        } else if q.multi_select {
                            "square"
                        } else {
                            "circle"
                        },
                        14.,
                        p.muted,
                    ))
                    .child(
                        column()
                            .flex_1()
                            .child(option.label.clone())
                            .when_some(option.description.clone(), |el, note| {
                                el.child(caption(note, p))
                            }),
                    );
                    card = card.child(select);
                }
                if let Some(editor) = &form.editors[index] {
                    card = card.child(Input::new(editor).aria_label(q.prompt.clone()));
                }
            }
            let expected = target.clone();
            card = card.child(
                row().justify_end().child(
                    button(
                        format!("answer-{key}-{slot}"),
                        "Submit",
                        p,
                        cx,
                        move |this, _, cx| {
                            this.answer(key, &expected, None, cx);
                        },
                    )
                    .bg(p.accent)
                    .text_color(p.accent_text),
                ),
            );
        } else {
            for (index, option) in request.options.iter().enumerate() {
                let expected = target.clone();
                let option_id = option.id.clone();
                let mut entry = action(
                    format!("approval-{key}-{slot}-{index}"),
                    option.label.clone(),
                    p,
                    cx,
                    move |this, _, cx| this.answer(key, &expected, Some(option_id.clone()), cx),
                )
                .h_auto()
                .min_h(px(32.))
                .p(px(7.))
                .gap(px(8.))
                .border_1()
                .border_color(p.border)
                .child(div().child(option.label.clone()));
                if !option.detail.is_empty() {
                    entry = entry.child(caption(option.detail.clone(), p).flex_1());
                }
                card = card.child(entry);
            }
        }
        card
    }
}
