use super::*;
use bytebite_code_contracts::{ApprovalOptionKind, ApprovalRequest, QuestionAnswer};

pub(super) use crate::answers::actionable;
use crate::answers::valid_answer;

mod drafts;
pub(super) use drafts::Drafts;

pub(super) struct Form {
    instance: Uuid,
    request: ApprovalRequest,
    fields: Vec<Field>,
}

struct Field {
    selected: Vec<String>,
    text: Option<Entity<InputState>>,
}

impl Form {
    pub(super) fn edited(&self, cx: &App) -> bool {
        self.fields.iter().any(|f| {
            !f.selected.is_empty()
                || f.text
                    .as_ref()
                    .is_some_and(|t| !t.read(cx).value().is_empty())
        })
    }

    // Partial answers are work in progress. Validate only on explicit submission.
    fn answers(&self, cx: &App) -> Option<Vec<QuestionAnswer>> {
        let questions = &self.request.question.as_ref()?.questions;
        if questions.len() != self.fields.len() {
            return None;
        }
        Some(
            questions
                .iter()
                .zip(&self.fields)
                .map(|(q, f)| QuestionAnswer {
                    question_id: q.id.clone(),
                    option_ids: f.selected.clone(),
                    text: f
                        .text
                        .as_ref()
                        .map(|t| t.read(cx).value().to_string())
                        .unwrap_or_default(),
                })
                .collect(),
        )
    }

    fn read(&self, cx: &App) -> Option<Vec<QuestionAnswer>> {
        let questions = &self.request.question.as_ref()?.questions;
        if questions.is_empty() || questions.len() > 128 {
            return None;
        }
        let answers = self.answers(cx)?;
        questions
            .iter()
            .zip(&answers)
            .all(|(q, a)| valid_answer(q, a))
            .then_some(answers)
    }
}

