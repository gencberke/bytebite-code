//! A settled visual fence is data. Its entire lifetime is tied to the mounted
//! message, including its parsed tree, subscriptions and local input values.
mod content;
mod expression;
mod fragment;
#[cfg(test)]
mod tests;

use super::figure::Figure;
use crate::theme::Palette;
use fragment::Fragment;
use gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Sizable, WindowExt,
    button::{Button, ButtonVariants},
    slider::{SliderEvent, SliderState},
};

struct Visual {
    model: Fragment,
    sliders: Vec<Entity<SliderState>>,
    _subscriptions: Vec<Subscription>,
    values: Vec<f64>,
    disclosures: Vec<bool>,
    tab: usize,
    dirty: bool,
    showing_source: bool,
}

struct Fence {
    source: SharedString,
    visual: Option<Visual>,
}

impl Fence {
    fn new(source: &str, cx: &mut Context<Self>) -> Self {
        let visual = Fragment::parse(source).map(|model| {
            let mut sliders = Vec::new();
            let mut subscriptions = Vec::new();
            for (index, range) in model.sliders.iter().enumerate() {
                let slider = cx.new(|_| {
                    SliderState::new()
                        .min(range.position(range.min))
                        .max(range.position(range.max))
                        .step(if range.indexed() {
                            1.
                        } else {
                            range.step as f32
                        })
                        .default_value(range.position(range.initial))
                });
                subscriptions.push(cx.subscribe(
                    &slider,
                    move |fence, _, event: &SliderEvent, cx| {
                        if let SliderEvent::Change(value) = event
                            && let Some(view) = &mut fence.visual
                        {
                            view.values[index] = view.model.sliders[index].value(value.start());
                            view.dirty = true;
                            cx.notify();
                        }
                    },
                ));
                sliders.push(slider);
            }
            Visual {
                values: model.sliders.iter().map(|s| s.initial).collect(),
                disclosures: model.disclosures.clone(),
                model,
                sliders,
                _subscriptions: subscriptions,
                tab: 0,
                showing_source: false,
                dirty: false,
            }
        });
        Self {
            source: source.to_owned().into(),
            visual,
        }
    }
}

impl fragment::Range {
    // Keep actual numeric bounds available to assistive technology. With
    // large offsets f32 cannot separate adjacent steps, so use indices
    // there and announce the original number in the slider's label.
    fn indexed(&self) -> bool {
        let precision = self.min.abs().max(self.max.abs()) * f64::from(f32::EPSILON);
        self.step.min(self.max - self.min) <= 4. * precision
            || (self.min as f32) == (self.max as f32)
    }

    fn position(&self, value: f64) -> f32 {
        if self.indexed() {
            ((value - self.min) / self.step) as f32
        } else {
            value as f32
        }
    }

    fn value(&self, position: f32) -> f64 {
        if position >= self.position(self.max) {
            return self.max;
        }
        let index = if self.indexed() {
            f64::from(position)
        } else {
            (f64::from(position) - self.min) / self.step
        };
        (self.min + index.round() * self.step).clamp(self.min, self.max)
    }
}

fn change(fence: &Entity<Fence>, cx: &mut App, edit: impl FnOnce(&mut Visual, &mut App)) {
    fence.update(cx, |fence, cx| {
        if let Some(view) = &mut fence.visual {
            edit(view, cx);
            cx.notify();
        }
    });
}

struct Expanded {
    fence: Entity<Fence>,
    palette: Palette,
    _watch: Subscription,
}

impl Render for Expanded {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = (window.viewport_size().height - px(144.)).max(px(120.));
        let visual = self.fence.read(cx).visual.as_ref();
        div()
            .id("expanded-visual")
            .max_h(height)
            .overflow_y_scroll()
            .children(visual.map(|v| v.content(&self.fence, self.palette, cx)))
    }
}

pub(super) fn render(
    id: &str,
    source: &str,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    // An over-budget fence must not allocate a second copy of the message.
    if source.len() > 3 * 16_384 {
        return None;
    }
    let fence = window.use_keyed_state(format!("visual/{id}"), cx, |_, cx| Fence::new(source, cx));
    if fence.read(cx).source.as_str() != source {
        fence.update(cx, |state, cx| *state = Fence::new(source, cx));
    }
    let state = fence.read(cx);
    let visual = state.visual.as_ref()?;
    let figure = Figure {
        id,
        label: "Visual".into(),
        show: "Show visual",
        showing_source: visual.showing_source,
        source: state.source.clone(),
    };
    let toggle = fence.clone();
    let toggle =
        move |cx: &mut App| change(&toggle, cx, |v, _| v.showing_source = !v.showing_source);
    let mut card = figure.card(palette, toggle, window, cx);
    let state = fence.read(cx);
    let visual = state.visual.as_ref()?;
    if visual.showing_source {
        card = card.child(figure.source(palette, cx));
    } else {
        let mut footer = div()
            .flex()
            .justify_end()
            .gap(px(4.))
            .mt(px(8.))
            .text_color(palette.chat_faint());
        if visual.dirty {
            let reset = fence.clone();
            footer = footer.child(
                Button::new("reset")
                    .xsmall()
                    .ghost()
                    .label("Reset inputs")
                    .on_click(move |_, window, cx| {
                        change(&reset, cx, |view, cx| {
                            for (index, range) in view.model.sliders.iter().enumerate() {
                                view.values[index] = range.initial;
                                view.sliders[index].update(cx, |slider, cx| {
                                    slider.set_value(range.position(range.initial), window, cx)
                                });
                            }
                            view.dirty = false;
                        })
                    }),
            );
        }
        let expand = fence.clone();
        footer = footer.child(
            Button::new("expand")
                .xsmall()
                .ghost()
                .text_color(palette.chat_faint())
                .label("Expand")
                .accessibility_label("Expand visual")
                .on_click(move |_, window, cx| {
                    let expanded = cx.new(|cx| Expanded {
                        _watch: cx.observe(&expand, |_, _, cx| cx.notify()),
                        fence: expand.clone(),
                        palette,
                    });
                    window.open_dialog(cx, move |dialog, window, _| {
                        let width =
                            (window.viewport_size().width - px(32.)).clamp(px(120.), px(768.));
                        dialog
                            .title("Visual")
                            .width(width)
                            .max_w(width)
                            .child(expanded.clone())
                    });
                }),
        );
        card = card.child(
            div()
                .px(px(12.))
                .pb(px(8.))
                .child(
                    div()
                        .id("visual-content")
                        .max_h(px(384.))
                        .overflow_y_scroll()
                        .child(visual.content(&fence, palette, cx)),
                )
                .child(footer),
        );
    }
    Some(card.into_any_element())
}
