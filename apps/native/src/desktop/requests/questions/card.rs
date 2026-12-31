//! Render the current step and keep keyboard navigation local to this pane.
use super::*;
#[cfg(feature = "driver")]
use acceptance::{QuestionControl, question_target};
use gpui_component::scroll::ScrollableElement as _;

struct Navigation {
    handles: Vec<FocusHandle>,
    scroll: ScrollHandle,
    last: std::cell::Cell<Option<usize>>,
}

impl Navigation {
    fn new(count: usize, cx: &mut App) -> Self {
        Self {
            handles: (0..count).map(|_| cx.focus_handle()).collect(),
            scroll: ScrollHandle::new(),
            last: std::cell::Cell::new(None),
        }
    }

    fn reveal_focus(&self, window: &Window, first: usize) {
        let focused = self.handles.iter().position(|h| h.is_focused(window));
        if self.last.replace(focused) != focused
            && let Some(n) = focused
        {
            self.scroll.scroll_to_item(first + n);
        }
    }
}

impl Conversation {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_question_retry<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        let control = self.request_control(cx)?;
        let [request] = control.pending_requests.as_slice() else {
            return None;
        };
        let form = self.responses.read(cx).forms.values().find(|form| {
            form.target.driver_owner() == control.session_id && form.target.request.id == request.id
        })?;
        let original = form.submitted.as_ref()?.retry()?;
        self.live_target(&form.target, cx).then(|| original.id())
    }

    pub(in crate::desktop::requests) fn question_card(
        &self,
        target: &Arc<Target>,
        height: f32,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let key = self.key;
        let Some(form) = self.form(target, cx) else {
            return div();
        };
        let (Some(state), Some(group)) = (&form.question, &target.request.question) else {
            return div();
        };
        let questions = &group.questions;
        let i = state.step;
        let p = Palette::current(cx);
        let color = p.agent_question();
        if questions.len() != form.editors.len() || i >= questions.len() {
            return caption("This question could not be displayed.", p);
        }
        let q = &questions[i];
        // The same child request can also appear in an inactive parent pane.
        // Only one view may own the answer field and its keyboard route.
        let active = self.active_conversation(cx);
        let locked = form.submitted.is_some() || !actionable(&target.request);
        let retry = form
            .submitted
            .as_ref()
            .and_then(Submission::retry)
            .map(|c| c.id().to_owned());
        // Keyed state needs the context below. Take what the card shows first.
        let card_focus = state.focus.clone();
        let editor = form.editors[i].clone();
        let answered = form.answered(i, cx);
        let missing = state.missing && !answered && !locked;
        let selected_ids: HashSet<_> = form.selections[i].iter().cloned().collect();
        let prompt = Prompt {
            target: target.clone(),
            instance: form.instance.clone(),
            index: i,
        };
        let id = format!("question-{key}-{}-{i}", form.instance);
        let card = column()
            .id(id.clone())
            .when(active, |v| {
                v.tab_group().tab_stop(false).track_focus(&card_focus)
            })
            .role(Role::Group)
            .aria_label("Question from the agent")
            .flex_shrink_0()
            .w_full()
            .max_h(px(height))
            .rounded(px(16.))
            .bg(p.panel)
            .border_1()
            .border_color(color.opacity(0.5))
            .focus_visible(move |d| d.border_color(color))
            .pt(px(12.))
            .pb(px(6.))
            .gap(px(6.));
        // Keep the answer row in view even when the prompt or step labels wrap.
        let line = (p.ui_size * 1.4).round();
        let heading_height = (height * 0.4 / line).floor() * line;
        let mut heading = column().w_full().flex_none().gap(px(6.)).child(
            row()
                .items_start()
                .gap(px(8.))
                .child(mark("question-mark-circle", 16., color).mt(px(2.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .line_height(px(line))
                        .font_weight(FontWeight::MEDIUM)
                        .child(q.prompt.clone()),
                ),
        );
        for title in [&target.title, &target.request.child_title]
            .into_iter()
            .flatten()
        {
            heading = heading.child(caption(title.clone(), p));
        }
        // Large requests keep both ends reachable. The middle window
        // overlaps as the user moves so every answer can be revisited.
        let compact = questions.len() > 128;
        let middle = if compact {
            let start = i.saturating_sub(5).clamp(1, questions.len() - 11);
            start..start + 10
        } else {
            1..questions.len().saturating_sub(1)
        };
        let steps = window.use_keyed_state(format!("step-focus-{id}"), cx, |_, cx| {
            Navigation::new(
                if questions.len() > 1 {
                    middle.len() + 2
                } else {
                    0
                },
                cx,
            )
        });
        let steps = steps.read(cx);
        let header_scroll = steps.scroll.clone();
        let mut header = row()
            .id(format!("header-{id}"))
            .w_full()
            .flex_wrap()
            .flex_shrink_0()
            .max_h(px(heading_height))
            .track_scroll(&header_scroll)
            .overflow_y_scroll()
            .px(px(16.))
            .gap(px(4.))
            .child(heading);
        if questions.len() > 1 {
            steps.reveal_focus(window, 1); // The heading precedes the step buttons.
            let indices = std::iter::once(0)
                .chain(middle)
                .chain([questions.len() - 1]);
            let mut previous = 0;
            for (offset, j) in indices.enumerate() {
                let other = &questions[j];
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
                        if pressed.displayed(d, w, cx) {
                            pressed.show(j, d, w, cx);
                        }
                    },
                )
                .aria_selected(i == j)
                .track_focus(&steps.handles[offset].clone().tab_stop(active))
                .h(px(23.))
                .px(px(8.))
                .max_w_full()
                .gap(px(4.))
                .when(i == j, |v| v.bg(p.selected))
                .when(
                    self.form(target, cx).is_some_and(|f| f.answered(j, cx)),
                    |v| v.child(mark("check-lg", 12., p.muted)),
                )
                .when(j > previous + 1, |s| s.child(caption("…", p)))
                .child(caption(label, p).truncate());
                previous = j;
                #[cfg(feature = "driver")]
                let step = step
                    .relative()
                    .child(question_target(key, QuestionControl::Step(j)));
                header = header.child(step);
            }
            header = header
                .child(fill())
                .child(caption(format!("{}/{}", i + 1, questions.len()), p));
        }
        let mut card = card.child(header.vertical_scrollbar(&header_scroll));
        if missing {
            card = card.child(
                caption("Answer this question to continue.", p)
                    .text_color(color)
                    .px(px(16.)),
            );
        }
        let navigation = window.use_keyed_state(format!("choice-focus-{id}"), cx, |_, cx| {
            let navigation = Navigation::new(q.options.len(), cx);
            if let Some(n) = q.options.iter().position(|o| selected_ids.contains(&o.id)) {
                navigation.scroll.scroll_to_item(n);
            }
            navigation
        });
        let navigation = navigation.read(cx);
        navigation.reveal_focus(window, 0);
        let scroll = &navigation.scroll;
        let mut options = column()
            .id(format!("options-{id}"))
            .w_full()
            .min_h_0()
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
            let selected = selected_ids.contains(&option.id);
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
            let choice_id = format!("choice-{id}-{n}");
            let item = if locked {
                row()
                    .id(choice_id)
                    .aria_label(option.label.clone())
                    .rounded(px(7.))
                    .flex_shrink_0()
                    .cursor_default()
            } else {
                action(choice_id, option.label.clone(), p, cx, move |d, w, cx| {
                    pressed.pick(d, n, w, cx)
                })
                .track_focus(&navigation.handles[n].clone().tab_stop(active))
            }
            .role(if q.multi_select {
                Role::CheckBox
            } else {
                Role::RadioButton
            })
            .aria_toggled(selected.into())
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
            card = card.child(options.vertical_scrollbar(scroll));
        }
        let mut bottom = row().flex_shrink_0().px(px(16.)).py(px(4.)).gap(px(12.));
        if let Some(input) = &editor {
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
        let palette = if answered {
            Palette {
                hover: p.accent.opacity(0.9),
                ..p
            }
        } else {
            p
        };
        let advance = button(format!("next-{id}"), label, palette, cx, move |d, w, cx| {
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
        let advance = advance.relative().child(question_target(
            key,
            if retryable && active {
                QuestionControl::Retry
            } else {
                QuestionControl::Advance
            },
        ));
        if retryable {
            card = card.child(caption("Delivery is unconfirmed.", p).px(px(16.)));
        }
        let scroll = scroll.clone();
        let answer_focus = editor.as_ref().map(|e| e.focus_handle(cx));
        let card = card.child(bottom.child(advance)).on_key_down(cx.listener(
            move |d, event: &KeyDownEvent, w, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if answer_focus.as_ref().is_some_and(|e| e.is_focused(w)) {
                    return;
                }
                let key = event.keystroke.key.as_str();
                if matches!(key, "pageup" | "pagedown") && header_scroll.max_offset().y > px(0.) {
                    let mut offset = header_scroll.offset();
                    let page = (header_scroll.bounds().size.height - px(line)).max(px(1.));
                    offset.y += if key == "pageup" { page } else { -page };
                    header_scroll.set_offset(offset);
                    cx.stop_propagation();
                    d.changed(cx);
                    return;
                }
                if locked || event.is_held {
                    return;
                }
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
