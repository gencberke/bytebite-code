//! The current session control is the authority for each response. A delegated
//! request is displayed in the ancestor dock but stays owned by its child.
mod controls;
mod questions;

use super::*;
use bytebite_code_contracts::{ApprovalRequest, RequestStatus, SessionControl};
use bytebite_code_native::answers::{actionable, valid_local_answer};
pub(super) use controls::Responses;
use controls::Target;
use conversation::ViewCx;
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
};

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
            form.selections.resize_with(count, Vec::new);
            form.editors.resize_with(count, || None);
            if let Some(answers) = &question.answers {
                let recorded: HashMap<_, _> = answers.iter().map(|a| (&a.question_id, a)).collect();
                form.recorded_text.resize(count, false);
                for (i, q) in question.questions.iter().enumerate() {
                    if let Some(a) = recorded.get(&q.id) {
                        form.selections[i].clone_from(&a.option_ids);
                        form.recorded_text[i] = q.allow_free_text && !a.text.trim().is_empty();
                    }
                }
            }
            form.ensure_editor(0, window, cx);
        }
        form
    }

    // The pending Request owns the decision after acceptance, including on
    // reconnect. Before its update arrives, show only this form's own attempt.
    fn approval_choice(&self) -> Option<&str> {
        self.target.request.selected_option.as_deref().or_else(|| {
            match self.submitted.as_ref()?.command.as_ref() {
                Command::AnswerRequest {
                    request_id,
                    option_id,
                    ..
                } if request_id == &self.target.request.id => Some(option_id.as_str()),
                _ => None,
            }
        })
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

#[cfg(feature = "driver")]
pub(in crate::desktop) struct ChildApproval<'a> {
    pub slot: &'a str,
    pub owner: &'a str,
    pub origin: &'a str,
    pub request: &'a ApprovalRequest,
}

impl Conversation {
    fn request_control(&self, cx: &App) -> Option<&SessionControl> {
        let control = self.control()?;
        (self.services.submissions.read(cx).online
            && !self.closing(cx)
            && self.archive.is_none()
            && self.opening.is_none()
            && self.visible_conversation(cx)
            && !self
                .services
                .model
                .read(cx)
                .snapshot
                .storage
                .as_ref()
                .is_some_and(|s| s.error.is_some())
            && self.session.as_ref() == Some(&control.session_id)
            && control.session_id == control.summary.id
            && self
                .services
                .model
                .read(cx)
                .session(&control.session_id)
                .is_some()
            && control.epoch == self.services.model.read(cx).snapshot.epoch)
            .then_some(control)
    }

