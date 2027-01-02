//! The provider column. It stands outside the card's left edge beside the
//! model list. What is on narrows the list.
use super::*;
use gpui::accesskit::Toggled;

/// One pixel of it is under the card's own hairline.
const COLUMN: f32 = 46.;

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

    /// The button that does it goes with the filters, so the search takes the keys.
    pub(super) fn clear_filters(&mut self, window: &mut Window, cx: &mut Cx) {
        self.launch
            .update(cx, |launch, _| launch.model_filters.clear());
        self.search.update(cx, |input, cx| input.focus(window, cx));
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

    fn column_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Cx) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() || !matches!(key, "up" | "down") {
            return;
        }
        cx.stop_propagation();
        let before = window.focused(cx);
        if key == "down" {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        // The first and the last mark hold it.
        if !self.column.contains_focused(window, cx)
            && let Some(before) = before
        {
            before.focus(window, cx);
        }
    }

    /// The column left of the card's edge, while there is a choice of providers.
    pub(super) fn provider_filter(&self, p: Palette, cx: &Cx) -> Option<Div> {
        if !self.filterable(cx) {
            return None;
        }
        let tone = p
            .background
            .blend(p.foreground.opacity(if p.dark { 0.06 } else { 0.04 }));
        // A press on the column leaves the keys with the search.
        let keep_focus = |_: &MouseDownEvent, window: &mut Window, _: &mut App| {
            window.prevent_default();
        };
        let filters = self.filters(cx);
        let marks = self.instances(cx).into_iter().map(|check| {
            let id = SharedString::from(check.provider_instance.clone());
            let on = filters.contains(&id);
            let label = self.instance_label(check, cx);
            let reason = unavailable(check);
            let title =
                reason.map_or_else(|| label.clone(), |reason| format!("{label} · {reason}"));
            let chosen = id.clone();
            action(
                format!("filter-provider-{id}"),
                title.clone(),
                p,
                cx,
                move |this, _, cx| this.toggle_filter(&chosen, cx),
            )
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .on_mouse_down(MouseButton::Left, keep_focus)
            .size(px(28.))
            .justify_center()
            .rounded(px(8.))
            .when(on, |el| el.bg(p.hover))
            .tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(title.clone()).build(w, cx)
            })
            .child(framed_mark(&check.provider, p, cx).when(reason.is_some(), |el| el.opacity(0.5)))
        });
        let body =
            column()
                .id("model-filter-column")
                .role(Role::Group)
                .aria_label("Filter by provider")
                .track_focus(&self.column)
                .on_key_down(cx.listener(Self::column_key))
                .on_mouse_down(MouseButton::Left, keep_focus)
                .occlude()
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
        Some(
            row()
                .absolute()
                .top_0()
                .bottom_0()
                // One pixel under the card's own hairline, which stays in front.
                .right(px(WIDTH - 1.))
                .child(body),
        )
    }
}
