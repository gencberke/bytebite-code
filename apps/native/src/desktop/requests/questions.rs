//! One active prompt per request. A delayed choice may move to the next
//! prompt, but only a new, explicit action can submit the answers.
use super::*;
mod card;

pub(super) struct State {
    step: usize,
    focus: FocusHandle,
    mounted: bool,
    missing: bool,
    pane: Option<TabId>,
    input: Option<Subscription>,
    advance: Option<Task<()>>,
}

impl State {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            step: 0,
            focus: cx.focus_handle(),
            mounted: false,
            missing: false,
            pane: None,
            input: None,
            advance: None,
        }
    }
}

impl Responses {
    pub(in crate::desktop) fn cancel_question_advances(&mut self) {
        for form in self.forms.values_mut() {
            form.cancel_advance();
        }
    }
}

impl Form {
    pub(super) fn ensure_editor(&mut self, i: usize, w: &mut Window, cx: &mut App) {
        if let Some(slot @ None) = self.editors.get_mut(i)
            && let Some(group) = &self.target.request.question
            && let Some(q) = group.questions.get(i)
            && q.allow_free_text
        {
            let answer = group
                .answers
                .as_ref()
                .and_then(|answers| answers.iter().find(|a| a.question_id == q.id));
            *slot = Some(cx.new(|cx| {
                let mut field = InputState::new(w, cx).placeholder("Type your answer");
                if let Some(answer) = answer {
                    field.set_value(answer.text.clone(), w, cx);
                }
                field
            }));
        }
    }

    pub(super) fn cancel_advance(&mut self) {
        if let Some(state) = &mut self.question {
            state.advance = None;
        }
    }

    pub(super) fn answered(&self, i: usize, cx: &App) -> bool {
        !self.selections[i].is_empty()
            || self.editors[i].as_ref().map_or_else(
                || self.recorded_text.get(i).copied().unwrap_or(false),
                |f| f.read(cx).text().chars().any(|c| !c.is_whitespace()),
            )
    }

    fn show_step(&mut self, step: usize, w: &mut Window, cx: &mut Context<Responses>) {
        let Some(state) = self.question.as_mut() else {
            return;
        };
        if step >= self.editors.len() {
            return;
        }
        state.advance = None;
        state.input = None;
        state.step = step;
        state.missing = false;
        if state.focus.contains_focused(w, cx) {
            state.focus.focus(w, cx);
        }
        self.ensure_editor(step, w, cx);
        cx.notify();
    }
}

// Both a visible parent and the actual child request are part of the target.
// Never let a key repeat or a delayed click answer a replacement prompt.
#[derive(Clone)]
struct Prompt {
    target: Arc<Target>,
    instance: String,
    index: usize,
}

impl Prompt {
    fn current(&self, view: &Conversation, w: &mut Window, cx: &mut App) -> bool {
        actionable(&self.target.request)
            && self.displayed(view, w, cx)
            && view
                .form(&self.target, cx)
                .is_some_and(|form| form.submitted.is_none())
    }

    fn displayed(&self, view: &Conversation, w: &mut Window, cx: &mut App) -> bool {
        self.reachable(view, w, cx)
            && view.displayed_target(&self.target, cx)
            && view.form(&self.target, cx).is_some_and(|form| {
                form.instance == self.instance
                    && form.question.as_ref().is_some_and(|q| q.step == self.index)
            })
    }

    fn reachable(&self, view: &Conversation, w: &mut Window, cx: &mut App) -> bool {
        view.active_conversation(cx)
            && !view.page_covered(w, cx)
            && !view.pages.read(cx).is_expanded()
    }

    /// Change the form this prompt was checked against.
    fn edit(
        &self,
        view: &Conversation,
        cx: &mut ViewCx,
        change: impl FnOnce(&mut Form, &mut Context<Responses>),
    ) {
        view.responses.update(cx, |responses, cx| {
            if let Some(form) = responses.forms.get_mut(&self.target.key) {
                change(form, cx);
                cx.notify();
            }
        });
    }

