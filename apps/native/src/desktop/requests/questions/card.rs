//! Render the current step and keep keyboard navigation local to this pane.
use super::*;
#[cfg(feature = "driver")]
use acceptance::{QuestionControl, question_target};

impl Desktop {
    pub(in crate::desktop::requests) fn question_card(
        &self,
        key: TabId,
        target: &Arc<Target>,
        height: f32,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let form = &self.responses.forms[&target.key];
        let (Some(state), Some(group)) = (&form.question, &target.request.question) else {
            return div();
        };
        let questions = &group.questions;
        let i = state.step;
        let p = self.palette;
        let color = p.agent_question();
        if questions.len() != form.editors.len() || i >= questions.len() {
            return caption("This question could not be displayed.", p);
        }
        let q = &questions[i];
        // The same child request can also appear in an inactive parent pane.
        // Only one view may own the answer field and its keyboard route.
        let active = self.active_conversation(key);
        let locked = form.submitted.is_some() || !actionable(&target.request);
        let retry = form
            .submitted
            .as_ref()
            .and_then(Submission::retry)
            .map(|c| c.id().to_owned());
        let prompt = Prompt {
            tab: key,
            target: target.clone(),
            instance: form.instance.clone(),
            index: i,
        };
        let id = format!("question-{key}-{}-{i}", form.instance);
        let mut card = column()
            .id(id.clone())
            .when(active, |v| {
                v.tab_group().tab_stop(false).track_focus(&state.focus)
            })
            .role(Role::Group)
            .aria_label("Question from the agent")
            .flex_shrink_0()
            .w_full()
            .rounded(px(16.))
            .bg(p.panel)
            .border_1()
            .border_color(color.opacity(0.5))
            .focus_visible(move |d| d.border_color(color))
            .pt(px(12.))
            .pb(px(6.))
            .gap(px(6.))
            .child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .px(px(16.))
                    .child(mark("question-mark-circle", 16., color).mt(px(2.)))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .child(q.prompt.clone()),
                    ),
            );
        for title in [&target.title, &target.request.child_title]
            .into_iter()
            .flatten()
        {
            card = card.child(caption(title.clone(), p).px(px(16.)));
        }
        if questions.len() > 1 {
            let mut steps = row().w_full().flex_wrap().gap(px(4.)).px(px(16.));
            for (j, other) in questions.iter().enumerate() {
                let label = other
                    .header
                    .clone()
                    .unwrap_or_else(|| format!("Question {}", j + 1));
                let pressed = prompt.clone();
                let step = action(
                    format!("step-{id}-{j}"),
                    label.clone(),
                    p,
                    cx,
                    move |d, w, cx| {
                        if let Some(form) = pressed.displayed(d, w, cx) {
                            form.show_step(j, w, cx);
                        }
                    },
                )
                .aria_selected(i == j)
                .when(!active, |b| b.tab_stop(false))
                .h(px(23.))
                .px(px(8.))
                .max_w_full()
                .gap(px(4.))
                .when(i == j, |v| v.bg(p.selected))
                .when(form.answered(j, cx), |v| {
                    v.child(mark("check-lg", 12., p.muted))
                })
                .child(caption(label, p).truncate());
                #[cfg(feature = "driver")]
                let step = step
                    .relative()
                    .child(question_target(key, QuestionControl::Step(j)));
                steps = steps.child(step);
            }
            card = card.child(
                steps
                    .child(fill())
                    .child(caption(format!("{}/{}", i + 1, questions.len()), p)),
            );
        }
        let navigation = window.use_keyed_state(format!("choice-focus-{id}"), cx, |_, cx| {
            let handles: Vec<_> = q.options.iter().map(|_| cx.focus_handle()).collect();
            (handles, ScrollHandle::new(), std::cell::Cell::new(None))
        });
        let (handles, scroll, last) = navigation.read(cx);
        let focused = handles.iter().position(|h| h.is_focused(window));
        if last.replace(focused) != focused
            && let Some(n) = focused
        {
            scroll.scroll_to_item(n);
        }
        let mut options = column()
            .id(format!("options-{id}"))
            .w_full()
            .max_h(px((height - 148.).max(72.)))
            .track_scroll(scroll)
            .overflow_y_scroll()
            .role(if q.multi_select {
                Role::Group
            } else {
                Role::RadioGroup
            })
            .aria_label(q.prompt.clone())
            .gap(px(4.))
            .px(px(8.));
        for (n, option) in q.options.iter().enumerate() {
            let selected = form.selections[i].contains(&option.id);
            let pressed = prompt.clone();
            let badge = row()
                .justify_center()
                .flex_none()
                .size(px(24.))
                .rounded(px(6.))
                .border_1()
                .border_color(p.border)
                .bg(if selected { p.accent } else { p.code })
                .text_color(if selected { p.accent_text } else { p.muted })
                .text_size(px(p.ui_size - 2.))
                .map(|b| {
                    if selected {
                        b.child(mark("check-lg", 14., p.accent_text))
                    } else {
                        b.child((n + 1).to_string())
                    }
                });
            let item = action(
                format!("choice-{id}-{n}"),
                option.label.clone(),
                p,
                cx,
                move |d, w, cx| pressed.pick(d, n, w, cx),
            )
            .role(if q.multi_select {
                Role::CheckBox
            } else {
                Role::RadioButton
            })
            .aria_toggled(selected.into())
            .track_focus(&handles[n].clone().tab_stop(active && !locked))
            .when(locked, |b| b.tab_stop(false).cursor_default())
            .w_full()
            .h_auto()
            .min_h(px(36.))
            .px(px(8.))
            .py(px(6.))
            .gap(px(12.))
            .items_start()
            .when(selected, |d| d.bg(p.selected))
            .child(badge)
            .child(
                column()
                    .flex_1()
                    .child(option.label.clone())
                    .when_some(option.description.clone(), |el, note| {
                        el.child(caption(note, p))
                    }),
            );
            #[cfg(feature = "driver")]
            let item = item
                .relative()
                .child(question_target(key, QuestionControl::Choice(n)));
            options = options.child(item);
        }
        if !q.options.is_empty() {
            card = card.child(options);
        }
        let mut bottom = row().px(px(16.)).py(px(4.)).gap(px(12.));
        if let Some(input) = &form.editors[i] {
            let typed = input.read(cx).text().chars().any(|c| !c.is_whitespace());
            let field = input.clone();
            let submit = prompt.clone();
            bottom = bottom.child(
                row()
                    .justify_center()
                    .flex_none()
                    .size(px(24.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(p.border)
                    .bg(if typed { p.accent } else { p.code })
                    .child(mark(
                        "pencil",
                        14.,
                        if typed { p.accent_text } else { p.muted },
                    )),
            );
            let editor = div()
                .flex_1()
                .min_w_0()
                .on_action(cx.listener(
                    move |this, action: &gpui_component::input::Enter, w, cx| {
                        cx.stop_propagation();
                        if !action.shift
                            && field.focus_handle(cx).is_focused(w)
                            && !field.read(cx).is_composing()
                        {
                            submit.advance(this, w, cx);
                        }
                    },
                ))
                .child(
                    Input::new(input)
                        .appearance(false)
                        .bordered(false)
                        .disabled(locked)
                        .aria_label("Your answer"),
                );
            #[cfg(feature = "driver")]
            let editor = editor
                .relative()
                .child(question_target(key, QuestionControl::Field));
            bottom = if active {
                bottom.child(editor)
            } else {
                let preview = if typed {
                    input.read(cx).value().to_string()
                } else {
                    "Type your answer".to_owned()
                };
                bottom.child(caption(preview, p).flex_1().truncate())
            };
        } else {
            bottom = bottom.child(fill());
        }
        let answered = form.answered(i, cx);
        let retryable = retry.is_some();
        let can_move = retryable || !locked && (answered || q.optional);
        let label = if retryable {
            "Retry original answer"
        } else if target.request.uncertain {
            "Delivery unconfirmed"
        } else if locked {
            "Sending…"
        } else if !answered && q.optional {
            "Skip"
        } else if i + 1 == questions.len() {
            "Submit"
        } else {
            "Next"
        };
        let pressed = prompt.clone();
        let advance = button(format!("next-{id}"), label, p, cx, move |d, w, cx| {
            if let Some(id) = retry.as_deref() {
                pressed.retry(id, d, w, cx);
            } else if !locked {
                pressed.advance(d, w, cx);
            }
        })
        .when(answered, |b| b.bg(p.accent).text_color(p.accent_text))
        .when(!active, |b| b.tab_stop(false))
        .when(!can_move, |b| {
            b.tab_stop(false).cursor_default().opacity(0.5)
        });
        #[cfg(feature = "driver")]
        let advance = advance
            .relative()
            .child(question_target(key, QuestionControl::Advance));
        if retryable {
            card = card.child(caption("Delivery is unconfirmed.", p).px(px(16.)));
        }
        let scroll = scroll.clone();
        let card_focus = state.focus.clone();
        let answer_focus = form.editors[i].as_ref().map(|e| e.focus_handle(cx));
        let card = card.child(bottom.child(advance)).on_key_down(cx.listener(
            move |d, event: &KeyDownEvent, w, cx| {
                if locked || event.is_held || event.keystroke.modifiers.modified() {
                    return;
                }
                if answer_focus.as_ref().is_some_and(|e| e.is_focused(w)) {
                    return;
                }
                let key = event.keystroke.key.as_str();
                if key == "enter" && card_focus.is_focused(w) {
                    cx.stop_propagation();
                    prompt.advance(d, w, cx);
                } else if let Ok(n @ 1..=9) = key.parse::<usize>() {
                    cx.stop_propagation();
                    scroll.scroll_to_item(n - 1);
                    prompt.pick(d, n - 1, w, cx);
                }
            },
        ));
        div().w_full().flex_shrink_0().child(card)
    }
}
