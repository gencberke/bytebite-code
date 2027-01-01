//! The provider column. It waits behind the card, and a small tab outside the
//! card's left edge brings it out. What is on narrows the list.
use super::*;
use gpui::accesskit::Toggled;

const TAB: Size<f32> = Size {
    width: 13.,
    height: 48.,
};
/// How much farther than its own edge the tab can be hit, for a finger.
const REACH: f32 = 12.;
/// One pixel of it is under the card's own hairline.
const COLUMN: f32 = 46.;
/// Keeps the shadow of the column while the card's edge clips it.
const SHADE: f32 = 8.;

pub(super) fn unavailable(check: &ProviderCheck) -> Option<&str> {
    if check.checking {
        return Some("Checking provider availability.");
    }
    if let Some(message) = &check.error {
        return Some(message);
    }
    match &check.availability {
        Some(a) => a.compatibility.refusal(),
        None => Some("Provider availability has not been checked."),
    }
}

/// A provider's mark in the room that other marks take.
pub(super) fn framed_mark(provider: &str, p: Palette, cx: &App) -> Div {
    let colors = cx.global::<Appearance>().preferences.provider_colors;
    row()
        .size(px(16.))
        .flex_shrink_0()
        .justify_center()
        .child(sidebar::provider_mark(provider, colors, p))
}

enum Place {
    Behind,
    Out,
    /// On its way behind the card, which the task ends.
    Leaving(#[allow(dead_code)] Task<()>),
}

pub(super) struct Column {
    place: Place,
    focus: FocusHandle,
    pub(super) first: FocusHandle,
    _left: Subscription,
}

impl Column {
    pub(super) fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let focus = cx.focus_handle();
        let left = cx.on_focus_out(&focus, window, |this, _, window, cx| {
            this.show_column(false, window, cx)
        });
        Self {
            place: Place::Behind,
            focus,
            first: cx.focus_handle().tab_stop(true),
            _left: left,
        }
    }

    pub(super) fn put_away(&mut self) {
        self.place = Place::Behind;
    }
}

impl Picker {
    pub(super) fn instance_label(&self, check: &ProviderCheck, cx: &App) -> String {
        let snapshot = &self.services.model.read(cx).snapshot;
        let name = provider_label(&check.provider);
        if snapshot.provider_checks.iter().any(|other| {
            other.provider == check.provider && other.provider_instance != check.provider_instance
        }) {
            let account = snapshot
                .provider_profiles
                .iter()
                .find(|profile| profile.provider_instance == check.provider_instance)
                .map_or("Default", |profile| profile.display_name.as_str());
            format!("{name} · {account}")
        } else {
            name.into()
        }
    }

