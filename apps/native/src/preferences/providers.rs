mod manual;
mod setup;
mod sign_in;
mod updates;

use super::{
    controls::{actions, button, column},
    *,
};
use bytebite_code_contracts::{
    ProviderCheckFailure as Failure, ProviderCompatibility, ProviderDriver, ProviderProfileConfig,
    ProviderUpdateState,
};
use bytebite_code_native_client::workspace_access::LocalTarget;
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use std::{collections::BTreeSet, rc::Rc};

pub(super) enum SetupAttempt {
    // An accepted sign-in can precede its running or terminal projection.
    Pending(String, Option<u32>),
    Refused(String),
}

pub struct RemovalRequest {
    instance: String,
    name: String,
    profile: Option<ProviderProfile>,
    onboarding: bool,
}

pub(super) enum ProfileForm {
    Choose,
    Restoring {
        token: String,
        provider: RemovedProvider,
    },
    Setup(setup::Setup),
    ClaudeSignIn {
        instance: String,
        profile: Option<ProviderProfile>,
        email: Entity<InputState>,
    },
    Configure {
        saving: Option<(String, Option<String>)>,
        original: Option<ProviderProfile>,
        /// The form follows the choice of a provider and can go back to it.
        chosen: bool,
        driver: ProviderDriver,
        name: Entity<InputState>,
        email: Entity<InputState>,
        advanced: bool,
        home: Entity<InputState>,
        executable: Entity<InputState>,
    },
    Remove {
        reviewed: Rc<BTreeSet<String>>,
        saving: Option<String>,
        name: String,
        profile: Option<ProviderProfile>,
        instance: String,
    },
}

impl ProfileForm {
    pub(super) fn saving(&self) -> bool {
        matches!(
            self,
            Self::Restoring { .. }
                | Self::Configure {
                    saving: Some(_),
                    ..
                }
                | Self::Remove {
                    saving: Some(_),
                    ..
                }
        )
    }

    /// Where typing starts when the form opens.
    pub(super) fn first_field(&self) -> Option<Entity<InputState>> {
        match self {
            Self::Configure { name, .. } => Some(name.clone()),
            Self::ClaudeSignIn { email, .. } => Some(email.clone()),
            _ => None,
        }
    }

    fn can_remove(
        &self,
        target: &str,
        expected: Option<&ProviderProfile>,
        shown: &Rc<BTreeSet<String>>,
    ) -> bool {
        matches!(self,Self::Remove {saving:None, instance,profile,reviewed,..}
            if instance==target && profile.as_ref()==expected && Rc::ptr_eq(shown, reviewed))
    }
}

