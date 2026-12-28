use super::*;
use crate::notifications::{KEY, Notifications, Options, Permission};
use bytebite_code_contracts::CommandReceipt;

#[derive(Default)]
pub(super) struct State {
    read: u64,
    enabling: bool,
    permission: Option<Permission>,
    // Successive switches in the ordered dispatch lane must compose with
    // the latest pending edit, even before the engine publishes its event.
    pending: Option<(String, Options)>,
}

impl Preferences {
    pub fn refresh_notifications(&mut self, cx: &mut Context<Self>) {
        if self.visible
            && !self.onboarding
            && self.page == Page::Notifications
            && !self.notification_state.enabling
        {
            self.read_permission(false, cx);
        }
    }

    fn read_permission(&mut self, enable: bool, cx: &mut Context<Self>) {
        let state = &mut self.notification_state;
        if state.enabling {
            return;
        }
        state.enabling = enable;
        state.read += 1;
        let read = state.read;
        let host = cx.try_global::<Notifications>().cloned();
        cx.spawn(async move |this, cx| {
            let permission = match host {
                Some(host) => host.permission(enable).await,
                None => Permission::Unavailable,
            };
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.notification_state;
                if state.read != read {
                    return;
                }
                state.enabling = false;
                state.permission = Some(permission);
                if enable && permission == Permission::Authorized {
                    this.save_notification(|options| options.enabled = true, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn notification_options(&self) -> Options {
        self.notification_state
            .pending
            .as_ref()
            .map(|(_, value)| *value)
            .unwrap_or_else(|| Options::read(&self.settings))
    }

    fn save_notification(&mut self, edit: impl FnOnce(&mut Options), cx: &mut Context<Self>) {
        let mut options = self.notification_options();
        edit(&mut options);
        let token = id();
        self.send(
            Command::SaveSetting {
                command_id: token.clone(),
                setting: Setting {
                    key: KEY.into(),
                    value: json!(options),
                },
            },
            cx,
        );
        if self.notice.is_none() {
            self.notification_state.pending = Some((token, options));
            if let Some(host) = cx.try_global::<Notifications>() {
                host.pending_disable(!options.enabled);
            }
        }
    }

    pub fn notification_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        cx: &mut Context<Self>,
    ) {
        if !self
            .notification_state
            .pending
            .as_ref()
            .is_some_and(|(id, _)| id == token)
        {
            return;
        }
        self.notification_state.pending = None;
        if let Some(host) = cx.try_global::<Notifications>() {
            host.pending_disable(false);
        }
        if !result.as_ref().is_ok_and(|r| r.accepted) {
            self.notice = Some(
                "Notifications could not be saved. Your last saved choice is still in use.".into(),
            );
        }
        cx.notify();
    }

    pub(super) fn notifications(&self, cx: &Context<Self>) -> Div {
        let options = self.notification_options();
        let state = &self.notification_state;
        let unavailable = state.permission == Some(Permission::Unavailable);
        let denied = state.permission == Some(Permission::Denied);
        let description = if state.enabling {
            "Checking notification permission…"
        } else if unavailable {
            if cfg!(target_os = "linux") {
                "The desktop notification service is unavailable."
            } else {
                "Unavailable in this build. The installed app shows notifications."
            }
        } else if denied {
            if cfg!(target_os = "macos") {
                "Allow notifications in System Settings › Notifications › ByteBite Code Native."
            } else if cfg!(windows) {
                "Allow notifications in Settings › System › Notifications › ByteBite Code Native."
            } else {
                "Allow notifications for ByteBite Code Native in your desktop notification settings."
            }
        } else {
            ""
        };
        let switch = |title: &'static str, checked: bool, disabled: bool| {
            self.switch(title, title, checked)
                .small()
                .disabled(disabled)
        };
        let categories_off = !options.enabled || denied || unavailable;
        let card = if unavailable && !options.enabled {
            self.card()
                .child(self.row("Notifications", description, div()))
        } else {
            let pending = state.enabling.then(|| {
                gpui_component::Icon::new(IconName::Clock)
                    .with_size(px(14.))
                    .text_color(self.palette.muted)
            });
            self.card()
                .child(
                    self.row(
                        "Notifications",
                        description,
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(pending, |row, icon| row.child(icon))
                            .child(
                                switch("Notifications", options.enabled, state.enabling).on_change(
                                    cx.listener(|this, enabled: &bool, _, cx| {
                                        if *enabled {
                                            this.read_permission(true, cx);
                                        } else {
                                            this.save_notification(
                                                |options| options.enabled = false,
                                                cx,
                                            );
                                        }
                                    }),
                                ),
                            ),
                    ),
                )
                .child(self.row(
                    "Work completes",
                    "A turn finishes or fails.",
                    switch("Work completes", options.work_completes, categories_off).on_change(
                        cx.listener(|this, value: &bool, _, cx| {
                            this.save_notification(|options| options.work_completes = *value, cx)
                        }),
                    ),
                ))
                .child(self.row(
                    "Input is needed",
                    "An agent asks for approval or an answer.",
                    switch("Input is needed", options.input_needed, categories_off).on_change(
                        cx.listener(|this, value: &bool, _, cx| {
                            this.save_notification(|options| options.input_needed = *value, cx)
                        }),
                    ),
                ))
        };
        self.section(
            "Desktop notifications",
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(self.note("Shown only while ByteBite Code is in the background."))
                .child(card),
        )
    }
}