    fn form<'a>(&self, target: &Target, cx: &'a App) -> Option<&'a Form> {
        self.responses.read(cx).forms.get(&target.key)
    }

    fn unanswered(&self, expected: &Target, cx: &App) -> bool {
        self.form(expected, cx)
            .is_some_and(|form| form.submitted.is_none())
            && self.live_target(expected, cx)
    }

    fn live_target(&self, expected: &Target, cx: &App) -> bool {
        actionable(&expected.request) && self.displayed_target(expected, cx)
    }

    fn displayed_target(&self, expected: &Target, cx: &App) -> bool {
        self.form(expected, cx)
            .is_some_and(|form| form.target.request == expected.request)
            && self.request_control(cx).is_some_and(|control| {
                let dock = self.responses.read(cx).dock(control);
                dock.targets.iter().any(|t| t.as_ref() == expected)
            })
    }

    fn answer(&self, expected: &Target, option: Option<String>, cx: &mut ViewCx) {
        if !self.unanswered(expected, cx) {
            self.services.notices.show(
                "This request changed. Review the current request before answering.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        let answers = self.form(expected, cx).and_then(|form| form.answers(cx));
        let Some(command) = expected.command(id(), option, answers) else {
            self.services.notices.show("Review each required question. For single choice, pick one option or enter your own answer.".into(), cx);
            self.changed(cx);
            return;
        };
        self.submit_response(command, expected, cx);
    }

    fn submit_response(&self, command: Command, expected: &Target, cx: &mut ViewCx) {
        let submissions = &self.services.submissions;
        if submissions.send(Purpose::Answer, command.clone(), cx) {
            self.responses.update(cx, |responses, _| {
                if let Some(form) = responses.forms.get_mut(&expected.key) {
                    form.cancel_advance();
                    form.submitted = Some(Submission {
                        command: Box::new(command),
                        unconfirmed: false,
                    });
                }
            });
        }
        self.changed(cx);
    }

    pub(super) fn request_card(&self, window: &mut Window, cx: &mut ViewCx) -> Option<AnyElement> {
        let key = self.key;
        let control = self.request_control(cx)?;
        let dock = self.responses.update(cx, |responses, cx| {
            let dock = responses.dock(control);
            responses.reconcile(control);
            for target in &dock.targets {
                responses.prepare(
                    target.clone(),
                    &control.session_id,
                    control.sequence,
                    window,
                    cx,
                );
            }
            responses.read_children(&dock.missing, &self.workspace, &self.services.model, cx);
            dock
        });
        let p = Palette::current(cx);
        let waiting = dock.waiting || !dock.missing.is_empty();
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
            if self.active_conversation(cx) && target.request.question.is_some() {
                self.mount_question(target, index == 0, window, cx);
            }
            let card = if target.request.question.is_some() {
                self.question_card(target, height, window, cx)
            } else {
                self.response_card(target, window, cx)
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
                            this.responses
                                .update(cx, |responses, _| responses.retry(&failed));
                            this.changed(cx);
                        },
                    )),
            );
        }
        Some(cards.into_any_element())
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_approval<'a>(
        &'a self,
        cx: &'a App,
    ) -> Option<(&'a str, &'a ApprovalRequest)> {
        let root = self.request_control(cx)?;
        let [request] = root.pending_requests.as_slice() else {
            return None;
        };
        if !request.is_command || request.question.is_some() {
            return None;
        }
        let dock = self.responses.read(cx).dock(root);
        let [target] = dock.targets.as_slice() else {
            return None;
        };
        let form = self.form(target, cx)?;
        (target.request == *request && form.target == *target)
            .then_some((form.instance.as_str(), request))
    }

    // Match the rendered cards in dock order, including their actual action targets.
    // An incomplete read or pending submission is never an empty dock.
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_child_approvals<'a>(
        &'a self,
        cx: &'a App,
    ) -> Option<Vec<ChildApproval<'a>>> {
        let root = self.request_control(cx)?;
        if !root.pending_requests.is_empty() {
            return None;
        }
        let dock = self.responses.read(cx).dock(root);
        let expected = root
            .summary
            .child_requests
            .iter()
            .flatten()
            .map(|child| child.requests as usize)
            .sum::<usize>();
        if dock.waiting
            || !dock.missing.is_empty()
            || !dock.failed.is_empty()
            || dock.targets.len() != expected
        {
            return None;
        }
        dock.targets
            .iter()
            .map(|target| {
                let form = self.form(target, cx)?;
                let request = &form.target.request;
                if form.target != *target
                    || form.submitted.is_some()
                    || !request.is_command
                    || request.question.is_some()
                    || !actionable(request)
                {
                    return None;
                }
                Some(ChildApproval {
                    slot: &form.instance,
                    owner: form.target.driver_owner(),
                    origin: form.target.title.as_deref()?,
                    request,
                })
            })
            .collect()
    }

    fn response_card(&self, target: &Arc<Target>, window: &mut Window, cx: &mut ViewCx) -> Div {
        let key = self.key;
        let p = Palette::current(cx);
        let request = &target.request;
        let Some(form) = self.form(target, cx) else {
            return div();
        };
        let slot = &form.instance.clone();
        let busy = form.submitted.is_some() || !actionable(request);
        let choice = form.approval_choice().map(str::to_owned);
        let uncertain = request.uncertain || form.submitted.as_ref().is_some_and(|s| s.unconfirmed);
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
        let code_font = theme::Fonts::from_settings(&self.services.model.read(cx).settings)
            .code
            .families[0];
        let code = |text: &str| {
            div()
                .w_full()
                .whitespace_normal()
                .font_family(code_font)
                .bg(p.code)
                .rounded(px(7.))
                .p(px(8.))
                .text_size(px(p.code_size))
                .child(text.to_owned())
        };
        let mut body = column()
            .id(format!("approval-body-{key}-{slot}"))
            .max_h(px(288.))
            .overflow_y_scroll()
            .gap(px(8.))
            .w_full();
        if !request.subject.is_empty() {
            body = body.child(if request.is_command {
                code(&request.subject)
            } else {
                div().child(request.subject.clone())
            });
        }
        if !request.reason.is_empty() {
            body = body.child(div().child(format!("Reason: {}", request.reason)));
        }
        if !request.scope.is_empty() {
            body = body.child(div().child(format!("Needs access to: {}", request.scope)));
        }
        if !request.details.is_empty() || request.options.iter().any(|o| !o.detail.is_empty()) {
            let id = format!("approval-details-{key}-{slot}");
            let state = window.use_keyed_state(id.clone(), cx, |_, _| false);
            let open = *state.read(cx);
            body = body.child(
                action(id, "Details", p, cx, move |this, _, cx| {
                    state.update(cx, |open, _| *open = !*open);
                    this.changed(cx);
                })
                .aria_expanded(open)
                .child("Details")
                .child(fill())
                .child(mark(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    p.muted,
                )),
            );
            if open {
                for option in request.options.iter().filter(|o| !o.detail.is_empty()) {
                    body = body.child(div().child(format!("{}: {}", option.label, option.detail)));
                }
                if !request.details.is_empty() {
                    body = body.child(code(&request.details));
                }
            }
        }
        card = card.child(body);
        let mut options = row().w_full().flex_wrap().gap(px(8.));
        for (index, option) in request.options.iter().enumerate() {
            let selected = choice.as_deref() == Some(option.id.as_str());
            let name = format!("approval-{key}-{slot}-{index}");
            #[cfg(feature = "driver")]
            let probe = acceptance::action_target(&name, cx);
            let entry = Button::new(name)
                .small()
                .map(|b| if index == 0 { b.primary() } else { b.outline() })
                .accessibility_label(option.label.clone())
                .when(!option.detail.is_empty(), |b| {
                    b.tooltip(option.detail.clone())
                })
                .disabled(busy)
                .tab_stop(!busy)
                .aria_selected(selected)
                .h_auto()
                .min_h(px(32.))
                .max_w_full()
                .when(selected, |b| {
                    let icon = mark(
                        if uncertain { "warning" } else { "clock" },
                        16.,
                        if uncertain { p.warning } else { p.foreground },
                    );
                    #[cfg(feature = "driver")]
                    let icon =
                        div()
                            .relative()
                            .size(px(16.))
                            .child(icon)
                            .when(!uncertain, |icon| {
                                icon.children(acceptance::action_target(
                                    &format!("approval-clock-{key}-{slot}-{index}"),
                                    cx,
                                ))
                            });
                    b.child(icon)
                })
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .child(option.label.clone()),
                )
                .when(!busy, |b| {
                    let expected = target.clone();
                    let option_id = option.id.clone();
                    let instance = slot.clone();
                    b.on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if !this.modal_blocks_input(window, cx)
                            && this
                                .form(&expected, cx)
                                .is_some_and(|form| form.instance == instance)
                        {
                            this.answer(&expected, Some(option_id.clone()), cx);
                        }
                    }))
                });
            #[cfg(feature = "driver")]
            let entry = entry.relative().children(probe);
            options = options.child(entry);
        }
        card = card.child(options);
        if uncertain {
            card = card.child(caption(
                if request.uncertain {
                    "Delivery is unconfirmed. Check the request before continuing."
                } else {
                    "Delivery is unconfirmed."
                },
                p,
            ));
        } else if busy && choice.is_none() {
            card = card.child(caption("Waiting for confirmation…", p));
        }
        card
    }
}