/// What removing keeps on this computer, then what its Sessions lose.
fn removal_detail(account: bool, sessions: usize) -> (&'static str, Option<String>) {
    let one = sessions == 1;
    let they = if one { "it" } else { "they" };
    if account {
        let costs = if sessions == 0 {
            "Archived sessions that use this account stay readable but cannot continue, even if you add it again.".to_owned()
        } else {
            let (usage, them) = if one {
                ("1 session uses".to_owned(), "it")
            } else {
                (format!("{sessions} sessions use"), "them")
            };
            format!(
                "{usage} this account, not counting archived ones. You can still read {them}, but {they} cannot continue, even if you add the account again."
            )
        };
        return (
            "ByteBite Code forgets this account. Its files and sign-in stay on this computer.",
            Some(costs),
        );
    }
    let costs = (sessions > 0).then(|| {
        let usage = if one {
            "1 session uses it. Its".to_owned()
        } else {
            format!("{sessions} sessions use it. Their")
        };
        format!("{usage} history stays, and {they} can continue once you add it back.")
    });
    (
        "It leaves your lists and stops being checked. Its command-line tool and sign-in stay on this computer, and you can add it back at any time.",
        costs,
    )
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

fn status(
    check: &ProviderCheck,
    onboarding: bool,
    p: Palette,
) -> (&'static str, &'static str, Hsla) {
    let pending = if onboarding { p.muted } else { p.foreground };
    if check.sign_in.as_ref().is_some_and(|i| i.running) {
        let message = if onboarding {
            "Finish in your browser"
        } else {
            "Signing in…"
        };
        return (message, "clock", pending);
    }
    if check.install.as_ref().is_some_and(|i| i.running) {
        return ("Installing…", "clock", pending);
    }
    if check.checking {
        return ("Checking…", "clock", pending);
    }
    let warning = if p.dark {
        p.warning
    } else {
        p.warning.blend(p.foreground.opacity(0.3))
    };
    let problem = if onboarding {
        "x-circle"
    } else {
        "exclamation-mark-circle"
    };
    let compatibility = check.availability.as_ref().map(|a| &a.compatibility);
    if compatibility.is_some_and(|c| c.refusal().is_some()) {
        return ("Needs an update", problem, p.danger);
    }
    if check.error.is_some() {
        return match check.failure {
            Some(Failure::Missing) => ("Not installed", "circle-dashed", p.muted),
            Some(Failure::SignedOut) => (
                "Not signed in",
                "exclamation-mark-circle",
                if onboarding { warning } else { p.warning },
            ),
            _ if onboarding => ("Check failed", problem, p.danger),
            Some(Failure::AuthenticationRejected) => (
                "Authentication failed",
                "exclamation-mark-circle",
                p.warning,
            ),
            _ => ("Check failed", "exclamation-mark-circle", p.warning),
        };
    }
    match compatibility {
        Some(ProviderCompatibility::Unsupported { .. }) => (
            "Unsupported version",
            if onboarding {
                "exclamation-mark-circle"
            } else {
                "warning"
            },
            warning,
        ),
        Some(_) if check.provider == "OpenCode" => ("Models listed", "check-circle", p.success),
        Some(_) => ("Ready", "check-circle", p.success),
        None if onboarding => ("Checking…", "clock", pending),
        None => ("Not checked", "circle-dashed", p.muted),
    }
}

/// The last catalog can still offer models, but never confirms an installed version.
fn version_label(check: &ProviderCheck) -> Option<&str> {
    let version = check.availability.as_ref()?.version.as_str();
    if version.is_empty()
        || (check.last_successful_catalog.is_some() && (check.checking || check.error.is_some()))
    {
        return None;
    }
    // Match the beta's display rule without changing the reported version.
    if check.provider == "Codex"
        && let Some(raw) = version.strip_prefix("codex-cli ")
    {
        let mut parts = raw.strip_prefix('v').unwrap_or(raw).split('.');
        let numeric = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if (0..3).all(|_| parts.next().is_some_and(numeric)) && parts.next().is_none() {
            return Some(raw);
        }
    }
    Some(version)
}

fn idle(check: &ProviderCheck) -> bool {
    !check.checking
        && !check.install.as_ref().is_some_and(|i| i.running)
        && !check.sign_in.as_ref().is_some_and(|s| s.running)
}

impl Preferences {
    /// Borrow the current projection only when a review opens. Ordinary
    /// Settings updates need neither a session cache nor a full recount.
    pub fn review_removal(
        &mut self,
        request: &RemovalRequest,
        model: &Entity<Model>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let instance = &request.instance;
        if !self.visible
            || self.setup_read_only
            || self.onboarding != request.onboarding
            || self.profile_form.is_some()
            || (self.onboarding
                && (self.step != onboarding::Step::Agents
                    || matches!(
                        self.setup_attempts.get(instance),
                        Some(SetupAttempt::Pending(..))
                    )))
            || (!self.onboarding && self.page != Page::Providers)
            || !self
                .checks
                .iter()
                .any(|c| &c.provider_instance == instance && idle(c))
            || self
                .profiles
                .iter()
                .find(|p| &p.provider_instance == instance)
                != request.profile.as_ref()
        {
            return;
        }
        let reviewed = self.affected_sessions(model.read(cx), instance);
        if self.onboarding && request.profile.is_none() && reviewed.is_empty() {
            window.focus(&self.step_focus[self.step as usize], cx);
            self.send_to(
                Command::RemoveProvider {
                    command_id: id(),
                    provider_instance: instance.clone(),
                },
                Some(LocalTarget::remove_provider(
                    &self.epoch,
                    instance,
                    reviewed,
                )),
                cx,
            );
            return;
        }
        self.notice = None;
        self.profile_form = Some(ProfileForm::Remove {
            saving: None,
            reviewed: Rc::new(reviewed),
            instance: instance.clone(),
            name: request.name.clone(),
            profile: request.profile.clone(),
        });
        cx.notify();
    }

    fn affected_sessions(&self, model: &Model, instance: &str) -> BTreeSet<String> {
        model
            .snapshot
            .sessions
            .iter()
            .filter(|s| {
                s.provider_instance == instance
                    && s.archive.is_none()
                    && (self.onboarding || s.side_chat_parent_id.is_none())
            })
            .map(|s| s.id.clone())
            .collect()
    }

    pub fn recheck_removal(&mut self, model: &Entity<Model>, cx: &mut Context<Self>) {
        if let Some(ProfileForm::Remove {
            instance,
            reviewed,
            saving: None,
            ..
        }) = &self.profile_form
            && self.affected_sessions(model.read(cx), instance) != **reviewed
        {
            self.profile_form = None;
            cx.notify();
        }
    }

    #[cfg(feature = "driver")]
    pub fn removing_provider(&self) -> bool {
        matches!(
            self.profile_form,
            Some(ProfileForm::Remove {
                saving: Some(_),
                ..
            })
        )
    }

    #[cfg(feature = "driver")]
    pub fn reviewed_session_count(&self) -> Option<usize> {
        let ProfileForm::Remove { reviewed, .. } = self.profile_form.as_ref()? else {
            return None;
        };
        Some(reviewed.len())
    }

    fn can_recheck(&self, check: &ProviderCheck) -> bool {
        check.check_required
            && idle(check)
            && !self.updates.as_ref().is_some_and(|updates| {
                updates.entries.iter().any(|u| {
                    u.provider_instance == check.provider_instance
                        && u.state == ProviderUpdateState::Updating
                })
            })
            && !matches!(
                self.setup_attempts.get(&check.provider_instance),
                Some(SetupAttempt::Pending(..))
            )
    }

    // Per-row and bulk checks share admission. Until the engine's checking
    // state arrives, a second click must not cancel and restart this check.
    fn recheck(&mut self, instance: &str, cx: &mut Context<Self>) -> bool {
        let token = id();
        let command = Command::RecheckProvider {
            command_id: token.clone(),
            provider_instance: instance.to_owned(),
        };
        if !self.send_to(command, None, cx) {
            return false;
        }
        self.setup_attempts
            .insert(instance.to_owned(), SetupAttempt::Pending(token, None));
        true
    }

    pub(super) fn setup_receipt(
        &mut self,
        token: &str,
        result: &Result<bytebite_code_contracts::CommandReceipt, String>,
        waiting: Option<u32>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((instance, attempt)) = self
            .setup_attempts
            .iter_mut()
            .find(|(_, attempt)| matches!(attempt, SetupAttempt::Pending(id, None) if id == token))
        else {
            return false;
        };
        let instance = instance.clone();
        let error = match result {
            Ok(r) if r.command_id == token && r.accepted => None,
            Ok(r) if r.command_id == token => Some(
                r.error
                    .clone()
                    .unwrap_or_else(|| "The action was declined.".into()),
            ),
            _ => Some("Could not confirm the action. Check the agent before trying again.".into()),
        };
        if let Some(message) = error {
            *attempt = SetupAttempt::Refused(message);
        } else if waiting.is_some() {
            *attempt = SetupAttempt::Pending(token.to_owned(), waiting);
        } else {
            self.setup_attempts.remove(&instance);
        }
        cx.notify();
        true
    }

    pub(super) fn agent_ready(&self) -> bool {
        self.checks.iter().any(ready)
    }

    fn edit_profile(
        &mut self,
        original: Option<ProviderProfile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chosen = matches!(self.profile_form, Some(ProfileForm::Choose));
        let mut input =
            |value: &str| cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()));
        self.profile_form = Some(ProfileForm::Configure {
            saving: None,
            name: input(original.as_ref().map_or("", |p| &p.display_name)),
            email: input(""),
            advanced: original.is_some(),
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
            chosen,
        });
        if let Some(name) = self
            .profile_form
            .as_ref()
            .and_then(ProfileForm::first_field)
        {
            // The button under the fields waits for a name.
            self._typing = Some(cx.observe(&name, |_, _, cx| cx.notify()));
            if self.in_dialog() {
                name.update(cx, |input, cx| input.focus(window, cx));
            }
        }
        cx.notify();
    }

    /// Saved Sessions name the provider and directory of their account.
    fn account_in_use(&self, profile: &ProviderProfile, cx: &App) -> bool {
        self.model.upgrade().is_none_or(|model| {
            model
                .read(cx)
                .snapshot
                .sessions
                .iter()
                .any(|session| session.provider_instance == profile.provider_instance)
        })
    }

    fn save_profile(&mut self, cx: &mut Context<Self>) {
        let Some(ProfileForm::Configure {
            saving: None,
            original,
            driver,
            name,
            home,
            executable,
            email,
            ..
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
        let address = if original.is_none() && *driver == ProviderDriver::Claude {
            match sign_in::claude_email(&email.read(cx).value()) {
                Ok(address) => address,
                Err(reason) => {
                    self.notice = Some(reason.into());
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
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
        if self.send_to(command, None, cx)
            && let Some(ProfileForm::Configure { saving, .. }) = &mut self.profile_form
        {
            *saving = Some((token, address));
        }
    }

    pub(super) fn profile_receipt(
        &mut self,
        token: &str,
        result: &Result<bytebite_code_contracts::CommandReceipt, String>,
        waiting: Option<u32>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(form) = &mut self.profile_form else {
            return false;
        };
        let address = match form {
            ProfileForm::Configure { saving, .. }
                if saving.as_ref().is_some_and(|(pending, _)| pending == token) =>
            {
                saving.take().and_then(|(_, address)| address)
            }
            ProfileForm::Remove { saving, .. } if saving.as_deref() == Some(token) => {
                *saving = None;
                None
            }
            ProfileForm::Restoring { token: pending, .. } if pending == token => None,
            _ => return false,
        };
        if let Ok(receipt) = result
            && receipt.command_id == token
            && receipt.accepted
        {
            self.notice = None;
            let setup = match form {
                ProfileForm::Restoring { provider, .. } => {
                    Some(setup::Setup::restored(provider.clone(), waiting))
                }
                ProfileForm::Configure {
                    original: None,
                    driver,
                    ..
                } => {
                    if receipt.provider_profile_id.is_none() {
                        self.notice = Some("Check the new account in your provider list.".into());
                    }
                    receipt
                        .provider_profile_id
                        .clone()
                        .map(|key| setup::Setup::added(key, *driver, address, waiting))
                }
                _ => None,
            };
            self.profile_form = setup.map(ProfileForm::Setup);
            if waiting.is_none() {
                self.sync_setup(0, false, cx);
            }
        } else {
            if matches!(form, ProfileForm::Restoring { .. }) {
                self.profile_form = Some(ProfileForm::Choose);
            } else if matches!(form, ProfileForm::Remove { .. }) {
                // Do not re-enable a stale confirmation under the pointer.
                self.profile_form = None;
            }
            self.notice = Some(match result {
                Ok(r) if r.command_id == token => r
                    .error
                    .clone()
                    .unwrap_or_else(|| "This change was declined.".into()),
                _ => {
                    "Could not confirm the change. Check your accounts before trying again.".into()
                }
            });
        }
        cx.notify();
        true
    }

    /// Enter in a field of the open form.
    pub(super) fn submit_form(&mut self, cx: &mut Context<Self>) {
        match &self.profile_form {
            Some(ProfileForm::Configure { .. }) => self.save_profile(cx),
            Some(ProfileForm::ClaudeSignIn { email, .. }) => {
                let field = email.entity_id();
                self.sign_in_with_email(field, cx);
            }
            _ => {}
        }
    }

    pub(super) fn profile_page(&self, form: &ProfileForm, cx: &Context<Self>) -> Div {
        let cancel = button("cancel-profile", "Cancel", cx, |this, _, cx| {
            if !this.can_close() {
                return;
            }
            this.profile_form = None;
            this.notice = None;
            cx.notify();
        })
        .disabled(form.saving())
        .ghost();
        match form {
            ProfileForm::ClaudeSignIn {
                instance,
                profile,
                email,
            } => {
                let name = profile
                    .as_ref()
                    .map_or("Claude Code", |p| p.display_name.as_str());
                let available = self.can_prefill(instance, profile.as_ref());
                let field = email.entity_id();
                column()
                    .gap_4()
                    .child(self.dialog_head(
                        "Sign in to Claude Code",
                        format!("Pre-fill the Claude sign-in page for {name}."),
                        cx,
                    ))
                    .child(self.field(
                        "Email (optional)",
                        Input::new(email).aria_label("Account email"),
                    ))
                    .when(!available, |el| {
                        el.child(self.note("Sign-in is no longer available for this account.", cx))
                    })
                    .child(
                        actions().justify_end().child(cancel).child(
                            button(
                                "confirm-claude-sign-in",
                                "Sign in",
                                cx,
                                move |this, _, cx| {
                                    this.sign_in_with_email(field, cx);
                                },
                            )
                            .primary()
                            .disabled(!available),
                        ),
                    )
            }
            ProfileForm::Choose | ProfileForm::Restoring { .. } => {
                let busy = form.saving();
                self.choose_provider(busy, cx)
            }
            ProfileForm::Setup(setup) => self.setup_page(setup, cx),
            ProfileForm::Configure {
                saving,
                original,
                chosen,
                driver,
                name,
                email,
                home,
                executable,
                advanced,
            } => {
                let busy = saving.is_some();
                let adding = original.is_none();
                let (title, about) = match (adding, driver) {
                    (false, _) => (
                        "Edit account",
                        "The sign-in stays with the provider, in the configuration directory.",
                    ),
                    (true, ProviderDriver::Codex) => (
                        "Add another Codex account",
                        "Use another sign-in beside the ones you have. You sign in with the provider in your browser next.",
                    ),
                    (true, ProviderDriver::Claude) => (
                        "Add another Claude Code account",
                        "Use another sign-in beside the ones you have. You sign in with the provider in your browser next.",
                    ),
                };
                let input = |field: &Entity<InputState>, label: &'static str, off: bool| {
                    Input::new(field).aria_label(label).disabled(busy || off)
                };
                let locked = original
                    .as_ref()
                    .is_some_and(|profile| self.account_in_use(profile, cx));
                let blank = name.read(cx).value().trim().is_empty()
                    || !adding && home.read(cx).value().trim().is_empty();
                let paths = || {
                    vec![
                        self.field(
                            "Executable path",
                            input(executable, "Provider executable path", false),
                        ),
                        self.field(
                            "Configuration directory",
                            input(home, "Configuration directory", locked),
                        ),
                    ]
                };
                let mut form = column()
                    .gap_4()
                    .child(self.dialog_head(title, about, cx))
                    .child(self.field("Name", input(name, "Account name", false)));
                if adding && *driver == ProviderDriver::Claude {
                    form = form.child(
                        self.field("Email (optional)", input(email, "Account email", false)),
                    );
                }
                if adding {
                    let open = *advanced;
                    form = form
                        .child(
                            div().flex().child(
                                button("account-paths", "Advanced", cx, |this, _, cx| {
                                    if let Some(ProfileForm::Configure {
                                        saving: None,
                                        advanced,
                                        ..
                                    }) = &mut this.profile_form
                                    {
                                        *advanced = !*advanced;
                                        cx.notify();
                                    }
                                })
                                .icon(super::dialog::glyph(if open {
                                    "chevron-down-md"
                                } else {
                                    "chevron-right-md"
                                }))
                                .disabled(busy)
                                .ml(px(-12.))
                                .text_color(Palette::current(cx).muted)
                                .ghost(),
                            ),
                        )
                        .when(open, |form| form.children(paths()));
                } else {
                    let chosen = if locked {
                        Button::new("account-provider")
                            .label(match driver {
                                ProviderDriver::Codex => "Codex",
                                ProviderDriver::Claude => "Claude Code",
                            })
                            .accessibility_label("Account provider")
                            .small()
                            .w_full()
                            .h(px(28.))
                            .outline()
                            .disabled(true)
                            .into_any_element()
                    } else {
                        self.select_control(
                            "Account provider",
                            464.,
                            *driver,
                            vec![
                                (ProviderDriver::Codex, "Codex".into(), !busy),
                                (ProviderDriver::Claude, "Claude Code".into(), !busy),
                            ],
                            cx,
                            |this, selected, cx| {
                                if let Some(ProfileForm::Configure {
                                    saving: None,
                                    driver,
                                    ..
                                }) = &mut this.profile_form
                                {
                                    *driver = selected;
                                    cx.notify();
                                }
                            },
                        )
                    };
                    form = form
                        .child(self.field("Provider", chosen))
                        .children(paths())
                        .when(locked, |form| {
                            form.child(self.note("Sessions use this account. Add another account to use a different provider or configuration directory.", cx))
                        });
                }
                let leave = if *chosen {
                    button("back-to-providers", "Back", cx, |this, _, cx| {
                        if this.can_close() {
                            this.profile_form = Some(ProfileForm::Choose);
                            this.notice = None;
                            cx.notify();
                        }
                    })
                    .ghost()
                } else {
                    cancel
                };
                form.child(
                    actions().justify_end().child(leave.disabled(busy)).child(
                        button(
                            "save-profile",
                            match (busy, adding) {
                                (true, true) => "Adding…",
                                (true, false) => "Saving…",
                                (false, true) => "Continue",
                                (false, false) => "Save",
                            },
                            cx,
                            |this, _, cx| this.save_profile(cx),
                        )
                        .disabled(busy || blank)
                        .primary(),
                    ),
                )
            }
            ProfileForm::Remove {
                saving,
                name,
                profile,
                instance,
                reviewed,
            } => {
                let reviewed = reviewed.clone();
                let (keeps, costs) = removal_detail(profile.is_some(), reviewed.len());
                let label = if saving.is_some() {
                    "Removing…"
                } else {
                    "Remove"
                };
                let enabled = saving.is_none()
                    && !self.setup_read_only
                    && self
                        .checks
                        .iter()
                        .any(|c| c.provider_instance == *instance && idle(c));
                let instance = instance.clone();
                let profile = profile.clone();
                column()
                    .gap_4()
                    .child(
                        self.dialog_head(format!("Remove {name}?"), keeps, cx)
                            .children(costs.map(|costs| div().child(costs))),
                    )
                    .child(
                        actions().justify_end().child(cancel).child(
                            button("confirm-remove", label, cx, move |this, _, cx| {
                                let Some(form) = this.profile_form.as_ref() else {
                                    return;
                                };
                                if !this.visible
                                    || !form.can_remove(&instance, profile.as_ref(), &reviewed)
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
                                let target = LocalTarget::remove_provider(
                                    &this.epoch,
                                    &instance,
                                    (*reviewed).clone(),
                                );
                                if this.send_to(command, Some(target), cx)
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
        if cfg!(feature = "acceptance")
            || !self.visible
            || self.onboarding
            || self.page != Page::Providers
            || !matches!(&self.profile_form, None | Some(ProfileForm::Choose))
            || !self
                .checks
                .iter()
                .any(|c| setup::account_driver(&c.provider) == Some(selected))
        {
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
        let prefill = self.can_prefill(&selected, profile.as_ref());
        let add = setup::account_driver(&provider);
        Button::new(format!("provider-actions-{selected}"))
            .ghost()
            .small()
            .size(px(28.))
            .px_0()
            .icon(super::dialog::glyph("dots-horizontal").text_color(Palette::current(cx).muted))
            .accessibility_label(format!("Actions for {name}"))
            .tooltip("Actions")
            .flex_shrink_0()
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                if prefill {
                    let weak = weak.clone();
                    let instance = selected.clone();
                    let profile = profile.clone();
                    menu = menu.item(PopupMenuItem::new("Sign in with email…").on_click(
                        move |_, window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                if this.profile_form.is_none()
                                    && this.can_prefill(&instance, profile.as_ref())
                                {
                                    this.profile_form = Some(ProfileForm::ClaudeSignIn {
                                        instance: instance.clone(),
                                        profile: profile.clone(),
                                        email: cx.new(|cx| InputState::new(window, cx)),
                                    });
                                    this.notice = None;
                                    cx.notify();
                                }
                            });
                        },
                    ));
                }
                if let Some(original) = profile.clone().filter(|_| !cfg!(feature = "acceptance")) {
                    let weak = weak.clone();
                    menu = menu.item(PopupMenuItem::new("Edit…").on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            if this.profile_form.is_none() && this.profiles.contains(&original) {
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
                            let _ = weak.update(cx, |_, cx| {
                                cx.emit(PreferencesEvent::ReviewRemoval(RemovalRequest {
                                    instance: selected.clone(),
                                    name: label.clone(),
                                    profile: profile.clone(),
                                    onboarding: false,
                                }));
                            });
                        }),
                )
            })
            .into_any_element()
    }

    /// The provider, and which account when the list holds several of it.
    fn instance_label(&self, check: &ProviderCheck, profile: Option<&ProviderProfile>) -> String {
        let provider = provider_name(&check.provider);
        let several = self.checks.iter().any(|other| {
            other.provider == check.provider && other.provider_instance != check.provider_instance
        });
        if !several {
            return provider.to_owned();
        }
        let account = profile.map_or("Default", |p| p.display_name.as_str());
        format!("{provider} · {account}")
    }

    fn agent_row(&self, check: &ProviderCheck, in_setup: bool, cx: &Context<Self>) -> Div {
        let instance = &check.provider_instance;
        let profile = self
            .profiles
            .iter()
            .find(|p| &p.provider_instance == instance);
        let name = self.instance_label(check, profile);
        let (label, icon, color) = status(check, self.onboarding, Palette::current(cx));
        let label_color = if self.onboarding {
            Palette::current(cx).muted
        } else {
            Palette::current(cx).foreground
        };
        let mut status_line = div()
            .flex()
            .items_center()
            .gap_1p5()
            .flex_shrink_1()
            .min_w_0()
            .child(
                super::dialog::glyph(icon)
                    .size(px(14.))
                    .text_color(color)
                    .flex_shrink_0(),
            )
            .child(self.note(label, cx).flex_shrink_0().text_color(label_color));
        if !self.onboarding
            && let Some(version) = version_label(check)
        {
            status_line = status_line.child(
                self.note(version.to_owned(), cx)
                    .flex_shrink_1()
                    .min_w_0()
                    .truncate(),
            );
        }
        let mut controls = actions()
            .ml_auto()
            .flex_shrink_0()
            .min_w_0()
            .max_w_full()
            .when(!in_setup, |row| row.child(status_line));
        let attempt = self.setup_attempts.get(instance);
        let pending = matches!(attempt, Some(SetupAttempt::Pending(..)));
        let refusal = match attempt {
            Some(SetupAttempt::Refused(message)) => Some(message.as_str()),
            _ => None,
        };
        let sign_in_error = sign_in::failure(check);
        let retry = (self.onboarding || in_setup)
            && (refusal.is_some() || check.install.is_some() || sign_in_error.is_some());
        let setup = if check.install.as_ref().is_some_and(|i| i.running) {
            Some((
                "Cancel",
                Command::CancelProviderInstall {
                    command_id: id(),
                    provider_instance: instance.clone(),
                },
            ))
        } else if check.sign_in.as_ref().is_some_and(|s| s.running) {
            if let Some(link) = self.sign_in_link(check, profile, cx) {
                controls = controls.child(link);
            }
            Some((
                "Cancel",
                Command::CancelProviderSignIn {
                    command_id: id(),
                    provider_instance: instance.clone(),
                },
            ))
        } else if !check.checking
            && matches!(check.failure, Some(Failure::Missing))
            && !in_setup
            && manual::installable(profile)
        {
            Some((
                if retry { "Try again" } else { "Install" },
                Command::InstallProvider {
                    command_id: id(),
                    provider_instance: instance.clone(),
                },
            ))
        } else if sign_in::offered(check, self.onboarding) && !cfg!(feature = "acceptance") {
            Some((
                if retry { "Try again" } else { "Sign in" },
                Command::SignInProvider {
                    command_id: id(),
                    provider_instance: instance.clone(),
                    email: self.setup_email(instance),
                },
            ))
        } else {
            None
        };
        if let Some((label, command)) = setup {
            let selected = instance.clone();
            let shown = profile.cloned();
            let failure = check.failure.clone();
            let start = self.onboarding && idle(check);
            let onboarding = self.onboarding;
            controls = controls.child(
                button(
                    format!("setup-{instance}"),
                    label,
                    cx,
                    move |this, _, cx| {
                        if !this.visible
                            || this.onboarding != onboarding
                            || (onboarding && this.step != onboarding::Step::Agents)
                            || (!onboarding && this.page != Page::Providers)
                            || !this.agent_row_current(&selected, in_setup)
                            || this
                                .profiles
                                .iter()
                                .find(|p| p.provider_instance == selected)
                                != shown.as_ref()
                        {
                            return;
                        }
                        if matches!(command, Command::SignInProvider { .. }) {
                            this.start_sign_in(shown.as_ref(), command.clone(), cx);
                            return;
                        }
                        if !start {
                            this.send(command.clone(), cx);
                            return;
                        }
                        if this.setup_read_only
                            || matches!(
                                this.setup_attempts.get(&selected),
                                Some(SetupAttempt::Pending(..))
                            )
                            || !this.checks.iter().any(|c| {
                                c.provider_instance == selected && idle(c) && c.failure == failure
                            })
                        {
                            return;
                        }
                        let attempt = if this.submissions.read(cx).local(
                            Purpose::Preferences,
                            command.clone(),
                            None,
                        ) {
                            SetupAttempt::Pending(command.id().to_owned(), None)
                        } else {
                            SetupAttempt::Refused(
                                "The application is busy. Your request was not sent. Try again."
                                    .into(),
                            )
                        };
                        this.setup_attempts.insert(selected.clone(), attempt);
                        cx.notify();
                    },
                )
                .xsmall()
                .disabled(self.setup_read_only || pending)
                .flex_shrink_0(),
            );
        }
        if !self.onboarding
            && check.error.is_some()
            && (self.can_recheck(check) || pending && idle(check))
        {
            let selected = instance.clone();
            let shown = profile.cloned();
            controls = controls.child(
                button(
                    format!("recheck-{instance}"),
                    "Check again",
                    cx,
                    move |this, _, cx| {
                        if this.visible
                            && !this.onboarding
                            && this.page == Page::Providers
                            && this.agent_row_current(&selected, in_setup)
                            && this
                                .profiles
                                .iter()
                                .find(|p| p.provider_instance == selected)
                                == shown.as_ref()
                            && this.checks.iter().any(|c| {
                                c.provider_instance == selected
                                    && c.error.is_some()
                                    && this.can_recheck(c)
                            })
                        {
                            this.recheck(&selected, cx);
                        }
                    },
                )
                .xsmall()
                .disabled(pending)
                .ghost(),
            );
        }
        let (guide, instructions) = self.manual_controls(check, profile, &name, in_setup, cx);
        controls = controls.children(guide);
        if idle(check) && !self.onboarding && !pending && !in_setup {
            controls = controls.child(self.agent_menu(check, name.clone(), profile.cloned(), cx));
        } else if idle(check) && self.onboarding {
            let selected = instance.clone();
            let label = name.clone();
            let profile = profile.cloned();
            controls = controls.child(
                Button::new(format!("remove-{instance}"))
                    .xsmall()
                    .ghost()
                    .disabled(self.setup_read_only || pending)
                    .icon(super::dialog::glyph("x"))
                    .flex_shrink_0()
                    .accessibility_label(format!("Remove {name}"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(PreferencesEvent::ReviewRemoval(RemovalRequest {
                            instance: selected.clone(),
                            name: label.clone(),
                            profile: profile.clone(),
                            onboarding: true,
                        }));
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
        let detail = check
            .install
            .as_ref()
            .and_then(|i| i.error.as_deref())
            .or(check.error.as_deref())
            .or_else(|| match &check.availability.as_ref()?.compatibility {
                ProviderCompatibility::Unsupported { message }
                | ProviderCompatibility::Broken { message } => Some(message.as_str()),
                _ => None,
            });
        let setup_error = refusal.or(sign_in_error);
        // Settings keeps what a missing or signed-out provider says closed.
        let details = (!self.onboarding && !in_setup)
            .then(|| self.setup_details(check, profile, cx))
            .flatten();
        let folded = details.is_some();
        let mut row = div().flex().flex_col().child(if in_setup {
            self.setup_lines(check, controls, cx)
        } else if self.onboarding {
            div()
                .flex()
                .flex_wrap()
                .flex_none()
                .items_center()
                .min_h(px(50.))
                .gap_2()
                .px_4()
                .py_2()
                .child(self.settings_provider_mark(&check.provider, cx))
                .child(div().min_w_0().truncate().child(name))
                .child(controls)
        } else {
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap_x_3()
                .gap_y_2()
                .px_4()
                .py_3()
                .child(self.provider_tile(&check.provider, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name.clone()))
                        .child(
                            self.note(command, cx)
                                .font_family(crate::scene::mono_font_family(cx))
                                .truncate(),
                        )
                        .children(details)
                        .children(self.last_models(check, cx)),
                )
                .child(controls)
        });
        if let Some(reason) = detail.filter(|reason| {
            !folded
                && !check.sign_in.as_ref().is_some_and(|s| s.running)
                && Some(*reason) != setup_error
                && !(setup_error.is_some() && check.failure == Some(Failure::SignedOut))
        }) {
            row = row.child(self.note(reason.to_owned(), cx).px_4().pb_2());
        }
        if let Some(reason) = setup_error {
            row = row.child(self.note(reason.to_owned(), cx).px_4().pb_2());
        }
        row = row.children(instructions);
        if !self.onboarding
            && let Some(updates) = &self.updates
        {
            row = row.children(self.provider_update_line(check, updates, cx));
        }
        row
    }

    pub(super) fn providers(&self, cx: &Context<Self>) -> Div {
        let mut rows = self.card(cx);
        if self.checks.is_empty() {
            rows = rows.child(
                self.note(
                    "No agents in your list. Add one below or continue and add it later.",
                    cx,
                )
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
        if !self.onboarding
            && let Some(updates) = &self.updates
        {
            rows = rows.children(self.provider_update_all(updates, cx));
        }
        for check in ordered {
            rows = rows.child(self.agent_row(check, false, cx));
        }
        let mut controls = actions();
        let checkable = self.checks.iter().any(|p| self.can_recheck(p))
            && !self.checks.iter().any(|c| c.checking);
        if !self.onboarding || checkable || !self.removed.is_empty() {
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
                            .filter(|p| this.can_recheck(p))
                            .map(|p| p.provider_instance.clone())
                            .collect::<Vec<_>>();
                        for provider_instance in checkable {
                            if !this.recheck(&provider_instance, cx) {
                                break;
                            }
                        }
                    },
                )
                .disabled(!checkable || self.setup_read_only)
                .when(self.onboarding, |b| b.ghost().px(px(6.)))
                .icon(super::dialog::glyph("arrow-rotate-cw")),
            );
        }
        for removed in self.removed.iter().filter(|_| self.onboarding) {
            let instance = removed.provider_instance.clone();
            controls = controls.child(
                button(
                    format!("restore-{instance}"),
                    provider_name(&removed.provider).to_owned(),
                    cx,
                    move |this, window, cx| {
                        if !this.visible
                            || this.setup_read_only
                            || !this.onboarding
                            || this.step != onboarding::Step::Agents
                            || !this.removed.iter().any(|r| r.provider_instance == instance)
                        {
                            return;
                        }
                        window.focus(&this.step_focus[this.step as usize], cx);
                        this.send(
                            Command::RestoreProvider {
                                command_id: id(),
                                provider_instance: instance.clone(),
                            },
                            cx,
                        );
                    },
                )
                .disabled(self.setup_read_only)
                .accessibility_label(format!("Add {}", provider_name(&removed.provider)))
                .ghost()
                .icon(super::dialog::glyph("plus")),
            );
        }
        if self.onboarding {
            let missing = |check: &&ProviderCheck| {
                matches!(check.failure, Some(Failure::Missing))
                    && !check.install.as_ref().is_some_and(|i| i.running)
            };
            let absent: Vec<_> = self.checks.iter().filter(missing).collect();
            let hint = (!absent.is_empty()).then(|| {
                let installable = absent.iter().any(|check| {
                    let profile = self
                        .profiles
                        .iter()
                        .find(|p| p.provider_instance == check.provider_instance);
                    manual::installable(profile)
                });
                self.note(
                    if installable {
                        "Install uses the maker’s own installer and checks the agent when it is done."
                    } else {
                        "Install from the guide. Agents are checked again when you come back."
                    },
                    cx,
                )
            });
            return column().gap_3().child(rows).children(hint).child(controls);
        }
        controls = controls.child(
            button("add-provider", "Add provider", cx, |this, _, cx| {
                if this.profile_form.is_some()
                    || !this.visible
                    || this.page != Page::Providers
                    || this.onboarding
                {
                    return;
                }
                this.profile_form = Some(ProfileForm::Choose);
                cx.notify();
            })
            .icon(super::dialog::glyph("plus"))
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
                self.note(intro, cx)
                    .flex_basis(px(192.))
                    .flex_grow(1.)
                    .min_w_0(),
            )
            .child(controls);
        let mut page = column().child(div().flex().flex_col().gap_2().child(header).child(rows));
        if let Some(updates) = &self.updates {
            let switch = self
                .switch(
                    "provider-update-checks",
                    "Check for provider updates",
                    updates.checks_enabled,
                )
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
            let card = self
                .card(cx)
                .child(self.row(
                    "Check for provider updates",
                    "Checks automatically. You choose when to install.",
                    switch,
                    cx,
                ))
                .children(self.provider_update_error(updates, cx));
            page = page.child(self.section("Provider updates", card, cx));
        }
        page
    }

    pub(super) fn provider_tile(&self, name: &str, cx: &App) -> Div {
        div()
            .size(px(28.))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(Palette::current(cx).code)
            .child(self.settings_provider_mark(name, cx))
    }

    /// What the last good check listed, while nothing newer confirms it.
    fn last_models(&self, check: &ProviderCheck, cx: &Context<Self>) -> Option<Div> {
        let catalog = check.last_successful_catalog.as_ref()?;
        let stale = check.availability.is_none() || check.checking || check.error.is_some();
        if self.onboarding || !stale || catalog.models.is_empty() {
            return None;
        }
        let names = catalog
            .models
            .iter()
            .map(|model| model.label.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Some(self.disclosure(
            format!("models-{}", check.provider_instance),
            format!(
                "Last known models ({}) · Refresh required",
                catalog.models.len()
            ),
            || {
                div()
                    .w_full()
                    .max_h(px(128.))
                    .child(names)
                    .overflow_y_scrollbar()
                    .into_any_element()
            },
            cx,
        ))
    }

    pub(super) fn settings_provider_mark(&self, name: &str, cx: &App) -> Div {
        crate::provider_mark::provider_mark(
            name,
            self.appearance.provider_colors,
            Palette::current(cx),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn refreshed_or_pending_removal_cannot_use_the_previous_confirmation() {
        let reviewed = Rc::new(BTreeSet::from(["first".to_owned()]));
        let mut form = ProfileForm::Remove {
            reviewed: reviewed.clone(),
            saving: None,
            instance: "primary".into(),
            profile: None,
            name: "Codex".into(),
        };
        assert!(form.can_remove("primary", None, &reviewed));
        assert!(!form.can_remove(
            "primary",
            None,
            &Rc::new(BTreeSet::from(["second".to_owned()]))
        ));
        assert!(!form.can_remove("secondary", None, &reviewed));
        if let ProfileForm::Remove { saving, .. } = &mut form {
            *saving = Some("in-flight".into());
        }
        assert!(!form.can_remove("primary", None, &reviewed));
    }

    #[::core::prelude::v1::test]
    fn account_removal_explains_loss_of_continuation_even_without_active_sessions() {
        let costs = |account, sessions| removal_detail(account, sessions).1;
        assert!(
            costs(true, 0)
                .unwrap()
                .contains("stay readable but cannot continue")
        );
        assert!(
            costs(true, 1)
                .unwrap()
                .contains("1 session uses this account")
        );
        assert!(
            costs(true, 2)
                .unwrap()
                .contains("2 sessions use this account")
        );
        assert!(
            costs(false, 2)
                .unwrap()
                .contains("they can continue once you add it back")
        );
        assert_eq!(costs(false, 0), None);
    }

    #[::core::prelude::v1::test]
    fn only_a_current_codex_version_loses_the_cli_prefix() {
        let mut check: ProviderCheck = serde_json::from_value(serde_json::json!({
            "providerInstance": "default", "provider": "Codex",
            "capabilities": {
                "continuation": false, "interrupt": false, "approvals": false, "steering": false,
                "questions": false, "rollback": false, "fork": false, "attachments": false
            },
            "checkRequired": true, "checking": false,
            "availability": { "executable": "codex", "version": "codex-cli 0.167.0", "models": [] },
            "lastSuccessfulCatalog": { "version": "0.166.0", "models": [] }
        }))
        .unwrap();
        assert_eq!(version_label(&check), Some("0.167.0"));
        for (version, expected) in [
            ("codex-cli v0.168.0", "v0.168.0"),
            ("codex-cli 0.167.0-beta", "codex-cli 0.167.0-beta"),
            ("codex-cli 0..1", "codex-cli 0..1"),
        ] {
            check.availability.as_mut().unwrap().version = version.into();
            assert_eq!(version_label(&check), Some(expected));
        }
        check.provider = "Claude".into();
        check.availability.as_mut().unwrap().version = "codex-cli 0.167.0".into();
        assert_eq!(version_label(&check), Some("codex-cli 0.167.0"));
        check.checking = true;
        assert_eq!(version_label(&check), None);
        check.checking = false;
        check.error = Some("Disconnected".into());
        assert_eq!(version_label(&check), None);
        check.error = None;
        check.availability = None;
        assert_eq!(version_label(&check), None);
    }
}