    /// The providers this conversation can use, in the order they are shown.
    pub(super) fn instances<'a>(&self, cx: &'a App) -> Vec<&'a ProviderCheck> {
        if self.locked(cx) {
            return self.check(cx).into_iter().collect();
        }
        let checks = &self.services.model.read(cx).snapshot.provider_checks;
        let mut instances = checks.iter().collect::<Vec<_>>();
        instances.sort_by_key(|check| {
            // As the Providers page has them.
            let place = match check.provider_instance.as_str() {
                "default" => 0,
                "claude" => 1,
                "antigravity" => 2,
                "opencode" => 3,
                _ => 4,
            };
            (place, &check.provider_instance)
        });
        instances
    }

    pub(super) fn filterable(&self, cx: &App) -> bool {
        self.instances(cx).len() > 1
    }

    /// The filters in the order of the column, without providers that are gone.
    pub(super) fn filters(&self, cx: &App) -> Vec<SharedString> {
        let instances = self.instances(cx);
        if instances.len() < 2 {
            return vec![];
        }
        let on = &self.launch.read(cx).model_filters;
        instances
            .iter()
            .filter_map(|check| {
                on.iter()
                    .find(|id| id.as_ref() == check.provider_instance)
                    .cloned()
            })
            .collect()
    }

    pub(super) fn clear_filters(&mut self, cx: &mut Cx) {
        self.launch
            .update(cx, |launch, _| launch.model_filters.clear());
        cx.notify();
    }

    fn toggle_filter(&mut self, instance: &SharedString, cx: &mut Cx) {
        self.launch.update(cx, |launch, _| {
            let on = &mut launch.model_filters;
            match on.iter().position(|id| id == instance) {
                Some(at) => drop(on.remove(at)),
                None => on.push(instance.clone()),
            }
        });
        cx.notify();
    }

    fn show_column(&mut self, out: bool, window: &mut Window, cx: &mut Cx) {
        if out == matches!(self.column.place, Place::Out) {
            return;
        }
        let motion = Palette::current(cx).motion;
        self.column.place = if out {
            Place::Out
        } else if matches!(self.column.place, Place::Behind)
            || bytebite_code_native::theme::motion_reduced(motion, cx.reduce_motion())
        {
            Place::Behind
        } else {
            let ends = Duration::from_millis(bytebite_code_native::theme::MOTION_SLOW_MS);
            Place::Leaving(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(ends).await;
                let _ = this.update(cx, |this, cx| {
                    this.column.place = Place::Behind;
                    cx.notify();
                });
            }))
        };
        cx.notify();
    }

    /// The pointer went elsewhere. The search takes the keys again that a
    /// press on a mark had moved away.
    fn leave_column(&mut self, window: &mut Window, cx: &mut Cx) {
        if matches!(self.column.place, Place::Out) {
            self.show_column(false, window, cx);
            self.search.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    fn column_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Cx) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() || !matches!(key, "up" | "down") {
            return;
        }
        cx.stop_propagation();
        let before = window.focused(cx);
        // Moving past an end comes back at once, and must not close the column.
        let mark = self.column.focus.clone();
        if key == "down" {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        if !mark.contains_focused(window, cx)
            && let Some(before) = before
        {
            before.focus(window, cx);
        }
    }

    /// The tab, or the column over its place, left of the card's edge.
    pub(super) fn provider_filter(&self, p: Palette, cx: &Cx) -> Option<Div> {
        if !self.filterable(cx) {
            return None;
        }
        let tone = p
            .background
            .blend(p.foreground.opacity(if p.dark { 0.06 } else { 0.04 }));
        let plain = Palette {
            hover: tone,
            pressed: tone,
            ..p
        };
        let filters = self.filters(cx);
        let out = matches!(self.column.place, Place::Out);
        let behind = matches!(self.column.place, Place::Behind);
        let label = match filters.len() {
            0 => "Filter by provider".to_owned(),
            on => format!("Filter by provider, {on} on"),
        };
        let reach = div()
            .id("model-filter")
            .relative()
            .flex()
            .flex_col()
            .items_end()
            .justify_center()
            // A key press does not mean that the pointer left.
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|this, over: &bool, window, cx| {
                if *over {
                    this.show_column(true, window, cx);
                } else {
                    this.leave_column(window, cx);
                }
            }));
        let reach = if behind {
            let handle = if filters.is_empty() {
                p.muted.opacity(0.6)
            } else {
                p.foreground
            };
            reach
                .w(px(TAB.width + REACH))
                .h(px(TAB.height + 16.))
                .occlude()
                .cursor_default()
                // A press beside the tab, where a finger lands.
                .on_click(cx.listener(|this, _, window, cx| this.show_column(true, window, cx)))
                .child(
                    action("model-filter-tab", label, plain, cx, |this, window, cx| {
                        // Without the pointer there, the marks take the keyboard.
                        let keyboard = window.last_input_was_keyboard();
                        this.show_column(true, window, cx);
                        if keyboard {
                            this.column.first.focus(window, cx);
                        }
                    })
                    .aria_expanded(false)
                    .w(px(TAB.width))
                    .h(px(TAB.height))
                    .justify_center()
                    .pr(px(1.))
                    .rounded_none()
                    .rounded_l(px(12.))
                    .bg(tone)
                    .shadow_xs()
                    .border_1()
                    .border_r_0()
                    .border_color(p.border)
                    .child(
                        div()
                            .w(px(2.))
                            .h(px(16.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(handle),
                    ),
                )
                .into_any_element()
        } else {
            let marks = self
                .instances(cx)
                .into_iter()
                .enumerate()
                .map(|(at, check)| {
                    let id = SharedString::from(check.provider_instance.clone());
                    let on = filters.contains(&id);
                    let label = self.instance_label(check, cx);
                    let reason = unavailable(check);
                    let title = reason
                        .map_or_else(|| label.clone(), |reason| format!("{label} · {reason}"));
                    let chosen = id.clone();
                    action(
                        format!("filter-provider-{id}"),
                        title.clone(),
                        p,
                        cx,
                        move |this, _, cx| this.toggle_filter(&chosen, cx),
                    )
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .when(at == 0, |el| el.track_focus(&self.column.first))
                    .size(px(28.))
                    .justify_center()
                    .rounded(px(8.))
                    .when(on, |el| el.bg(p.hover))
                    .tooltip(move |w, cx| {
                        bytebite_code_native::tooltip::Tooltip::new(title.clone()).build(w, cx)
                    })
                    .child(
                        framed_mark(&check.provider, p, cx)
                            .when(reason.is_some(), |el| el.opacity(0.5)),
                    )
                });
            let body = column()
                .id("model-filter-column")
                .role(Role::Group)
                .aria_label("Filter by provider")
                .track_focus(&self.column.focus)
                .on_key_down(cx.listener(Self::column_key))
                .relative()
                .w(px(COLUMN))
                .p(px(8.))
                .pr(px(9.))
                .gap(px(4.))
                .bg(tone)
                .border_1()
                .border_r_0()
                .border_color(p.border)
                .rounded_l(px(12.))
                .shadow_xs()
                .children(marks)
                // The card's shadow on the column.
                .child(div().absolute().top_0().bottom_0().right_0().w(px(8.)).bg(
                    linear_gradient(
                        270.,
                        linear_color_stop(black().opacity(if p.dark { 0.28 } else { 0.18 }), 0.),
                        linear_color_stop(transparent_black(), 1.),
                    ),
                ));
            let still = bytebite_code_native::theme::motion_reduced(p.motion, cx.reduce_motion());
            let body = if still {
                body.into_any_element()
            } else {
                let slide = Animation::new(Duration::from_millis(
                    bytebite_code_native::theme::MOTION_SLOW_MS,
                ))
                .with_easing(ease_out_quint());
                body.with_animation(
                    ("model-filter-slides", usize::from(out)),
                    slide,
                    move |el, at| el.left(px(COLUMN * if out { 1. - at } else { at })),
                )
                .into_any_element()
            };
            reach
                .w(px(COLUMN))
                .when(out, |el| {
                    el.occlude().on_mouse_down_out(
                        cx.listener(|this, _, window, cx| this.leave_column(window, cx)),
                    )
                })
                .child(
                    // Clipped at the card's edge, so that the column comes
                    // out from behind it.
                    div()
                        .pl(px(SHADE))
                        .py(px(SHADE))
                        .my(px(-SHADE))
                        .ml(px(-SHADE))
                        .overflow_hidden()
                        .child(body),
                )
                .into_any_element()
        };
        Some(
            row()
                .absolute()
                .top_0()
                .bottom_0()
                // One pixel over the card's own hairline, which stays in front.
                .right(px(WIDTH - 1.))
                .child(reach),
        )
    }
}