impl PeerView {
    pub(super) fn request_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let key = self.question_key()?;
        let view = self.session.as_ref()?;
        let pending: Vec<_> = view
            .control
            .pending_requests
            .iter()
            .filter(|r| {
                view.control
                    .latest_turn
                    .as_ref()
                    .is_some_and(|t| t.id == r.turn_id && t.status == TurnStatus::Working)
                    && actionable(r)
            })
            .collect();
        self.questions
            .retain(|_, form| pending.contains(&&form.request));
        let Some(request) = pending
            .iter()
            .find(|r| Some(&r.id) == self.request_id.as_ref())
            .or_else(|| pending.first())
            .copied()
            .cloned()
        else {
            self.request_id = None;
            return (view.control.summary.pending_requests > 0)
                .then(|| self.note("A request needs attention on the host."));
        };
        self.request_id = Some(request.id.clone());
        let revision = view.revision.clone();
        let session = view.control.session_id.clone();
        let p = self.palette;
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(p.border)
            .bg(p.panel);
        if pending.len() > 1 {
            let mut selectors = div().flex().flex_wrap().gap_1();
            for (index, other) in pending.iter().enumerate() {
                let id = other.id.clone();
                let owner = other.child_title.as_deref().unwrap_or("Session");
                selectors = selectors.child(
                    Button::new(format!("pending-{index}"))
                        .small()
                        .label(format!("{} · {owner}", index + 1))
                        .selected(id == request.id)
                        .disabled(self.sending)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.sending {
                                this.request_id = Some(id.clone());
                                cx.notify();
                            }
                        })),
                );
            }
            card = card.child(selectors);
        }
        card = card.child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(request.title.clone()),
        );
        if let Some(child) = &request.child_title {
            card = card.child(self.note(child.clone()));
        }
        for value in [
            &request.subject,
            &request.reason,
            &request.scope,
            &request.details,
        ] {
            if !value.is_empty() {
                card = card.child(value.clone());
            }
        }
        if !self.peer.permits(Scope::Respond) {
            if let Some(question) = &request.question {
                for q in &question.questions {
                    card = card.child(q.prompt.clone());
                    for option in &q.options {
                        card = card.child(self.note(option.label.clone()));
                        if let Some(detail) = &option.description {
                            card = card.child(self.note(detail.clone()));
                        }
                    }
                }
            }
            return Some(
                card.child(self.note("This computer does not have permission to answer.")),
            );
        }
        let disabled = !self.can_submit();
        if let Some(question) = &request.question {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.questions.entry(request.id.clone())
            {
                let mut answers = self.retained.questions.take(&key, &request).into_iter();
                let fields = question
                    .questions
                    .iter()
                    .map(|q| {
                        let (selected, text) = answers
                            .next()
                            .map(|a| (a.option_ids, a.text))
                            .unwrap_or_default();
                        Field {
                            selected,
                            text: q.allow_free_text.then(|| {
                                cx.new(|cx| {
                                    InputState::new(window, cx)
                                        .placeholder("Your answer")
                                        .default_value(text)
                                })
                            }),
                        }
                    })
                    .collect();
                entry.insert(Form {
                    instance: Uuid::new_v4(),
                    request: request.clone(),
                    fields,
                });
            }
            let form = self.questions.get(&request.id)?;
            let instance = form.instance;
            for (index, q) in question.questions.iter().enumerate() {
                let field = &form.fields[index];
                if let Some(header) = &q.header {
                    card = card.child(self.note(header.clone()));
                }
                card = card.child(q.prompt.clone());
                if q.multi_select {
                    card = card.child(self.note("Select all that apply."));
                }
                if q.optional {
                    card = card.child(self.note("Optional"));
                }
                for (n, option) in q.options.iter().enumerate() {
                    let id = option.id.clone();
                    let multi = q.multi_select;
                    let request_id = request.id.clone();
                    let selected = field.selected.contains(&id);
                    card = card.child(
                        Button::new(format!("answer-{index}-{n}"))
                            .small()
                            .label(option.label.clone())
                            .selected(selected)
                            .disabled(self.sending)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.sending
                                    && this.request_id.as_ref() == Some(&request_id)
                                    && let Some(form) = this.questions.get_mut(&request_id)
                                    && form.instance == instance
                                    && let Some(field) = form.fields.get_mut(index)
                                {
                                    if field.selected.contains(&id) {
                                        field.selected.retain(|v| v != &id);
                                    } else {
                                        if !multi {
                                            field.selected.clear();
                                        }
                                        field.selected.push(id.clone());
                                    }
                                    cx.notify();
                                }
                            })),
                    );
                    if let Some(d) = &option.description {
                        card = card.child(self.note(d.clone()));
                    }
                }
                if let Some(input) = &field.text {
                    card = card.child(Input::new(input).disabled(self.sending));
                }
            }
            card = card.child(Button::new("submit-answer").small().primary().label("Submit answers").disabled(disabled)
                .on_click(cx.listener(move |this,_,_,cx| {
                    if this.starting || this.question_key().as_ref()!=Some(&key){return;}
                    let Some(answers) = this.questions.get(&request.id).filter(|form| form.instance == instance && form.request == request && this.request_id.as_ref()==Some(&request.id)).and_then(|form|form.read(cx)) else {
                        this.notice=Some("Complete each required answer. For single choice, select one option or enter text.".into());
                        cx.notify();
                        return;
                    };
                    this.submit(Call::Answer {session_id:session.clone(),turn_id:request.turn_id.clone(),
                        request_id:request.id.clone(),answers},Some(request.clone()),&revision,cx);
                })));
        } else {
            for (index, opt) in request.options.iter().enumerate() {
                let label = match opt.kind {
                    Some(ApprovalOptionKind::AllowOnce) => "Allow once",
                    Some(ApprovalOptionKind::Deny) => "Deny",
                    None => continue,
                };
                if opt.id.is_empty()
                    || request.options.iter().filter(|o| o.id == opt.id).count() != 1
                {
                    continue;
                }
                let option_id = opt.id.clone();
                let reviewed = request.clone();
                let revision = revision.clone();
                let session = session.clone();
                card = card.child(
                    Button::new(format!("approval-{index}"))
                        .small()
                        .label(label)
                        .disabled(disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.submit(
                                Call::Approve {
                                    session_id: session.clone(),
                                    turn_id: reviewed.turn_id.clone(),
                                    request_id: reviewed.id.clone(),
                                    option_id: option_id.clone(),
                                },
                                Some(reviewed.clone()),
                                &revision,
                                cx,
                            );
                        })),
                );
                if !opt.detail.is_empty() {
                    card = card.child(self.note(opt.detail.clone()));
                }
            }
        }
        Some(card)
    }
}
