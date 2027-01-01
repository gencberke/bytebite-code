use super::*;
use crate::{dispatch::StatusAction, usage};
use bytebite_code_contracts::ProviderUpdateCheckState;

impl Preferences {
    fn update_button(
        &self,
        key: String,
        label: impl Into<gpui::SharedString>,
        action: StatusAction,
        cx: &Context<Self>,
    ) -> Button {
        let disabled = self.status_requests.read(cx).blocked(&action);
        button(key, label, cx, move |this, _, cx| {
            if this.visible && !this.onboarding && this.page == Page::Providers {
                usage::submit(&this.status_requests, action.clone(), cx);
            }
        })
        .small()
        .disabled(disabled)
    }

    /// One action for every provider CLI that can be updated from here.
    pub(super) fn provider_update_all(
        &self,
        updates: &ProviderUpdates,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if cfg!(feature = "acceptance") {
            return None;
        }
        let all = StatusAction::all(&self.epoch, updates)?;
        let busy = updates.check_state == Some(ProviderUpdateCheckState::Checking)
            || self.status_requests.read(cx).updating()
            || updates
                .entries
                .iter()
                .any(|entry| entry.state == ProviderUpdateState::Updating);
        let names = updates
            .entries
            .iter()
            .filter(|entry| {
                entry.state == ProviderUpdateState::Available && entry.manual_command.is_none()
            })
            .filter_map(|entry| {
                self.checks
                    .iter()
                    .find(|check| check.provider_instance == entry.provider_instance)
            })
            .map(|check| provider_name(&check.provider));
        let button = self
            .update_button("update-all".into(), "Update all", all, cx)
            .icon(crate::preferences::dialog::glyph("upgrade"))
            .disabled(busy);
        Some(self.row(
            "Available CLI updates",
            &usage::update_impact(names),
            button,
            cx,
        ))
    }

    pub(super) fn provider_update_error(
        &self,
        updates: &ProviderUpdates,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let p = Palette::current(cx);
        let note = match self.status_requests.read(cx).update_error() {
            Some(reason) => self.note(reason.to_owned(), cx).text_color(p.danger),
            None if updates.check_state == Some(ProviderUpdateCheckState::Unavailable) => {
                self.note("Could not check for updates.", cx)
            }
            None => return None,
        };
        Some(note.px_4().py_2())
    }

    /// The update under its provider's name: what it is, then what can be done.
    pub(super) fn provider_update_line(
        &self,
        check: &ProviderCheck,
        updates: &ProviderUpdates,
        cx: &Context<Self>,
    ) -> Option<Div> {
        use ProviderUpdateState::*;
        let p = Palette::current(cx);
        let instance = &check.provider_instance;
        let entry = updates
            .entries
            .iter()
            .find(|e| &e.provider_instance == instance)?;
        let provider = provider_name(&check.provider);
        let latest = &entry.latest_version;
        let (icon, color, message) = match entry.state {
            Updated => return None,
            Available => (
                "upgrade",
                p.foreground,
                format!("Update available: {latest}"),
            ),
            Updating => ("circle-dashed", p.muted, format!("Updating to {latest}")),
            Failed => (
                "exclamation-mark-circle",
                p.danger,
                format!("Update to {latest} failed"),
            ),
            Outdated => (
                "warning",
                p.warning,
                usage::outdated_update_label(provider, entry.current_version.is_none()),
            ),
        };
        let mut detail = column()
            .gap_2()
            .pl(px(56.))
            .pr_4()
            .pb_2()
            .text_size(px(p.ui_size - 2.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        crate::preferences::dialog::glyph(icon)
                            .size(px(14.))
                            .text_color(color)
                            .flex_shrink_0(),
                    )
                    .child(message),
            );
        if let Some(output) = entry.output.as_deref().filter(|s| !s.is_empty()) {
            detail = detail.child(usage::installer_output(output, p));
        }
        if entry.state != Updating
            && let Some(command) = entry
                .manual_command
                .as_ref()
                .or(entry.fallback_command.as_ref())
        {
            let fallback =
                entry.state == Failed || entry.state == Outdated && entry.manual_command.is_none();
            let (shown, id) = (command.clone(), instance.clone());
            let current = move |this: &Self| {
                this.visible
                    && this.page == Page::Providers
                    && !this.onboarding
                    && this.updates.as_ref().is_some_and(|u| {
                        u.entries.iter().any(|e| {
                            e.provider_instance == id
                                && !matches!(e.state, Updating | Updated)
                                && e.manual_command.as_ref().or(e.fallback_command.as_ref())
                                    == Some(&shown)
                        })
                    })
            };
            detail = detail.child(
                column()
                    .gap_1()
                    .child(self.note(
                        if fallback {
                            "Update it with its installer:"
                        } else {
                            "ByteBite Code cannot update this install. Run:"
                        },
                        cx,
                    ))
                    .child(self.command_to_copy(
                        format!("copy-update-{instance}"),
                        command.clone().into(),
                        format!("Copy the {provider} update command"),
                        current,
                        cx,
                    )),
            );
        }
        if matches!(entry.state, Available | Failed | Outdated)
            && entry.manual_command.is_none()
            && !cfg!(feature = "acceptance")
            && let Some(action) =
                StatusAction::update(&self.epoch, updates, instance, &check.provider)
        {
            let label = if entry.state == Available {
                format!("Update to {latest}")
            } else {
                "Try again".to_owned()
            };
            detail = detail.child(actions().child(self.update_button(
                format!("update-{instance}"),
                label,
                action,
                cx,
            )));
        }
        Some(detail)
    }
}
