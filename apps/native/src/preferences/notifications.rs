use super::*;
use crate::notifications::{KEY, Notifications, Options, Permission, UNCONFIRMED};
use bytebite_code_contracts::CommandReceipt;

#[derive(Default)]
pub(super) struct State {
    read: u64,
    enabling: bool,
    permission: Option<Permission>,
    seen: Option<Choices>,
}

/// What the page reads from the notification host. A reconnect settles or drops
/// edits there without an event for this page.
#[derive(PartialEq)]
struct Choices {
    options: Options,
    unconfirmed: bool,
    refusal: Option<String>,
}

impl Preferences {
    pub fn refresh_notifications(&mut self, cx: &mut Context<Self>) {
        if self.showing_notifications() && !self.notification_state.enabling {
            self.read_permission(false, cx);
        }
    }

    /// Whether the host has other choices than at the last call.
    pub(super) fn choices_moved(&mut self, cx: &App) -> bool {
        let seen = self.showing_notifications().then(|| Choices {
            options: self.notification_options(cx),
            unconfirmed: cx
                .try_global::<Notifications>()
                .is_some_and(Notifications::unconfirmed),
            refusal: self.notification_refusal(cx),
        });
        let moved = seen.is_some() && seen != self.notification_state.seen;
        self.notification_state.seen = seen;
        moved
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
        let epoch = host.as_ref().and_then(Notifications::epoch);
        cx.spawn(async move |this, cx| {
            let permission = match &host {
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
                if enable
                    && permission == Permission::Authorized
                    && this.visible
                    && this.page == Page::Notifications
                    && !this.onboarding
                    && epoch == host.as_ref().and_then(Notifications::epoch)
                {
                    this.save_notification(|options| options.enabled = true, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn notification_options(&self, cx: &App) -> Options {
        cx.try_global::<Notifications>()
            .and_then(Notifications::pending_options)
            .unwrap_or_else(|| Options::read(&self.settings))
    }

    fn save_notification(&mut self, edit: impl FnOnce(&mut Options), cx: &mut Context<Self>) {
        let mut options = self.notification_options(cx);
        edit(&mut options);
        let token = id();
        if self.send_to(
            Command::SaveSetting {
                command_id: token.clone(),
                setting: Setting {
                    key: KEY.into(),
                    value: json!(options),
                },
            },
            None,
            cx,
        ) && let Some(host) = cx.try_global::<Notifications>()
        {
            host.submitted(token, options);
        }
    }

    pub fn showing_notifications(&self) -> bool {
        self.visible && !self.onboarding && self.page == Page::Notifications
    }

    pub(super) fn leave_notifications(&self, cx: &App) {
        if self.showing_notifications()
            && let Some(host) = cx.try_global::<Notifications>()
        {
            host.dismiss_save_feedback();
        }
    }

    pub(super) fn notification_refusal(&self, cx: &App) -> Option<String> {
        let host = cx.try_global::<Notifications>()?;
        // Unconfirmed choices are explained at the switch itself.
        if self.showing_notifications() && !host.unconfirmed() {
            return host.save_feedback().map(str::to_owned);
        }
        None
    }

    pub(super) fn notification_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        waiting: Option<u32>,
        cx: &mut Context<Self>,
    ) -> bool {
        let accepted = result
            .as_ref()
            .ok()
            .filter(|r| r.command_id == token)
            .map(|r| r.accepted);
        let handled = cx
            .try_global::<Notifications>()
            .is_some_and(|host| host.receipt(token, accepted, waiting));
        if handled && self.showing_notifications() {
            cx.notify();
        }
        handled
    }

    pub(super) fn notifications(&self, cx: &Context<Self>) -> Div {
        let options = self.notification_options(cx);
        let state = &self.notification_state;
        let unavailable = state.permission == Some(Permission::Unavailable);
        let denied = state.permission == Some(Permission::Denied);
        let description = if cx
            .try_global::<Notifications>()
            .is_some_and(Notifications::unconfirmed)
        {
            UNCONFIRMED
        } else if state.enabling {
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
            self.switch(title, title, checked).disabled(disabled)
        };
        let categories_off = !options.enabled || denied || unavailable;
        let card = if unavailable && !options.enabled {
            self.card(cx)
                .child(self.row("Notifications", description, div(), cx))
        } else {
            let pending = state.enabling.then(|| {
                super::dialog::glyph("clock")
                    .with_size(px(14.))
                    .text_color(Palette::current(cx).muted)
            });
            self.card(cx)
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
                        cx,
                    ),
                )
                .child(
                    self.row(
                        "Work completes",
                        "A turn finishes or fails.",
                        switch("Work completes", options.work_completes, categories_off).on_change(
                            cx.listener(|this, value: &bool, _, cx| {
                                this.save_notification(
                                    |options| options.work_completes = *value,
                                    cx,
                                )
                            }),
                        ),
                        cx,
                    )
                    .when(categories_off, |row| row.opacity(0.5)),
                )
                .child(
                    self.row(
                        "Input is needed",
                        "An agent asks for approval or an answer.",
                        switch("Input is needed", options.input_needed, categories_off).on_change(
                            cx.listener(|this, value: &bool, _, cx| {
                                this.save_notification(|options| options.input_needed = *value, cx)
                            }),
                        ),
                        cx,
                    )
                    .when(categories_off, |row| row.opacity(0.5)),
                )
        };
        self.described_section(
            "Desktop notifications",
            "Shown only while ByteBite Code is in the background.",
            card,
            cx,
        )
    }
}
