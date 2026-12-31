//! Follow only the instance that was restored or named by this submission.
//! The receipt and the provider list can arrive in either order.
use super::*;

pub(in crate::preferences) struct Setup {
    waiting: Option<u32>,
    target: Target,
}

enum Target {
    Restored(RemovedProvider),
    Added {
        profile_id: String,
        driver: ProviderDriver,
        email: Option<String>,
    },
    Account {
        profile: ProviderProfile,
        email: Option<String>,
        auto_sign_in: bool,
    },
}

impl Setup {
    pub(super) fn restored(provider: RemovedProvider, waiting: Option<u32>) -> Self {
        Self {
            target: Target::Restored(provider),
            waiting,
        }
    }

    pub(super) fn added(
        profile_id: String,
        driver: ProviderDriver,
        email: Option<String>,
        waiting: Option<u32>,
    ) -> Self {
        Self {
            target: Target::Added {
                profile_id,
                driver,
                email,
            },
            waiting,
        }
    }

    fn instance(&self) -> Option<&str> {
        if self.waiting.is_some() {
            return None;
        }
        match &self.target {
            Target::Restored(provider) => Some(&provider.provider_instance),
            Target::Account { profile, .. } => Some(&profile.provider_instance),
            Target::Added { .. } => None,
        }
    }

    // A later edit can keep both the ID and instance while changing the
    // executable. Never hand the saved browser prefill to that revision.
    fn observe(
        &mut self,
        profiles: &[ProviderProfile],
        checks: &[ProviderCheck],
    ) -> Result<Option<(ProviderProfile, Command)>, ()> {
        if let Target::Added {
            profile_id,
            driver,
            email,
        } = &mut self.target
        {
            let profile = profiles
                .iter()
                .find(|p| p.id == *profile_id && p.revision == *profile_id && p.driver == *driver)
                .ok_or(())?;
            self.target = Target::Account {
                profile: profile.clone(),
                email: email.take(),
                auto_sign_in: true,
            };
        }
        let instance = self.instance().ok_or(())?;
        let check = checks
            .iter()
            .find(|c| c.provider_instance == instance)
            .ok_or(())?;
        match &mut self.target {
            Target::Restored(provider) if check.provider == provider.provider => Ok(None),
            Target::Account {
                profile,
                email,
                auto_sign_in,
            } if profiles.contains(profile)
                && account_driver(&check.provider) == Some(profile.driver) =>
            {
                if check.sign_in.is_some()
                    || ready(check)
                    || check.failure == Some(Failure::AuthenticationRejected)
                {
                    *auto_sign_in = false;
                }
                if !*auto_sign_in
                    || check.failure != Some(Failure::SignedOut)
                    || !sign_in::offered(check, false)
                {
                    return Ok(None);
                }
                *auto_sign_in = false;
                Ok(Some((
                    profile.clone(),
                    Command::SignInProvider {
                        command_id: id(),
                        provider_instance: check.provider_instance.clone(),
                        email: email.clone(),
                    },
                )))
            }
            _ => Err(()),
        }
    }
}

pub(super) fn account_driver(provider: &str) -> Option<ProviderDriver> {
    match provider {
        "Codex" => Some(ProviderDriver::Codex),
        "Claude" => Some(ProviderDriver::Claude),
        _ => None,
    }
}

impl Preferences {
    // A receipt can include an unrelated event after the provider change.
    // That last event would not usually refresh the Settings surface.
    pub fn provider_receipt_observed(&self, sequence: u32) -> bool {
        matches!(&self.profile_form, Some(ProfileForm::Setup(setup))
            if setup.waiting.is_some_and(|through| sequence >= through))
            || self.setup_attempts.values().any(|attempt| {
                matches!(attempt,
                SetupAttempt::Pending(_, Some(through)) if sequence >= *through)
            })
    }

    pub(in crate::preferences) fn sync_setup(
        &mut self,
        sequence: u32,
        reset: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if reset
            && matches!(
                self.profile_form,
                Some(
                    ProfileForm::Setup(_)
                        | ProfileForm::Restoring { .. }
                        | ProfileForm::Configure {
                            original: None,
                            saving: Some(_),
                            ..
                        }
                )
            )
        {
            self.profile_form = None;
            self.notice =
                Some("The connection changed. Check the provider list before continuing.".into());
            return true;
        }
        let Some(ProfileForm::Setup(setup)) = &mut self.profile_form else {
            return false;
        };
        if setup.waiting.is_some_and(|through| sequence < through) {
            return false;
        }
        let advanced = setup.waiting.take().is_some();
        match setup.observe(&self.profiles, &self.checks) {
            Ok(Some((profile, command))) => self.start_sign_in(Some(&profile), command, cx),
            Ok(None) => return advanced,
            Err(()) => {
                self.profile_form = None;
                self.notice =
                    Some("This provider changed. Check the list before continuing.".into());
            }
        }
        true
    }