    fn show(&self, step: usize, view: &Conversation, w: &mut Window, cx: &mut ViewCx) {
        self.edit(view, cx, |form, cx| form.show_step(step, w, cx));
    }

    fn pick(&self, view: &Conversation, n: usize, w: &mut Window, cx: &mut ViewCx) {
        if !self.current(view, w, cx) {
            return;
        }
        let Some(group) = &self.target.request.question else {
            return;
        };
        let q = &group.questions[self.index];
        let Some(option) = q.options.get(n) else {
            return;
        };
        let advance = (!q.multi_select && self.index + 1 < group.questions.len()).then(|| {
            let prompt = self.clone();
            cx.spawn_in(w, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let _ = this.update_in(cx, |view, w, cx| {
                    if prompt.current(view, w, cx) {
                        prompt.show(prompt.index + 1, view, w, cx);
                    }
                });
            })
        });
        self.edit(view, cx, |form, cx| {
            let Some(state) = &mut form.question else {
                return;
            };
            state.advance = advance;
            let selected = &mut form.selections[self.index];
            if q.multi_select {
                if let Some(pos) = selected.iter().position(|o| o == &option.id) {
                    selected.remove(pos);
                } else {
                    selected.push(option.id.clone());
                }
            } else {
                selected.clear();
                selected.push(option.id.clone());
                if let Some(input) = &form.editors[self.index] {
                    input.update(cx, |field, cx| field.set_value("", w, cx));
                }
            }
        });
    }

    fn retry(&self, id: &str, view: &Conversation, w: &mut Window, cx: &mut ViewCx) {
        if !self.reachable(view, w, cx) || !view.live_target(&self.target, cx) {
            return;
        }
        let original = view
            .form(&self.target, cx)
            .filter(|form| form.instance == self.instance)
            .and_then(|form| form.submitted.as_ref()?.retry())
            .filter(|original| original.id() == id)
            .cloned();
        if let Some(original) = original {
            view.submit_response(original, &self.target, cx);
        }
    }

    fn advance(&self, view: &Conversation, w: &mut Window, cx: &mut ViewCx) {
        if !self.current(view, w, cx) {
            return;
        }
        let (Some(form), Some(group)) =
            (view.form(&self.target, cx), &self.target.request.question)
        else {
            return;
        };
        let questions = &group.questions;
        let i = self.index;
        let missing = |j: usize| !questions[j].optional && !form.answered(j, cx);
        let step = if missing(i) {
            Some((i, true))
        } else if i + 1 < questions.len() {
            Some((i + 1, false))
        } else {
            (0..questions.len())
                .find(|j| missing(*j))
                .map(|j| (j, true))
        };
        let Some((step, missing)) = step else {
            let state = form.question.as_ref();
            let owned_focus = state.is_some_and(|q| q.focus.contains_focused(w, cx));
            view.answer(&self.target, None, cx);
            let sent = view
                .form(&self.target, cx)
                .is_some_and(|f| f.submitted.is_some());
            if owned_focus && sent && view.empty_composer(cx) {
                cx.emit(conversation::Event::FocusInput);
            }
            return;
        };
        self.edit(view, cx, |form, cx| {
            if step != i {
                form.show_step(step, w, cx);
            }
            if missing && let Some(state) = &mut form.question {
                state.missing = true;
            }
        });
    }
}

impl Desktop {
    // A review step can take focus again after Submit. Hand it back only if
    // the disappearing card still owns the keyboard in this pane.
    pub(in crate::desktop) fn observe_request_change(
        &mut self,
        event: &EngineEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if let Some(retired) = self
            .responses
            .update(cx, |responses, cx| responses.observe(event, cx))
            && let Some(state) = retired.question
            && let Some(tab) = state.pane
            && self.active_conversation(tab, cx)
            && state.focus.contains_focused(w, cx)
            && self.tab(tab, cx).is_some_and(|t| t.empty_composer(cx))
            && !self.pages_covered(w, cx)
        {
            self.focus_conversation(tab, w, cx);
        }
    }
}

