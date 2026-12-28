use super::{
    controls::{actions, button, column},
    *,
};
use bytebite_code_contracts::{
    ProviderCheckFailure as Failure, ProviderCompatibility, ProviderDriver, ProviderProfileConfig,
    ProviderUpdateState,
};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};

pub(super) enum ProfileForm {
    Choose,
    Configure {
        saving: Option<String>,
        original: Option<ProviderProfile>,
        driver: ProviderDriver,
        name: Entity<InputState>,
        home: Entity<InputState>,
        executable: Entity<InputState>,
    },
    Remove {
        saving: Option<String>,
        name: String,
        profile: Option<ProviderProfile>,
        instance: String,
    },
}

impl ProfileForm {
    fn can_remove(
        &self,
        target: &str,
        expected: Option<&ProviderProfile>,
        shown: usize,
        current: usize,
    ) -> bool {
        shown == current
            && matches!(self,Self::Remove {saving:None, instance,profile,..} if instance==target && profile.as_ref()==expected)
    }
}

fn removal_detail(account: bool, sessions: usize) -> String {
    let mut detail = if account {
        "Its files and sign-in stay on this computer. Archived sessions stay readable but cannot continue, even if you add the account again."
    } else {
        "Its command-line tool and sign-in stay on this computer. Sessions can continue once you add the provider back."
    }.to_owned();
    if sessions > 0 {
        let usage = if sessions == 1 {
            "1 session uses".to_owned()
        } else {
            format!("{sessions} sessions use")
        };
        detail = if account {
            format!(
                "{usage} this account, not counting archived ones. Existing and archived sessions stay readable but cannot continue, even if you add the account again. Its files and sign-in stay on this computer."
            )
        } else {
            format!("{usage} this provider. {detail}")
        };
    }
    detail
}

fn provider_name(name: &str) -> &str {
    if name == "Claude" {
        "Claude Code"
    } else {
        name
    }
}

fn ready(check: &ProviderCheck) -> bool {
    !check.checking
        && check.error.is_none()
        && check
            .availability
            .as_ref()
            .is_some_and(|a| a.compatibility.refusal().is_none())
}

fn status(check: &ProviderCheck) -> &'static str {
    if check.install.as_ref().is_some_and(|i| i.running) {
        return "Installing…";
    }
    if check.sign_in.as_ref().is_some_and(|i| i.running) {
        return "Finish in your browser";
    }
    if check.checking {
        return "Checking…";
    }
    if check
        .availability
        .as_ref()
        .is_some_and(|a| a.compatibility.refusal().is_some())
    {
        return "Needs an update";
    }
    if check.error.is_some() {
        return match check.failure {
            Some(Failure::Missing) => "Not installed",
            Some(Failure::SignedOut | Failure::AuthenticationRejected) => "Not signed in",
            _ => "Check failed",
        };
    }
    match check.availability.as_ref().map(|a| &a.compatibility) {
        Some(ProviderCompatibility::Unsupported { .. }) => "Unsupported version",
        Some(_) if check.provider == "OpenCode" => "Models listed",
        Some(_) => "Ready",
        None => "Checking…",
    }
}

fn idle(check: &ProviderCheck) -> bool {
    !check.checking
        && !check.install.as_ref().is_some_and(|i| i.running)
        && !check.sign_in.as_ref().is_some_and(|s| s.running)
}

impl Preferences {
    pub(super) fn agent_ready(&self) -> bool {
        self.checks.iter().any(ready)
    }