    pub(super) fn in_setup(&self, instance: &str) -> bool {
        matches!(&self.profile_form, Some(ProfileForm::Setup(setup)) if setup.instance() == Some(instance))
    }

    pub(super) fn agent_row_current(&self, instance: &str, setup: bool) -> bool {
        if setup {
            self.in_setup(instance)
        } else {
            self.profile_form.is_none()
        }
    }

    pub(super) fn consume_auto_sign_in(&mut self) {
        if let Some(ProfileForm::Setup(Setup {
            target: Target::Account { auto_sign_in, .. },
            ..
        })) = &mut self.profile_form
        {
            *auto_sign_in = false;
        }
    }

    pub(super) fn setup_email(&self, instance: &str) -> Option<String> {
        match &self.profile_form {
            Some(ProfileForm::Setup(Setup {
                target: Target::Account { profile, email, .. },
                ..
            })) if profile.provider_instance == instance => email.clone(),
            _ => None,
        }
    }

    pub(super) fn choose_provider(&self, busy: bool, cx: &Context<Self>) -> Div {
        let mut choices = self.card(cx);
        let order = ["Codex", "Claude", "Antigravity", "OpenCode"];
        for name in order {
            let Some(removed) = self.removed.iter().find(|p| p.provider == name).cloned() else {
                continue;
            };
            let instance = &removed.provider_instance;
            choices = choices.child(
                self.row(
                    provider_name(name),
                    "",
                    button(
                        format!("restore-{instance}"),
                        "Add",
                        cx,
                        move |this, _, cx| {
                            if !this.visible
                                || this.onboarding
                                || this.page != Page::Providers
                                || !matches!(this.profile_form, Some(ProfileForm::Choose))
                                || !this.removed.contains(&removed)
                            {
                                return;
                            }
                            let token = id();
                            if this.send_to(
                                Command::RestoreProvider {
                                    command_id: token.clone(),
                                    provider_instance: removed.provider_instance.clone(),
                                },
                                None,
                                cx,
                            ) {
                                this.profile_form = Some(ProfileForm::Restoring {
                                    token,
                                    provider: removed.clone(),
                                });
                            }
                        },
                    )
                    .disabled(busy),
                    cx,
                ),
            );
        }
        for name in order {
            if self.removed.iter().any(|p| p.provider == name)
                || !self.checks.iter().any(|c| c.provider == name)
            {
                continue;
            }
            let driver = account_driver(name);
            let detail = if driver.is_some() {
                "In your list"
            } else {
                "In your list, with one account"
            };
            let action = driver.map(|driver| {
                button(
                    format!("new-account-{name}"),
                    "Another account",
                    cx,
                    move |this, w, cx| {
                        if matches!(this.profile_form, Some(ProfileForm::Choose)) {
                            this.add_account(driver, w, cx);
                        }
                    },
                )
                .disabled(busy || cfg!(feature = "acceptance"))
            });
            choices = choices.child(self.row(
                provider_name(name),
                detail,
                actions().children(action),
                cx,
            ));
        }
        self.section("Add provider", choices, cx)
    }

    pub(super) fn setup_page(&self, setup: &Setup, cx: &Context<Self>) -> Div {
        let check = self
            .checks
            .iter()
            .find(|c| Some(c.provider_instance.as_str()) == setup.instance());
        let complete = check.is_some_and(|c| ready(c) && idle(c));
        let contents = if let Some(check) = check {
            self.agent_row(check, cx)
        } else {
            self.note("Checking the provider…", cx).px_4().py_3()
        };
        let heading = if complete {
            "Provider ready"
        } else {
            "Set up provider"
        };
        let detail = if complete {
            "Choose it from the model menu when you start a session."
        } else {
            "Check the command-line tool and account on this computer."
        };
        column()
            .child(self.described_section(heading, detail, self.card(cx).child(contents), cx))
            .child(
                actions().child(
                    button(
                        "close-setup",
                        if complete { "Done" } else { "Finish later" },
                        cx,
                        |this, _, cx| {
                            if matches!(this.profile_form, Some(ProfileForm::Setup(_))) {
                                this.profile_form = None;
                                this.notice = None;
                                cx.notify();
                            }
                        },
                    )
                    .when(complete, |b| b.primary()),
                ),
            )
    }

