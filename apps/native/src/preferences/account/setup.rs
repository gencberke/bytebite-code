//! Local setup progress. Only an explicit Continue may change incoming access.
mod server_qr;
use super::*;
use bytebite_code_native_client::remote_access::{origin, same_computer};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Stage {
    SignIn,
    Name,
    Add,
}

pub(in crate::preferences) fn computer_name(status: &Status) -> &str {
    let client = &status.client;
    let host = &status.host;
    client
        .snapshot
        .as_ref()
        .map_or(&host.devices, |snapshot| &snapshot.devices)
        .iter()
        .find(|device| {
            Some(&device.endpoint_id) == client.client_id.as_ref()
                || Some(&device.endpoint_id) == host.host_id.as_ref()
        })
        .map(|device| device.label.as_str())
        .or(client.label.as_deref())
        .or(host.label.as_deref())
        .or(client.suggested_label.as_deref())
        .unwrap_or("This computer")
}

fn google_available(reply: &Reply, requested: &str, current: Option<&str>) -> bool {
    matches!(reply, Reply::GoogleStatus { enabled: true }) && current == Some(requested)
}

pub(super) fn allowed(status: &Status) -> bool {
    status.host.host_id.is_some() && !matches!(status.host.mode, Mode::Off)
}

pub(in crate::preferences) fn name_change<'a>(
    input: &'a str,
    current: &str,
) -> Result<Option<&'a str>, &'static str> {
    let name = input.trim();
    if name.is_empty() || name.encode_utf16().count() > 64 || name.chars().any(char::is_control) {
        return Err("Enter a computer name of up to 64 characters.");
    }
    Ok((name != current).then_some(name))
}

impl Account {
    pub(super) fn server_origin(&self, cx: &App) -> Option<String> {
        origin(&self.server.read(cx).value()).ok()
    }

    pub(super) fn check_google(&mut self, cx: &mut Context<Preferences>) {
        if self.google.is_some() || self.busy() || self.recovery.is_some() {
            return;
        }
        self.google_probe = None;
        self.google_available = None;
        cx.notify();
        let Some(origin) = self.server_origin(cx) else {
            return;
        };
        let remote = self.remote.clone();
        let request = Client::GoogleStatus {
            origin: origin.clone(),
        };
        // Dropping the task on edits or dismissal also discards a late same-origin result.
        self.google_probe = Some(cx.spawn(async move |this, cx| {
            let result = Request::Outgoing(request).submit(remote).await;
            let Ok(Ok(reply)) = result else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.account_visible()
                    && !this.account.signed_in()
                    && !this.account.busy()
                    && google_available(&reply, &origin, this.account.server_origin(cx).as_deref())
                {
                    this.account.google_available = Some(origin);
                    cx.notify();
                }
            });
        }));
    }
}

