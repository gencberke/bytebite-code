use super::current::{self, Current, Scale};
use super::providers::framed_mark;
use super::*;
use bytebite_code_contracts::PERSISTENT_EFFORT;
use gpui::accesskit::Toggled;
use gpui_base::{
    Slider, SliderIndicator, SliderTrack,
    slider::{SliderEvent, SliderState},
};
use std::{cell::RefCell, rc::Rc};

/// Codex reports this as its last level. It stands in for one that has no end.
const ENDLESS: &str = PERSISTENT_EFFORT;

pub(in crate::desktop) fn effort_label(value: &str) -> String {
    if value == "xhigh" {
        return "Extra high".into();
    }
    let mut chars = value.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_uppercase(), chars.as_str())
    })
}

fn level(model: &ModelInfo, selection: &ModelSelection) -> usize {
    let effort = selection.effort.as_ref().unwrap_or(&model.default_effort);
    model.efforts.iter().position(|e| e == effort).unwrap_or(0)
}

/// Whether the card has anything to set for a model.
pub(super) fn tunable(model: &ModelInfo) -> bool {
    model.efforts.len() > 1 || !model.modes.is_empty()
}

pub(super) struct Effort {
    model: ModelInfo,
    slider: Entity<SliderState>,
    focus: FocusHandle,
    dragging: bool,
    /// The keyboard came here by a choice, which shows where it is.
    marked: bool,
    current: Rc<RefCell<Current>>,
    /// Ends by itself, a second after the last change.
    flow: Option<Task<()>>,
    _listen: Subscription,
}