    pub(super) fn setup_lines(
        &self,
        check: &ProviderCheck,
        name: String,
        controls: Div,
        cx: &App,
    ) -> Div {
        let (label, _, _) = status(check, false, Palette::current(cx));
        let broken = check
            .availability
            .as_ref()
            .is_some_and(|a| a.compatibility.refusal().is_some());
        let missing_path = check.failure == Some(Failure::Missing)
            && self.profiles.iter().any(|p| {
                p.provider_instance == check.provider_instance && p.executable_path.is_some()
            });
        let tool = if check.checking {
            "Looking for it…"
        } else if missing_path {
            "Path not found"
        } else if broken || check.failure == Some(Failure::Missing) {
            label
        } else if let Some(version) = version_label(check) {
            version
        } else if ready(check)
            || matches!(
                check.failure,
                Some(Failure::SignedOut | Failure::AuthenticationRejected)
            )
        {
            "Installed"
        } else {
            label
        };
        let account = if check.sign_in.as_ref().is_some_and(|s| s.running) {
            "Finish in your browser"
        } else if ready(check) && check.provider != "OpenCode" {
            "Signed in"
        } else if check.checking
            || broken
            || check.failure == Some(Failure::Missing)
            || (check.failure == Some(Failure::Failed) && version_label(check).is_none())
        {
            "Next"
        } else {
            label
        };
        column().gap_0()
            .child(actions().px_4().pt_2().child(self.settings_provider_mark(&check.provider, cx)).child(div().truncate().child(name)))
            .child(self.row("Command-line tool", "", self.note(tool, cx), cx))
            .child(self.row("Account", "", self.note(account, cx), cx))
            .when(missing_path, |row| row.child(self.note("Choose Finish later, then edit this account to correct or clear the executable path.", cx).px_4().pb_2()))
            .child(controls.px_4().pb_2())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named() -> (Setup, ProviderProfile, ProviderCheck) {
        let profile = ProviderProfile {
            id: "work".into(),
            revision: "work".into(),
            provider_instance: "new-instance".into(),
            driver: ProviderDriver::Claude,
            display_name: "Work".into(),
            config_home: "private".into(),
            executable_path: None,
        };
        let check = serde_json::from_value(json!({
            "providerInstance":profile.provider_instance, "provider":"Claude",
            "capabilities":bytebite_code_contracts::ProviderCapabilities::default(),
            "checkRequired":true, "checking":false, "failure":"signedOut", "error":"Sign in required"
        })).unwrap();
        let setup = Setup::added(
            profile.id.clone(),
            profile.driver,
            Some("person@example.test".into()),
            None,
        );
        (setup, profile, check)
    }

    #[::core::prelude::v1::test]
    fn the_first_snapshot_may_already_contain_an_edited_account() {
        let (mut setup, mut profile, check) = named();
        profile.revision = "edited".into();
        profile.executable_path = Some("other".into());
        assert!(setup.observe(&[profile], &[check]).is_err());
    }

    #[::core::prelude::v1::test]
    fn missing_tool_then_signed_out_starts_only_the_new_account_once() {
        let (mut setup, profile, mut check) = named();
        let profiles = &[profile];
        let mut other = check.clone();
        other.provider_instance = "another".into();
        check.failure = Some(Failure::Missing);
        assert!(
            setup
                .observe(profiles, &[other.clone(), check.clone()])
                .unwrap()
                .is_none()
        );
        check.failure = Some(Failure::SignedOut);
        let checks = &[other, check];
        let (_, command) = setup.observe(profiles, checks).unwrap().unwrap();
        assert!(
            matches!(command, Command::SignInProvider { provider_instance, email:Some(address), .. }
            if provider_instance == "new-instance" && address == "person@example.test")
        );
        assert!(setup.observe(profiles, checks).unwrap().is_none());
    }

    #[::core::prelude::v1::test]
    fn restoring_or_rejecting_a_saved_account_requires_an_explicit_sign_in() {
        let (mut setup, profile, mut check) = named();
        let mut restored = Setup::restored(
            RemovedProvider {
                provider_instance: check.provider_instance.clone(),
                provider: check.provider.clone(),
            },
            None,
        );
        assert!(restored.observe(&[], &[check.clone()]).unwrap().is_none());
        check.failure = Some(Failure::AuthenticationRejected);
        assert!(setup.observe(&[profile], &[check]).unwrap().is_none());
    }
}
