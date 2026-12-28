//! The current session control is the authority for each response. A delegated
//! request is displayed in the ancestor dock but stays owned by its child.
mod controls;
mod questions;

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
    // Submitted steps can be reviewed before their editors are mounted.
    recorded_text: Vec<bool>,
    submitted: Option<Submission>,
    question: Option<questions::State>,
}

impl Form {
    fn new(target: Arc<Target>, through: u32, window: &mut Window, cx: &mut App) -> Self {
        let mut form = Self {
            instance: id(),
            target,
            through,
            selections: vec![],
            editors: vec![],
            recorded_text: vec![],
            submitted: None,
            question: None,
        };
        if let Some(question) = &form.target.request.question {
            form.question = Some(questions::State::new(cx));
            let count = question.questions.len();
            if count <= 128 {
                form.selections.resize_with(count, Vec::new);
                form.editors.resize_with(count, || None);
                if let Some(answers) = &question.answers {
                    form.recorded_text.resize(count, false);
                    for (i, q) in question.questions.iter().enumerate() {
                        if let Some(a) = answers.iter().find(|a| a.question_id == q.id) {
                            form.selections[i].clone_from(&a.option_ids);
                            form.recorded_text[i] = q.allow_free_text && !a.text.trim().is_empty();
                        }
                    }
                }
                form.ensure_editor(0, window, cx);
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
                        .map_or_else(String::new, |e| e.read(cx).text().to_string()),
                })
                .collect(),
        )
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
        actionable(&expected.request) && self.displayed_target(key, expected)
    }

    fn displayed_target(&self, key: TabId, expected: &Target) -> bool {
        self.responses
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
            form.cancel_advance();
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
        let height = (window.viewport_size().height.as_f32() * 0.46).clamp(210., 560.);
        let mut cards = column()
            .id(format!("request-{key}"))
            .max_h(px(height))
            .overflow_y_scroll()
            .w_full()
            .gap(px(8.));
        for (index, target) in dock.targets.iter().enumerate() {
            if self.active_conversation(key) && target.request.question.is_some() {
                self.mount_question(key, target, index == 0, window, cx);
            }
            let card = if target.request.question.is_some() {
                self.question_card(key, target, height, window, cx)
            } else {
                self.response_card(key, target, cx)
            };
            cards = cards.child(card);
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
        card
    }
}
