//! A settled visual fence is data. Its entire lifetime is tied to the mounted
//! message, including its parsed tree, subscriptions and local input values.
mod content;
mod expression;
mod fragment;
#[cfg(test)]
mod tests;

use crate::theme::Palette;
use fragment::Fragment;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, SharedString, Subscription, Window, div,
    prelude::*, px, relative,
};
use gpui_component::{
    Sizable, WindowExt,
    button::{Button, ButtonVariants},
    slider::{SliderEvent, SliderState},
};
use gpui_kit_assets::IconName;

struct Visual {
    model: Fragment,
    sliders: Vec<Entity<SliderState>>,
    _subscriptions: Vec<Subscription>,
    values: Vec<f64>,
    disclosures: Vec<bool>,
    tab: usize,
    dirty: bool,
    showing_source: bool,
    copied: bool,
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
                copied: false,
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
    let (label, icon) = if visual.showing_source {
        ("Show visual", IconName::Eye)
    } else {
        ("Show code", IconName::SquareCode)
    };
    let toggle = fence.clone();
    let copy = fence.clone();
    let copy_label = if visual.copied { "Copied" } else { "Copy code" };
    let header = div()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_color(palette.muted)
        .text_size(px(palette.ui_size - 2.))
        .child(div().flex_1().child("Visual"))
        .child(
            Button::new("source")
                .xsmall()
                .ghost()
                .icon(icon)
                .accessibility_label(label)
                .tooltip(label)
                .on_click(move |_, _, cx| {
                    change(&toggle, cx, |v, _| v.showing_source = !v.showing_source)
                }),
        )
        .child(
            Button::new("copy")
                .xsmall()
                .ghost()
                .accessibility_label(copy_label)
                .tooltip(copy_label)
                .icon(if visual.copied {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .on_click(move |_, _, cx| {
                    let source = copy.read(cx).source.to_string();
                    cx.write_to_clipboard(ClipboardItem::new_string(source));
                    change(&copy, cx, |v, _| v.copied = true);
                    let weak = copy.downgrade();
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(1200))
                            .await;
                        _ = weak.update(cx, |state, cx| {
                            if let Some(v) = &mut state.visual {
                                v.copied = false;
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }),
        );
    let mut card = div()
        .id(("visual-card", fence.entity_id()))
        .w_full()
        .min_w_0()
        .rounded(px(10.))
        .bg(palette.code)
        .px(px(12.))
        .py(px(8.))
        .child(header);
    if visual.showing_source {
        card = card.child(
            div()
                .id("visual-source")
                .overflow_x_scroll()
                .whitespace_nowrap()
                .font_family(gpui_base::Theme::global(cx).tokens.typography.mono.clone())
                .text_size(px(palette.code_size))
                .line_height(relative(16. / 12.))
                .child(state.source.clone()),
        );
    } else {
        let mut footer = div()
            .flex()
            .justify_end()
            .gap(px(4.))
            .mt(px(8.))
            .text_color(palette.muted);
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
        card = card
            .child(
                div()
                    .id("visual-content")
                    .max_h(px(384.))
                    .overflow_y_scroll()
                    .child(visual.content(&fence, palette, cx)),
            )
            .child(footer);
    }
    Some(card.into_any_element())
}
