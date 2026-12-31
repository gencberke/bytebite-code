use super::*;
use crate::{dispatch::StatusAction, usage};
use bytebite_code_contracts::ProviderUpdateCheckState;

impl Preferences {
    fn update_button(
        &self,
        key: String,
        label: &'static str,
        action: StatusAction,
        cx: &Context<Self>,
    ) -> Button {
        let disabled = self.status_requests.read(cx).blocked(&action);
        button(key, label, cx, move |this, _, cx| {
            if this.visible && !this.onboarding && this.page == Page::Providers {
                usage::submit(&this.status_requests, action.clone(), cx);
            }
        })
        .xsmall()
        .disabled(disabled)
    }

    pub(super) fn provider_update_actions(
        &self,
        updates: &ProviderUpdates,
        cx: &Context<Self>,
    ) -> Div {
        let checking = updates.check_state == Some(ProviderUpdateCheckState::Checking);
        let busy = checking
            || self.status_requests.read(cx).updating()
            || updates
                .entries
                .iter()
                .any(|entry| entry.state == ProviderUpdateState::Updating);
        let mut controls = actions().px_4().py_2().child(
            self.update_button(
                "refresh-providers".into(),
                if checking {
                    "Checking…"
                } else {
                    "Refresh provider updates"
                },
                StatusAction::RefreshUpdates,
                cx,
            )
            .disabled(busy),
        );
        if !cfg!(feature = "acceptance")
            && let Some(all) = StatusAction::all(&self.epoch, updates)
        {
            controls = controls.child(
                self.update_button("update-all".into(), "Update all", all, cx)
                    .disabled(busy),
            );
        }
        if let Some(reason) = self.status_requests.read(cx).update_error() {
            controls = controls.child(
                self.note(reason.to_owned(), cx)
                    .text_color(Palette::current(cx).danger),
            );
        } else {
            controls = match updates.check_state {
                Some(ProviderUpdateCheckState::Unavailable) => {
                    controls.child(self.note("Could not check for updates.", cx))
                }
                Some(ProviderUpdateCheckState::Current) if updates.entries.is_empty() => {
                    controls.child(self.note("Providers are up to date.", cx))
                }
                _ => controls,
            };
        }
        controls
    }

    pub(super) fn provider_update_line(
        &self,
        check: &ProviderCheck,
        updates: &ProviderUpdates,
        cx: &Context<Self>,
    ) -> Option<Div> {
        use ProviderUpdateState::*;
        let instance = &check.provider_instance;
        let entry = updates
            .entries
            .iter()
            .find(|e| &e.provider_instance == instance)?;
        let message = match entry.state {
            Available => "Update available",
            Updating => "Updating…",
            Updated => "Updated",
            Failed => "Update failed",
            Outdated if entry.current_version.is_none() => "Version unverified",
            Outdated => "Outdated",
        };
        let mut line =
            actions().child(self.note(format!("{message} · {}", entry.latest_version), cx));
        if matches!(entry.state, Available | Failed | Outdated)
            && entry.manual_command.is_none()
            && !cfg!(feature = "acceptance")
            && let Some(action) =
                StatusAction::update(&self.epoch, updates, instance, &check.provider)
        {
            let label = if entry.state == Available {
                "Update"
            } else {
                "Try again"
            };
            line = line.child(self.update_button(format!("update-{instance}"), label, action, cx));
        }
        if matches!(entry.state, Failed | Outdated | Updated)
            && let Some(action) = StatusAction::dismiss(&self.epoch, updates, instance)
        {
            line = line.child(
                self.update_button(format!("dismiss-{instance}"), "Dismiss", action, cx)
                    .ghost(),
            );
        }
        let mut detail = column().gap_2().px_4().pb_2().child(line);
        if let Some(output) = entry.output.as_deref().filter(|s| !s.is_empty()) {
            detail = detail.child(usage::installer_output(output, Palette::current(cx)));
        }
        if !matches!(entry.state, Updating | Updated)
            && let Some(command) = entry
                .manual_command
                .as_ref()
                .or(entry.fallback_command.as_ref())
        {
            let command = command.clone();
            let id = instance.clone();
            detail = detail.child(
                actions()
                    .child(self.note(command.clone(), cx).min_w_0().flex_1())
                    .child(
                        button(
                            format!("copy-update-{instance}"),
                            "Copy",
                            cx,
                            move |this, _, cx| {
                                if this.visible
                                    && this.page == Page::Providers
                                    && !this.onboarding
                                    && this.updates.as_ref().is_some_and(|u| {
                                        u.entries.iter().any(|e| {
                                            e.provider_instance == id
                                                && !matches!(e.state, Updating | Updated)
                                                && e.manual_command
                                                    .as_ref()
                                                    .or(e.fallback_command.as_ref())
                                                    == Some(&command)
                                        })
                                    })
                                {
                                    crate::clipboard::write(command.clone(), cx);
                                }
                            },
                        )
                        .xsmall()
                        .ghost(),
                    ),
            );
        }
        Some(detail)
    }
}
