//! The current session control is the authority for each response. A delegated
//! request is displayed in the ancestor dock but stays owned by its child.
mod controls;
mod questions;

use super::*;
use crate::activity::{Indicator, state::SessionState};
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
    focus: FocusHandle,
    pane: Option<TabId>,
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
            focus: cx.focus_handle(),
            pane: None,
            target,
            through,
            selections: vec![],
            editors: vec![],
            recorded_text: vec![],
            submitted: None,
            question: None,
        };
        if let Some(question) = &form.target.request.question {
            form.question = Some(questions::State::new());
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
        // The tray above the composer frames the cards and scrolls them.
        let mut cards = column().id(format!("request-{key}")).flex_none().w_full();
        for (index, target) in dock.targets.iter().enumerate() {
            if self.active_conversation(cx) {
                self.mount_request(target, window, cx);
            }
            let card = if target.request.question.is_some() {
                self.question_card(target, window, cx)
            } else {
                self.response_card(target, window, cx)
            };
            cards = cards.child(
                div()
                    .w_full()
                    .flex_none()
                    .when(index > 0, |part| part.border_t_1().border_color(p.border))
                    .child(card),
            );
        }
        if waiting {
            cards = cards.child(
                caption("Waiting for the latest request status…", p)
                    .px(px(16.))
                    .py(px(12.)),
            );
        }
        if !dock.failed.is_empty() {
            let failed = dock.failed;
            cards = cards.child(
                row()
                    .gap(px(8.))
                    .px(px(16.))
                    .py(px(12.))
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

    /// The Turn whose work ends with the lines of the waiting requests. They
    /// stand above the composer while it is not loaded.
    pub(super) fn awaits_in(&self, index: usize) -> bool {
        self.history.as_ref().is_some_and(|h| {
            index + 1 == h.turns.len() && !h.has_newer && h.turns[index].status.is_active()
        })
    }

    /// The conversation's own line for each request that waits in the tray.
    pub(super) fn awaiting_rows(&self, cx: &App) -> Vec<AnyElement> {
        let Some(control) = self.request_control(cx) else {
            return vec![];
        };
        let p = Palette::current(cx);
        let pending = control
            .pending_requests
            .iter()
            .filter(|request| request.status == RequestStatus::Pending);
        let mut rows: Vec<_> = pending.collect();
        rows.sort_by_key(|request| request.question.is_some());
        rows.into_iter()
            .map(|request| {
                let (state, label, title) = match &request.question {
                    None => (
                        SessionState::NeedsApproval,
                        "Awaiting approval:",
                        match request.subject.as_str() {
                            "" => request.title.clone(),
                            subject => format!("{} {subject}", request.title),
                        },
                    ),
                    Some(group) if group.questions.len() > 1 => (
                        SessionState::NeedsAnswer,
                        "Awaiting answers:",
                        format!("{} questions", group.questions.len()),
                    ),
                    Some(group) => (
                        SessionState::NeedsAnswer,
                        "Awaiting answer:",
                        group
                            .questions
                            .first()
                            .map_or("Question from the agent", |q| q.prompt.as_str())
                            .to_owned(),
                    ),
                };
                let title = named(request.child_title.as_deref(), &title).replace('\n', " ");
                row()
                    .min_h(px(28.))
                    .min_w_0()
                    .gap(px(4.))
                    .px(px(4.))
                    .text_size(px(p.ui_size))
                    .text_color(p.chat_faint())
                    .children(Indicator::for_state(state, None, p).map(Indicator::line))
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .gap(px(8.))
                            .child(div().flex_none().text_color(p.foreground).child(label))
                            .child(div().min_w_0().truncate().child(title)),
                    )
                    .into_any_element()
            })
            .collect()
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
        let focus = form.focus.clone();
        let slot = &form.instance.clone();
        let busy = form.submitted.is_some() || !actionable(request);
        let choice = form.approval_choice().map(str::to_owned);
        let uncertain = request.uncertain || form.submitted.as_ref().is_some_and(|s| s.unconfirmed);
        let mut card = column()
            .flex_shrink_0()
            .w_full()
            .text_size(px(p.ui_size))
            .line_height(relative(10. / 7.))
            .child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .px(px(16.))
                    .pt(px(16.))
                    .children(
                        Indicator::for_state(SessionState::NeedsApproval, None, p)
                            .map(|mark| mark.line().mt(px(2.))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .font_weight(FontWeight::MEDIUM)
                            .child(named(target.child(), &request.title)),
                    ),
            );
        let code_font = crate::scene::mono_font_family(cx);
        let code = |text: &str| {
            div()
                .w_full()
                .whitespace_normal()
                .font_family(code_font.clone())
                .bg(p.code)
                .rounded(px(12.))
                .px(px(12.))
                .py(px(8.))
                .text_size(px(p.code_size))
                .line_height(relative(1.5))
                .child(text.to_owned())
        };
        let mut body = column()
            .id(format!("approval-body-{key}-{slot}"))
            .max_h(px(288.))
            .overflow_y_scroll()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(8.))
            .text_color(p.muted)
            .w_full();
        if !request.subject.is_empty() {
            body = body.child(if request.is_command {
                code(&request.subject).text_color(p.code_text())
            } else {
                div().child(request.subject.clone())
            });
        }
        if !request.reason.is_empty() {
            body = body.child(labelled("Reason: ", &request.reason, p));
        }
        if !request.scope.is_empty() {
            body = body.child(
                row()
                    .items_start()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex_none()
                            .text_color(p.foreground)
                            .child("Needs access to:"),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_normal()
                            .font_family(code_font.clone())
                            .text_size(px(p.code_size))
                            .child(request.scope.clone()),
                    ),
            );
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
                .mx(px(-6.))
                .px(px(6.))
                .flex_none()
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
                    let label = format!("{}: ", option.label);
                    body = body.child(labelled(&label, &option.detail, p));
                }
                if !request.details.is_empty() {
                    body = body.child(code(&request.details));
                }
            }
        }
        card = card.child(body);
        let mut options = row()
            .w_full()
            .flex_wrap()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(12.))
            .pb(px(16.));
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
            card = card.child(
                caption(
                    if request.uncertain {
                        "Delivery is unconfirmed. Check the request before continuing."
                    } else {
                        "Delivery is unconfirmed."
                    },
                    p,
                )
                .px(px(16.))
                .pb(px(12.)),
            );
        } else if busy && choice.is_none() {
            card = card.child(
                caption("Waiting for confirmation…", p)
                    .px(px(16.))
                    .pb(px(12.)),
            );
        }
        if self.active_conversation(cx) {
            div().w_full().child(
                card.id(format!("approval-card-{slot}"))
                    .role(Role::Group)
                    .aria_label("Approval from the agent")
                    .track_focus(&focus)
                    .tab_group()
                    .tab_stop(false)
                    .focus_visible(move |s| s.shadow(p.focus_ring())),
            )
        } else {
            card
        }
    }
}

/// A request of a delegated session names it first.
fn named(child: Option<&str>, title: &str) -> String {
    child.map_or_else(|| title.to_owned(), |child| format!("{child}: {title}"))
}

/// One paragraph whose label stands out from what it says.
fn labelled(label: &str, text: &str, p: Palette) -> Div {
    let ink = HighlightStyle {
        color: Some(p.foreground),
        ..Default::default()
    };
    div()
        .w_full()
        .whitespace_normal()
        .child(StyledText::new(format!("{label}{text}")).with_highlights([(0..label.len(), ink)]))
}
