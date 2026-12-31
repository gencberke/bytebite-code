use super::*;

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

impl Desktop {
    pub(super) fn instance_label(&self, check: &ProviderCheck, cx: &App) -> String {
        let snapshot = &self.model.read(cx).snapshot;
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

    pub(super) fn instance_rail(&self, key: TabId, locked: bool, p: Palette, cx: &Cx) -> Div {
        let current = self.check(key, cx);
        let mut rail = column()
            .w(px(44.))
            .flex_shrink_0()
            .bg(p.code)
            .items_center()
            .py(px(4.))
            .gap(px(4.));
        let mut instances = self
            .model
            .read(cx)
            .snapshot
            .provider_checks
            .iter()
            .collect::<Vec<_>>();
        instances.sort_by_key(|c| &c.provider_instance);
        for check in instances {
            let active = current.is_some_and(|c| c.provider_instance == check.provider_instance);
            if locked && !active {
                continue;
            }
            let label = self.instance_label(check, cx);
            let symbol = sidebar::provider_mark(
                &check.provider,
                cx.global::<Appearance>().preferences.provider_colors,
                p,
            );
            if locked {
                rail = rail.child(
                    row()
                        .size(px(28.))
                        .justify_center()
                        .rounded(px(8.))
                        .bg(p.hover)
                        .id("locked-model-provider")
                        .role(Role::Image)
                        .aria_label(label)
                        .child(symbol),
                );
                break;
            }
            let id = check.provider_instance.clone();
            let reason = unavailable(check);
            let title =
                reason.map_or_else(|| label.clone(), |reason| format!("{label} · {reason}"));
            rail = rail.child(
                action(
                    format!("pick-provider-{id}"),
                    label,
                    p,
                    cx,
                    move |this, w, cx| {
                        this.select_instance(key, &id, w, cx);
                    },
                )
                .size(px(28.))
                .justify_center()
                .rounded(px(8.))
                .when(active, |el| el.bg(p.hover))
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                })
                .child(symbol.when(reason.is_some(), |el| el.opacity(0.5))),
            );
        }
        if !locked && current.is_none_or(|check| unavailable(check).is_some()) {
            rail = rail.child(icon(
                "add-provider",
                "Manage providers…",
                "settings-2",
                p,
                cx,
                |this, w, cx| this.show_settings(true, w, cx),
            ));
        }
        rail
    }

    fn select_instance(&mut self, key: TabId, instance: &str, window: &mut Window, cx: &mut Cx) {
        if self.tabs.get(&key).is_none_or(|tab| tab.session.is_some()) {
            return;
        }
        let Some(check) = self.model.read(cx).check(instance) else {
            return;
        };
        self.initial_provider.picked();
        if unavailable(check).is_some() {
            if let Some(picker) = self.model_picker.as_mut() {
                picker.preview = Some(instance.into());
                picker.target = None;
                picker.effort = None;
                cx.notify();
            }
            return;
        }
        if self
            .check(key, cx)
            .is_some_and(|c| c.provider_instance == instance)
            && !self.submissions.read(cx).configuration.retry_provider()
        {
            if let Some(picker) = self.model_picker.as_mut()
                && picker.preview.take().is_some()
            {
                picker.show_models(window, cx);
            }
            return;
        }
        if self.submissions.send(
            Purpose::WorkSettings,
            Command::SelectProvider {
                command_id: id(),
                provider_instance: instance.into(),
            },
            cx,
        ) && let Some(picker) = self.model_picker.as_mut()
        {
            picker.show_models(window, cx);
        }
    }
}
