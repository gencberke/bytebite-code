//! First-run recovery stays separate from running an installer. The only
//! effect of the command button is copying the exact text displayed beside it.
use super::*;

pub(super) fn installable(profile: Option<&ProviderProfile>) -> bool {
    !cfg!(feature = "acceptance") && profile.is_none_or(|p| p.executable_path.is_none())
}

#[derive(Clone, PartialEq)]
struct Manual {
    guide: Option<&'static str>,
    command: Option<SharedString>,
}

impl Preferences {
    fn manual(&self, check: &ProviderCheck, profile: Option<&ProviderProfile>) -> Option<Manual> {
        let setup = self.in_setup(&check.provider_instance);
        if !(setup || (self.onboarding && self.step == onboarding::Step::Agents))
            || (setup && profile.is_some_and(|p| p.executable_path.is_some()))
            || !idle(check)
            || matches!(
                self.setup_attempts.get(&check.provider_instance),
                Some(SetupAttempt::Pending(..))
            )
        {
            return None;
        }
        let broken = check
            .availability
            .as_ref()
            .is_some_and(|a| a.compatibility.refusal().is_some());
        if broken {
            let default = match check.provider.as_str() {
                "Codex" => "npm install -g @openai/codex@latest",
                "Claude" => "npm install -g @anthropic-ai/claude-code@latest",
                _ => return None,
            };
            // Only the engine's complete, instance-specific display command
            // can override the preset. Never interpolate executable paths or errors.
            let command = self
                .updates
                .as_ref()
                .and_then(|updates| {
                    updates
                        .entries
                        .iter()
                        .find(|u| u.provider_instance == check.provider_instance)
                })
                .and_then(|update| update.manual_command.as_deref())
                .unwrap_or(default);
            if command.trim().is_empty() || command.chars().any(char::is_control) {
                return None;
            }
            return Some(Manual {
                guide: None,
                command: Some(command.to_owned().into()),
            });
        }
        if !matches!(check.failure, Some(Failure::Missing))
            || (!setup
                && installable(profile)
                && check.install.is_none()
                && !self.setup_attempts.contains_key(&check.provider_instance))
        {
            return None;
        }
        let (guide, command) = match check.provider.as_str() {
            "Codex" => (
                "https://developers.openai.com/codex/cli/",
                Some("npm install -g @openai/codex"),
            ),
            "Claude" => (
                "https://code.claude.com/docs/en/setup#install-claude-code",
                Some("npm install -g @anthropic-ai/claude-code"),
            ),
            "Antigravity" => ("https://antigravity.google/docs/cli/getting-started", None),
            "OpenCode" => ("https://opencode.ai/docs/", None),
            _ => return None,
        };
        Some(Manual {
            guide: Some(guide),
            command: command.map(SharedString::from),
        })
    }

    pub(super) fn manual_controls(
        &self,
        check: &ProviderCheck,
        profile: Option<&ProviderProfile>,
        name: &str,
        cx: &Context<Self>,
    ) -> (Option<Button>, Option<Div>) {
        let Some(manual) = self.manual(check, profile) else {
            return (None, None);
        };
        let instance = &check.provider_instance;
        let setup = self.in_setup(instance);
        let automatic = !setup && installable(profile);
        let current = {
            let id = instance.clone();
            let provider = check.provider.clone();
            let shown = profile.cloned();
            let expected = manual.clone();
            move |this: &Self| {
                if !this.visible || this.setup_read_only || !this.agent_row_current(&id, setup) {
                    return false;
                }
                let profile = this.profiles.iter().find(|p| p.provider_instance == id);
                profile == shown.as_ref()
                    && this
                        .checks
                        .iter()
                        .find(|c| c.provider_instance == id && c.provider == provider)
                        .and_then(|c| this.manual(c, profile))
                        .as_ref()
                        == Some(&expected)
            }
        };
        let mut guide = manual.guide.map(|url| {
            let current = current.clone();
            let label = if automatic {
                format!("Open the {name} install guide")
            } else {
                "Install ↗".to_owned()
            };
            button(
                format!("setup-guide-{instance}"),
                label,
                cx,
                move |this, _, cx| {
                    if !cfg!(feature = "acceptance") && current(this) {
                        cx.open_url(url);
                    }
                },
            )
            .xsmall()
            .ghost()
            .disabled(self.setup_read_only || cfg!(feature = "acceptance"))
            .accessibility_label(format!("Install guide for {name}"))
        });
        let inline = if automatic { None } else { guide.take() };
        let mut details = column().px_4().pb_2().gap_2().children(guide);
        if let Some(command) = manual.command {
            let text = self.note(command.clone(), cx).flex_1().min_w_0();
            let copy = button(
                format!("setup-copy-{instance}"),
                "Copy",
                cx,
                move |this, _, cx| {
                    if current(this) {
                        crate::clipboard::write(command.to_string(), cx);
                    }
                },
            )
            .xsmall()
            .ghost()
            .disabled(self.setup_read_only)
            .accessibility_label(format!("Copy the {name} command"));
            details = details.child(actions().child(text).child(copy));
        } else if inline.is_some() {
            return (inline, None);
        }
        (inline, Some(details))
    }
}