impl Conversation {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_question(
        &self,
        w: &Window,
        cx: &App,
    ) -> Option<acceptance::QuestionState> {
        let control = self.request_control(cx)?;
        let dock = self.responses.read(cx).dock(control);
        let target = dock.targets.first()?;
        if dock.targets.len() != 1 {
            return None;
        }
        let form = self.form(target, cx)?;
        if form.submitted.is_some() || form.target.request != target.request {
            return None;
        }
        let i = form.question.as_ref()?.step;
        let editor = form.editors.get(i)?.as_ref();
        Some(acceptance::QuestionState {
            focused_card: form
                .question
                .as_ref()?
                .focus
                .is_focused(w)
                .then(|| form.instance.clone()),
            step: i + 1,
            count: form.editors.len(),
            locked: !actionable(&target.request),
            choices: target
                .request
                .question
                .as_ref()?
                .questions
                .get(i)?
                .options
                .iter()
                .enumerate()
                .filter_map(|(n, option)| form.selections[i].contains(&option.id).then_some(n + 1))
                .collect(),
            bytes: editor.map_or(0, |f| f.read(cx).text().len()),
            editing: editor.is_some_and(|f| f.focus_handle(cx).is_focused(w)),
        })
    }

    pub(super) fn mount_question(
        &self,
        target: &Arc<Target>,
        first_card: bool,
        w: &mut Window,
        cx: &mut ViewCx,
    ) {
        let suggestions = self.suggestions.clone();
        let first = self.responses.update(cx, |responses, cx| {
            let form = responses.forms.get_mut(&target.key)?;
            form.mount(self.key, target, first_card, suggestions, cx)
        });
        let Some(first) = first else {
            return;
        };
        cx.defer_in(w, move |this, w, cx| {
            let leads = this.request_control(cx).is_some_and(|control| {
                this.responses.read(cx).dock(control).targets.first() == Some(&first.target)
            });
            if leads
                && this.input.focus_handle(cx).is_focused(w)
                && this.empty_composer(cx)
                && first.current(this, w, cx)
                && let Some(state) = this
                    .form(&first.target, cx)
                    .and_then(|form| form.question.as_ref())
            {
                state.focus.clone().focus(w, cx);
            }
        });
    }
}

impl Form {
    /// Attach the shown step to its pane. The first mount asks for the focus.
    fn mount(
        &mut self,
        pane: TabId,
        target: &Arc<Target>,
        first_card: bool,
        suggestions: Entity<Commands>,
        cx: &mut Context<Responses>,
    ) -> Option<Prompt> {
        let state = self.question.as_mut()?;
        state.pane = Some(pane);
        if self.submitted.is_some() || !actionable(&target.request) {
            return None;
        }
        let index = state.step;
        let input = self.editors.get(index)?;
        let group = target.request.question.as_ref()?;
        if group.questions.len() != self.editors.len() {
            return None;
        }
        let single = !group.questions.get(index)?.multi_select;
        let first = (first_card && !state.mounted).then(|| {
            state.mounted = true;
            Prompt {
                target: target.clone(),
                instance: self.instance.clone(),
                index,
            }
        });
        // The answer can outlive its tab. Listen to the field for edits, but
        // route submission through the currently mounted card.
        if let Some(input) = input
            && state.input.is_none()
        {
            let id = target.key.clone();
            state.input = Some(
                cx.subscribe(input, move |this, field, event: &InputEvent, cx| {
                    if !matches!(event, InputEvent::Change | InputEvent::Focus) {
                        return;
                    }
                    let Some(form) = this.forms.get_mut(&id) else {
                        return;
                    };
                    let Some(state) = &mut form.question else {
                        return;
                    };
                    if form.submitted.is_some()
                        || state.step != index
                        || form.editors.get(index).and_then(Option::as_ref) != Some(&field)
                    {
                        return;
                    }
                    state.advance = None;
                    if matches!(event, InputEvent::Focus) {
                        suggestions.update(cx, |list, cx| list.hide(cx));
                    } else if single {
                        form.selections[index].clear();
                    }
                    cx.notify();
                }),
            );
        }
        first
    }
}
