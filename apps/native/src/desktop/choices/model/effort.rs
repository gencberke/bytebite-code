use super::*;
use gpui_base::{
    Slider, SliderIndicator, SliderThumb, SliderTrack,
    slider::{SliderEvent, SliderState},
};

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

pub(super) struct Effort {
    model: ModelInfo,
    slider: Entity<SliderState>,
    focus: FocusHandle,
    dragging: bool,
    _listen: Subscription,
}

impl Effort {
    pub(super) fn sync(
        current: &mut Option<Self>,
        key: TabId,
        model: &ModelInfo,
        selection: &ModelSelection,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let selected = level(model, selection) as f32;
        if let Some(control) = current
            && control.model == *model
        {
            if !control.dragging && control.slider.read(cx).value().end() != selected {
                control
                    .slider
                    .update(cx, |slider, cx| slider.set_value(selected, window, cx));
            }
            return;
        }
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max((model.efforts.len() - 1) as f32)
                .step(1.)
                .default_value(selected)
        });
        let listen = cx.subscribe(&slider, move |this, source, event: &SliderEvent, cx| {
            let Some(control) = this
                .model_picker
                .as_mut()
                .and_then(|p| p.effort.as_mut())
                .filter(|e| e.slider == source)
            else {
                return;
            };
            control.dragging = matches!(event, SliderEvent::Change(_));
            if let SliderEvent::Release(value) = event {
                this.set_effort(key, value.end() as usize, cx);
            }
            cx.notify();
        });
        let focus = cx.focus_handle().tab_stop(true);
        focus.focus(window, cx);
        *current = Some(Self {
            model: model.clone(),
            slider,
            focus,
            dragging: false,
            _listen: listen,
        });
    }

    pub(super) fn panel(
        &self,
        key: TabId,
        desktop: &Desktop,
        check: &ProviderCheck,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let model = &self.model;
        let index = self.slider.read(cx).value().end() as usize;
        let title = effort_label(&model.efforts[index]);
        let change = action(
            "change-model",
            format!("Change model, {}", model.label),
            p,
            cx,
            |this, w, cx| {
                if let Some(picker) = this.model_picker.as_mut() {
                    picker.show_models(w, cx);
                }
            },
        )
        .h(px(24.))
        .max_w_full()
        .px(px(4.))
        .text_color(p.muted)
        .child(sidebar::provider_mark(
            &check.provider,
            desktop.style.preferences.provider_colors,
            p,
        ))
        .child(div().min_w_0().truncate().child(model.label.clone()))
        .child(mark("chevron-right", 14., p.muted));
        let mut header = row()
            .items_start()
            .gap(px(8.))
            .child(div().w(px(28.)))
            .child(
                column()
                    .flex_1()
                    .items_center()
                    .child(div().font_weight(FontWeight::MEDIUM).child(title.clone()))
                    .child(change),
            );
        let reset = model
            .efforts
            .iter()
            .position(|e| e == &model.default_effort);
        if let Some(default) = reset
            && default != index
        {
            header = header.child(icon(
                "reset-effort",
                format!("Reset to {}", effort_label(&model.default_effort)),
                "rotate-ccw",
                p,
                cx,
                move |this, _, cx| this.set_effort(key, default, cx),
            ));
        } else {
            header = header.child(
                row()
                    .size(px(28.))
                    .justify_center()
                    .when(reset.is_some(), |el| {
                        el.child(mark("rotate-ccw", 16., p.muted.opacity(0.5)))
                    }),
            );
        }

        let last = (model.efforts.len() - 1) as f32;
        let position = relative(index as f32 / last);
        let mut indicator = SliderIndicator::new(&self.slider)
            .relative()
            .w_full()
            .h(px(32.))
            .child(
                div()
                    .absolute()
                    .left(px(-16.))
                    .right(relative(1. - index as f32 / last))
                    .h_full()
                    .rounded_full()
                    .bg(p.accent),
            );
        for i in 0..model.efforts.len() {
            if i == index {
                continue;
            }
            let color = if i < index {
                p.accent_text.opacity(0.5)
            } else {
                p.muted.opacity(0.6)
            };
            indicator = indicator.child(
                div()
                    .absolute()
                    .left(relative(i as f32 / last))
                    .ml(px(-3.))
                    .top(px(13.))
                    .size(px(6.))
                    .rounded_full()
                    .bg(color),
            );
        }
        let thumb = SliderThumb::new(&self.slider)
            .absolute()
            .left(position)
            .ml(px(-20.))
            .top(px(-4.))
            .size(px(40.))
            .rounded_full()
            .border_4()
            .border_color(p.panel)
            .bg(p.accent);
        let track = SliderTrack::new(&self.slider)
            .w_full()
            .px(px(16.))
            .rounded_full()
            .bg(p.hover)
            .child(indicator.child(thumb));
        let slider = Slider::new(&self.slider)
            .w_full()
            .px(px(4.))
            .track_focus(&self.focus)
            .accessibility_label(format!("Effort, {title}"))
            .child(track);
        column().p(px(12.)).gap(px(12.)).child(header).child(slider)
    }
}

impl Desktop {
    fn set_effort(&mut self, key: TabId, index: usize, cx: &mut Cx) {
        let (Some(picker), Some(check), Some(selection)) = (
            self.model_picker.as_ref(),
            self.check(key, cx),
            self.selection(key, cx),
        ) else {
            return;
        };
        let (Some(control), Some(target)) = (&picker.effort, &picker.target) else {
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
        if let Some(command) = self.selection_command(key, next, cx) {
            self.send(Purpose::WorkSettings, command, cx);
        }
    }
}