impl Preferences {
    fn setup_step(
        &self,
        current: Stage,
        step: Stage,
        summary: Option<String>,
        content: Option<Div>,
        cx: &App,
    ) -> Div {
        let p = Palette::current(cx);
        let (number, title) = match step {
            Stage::SignIn => ("1", "Sign in"),
            Stage::Name => ("2", "Name this computer"),
            Stage::Add => ("3", "Add your phone or another computer"),
        };
        let marker = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(px(24.))
            .rounded_full()
            .bg(if current == step {
                p.accent
            } else {
                p.background
            })
            .text_color(if current == step {
                p.accent_text
            } else {
                p.muted
            })
            .text_size(px(p.ui_size - 2.))
            .child(if current > step { "✓" } else { number });
        let label = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_grow(1.)
                    .line_height(px(20.))
                    .when(current < step, |el| el.text_color(p.muted))
                    .when(current >= step, |el| el.font_weight(FontWeight::MEDIUM))
                    .child(title),
            )
            .when_some(summary, |el, text| {
                el.child(self.note(text, cx).min_w_0().truncate())
            });
        div().flex().px_4().py_3().gap_3().child(marker).child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .pt(px(2.))
                .gap_3()
                .child(label)
                .children(content),
        )
    }

    /// First run shows only what the stage asks for. The step's heading names it.
    pub(super) fn step_card(
        &self,
        status: &Status,
        stage: Option<Stage>,
        cx: &Context<Self>,
    ) -> Div {
        let card = self.card(cx).p_4();
        match stage {
            Some(Stage::Name) => card.child(self.name_computer(cx)),
            Some(Stage::Add) if allowed(status) => card.child(self.add_device(status, cx)),
            _ => {
                let p = Palette::current(cx);
                let username = status
                    .client
                    .username
                    .as_ref()
                    .or(status.host.username.as_ref());
                card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            crate::preferences::dialog::glyph("laptop")
                                .size(px(16.))
                                .text_color(p.muted)
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(computer_name(status).to_owned()),
                        )
                        .child(
                            crate::preferences::dialog::glyph("check-circle")
                                .size(px(14.))
                                .text_color(p.success)
                                .flex_shrink_0(),
                        )
                        .child(self.note(
                            username.map_or_else(
                                || "Signed in".to_owned(),
                                |name| format!("Signed in as {name}"),
                            ),
                            cx,
                        )),
                )
            }
        }
    }

    pub(super) fn setup(&self, status: &Status, stage: Stage, cx: &Context<Self>) -> Div {
        let username = if stage != Stage::SignIn {
            status
                .client
                .username
                .clone()
                .or_else(|| status.host.username.clone())
        } else {
            None
        };
        let summary = (stage == Stage::Add).then(|| {
            format!(
                "{} · {}",
                computer_name(status),
                if allowed(status) {
                    "Connections allowed"
                } else {
                    "Connections off"
                }
            )
        });
        self.described_section(
            "Set up remote access",
            "Open this computer’s sessions from your phone or another computer. Local work never needs an account.",
            self.card(cx)
                .child(self.setup_step(stage, Stage::SignIn, username, (stage == Stage::SignIn).then(|| self.enrollment(cx)), cx))
                .child(self.setup_step(stage, Stage::Name, summary, (stage == Stage::Name).then(|| self.name_computer(cx)), cx))
                .child(self.setup_step(stage, Stage::Add, None, (stage == Stage::Add).then(|| self.add_device(status, cx)), cx))
        , cx)
    }

    fn continue_setup(&mut self, cx: &mut Context<Self>) {
        let a = &self.account;
        if a.stage != Some(Stage::Name) || a.busy() {
            return;
        }
        let (Some(status), Some((endpoint, input))) = (&a.status, &a.setup_name) else {
            return;
        };
        let Some(server) = status.client.origin.as_ref() else {
            return;
        };
        if !same_computer(&status.client, endpoint, server) {
            return;
        }
        let text = input.read(cx).value();
        let rename = match name_change(&text, computer_name(status)) {
            Ok(label) => label.map(str::to_owned),
            Err(message) => {
                self.account.error = Some(message.into());
                cx.notify();
                return;
            }
        };
        let access = (a.setup_allow != allowed(status)).then(|| status.access(a.setup_allow));
        self.run_remote(
            Request::Setup {
                endpoint: endpoint.clone(),
                origin: server.clone(),
                rename,
                access,
            },
            cx,
        );
    }

    fn finish_setup(&mut self, cx: &mut Context<Self>) {
        if self.account.busy() {
            return;
        }
        self.account.stage = None;
        self.account.setup_name = None;
        cx.notify();
    }

    fn name_computer(&self, cx: &Context<Self>) -> Div {
        let a = &self.account;
        let busy = a.busy();
        let toggle = self
            .switch(
                "setup-allow",
                "Allow connections to this computer",
                a.setup_allow,
            )
            .disabled(busy)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.account.setup_allow = *on;
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when_some(a.setup_name.as_ref(), |el, (_, name)| {
                el.child(Input::new(name).disabled(busy))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child("Allow connections to this computer")
                            .child(self.note(
                                "You approve each device once. ByteBite Code must stay open.",
                                cx,
                            )),
                    )
                    .child(toggle),
            )
            .child(
                actions()
                    .child(
                        button("setup-continue", "Continue", cx, |this, _, cx| {
                            this.continue_setup(cx)
                        })
                        .primary()
                        .disabled(busy || a.setup_name.is_none()),
                    )
                    .child(
                        button("setup-later", "Finish later", cx, |this, _, cx| {
                            this.finish_setup(cx)
                        })
                        .ghost()
                        .disabled(busy),
                    ),
            )
    }

    pub(in crate::preferences) fn server_instructions(
        &self,
        status: &Status,
        cx: &Context<Self>,
    ) -> Div {
        let server = status
            .client
            .origin
            .as_deref()
            .or(status.host.origin.as_deref())
            .and_then(|value| origin(value).ok());
        if let Some(server) = server {
            let copy = server.clone();
            let address = actions()
                .child(self.note(server.clone(), cx).truncate())
                .child(
                    button("copy-server", "Copy address", cx, move |_, _, cx| {
                        crate::clipboard::write(copy.clone(), cx);
                    })
                    .ghost(),
                );
            let desktop = self.note("On another computer, open Settings → Remote access in ByteBite Code and sign in with the same account.", cx);
            div().child(server_qr::Instructions {
                server,
                desktop,
                address,
            })
        } else {
            self.error(
                "The server address is unavailable. Check your connection before adding a device.",
                cx,
            )
        }
    }

    fn add_device(&self, status: &Status, cx: &Context<Self>) -> Div {
        let busy = self.account.busy();
        let devices = !status.devices().is_empty();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.server_instructions(status, cx))
            .when(allowed(status), |el| {
                el.child(
                    actions().child(
                        button(
                            "setup-disable",
                            "Turn off connections",
                            cx,
                            |this, _, cx| this.run_remote(Request::Incoming(Host::Disable), cx),
                        )
                        .disabled(self.account.busy == Some(Busy::Disabling)),
                    ),
                )
            })
            .when(!allowed(status), |el| {
                let action = status.access(true);
                el.child(
                    actions()
                        .child(self.note(
                            "Your devices can’t open this computer until you allow connections.",
                            cx,
                        ))
                        .child(
                            button(
                                "setup-enable",
                                "Allow connections",
                                cx,
                                move |this, _, cx| {
                                    this.run_remote(Request::Incoming(action.clone()), cx)
                                },
                            )
                            .disabled(busy),
                        ),
                )
            })
            .child(
                actions().child(
                    button(
                        "finish-setup",
                        if devices { "Done" } else { "Do this later" },
                        cx,
                        |this, _, cx| this.finish_setup(cx),
                    )
                    .when(devices, |button| button.primary())
                    .disabled(busy),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn google_requires_a_positive_response_for_the_current_server() {
        let enabled = Reply::GoogleStatus { enabled: true };
        let server = "https://one.example";
        assert!(google_available(&enabled, server, Some(server)));
        assert!(!google_available(
            &enabled,
            server,
            Some("https://two.example")
        ));
        assert!(!google_available(&enabled, server, None));
        assert!(!google_available(
            &Reply::GoogleStatus { enabled: false },
            server,
            Some(server)
        ));
        assert!(!google_available(&Reply::Ok, server, Some(server)));
    }

    #[::core::prelude::v1::test]
    fn setup_does_not_apply_access_after_an_account_or_server_change() {
        let client = RemoteClientStatus {
            client_id: Some("current".into()),
            origin: Some("https://one.example".into()),
            ..Default::default()
        };
        assert!(same_computer(&client, "current", "https://one.example"));
        assert!(!same_computer(&client, "old", "https://one.example"));
        assert!(!same_computer(&client, "current", "https://two.example"));
        assert!(!same_computer(
            &RemoteClientStatus::default(),
            "current",
            "https://one.example"
        ));
    }

    #[::core::prelude::v1::test]
    fn setup_keeps_unchanged_names_and_rejects_invalid_names_before_allowing_access() {
        assert_eq!(name_change(" Desk ", "Desk"), Ok(None));
        assert_eq!(name_change(" New desk ", "Desk"), Ok(Some("New desk")));
        assert!(name_change("   ", "Desk").is_err());
        assert!(name_change(&"x".repeat(65), "Desk").is_err());
        assert!(name_change("One\nTwo", "Desk").is_err());
    }
}