    fn edit_profile(
        &mut self,
        original: Option<ProviderProfile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut input =
            |value: &str| cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()));
        self.profile_form = Some(ProfileForm::Configure {
            saving: None,
            name: input(original.as_ref().map_or("", |p| &p.display_name)),
            home: input(original.as_ref().map_or("", |p| &p.config_home)),
            executable: input(
                original
                    .as_ref()
                    .and_then(|p| p.executable_path.as_deref())
                    .unwrap_or_default(),
            ),
            driver: original
                .as_ref()
                .map_or(ProviderDriver::Codex, |p| p.driver),
            original,
        });
        cx.notify();
    }

    fn save_profile(&mut self, cx: &mut Context<Self>) {
        let Some(ProfileForm::Configure {
            saving: None,
            original,
            driver,
            name,
            home,
            executable,
        }) = &self.profile_form
        else {
            return;
        };
        if !self.visible
            || cfg!(feature = "acceptance")
            || (!self.onboarding && self.page != Page::Providers)
        {
            return;
        }
        if original
            .as_ref()
            .is_some_and(|p| !self.profiles.contains(p))
        {
            self.notice = Some(
                "This account changed or was removed. Copy your changes before reopening it."
                    .into(),
            );
            cx.notify();
            return;
        }
        let executable = executable.read(cx).value().trim().to_owned();
        let config = ProviderProfileConfig {
            driver: *driver,
            display_name: name.read(cx).value().trim().to_owned(),
            config_home: home.read(cx).value().trim().to_owned(),
            executable_path: (!executable.is_empty()).then_some(executable),
        };
        if config.display_name.is_empty() {
            self.notice = Some("Enter a provider profile name.".into());
            cx.notify();
            return;
        }
        let command = match original {
            Some(p) => Command::EditProviderProfile {
                command_id: id(),
                profile_id: p.id.clone(),
                expected_revision: p.revision.clone(),
                config,
            },
            None => Command::AddProviderProfile {
                command_id: id(),
                config,
            },
        };
        let token = command.id().to_owned();
        self.send(command, cx);
        if self.notice.is_none()
            && let Some(ProfileForm::Configure { saving, .. }) = &mut self.profile_form
        {
            *saving = Some(token);
        }
    }

    pub(super) fn profile_receipt(
        &mut self,
        token: &str,
        result: &Result<bytebite_code_contracts::CommandReceipt, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ProfileForm::Configure { saving, .. } | ProfileForm::Remove { saving, .. }) =
            &mut self.profile_form
        else {
            return false;
        };
        if saving.as_deref() != Some(token) {
            return false;
        }
        *saving = None;
        match result {
            Ok(r) if r.command_id == token && r.accepted => {
                self.profile_form = None;
                self.notice = None;
            }
            Ok(r) if r.command_id == token => {
                self.notice = Some(
                    r.error
                        .clone()
                        .unwrap_or_else(|| "This change was declined.".into()),
                )
            }
            _ => {
                self.notice = Some(
                    "Could not confirm the change. Check your accounts before trying again.".into(),
                )
            }
        }
        cx.notify();
        true
    }

    fn profile_page(&self, form: &ProfileForm, cx: &Context<Self>) -> Div {
        let cancel = button("cancel-profile", "Cancel", cx, |this, _, cx| {
            this.profile_form = None;
            this.notice = None;
            cx.notify();
        })
        .ghost();
        match form {
            ProfileForm::Choose => {
                let mut choices = self.card();
                for entry in &self.removed {
                    let instance = entry.provider_instance.clone();
                    choices = choices.child(self.row(
                        provider_name(&entry.provider).to_owned(),
                        "",
                        button(
                            format!("restore-{instance}"),
                            "Add",
                            cx,
                            move |this, _, cx| {
                                this.send(
                                    Command::RestoreProvider {
                                        command_id: id(),
                                        provider_instance: instance.clone(),
                                    },
                                    cx,
                                );
                            },
                        ),
                    ));
                }
                if !cfg!(feature = "acceptance") {
                    for (driver, name) in [
                        (ProviderDriver::Codex, "Codex"),
                        (ProviderDriver::Claude, "Claude Code"),
                    ] {
                        choices = choices.child(self.row(
                            name,
                            "",
                            button(
                                format!("new-account-{name}"),
                                "Add account",
                                cx,
                                move |this, w, cx| this.add_account(driver, w, cx),
                            ),
                        ));
                    }
                }
                column()
                    .child(self.section("Add provider", choices))
                    .child(actions().child(cancel))
            }

            ProfileForm::Configure {
                saving,
                original,
                driver,
                name,
                home,
                executable,
            } => {
                let busy = saving.is_some();
                let mut card = self.card();
                if original.is_none() && !busy {
                    card = card.child(self.choices(
                        "Provider",
                        "",
                        *driver,
                        &[
                            (ProviderDriver::Codex, "Codex"),
                            (ProviderDriver::Claude, "Claude Code"),
                        ],
                        cx,
                        |this, next, cx| {
                            if let Some(ProfileForm::Configure {
                                driver,
                                saving: None,
                                ..
                            }) = &mut this.profile_form
                            {
                                *driver = next;
                            }
                            cx.notify();
                        },
                    ));
                }
                card = card.child(self.row(
                    "Account name",
                    "",
                    div().w(px(240.)).child(Input::new(name).disabled(busy)),
                ));
                if original.is_none() {
                    card = card.child(self.row(
                        "Configuration folder",
                        "Leave empty for a private folder managed by ByteBite Code.",
                        div().w(px(240.)).child(Input::new(home).disabled(busy)),
                    ));
                }
                card = card.child(
                    self.row(
                        "Executable path",
                        "Leave empty to find the installed command.",
                        div()
                            .w(px(240.))
                            .child(Input::new(executable).disabled(busy)),
                    ),
                );
                let label = if original.is_some() {
                    "Edit account"
                } else {
                    "Add account"
                };
                column().child(self.section(label, card)).child(
                    actions().child(cancel).child(
                        button(
                            "save-profile",
                            if busy { "Saving…" } else { "Save" },
                            cx,
                            |this, _, cx| this.save_profile(cx),
                        )
                        .disabled(busy)
                        .primary(),
                    ),
                )
            }
            ProfileForm::Remove {
                saving,
                name,
                profile,
                instance,
            } => {
                let count = self.provider_sessions.get(instance).copied().unwrap_or(0);
                let detail = removal_detail(profile.is_some(), count);
                let enabled = saving.is_none()
                    && self
                        .checks
                        .iter()
                        .any(|c| c.provider_instance == *instance && idle(c));
                let instance = instance.clone();
                let profile = profile.clone();
                self.card()
                    .p_4()
                    .gap_3()
                    .child(format!("Remove {name}?"))
                    .child(self.note(detail))
                    .child(
                        actions().child(cancel).child(
                            button("confirm-remove", "Remove", cx, move |this, _, cx| {
                                let Some(form) = this.profile_form.as_ref() else {
                                    return;
                                };
                                if !this.visible
                                    || !form.can_remove(
                                        &instance,
                                        profile.as_ref(),
                                        count,
                                        this.provider_sessions.get(&instance).copied().unwrap_or(0),
                                    )
                                    || !this
                                        .checks
                                        .iter()
                                        .any(|c| c.provider_instance == instance && idle(c))
                                {
                                    return;
                                }
                                let command = match &profile {
                                    Some(p) => Command::RemoveProviderProfile {
                                        command_id: id(),
                                        profile_id: p.id.clone(),
                                        expected_revision: p.revision.clone(),
                                    },
                                    None => Command::RemoveProvider {
                                        command_id: id(),
                                        provider_instance: instance.clone(),
                                    },
                                };
                                let token = command.id().to_owned();
                                this.send(command, cx);
                                if this.notice.is_none()
                                    && let Some(ProfileForm::Remove { saving, .. }) =
                                        &mut this.profile_form
                                {
                                    *saving = Some(token);
                                }
                            })
                            .disabled(!enabled)
                            .danger(),
                        ),
                    )
            }
        }
    }

    fn add_account(
        &mut self,
        selected: ProviderDriver,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cfg!(feature = "acceptance") {
            return;
        }
        self.edit_profile(None, window, cx);
        if let Some(ProfileForm::Configure { driver, .. }) = &mut self.profile_form {
            *driver = selected;
        }
    }

    fn agent_menu(
        &self,
        check: &ProviderCheck,
        name: String,
        profile: Option<ProviderProfile>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        let selected = check.provider_instance.clone();
        let provider = check.provider.clone();
        let add = match provider.as_str() {
            "Codex" => Some(ProviderDriver::Codex),
            "Claude" => Some(ProviderDriver::Claude),
            _ => None,
        };
        Button::new(format!("provider-actions-{selected}"))
            .ghost()
            .small()
            .size(px(28.))
            .px_0()
            .accessibility_label(format!("Actions for {name}"))
            .tooltip("Actions")
            .child(div().font_weight(FontWeight::BOLD).child("···"))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                if let Some(original) = profile.clone().filter(|_| !cfg!(feature = "acceptance")) {
                    let weak = weak.clone();
                    menu = menu.item(PopupMenuItem::new("Edit…").on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            if this.profiles.contains(&original) {
                                this.edit_profile(Some(original.clone()), window, cx);
                            }
                        });
                    }));
                }
                if let Some(driver) = add.filter(|_| !cfg!(feature = "acceptance")) {
                    let weak = weak.clone();
                    menu = menu.item(PopupMenuItem::new("Add another account…").on_click(
                        move |_, window, cx| {
                            let _ =
                                weak.update(cx, |this, cx| this.add_account(driver, window, cx));
                        },
                    ));
                    menu = menu.separator();
                }
                let weak = weak.clone();
                let selected = selected.clone();
                let profile = profile.clone();
                let label = name.clone();
                menu.item(
                    PopupMenuItem::new("Remove…")
                        .danger()
                        .on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                if !this.visible
                                    || this.page != Page::Providers
                                    || !this
                                        .checks
                                        .iter()
                                        .any(|c| c.provider_instance == selected && idle(c))
                                {
                                    return;
                                }
                                this.profile_form = Some(ProfileForm::Remove {
                                    saving: None,
                                    name: label.clone(),
                                    profile: profile.clone(),
                                    instance: selected.clone(),
                                });
                                cx.notify();
                            });
                        }),
                )
            })
            .into_any_element()
    }

    fn agent_row(&self, check: &ProviderCheck, cx: &Context<Self>) -> Div {
        let instance = &check.provider_instance;
        let profile = self
            .profiles
            .iter()
            .find(|p| &p.provider_instance == instance);
        let name = profile
            .map(|p| p.display_name.clone())
            .unwrap_or_else(|| provider_name(&check.provider).to_owned());
        let state = status(check);
        let mut controls = actions().child(
            self.note(state)
                .when(ready(check), |text| text.text_color(self.palette.success)),
        );
        let setup = if check.install.as_ref().is_some_and(|i| i.running) {
            Some((
                "Cancel",
                Command::CancelProviderInstall {
                    command_id: id(),
                    provider_instance: instance.clone(),
                },
            ))
        } else if check.sign_in.as_ref().is_some_and(|s| s.running) {
            Some((
                "Cancel",
                Command::CancelProviderSignIn {
                    command_id: id(),
                    provider_instance: instance.clone(),
                },
            ))
        } else if !check.checking
            && matches!(check.failure, Some(Failure::Missing))
            && profile.is_none_or(|p| p.executable_path.is_none())
            && !cfg!(feature = "acceptance")
        {
            Some((
                "Install",
                Command::InstallProvider {
                    command_id: id(),
                    provider_instance: instance.clone(),
                },
            ))
        } else if !check.checking
            && matches!(
                check.failure,
                Some(Failure::SignedOut | Failure::AuthenticationRejected)
            )
            && matches!(check.provider.as_str(), "Codex" | "Claude")
            && !cfg!(feature = "acceptance")
        {
            Some((
                "Sign in",
                Command::SignInProvider {
                    command_id: id(),
                    provider_instance: instance.clone(),
                    email: None,
                },
            ))
        } else {
            None
        };
        if let Some((label, command)) = setup {
            controls = controls.child(
                button(
                    format!("setup-{instance}"),
                    label,
                    cx,
                    move |this, _, cx| {
                        this.send(command.clone(), cx);
                    },
                )
                .xsmall(),
            );
        }
        if idle(check) && !self.onboarding {
            controls = controls.child(self.agent_menu(check, name.clone(), profile.cloned(), cx));
        } else if idle(check) {
            let selected = instance.clone();
            let label = name.clone();
            let profile = profile.cloned();
            controls = controls.child(
                Button::new(format!("remove-{instance}"))
                    .xsmall()
                    .ghost()
                    .icon(IconName::X)
                    .accessibility_label(format!("Remove {name}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile_form = Some(ProfileForm::Remove {
                            saving: None,
                            name: label.clone(),
                            profile: profile.clone(),
                            instance: selected.clone(),
                        });
                        cx.notify();
                    })),
            );
        }
        let command = check
            .availability
            .as_ref()
            .map(|a| a.executable.clone())
            .or_else(|| profile.and_then(|p| p.executable_path.clone()))
            .unwrap_or_else(|| check.provider.to_lowercase());
        let command = profile.filter(|p| !p.config_home.is_empty()).map_or_else(
            || command.clone(),
            |p| format!("{command} · {}", p.config_home),
        );
        let mut row = div().flex().flex_col().child(if self.onboarding {
            self.row(name, "", controls)
        } else {
            div()
                .flex()
                .items_start()
                .gap_3()
                .px_4()
                .py_3()
                .child(
                    div()
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .bg(self.palette.code)
                        .child(self.settings_provider_mark(&check.provider)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name))
                        .child(self.note(command).truncate()),
                )
                .child(controls)
        });
        let detail = check
            .install
            .as_ref()
            .and_then(|i| i.error.as_deref())
            .or_else(|| {
                check
                    .sign_in
                    .as_ref()
                    .filter(|_| !ready(check))
                    .and_then(|s| s.error.as_deref())
            })
            .or(check.error.as_deref())
            .or_else(|| match &check.availability.as_ref()?.compatibility {
                ProviderCompatibility::Unsupported { message }
                | ProviderCompatibility::Broken { message } => Some(message.as_str()),
                _ => None,
            });
        if let Some(reason) = detail {
            row = row.child(self.note(reason.to_owned()).px_4().pb_2());
        }
        if let Some(update) = self
            .updates
            .as_ref()
            .and_then(|u| u.entries.iter().find(|u| &u.provider_instance == instance))
            && !self.onboarding
        {
            let message = match update.state {
                ProviderUpdateState::Available => "Update available",
                ProviderUpdateState::Updating => "Updating…",
                ProviderUpdateState::Updated => "Updated",
                ProviderUpdateState::Failed => "Update failed",
                ProviderUpdateState::Outdated => "Outdated",
            };
            let mut line = actions()
                .px_4()
                .pb_2()
                .child(self.note(format!("{message} · {}", update.latest_version)));
            if let Some(command) = &update.manual_command {
                line = line.child(self.note(command.clone()));
            } else if matches!(
                update.state,
                ProviderUpdateState::Available | ProviderUpdateState::Failed
            ) && !cfg!(feature = "acceptance")
            {
                let selected = instance.clone();
                line = line.child(
                    button(
                        format!("update-{instance}"),
                        "Update",
                        cx,
                        move |this, _, cx| {
                            this.send(
                                Command::UpdateProviders {
                                    command_id: id(),
                                    provider_instance: Some(selected.clone()),
                                },
                                cx,
                            )
                        },
                    )
                    .xsmall(),
                );
            }
            row = row.child(line);
        }
        row
    }

    pub(super) fn providers(&self, cx: &Context<Self>) -> Div {
        if let Some(form) = &self.profile_form {
            return self.profile_page(form, cx);
        }
        let mut rows = self.card();
        if self.checks.is_empty() {
            rows = rows.child(
                self.note("No agents in your list. Add one below or continue and add it later.")
                    .px_4()
                    .py_3(),
            );
        }
        let mut ordered = self.checks.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|p| match p.provider_instance.as_str() {
            "default" => 0,
            "claude" => 1,
            "antigravity" => 2,
            "opencode" => 3,
            _ => 4,
        });
        for check in ordered {
            rows = rows.child(self.agent_row(check, cx));
        }
        let mut controls = actions();
        let checkable = self.checks.iter().any(|p| idle(p) && p.check_required)
            && !self.checks.iter().any(|c| c.checking);
        if !self.onboarding || checkable {
            controls = controls.child(
                button(
                    "providers-recheck",
                    if self.onboarding {
                        "Check again"
                    } else {
                        "Check all"
                    },
                    cx,
                    |this, _, cx| {
                        let checkable = this
                            .checks
                            .iter()
                            .filter(|p| p.check_required && idle(p))
                            .map(|p| p.provider_instance.clone())
                            .collect::<Vec<_>>();
                        for provider_instance in checkable {
                            this.send(
                                Command::RecheckProvider {
                                    command_id: id(),
                                    provider_instance,
                                },
                                cx,
                            );
                            if this.notice.is_some() {
                                break;
                            }
                        }
                    },
                )
                .disabled(!checkable)
                .icon(IconName::RefreshCw),
            );
        }
        for removed in self.removed.iter().filter(|_| self.onboarding) {
            let instance = removed.provider_instance.clone();
            controls = controls.child(
                button(
                    format!("restore-{instance}"),
                    format!("Add {}", provider_name(&removed.provider)),
                    cx,
                    move |this, _, cx| {
                        this.send(
                            Command::RestoreProvider {
                                command_id: id(),
                                provider_instance: instance.clone(),
                            },
                            cx,
                        );
                    },
                )
                .ghost()
                .icon(IconName::Plus),
            );
        }
        if self.onboarding {
            return column().gap_3().child(rows).child(controls);
        }
        controls = controls.child(
            button("add-provider", "Add provider", cx, |this, _, cx| {
                this.profile_form = Some(ProfileForm::Choose);
                cx.notify();
            })
            .icon(IconName::Plus)
            .disabled(cfg!(feature = "acceptance") && self.removed.is_empty()),
        );
        let intro = if self.checks.is_empty() {
            "Add a coding agent to start new work."
        } else if self
            .checks
            .iter()
            .any(|c| matches!(c.failure, Some(Failure::Missing)))
        {
            "Install what is missing, or remove the providers you do not use."
        } else {
            "ByteBite Code runs these command-line tools on this computer, with your own accounts. Ready means local checks passed. The provider confirms model access when you send a message."
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap_3()
            .px_4()
            .child(
                self.note(intro)
                    .flex_basis(px(192.))
                    .flex_grow(1.)
                    .min_w_0(),
            )
            .child(controls);
        let mut page = column().child(div().flex().flex_col().gap_2().child(header).child(rows));
        if let Some(updates) = &self.updates {
            let switch = Switch::new("provider-update-checks")
                .accessibility_label("Check for provider updates")
                .checked(updates.checks_enabled)
                .color(self.palette.accent)
                .disabled(cfg!(feature = "acceptance"))
                .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                    if !cfg!(feature = "acceptance") {
                        this.send(
                            Command::SetProviderUpdateChecks {
                                command_id: id(),
                                enabled: *enabled,
                            },
                            cx,
                        );
                    }
                }));
            page = page.child(self.section(
                "Provider updates",
                self.card().child(self.row(
                    "Check for provider updates",
                    "Checks automatically. You choose when to install.",
                    switch,
                )),
            ));
        }
        page
    }

    pub(super) fn settings_provider_mark(&self, name: &str) -> Div {
        let bytes: &[u8] = match name {
            "Codex" => include_bytes!("../../../desktop/src/assets/provider-marks/openai.svg"),
            "Claude" => include_bytes!("../../../desktop/src/assets/provider-marks/claude.svg"),
            "Antigravity" => {
                include_bytes!("../../../desktop/src/assets/provider-marks/antigravity.svg")
            }
            "OpenCode" => include_bytes!("../../../desktop/src/assets/provider-marks/opencode.svg"),
            _ => return div(),
        };
        let color = if name == "Claude" && self.appearance.provider_colors {
            Hsla::from(rgb(0xd97757))
        } else {
            self.palette.foreground
        };
        div()
            .size(px(14.))
            .child(svg().data(bytes).size_full().text_color(color))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn refreshed_or_pending_removal_cannot_use_the_previous_confirmation() {
        let mut form = ProfileForm::Remove {
            saving: None,
            instance: "primary".into(),
            profile: None,
            name: "Codex".into(),
        };
        assert!(form.can_remove("primary", None, 1, 1));
        assert!(!form.can_remove("primary", None, 1, 2));
        assert!(!form.can_remove("secondary", None, 1, 1));
        if let ProfileForm::Remove { saving, .. } = &mut form {
            *saving = Some("in-flight".into());
        }
        assert!(!form.can_remove("primary", None, 1, 1));
    }

    #[::core::prelude::v1::test]
    fn account_removal_explains_loss_of_continuation_even_without_active_sessions() {
        assert!(
            removal_detail(true, 0).contains("Archived sessions stay readable but cannot continue")
        );
        assert!(removal_detail(true, 1).contains("1 session uses this account"));
        assert!(
            removal_detail(true, 2)
                .contains("2 sessions use this account, not counting archived ones")
        );
        let builtin = removal_detail(false, 2);
        assert!(builtin.contains("2 sessions use this provider"));
        assert!(builtin.contains("can continue once you add the provider back"));
    }
}