impl Effort {
    pub(super) fn sync(
        current: &mut Option<Self>,
        model: &ModelInfo,
        selection: &ModelSelection,
        chosen: bool,
        sending: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let selected = level(model, selection) as f32;
        if let Some(control) = current
            && control.model == *model
        {
            // A level on its way to the engine stays, or the current would run
            // back and forth.
            if !control.dragging && !sending && control.slider.read(cx).value().end() != selected {
                control
                    .slider
                    .update(cx, |slider, cx| slider.set_value(selected, window, cx));
            }
            control.follow(window, cx);
            return;
        }
        let last = model.efforts.len().saturating_sub(1);
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(last as f32)
                .step(1.)
                .default_value(selected)
        });
        let listen = cx.subscribe_in(
            &slider,
            window,
            |this, source, event: &SliderEvent, window, cx| {
                let Some(control) = this.effort.as_mut().filter(|e| e.slider == *source) else {
                    return;
                };
                control.dragging = matches!(event, SliderEvent::Change(_));
                control.marked &= window.last_input_was_keyboard();
                if let SliderEvent::Release(value) = event {
                    this.set_effort(value.end() as usize, cx);
                }
                cx.notify();
            },
        );
        let focus = cx.focus_handle().tab_stop(true);
        focus.focus(window, cx);
        *current = Some(Self {
            model: model.clone(),
            slider,
            focus,
            dragging: false,
            marked: chosen,
            current: Current::new(Scale {
                index: selected as usize,
                last,
            }),
            flow: None,
            _listen: listen,
        });
    }

    /// The current flows for a moment when the level changes.
    fn follow(&mut self, window: &mut Window, cx: &mut Cx) {
        let index = self.slider.read(cx).value().end() as usize;
        if self.current.borrow().scale.index == index {
            return;
        }
        self.current.borrow_mut().scale.index = index;
        if cx.reduce_motion() {
            self.flow = None;
            return;
        }
        let current = Rc::downgrade(&self.current);
        self.flow = Some(cx.spawn_in(window, async move |this, cx| {
            for _ in 0..current::FLOW_FRAMES {
                cx.background_executor().timer(current::FRAME).await;
                let moved = this.update_in(cx, |_, window, cx| {
                    if cx.reduce_motion() || !window.is_window_active() || !window.is_visible() {
                        return false;
                    }
                    let Some(current) = current.upgrade() else {
                        return false;
                    };
                    if !current.borrow_mut().step(window, cx) {
                        cx.notify();
                    }
                    true
                });
                if !matches!(moved, Ok(true)) {
                    return;
                }
            }
        }));
    }

    pub(super) fn panel(
        &self,
        check: &ProviderCheck,
        on: &[ModelMode],
        p: Palette,
        window: &Window,
        cx: &Cx,
    ) -> Div {
        let model = &self.model;
        let index = self.slider.read(cx).value().end() as usize;
        let title = model.efforts.get(index).map(|effort| effort_label(effort));
        let change = action(
            "change-model",
            format!("Change model, {}", model.label),
            p,
            cx,
            |this, w, cx| this.show_models(w, cx),
        )
        .flex_shrink(1.)
        .min_w_0()
        .px(px(6.))
        .font_weight(FontWeight::MEDIUM)
        .child(framed_mark(&check.provider, p, cx))
        .child(div().min_w_0().truncate().child(model.label.clone()))
        .child(mark("chevron-right", 16., p.muted));
        let default = model
            .efforts
            .iter()
            .position(|e| e == &model.default_effort)
            .filter(|default| *default != index);
        let reset = default.map(|default| {
            icon(
                "reset-effort",
                format!("Reset to {}", effort_label(&model.default_effort)),
                "rotate-ccw",
                p,
                cx,
                move |this, _, cx| this.set_effort(default, cx),
            )
            .size(px(24.))
        });
        let header = row().gap(px(4.)).child(change).child(
            row()
                .ml_auto()
                .flex_shrink_0()
                .gap(px(4.))
                .pr(px(8.))
                .children(reset)
                .children(
                    title
                        .clone()
                        .map(|title| div().font_weight(FontWeight::MEDIUM).child(title)),
                ),
        );
        column()
            .p(px(8.))
            .gap(px(4.))
            .child(header)
            .children(
                title
                    .filter(|_| model.efforts.len() > 1)
                    .map(|title| self.stream(index, title, p, window, cx)),
            )
            .when(!model.modes.is_empty(), |card| {
                card.child(self.modes(on, p, cx))
            })
    }

    /// The model's modes as plain words: a plus offers one, a check says that
    /// it is on.
    fn modes(&self, on: &[ModelMode], p: Palette, cx: &Cx) -> Stateful<Div> {
        let alone = self.model.efforts.len() < 2;
        let words = self.model.modes.iter().enumerate().map(|(at, &mode)| {
            let on = on.contains(&mode);
            let (glyph, ink) = if on {
                ("check-lg", p.foreground)
            } else {
                ("plus", p.muted)
            };
            action(
                format!("model-mode-{}", mode.label()),
                mode.label(),
                p,
                cx,
                move |this, _, cx| this.set_mode(mode, !on, cx),
            )
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .when(at == 0 && alone, |el| el.track_focus(&self.focus))
            .h(px(24.))
            .px(px(6.))
            .gap(px(4.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(ink)
            .when(on, |el| el.font_weight(FontWeight::MEDIUM))
            .child(mark(glyph, 14., ink))
            .child(mode.label())
            .tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(mode.cost()).build(w, cx)
            })
        });
        // Two pixels in, so the marks sit under the provider's.
        row()
            .id("model-modes")
            .role(Role::Group)
            .aria_label("Modes")
            .pl(px(2.))
            .gap(px(4.))
            .children(words)
    }

    /// The level shows that the keyboard is on it.
    pub(super) fn has_mark(&self, window: &Window) -> bool {
        self.focus.is_focused(window) && (self.marked || window.last_input_was_keyboard())
    }

    /// The approved slider has no handle. The splash stands at the level, and
    /// every other level is a dot.
    fn stream(&self, index: usize, title: String, p: Palette, window: &Window, cx: &Cx) -> Slider {
        let model = &self.model;
        let last = model.efforts.len() - 1;
        let scale = Scale { index, last };
        let endless = |stop: usize| model.efforts[stop] == ENDLESS;
        let middle = current::HEIGHT / 2.;
        let mut bar = SliderIndicator::new(&self.slider)
            .relative()
            .w_full()
            .h(px(current::HEIGHT));
        if index < last {
            let end = if endless(last) { -1.5 } else { 0. };
            bar = bar.child(
                div()
                    .absolute()
                    .left(relative(scale.share(index, 1.5)))
                    .right(relative(1. - scale.share(last, end)))
                    .top(px(middle - 0.5))
                    .h(px(1.))
                    .bg(p.muted.opacity(0.3)),
            );
        }
        bar = bar.child(current::drawing(self.current.clone(), p.accent, cx));
        for stop in (0..=last).filter(|stop| *stop != index) {
            let dot = div().absolute().left(relative(scale.share(stop, 0.)));
            bar = bar.child(if endless(stop) {
                // Past the scale: it runs on, so it is no plain stop.
                dot.ml(px(-12.))
                    .top(px(middle - 12.))
                    .w(px(24.))
                    .text_center()
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .text_color(p.muted)
                    .child("∞")
            } else {
                let (radius, color) = if stop < index {
                    (3., p.accent)
                } else {
                    (2.5, p.muted.opacity(0.7))
                };
                dot.ml(px(-radius))
                    .top(px(middle - radius))
                    .size(px(radius * 2.))
                    .rounded_full()
                    .bg(color)
            });
        }
        if self.has_mark(window) {
            bar = bar.child(
                div()
                    .absolute()
                    .left(relative(scale.share(index, 0.)))
                    .ml(px(-6.))
                    .top_0()
                    .w(px(12.))
                    .h_full()
                    .rounded_full()
                    .shadow(p.focus_halo()),
            );
        }
        let track = SliderTrack::new(&self.slider)
            .w_full()
            .pl(px(current::LEFT))
            .pr(px(16.))
            .cursor_default()
            .child(bar);
        Slider::new(&self.slider)
            .w_full()
            .track_focus(&self.focus)
            .accessibility_label(format!("Effort, {title}"))
            .child(track)
    }
}

impl Picker {
    fn set_effort(&mut self, index: usize, cx: &mut Cx) {
        let (Some(check), Some(selection)) = (self.check(cx), self.selection(cx)) else {
            return;
        };
        let (Some(control), Some(target)) = (&self.effort, &self.target) else {
            return;
        };
        if target.settings(check, selection) != Some(&control.model)
            || index == level(&control.model, selection)
        {
            return;
        }
        let Some(effort) = control.model.efforts.get(index) else {
            return;
        };
        let next = ModelSelection {
            effort: Some(effort.clone()),
            ..selection.clone()
        };
        self.send_selection(next, cx);
    }

    fn set_mode(&mut self, mode: ModelMode, on: bool, cx: &mut Cx) {
        let (Some(selection), Some(control)) = (self.selection(cx), &self.effort) else {
            return;
        };
        if selection.model != control.model.id || selection.modes.contains(&mode) == on {
            return;
        }
        let mut next = selection.clone();
        if on {
            next.modes.push(mode);
        } else {
            next.modes.retain(|other| *other != mode);
        }
        self.send_selection(next, cx);
    }

    fn send_selection(&mut self, next: ModelSelection, cx: &mut Cx) {
        let command = self.conversation.read(cx).selection_command(next, None, cx);
        if let Some(command) = command {
            self.services
                .submissions
                .send(Purpose::WorkSettings, command, cx);
        }
    }
}
