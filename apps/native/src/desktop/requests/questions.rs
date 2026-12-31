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

    fn show_step(&mut self, step: usize, w: &mut Window, cx: &mut Cx) {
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
    tab: TabId,
    target: Arc<Target>,
    instance: String,
    index: usize,
}

impl Prompt {
    fn current<'a>(&self, d: &'a mut Desktop, w: &mut Window, cx: &mut Cx) -> Option<&'a mut Form> {
        if !actionable(&self.target.request) {
            return None;
        }
        self.displayed(d, w, cx)
            .filter(|form| form.submitted.is_none())
    }

    fn displayed<'a>(
        &self,
        d: &'a mut Desktop,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<&'a mut Form> {
        if !d.active_conversation(self.tab, cx)
            || !d.displayed_target(self.tab, &self.target, cx)
            || d.pages_covered(w, cx)
            || d.pages.read(cx).is_expanded()
        {
            return None;
        }
        let form = d.responses.forms.get_mut(&self.target.key)?;
        (form.instance == self.instance && form.question.as_ref()?.step == self.index)
            .then_some(form)
    }

    fn pick(&self, d: &mut Desktop, n: usize, w: &mut Window, cx: &mut Cx) {
        let Some(form) = self.current(d, w, cx) else {
            return;
        };
        let (Some(group), Some(state)) = (&form.target.request.question, &mut form.question) else {
            return;
        };
        let questions = &group.questions;
        let q = &questions[self.index];
        let Some(option) = q.options.get(n) else {
            return;
        };
        state.advance = None;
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
            if self.index + 1 < questions.len() {
                let prompt = self.clone();
                state.advance = Some(cx.spawn_in(w, async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(180))
                        .await;
                    let _ = this.update_in(cx, |d, w, cx| {
                        if let Some(form) = prompt.current(d, w, cx) {
                            form.show_step(prompt.index + 1, w, cx);
                        }
                    });
                }));
            }
        }
        cx.notify();
    }

    fn retry(&self, id: &str, d: &mut Desktop, w: &mut Window, cx: &mut Cx) {
        if !d.active_conversation(self.tab, cx)
            || d.pages_covered(w, cx)
            || d.pages.read(cx).is_expanded()
            || !d.live_target(self.tab, &self.target, cx)
        {
            return;
        }
        if let Some(form) = d.responses.forms.get(&self.target.key)
            && form.instance == self.instance
            && let Some(original) = form.submitted.as_ref().and_then(Submission::retry)
            && original.id() == id
        {
            d.submit_response(original.clone(), &self.target, cx);
        }
    }

    fn advance(&self, d: &mut Desktop, w: &mut Window, cx: &mut Cx) {
        let Some(form) = self.current(d, w, cx) else {
            return;
        };
        let Some(group) = &form.target.request.question else {
            return;
        };
        let questions = &group.questions;
        let i = self.index;
        if !questions[i].optional && !form.answered(i, cx) {
            if let Some(state) = &mut form.question {
                state.missing = true;
                cx.notify();
            }
            return;
        }
        if i + 1 < questions.len() {
            form.show_step(i + 1, w, cx);
        } else if let Some(index) = questions
            .iter()
            .enumerate()
            .position(|(j, q)| !q.optional && !form.answered(j, cx))
        {
            form.show_step(index, w, cx);
            if let Some(state) = &mut form.question {
                state.missing = true;
            }
        } else {
            let owned_focus = form
                .question
                .as_ref()
                .is_some_and(|q| q.focus.contains_focused(w, cx));
            d.answer(self.tab, &self.target, None, cx);
            if owned_focus
                && d.responses
                    .forms
                    .get(&self.target.key)
                    .is_some_and(|f| f.submitted.is_some())
                && d.tab(self.tab, cx).is_some_and(|t| t.empty_composer(cx))
            {
                d.focus_conversation(self.tab, w, cx);
            }
        }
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
        if let Some(retired) = self.responses.observe(event)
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

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_question(
        &self,
        w: &Window,
        cx: &App,
    ) -> Option<acceptance::QuestionState> {
        let control = self.request_control(self.state(cx).active, cx)?;
        let dock = self.responses.dock(control);
        let target = dock.targets.first()?;
        if dock.targets.len() != 1 {
            return None;
        }
        let form = self.responses.forms.get(&target.key)?;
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
        &mut self,
        key: TabId,
        target: &Arc<Target>,
        first_card: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(form) = self.responses.forms.get_mut(&target.key) else {
            return;
        };
        let Some(state) = &mut form.question else {
            return;
        };
        state.pane = Some(key);
        if form.submitted.is_some() || !actionable(&target.request) {
            return;
        }
        let index = state.step;
        let Some(input) = form.editors.get(index) else {
            return;
        };
        let Some(q) = target
            .request
            .question
            .as_ref()
            .filter(|g| g.questions.len() == form.editors.len())
            .and_then(|g| g.questions.get(index))
        else {
            return;
        };
        if first_card && !state.mounted {
            state.mounted = true;
            let first = Prompt {
                tab: key,
                target: target.clone(),
                instance: form.instance.clone(),
                index,
            };
            cx.defer_in(w, move |this, w, cx| {
                if !this.active_conversation(key, cx)
                    || !this.request_control(key, cx).is_some_and(|control| {
                        this.responses.dock(control).targets.first() == Some(&first.target)
                    })
                    || !this.tab(key, cx).is_some_and(|tab| {
                        tab.input.focus_handle(cx).is_focused(w) && tab.empty_composer(cx)
                    })
                {
                    return;
                }
                if let Some(state) = first
                    .current(this, w, cx)
                    .and_then(|form| form.question.as_ref())
                {
                    state.focus.focus(w, cx);
                }
            });
        }
        // The answer can outlive its tab. Listen to the field for edits, but
        // route submission through the currently mounted card.
        if let Some(input) = input
            && state.input.is_none()
        {
            let id = target.key.clone();
            let single = !q.multi_select;
            state.input = Some(
                cx.subscribe(input, move |this, field, event: &InputEvent, cx| {
                    if !matches!(event, InputEvent::Change | InputEvent::Focus) {
                        return;
                    }
                    let Some(form) = this.responses.forms.get_mut(&id) else {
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
                        this.suggestions.update(cx, |list, cx| list.hide(cx));
                    } else if single {
                        form.selections[index].clear();
                    }
                    cx.notify();
                }),
            );
        }
    }
}
